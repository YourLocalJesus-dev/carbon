use super::*;

pub(crate) struct Browser {
    pub(crate) session: Session,
    pub(crate) page_full: bool,
    pub(crate) tabs: Vec<Slot>,
    pub(crate) active: usize,
    pub(crate) next_id: u64,
    pub(crate) closed: Vec<Url>,
    pub(crate) env: ICoreWebView2Environment,
    pub(crate) proxy: EventLoopProxy<Action>,
    pub(crate) marks: Library,
    pub(crate) history: Library,
    pub(crate) bar: Bar,
    pub(crate) page: Window,
    pub(crate) parent: Window,
}
impl Browser {
    pub(crate) fn checkpoint(&mut self, clean: bool) {
        let snapshot = Snapshot {
            tabs: self.tabs.iter().map(|t| t.saved().clone()).collect(),
            active: self.active,
        };
        self.session.save(&snapshot, clean);
        if self.session.failed {
            self.parent.set_title("Carbon — could not save session");
        }
    }
    pub(crate) fn full(&mut self, enabled: bool) -> Result<()> {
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
    pub(crate) fn leave_full(&mut self) -> Result<()> {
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
    pub(crate) fn tab(&self) -> &Tab {
        self.tabs[self.active]
            .live()
            .expect("active tab must be loaded")
    }
    pub(crate) fn refresh(&self, address: bool) -> Result<()> {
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
    pub(crate) fn select(&mut self, index: usize) -> Result<()> {
        self.activate(index, false)
    }
    fn activate(&mut self, index: usize, address_focus: bool) -> Result<()> {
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
                saved
                    .url
                    .is_none()
                    .then(|| self.bar.settings.options.home_background()),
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
        self.refresh(true)?;
        if address_focus {
            self.bar.edit();
        } else {
            self.tab().focus()?;
        }
        Ok(())
    }
    pub(crate) fn restore(&mut self, previous: Snapshot) -> Result<()> {
        self.tabs
            .extend(previous.tabs.into_iter().map(Slot::Deferred));
        if !self.tabs.is_empty() {
            self.select(previous.active)?;
        }
        Ok(())
    }
    pub(crate) fn open(&mut self, url: Option<Url>) -> Result<()> {
        self.next_id += 1;
        let tab = Tab::new(
            self.next_id,
            self.env.clone(),
            &self.page,
            self.proxy.clone(),
            url.is_none()
                .then(|| self.bar.settings.options.home_background()),
        )?;
        let mut tab = tab;
        tab.saved.url = url.clone().filter(library::safe);
        tab.navigate(self.bar.settings.options, url.as_ref())?;
        self.tabs.push(Slot::Live(tab));
        self.activate(self.tabs.len() - 1, url.is_none())
    }
    pub(crate) fn find_action(&mut self, cmd: usize) -> Result<()> {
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
    pub(crate) fn unload_background(&mut self) -> Result<()> {
        for (i, slot) in self.tabs.iter_mut().enumerate() {
            if i != self.active
                && let Slot::Live(t) = slot
                && t.saved.url.is_some()
                && !t.playing
                && t.pending.borrow().is_empty()
            {
                *slot = Slot::Deferred(t.saved.clone());
            }
        }
        self.refresh(false)
    }
    pub(crate) fn clear_data(&mut self) -> Result<()> {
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
    pub(crate) fn event(&mut self, event: Action) -> Result<()> {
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
                    None,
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
                        None,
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
                } else if choice >= 2
                    && let Some(u) = list.get(choice as usize - 2)
                {
                    self.tab().navigate(self.bar.settings.options, Some(u))?;
                }
            }
            _ => {}
        }
        self.tab().focus()
    }
}
