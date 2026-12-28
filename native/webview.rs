// Windows HTTP(S) tabs. All COM calls run on the window STA.
use super::shortcuts::{BrowserCommand, shortcut};
use super::{Seen, Tabs};
use crate::window::Window;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};
use url::Url;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
        UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus},
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR},
};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static STA: bool = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
}

fn parent(window: &Window) -> Option<HWND> {
    let RawWindowHandle::Win32(raw) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    Some(HWND(raw.hwnd.get() as _))
}

pub(super) fn matches(url: &Url) -> bool {
    ENABLED.with(Cell::get) && matches!(url.scheme(), "http" | "https")
}

fn youtube(url: &Url) -> bool {
    url.host_str().is_some_and(|host| {
        let host = host.trim_end_matches('.');
        host == "youtube.com" || host.ends_with(".youtube.com")
    })
}

pub(crate) struct Page {
    window: Rc<Window>,
    initial: Url,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    dirty: Cell<bool>,
    failed: Cell<bool>,
    renderer_lost: Cell<bool>,
    browser_lost: Cell<bool>,
    retried: Cell<bool>,
    loading: Cell<bool>,
    visible: Cell<bool>,
    content_started: Cell<bool>,
    background_restored: Cell<bool>,
    conserve: Cell<bool>,
    low_target: Cell<Option<bool>>,
    full: Cell<Option<bool>>,
    action: Cell<Option<BrowserCommand>>,
    popup: RefCell<Option<Url>>,
    bounds: Cell<Option<(i32, i32, i32, i32)>>,
}

impl Drop for Page {
    fn drop(&mut self) {
        if let Some(c) = self.controller.get_mut().take() {
            unsafe {
                let _ = c.Close();
            }
        }
    }
}

impl Page {
    pub(super) fn start(window: &Rc<Window>, url: &Url) -> Option<Rc<Self>> {
        if !matches(url) || !STA.with(|v| *v) {
            return None;
        }
        let hwnd = parent(window)?;
        let profile = crate::browser::data_folder().ok()?.join("WebView2");
        let page = Rc::new(Self {
            window: window.clone(),
            initial: url.clone(),
            controller: RefCell::default(),
            dirty: Cell::default(),
            failed: Cell::default(),
            renderer_lost: Cell::default(),
            browser_lost: Cell::default(),
            retried: Cell::default(),
            loading: Cell::new(true),
            visible: Cell::default(),
            content_started: Cell::default(),
            background_restored: Cell::default(),
            conserve: Cell::new(youtube(url)),
            low_target: Cell::default(),
            full: Cell::default(),
            action: Cell::default(),
            popup: RefCell::default(),
            bounds: Cell::default(),
        });
        let weak = Rc::downgrade(&page);
        // Don't spin a nested message loop while winit is dispatching a tab change.
        unsafe {
            let created =
                CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                    let Some(page) = weak.upgrade() else {
                        return Ok(());
                    };
                    let Some(env) = env.filter(|_| hr.is_ok()) else {
                        page.fail();
                        return Ok(());
                    };
                    let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                        move |hr, c| {
                            if let Some(page) = weak.upgrade() {
                                if let Some(c) = c.filter(|_| hr.is_ok()) {
                                    if let Err(e) = page.attach(c) {
                                        eprintln!("Carbon WebView2: {e}");
                                        page.fail();
                                    }
                                } else {
                                    page.fail();
                                }
                            } else if let Some(c) = c {
                                let _ = c.Close();
                            }
                            Ok(())
                        },
                    ));
                    // Never downgrade a private tab to a regular WebView2 controller.
                    let private = crate::private::is_private();
                    let result = match env.cast::<ICoreWebView2Environment10>() {
                        Ok(env) => (|| -> windows::core::Result<()> {
                            let options = env.CreateCoreWebView2ControllerOptions()?;
                            if private {
                                options.SetIsInPrivateModeEnabled(true)?;
                            }
                            if let Ok(colors) = options.cast::<ICoreWebView2ControllerOptions3>() {
                                let theme =
                                    page.window.theme().unwrap_or(winit::window::Theme::Light);
                                let [r, g, b, _] = crate::strip::colors(theme).front.components;
                                let _ = colors.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                                    A: 255,
                                    R: (r * 255.).round() as u8,
                                    G: (g * 255.).round() as u8,
                                    B: (b * 255.).round() as u8,
                                });
                            }
                            env.CreateCoreWebView2ControllerWithOptions(hwnd, &options, &done)
                        })(),
                        Err(e) if private => Err(e),
                        Err(_) => env.CreateCoreWebView2Controller(hwnd, &done),
                    };
                    if result.is_err() {
                        page.fail();
                    }
                    Ok(())
                }));
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &HSTRING::from(profile.as_os_str()),
                None,
                &created,
            )
            .ok()?;
        }
        Some(page)
    }

    fn changed(&self) {
        self.dirty.set(true);
        self.window.request_redraw();
    }
    fn fail(&self) {
        self.failed.set(true);
        self.changed();
    }
    fn web(&self) -> Option<ICoreWebView2> {
        unsafe { self.controller.borrow().as_ref()?.CoreWebView2().ok() }
    }

    fn attach(self: &Rc<Self>, c: ICoreWebView2Controller) -> windows::core::Result<()> {
        unsafe {
            c.SetIsVisible(false)?;
            let web = c.CoreWebView2()?;
            self.controller.replace(Some(c.clone()));
            let mut token = 0;
            macro_rules! listen {
                ($object:ident, $add:ident, $handler:ident, |$page:ident, $args:ident| $body:block) => {{
                    let weak = Rc::downgrade(self);
                    $object.$add(&$handler::create(Box::new(move |_, $args| {
                        if let Some($page) = weak.upgrade() $body
                        Ok(())
                    })), &mut token)?;
                }};
            }
            listen!(
                web,
                add_SourceChanged,
                SourceChangedEventHandler,
                |p, _args| {
                    p.changed();
                }
            );
            listen!(
                web,
                add_DocumentTitleChanged,
                DocumentTitleChangedEventHandler,
                |p, _args| {
                    p.changed();
                }
            );
            listen!(
                web,
                add_HistoryChanged,
                HistoryChangedEventHandler,
                |p, _args| {
                    p.changed();
                }
            );
            listen!(
                web,
                add_NavigationStarting,
                NavigationStartingEventHandler,
                |p, args| {
                    if let Some(a) = args {
                        let mut raw = PWSTR::null();
                        a.Uri(&mut raw)?;
                        if !Url::parse(&take_pwstr(raw))
                            .is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
                        {
                            a.SetCancel(true)?;
                        } else {
                            p.loading.set(true);
                            p.changed();
                        }
                    }
                }
            );
            // Keep a fresh controller hidden during DNS and the initial blank page.
            // Restore normal document colors once the first DOM is available.
            listen!(
                web,
                add_ContentLoading,
                ContentLoadingEventHandler,
                |p, _args| {
                    p.content_started.set(true);
                    p.changed();
                }
            );
            if let Ok(v2) = web.cast::<ICoreWebView2_2>() {
                listen!(
                    v2,
                    add_DOMContentLoaded,
                    DOMContentLoadedEventHandler,
                    |p, _args| {
                        p.restore_background();
                    }
                );
            }
            listen!(
                web,
                add_NavigationCompleted,
                NavigationCompletedEventHandler,
                |p, _args| {
                    p.content_started.set(true);
                    p.restore_background();
                    p.loading.set(false);
                    p.changed();
                }
            );
            listen!(
                web,
                add_NewWindowRequested,
                NewWindowRequestedEventHandler,
                |p, args| {
                    if let Some(a) = args {
                        a.SetHandled(true)?;
                        let mut user = BOOL::default();
                        a.IsUserInitiated(&mut user)?;
                        if user.as_bool() && p.visible.get() {
                            let mut raw = PWSTR::null();
                            a.Uri(&mut raw)?;
                            p.popup.replace(
                                Url::parse(&take_pwstr(raw))
                                    .ok()
                                    .filter(|u| matches!(u.scheme(), "http" | "https")),
                            );
                            p.changed();
                        }
                    }
                }
            );
            listen!(
                web,
                add_PermissionRequested,
                PermissionRequestedEventHandler,
                |p, args| {
                    if let Some(a) = args {
                        if !p.visible.get()
                            || a.cast::<ICoreWebView2PermissionRequestedEventArgs3>()
                                .and_then(|v| v.SetSavesInProfile(false))
                                .is_err()
                        {
                            a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                        }
                    }
                }
            );
            listen!(
                web,
                add_ProcessFailed,
                ProcessFailedEventHandler,
                |p, args| {
                    if let Some(a) = args {
                        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
                        a.ProcessFailedKind(&mut kind)?;
                        // Defer COM work until WebView2 has returned from the callback.
                        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                            p.browser_lost.set(true);
                            p.changed();
                        } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                            p.renderer_lost.set(true);
                            p.changed();
                        }
                    }
                }
            );
            listen!(
                web,
                add_ContainsFullScreenElementChanged,
                ContainsFullScreenElementChangedEventHandler,
                |p, _args| {
                    let mut full = BOOL::default();
                    if let Some(w) = p.web() {
                        w.ContainsFullScreenElement(&mut full)?;
                        p.full.set(Some(full.as_bool()));
                        p.changed();
                    }
                }
            );
            listen!(
                c,
                add_AcceleratorKeyPressed,
                AcceleratorKeyPressedEventHandler,
                |p, args| {
                    if let Some(a) = args {
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                        a.KeyEventKind(&mut kind)?;
                        if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && p.visible.get() {
                            let mut k = 0;
                            a.VirtualKey(&mut k)?;
                            if let Some(command) = shortcut(
                                k,
                                GetKeyState(0x11) < 0,
                                GetKeyState(0x10) < 0,
                                GetKeyState(0x12) < 0,
                            ) {
                                a.SetHandled(true)?;
                                p.action.set(Some(command));
                                p.changed();
                            }
                        }
                    }
                }
            );
            web.Navigate(&HSTRING::from(self.initial.as_str()))?;
        }
        self.changed();
        Ok(())
    }

    fn restore_background(&self) {
        if self.background_restored.replace(true) {
            return;
        }
        if let Some(c) = self.controller.borrow().as_ref()
            && let Ok(colors) = c.cast::<ICoreWebView2Controller2>()
        {
            unsafe {
                let _ = colors.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                    A: 255,
                    R: 255,
                    G: 255,
                    B: 255,
                });
            }
        }
    }

    fn display(&self, active: bool, bounds: (i32, i32, i32, i32)) {
        let show = active && self.content_started.get();
        // Skip COM AddRef/Release on unchanged tabs. Hidden tabs only need
        // updated bounds when they are shown again.
        let low = !active || self.conserve.get();
        let resize = active && self.bounds.get() != Some(bounds);
        if !resize && self.visible.get() == show && self.low_target.get() == Some(low) {
            return;
        }
        let Some(c) = self.controller.borrow().clone() else {
            return;
        };
        unsafe {
            if resize {
                let (left, top, right, bottom) = bounds;
                if c.SetBounds(RECT {
                    left,
                    top,
                    right,
                    bottom,
                })
                .is_err()
                {
                    return;
                }
                self.bounds.set(Some(bounds));
            }
            if self.visible.get() != show {
                if c.SetIsVisible(show).is_err() {
                    return;
                }
                self.visible.set(show);
            }
            // Apply on first display too, including tabs first loaded in the background.
            if self.low_target.get() != Some(low) {
                if let Some(web) = self.web().and_then(|w| w.cast::<ICoreWebView2_19>().ok()) {
                    if web
                        .SetMemoryUsageTargetLevel(if low {
                            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                        } else {
                            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                        })
                        .is_err()
                    {
                        return;
                    }
                }
                self.low_target.set(Some(low));
            }
        }
    }
    pub(super) fn load_url(&self, url: &Url) -> bool {
        self.retried.set(false);
        self.web()
            .is_some_and(|web| unsafe { web.Navigate(&HSTRING::from(url.as_str())).is_ok() })
    }
    pub(crate) fn can_go(&self, forward: bool) -> bool {
        let Some(w) = self.web() else { return false };
        let mut yes = BOOL::default();
        unsafe {
            let _ = if forward {
                w.CanGoForward(&mut yes)
            } else {
                w.CanGoBack(&mut yes)
            };
        }
        yes.as_bool()
    }
    pub(crate) fn navigate(&self, forward: bool) {
        if let Some(w) = self.web() {
            unsafe {
                let _ = if forward { w.GoForward() } else { w.GoBack() };
            }
        }
    }
    pub(crate) fn reload(&self) {
        if let Some(w) = self.web() {
            unsafe {
                self.retried.set(false);
                let _ = w.Reload();
            }
        }
    }
    pub(crate) fn focus_bar(&self) {
        if let Some(hwnd) = parent(&self.window) {
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
    }
}

impl Tabs {
    pub(crate) fn enable_webview(enabled: bool) {
        ENABLED.with(|v| v.set(enabled));
    }
    pub(crate) fn compat(&self) -> Option<Rc<Page>> {
        self.tabs.borrow().get(self.active.get())?.compat.clone()
    }
    pub(crate) fn switch_engine(&self) {
        if let Some(url) = self
            .url()
            .filter(|u| matches!(u.scheme(), "http" | "https"))
        {
            self.load_in(url, self.compat().is_none());
        }
    }
    pub(crate) fn fit_compat(&self, visible: bool) {
        let size = self.window.inner_size();
        let bounds = (
            self.side_width() as i32,
            self.strip_height() as i32,
            size.width as i32,
            size.height as i32,
        );
        for (index, tab) in self.tabs.borrow().iter().enumerate() {
            if let Some(p) = &tab.compat {
                p.display(
                    visible
                        && index == self.active.get()
                        && bounds.2 > bounds.0
                        && bounds.3 > bounds.1,
                    bounds,
                );
            }
        }
    }
    pub(crate) fn update_compat(&self) -> Option<BrowserCommand> {
        let link = self
            .tabs
            .borrow_mut()
            .get_mut(self.active.get())
            .and_then(|t| t.compat_link.take());
        if let Some(url) = link {
            self.load(url);
        }
        let mut action = None;
        let mut popup = None;
        let mut full = None;
        let mut fallback = Vec::new();
        let mut recovery = Vec::new();
        for (index, tab) in self.tabs.borrow_mut().iter_mut().enumerate() {
            let Some(p) = &tab.compat else { continue };
            if !p.dirty.take() {
                continue;
            }
            self.is_changed.set(true);
            if p.browser_lost.get() || p.renderer_lost.take() {
                recovery.push((index, p.clone()));
                continue;
            }
            if p.failed.get() {
                fallback.push((index, tab.url.clone().unwrap_or_else(|| p.initial.clone())));
                continue;
            }
            // Never replay stale actions after returning to a background tab.
            let pending = (p.action.take(), p.popup.take(), p.full.take());
            if self.active.get() == index {
                (action, popup, full) = pending;
            }
            let Some(w) = p.web() else { continue };
            tab.is_loading = p.loading.get();
            let mut source = PWSTR::null();
            let mut title = PWSTR::null();
            unsafe {
                if w.Source(&mut source).is_ok()
                    && let Ok(url) = Url::parse(&take_pwstr(source))
                    && matches!(url.scheme(), "http" | "https")
                {
                    p.conserve.set(youtube(&url));
                    tab.url = Some(url);
                }
                if w.DocumentTitle(&mut title).is_ok() {
                    tab.title = take_pwstr(title);
                }
            }
            if !tab.is_loading
                && let Some(url) = tab.url.clone()
            {
                tab.has_page = true;
                if !crate::private::is_private()
                    && tab.noted.as_ref().is_none_or(|(last, _)| last != &url)
                {
                    tab.noted = Some((url.clone(), Instant::now()));
                    self.seen.borrow_mut().push(Seen::Visit {
                        url,
                        title: tab.title.clone(),
                        about: String::new(),
                        is_typed: std::mem::take(&mut tab.is_chosen),
                    });
                }
            }
        }
        // Reload the existing controller once to keep profile, history and origin
        // intact. A second failure waits for a manual retry instead of looping.
        for (index, p) in recovery {
            if index == self.active.get() {
                self.set_fullscreen(false);
            }
            let recovered = !p.browser_lost.get()
                && !p.retried.replace(true)
                && p.web().is_some_and(|w| unsafe { w.Reload().is_ok() });
            if !recovered {
                let mut tabs = self.tabs.borrow_mut();
                let tab = &mut tabs[index];
                tab.compat = None;
                tab.title = "This page crashed. Reload it to try again.".into();
                tab.is_loading = false;
                tab.has_page = false;
                tab.icon = None;
                self.is_switched.set(true);
            }
        }
        for (index, url) in fallback {
            let page = self.new_page(url);
            if self.active.get() != index {
                page.hide();
            }
            let mut tabs = self.tabs.borrow_mut();
            tabs[index].compat = None;
            tabs[index].webview = Some(page);
        }
        if let Some(full) = full {
            self.set_fullscreen(full);
        }
        if let Some(url) = popup {
            self.open(Some(url), true);
        }
        action
    }
}
