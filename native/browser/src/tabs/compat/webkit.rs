// The system's WebKit, through wry: WebKitGTK on Linux and WKWebView on macOS.
use super::super::shortcuts::{shortcut, system_shortcut};
use super::{Answer, Bounds, State, blocking, is_web, may_close, wake};
use crate::tabs::shortcuts::{BrowserCommand, PageCommand};
use crate::window::Window;
#[cfg(target_os = "linux")]
pub(crate) use os::{answer_downloads, arm, event_loop, pump};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};
use url::Url;
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder};

thread_local! {
    /// Cookies and what sites store. All tabs share it.
    static CONTEXT: RefCell<Option<WebContext>> = const { RefCell::new(None) };
    static PAGES: RefCell<Vec<Weak<Page>>> = const { RefCell::new(Vec::new()) };
}

fn pages() -> Vec<Rc<Page>> {
    PAGES.with_borrow(|pages| pages.iter().filter_map(Weak::upgrade).collect())
}

/// The filter lists have been found or compiled, or there are none.
pub(super) fn blocking_changed() {
    for page in pages() {
        match page.held.take() {
            Some(url) => {
                page.open(&url);
            }
            None => page.filter(),
        }
    }
}

pub(crate) struct Page {
    window: Rc<Window>,
    pub(super) initial: Url,
    pub(super) state: State,
    /// None while the page rests. Goes before the place that it is in.
    view: RefCell<Option<WebView>>,
    place: os::Place,
    saved: RefCell<Option<os::Saved>>,
    visible: Cell<bool>,
    bounds: Cell<Option<Bounds>>,
    zoom: Cell<f32>,
    /// Whether typing goes to the page once it shows.
    wants_focus: Cell<bool>,
    has_background: Cell<bool>,
    /// Where to go once it is known how to block ads there.
    held: RefCell<Option<Url>>,
    /// Where it was last.
    address: RefCell<Url>,
    /// Whether ads are blocked, and by how many lists.
    filtered: Cell<Option<usize>>,
    /// Whether something of the browser lies over a part of it.
    is_cut: Cell<bool>,
}

impl Page {
    pub(in super::super) fn start(window: &Rc<Window>, url: &Url) -> Option<Rc<Self>> {
        if !super::matches(url) {
            return None;
        }
        blocking::start();
        let page = Rc::new(Self {
            place: os::Place::new(window)?,
            window: window.clone(),
            initial: url.clone(),
            state: State::default(),
            view: RefCell::default(),
            saved: RefCell::default(),
            visible: Cell::default(),
            bounds: Cell::default(),
            zoom: Cell::new(1.0),
            wants_focus: Cell::default(),
            has_background: Cell::default(),
            held: RefCell::default(),
            address: RefCell::new(url.clone()),
            filtered: Cell::default(),
            is_cut: Cell::default(),
        });
        PAGES.with_borrow_mut(|pages| {
            pages.retain(|old| old.strong_count() > 0);
            pages.push(Rc::downgrade(&page));
        });
        page.create(None).then_some(page)
    }

    /// Makes the web view, which goes to the first address or to where it was before it rested.
    fn create(self: &Rc<Self>, saved: Option<&os::Saved>) -> bool {
        self.state.loading.set(true);
        self.state.started.set(false);
        self.has_background.set(false);
        self.filtered.set(None);
        let theme = self.window.theme().unwrap_or(winit::window::Theme::Light);
        let [r, g, b, _] = crate::strip::colors(theme).front.components;
        let part = |value: f32| (value * 255.0).round() as u8;
        let built = CONTEXT.with_borrow_mut(|context| {
            let context = context.get_or_insert_with(|| {
                WebContext::new(
                    crate::browser::data_folder()
                        .ok()
                        .filter(|_| !crate::private::is_private())
                        .map(|folder| folder.join("WebKit")),
                )
            });
            let mut builder = WebViewBuilder::new_with_web_context(context)
                .with_visible(false)
                .with_focused(false)
                .with_background_color((part(r), part(g), part(b), 255))
                .with_navigation_handler(|url| {
                    // This also asks about frames. Other programs' addresses go nowhere.
                    let scheme = url.split(':').next().unwrap_or_default();
                    ["http", "https", "about", "blob", "data"]
                        .iter()
                        .any(|known| scheme.eq_ignore_ascii_case(known))
                })
                .with_new_window_req_handler(self.on(|page, url: String| {
                    if page.visible.get() {
                        page.state.popup.replace(Url::parse(&url).ok().filter(is_web).map(|url| (url, true)));
                        page.state.changed();
                    }
                }))
                .with_document_title_changed_handler({
                    let on = self.on(|page, _: String| page.state.changed());
                    move |title| {
                        on(title, ());
                    }
                })
                .with_on_page_load_handler({
                    let on = self.on(|page, event| {
                        page.state.started.set(true);
                        page.filter();
                        let is_finished = matches!(event, PageLoadEvent::Finished);
                        page.state.loading.set(!is_finished);
                        if is_finished {
                            page.restore_background();
                        }
                        page.state.changed();
                    });
                    move |event, _| {
                        on(event, ());
                    }
                });
            builder = os::with_downloads(builder);
            self.place.build(builder, self)
        });
        match built {
            Ok(view) => {
                os::attach(self, &view);
                self.view.replace(Some(view));
                self.apply_zoom();
                match saved {
                    Some(saved) => {
                        self.filter();
                        self.with(|view| os::restore(view, saved));
                        true
                    }
                    None => self.open(&self.initial),
                }
            }
            Err(error) => {
                eprintln!("Carbon web view: {error}");
                false
            }
        }
    }

    /// Goes to an address, with ads blocked from the start.
    fn open(&self, url: &Url) -> bool {
        self.address.replace(url.clone());
        if blocking::holds_pages() {
            self.held.replace(Some(url.clone()));
            return true;
        }
        self.apply_filters();
        self.with(|view| view.load_url(url.as_str()).is_ok()).unwrap_or_default()
    }

    /// Blocks ads or lets them be, as the user wants it where the page is.
    fn filter(&self) {
        if let Some(url) = self.source().filter(is_web)
            && self.held.borrow().is_none()
        {
            self.address.replace(url);
        }
        self.apply_filters();
    }

    fn apply_filters(&self) {
        let filters = blocking::filters(&self.address.borrow());
        let count = filters.as_ref().map(Vec::len);
        if self.view.borrow().is_none() || self.filtered.replace(count) == count {
            return;
        }
        let script = filters.is_some().then(blocking::script);
        self.with(|view| os::set_filters(view, &filters.unwrap_or_default(), script.as_deref()));
    }

    /// Something to call with this page, if it is still there. The rest is what wry wants of the
    /// handler for new windows, which the others leave alone.
    fn on<A: 'static, B: 'static>(
        self: &Rc<Self>,
        act: impl Fn(&Rc<Self>, A) + 'static,
    ) -> impl Fn(A, B) -> NewWindowResponse + 'static {
        let page: Weak<Self> = Rc::downgrade(self);
        move |argument, _| {
            if let Some(page) = page.upgrade() {
                act(&page, argument);
            }
            NewWindowResponse::Deny
        }
    }

    /// Pages that say nothing about their background expect white.
    fn restore_background(&self) {
        if !self.has_background.replace(true)
            && let Some(view) = self.view.borrow().as_ref()
        {
            let _ = view.set_background_color((255, 255, 255, 255));
        }
    }

    /// A key was pressed in the page. Returns whether it is one of the browser's own.
    fn key(&self, key: u32, command: bool, shift: bool, alt: bool) -> bool {
        let action =
            shortcut(key, command, shift, alt).or_else(|| system_shortcut(key, command, shift, alt));
        if action.is_none() || !self.visible.get() {
            return false;
        }
        self.state.action.set(action);
        self.state.changed();
        true
    }

    fn with<T>(&self, act: impl FnOnce(&WebView) -> T) -> Option<T> {
        self.view.borrow().as_ref().map(act)
    }

    pub(super) fn is_ready(&self) -> bool {
        self.view.borrow().is_some()
    }
    pub(super) fn source(&self) -> Option<Url> {
        Url::parse(&self.with(WebView::url)?.ok()?).ok()
    }
    pub(super) fn title(&self) -> Option<String> {
        self.with(os::title)?
    }
    pub(super) fn has_history(&self, forward: bool) -> bool {
        let can_go = self.with(|view| {
            if forward { view.can_go_forward() } else { view.can_go_back() }
        });
        matches!(can_go, Some(Ok(true)))
    }
    pub(super) fn retry(&self) -> bool {
        self.with(|view| view.reload().is_ok()).unwrap_or_default()
    }

    /// `holes` is where the browser has something over the page, within the window.
    pub(super) fn display(self: &Rc<Self>, active: bool, bounds: Bounds, holes: &[Bounds]) {
        if active && self.state.resting.replace(false) {
            self.state.tried_to_rest.set(None);
            let saved = self.saved.take();
            if !self.create(saved.as_ref()) {
                self.state.fail();
                return;
            }
        }
        if active && self.bounds.replace(Some(bounds)) != Some(bounds) {
            if let Some(view) = self.view.borrow().as_ref() {
                self.place.fit(view, bounds);
            }
            self.apply_zoom();
        }
        let show = active && self.state.started.get();
        if self.visible.replace(show) != show {
            if let Some(view) = self.view.borrow().as_ref() {
                self.place.show(view, show);
            }
            if show && self.wants_focus.get() {
                self.focus_page();
            }
        }
        if show && let Some(view) = self.view.borrow().as_ref() {
            self.place.cut(view, bounds, holes);
        }
        // Keys are for a menu while there is one.
        let is_cut = show && !holes.is_empty();
        if self.is_cut.replace(is_cut) != is_cut && show && self.wants_focus.get() {
            if is_cut {
                if let Some(view) = self.view.borrow().as_ref() {
                    self.place.focus_window(view);
                }
            } else {
                self.focus_page();
            }
        }
    }

    /// The mouse was pressed on the page, which closes menus and leaves the address bar.
    #[cfg(target_os = "linux")]
    fn pressed(&self) {
        if self.is_cut.get() || !self.wants_focus.get() {
            self.state.action.set(Some(BrowserCommand::Page(PageCommand::Dismiss)));
            self.state.changed();
        }
        self.is_cut.set(false);
        self.focus_page();
    }

    /// Asks whether the page would lose anything. `discard` follows if not.
    pub(super) fn rest(&self) {
        self.script(&may_close(), Some(&self.state.may_rest));
    }
    /// Closes the web view, which is most of a page's memory, and keeps its history.
    pub(super) fn discard(self: &Rc<Self>, _scroll: &str) {
        if self.visible.get() {
            return;
        }
        let Some(saved) = self.with(os::save).flatten() else {
            return;
        };
        self.saved.replace(Some(saved));
        self.state.resting.set(true);
        self.bounds.set(None);
        let view = self.view.take();
        drop(view);
    }

    pub(in super::super) fn load_url(&self, url: &Url) -> bool {
        self.state.retried.set(false);
        self.is_ready() && self.open(url)
    }
    pub(crate) fn navigate(&self, forward: bool) {
        self.with(|view| if forward { view.go_forward() } else { view.go_back() });
    }
    pub(crate) fn reload(&self) {
        self.state.retried.set(false);
        // The user may have changed what is blocked.
        blocking::start();
        self.filter();
        self.retry();
    }
    pub(crate) fn print(&self) {
        self.with(WebView::print);
    }
    pub(crate) fn zoom(&self) -> f32 {
        self.zoom.get()
    }
    pub(crate) fn set_zoom(&self, zoom: f32) {
        self.zoom.set(zoom);
        self.apply_zoom();
    }
    fn apply_zoom(&self) {
        self.with(|view| {
            let zoom = f64::from(self.zoom.get()) * os::scale(&self.window, view);
            view.zoom(zoom)
        });
    }
    pub(super) fn script(&self, script: &str, answer: Option<&Answer>) {
        self.script_with_initiator(script, answer, None);
    }
    pub(super) fn script_with_initiator(
        &self,
        script: &str,
        answer: Option<&Answer>,
        initiator: Option<Url>,
    ) {
        let answer = answer.cloned();
        self.with(|view| {
            view.evaluate_script_with_callback(script, move |text| {
                if let Some(answer) = &answer {
                    answer.set_with_initiator(text, initiator.clone());
                    wake();
                }
            })
        });
    }
    pub(crate) fn focus_page(&self) {
        self.wants_focus.set(true);
        if self.visible.get()
            && !self.is_cut.get()
            && let Some(view) = self.view.borrow().as_ref()
        {
            self.place.focus_page(view);
        }
    }
    pub(crate) fn focus_bar(&self) {
        self.wants_focus.set(false);
        if let Some(view) = self.view.borrow().as_ref() {
            self.place.focus_window(view);
        }
    }
}

#[cfg(target_os = "linux")]
mod os {
    use super::super::super::shortcuts::from_x11;
    use super::*;
    use crate::browser::Wake;
    use gtk::{gdk, glib, prelude::*};
    use carbon::downloads::{Question, WebFile};
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
    use webkit2gtk::{
        DownloadExt, PolicyDecisionExt, ResponsePolicyDecisionExt, URIRequestExt, URIResponseExt,
        WebContextExt, WebViewExt,
    };
    use winit::event_loop::{EventLoop, EventLoopProxy};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use wry::{WebViewBuilderExtUnix, WebViewExtUnix};
    use x11_dl::xlib;

    /// The program's own part of the window, above which GTK's lies.
    type Parent = std::ffi::c_ulong;

    pub(super) type Saved = webkit2gtk::WebViewSessionState;

    /// WebKitGTK can only be put into the window of another toolkit with X11, which Wayland
    /// desktops offer too. `CARBON_WAYLAND=1` keeps to Wayland, with Servo for all pages.
    /// Returns whether there are web views.
    pub(crate) fn event_loop(is_wanted: bool) -> Result<(EventLoop<Wake>, bool), winit::error::EventLoopError> {
        use winit::platform::x11::EventLoopBuilderExtX11;
        let is_wanted = is_wanted
            && std::env::var_os("DISPLAY").is_some_and(|name| !name.is_empty())
            && std::env::var_os("CARBON_WAYLAND").is_none();
        if is_wanted {
            match EventLoop::<Wake>::with_user_event().with_x11().build() {
                Ok(event_loop) => {
                    PROXY.set(Some(event_loop.create_proxy()));
                    return Ok((event_loop, true));
                }
                Err(error) => eprintln!("Carbon web view: no X11, so Servo shows all pages: {error}"),
            }
        }
        Ok((EventLoop::<Wake>::with_user_event().build()?, false))
    }

    thread_local! {
        static PROXY: RefCell<Option<EventLoopProxy<Wake>>> = const { RefCell::new(None) };
        static GTK: RefCell<Option<Gtk>> = const { RefCell::new(None) };
        /// What private tabs share. Without it each would have cookies of its own.
        static PRIVATE: RefCell<Option<webkit2gtk::WebView>> = const { RefCell::new(None) };
    }

    /// GTK's side, which starts with the first website.
    struct Gtk {
        xlib: xlib::Xlib,
        display: gdkx11::X11Display,
        context: glib::MainContext,
        watch: Sender<(Vec<libc::pollfd>, i32)>,
        interrupt: UnixStream,
        is_watching: Arc<AtomicBool>,
        watched: Vec<libc::pollfd>,
    }

    fn start_gtk() -> Option<Gtk> {
        gdk::set_allowed_backends("x11");
        // SAFETY: this only keeps GTK from changing how the whole program reads numbers.
        unsafe { gtk::ffi::gtk_disable_setlocale() };
        gtk::init().ok()?;
        let display = gdk::Display::default()?.downcast().ok()?;
        let context = glib::MainContext::default();
        // Other threads only wake the context up if one owns it.
        std::mem::forget(context.acquire().ok()?);
        let proxy = PROXY.take()?;
        let (watch, orders) = channel::<(Vec<libc::pollfd>, i32)>();
        let (interrupt, mut interrupted) = UnixStream::pair().ok()?;
        interrupt.set_nonblocking(true).ok()?;
        interrupted.set_nonblocking(true).ok()?;
        let is_watching = Arc::new(AtomicBool::new(false));
        let watching = is_watching.clone();
        // winit sleeps without knowing of GTK's work. This sleeps next to it, so that nothing has
        // to look for work all the time.
        std::thread::Builder::new()
            .name("GTK".into())
            .spawn(move || {
                while let Ok((mut files, timeout)) = orders.recv() {
                    let end = libc::pollfd { fd: interrupted.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                    files.push(end);
                    // SAFETY: the pointer and the length are of the same list.
                    unsafe { libc::poll(files.as_mut_ptr(), files.len() as _, timeout) };
                    let is_interrupted = files.last().is_some_and(|end| end.revents != 0);
                    while matches!(interrupted.read(&mut [0; 64]), Ok(count) if count > 0) {}
                    watching.store(false, Ordering::Release);
                    if !is_interrupted && proxy.send_event(Wake(true)).is_err() {
                        return;
                    }
                }
            })
            .ok()?;
        Some(Gtk { xlib: xlib::Xlib::open().ok()?, display, context, watch, interrupt, is_watching, watched: Vec::new() })
    }

    /// Lets GTK do what is waiting. What pages report only sets flags and wakes the event loop.
    pub(crate) fn pump() {
        let context = GTK.with_borrow(|gtk| gtk.as_ref().map(|gtk| gtk.context.clone()));
        let Some(context) = context else { return };
        // A page that never pauses must not hold up the window.
        for _ in 0..64 {
            if !context.iteration(false) {
                break;
            }
        }
    }

    /// To be called right before the event loop sleeps.
    pub(crate) fn arm() {
        GTK.with_borrow_mut(|gtk| {
            if let Some(gtk) = gtk {
                gtk.arm();
            }
        });
    }

    impl Gtk {
        fn arm(&mut self) {
            use glib::translate::ToGlibPtr;
            let context: *mut glib::ffi::GMainContext = self.context.to_glib_none().0;
            let (mut priority, mut timeout) = (0, -1);
            let mut files = vec![glib::ffi::GPollFD { fd: 0, events: 0, revents: 0 }; 32];
            // SAFETY: this thread owns the context, and the list is as long as it says.
            let is_ready = unsafe {
                let is_ready = glib::ffi::g_main_context_prepare(context, &mut priority) != 0;
                loop {
                    let room = files.len() as i32;
                    let count = glib::ffi::g_main_context_query(
                        context, priority, &mut timeout, files.as_mut_ptr(), room,
                    );
                    files.resize(count as usize, glib::ffi::GPollFD { fd: 0, events: 0, revents: 0 });
                    if count <= room {
                        break;
                    }
                }
                is_ready
            };
            let files: Vec<_> = (files.iter())
                .map(|file| libc::pollfd { fd: file.fd, events: file.events as _, revents: 0 })
                .collect();
            let timeout = if is_ready { 0 } else { timeout };
            let is_same = files.len() == self.watched.len()
                && files.iter().zip(&self.watched).all(|(a, b)| (a.fd, a.events) == (b.fd, b.events));
            if self.is_watching.load(Ordering::Acquire) {
                if is_same && timeout == -1 {
                    return;
                }
                let _ = self.interrupt.write(&[0]);
            }
            self.is_watching.store(true, Ordering::Release);
            self.watched.clone_from(&files);
            let _ = self.watch.send((files, timeout));
        }

        /// X11 ends the program for mistakes such as focusing a window that has just gone.
        fn safely(&self, act: impl FnOnce(&xlib::Xlib, *mut xlib::Display)) {
            use glib::translate::ToGlibPtr;
            let display: *mut gdkx11::ffi::GdkX11Display = self.display.to_glib_none().0;
            // SAFETY: GTK's connection, on its own thread. Each push has its pop.
            unsafe {
                gdkx11::ffi::gdk_x11_display_error_trap_push(display);
                let connection = gdkx11::ffi::gdk_x11_display_get_xdisplay(display).cast();
                act(&self.xlib, connection);
                // GTK may have nothing else to send for a while.
                (self.xlib.XFlush)(connection);
                gdkx11::ffi::gdk_x11_display_error_trap_pop_ignored(display);
            }
        }
    }

    fn safely(act: impl FnOnce(&xlib::Xlib, *mut xlib::Display)) {
        GTK.with_borrow(|gtk| {
            if let Some(gtk) = gtk {
                gtk.safely(act);
            }
        });
    }

    /// A window of GTK's inside the program's.
    pub(super) struct Place {
        window: gtk::Window,
        own: Parent,
        parent: Parent,
        holes: RefCell<Vec<Bounds>>,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            // SAFETY: the web view in it has gone, and nothing else holds on to it.
            unsafe { self.window.destroy() };
        }
    }

    impl Place {
        pub(super) fn new(window: &Window) -> Option<Self> {
            let RawWindowHandle::Xlib(parent) = window.window_handle().ok()?.as_raw() else {
                return None;
            };
            let parent = parent.window;
            if GTK.with_borrow(Option::is_none) {
                let gtk = start_gtk()?;
                GTK.set(Some(gtk));
            }
            // The window manager is not to see it.
            let window = gtk::Window::new(gtk::WindowType::Popup);
            window.set_accept_focus(true);
            window.realize();
            let own = window.window()?.downcast::<gdkx11::X11Window>().ok()?.xid();
            safely(|xlib, display| unsafe {
                (xlib.XReparentWindow)(display, own, parent, 0, 0);
            });
            Some(Self { window, own, parent, holes: RefCell::default() })
        }

        pub(super) fn build(&self, builder: WebViewBuilder, _: &Rc<Page>) -> wry::Result<WebView> {
            if !crate::private::is_private() {
                return builder.build_gtk(&self.window);
            }
            let first = PRIVATE.with_borrow_mut(|first| {
                first
                    .get_or_insert_with(|| {
                        webkit2gtk::WebView::with_context(&webkit2gtk::WebContext::new_ephemeral())
                    })
                    .clone()
            });
            builder.with_related_view(first).build_gtk(&self.window)
        }

        pub(super) fn fit(&self, _: &WebView, (left, top, right, bottom): Bounds) {
            let (width, height) = ((right - left).max(1), (bottom - top).max(1));
            let scale = self.window.scale_factor();
            self.window.resize((width / scale).max(1), (height / scale).max(1));
            safely(|xlib, display| unsafe {
                (xlib.XMoveResizeWindow)(display, self.own, left, top, width as _, height as _);
            });
        }

        pub(super) fn show(&self, _: &WebView, show: bool) {
            if show {
                self.window.show_all();
            } else {
                self.window.hide();
            }
        }

        /// Leaves parts of the browser's own window uncovered, for menus and lists.
        pub(super) fn cut(&self, _: &WebView, (left, top, right, bottom): Bounds, holes: &[Bounds]) {
            if self.holes.borrow().as_slice() == holes {
                return;
            }
            self.holes.replace(holes.to_vec());
            if holes.is_empty() {
                return self.window.shape_combine_region(None);
            }
            use gtk::cairo::{RectangleInt, Region};
            let scale = self.window.scale_factor();
            let area = |(x0, y0, x1, y1): Bounds| {
                let (x0, y0) = ((x0 - left).div_euclid(scale), (y0 - top).div_euclid(scale));
                let (x1, y1) = ((x1 - left + scale - 1).div_euclid(scale), (y1 - top + scale - 1).div_euclid(scale));
                RectangleInt::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
            };
            let region = Region::create_rectangle(&area((left, top, right, bottom)));
            for hole in holes {
                let _ = region.subtract_rectangle(&area(*hole));
            }
            self.window.shape_combine_region(Some(&region));
        }

        fn focus(&self, window: Parent) {
            safely(|xlib, display| unsafe {
                (xlib.XSetInputFocus)(display, window, xlib::RevertToParent, xlib::CurrentTime);
            });
        }
        /// X11 gives keys to what is under the mouse if that lies in the window with the focus. The
        /// page would get what is typed into the address bar.
        fn take_keys(&self, takes: bool) {
            let keys = gdk::EventMask::KEY_PRESS_MASK | gdk::EventMask::KEY_RELEASE_MASK;
            if let Some(window) = self.window.window() {
                let events = window.events();
                window.set_events(if takes { events | keys } else { events - keys });
            }
        }
        pub(super) fn focus_page(&self, view: &WebView) {
            self.take_keys(true);
            view.webview().grab_focus();
            self.focus(self.own);
        }
        pub(super) fn focus_window(&self, _: &WebView) {
            self.take_keys(false);
            self.focus(self.parent);
        }
    }

    /// Adds what wry has no handlers for.
    pub(super) fn attach(page: &Rc<Page>, view: &WebView) {
        let view = view.webview();
        if let Some(input) = view.input_method_context() {
            use webkit2gtk::InputMethodContextExt;
            // wry turns it off, but Japanese and others need to see what they compose.
            input.set_enable_preedit(true);
        }
        let weak = Rc::downgrade(page);
        macro_rules! listen {
            ($connect:ident, $default:expr, |$page:ident $(, $argument:tt)*| $body:block) => {{
                let weak = weak.clone();
                view.$connect(move |_ $(, $argument)*| {
                    let Some($page) = weak.upgrade() else { return $default };
                    $body
                });
            }};
        }
        // Sites that change their address without loading anything.
        listen!(connect_uri_notify, (), |page| {
            page.filter();
            page.state.changed();
        });
        if let Some(context) = view.web_context() {
            save_downloads(&context);
        }
        listen!(connect_is_loading_notify, (), |page| {
            page.state.loading.set(page.with(|view| view.webview().is_loading()).unwrap_or(true));
            page.state.changed();
        });
        listen!(connect_web_process_terminated, (), |page, _| {
            page.state.renderer_lost.set(true);
            page.state.changed();
        });
        // The program's window fills the screen, and not GTK's.
        listen!(connect_enter_fullscreen, false, |page| {
            page.state.full.set(Some(true));
            page.state.changed();
            true
        });
        listen!(connect_leave_fullscreen, false, |page| {
            page.state.full.set(Some(false));
            page.state.changed();
            true
        });
        listen!(connect_button_press_event, glib::Propagation::Proceed, |page, event| {
            page.pressed();
            // The mouse's own buttons for back and forward.
            match event.button() {
                button @ (8 | 9) => {
                    page.navigate(button == 9);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        listen!(connect_key_press_event, glib::Propagation::Proceed, |page, event| {
            let held = event.state();
            let holds = |key| held.contains(key);
            let is_ours = page.key(
                from_x11(*event.keyval()),
                holds(gdk::ModifierType::CONTROL_MASK),
                holds(gdk::ModifierType::SHIFT_MASK),
                holds(gdk::ModifierType::MOD1_MASK),
            );
            if is_ours { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        view.connect_decide_policy(|_, decision, _| {
            // Files that it cannot show. wry leaves these out.
            let Some(response) = decision.downcast_ref::<webkit2gtk::ResponsePolicyDecision>() else {
                return false;
            };
            if response.is_mime_type_supported() {
                return false;
            }
            decision.download();
            true
        });
    }

    pub(super) fn with_downloads(builder: WebViewBuilder) -> WebViewBuilder {
        builder
    }

    type Waiting = (Question, webkit2gtk::Download, Rc<RefCell<Option<WebFile>>>);

    thread_local! {
        static ASKED: RefCell<Vec<Waiting>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn answer_downloads() {
        let answered: Vec<_> = ASKED.with_borrow_mut(|asked| {
            asked.extract_if(.., |(question, ..)| !question.is_waiting()).collect()
        });
        for (question, download, file) in answered {
            match question.web_file() {
                Some(begun) => {
                    // The place is taken already, by an empty file.
                    download.set_allow_overwrite(true);
                    let place = glib::filename_to_uri(begun.place(), None);
                    file.replace(Some(begun));
                    download.set_destination(place.as_deref().unwrap_or_default());
                }
                None => download.cancel(),
            }
        }
    }

    /// Lists what the pages of a context save.
    fn save_downloads(context: &webkit2gtk::WebContext) {
        use glib::gobject_ffi::{G_SIGNAL_MATCH_ID, g_signal_handler_disconnect, g_signal_handler_find, g_signal_lookup};
        use glib::translate::{IntoGlib, ToGlibPtr};
        use glib::types::StaticType;
        // wry answers first, with each view once more, and would save to the current folder.
        // SAFETY: the context is alive, and its class has a signal with this name.
        unsafe {
            let signal = g_signal_lookup(
                c"download-started".as_ptr(),
                webkit2gtk::WebContext::static_type().into_glib(),
            );
            let context: *mut webkit2gtk::ffi::WebKitWebContext = context.to_glib_none().0;
            // GLib can do this at once only since 2.78, and before does nothing.
            loop {
                let handler = g_signal_handler_find(
                    context.cast(), G_SIGNAL_MATCH_ID, signal, 0,
                    std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(),
                );
                if handler == 0 {
                    break;
                }
                g_signal_handler_disconnect(context.cast(), handler);
            }
        }
        context.connect_download_started(|_, download| {
            let file: Rc<RefCell<Option<WebFile>>> = Rc::default();
            let own = file.clone();
            download.connect_decide_destination(move |download, name| {
                let response = download.response();
                let url = download.request().and_then(|request| request.uri());
                let length = response.as_ref().map(|response| response.content_length());
                let mime_type = response.and_then(|response| response.mime_type());
                let asked = url.and_then(|url| Url::parse(&url).ok()).and_then(|url| {
                    let length = length.filter(|length| *length > 0);
                    super::super::downloads()?.ask_web(&url, name, mime_type.map(Into::into), length)
                });
                match asked {
                    Some(question) => ASKED.with_borrow_mut(|asked| {
                        asked.push((question, download.clone(), own.clone()));
                    }),
                    None => download.cancel(),
                }
                true
            });
            let own = file.clone();
            download.connect_received_data(move |download, _| {
                let received = download.received_data_length();
                let is_wanted = own.borrow_mut().as_mut().is_none_or(|file| file.received(received));
                if !is_wanted {
                    download.cancel();
                }
            });
            let own = file.clone();
            download.connect_failed(move |download, error| {
                let _ended: Vec<_> = ASKED.with_borrow_mut(|asked| {
                    asked.extract_if(.., |(_, other, _)| other == download).collect()
                });
                let failed = own.take();
                if let Some(failed) = failed {
                    failed.finish(Err(error.message().to_owned()));
                }
            });
            download.connect_finished(move |_| {
                let done = file.take();
                if let Some(done) = done {
                    done.finish(Ok(()));
                }
            });
        });
    }

    pub(super) fn set_filters(view: &WebView, filters: &[blocking::Filter], script: Option<&str>) {
        use glib::translate::ToGlibPtr;
        use webkit2gtk::{UserContentInjectedFrames, UserContentManagerExt, UserScriptInjectionTime};
        let Some(manager) = view.webview().user_content_manager() else { return };
        manager.remove_all_filters();
        for filter in filters {
            // SAFETY: the manager takes a reference of its own.
            unsafe {
                webkit2gtk::ffi::webkit_user_content_manager_add_filter(
                    manager.to_glib_none().0, filter.as_ptr(),
                );
            }
        }
        // Only wry's, which nothing here uses, and the one from here.
        manager.remove_all_scripts();
        if let Some(script) = script {
            manager.add_script(&webkit2gtk::UserScript::new(
                script,
                UserContentInjectedFrames::AllFrames,
                UserScriptInjectionTime::Start,
                &[],
                &[],
            ));
        }
    }

    pub(super) fn title(view: &WebView) -> Option<String> {
        view.webview().title().map(Into::into)
    }
    pub(super) fn save(view: &WebView) -> Option<Saved> {
        view.webview().session_state()
    }
    pub(super) fn restore(view: &WebView, saved: &Saved) {
        let view = view.webview();
        view.restore_session_state(saved);
        view.reload();
    }
    /// GTK knows only whole numbers.
    pub(super) fn scale(window: &Window, view: &WebView) -> f64 {
        window.scale_factor() / f64::from(view.webview().scale_factor())
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::*;
    use objc2_06::rc::Retained;
    use objc2_06::runtime::{AnyObject, NSObjectProtocol};
    use objc2_06::sel;
    use objc2_app_kit_03::{NSEvent, NSEventMask, NSEventModifierFlags, NSView};
    use objc2_foundation_03::NSString;
    use carbon::downloads::WebFile;
    use std::path::PathBuf;
    use std::ptr::NonNull;
    use wry::{WebViewBuilderExtDarwin, WebViewBuilderExtMacos, WebViewExtMacOS};

    thread_local! {
        static KEYS: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
        /// What private tabs share. Without it each would have cookies of its own.
        static PRIVATE: RefCell<Option<Retained<objc2_web_kit::WKWebViewConfiguration>>> =
            const { RefCell::new(None) };
    }

    pub(super) type Saved = Retained<AnyObject>;

    pub(super) struct Place {
        window: Rc<Window>,
    }

    impl Place {
        pub(super) fn new(window: &Rc<Window>) -> Option<Self> {
            Some(Self { window: window.clone() })
        }

        pub(super) fn build(&self, builder: WebViewBuilder, page: &Rc<Page>) -> wry::Result<WebView> {
            let weak = Rc::downgrade(page);
            let mut builder = builder.with_on_web_content_process_terminate_handler(move || {
                if let Some(page) = weak.upgrade() {
                    page.state.renderer_lost.set(true);
                    page.state.changed();
                }
            });
            let is_private = crate::private::is_private();
            if is_private {
                builder = match PRIVATE.with_borrow(Clone::clone) {
                    Some(shared) => {
                        // A copy, which only shares where cookies are kept.
                        // SAFETY: plain getters and setters on the main thread.
                        let own = unsafe {
                            let own = objc2_web_kit::WKWebViewConfiguration::new(
                                objc2_06::MainThreadMarker::new().ok_or(wry::Error::NotMainThread)?,
                            );
                            own.setWebsiteDataStore(&shared.websiteDataStore());
                            own
                        };
                        builder.with_webview_configuration(own)
                    }
                    None => builder.with_incognito(true),
                };
            }
            let view = builder.build_as_child(&**self.window)?;
            if is_private {
                PRIVATE.with_borrow_mut(|shared| {
                    // SAFETY: a plain getter on the main thread.
                    shared.get_or_insert_with(|| unsafe { view.webview().configuration() });
                });
            }
            Ok(view)
        }

        pub(super) fn fit(&self, view: &WebView, (left, top, right, bottom): Bounds) {
            let _ = view.set_bounds(wry::Rect {
                position: wry::dpi::PhysicalPosition::new(left, top).into(),
                size: wry::dpi::PhysicalSize::new((right - left).max(1), (bottom - top).max(1)).into(),
            });
        }
        pub(super) fn show(&self, view: &WebView, show: bool) {
            let _ = view.set_visible(show);
        }
        /// The page is hidden there instead.
        pub(super) fn cut(&self, _: &WebView, _: Bounds, _: &[Bounds]) {}
        pub(super) fn focus_page(&self, view: &WebView) {
            let _ = view.focus();
        }
        pub(super) fn focus_window(&self, view: &WebView) {
            let _ = view.focus_parent();
        }
    }

    pub(super) fn attach(_: &Rc<Page>, view: &WebView) {
        // SAFETY: a plain setter on the main thread. Pages open windows only for a click.
        unsafe {
            view.webview()
                .configuration()
                .preferences()
                .setJavaScriptCanOpenWindowsAutomatically(false);
        }
        if KEYS.with_borrow(Option::is_some) {
            return;
        }
        // The program's own view gets no keys while the page has the focus.
        let keys = block2::RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: the system passes an event that lives through the call.
            let pressed = unsafe { event.as_ref() };
            if is_ours(pressed) { std::ptr::null_mut() } else { event.as_ptr() }
        });
        // SAFETY: the block has the signature that the method asks for.
        let monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &keys)
        };
        KEYS.set(monitor);
    }

    fn may_download(url: &Url, name: &str) -> bool {
        use std::ffi::c_void;
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFUserNotificationDisplayAlert(
                timeout: f64,
                flags: usize,
                icon: *const c_void,
                sound: *const c_void,
                localization: *const c_void,
                header: *const c_void,
                message: *const c_void,
                default: *const c_void,
                alternate: *const c_void,
                other: *const c_void,
                response: *mut usize,
            ) -> i32;
        }
        let site = match url.origin() {
            url::Origin::Tuple(_, host, _) => host.to_string(),
            _ => "This page".into(),
        };
        let header = NSString::from_str("Save this download?");
        let message = NSString::from_str(&format!("{site} wants to save \u{201c}{name}\u{201d}."));
        let (cancel, save) = (NSString::from_str("Cancel"), NSString::from_str("Save"));
        let text = |text: &Retained<NSString>| Retained::as_ptr(text).cast::<c_void>();
        let none = std::ptr::null();
        let mut response = 0;
        let result = unsafe {
            CFUserNotificationDisplayAlert(
                60.0, 2, none, none, none, text(&header), text(&message), text(&cancel),
                text(&save), none, &mut response,
            )
        };
        result == 0 && response & 3 == 1
    }

    /// Lists what pages save. The files are named by where they go.
    pub(super) fn with_downloads(builder: WebViewBuilder) -> WebViewBuilder {
        thread_local! {
            static FILES: RefCell<Vec<(PathBuf, WebFile)>> = const { RefCell::new(Vec::new()) };
        }
        builder
            .with_download_started_handler(|url, place| {
                let name = place.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let begun = Url::parse(&url).ok().and_then(|url| {
                    let downloads = super::super::downloads()?;
                    let question = downloads.ask_web(&url, &name, None, None)?;
                    downloads.answer(question.id(), may_download(&url, question.name()));
                    question.web_file()
                });
                let Some(begun) = begun else { return false };
                *place = begun.place();
                // WebKit wants to make the file itself.
                let _ = std::fs::remove_file(&place);
                begun.watch();
                FILES.with_borrow_mut(|files| files.push((place.clone(), begun)));
                true
            })
            .with_download_completed_handler(|url, place, is_done| {
                let file = FILES.with_borrow_mut(|files| {
                    let index = files.iter().position(|(path, file)| match &place {
                        Some(place) => path == place,
                        None => file.is_from(&url),
                    })?;
                    Some(files.swap_remove(index).1)
                });
                if let Some(file) = file {
                    file.finish(if is_done { Ok(()) } else { Err("The download failed".into()) });
                }
            })
    }

    pub(super) fn set_filters(view: &WebView, filters: &[blocking::Filter], script: Option<&str>) {
        use objc2_web_kit::{WKUserScript, WKUserScriptInjectionTime};
        let Some(thread) = objc2_06::MainThreadMarker::new() else { return };
        // SAFETY: plain methods on the main thread.
        unsafe {
            let controller = view.webview().configuration().userContentController();
            controller.removeAllContentRuleLists();
            for filter in filters {
                controller.addContentRuleList(filter);
            }
            // Only wry's, which nothing here uses, and the one from here.
            controller.removeAllUserScripts();
            if let Some(script) = script {
                let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                    thread.alloc(),
                    &NSString::from_str(script),
                    WKUserScriptInjectionTime::AtDocumentStart,
                    false,
                );
                controller.addUserScript(&script);
            }
        }
    }

    fn is_ours(event: &NSEvent) -> bool {
        let page = pages().into_iter().find(|page| {
            page.visible.get() && page.with(|view| has_focus(view, event)).unwrap_or_default()
        });
        let Some(page) = page else { return false };
        let held = event.modifierFlags();
        let text = event.charactersIgnoringModifiers().map(|text| text.to_string());
        let Some(letter) = text.as_deref().and_then(|text| text.chars().next()) else {
            return false;
        };
        let key = super::super::super::shortcuts::from_mac(letter);
        // Control+Tab goes through the tabs on a Mac too. All others are with Command.
        let command = held.contains(NSEventModifierFlags::Command)
            || key == 0x09 && held.contains(NSEventModifierFlags::Control);
        page.key(
            key,
            command,
            held.contains(NSEventModifierFlags::Shift),
            held.contains(NSEventModifierFlags::Option),
        )
    }

    fn has_focus(view: &WebView, event: &NSEvent) -> bool {
        let view = view.webview();
        let Some(window) = view.window() else { return false };
        if window.windowNumber() != event.windowNumber() {
            return false;
        }
        let focused = window.firstResponder().and_then(|focused| focused.downcast::<NSView>().ok());
        focused.is_some_and(|focused| focused.isDescendantOf(&view))
    }

    pub(super) fn title(view: &WebView) -> Option<String> {
        // SAFETY: a plain getter on the main thread.
        unsafe { view.webview().title() }.map(|title| title.to_string())
    }
    /// Since macOS 12. Pages stay awake on older ones.
    pub(super) fn save(view: &WebView) -> Option<Saved> {
        let view = view.webview();
        if !view.respondsToSelector(sel!(interactionState)) {
            return None;
        }
        // SAFETY: the method is there.
        unsafe { view.interactionState() }
    }
    pub(super) fn restore(view: &WebView, saved: &Saved) {
        // SAFETY: only `save` makes these, and only where the method is there.
        unsafe { view.webview().setInteractionState(Some(saved)) };
    }
    pub(super) fn scale(_: &Window, _: &WebView) -> f64 {
        1.0
    }
}
