// Microsoft Edge WebView2. All COM calls run on the window STA.
use super::super::shortcuts::shortcut;
use super::{Answer, Bounds, State, is_web, may_close, wake};
use crate::window::Window;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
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
    /// All tabs share it. Asking for another one each time only costs time.
    static ENVIRONMENT: RefCell<Option<ICoreWebView2Environment>> = const { RefCell::new(None) };
    /// How many web views there are. WebView2 ends with the last one, and forgets who is logged in.
    static OPEN: Cell<usize> = const { Cell::new(0) };
    static STA: bool = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
}

thread_local! {
    static TRANSFERS: RefCell<Vec<(u64,ICoreWebView2DownloadOperation)>> = const {RefCell::new(Vec::new())};
}

pub(super) fn cancel_stopped() {
    if TRANSFERS.with_borrow(Vec::is_empty) {
        return;
    }
    let Some(files) = super::downloads() else {
        return;
    };
    let stopped = TRANSFERS.with_borrow_mut(|ops| {
        let mut stopped = Vec::new();
        ops.retain(|(id, op)| {
            if files.is_running(*id) {
                return true;
            }
            stopped.push(op.clone());
            false
        });
        stopped
    });
    for op in stopped {
        unsafe {
            let _ = op.Cancel();
        }
    }
}

type Waiting = (u64, ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Deferral);

thread_local! {
    static ASKED: RefCell<Vec<Waiting>> = const { RefCell::new(Vec::new()) };
}

fn ask_download(args: &ICoreWebView2DownloadStartingEventArgs) -> windows::core::Result<bool> {
    unsafe {
        let Some(files) = super::downloads() else {
            return Ok(false);
        };
        let op = args.DownloadOperation()?;
        let mut raw = PWSTR::null();
        op.Uri(&mut raw)?;
        let Ok(url) = Url::parse(&take_pwstr(raw)) else {
            return Ok(false);
        };
        raw = PWSTR::null();
        args.ResultFilePath(&mut raw)?;
        let path = std::path::PathBuf::from(take_pwstr(raw));
        let mut size = -1;
        op.TotalBytesToReceive(&mut size)?;
        let deferral = args.GetDeferral()?;
        let Some(id) = files.ask_web_view(url, path, u64::try_from(size).ok()) else {
            args.SetCancel(true)?;
            deferral.Complete()?;
            return Ok(true);
        };
        ASKED.with_borrow_mut(|asked| asked.push((id, args.clone(), deferral)));
        Ok(true)
    }
}

pub(super) fn answer_downloads() {
    if ASKED.with_borrow(Vec::is_empty) {
        return;
    }
    let Some(files) = super::downloads() else {
        return;
    };
    let answered: Vec<_> = ASKED.with_borrow_mut(|asked| {
        asked.extract_if(.., |(id, ..)| !files.is_waiting(*id)).collect()
    });
    for (id, args, deferral) in answered {
        unsafe {
            let is_begun = files.is_running(id)
                && args
                    .DownloadOperation()
                    .and_then(|op| observe_download(op, id, files.clone()))
                    .is_ok();
            if !is_begun {
                let _ = args.SetCancel(true);
                files.stop(id);
            }
            let _ = deferral.Complete();
        }
    }
}

fn observe_download(
    op: ICoreWebView2DownloadOperation,
    id: u64,
    files: carbon::downloads::Downloads,
) -> windows::core::Result<()> {
    use carbon::downloads::{Problem, State as Status};
    unsafe {
        let update = move |op: ICoreWebView2DownloadOperation| {
            let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
            let mut bytes = 0;
            let mut path = PWSTR::null();
            let _ = op.BytesReceived(&mut bytes);
            let _ = op.ResultFilePath(&mut path);
            let path = if path.is_null() {
                Default::default()
            } else {
                std::path::PathBuf::from(take_pwstr(path))
            };
            let status = match op.State(&mut state) {
                Ok(_) if state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS => Status::Running,
                Ok(_) if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => Status::Done,
                _ => Status::Failed(Problem::Network("Download interrupted".into())),
            };
            if status != Status::Running {
                TRANSFERS.with_borrow_mut(|v| v.retain(|(key, _)| *key != id));
            }
            files.web_progress(id, bytes.max(0) as u64, status, path);
        };
        let mut token = 0;
        let changed = update.clone();
        if let Err(error) = op.add_StateChanged(
            &StateChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(sender) = sender {
                    changed(sender);
                }
                Ok(())
            })),
            &mut token,
        ) {
            if let Some(d) = super::downloads() {
                d.stop(id);
            }
            return Err(error);
        }
        let progress = update.clone();
        let last = Cell::new(std::time::Instant::now());
        let _ = op.add_BytesReceivedChanged(
            &BytesReceivedChangedEventHandler::create(Box::new(move |sender, _| {
                if last.get().elapsed().as_millis() >= 250
                    && let Some(sender) = sender
                {
                    last.set(std::time::Instant::now());
                    progress(sender);
                }
                Ok(())
            })),
            &mut token,
        );
        TRANSFERS.with_borrow_mut(|v| v.push((id, op.clone())));
        update(op);
    }
    Ok(())
}

fn parent(window: &Window) -> Option<HWND> {
    let RawWindowHandle::Win32(raw) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    Some(HWND(raw.hwnd.get() as _))
}

/// What a page comes back with after its web view was closed.
struct Saved {
    url: Url,
    zoom: f32,
    /// As JSON: how far it was scrolled.
    scroll: String,
}

pub(crate) struct Page {
    window: Rc<Window>,
    saved: RefCell<Option<Saved>>,
    pub(super) initial: Url,
    pub(super) state: State,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    visible: Cell<bool>,
    background_restored: Cell<bool>,
    low_target: Cell<Option<bool>>,
    bounds: Cell<Option<Bounds>>,
}

impl Drop for Page {
    fn drop(&mut self) {
        self.close();
    }
}

impl Page {
    pub(in super::super) fn start(window: &Rc<Window>, url: &Url) -> Option<Rc<Self>> {
        if !super::matches(url) || !STA.with(|v| *v) {
            return None;
        }
        let page = Rc::new(Self {
            window: window.clone(),
            saved: RefCell::default(),
            initial: url.clone(),
            controller: RefCell::default(),
            state: State::default(),
            visible: Cell::default(),
            background_restored: Cell::default(),
            low_target: Cell::default(),
            bounds: Cell::default(),
        });
        page.open()?;
        Some(page)
    }

    /// Makes the web view, now or when WebView2 has started.
    fn open(self: &Rc<Self>) -> Option<()> {
        let hwnd = parent(&self.window)?;
        let profile = crate::browser::data_folder().ok()?.join("WebView2");
        self.state.loading.set(true);
        if let Some(env) = ENVIRONMENT.with_borrow(Clone::clone) {
            self.create(hwnd, &env);
            return Some(());
        }
        let weak = Rc::downgrade(self);
        // Don't spin a nested message loop while winit is dispatching a tab change.
        unsafe {
            let created =
                CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                    let Some(page) = weak.upgrade() else {
                        return Ok(());
                    };
                    let Some(env) = env.filter(|_| hr.is_ok()) else {
                        page.state.fail();
                        return Ok(());
                    };
                    ENVIRONMENT.set(Some(env.clone()));
                    page.create(hwnd, &env);
                    Ok(())
                }));
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &HSTRING::from(profile.as_os_str()),
                None,
                &created,
            )
            .ok()
        }
    }

    fn close(&self) {
        if let Some(c) = self.controller.take() {
            OPEN.set(OPEN.get() - 1);
            unsafe {
                let _ = c.Close();
            }
        }
    }

    fn create(self: &Rc<Self>, hwnd: HWND, env: &ICoreWebView2Environment) {
        let weak = Rc::downgrade(self);
        let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, c| {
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
                unsafe {
                    let _ = c.Close();
                }
            }
            Ok(())
        }));
        // Never downgrade a private tab to a regular WebView2 controller.
        let private = crate::private::is_private();
        let result = unsafe {
            match env.cast::<ICoreWebView2Environment10>() {
                Ok(env) => (|| -> windows::core::Result<()> {
                    let options = env.CreateCoreWebView2ControllerOptions()?;
                    if private {
                        options.SetIsInPrivateModeEnabled(true)?;
                    }
                    if let Ok(colors) = options.cast::<ICoreWebView2ControllerOptions3>() {
                        let theme = self.window.theme().unwrap_or(winit::window::Theme::Light);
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
            }
        };
        if result.is_err() {
            self.fail();
        }
    }

    /// The shared environment may be what is broken, so the next tab asks for a new one.
    fn fail(&self) {
        ENVIRONMENT.set(None);
        self.state.fail();
    }
    fn web(&self) -> Option<ICoreWebView2> {
        unsafe { self.controller.borrow().as_ref()?.CoreWebView2().ok() }
    }

    fn attach(self: &Rc<Self>, c: ICoreWebView2Controller) -> windows::core::Result<()> {
        unsafe {
            c.SetIsVisible(false)?;
            let web = c.CoreWebView2()?;
            // Only one is ever asked for at a time.
            self.close();
            self.controller.replace(Some(c.clone()));
            OPEN.set(OPEN.get() + 1);
            let mut token = 0;
            if let Ok(web4) = web.cast::<ICoreWebView2_4>() {
                // Leave OS prompts, destination selection and reputation checks intact.
                let _ = web4.add_DownloadStarting(
                    &DownloadStartingEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args
                            && !ask_download(&args).unwrap_or(false)
                        {
                            args.SetCancel(true)?;
                        }
                        Ok(())
                    })),
                    &mut token,
                );
            }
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
                    p.state.changed();
                }
            );
            listen!(
                web,
                add_DocumentTitleChanged,
                DocumentTitleChangedEventHandler,
                |p, _args| {
                    p.state.changed();
                }
            );
            listen!(
                web,
                add_HistoryChanged,
                HistoryChangedEventHandler,
                |p, _args| {
                    p.state.changed();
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
                            p.state.loading.set(true);
                            p.state.changed();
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
                    p.state.started.set(true);
                    p.state.changed();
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
                    p.state.started.set(true);
                    p.restore_background();
                    p.restore_scroll();
                    p.state.loading.set(false);
                    p.state.changed();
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
                            // Ctrl-click queues a link in the background. Ctrl+Shift opens it now.
                            let background = GetKeyState(0x11) < 0 && GetKeyState(0x10) >= 0;
                            p.state.popup.replace(
                                Url::parse(&take_pwstr(raw))
                                    .ok()
                                    .filter(is_web)
                                    .map(|url| (url, !background)),
                            );
                            p.state.changed();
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
                            ENVIRONMENT.set(None);
                            p.state.browser_lost.set(true);
                            p.state.changed();
                        } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                            p.state.renderer_lost.set(true);
                            p.state.changed();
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
                        p.state.full.set(Some(full.as_bool()));
                        p.state.changed();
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
                                p.state.action.set(Some(command));
                                p.state.changed();
                            }
                        }
                    }
                }
            );
            let url = self.saved.borrow().as_ref().map_or(self.initial.clone(), |saved| {
                let _ = c.SetZoomFactor(f64::from(saved.zoom));
                saved.url.clone()
            });
            web.Navigate(&HSTRING::from(url.as_str()))?;
        }
        self.state.changed();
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

    /// Goes back to where the page was scrolled to before its web view was closed.
    fn restore_scroll(&self) {
        if let Some(saved) = self.saved.take() {
            self.script(&format!("scrollTo(...{})", saved.scroll), None);
        }
    }

    pub(super) fn display(self: &Rc<Self>, active: bool, bounds: Bounds, _: &[Bounds]) {
        if active {
            // Showing the page also wakes it up, unless its web view was closed.
            let has_rested = self.state.resting.replace(false);
            self.state.tried_to_rest.set(None);
            if has_rested && self.controller.borrow().is_none() && self.open().is_none() {
                return self.fail();
            }
        }
        let show = active && self.state.started.get();
        // Skip COM AddRef/Release on unchanged tabs. Hidden tabs only need
        // updated bounds when they are shown again.
        let low = !active;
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
    pub(in super::super) fn load_url(&self, url: &Url) -> bool {
        self.state.retried.set(false);
        self.web()
            .is_some_and(|web| unsafe { web.Navigate(&HSTRING::from(url.as_str())).is_ok() })
    }
    pub(super) fn is_ready(&self) -> bool {
        self.controller.borrow().is_some()
    }
    pub(super) fn source(&self) -> Option<Url> {
        let mut source = PWSTR::null();
        unsafe { self.web()?.Source(&mut source).ok()? };
        Url::parse(&take_pwstr(source)).ok()
    }
    pub(super) fn title(&self) -> Option<String> {
        let mut title = PWSTR::null();
        unsafe { self.web()?.DocumentTitle(&mut title).ok()? };
        Some(take_pwstr(title))
    }
    pub(super) fn has_history(&self, forward: bool) -> bool {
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
    pub(super) fn retry(&self) -> bool {
        self.web().is_some_and(|w| unsafe { w.Reload().is_ok() })
    }
    /// Asks whether the page would lose anything if its web view was closed. `discard` follows if
    /// not, and `suspend` if so.
    pub(super) fn rest(self: &Rc<Self>) {
        // Its history, the last page's logins and all of a private window would be lost.
        if crate::private::is_private()
            || OPEN.get() < 2
            || self.has_history(false)
            || self.has_history(true)
        {
            return self.suspend();
        }
        self.script(&may_close(), Some(&self.state.may_rest));
    }
    /// Stops a hidden page's scripts and timers. WebView2 refuses while it plays something.
    pub(super) fn suspend(self: &Rc<Self>) {
        if self.visible.get() || self.state.loading.get() {
            return;
        }
        let Some(web) = self.web().and_then(|w| w.cast::<ICoreWebView2_3>().ok()) else {
            return;
        };
        let weak = Rc::downgrade(self);
        let done = TrySuspendCompletedHandler::create(Box::new(move |hr, is_suspended| {
            if let Some(page) = weak.upgrade() {
                // It can have been chosen in the meantime.
                let rests = hr.is_ok() && is_suspended && !page.visible.get();
                page.state.resting.set(rests);
            }
            Ok(())
        }));
        unsafe {
            let _ = web.TrySuspend(&done);
        }
    }
    /// Closes the web view, whose processes are most of a page's memory.
    pub(super) fn discard(self: &Rc<Self>, scroll: &str) {
        if self.visible.get() {
            return;
        }
        // Others can have been closed since it was asked.
        let Some(url) = self.source().filter(|url| is_web(url) && OPEN.get() > 1) else {
            return self.suspend();
        };
        self.saved.replace(Some(Saved { url, zoom: self.zoom(), scroll: scroll.to_owned() }));
        self.close();
        self.state.resting.set(true);
        self.state.started.set(false);
        self.background_restored.set(false);
        self.low_target.set(None);
        self.bounds.set(None);
    }
    pub(crate) fn print(&self) {
        if let Some(web) = self.web().and_then(|w| w.cast::<ICoreWebView2_16>().ok()) {
            unsafe {
                let _ = web.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER);
            }
        }
    }
    pub(crate) fn zoom(&self) -> f32 {
        let mut zoom = 1.0;
        if let Some(c) = self.controller.borrow().as_ref() {
            unsafe {
                let _ = c.ZoomFactor(&mut zoom);
            }
        }
        zoom as f32
    }
    pub(crate) fn set_zoom(&self, zoom: f32) {
        if let Some(c) = self.controller.borrow().as_ref() {
            unsafe {
                let _ = c.SetZoomFactor(f64::from(zoom));
            }
        }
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
        let mut initiator = initiator;
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |hr, text| {
            if let Some(answer) = answer.filter(|_| hr.is_ok()) {
                answer.set_with_initiator(text, initiator.take());
                wake();
            }
            Ok(())
        }));
        if let Some(web) = self.web() {
            unsafe {
                let _ = web.ExecuteScript(&HSTRING::from(script), &done);
            }
        }
    }
    pub(crate) fn navigate(&self, forward: bool) {
        if let Some(w) = self.web() {
            unsafe {
                let _ = if forward { w.GoForward() } else { w.GoBack() };
            }
        }
    }
    pub(crate) fn reload(&self) {
        self.state.retried.set(false);
        self.retry();
    }
    pub(crate) fn focus_page(&self) {
        if self.visible.get()
            && let Some(c) = self.controller.borrow().as_ref()
        {
            unsafe {
                let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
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
