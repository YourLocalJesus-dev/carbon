#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

// Integration follows Servo 0.9's winit_minimal example (MPL-2.0).
// https://github.com/servo/servo/blob/v0.9.0/components/servo/examples/winit_minimal.rs
use euclid::Scale;
use servo::{
    DevicePoint, EventLoopWaker, InputEvent, Modifiers, MouseButtonAction, MouseButtonEvent,
    MouseMoveEvent, RenderingContext, Servo, ServoBuilder, WebView, WebViewBuilder,
    WebViewDelegate, WheelDelta, WheelEvent, WheelMode, WindowRenderingContext,
};
use std::rc::Rc;
use std::time::{Duration, Instant};
use url::Url;
use winit::event_loop::ControlFlow;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    raw_window_handle::{HasDisplayHandle, HasWindowHandle},
    window::{Window, WindowId},
};

#[path = "../../windows-ui/bar.rs"]
mod bar;
mod controls;
mod downloads;
use session::{Saved, Session, Snapshot};
#[cfg(test)]
mod smoke;
use bar::*;
use carbon_core::{library, session, settings};
use library::Library;
use servo::WebViewId;
use winit::dpi::LogicalSize;
use winit::platform::windows::{EventLoopBuilderExtWindows, WindowAttributesExtWindows};

#[derive(Debug)]
enum Action {
    Wake,
    Popup,
    PageFull(WebViewId, bool),
    Crashed(WebViewId),
    Downloaded(usize, Result<(), String>),
    Control,
    Matches(WebViewId, String, String),
    Command(usize),
    Report(u64, String),
    Changed(WebViewId, Option<Url>),
}
#[derive(Clone)]
struct Wake(
    EventLoopProxy<Action>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
);
impl EventLoopWaker for Wake {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        // One event drains all queued Servo work, including bursts from many tabs.
        if !self.1.swap(true, std::sync::atomic::Ordering::AcqRel) {
            let _ = self.0.send_event(Action::Wake);
        }
    }
}
struct Surface {
    active: std::cell::Cell<Option<WebViewId>>,
    controls: std::cell::RefCell<Vec<(WebViewId, servo::EmbedderControl)>>,
    pending: std::cell::RefCell<Vec<WebView>>,
    context: Rc<WindowRenderingContext>,
    window: Window,
    proxy: EventLoopProxy<Action>,
}
impl WebViewDelegate for Surface {
    // This Servo callback lacks the requesting frame origin. Never grant
    // a subframe permission based on the top-level tab's address.
    fn request_permission(&self, _: WebView, request: servo::PermissionRequest) {
        request.deny();
    }
    fn show_embedder_control(&self, v: WebView, control: servo::EmbedderControl) {
        if matches!(
            control,
            servo::EmbedderControl::InputMethod(_) | servo::EmbedderControl::Tooltip(_)
        ) {
            return;
        }
        self.controls.borrow_mut().push((v.id(), control));
        let _ = self.proxy.send_event(Action::Control);
    }
    fn request_create_new(&self, parent: WebView, request: servo::CreateNewWebViewRequest) {
        if self.pending.borrow().is_empty() {
            let view = request
                .builder(self.context.clone())
                .delegate(parent.delegate())
                .build();
            self.pending.borrow_mut().push(view);
            let _ = self.proxy.send_event(Action::Popup);
        }
    }
    fn notify_history_changed(&self, v: WebView, _: Vec<Url>, _: usize) {
        let _ = self.proxy.send_event(Action::Changed(v.id(), None));
    }
    fn notify_url_changed(&self, v: WebView, url: Url) {
        let _ = self.proxy.send_event(Action::Changed(v.id(), Some(url)));
    }
    fn notify_page_title_changed(&self, v: WebView, _: Option<String>) {
        let _ = self.proxy.send_event(Action::Changed(v.id(), None));
    }
    fn notify_fullscreen_state_changed(&self, v: WebView, full: bool) {
        let _ = self.proxy.send_event(Action::PageFull(v.id(), full));
    }
    fn notify_crashed(&self, v: WebView, _: String, _: Option<String>) {
        let _ = self.proxy.send_event(Action::Crashed(v.id()));
    }
    fn notify_new_frame_ready(&self, v: WebView) {
        if self.active.get() == Some(v.id()) && !v.animating() {
            self.window.request_redraw();
        }
    }
}
struct State {
    session: Session,
    saved: Snapshot,
    crashed: std::collections::HashSet<WebViewId>,
    muted: std::collections::HashSet<WebViewId>,
    page_full: bool,
    downloads: Vec<(std::path::PathBuf, String)>,
    // Deferred tabs own only their entry in saved.tabs.
    tabs: Vec<Option<WebView>>,
    closed: Vec<Url>,
    active: usize,
    engine: Servo,
    surface: Rc<Surface>,
    bar: Bar,
    parent: Window,
    cursor: DevicePoint,
    home: Url,
    marks: Library,
    history: Library,
    mods: winit::keyboard::ModifiersState,
}
impl State {
    fn view(&self) -> &WebView {
        self.tabs[self.active]
            .as_ref()
            .expect("active tab is loaded")
    }
    fn refresh(&self, address: bool) {
        let title = |i: usize| {
            let v = &self.tabs[i];
            let Some(v) = v else {
                return self.saved.tabs[i]
                    .url
                    .as_ref()
                    .and_then(Url::host_str)
                    .unwrap_or("New tab")
                    .to_owned();
            };
            if self.crashed.contains(&v.id()) {
                return "Crashed - F5".into();
            }
            let title = v
                .page_title()
                .filter(|t| !t.is_empty())
                .or_else(|| v.url().and_then(|u| u.host_str().map(str::to_owned)))
                .unwrap_or_else(|| "New tab".into());
            if self.muted.contains(&v.id()) {
                format!("Muted | {title}")
            } else {
                title
            }
        };
        let url = self.view().url();
        let shown = url.as_ref().filter(|u| library::safe(u));
        if address {
            self.bar.set(
                url.as_ref()
                    .and_then(|u| self.bar.settings.address(u))
                    .or_else(|| shown.map(Url::as_str))
                    .unwrap_or(""),
            )
        }
        self.parent.set_title(&format!(
            "Carbon{} — {}",
            self.bar.profile_label,
            shown.and_then(Url::host_str).unwrap_or("New tab")
        ));
        self.bar
            .navigation(self.view().can_go_back(), self.view().can_go_forward());
        self.bar.update(
            self.tabs.len(),
            self.active,
            shown.is_some_and(|u| self.marks.items.contains(u)),
            title,
        );
    }
    fn open(&mut self) {
        self.open_url(self.home.clone());
    }
    fn open_url(&mut self, url: Url) {
        let home = url == self.home;
        self.saved.tabs.push(Saved {
            url: Some(url.clone()).filter(library::safe),
            muted: false,
        });
        let view = self.create_view(url);
        self.tabs.push(Some(view));
        self.select(self.tabs.len() - 1);
        if home {
            self.bar.edit()
        }
    }
    fn create_view(&self, url: Url) -> WebView {
        WebViewBuilder::new(&self.engine, self.surface.context.clone())
            .delegate(self.surface.clone())
            .url(url)
            .hidpi_scale_factor(Scale::new(self.parent.scale_factor() as f32))
            .build()
    }
    fn checkpoint(&mut self, clean: bool) {
        self.saved.active = self.active;
        self.session.save(&self.saved, clean);
        if self.session.failed {
            self.parent.set_title("Carbon — could not save session")
        }
    }
    fn leave_full(&mut self) {
        if self.page_full && self.active < self.tabs.len() {
            self.view().exit_fullscreen();
        }
        self.page_full = false;
        self.bar.set_full(&self.parent, false);
    }
    fn replace(&mut self, i: usize, failed: bool) {
        let old = self.tabs[i].as_ref().unwrap().id();
        let url = if failed {
            Url::parse("data:text/html,<h1>Tab%20stopped</h1><p>Press%20F5%20to%20retry.</p>")
                .unwrap()
        } else {
            self.saved.tabs[i]
                .url
                .clone()
                .unwrap_or_else(|| self.home.clone())
        };
        let view = self.create_view(url);
        self.crashed.remove(&old);
        self.muted.remove(&old);
        if failed {
            self.crashed.insert(view.id());
        }
        self.tabs[i] = Some(view);
        if i == self.active {
            self.select(i)
        } else {
            self.tabs[i].as_ref().unwrap().hide();
            self.refresh(false);
        }
    }
    fn select(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if self.bar.full {
            self.leave_full();
        }
        self.bar.close_dock(&self.parent);
        if i != self.active && self.active < self.tabs.len() {
            self.view().set_focused(false);
            self.view().hide();
        }
        if self.bar.finding {
            self.bar.show_find(&self.parent, false);
        }
        self.active = i;
        if self.tabs[i].is_none() {
            let url = self.saved.tabs[i]
                .url
                .clone()
                .unwrap_or_else(|| self.home.clone());
            self.tabs[i] = Some(self.create_view(url));
        }
        self.surface.active.set(Some(self.view().id()));
        self.view().resize(self.surface.window.inner_size());
        self.view().show();
        self.view().set_focused(true);
        self.bar.focus();
        self.refresh(true);
        self.surface.window.request_redraw();
        self.checkpoint(false);
    }
    fn navigate(&self, url: Url) {
        self.bar.focus();
        self.bar.set(if library::safe(&url) {
            url.as_str()
        } else {
            ""
        });
        self.view().load(url);
    }
    fn unload_background(&mut self) {
        for (i, slot) in self.tabs.iter_mut().enumerate() {
            if i != self.active && self.saved.tabs[i].url.is_some() {
                if let Some(tab) = slot.take() {
                    self.crashed.remove(&tab.id());
                    self.muted.remove(&tab.id());
                }
            }
        }
        self.refresh(false);
    }
    fn command(&mut self, id: usize) {
        if self.bar.full
            && matches!(
                id,
                ADDRESS
                    | FIND
                    | MATCH_NEXT
                    | MATCH_PREV
                    | CLOSE
                    | HOME
                    | CLEAR_DATA
                    | UNLOAD
                    | TOOLS..=TABS | ENGINE_TOOLS | DUPLICATE | SETTINGS | SIDEBAR
            )
        {
            self.leave_full();
            self.refresh(false);
        }
        match id {
            CLOSE_SLOT..=LAST_SLOT => {
                let index = self.bar.index(TAB + id - CLOSE_SLOT, self.active);
                if index >= self.tabs.len() {
                    return;
                }
                if index == self.active {
                    return self.command(CLOSE);
                }
                // Closing a restored background tab must never instantiate it.
                let removed = self.tabs.remove(index);

                if let Some(v) = removed {
                    self.muted.remove(&v.id());
                    self.crashed.remove(&v.id());
                }
                let saved = self.saved.tabs.remove(index);
                if let Some(u) = &saved.url {
                    if self.closed.len() >= 20 {
                        self.closed.remove(0);
                    }
                    self.closed.push(u.clone());
                }
                if index < self.active {
                    self.active -= 1;
                }
                self.checkpoint(false);
                if self.bar.dock.mode == TABS {
                    self.command(FILTER);
                    return;
                }
                return self.refresh(false);
            }
            MOVE_LEFT | MOVE_RIGHT => {
                let target = if id == MOVE_LEFT {
                    self.active.saturating_sub(1)
                } else {
                    (self.active + 1).min(self.tabs.len() - 1)
                };
                self.tabs.swap(self.active, target);
                self.saved.tabs.swap(self.active, target);
                self.active = target;
                self.checkpoint(false);
                if self.bar.dock.mode == TABS {
                    self.command(FILTER);
                    return;
                }
                self.refresh(true);
                return;
            }
            DUPLICATE => {
                self.open_url(
                    self.view()
                        .url()
                        .filter(|u| library::safe(u) || self.bar.settings.address(u).is_some())
                        .unwrap_or_else(|| self.home.clone()),
                );
                return;
            }
            ENGINE_TOOLS => {
                self.bar.information("Use F12 for Carbon DevTools. Extended engine tools are available in Compatibility.");
                return;
            }
            TOOLS..=TABS | RUN | FILTER | DISMISS => {
                let tab_list = &self.tabs;
                let saved = &self.saved.tabs;
                let request = self.bar.tools(&self.parent, id, tab_list.len(), |i| {
                    let title = tab_list[i]
                        .as_ref()
                        .and_then(|v| v.page_title())
                        .unwrap_or_else(|| {
                            saved[i]
                                .url
                                .as_ref()
                                .and_then(Url::host_str)
                                .unwrap_or("New tab")
                                .into()
                        });
                    format!(
                        "{}    {}",
                        title,
                        saved[i].url.as_ref().map(Url::as_str).unwrap_or("")
                    )
                });
                self.view().resize(self.surface.window.inner_size());
                match request {
                    Request::Select(i) => self.select(i),
                    Request::Inspect(ticket, script) => {
                        let p = self.surface.proxy.clone();
                        self.view().evaluate_javascript(script, move |result| {
                            let value = if let Ok(servo::JSValue::String(s)) = result {
                                s
                            } else {
                                String::new()
                            };
                            let _ = p.send_event(Action::Report(ticket, value));
                        });
                    }
                    Request::Done => {}
                }
                self.refresh(false);
                self.surface.window.request_redraw();
                return;
            }
            SETTINGS => {
                let u = self.bar.settings.resolve("carbon://settings").unwrap();
                self.open_url(u);
                return;
            }
            SIDEBAR | RESTYLE => {
                self.bar.sidebar(&self.parent, id == SIDEBAR);
                self.refresh(false);
                if id == RESTYLE {
                    return;
                }
            }
            UNLOAD => {
                if self.bar.confirm_unload() {
                    self.unload_background();
                }
            }
            CLEAR_DATA => {
                if self.bar.confirm_clear(false) {
                    self.closed.clear();
                    if self.history.clear().is_err() {
                        self.bar.error("Could not clear history.");
                    }
                }
            }
            MUTE => {
                let v = self.view().id();
                let mute = if self.muted.remove(&v) {
                    false
                } else {
                    self.muted.insert(v);
                    true
                };
                self.view().evaluate_javascript(
                    format!("document.querySelectorAll('audio,video').forEach(m=>m.muted={mute})"),
                    |_| {},
                );
                self.refresh(false);
            }
            RELOAD if self.crashed.contains(&self.view().id()) => {
                self.replace(self.active, false);
                return;
            }
            FIND | MATCH_NEXT | MATCH_PREV | SEARCH | END_FIND => {
                controls::find(self, id);
                return;
            }
            NUMBER..=LAST => {
                self.select(if id == LAST {
                    self.tabs.len() - 1
                } else {
                    id - NUMBER
                });
                return;
            }
            GO_NEW => {
                match self.bar.settings.resolve(&self.bar.text()) {
                    Ok(u) => self.open_url(u),
                    Err(e) => self.bar.error(e),
                }
                return;
            }
            SAVE_AS => {
                if let Some(url) = self.view().url().filter(library::safe) {
                    downloads::start(self, url);
                }
                return;
            }
            DOWNLOADS => {
                let msg = if self.downloads.is_empty() {
                    "No downloads yet. Right-click a public link and choose Save link as."
                        .to_owned()
                } else {
                    self.downloads
                        .iter()
                        .rev()
                        .take(12)
                        .map(|(path, status)| format!("{} — {status}", path.display()))
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                self.bar.information(&msg);
                return;
            }
            PRINT => {
                self.bar
                    .error("Printing is available in Carbon Compatibility.");
                return;
            }
            OPEN_EXTERNAL => {
                if let Some(url) = self.view().url() {
                    self.bar.open_external(&url);
                }
                return;
            }
            PREVIOUS => {
                self.select((self.active + self.tabs.len() - 1) % self.tabs.len());
                return;
            }
            REOPEN => {
                if let Some(u) = self.closed.pop() {
                    self.open_url(u)
                }
                return;
            }
            FULLSCREEN | LEAVE_FULL => {
                if self.bar.full {
                    self.leave_full()
                } else if id == FULLSCREEN {
                    self.bar.set_full(&self.parent, true)
                }
                self.refresh(false);
            }
            ZOOM_IN | ZOOM_OUT | ZOOM_RESET => self
                .view()
                .set_page_zoom(zoom(self.view().page_zoom() as f64, id) as f32),
            NEW => {
                self.open();
                return;
            }
            CLOSE => {
                if let Some(u) = self.view().url().filter(library::safe) {
                    if self.closed.len() >= 20 {
                        self.closed.remove(0);
                    }
                    self.closed.push(u);
                }
                let i = self.active;
                self.view().hide();
                let tab = self.tabs.remove(i).unwrap();
                self.crashed.remove(&tab.id());
                self.muted.remove(&tab.id());
                self.saved.tabs.remove(i);
                self.active = usize::MAX;
                if self.tabs.is_empty() {
                    self.open()
                } else {
                    self.select(i.min(self.tabs.len() - 1))
                }
                return;
            }
            NEXT => {
                self.select((self.active + 1) % self.tabs.len());
                return;
            }
            TAB.. => {
                self.select(self.bar.index(id, self.active));
                return;
            }
            ADDRESS => {
                self.bar.edit();
                return;
            }
            CANCEL => {
                self.refresh(true);
            }
            GO => {
                match self.bar.settings.resolve(&self.bar.text()) {
                    Ok(u) => self.navigate(u),
                    Err(e) => {
                        self.bar.error(e);
                        self.bar.edit();
                    }
                }
                return;
            }
            RELOAD => self.view().reload(),
            HOME => self.navigate(self.home.clone()),
            BACK => {
                self.view().go_back(1);
            }
            FORWARD => {
                self.view().go_forward(1);
            }
            STAR => {
                if let Some(url) = self.view().url().filter(library::safe) {
                    if self.marks.toggle(url).is_err() {
                        self.bar.error("Could not save bookmarks.")
                    }
                    self.refresh(false);
                } else {
                    self.bar.error("Open a website before saving it.")
                }
            }
            MARKS | HISTORY => {
                let list = if id == MARKS {
                    &self.marks.items
                } else {
                    &self.history.items
                };
                let choice = self.bar.menu(id, list);
                if choice == 1 {
                    self.closed.clear();
                    if self.history.clear().is_err() {
                        self.bar.error("Could not clear history.")
                    }
                } else if choice >= 2 {
                    if let Some(url) = list.get(choice as usize - 2) {
                        self.navigate(url.clone());
                    }
                }
            }
            _ => {}
        }
        self.bar.focus();
    }
}
struct Browser {
    next_frame: Option<Instant>,
    wake: Wake,
    home: Url,
    state: Option<State>,
    profile: std::path::PathBuf,
}
impl ApplicationHandler<Action> for Browser {
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(s) = &self.state else { return };
        // Servo needs a heartbeat for requestAnimationFrame, even without OS input.
        // Keep the deadline across unrelated events so input cannot starve animation.
        if s.view().animating() && !s.parent.is_minimized().unwrap_or(false) {
            let now = Instant::now();
            let deadline = self.next_frame.get_or_insert(now);
            if now >= *deadline {
                s.engine.spin_event_loop();
                // Servo dispatches animation callbacks during paint. Windows can
                // coalesce WM_PAINT while an input stream is still arriving.
                if s.view().animating() {
                    s.view().paint();
                    s.surface.context.present();
                }
                *deadline = now + Duration::from_nanos(1_000_000_000 / 60);
            }
            events.set_control_flow(ControlFlow::WaitUntil(*deadline));
        } else {
            self.next_frame = None;
            events.set_control_flow(ControlFlow::Wait);
        }
    }
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let parent = events
            .create_window(
                Window::default_attributes()
                    .with_title("Carbon")
                    .with_visible(!cfg!(test))
                    .with_clip_children(true)
                    .with_inner_size(LogicalSize::new(1100, 760))
                    .with_min_inner_size(LogicalSize::new(680, 320)),
            )
            .unwrap();
        // SAFETY: the parent stays alive until the page and rendering context drop.
        let attrs = unsafe {
            Window::default_attributes()
                .with_parent_window(Some(parent.window_handle().unwrap().as_raw()))
        };
        let window = events
            .create_window(attrs.with_decorations(false).with_resizable(false))
            .unwrap();
        let bar = Bar::new(&parent, &window, self.wake.0.clone(), &self.profile);
        let context = Rc::new(
            WindowRenderingContext::new(
                events.display_handle().unwrap(),
                window.window_handle().unwrap(),
                window.inner_size(),
            )
            .unwrap(),
        );
        context.make_current().unwrap();
        let mut preferences = servo::Preferences::default();
        preferences.dom_intersection_observer_enabled = true;
        preferences.dom_web_animations_enabled = true;
        preferences.dom_webgl2_enabled = true;
        let engine = ServoBuilder::default()
            .preferences(preferences)
            .event_loop_waker(Box::new(self.wake.clone()))
            .build();
        let surface = Rc::new(Surface {
            active: Default::default(),
            controls: Default::default(),
            pending: Default::default(),
            window,
            context,
            proxy: self.wake.0.clone(),
        });
        let (session, previous) =
            Session::start_with_policy(&self.profile, bar.settings.options.restore(), |n| {
                bar.recover(n)
            });
        let mut state = State {
            session,
            saved: previous,
            crashed: Default::default(),
            muted: Default::default(),
            page_full: false,
            downloads: vec![],
            parent,
            bar,
            engine,
            surface,
            home: self.home.clone(),
            cursor: DevicePoint::default(),
            tabs: vec![],
            closed: vec![],
            active: 0,
            marks: Library::open(self.profile.join("bookmarks.txt"))
                .expect("Cannot read bookmarks"),
            history: Library::open(self.profile.join("history.txt")).expect("Cannot read history"),
            mods: Default::default(),
        };
        state.tabs.resize_with(state.saved.tabs.len(), || None);
        state.active = usize::MAX;
        if !state.tabs.is_empty() {
            state.select(state.saved.active);
        }
        if let Some(url) = std::env::args()
            .nth(1)
            .and_then(|v| Url::parse(&v).ok())
            .filter(library::safe)
        {
            state.open_url(url);
        } else if state.tabs.is_empty() {
            state.open();
        }
        self.state = Some(state);
    }
    fn user_event(&mut self, _events: &ActiveEventLoop, event: Action) {
        let Some(s) = &mut self.state else { return };
        match event {
            Action::Wake => {
                self.wake.1.swap(false, std::sync::atomic::Ordering::AcqRel);
            }
            Action::Downloaded(i, result) => {
                if let Some((path, status)) = s.downloads.get_mut(i) {
                    *status = match result {
                        Ok(()) => "Saved".into(),
                        Err(e) => format!("Failed — {e}"),
                    };
                    s.bar.information(&format!("{}\n{status}", path.display()));
                }
            }
            Action::PageFull(id, full) => {
                if s.view().id() == id && full != s.page_full {
                    s.page_full = full;
                    s.bar.set_full(&s.parent, full);
                    s.refresh(false);
                }
            }
            Action::Crashed(id) => {
                if let Some(i) = s
                    .tabs
                    .iter()
                    .position(|v| v.as_ref().is_some_and(|t| t.id() == id))
                {
                    if !s.crashed.contains(&id) {
                        s.replace(i, true);
                    }
                }
            }
            Action::Popup => {
                let pending = s.surface.pending.take();
                for v in pending {
                    v.set_hidpi_scale_factor(Scale::new(s.parent.scale_factor() as f32));
                    s.saved.tabs.push(Saved::default());
                    s.tabs.push(Some(v));
                    s.select(s.tabs.len() - 1);
                }
            }
            Action::Report(ticket, value) => s.bar.report(ticket, &value),
            Action::Matches(tab, term, status) => {
                if s.bar.finding && s.view().id() == tab && s.bar.input(TERM) == term {
                    s.bar.status(&status)
                }
            }
            Action::Control => {
                if cfg!(test) {
                    return;
                }
                let requests = s.surface.controls.take();
                for (tab, c) in requests {
                    if tab == s.view().id() {
                        controls::show(s, c)
                    }
                }
            }
            Action::Command(id) => s.command(id),
            Action::Changed(id, url) => {
                let Some(i) = s
                    .tabs
                    .iter()
                    .position(|v| v.as_ref().is_some_and(|t| t.id() == id))
                else {
                    return;
                };
                let view = s.tabs[i].as_ref().unwrap().clone();
                if let Some(title) = view.page_title().filter(|t| t.starts_with("Carbon:")) {
                    if let Some(source) = view.url() {
                        if let Some(target) = s.bar.settings.link(&source, &title) {
                            view.load(target);
                            return;
                        }
                        let old = s.bar.settings.options;
                        if let Some(script) = s.bar.settings_event(&s.parent, &source, &title) {
                            if old != s.bar.settings.options && s.home.scheme() == "data" {
                                s.home = settings::data(&s.bar.settings.options.home());
                            }
                            view.evaluate_javascript(script, |_| {});
                        }
                    }
                }
                if let Some(u) = &url {
                    if library::safe(u) || *u == s.home || s.bar.settings.address(u).is_some() {
                        s.crashed.remove(&id);
                        s.muted.remove(&id);
                        let next = Some(u).filter(|u| library::safe(u));
                        if s.saved.tabs[i].url.as_ref() != next {
                            s.saved.tabs[i].url = next.cloned();
                            s.checkpoint(false);
                        }
                    }
                }
                if url.is_some() && id == s.view().id() {
                    s.bar.invalidate_report();
                }
                if s.bar.finding && url.is_some() && id == s.view().id() {
                    s.bar.show_find(&s.parent, false);
                }
                let address = id == s.view().id() && url.is_some() && !s.bar.editing();
                if let Some(u) = url {
                    if s.history.visit(u).is_err() {
                        s.bar.error("Could not save history.")
                    }
                }
                s.refresh(address);
            }
        }
        s.engine.spin_event_loop();
    }
    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(s) = &mut self.state else { return };
        if id == s.parent.id() {
            match event {
                WindowEvent::CloseRequested => {
                    s.checkpoint(true);
                    self.state.take();
                    events.exit();
                }
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    s.bar.layout(&s.parent);
                    s.refresh(false);
                }
                _ => {}
            }
            return;
        }
        let view = s.tabs[s.active].as_ref().unwrap();
        match event {
            WindowEvent::Focused(f) => view.set_focused(f),
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => view.resize(size),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                for v in s.tabs.iter().flatten() {
                    v.set_hidpi_scale_factor(Scale::new(scale_factor as f32))
                }
            }
            WindowEvent::RedrawRequested => {
                view.paint();
                s.surface.context.present();
            }
            WindowEvent::ModifiersChanged(m) => s.mods = m.state(),
            WindowEvent::KeyboardInput { event, .. } => {
                let key = match event.logical_key {
                    Key::Character(t) => servo::Key::Character(t.to_string()),
                    Key::Named(n) => servo::Key::Named(match n {
                        NamedKey::Enter => servo::NamedKey::Enter,
                        NamedKey::Backspace => servo::NamedKey::Backspace,
                        NamedKey::Tab => servo::NamedKey::Tab,
                        NamedKey::Delete => servo::NamedKey::Delete,
                        NamedKey::Escape => servo::NamedKey::Escape,
                        NamedKey::Home => servo::NamedKey::Home,
                        NamedKey::End => servo::NamedKey::End,
                        NamedKey::PageUp => servo::NamedKey::PageUp,
                        NamedKey::PageDown => servo::NamedKey::PageDown,
                        NamedKey::ArrowLeft => servo::NamedKey::ArrowLeft,
                        NamedKey::ArrowRight => servo::NamedKey::ArrowRight,
                        NamedKey::ArrowUp => servo::NamedKey::ArrowUp,
                        NamedKey::ArrowDown => servo::NamedKey::ArrowDown,
                        NamedKey::Space => return send_space(view, event.state),
                        _ => return,
                    }),
                    _ => return,
                };
                let mut mods = Modifiers::default();
                if s.mods.control_key() {
                    mods |= Modifiers::CONTROL;
                }
                if s.mods.shift_key() {
                    mods |= Modifiers::SHIFT;
                }
                if s.mods.alt_key() {
                    mods |= Modifiers::ALT;
                }
                view.notify_input_event(InputEvent::Keyboard(
                    servo::KeyboardEvent::new_without_event(
                        key_state(event.state),
                        key,
                        servo::Code::Unidentified,
                        servo::Location::Standard,
                        mods,
                        event.repeat,
                        false,
                    ),
                ));
            }
            WindowEvent::MouseInput {
                button: MouseButton::Back,
                state: ElementState::Pressed,
                ..
            } => {
                view.go_back(1);
            }
            WindowEvent::MouseInput {
                button: MouseButton::Forward,
                state: ElementState::Pressed,
                ..
            } => {
                view.go_forward(1);
            }
            WindowEvent::CursorMoved { position, .. } => {
                s.cursor = DevicePoint::new(position.x as f32, position.y as f32);
                view.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(
                    s.cursor.into(),
                )));
            }
            WindowEvent::MouseInput {
                button: button @ (MouseButton::Left | MouseButton::Middle | MouseButton::Right),
                state,
                ..
            } => {
                if state == ElementState::Pressed {
                    s.bar.focus();
                }
                let action = if state == ElementState::Pressed {
                    MouseButtonAction::Down
                } else {
                    MouseButtonAction::Up
                };
                view.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                    action,
                    match button {
                        MouseButton::Right => servo::MouseButton::Secondary,
                        MouseButton::Middle => servo::MouseButton::Auxiliary,
                        _ => servo::MouseButton::Primary,
                    },
                    s.cursor.into(),
                )));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y, mode) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        let line = 80.0 * s.parent.scale_factor();
                        (x as f64 * line, y as f64 * line, WheelMode::DeltaPixel)
                    }
                    MouseScrollDelta::PixelDelta(p) => (p.x, p.y, WheelMode::DeltaPixel),
                };
                view.notify_input_event(InputEvent::Wheel(WheelEvent::new(
                    WheelDelta { x, y, z: 0., mode },
                    s.cursor.into(),
                    if s.mods.shift_key() {
                        Modifiers::SHIFT
                    } else {
                        Modifiers::default()
                    },
                )));
            }
            _ => {}
        }

        s.engine.spin_event_loop();
    }
}
fn key_state(s: ElementState) -> servo::KeyState {
    if s == ElementState::Pressed {
        servo::KeyState::Down
    } else {
        servo::KeyState::Up
    }
}
fn send_space(v: &WebView, s: ElementState) {
    v.notify_input_event(InputEvent::Keyboard(
        servo::KeyboardEvent::from_state_and_key(key_state(s), servo::Key::Character(" ".into())),
    ));
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .unwrap();
    let profile = std::path::PathBuf::from(
        std::env::var_os("LOCALAPPDATA").ok_or("Missing profile directory")?,
    )
    .join("Carbon");
    let profile = library::profile(profile)?;
    std::fs::create_dir_all(&profile)?;
    let home = settings::data(&settings::Settings::read(&profile).home());
    let mut builder = EventLoop::<Action>::with_user_event();
    builder.with_msg_hook(|ptr| unsafe { bar::hook(ptr) });
    let events = builder.build()?;
    let mut app = Browser {
        next_frame: None,
        wake: Wake(events.create_proxy(), Default::default()),
        home,
        state: None,
        profile,
    };
    events.run_app(&mut app)?;
    Ok(())
}
