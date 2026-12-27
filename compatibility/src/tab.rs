use super::*;

pub(crate) fn environment(folder: PathBuf) -> Result<ICoreWebView2Environment> {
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
pub(crate) struct PopupRequest(
    pub(crate) ICoreWebView2NewWindowRequestedEventArgs,
    pub(crate) ICoreWebView2Deferral,
);
impl Drop for PopupRequest {
    fn drop(&mut self) {
        unsafe {
            let _ = self.1.Complete();
        }
    }
}
pub(crate) struct Tab {
    pub(crate) saved: Saved,
    pub(crate) cached_title: String,
    pub(crate) internal: Option<&'static str>,
    pub(crate) playing: bool,
    pub(crate) foreground: std::rc::Rc<std::cell::Cell<bool>>,

    pub(crate) crashed: bool,
    pub(crate) pending: std::rc::Rc<std::cell::RefCell<Vec<PopupRequest>>>,
    pub(crate) id: u64,
    pub(crate) controller: ICoreWebView2Controller,
    pub(crate) web: ICoreWebView2,
}
impl Drop for Tab {
    fn drop(&mut self) {
        unsafe {
            let _ = self.controller.Close();
        }
    }
}
impl Tab {
    pub(crate) fn new(
        id: u64,
        environment: ICoreWebView2Environment,
        page: &Window,
        proxy: EventLoopProxy<Action>,
        initial_background: Option<u32>,
    ) -> Result<Self> {
        let parent = HWND(handle(page) as _);
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                // Set the color before WebView2 creates its first surface. Setting
                // Controller2 alone can leave a white frame during construction.
                if let Some(rgb) = initial_background
                    && let Ok(env) = environment.cast::<ICoreWebView2Environment10>()
                    && let Ok(options) = env.CreateCoreWebView2ControllerOptions()
                    && let Ok(colors) = options.cast::<ICoreWebView2ControllerOptions3>()
                    && colors.SetDefaultBackgroundColor(Self::color(rgb)).is_ok()
                {
                    return env
                        .CreateCoreWebView2ControllerWithOptions(parent, &options, &handler)
                        .map_err(webview2_com::Error::WindowsError);
                }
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
    pub(crate) fn visible(&self, show: bool) -> Result<()> {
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
    pub(crate) fn find(&self) -> windows::core::Result<ICoreWebView2Find> {
        unsafe { self.web.cast::<ICoreWebView2_28>()?.Find() }
    }
    pub(crate) fn resize(&self, page: &Window) -> Result<()> {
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
    pub(crate) fn source(&self) -> Option<Url> {
        let mut value = PWSTR::null();
        unsafe {
            self.web.Source(&mut value).ok()?;
        }
        Url::parse(&take_pwstr(value)).ok()
    }
    pub(crate) fn url(&self) -> Option<Url> {
        self.source().filter(library::safe)
    }
    pub(crate) fn title(&self) -> String {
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
    pub(crate) fn label(&self) -> String {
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
    pub(crate) fn focus(&self) -> Result<()> {
        unsafe {
            self.controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)?;
        }
        Ok(())
    }
    fn color(rgb: u32) -> COREWEBVIEW2_COLOR {
        COREWEBVIEW2_COLOR {
            A: 255,
            R: (rgb >> 16) as u8,
            G: (rgb >> 8) as u8,
            B: rgb as u8,
        }
    }
    pub(crate) fn background(&self, rgb: u32) -> Result<()> {
        unsafe {
            self.controller
                .cast::<ICoreWebView2Controller2>()?
                .SetDefaultBackgroundColor(Self::color(rgb))?;
        }
        Ok(())
    }
    pub(crate) fn navigate(&self, options: settings::Options, url: Option<&Url>) -> Result<()> {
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
pub(crate) enum Slot {
    Deferred(Saved),
    Live(Tab),
}
impl Slot {
    pub(crate) fn live(&self) -> Option<&Tab> {
        if let Self::Live(t) = self {
            Some(t)
        } else {
            None
        }
    }
    pub(crate) fn live_mut(&mut self) -> Option<&mut Tab> {
        if let Self::Live(t) = self {
            Some(t)
        } else {
            None
        }
    }
    pub(crate) fn saved(&self) -> &Saved {
        match self {
            Self::Deferred(saved) => saved,
            Self::Live(t) => &t.saved,
        }
    }
    pub(crate) fn label(&self) -> String {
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
