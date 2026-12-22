#![windows_subsystem = "windows"]
// The controller, COM handlers and native windows all live on the same STA.
use std::{path::PathBuf, sync::mpsc};
use url::Url;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::*,
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    platform::windows::{EventLoopBuilderExtWindows, WindowAttributesExtWindows},
    raw_window_handle::HasWindowHandle,
    window::{Window, WindowId},
};
#[path = "../../desktop/src/bar.rs"]
mod bar;
#[path = "../../desktop/src/library.rs"]
mod library;
#[path = "../../desktop/src/session.rs"]
mod session;
#[path = "../../desktop/src/settings.rs"]
mod settings;
use bar::*;
use library::Library;
use session::{Saved, Session, Snapshot};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Debug)]
enum Action {
    Command(usize),
    Report(u64, String),
    PageFull(u64, bool),
    Audio(u64),
    RendererLost(u64),
    BrowserLost,
    DataCleared(bool),
    Popup(u64),
    MatchCount(u64),
    Refresh(u64, bool),
    Internal(u64, String, String),
}

fn environment(folder: PathBuf) -> Result<ICoreWebView2Environment> {
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &HSTRING::from(folder.as_os_str()),
                None,
                &handler,
            )
            .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |hr, env| {
            hr?;
            let _ = tx.send(env);
            Ok(())
        }),
    )?;
    Ok(rx.recv()?.ok_or("WebView2 environment unavailable")?)
}

// Holding a deferral preserves the original request (including POST data).
// COM objects stay on the UI thread, only the tab ID crosses the event queue.
struct PopupRequest(
    ICoreWebView2NewWindowRequestedEventArgs,
    ICoreWebView2Deferral,
);
impl Drop for PopupRequest {
    fn drop(&mut self) {
        unsafe {
            let _ = self.1.Complete();
        }
    }
}
struct Tab {
    saved: Saved,
    cached_title: String,
    internal: Option<&'static str>,
    playing: bool,
    foreground: std::rc::Rc<std::cell::Cell<bool>>,

    crashed: bool,
    pending: std::rc::Rc<std::cell::RefCell<Vec<PopupRequest>>>,
    id: u64,
    controller: ICoreWebView2Controller,
    web: ICoreWebView2,
}
impl Drop for Tab {
    fn drop(&mut self) {
        unsafe {
            let _ = self.controller.Close();
        }
    }
}
impl Tab {
    fn new(
        id: u64,
        environment: ICoreWebView2Environment,
        page: &Window,
        proxy: EventLoopProxy<Action>,
    ) -> Result<Self> {
        let parent = HWND(handle(page) as _);
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                environment
                    .CreateCoreWebView2Controller(parent, &handler)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |hr, c| {
                hr?;
                let _ = tx.send(c);
                Ok(())
            }),
        )?;
        let controller = rx.recv()?.ok_or("Could not create tab")?;
        // Only queue events here. Navigation and tab changes run after callbacks return.
        unsafe {
            controller.SetIsVisible(false)?;
            let web = controller.CoreWebView2()?;
            let settings = web.Settings()?;
            settings.SetAreDefaultContextMenusEnabled(true)?;
            settings.SetAreDefaultScriptDialogsEnabled(true)?;
            settings.SetIsScriptEnabled(true)?;
            controller
                .cast::<ICoreWebView2Controller4>()?
                .SetAllowExternalDrop(true)?;
            let tab = Self {
                saved: Saved::default(),
                cached_title: String::new(),
                internal: None,
                playing: false,
                foreground: Default::default(),

                crashed: false,
                pending: Default::default(),
                id,
                controller,
                web,
            };
            let mut token = 0;
            let p = proxy.clone();
            // Let WebView2 display its origin-aware permission UI. Disallow
            // requests from hidden tabs and avoid persisting new decisions.
            let foreground = tab.foreground.clone();
            tab.web.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut kind = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
                        a.PermissionKind(&mut kind)?;
                        if kind == COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY {
                            return Ok(());
                        }
                        let transient = a
                            .cast::<ICoreWebView2PermissionRequestedEventArgs3>()
                            .and_then(|v| v.SetSavesInProfile(false));
                        if !foreground.get() || transient.is_err() {
                            a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            tab.web.add_ContainsFullScreenElementChanged(
                &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |web, _| {
                    if let Some(web) = web {
                        let mut full = BOOL::default();
                        web.ContainsFullScreenElement(&mut full)?;
                        let _ = p.send_event(Action::PageFull(id, full.as_bool()));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let p = proxy.clone();
            tab.web.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
                        args.ProcessFailedKind(&mut kind)?;
                        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                            let _ = p.send_event(Action::BrowserLost);
                        } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                            let _ = p.send_event(Action::RendererLost(id));
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let audio = tab.web.cast::<ICoreWebView2_8>()?;
            let p = proxy.clone();
            audio.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |_, _| {
                    let _ = p.send_event(Action::Audio(id));
                    Ok(())
                })),
                &mut token,
            )?;
            let p = proxy.clone();
            audio.add_IsMutedChanged(
                &IsMutedChangedEventHandler::create(Box::new(move |_, _| {
                    let _ = p.send_event(Action::Audio(id));
                    Ok(())
                })),
                &mut token,
            )?;

            let p = proxy.clone();
            tab.web.add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |_, _| {
                    let _ = p.send_event(Action::Refresh(id, true));
                    Ok(())
                })),
                &mut token,
            )?;
            let p = proxy.clone();
            tab.web.add_DocumentTitleChanged(
                &DocumentTitleChangedEventHandler::create(Box::new(move |_, _| {
                    let _ = p.send_event(Action::Refresh(id, false));
                    Ok(())
                })),
                &mut token,
            )?;
            let p = proxy.clone();
            tab.web.add_HistoryChanged(
                &HistoryChangedEventHandler::create(Box::new(move |_, _| {
                    let _ = p.send_event(Action::Refresh(id, false));
                    Ok(())
                })),
                &mut token,
            )?;
            let p = proxy.clone();
            let pending = tab.pending.clone();
            tab.web.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut user = BOOL::default();
                        a.IsUserInitiated(&mut user)?;
                        let mut value = PWSTR::null();
                        a.Uri(&mut value)?;
                        let uri = take_pwstr(value);
                        if user.as_bool()
                            && (uri == "about:blank"
                                || Url::parse(&uri).ok().is_some_and(|u| library::safe(&u)))
                        {
                            let wait = a.GetDeferral()?;
                            a.SetHandled(true)?;
                            pending.borrow_mut().push(PopupRequest(a, wait));
                            let _ = p.send_event(Action::Popup(id));
                        } else {
                            a.SetHandled(true)?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let find = tab.find()?;
            let p = proxy.clone();
            find.add_MatchCountChanged(
                &FindMatchCountChangedEventHandler::create(Box::new(move |_, _| {
                    let _ = p.send_event(Action::MatchCount(id));
                    Ok(())
                })),
                &mut token,
            )?;
            let p = proxy.clone();
            find.add_ActiveMatchIndexChanged(
                &FindActiveMatchIndexChangedEventHandler::create(Box::new(move |_, _| {
                    let _ = p.send_event(Action::MatchCount(id));
                    Ok(())
                })),
                &mut token,
            )?;
            tab.controller.add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                        a.KeyEventKind(&mut kind)?;
                        if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                            || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                        {
                            let mut key = 0;
                            a.VirtualKey(&mut key)?;
                            if let Some(cmd) = shortcut(key as u16, false) {
                                a.SetHandled(true)?;
                                let _ = proxy.send_event(Action::Command(cmd));
                            }
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            tab.resize(page)?;
            Ok(tab)
        }
    }
    fn visible(&self, show: bool) -> Result<()> {
        unsafe {
            self.controller.SetIsVisible(show)?;
            self.foreground.set(show);
            // A hint, not suspension. Hidden pages can keep playing media.
            if let Ok(web) = self.web.cast::<ICoreWebView2_19>() {
                let target = if show {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                };
                let _ = web.SetMemoryUsageTargetLevel(target);
            }
        }
        Ok(())
    }
    fn find(&self) -> windows::core::Result<ICoreWebView2Find> {
        unsafe { self.web.cast::<ICoreWebView2_28>()?.Find() }
    }
    fn resize(&self, page: &Window) -> Result<()> {
        let size = page.inner_size();
        unsafe {
            self.controller.SetBounds(RECT {
                right: size.width as i32,
                bottom: size.height as i32,
                ..Default::default()
            })?;
        }
        Ok(())
    }
    fn source(&self) -> Option<Url> {
        let mut value = PWSTR::null();
        unsafe {
            self.web.Source(&mut value).ok()?;
        }
        Url::parse(&take_pwstr(value)).ok()
    }
    fn url(&self) -> Option<Url> {
        self.source().filter(library::safe)
    }
    fn title(&self) -> String {
        let mut value = PWSTR::null();
        if unsafe { self.web.DocumentTitle(&mut value) }.is_ok() {
            let title = take_pwstr(value);
            if !title.is_empty() {
                return title;
            }
        }
        self.url()
            .and_then(|u| u.host_str().map(str::to_owned))
            .unwrap_or_else(|| "New tab".into())
    }
    fn label(&self) -> String {
        let prefix = if self.saved.muted {
            "Muted | "
        } else if self.playing {
            "Audio | "
        } else {
            ""
        };
        let name = if self.crashed {
            "Crashed - F5"
        } else if !self.cached_title.is_empty() {
            &self.cached_title
        } else {
            self.saved
                .url
                .as_ref()
                .and_then(Url::host_str)
                .unwrap_or("New tab")
        };
        format!("{prefix}{name}")
    }
    fn focus(&self) -> Result<()> {
        unsafe {
            self.controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)?;
        }
        Ok(())
    }
    fn background(&self, rgb: u32) -> Result<()> {
        unsafe {
            self.controller
                .cast::<ICoreWebView2Controller2>()?
                .SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                    A: 255,
                    R: (rgb >> 16) as u8,
                    G: (rgb >> 8) as u8,
                    B: rgb as u8,
                })?;
        }
        Ok(())
    }
    fn navigate(&self, options: settings::Options, url: Option<&Url>) -> Result<()> {
        unsafe {
            if let Some(u) = url {
                self.web.Navigate(&HSTRING::from(u.as_str()))?;
            } else {
                self.background(options.home_background())?;
                let html = options.home();
                self.web.NavigateToString(&HSTRING::from(html.as_str()))?;
            }
        }
        Ok(())
    }
}

// Restored background tabs use no controller, renderer or network until selected.
enum Slot {
    Deferred(Saved),
    Live(Tab),
}
impl Slot {
    fn live(&self) -> Option<&Tab> {
        if let Self::Live(t) = self {
            Some(t)
        } else {
            None
        }
    }
    fn live_mut(&mut self) -> Option<&mut Tab> {
        if let Self::Live(t) = self {
            Some(t)
        } else {
            None
        }
    }
    fn saved(&self) -> &Saved {
        match self {
            Self::Deferred(saved) => saved,
            Self::Live(t) => &t.saved,
        }
    }
    fn label(&self) -> String {
        match self {
            Self::Live(t) => t.label(),
            Self::Deferred(saved) => saved
                .url
                .as_ref()
                .and_then(Url::host_str)
                .unwrap_or("New tab")
                .to_owned(),
        }
    }
}
struct Browser {
    session: Session,
    page_full: bool,
    tabs: Vec<Slot>,
    active: usize,
    next_id: u64,
    closed: Vec<Url>,
    env: ICoreWebView2Environment,
    proxy: EventLoopProxy<Action>,
    marks: Library,
    history: Library,
    bar: Bar,
    page: Window,
    parent: Window,
}
impl Browser {
    fn checkpoint(&mut self, clean: bool) {
        let snapshot = Snapshot {
            tabs: self.tabs.iter().map(|t| t.saved().clone()).collect(),
            active: self.active,
        };
        self.session.save(&snapshot, clean);
        if self.session.failed {
            self.parent.set_title("Carbon — could not save session");
        }
    }
    fn full(&mut self, enabled: bool) -> Result<()> {
        if self.bar.full == enabled {
            return Ok(());
        }
        if enabled && self.bar.finding {
            unsafe {
                self.tab().find()?.Stop()?;
            }
        }
        self.bar.set_full(&self.parent, enabled);
        self.tab().resize(&self.page)?;
        self.tab().focus()?;
        self.refresh(false)
    }
    fn leave_full(&mut self) -> Result<()> {
        if self.page_full {
            self.page_full = false;
            unsafe {
                let _ = self.tab().web.ExecuteScript(
                    &HSTRING::from("if(document.fullscreenElement)document.exitFullscreen()"),
                    None,
                );
            }
        }
        self.full(false)
    }
    fn tab(&self) -> &Tab {
        self.tabs[self.active]
            .live()
            .expect("active tab must be loaded")
    }
    fn refresh(&self, address: bool) -> Result<()> {
        let t = self.tab();
        let url = &t.saved.url;
        if address {
            let internal = if url.is_none() { t.internal } else { None };
            self.bar.set(
                internal
                    .or_else(|| url.as_ref().map(Url::as_str))
                    .unwrap_or(""),
            );
        }
        self.parent.set_title(&format!(
            "Carbon Compatibility{} — {}",
            self.bar.profile_label,
            url.as_ref().and_then(Url::host_str).unwrap_or("New tab")
        ));
        self.bar.update(
            self.tabs.len(),
            self.active,
            url.as_ref().is_some_and(|u| self.marks.items.contains(u)),
            |i| self.tabs[i].label(),
        );
        let mut back = BOOL::default();
        let mut forward = BOOL::default();
        unsafe {
            t.web.CanGoBack(&mut back)?;
            t.web.CanGoForward(&mut forward)?;
        }
        self.bar.navigation(back.as_bool(), forward.as_bool());
        Ok(())
    }
    fn select(&mut self, index: usize) -> Result<()> {
        if index >= self.tabs.len() {
            return Ok(());
        }
        self.bar.close_dock(&self.parent);
        if let Slot::Deferred(saved) = &self.tabs[index] {
            self.next_id += 1;
            let mut tab = Tab::new(
                self.next_id,
                self.env.clone(),
                &self.page,
                self.proxy.clone(),
            )?;
            tab.saved = saved.clone();
            if saved.muted {
                unsafe {
                    tab.web.cast::<ICoreWebView2_8>()?.SetIsMuted(true)?;
                }
            }
            tab.navigate(self.bar.settings.options, saved.url.as_ref())?;
            self.tabs[index] = Slot::Live(tab);
        }
        if self.bar.finding {
            if let Some(t) = self.tabs.get(self.active).and_then(Slot::live) {
                unsafe {
                    t.find()?.Stop()?;
                }
            }
            self.bar.show_find(&self.parent, false);
        }
        if self.bar.full {
            self.leave_full()?;
        }
        // Keep live media running. Only the foreground controller needs a surface.
        let incoming = self.tabs[index].live().unwrap();
        incoming.resize(&self.page)?;
        incoming.visible(true)?;
        if let Some(old) = self
            .tabs
            .get(self.active)
            .and_then(Slot::live)
            .filter(|_| index != self.active)
        {
            old.visible(false)?;
        }
        self.active = index;
        self.checkpoint(false);
        self.bar.focus();
        self.tab().focus()?;
        self.refresh(true)
    }
    fn restore(&mut self, previous: Snapshot) -> Result<()> {
        self.tabs
            .extend(previous.tabs.into_iter().map(Slot::Deferred));
        if !self.tabs.is_empty() {
            self.select(previous.active)?;
        }
        Ok(())
    }
    fn open(&mut self, url: Option<Url>) -> Result<()> {
        self.next_id += 1;
        let tab = Tab::new(
            self.next_id,
            self.env.clone(),
            &self.page,
            self.proxy.clone(),
        )?;
        let mut tab = tab;
        tab.saved.url = url.clone().filter(library::safe);
        tab.navigate(self.bar.settings.options, url.as_ref())?;
        self.tabs.push(Slot::Live(tab));
        self.select(self.tabs.len() - 1)?;
        if url.is_none() {
            self.bar.edit()
        }
        Ok(())
    }
    fn find_action(&mut self, cmd: usize) -> Result<()> {
        if cmd == SEARCH && !self.bar.finding {
            return Ok(());
        }
        let find = self.tab().find()?;
        if cmd == END_FIND {
            unsafe {
                find.Stop()?;
            }
            self.bar.show_find(&self.parent, false);
            return self.tab().focus();
        }
        if cmd == FIND || !self.bar.finding {
            self.bar.show_find(&self.parent, true);
        }
        let query = self.bar.input(TERM);
        unsafe {
            if query.is_empty() {
                find.Stop()?;
                self.bar.query.clear();
                self.bar.status("");
            } else if query != self.bar.query {
                let opts = self
                    .env
                    .cast::<ICoreWebView2Environment15>()?
                    .CreateFindOptions()?;
                opts.SetFindTerm(&HSTRING::from(query.as_str()))?;
                opts.SetSuppressDefaultFindDialog(true)?;
                opts.SetShouldHighlightAllMatches(true)?;
                let p = self.proxy.clone();
                let id = self.tab().id;
                self.bar.status("Finding...");
                find.Start(
                    &opts,
                    &FindStartCompletedHandler::create(Box::new(move |hr| {
                        let _ = p.send_event(Action::MatchCount(id));
                        hr
                    })),
                )?;
                self.bar.query = query;
            } else if cmd == MATCH_NEXT {
                find.FindNext()?;
            } else if cmd == MATCH_PREV {
                find.FindPrevious()?;
            }
        }
        Ok(())
    }
    fn unload_background(&mut self) -> Result<()> {
        for (i, slot) in self.tabs.iter_mut().enumerate() {
            if i != self.active {
                if let Slot::Live(t) = slot {
                    if t.saved.url.is_some() && !t.playing && t.pending.borrow().is_empty() {
                        *slot = Slot::Deferred(t.saved.clone());
                    }
                }
            }
        }
        self.refresh(false)
    }
    fn clear_data(&mut self) -> Result<()> {
        self.history.clear()?;
        self.closed.clear();
        let proxy = self.proxy.clone();
        let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(
            COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE.0
                | COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY.0
                | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0
                | COREWEBVIEW2_BROWSING_DATA_KINDS_SETTINGS.0,
        );
        unsafe {
            let profile = self
                .tab()
                .web
                .cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile2>()?;
            profile.ClearBrowsingData(
                kinds,
                &ClearBrowsingDataCompletedHandler::create(Box::new(move |hr| {
                    let _ = proxy.send_event(Action::DataCleared(hr.is_ok()));
                    Ok(())
                })),
            )?;
        }
        Ok(())
    }
    fn event(&mut self, event: Action) -> Result<()> {
        let id = match event {
            Action::Report(ticket, value) => {
                self.bar.report(ticket, &value);
                return Ok(());
            }
            Action::PageFull(id, full) => {
                if self.tab().id == id && full != self.page_full {
                    self.page_full = full;
                    self.full(full)?;
                }
                return Ok(());
            }
            Action::DataCleared(success) => {
                if cfg!(test) {
                    assert!(success);
                } else if success {
                    self.bar
                        .information("Browsing data cleared. Open tabs can create new data.");
                } else {
                    self.bar.error("Carbon history was cleared, but WebView2 could not finish clearing browsing data.");
                }
                return Ok(());
            }
            Action::BrowserLost => return Ok(()),
            Action::RendererLost(id) => {
                let Some(i) = self
                    .tabs
                    .iter()
                    .position(|slot| slot.live().is_some_and(|t| t.id == id))
                else {
                    return Ok(());
                };
                if self.tabs[i].live().unwrap().crashed {
                    return Ok(());
                }
                self.next_id += 1;
                let mut t = Tab::new(
                    self.next_id,
                    self.env.clone(),
                    &self.page,
                    self.proxy.clone(),
                )?;
                t.saved = self.tabs[i].saved().clone();
                t.crashed = true;
                if t.saved.muted {
                    unsafe {
                        t.web.cast::<ICoreWebView2_8>()?.SetIsMuted(true)?;
                    }
                }
                unsafe {
                    t.web.NavigateToString(&HSTRING::from("<title>Tab stopped</title><h1>Tab stopped</h1><p>Press F5 to retry or close this tab.</p>"))?;
                }
                self.tabs[i] = Slot::Live(t);
                if i == self.active {
                    self.page_full = false;
                    self.select(i)?;
                } else {
                    self.refresh(false)?;
                }
                return Ok(());
            }
            Action::Audio(id) => {
                let Some(t) = self
                    .tabs
                    .iter_mut()
                    .filter_map(Slot::live_mut)
                    .find(|t| t.id == id)
                else {
                    return Ok(());
                };
                unsafe {
                    let media = t.web.cast::<ICoreWebView2_8>()?;
                    let mut value = BOOL::default();
                    media.IsDocumentPlayingAudio(&mut value)?;
                    t.playing = value.as_bool();
                    media.IsMuted(&mut value)?;
                    if t.saved.muted != value.as_bool() {
                        t.saved.muted = value.as_bool();
                        self.checkpoint(false);
                    }
                }
                return self.refresh(false);
            }
            Action::MatchCount(id) => {
                if self.bar.finding && self.tab().id == id && !self.bar.query.is_empty() {
                    let mut count = 0;
                    let mut index = -1;
                    let find = self.tab().find()?;
                    unsafe {
                        find.MatchCount(&mut count)?;
                        find.ActiveMatchIndex(&mut index)?;
                    }
                    if count == 0 {
                        self.bar.status("No matches")
                    } else {
                        self.bar.status(&format!("{} of {}", index, count))
                    }
                }
                return Ok(());
            }
            Action::Popup(id) => {
                let Some(t) = self.tabs.iter().filter_map(Slot::live).find(|t| t.id == id) else {
                    return Ok(());
                };
                let pending = t.pending.take();
                for request in pending {
                    self.next_id += 1;
                    let tab = Tab::new(
                        self.next_id,
                        self.env.clone(),
                        &self.page,
                        self.proxy.clone(),
                    )?;
                    unsafe {
                        request.0.SetNewWindow(&tab.web)?;
                    }
                    self.tabs.push(Slot::Live(tab));
                    drop(request);
                    self.select(self.tabs.len() - 1)?;
                }
                return Ok(());
            }
            Action::Internal(id, title, href) => {
                let Some(t) = self
                    .tabs
                    .iter_mut()
                    .filter_map(Slot::live_mut)
                    .find(|t| t.id == id)
                else {
                    return Ok(());
                };
                if t.title() != title || t.url().is_some() {
                    return Ok(());
                }
                let Ok(source) = Url::parse(href.trim_matches('"')) else {
                    return Ok(());
                };
                if let Some(target) = self.bar.settings.link(&source, &title) {
                    return t.navigate(self.bar.settings.options, Some(&target));
                }
                if let Some(script) = self.bar.settings_event(&self.parent, &source, &title) {
                    t.internal = self.bar.settings.address(&source);
                    unsafe {
                        t.web.ExecuteScript(&HSTRING::from(script), None)?;
                    }
                    t.resize(&self.page)?;
                    return self.refresh(self.tab().id == id && !self.bar.editing());
                }
                return Ok(());
            }
            Action::Refresh(id, changed) => {
                let Some(i) = self
                    .tabs
                    .iter()
                    .position(|slot| slot.live().is_some_and(|t| t.id == id))
                else {
                    return Ok(());
                };
                let t = self.tabs[i].live_mut().unwrap();
                t.cached_title = t.title();
                if changed {
                    if i == self.active {
                        self.bar.invalidate_report();
                    }
                    t.internal = None;
                }
                // WebView2 can omit long data URLs from Source. Read the top-level
                // document URL asynchronously and compare it to our bundled page.
                if t.cached_title.starts_with("Carbon:")
                    && t.source().is_none_or(|u| u.scheme() == "data")
                {
                    let title = t.cached_title.clone();
                    let p = self.proxy.clone();
                    unsafe {
                        t.web.ExecuteScript(
                            &HSTRING::from("location.href"),
                            &ExecuteScriptCompletedHandler::create(Box::new(move |hr, value| {
                                if hr.is_ok() {
                                    let _ =
                                        p.send_event(Action::Internal(id, title.clone(), value));
                                }
                                Ok(())
                            })),
                        )?;
                    }
                }
                if changed {
                    let url = t.url();
                    // Transparent sites expect the engine's normal white backing.
                    if url.is_some() {
                        t.background(0xffffff)?;
                    }
                    if !t.crashed || url.is_some() {
                        t.crashed = false;
                        let dirty = t.saved.url != url;
                        if dirty {
                            t.saved.url = url.clone();
                        }
                        if let Some(u) = url {
                            self.history.visit(u)?;
                        }
                        if dirty {
                            self.checkpoint(false);
                        }
                    }
                    if self.bar.finding && i == self.active {
                        unsafe {
                            self.tab().find()?.Stop()?;
                        }
                        self.bar.show_find(&self.parent, false);
                    }
                }
                return self.refresh(changed && self.active == i && !self.bar.editing());
            }
            Action::Command(c) => c,
        };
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
            self.leave_full()?;
        }
        match id {
            CLOSE_SLOT..=LAST_SLOT => {
                let index = self.bar.index(TAB + id - CLOSE_SLOT, self.active);
                if index >= self.tabs.len() {
                    return Ok(());
                }
                if index == self.active {
                    return self.event(Action::Command(CLOSE));
                }
                // Closing a restored background tab must never instantiate it.
                let removed = self.tabs.remove(index);
                let saved = removed.saved();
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
                    return self.event(Action::Command(FILTER));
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

                self.active = target;
                self.checkpoint(false);
                if self.bar.dock.mode == TABS {
                    return self.event(Action::Command(FILTER));
                }
                return self.refresh(true);
            }
            DUPLICATE => {
                let u = self
                    .tab()
                    .internal
                    .and_then(|s| self.bar.settings.resolve(s).ok())
                    .or_else(|| self.tab().saved.url.clone());
                return self.open(u);
            }
            ENGINE_TOOLS => {
                unsafe {
                    self.tab().web.OpenDevToolsWindow()?;
                }
                return Ok(());
            }
            TOOLS..=TABS | RUN | FILTER | DISMISS => {
                let tab_list = &self.tabs;
                let request = self.bar.tools(&self.parent, id, tab_list.len(), |i| {
                    let t = &tab_list[i];
                    format!(
                        "{}    {}",
                        t.label(),
                        t.saved().url.as_ref().map(Url::as_str).unwrap_or("")
                    )
                });
                self.tab().resize(&self.page)?;
                match request {
                    Request::Select(i) => return self.select(i),
                    Request::Inspect(ticket, script) => {
                        let p = self.proxy.clone();
                        unsafe {
                            self.tab().web.ExecuteScript(
                                &HSTRING::from(script),
                                &ExecuteScriptCompletedHandler::create(Box::new(
                                    move |hr, value| {
                                        let _ = p.send_event(Action::Report(
                                            ticket,
                                            if hr.is_ok() { value } else { String::new() },
                                        ));
                                        Ok(())
                                    },
                                )),
                            )?;
                        }
                    }
                    Request::Done => {}
                }
                if self.bar.dock.mode == 0 {
                    self.tab().focus()?;
                }
                return self.refresh(false);
            }
            SETTINGS => {
                let u = self.bar.settings.resolve("carbon://settings").unwrap();
                return self.open(Some(u));
            }
            SIDEBAR | RESTYLE => {
                self.bar.sidebar(&self.parent, id == SIDEBAR);
                self.tab().resize(&self.page)?;
                self.refresh(false)?;
                if id == RESTYLE {
                    return Ok(());
                }
            }
            UNLOAD => {
                if self.bar.confirm_unload() {
                    self.unload_background()?;
                }
            }
            CLEAR_DATA => {
                if self.bar.confirm_clear(true) {
                    self.clear_data()?;
                }
            }
            MUTE => unsafe {
                let muted = !self.tab().saved.muted;
                self.tab()
                    .web
                    .cast::<ICoreWebView2_8>()?
                    .SetIsMuted(muted)?;
                self.tabs[self.active].live_mut().unwrap().saved.muted = muted;
                self.checkpoint(false);
                self.refresh(false)?;
            },
            FIND | END_FIND | SEARCH | MATCH_PREV | MATCH_NEXT => return self.find_action(id),
            NUMBER..=LAST => {
                return self.select(if id == LAST {
                    self.tabs.len() - 1
                } else {
                    id - NUMBER
                });
            }
            GO_NEW => match self.bar.settings.resolve(&self.bar.text()) {
                Ok(u) => return self.open(Some(u)),
                Err(e) => {
                    self.bar.error(e);
                    self.bar.edit();
                    return Ok(());
                }
            },
            DOWNLOADS => unsafe {
                let downloads = self.tab().web.cast::<ICoreWebView2_9>()?;
                let mut shown = BOOL::default();
                downloads.IsDefaultDownloadDialogOpen(&mut shown)?;
                if shown.as_bool() {
                    downloads.CloseDefaultDownloadDialog()?
                } else {
                    downloads.OpenDefaultDownloadDialog()?
                }
                return Ok(());
            },
            PRINT => unsafe {
                self.tab()
                    .web
                    .cast::<ICoreWebView2_16>()?
                    .ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)?;
                return Ok(());
            },
            SAVE_AS => unsafe {
                self.tab()
                    .web
                    .cast::<ICoreWebView2_25>()?
                    .ShowSaveAsUI(&ShowSaveAsUICompletedHandler::create(Box::new(|hr, _| hr)))?;
                return Ok(());
            },
            NEW => return self.open(None),
            CLOSE => {
                if let Some(u) = self.tab().url() {
                    if self.closed.len() >= 20 {
                        self.closed.remove(0);
                    }
                    self.closed.push(u);
                }
                if self.tabs.len() == 1 {
                    self.open(None)?;
                    self.tabs.remove(0);
                    self.active = 0;
                    self.checkpoint(false);
                    return self.refresh(true);
                }
                let closing = self.active;
                // Activate before removal so controller creation failure leaves the old tab usable.
                let next = if closing + 1 < self.tabs.len() {
                    closing + 1
                } else {
                    closing - 1
                };
                self.select(next)?;
                self.tabs.remove(closing);
                if next > closing {
                    self.active -= 1;
                }
                self.checkpoint(false);
                return self.refresh(true);
            }
            REOPEN => {
                if let Some(u) = self.closed.pop() {
                    return self.open(Some(u));
                }
            }
            PREVIOUS => return self.select((self.active + self.tabs.len() - 1) % self.tabs.len()),
            NEXT => return self.select((self.active + 1) % self.tabs.len()),
            TAB.. => return self.select(self.bar.index(id, self.active)),
            ADDRESS => {
                self.bar.edit();
                return Ok(());
            }
            CANCEL => self.refresh(true)?,
            GO => match self.bar.settings.resolve(&self.bar.text()) {
                Ok(u) => self.tab().navigate(self.bar.settings.options, Some(&u))?,
                Err(e) => {
                    self.bar.error(e);
                    self.bar.edit();
                    return Ok(());
                }
            },
            HOME => {
                self.tab().navigate(self.bar.settings.options, None)?;
                self.bar.set("");
                self.bar.edit();
                return Ok(());
            }
            RELOAD if self.tab().crashed => {
                self.tabs[self.active].live_mut().unwrap().crashed = false;
                self.tab()
                    .navigate(self.bar.settings.options, self.tab().saved.url.as_ref())?;
            }
            RELOAD => unsafe { self.tab().web.Reload()? },
            BACK => unsafe { self.tab().web.GoBack()? },
            FORWARD => unsafe { self.tab().web.GoForward()? },
            FULLSCREEN | LEAVE_FULL => {
                if self.bar.full {
                    self.leave_full()?;
                } else if id == FULLSCREEN {
                    self.full(true)?;
                }
            }
            OPEN_EXTERNAL => {
                if let Some(u) = self.tab().url() {
                    self.bar.open_external(&u)
                }
            }
            ZOOM_IN | ZOOM_OUT | ZOOM_RESET => unsafe {
                let mut z = 1.;
                self.tab().controller.ZoomFactor(&mut z)?;
                self.tab().controller.SetZoomFactor(zoom(z, id))?;
            },
            STAR => {
                if let Some(u) = self.tab().url() {
                    self.marks.toggle(u)?;
                    self.refresh(false)?;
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
                    self.history.clear()?;
                    self.closed.clear();
                } else if choice >= 2 {
                    if let Some(u) = list.get(choice as usize - 2) {
                        self.tab().navigate(self.bar.settings.options, Some(u))?;
                    }
                }
            }
            _ => {}
        }
        self.tab().focus()
    }
}

struct App {
    profile: PathBuf,
    proxy: EventLoopProxy<Action>,
    env: ICoreWebView2Environment,
    browser: Option<Browser>,
}
impl App {
    fn create(&self, events: &ActiveEventLoop) -> Result<Browser> {
        let parent = events.create_window(
            Window::default_attributes()
                .with_title("Carbon Compatibility")
                .with_visible(!cfg!(test))
                .with_inner_size(LogicalSize::new(1100, 760))
                .with_min_inner_size(LogicalSize::new(680, 320))
                .with_clip_children(true),
        )?;
        // The parent is dropped after all tabs and the child window.
        let attrs = unsafe {
            Window::default_attributes().with_parent_window(Some(parent.window_handle()?.as_raw()))
        };
        let page = events.create_window(
            attrs
                .with_decorations(false)
                .with_resizable(false)
                .with_clip_children(true),
        )?;
        let bar = Bar::new(&parent, &page, self.proxy.clone(), &self.profile);
        let (session, previous) =
            Session::start_with_policy(&self.profile, bar.settings.options.restore(), |n| {
                bar.recover(n)
            });
        let mut browser = Browser {
            session,
            page_full: false,
            tabs: vec![],
            active: 0,
            next_id: 0,
            closed: vec![],
            env: self.env.clone(),
            proxy: self.proxy.clone(),
            marks: Library::open(self.profile.join("bookmarks.txt"))?,
            history: Library::open(self.profile.join("history.txt"))?,
            bar,
            page,
            parent,
        };
        browser.restore(previous)?;
        let requested = std::env::args()
            .nth(1)
            .and_then(|s| Url::parse(&s).ok())
            .filter(library::safe);
        if requested.is_some() || browser.tabs.is_empty() {
            browser.open(requested)?;
        }
        Ok(browser)
    }
}
impl ApplicationHandler<Action> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.browser.is_none() {
            match self.create(events) {
                Ok(b) => self.browser = Some(b),
                Err(e) => {
                    if cfg!(test) {
                        panic!("{e}")
                    } else {
                        alert(&e.to_string());
                    }
                    events.exit();
                }
            }
        }
    }
    fn user_event(&mut self, events: &ActiveEventLoop, event: Action) {
        if matches!(event, Action::BrowserLost) {
            if let Some(mut b) = self.browser.take() {
                b.checkpoint(false);
                drop(b);
                alert(
                    "The WebView2 browser process stopped. Reopen Carbon Compatibility to recover your tabs.",
                );
                events.exit();
            }
            return;
        }
        if let Some(b) = self.browser.as_mut() {
            if let Err(e) = b.event(event) {
                b.bar.error(&e.to_string());
            }
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(b) = self.browser.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested if id == b.parent.id() => {
                b.checkpoint(true);
                self.browser.take();
                events.exit();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if id == b.parent.id() {
                    b.bar.layout(&b.parent);
                    let _ = b.refresh(false);
                }
                let _ = b.tab().resize(&b.page);
            }
            WindowEvent::Moved(_) => unsafe {
                let _ = b.tab().controller.NotifyParentWindowPositionChanged();
            },
            _ => {}
        }
    }
}
fn alert(message: &str) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            &HSTRING::from("Carbon Compatibility"),
            MB_ICONERROR,
        );
    }
}
fn run() -> Result<()> {
    let profile =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing profile directory")?)
            .join("CarbonCompatibility");
    let profile = library::profile(profile)?;
    std::fs::create_dir_all(&profile)?;
    let env = environment(profile.join("WebView2"))?;
    let mut builder = EventLoop::<Action>::with_user_event();
    builder.with_msg_hook(|ptr| unsafe { bar::hook(ptr) });
    let events = builder.build()?;
    let mut app = App {
        env,
        profile,
        proxy: events.create_proxy(),
        browser: None,
    };
    events.run_app(&mut app)?;
    Ok(())
}
fn main() {
    // All controllers and the shared environment drop before COM shuts down.
    unsafe {
        if let Err(e) = CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() {
            alert(&e.to_string());
            return;
        }
        if let Err(e) = run() {
            alert(&e.to_string());
        }
        CoUninitialize();
    }
}

#[cfg(test)]
mod smoke;
