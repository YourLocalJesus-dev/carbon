"""Connect the system's web view to the native tab and window lifecycle."""
from pathlib import Path


def integrate(path, source, replace):
    def change(old, new):
        nonlocal source
        source = replace(source, old, new)

    if path == "src/ad_block/mod.rs":
        change("    loaded: Mutex<Loaded>,", """    loaded: Mutex<Loaded>,
    pending_lists: Mutex<Option<lists::Folders>>,""")
    if path == "src/ad_block/lists.rs":
        change("/// Reads the lists on another thread.", """/// WebView2 does not use Servo filters. Start the existing worker before
/// constructing the first Servo view, preserving its first-request barrier.
pub fn defer(blocker: &Arc<AdBlocker>, folders: &Folders) {
    *super::lock(&blocker.pending_lists) = Some(folders.clone());
}

pub fn activate(blocker: &Arc<AdBlocker>) {
    let pending = super::lock(&blocker.pending_lists).take();
    if let Some(folders) = pending {
        load(blocker, &folders);
    }
}

/// Reads the lists on another thread.""")
        change('                    Ok(true) => blocker.set_filters(folders.read()),',
               '''                    Ok(true) if super::lock(&blocker.pending_lists).is_none() => {
                        blocker.set_filters(folders.read());
                    }
                    Ok(true) => {}''')
    if path == "src/tabs.rs":
        entry = '    fn prepare(&self, builder: WebViewBuilder) -> WebViewBuilder {'
        change(entry, entry + '\n        sanderling::ad_block::lists::activate(&self.ad_blocker);')
        change('    pub fn get_ready_to_draw(&self) {', '''    pub fn get_ready_to_draw(&self) {
        if !self.tabs.borrow().iter().any(|tab| tab.webview.is_some()) { return; }''')
        change("struct Tab {\n    id: TabId,", """struct Tab {
    id: TabId,
    compat: Option<Rc<compat::Page>>,""")
        change('            webview: page.map(|page| self.new_page(page)),', '''            compat: compatibility.clone(),
            webview: page.map(|page| self.new_page(page)),''')
        change('        let page = url.clone().or_else(|| self.extensions.new_tab_page());', '''        let page = url.clone().or_else(|| self.extensions.new_tab_page());
        let compatibility = page.as_ref().filter(|url| compat::matches(url))
            .and_then(|url| compat::Page::start(&self.window, url));
        let page = page.filter(|_| compatibility.is_none());''')
        change('    pub fn load(&self, url: Url) {\n        let index = self.active.get();', '''    pub fn load(&self, url: Url) {
        let compat = compat::matches(&url);
        self.load_in(url, compat);
    }

    fn load_in(&self, url: Url, is_compat: bool) {
        let index = self.active.get();
        {
            // Reuse the controller and its back stack across address-bar navigations.
            if is_compat && self.compat().is_some_and(|p| p.load_url(&url)) {
                self.is_changed.set(true);
                self.window.request_redraw();
                return;
            }
            let next = if is_compat { compat::Page::start(&self.window, &url) } else { None };
            let (last, previous) = {
                let mut tabs = self.tabs.borrow_mut();
                let Some(tab) = tabs.get_mut(index) else { return };
                let last = tab.compat.take();
                let previous = if next.is_some() { tab.webview.take() } else { None };
                if next.is_some() || last.is_some() {
                    tab.history = Default::default();
                    tab.has_page = false;
                    tab.has_head = false;
                }
                tab.compat = next;
                (last, previous)
            };
            drop(last);
            if let Some(view) = previous { self.leave(view); }
        }''')
        change('        match webview {\n            Some(webview) => webview.load(url),', '''        if self.compat().is_some() {
            self.is_changed.set(true);
            self.is_switched.set(true);
            self.window.request_redraw();
            return;
        }
        match webview {
            Some(webview) => webview.load(url),''')
        change('    pub fn reload(&self) {', '''    pub fn reload(&self) {
        if let Some(p) = self.compat() { return p.reload(); }''')
        change('        // Frames ask here too, but not for what was just clicked.', '''        // Defer replacement until the end of Servo's navigation callback.
        if request.is_top_level && self.is_active(&webview) && compat::matches(&request.url)
            && !webview.url().as_ref().is_some_and(compat::matches)
            && self.link.borrow().as_ref() == Some(&request.url)
        {
            self.update(&webview, |tab| tab.compat_link = Some(request.url.clone()));
            self.window.request_redraw();
            return request.deny();
        }
        // Frames ask here too, but not for what was just clicked.''')
        change('    compat: Option<Rc<compat::Page>>,', '''    compat: Option<Rc<compat::Page>>,
    compat_link: Option<Url>,''')
        # Nothing slept in tabs of the web view, which have no Servo page.
        change('        if let Some(time) = memory::set_aside_when_idle(now) {', '''        if let Some(sleep_after) = self.sleep_after.get()
            && let Some(time) = self.rest_compat(now, sleep_after)
        {
            at(time);
        }
        if let Some(time) = memory::set_aside_when_idle(now) {''')
        def read(name):
            return Path(__file__).with_name(name).read_text("utf8")
        source += f'''
pub(crate) mod shortcuts {{
{read("shortcuts.rs")}
}}
pub(crate) mod compat {{
{read("webtabs.rs")}
#[cfg(windows)]
mod page {{
{read("webview.rs")}
}}
#[cfg(not(windows))]
mod page {{
{read("webkit.rs")}
}}
}}
'''
    if path == "src/browser/main_menu.rs":
        change("let has_page = self.tabs.page().is_some();",
               "let has_page = self.tabs.page().is_some() || self.tabs.compat().is_some();")
    if path == "src/browser/print_page.rs":
        change("        self.start_printing(None);", '''        if let Some(p) = self.tabs.compat() {
            return p.print();
        }
        self.start_printing(None);''')
    if path == "src/find_bar.rs":
        change("    pub page: WebViewId,", "    /// None for one in the system's web view.\n    pub page: Option<WebViewId>,")
        change("        page: WebViewId,\n", "        page: Option<WebViewId>,\n")
    if path == "src/browser/finding.rs":
        change("        let Some(page) = self.tabs.page() else { return };\n        self.close_popup();", '''        let (page, web) = (self.tabs.page(), self.tabs.compat());
        if page.is_none() && web.is_none() {
            return;
        }
        self.close_popup();''')
        change("                    page.id(),", "                    page.as_ref().map(|page| page.id()),")
        change("            page.set_focused(false);\n            let area", '''            if let Some(page) = &page {
                page.set_focused(false);
            }
            if let Some(web) = &web {
                web.focus_bar();
            }
            let area''')
        change("        if let Some(page) = self.tabs.get(bar.page) {", '''        if bar.page.is_none()
            && let Some(web) = self.tabs.compat()
        {
            web.stop_finding(&format!("({FIND})('', 'close')"));
            if !self.is_address_focused {
                web.focus_page();
            }
        }
        if let Some(page) = bar.page.and_then(|page| self.tabs.get(page)) {''')
        change("        let (Some(bar), Some(page)) = (&self.find_bar, self.tabs.page()) else {", '''        if let (Some(bar), Some(web)) = (&self.find_bar, self.tabs.compat()) {
            let words = serde_json::to_string(bar.field.text()).unwrap_or_default();
            return web.find(&format!("({FIND})({words}, '{action}')"));
        }
        let (Some(bar), Some(page)) = (&self.find_bar, self.tabs.page()) else {''')
    if path == "src/browser.rs":
        change('    lists::load(&ad_blocker, &list_folders);', '''    if !options.is_hidden() && extensions.ids().is_empty() {
        lists::defer(&ad_blocker, &list_folders);
    } else {
        lists::load(&ad_blocker, &list_folders);
    }''')
        # Windows can expose the default white client area while Servo starts.
        change('.with_visible(!options.is_hidden() && !options.left_monitor)',
               '.with_visible(!cfg!(windows) && !options.is_hidden() && !options.left_monitor)')
        change('if options.left_monitor && !options.is_hidden() {',
               'if !cfg!(windows) && options.left_monitor && !options.is_hidden() {')
        change('    fn measurement(', '''    #[cfg(windows)]
    fn reveal(&mut self, options: &Options) {
        if !options.is_hidden() {
            self.update_start_page();
            self.draw();
            self.window.set_visible(true);
            self.window.request_redraw();
        }
    }

    fn measurement(''')
        change('            Ok(window) => self.windows.push(window),', '''            Ok(window) => {
                #[cfg(windows)]
                let mut window = window;
                #[cfg(windows)]
                window.reveal(&self.options);
                self.windows.push(window);
            },''')
        change('            Ok(window) => {\n                self.shared = Some(window.shared.clone());',
               '''            Ok(window) => {
                #[cfg(windows)]
                let mut window = window;
                #[cfg(windows)]
                window.reveal(&self.options);
                self.shared = Some(window.shared.clone());''')
        change('    let event_loop = EventLoop::<Wake>::with_user_event().build()?;', '''    #[cfg(target_os = "linux")]
    let (event_loop, has_web) = crate::tabs::compat::event_loop(!options.is_hidden())?;
    #[cfg(not(target_os = "linux"))]
    let (event_loop, has_web) =
        (EventLoop::<Wake>::with_user_event().build()?, !options.is_hidden());''')
        change('        is_waking: Arc::default(),\n    };', '''        is_waking: Arc::default(),
    };
    Tabs::enable_webview(has_web, waker.clone_box());''')
        # GTK's work wakes the loop too, often once for every picture. That needs no turn.
        change('struct Wake;', "/// Whether it is only GTK that has work.\npub(crate) struct Wake(pub(crate) bool);")
        change('self.event_loop.send_event(Wake);', 'self.event_loop.send_event(Wake(false));')
        change('fn user_event(&mut self, event_loop: &ActiveEventLoop, _: Wake) {', '''fn user_event(&mut self, event_loop: &ActiveEventLoop, wake: Wake) {
        if wake.0 {
            return;
        }''')
        change('''        if self.is_awake {
            self.turn(event_loop);
        }
    }

    fn window_event''', '''        #[cfg(target_os = "linux")]
        crate::tabs::compat::pump();
        if self.is_awake {
            self.turn(event_loop);
        }
        #[cfg(target_os = "linux")]
        crate::tabs::compat::arm();
    }

    fn window_event''')
        # The system gives the focus to the window, and the page is what the user was in.
        change('                browser.refresh_bookmarks();\n                browser.shared.text_size', '''                browser.refresh_bookmarks();
                #[cfg(not(windows))]
                if !browser.is_address_focused
                    && browser.editor.is_none()
                    && !browser.is_finding()
                    && let Some(p) = browser.tabs.compat()
                {
                    p.focus_page();
                }
                browser.shared.text_size''')
        change("""    fn zoom(&self, larger: Option<bool>) {""", """    fn zoom(&self, larger: Option<bool>) {
        if let Some(p) = self.tabs.compat() {
            return p.set_zoom(match larger {
                Some(_) => next_zoom(p.zoom(), larger),
                None => self.tabs.zoom.get(),
            });
        }""")
        change('        self.tabs.clean_up();', '''        self.tabs.clean_up();
        let command = self.tabs.update_compat();
        if let (Some(bar), Some(p)) = (&self.find_bar, self.tabs.compat())
            && let Some(found) = p.take_found()
        {
            bar.answer.set(Some(found));
            self.window.request_redraw();
        }
        if let Some(command) = command {
            use crate::tabs::shortcuts::{BrowserCommand as Cmd, PageCommand};
            match command {
                Cmd::SwitchEngine => self.tabs.switch_engine(),
                Cmd::Address => self.focus_address(true),
                Cmd::NewTab => { self.tabs.open(None, true); },
                Cmd::CloseTab => self.tabs.close(self.tabs.active_index()),
                Cmd::Step(forward) => self.tabs.step(forward),
                Cmd::Bookmark => self.bookmark_page(),
                Cmd::Reopen => self.reopen_tab(),
                Cmd::Window(private) => self.open_window(None, private),
                Cmd::Fullscreen => self.tabs.set_fullscreen(!self.tabs.is_fullscreen.get()),
                Cmd::ToggleBar => self.toggle_bar(),
                Cmd::History => self.open_history_menu(),
                Cmd::OpenFile => self.open_file(),
                Cmd::Page(command) => match command {
                    PageCommand::Reload => self.reload(),
                    PageCommand::Go(false) => self.back(),
                    PageCommand::Go(true) => self.forward(),
                    PageCommand::Find => self.open_find_bar(),
                    PageCommand::FindNext(forward) => self.find_next(forward),
                    PageCommand::Print => self.print_page(),
                    PageCommand::Zoom(larger) => self.zoom(larger),
                    PageCommand::Downloads => self.show_downloads(),
                    PageCommand::Select(number) => self.tabs.activate(match number {
                        9 => self.tabs.count().saturating_sub(1),
                        number => number - 1,
                    }),
                    PageCommand::CloseWindow => self.is_closing = true,
                },
            }
        }''')
        change('        self.window.pre_present_notify();\n        self.context.present();\n    }', '''        self.window.pre_present_notify();
        self.context.present();
        self.fit_web();
    }

    /// Puts the page of the system's web view where it belongs. It lies above all that the browser
    /// draws, so it makes way for lists and windows.
    fn fit_web(&mut self) {
        let is_covered = !self.menus.is_empty() || self.suggestions.is_some()
            || self.popup.is_some() || self.import.is_some() || self.download_list.is_some()
            || self.editor.is_some() || self.printing.is_some()
            || overlay(&mut self.overlays, &self.tabs).is_some();
        let bar = self.find_bar.as_ref().map_or(0.0, |bar| bar.area().height());
        self.tabs.fit_compat(!is_covered, bar.ceil() as u32);
    }''')
        # Before the next picture, which never comes for a window that was minimized.
        change('''            printing.window.arrange(room);
        }
    }

    fn overlay_key''', '''            printing.window.arrange(room);
        }
        self.fit_web();
    }

    fn overlay_key''')
        change('    fn focus_address(&mut self, focus: bool) {', '''    fn focus_address(&mut self, focus: bool) {
        if let Some(p) = self.tabs.compat() {
            if focus { p.focus_bar() } else { p.focus_page() }
        }''')
        change('                ("d", keys::COMMAND) => self.bookmark_page(),', '''                ("e", _) if modifiers == command_shift => self.tabs.switch_engine(),
                ("d", keys::COMMAND) => self.bookmark_page(),''')
        for action,flag in [('back','false'),('forward','true')]:
            change(f'    fn {action}(&mut self) {{', f'''    fn {action}(&mut self) {{
        if let Some(p) = self.tabs.compat() {{ return p.navigate({flag}); }}''')
            line=f'        can_go_{action}: page.is_some() && tabs.steps({flag}).is_some(),'
            change(line, f'''        can_go_{action}: tabs.compat().map_or_else(|| page.is_some() && tabs.steps({flag}).is_some(), |p| p.can_go({flag})),''')
    return source
