"""Connect the Windows compatibility surface to the native tab and window lifecycle."""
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
        #[cfg(windows)]
        if !self.tabs.borrow().iter().any(|tab| tab.webview.is_some()) { return; }''')
        change("struct Tab {\n    id: TabId,", """struct Tab {
    id: TabId,
    #[cfg(windows)]
    compat: Option<Rc<compat::Page>>,""")
        change('            webview: page.map(|page| self.new_page(page)),', '''            #[cfg(windows)]
            compat: compatibility.clone(),
            webview: page.map(|page| self.new_page(page)),''')
        change('        let page = url.clone().or_else(|| self.extensions.new_tab_page());', '''        let page = url.clone().or_else(|| self.extensions.new_tab_page());
        #[cfg(windows)]
        let compatibility = page.as_ref().filter(|url| compat::matches(url))
            .and_then(|url| compat::Page::start(&self.window, url));
        #[cfg(windows)]
        let page = page.filter(|_| compatibility.is_none());''')
        change('    pub fn load(&self, url: Url) {\n        let index = self.active.get();', '''    pub fn load(&self, url: Url) {
        #[cfg(windows)]
        let compat = compat::matches(&url);
        #[cfg(not(windows))]
        let compat = false;
        self.load_in(url, compat);
    }

    fn load_in(&self, url: Url, _compat: bool) {
        let index = self.active.get();
        #[cfg(windows)]
        {
            // Reuse the controller and its back stack across address-bar navigations.
            if _compat && self.compat().is_some_and(|p| p.load_url(&url)) {
                self.is_changed.set(true);
                self.window.request_redraw();
                return;
            }
            let next = if _compat { compat::Page::start(&self.window, &url) } else { None };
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
        change('        match webview {\n            Some(webview) => webview.load(url),', '''        #[cfg(windows)]
        if self.compat().is_some() {
            self.is_changed.set(true);
            self.is_switched.set(true);
            self.window.request_redraw();
            return;
        }
        match webview {
            Some(webview) => webview.load(url),''')
        change('    pub fn reload(&self) {', '''    pub fn reload(&self) {
        #[cfg(windows)]
        if let Some(p) = self.compat() { return p.reload(); }''')
        change('        // Frames ask here too, but not for what was just clicked.', '''        // Defer replacement until the end of Servo's navigation callback.
        #[cfg(windows)]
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
    #[cfg(windows)]
    compat_link: Option<Url>,''')
        for module in ("shortcuts", "webview"):
            name = "compat" if module == "webview" else module
            source += f'\n#[cfg(windows)]\npub(crate) mod {name} {{\n' + Path(__file__).with_name(module+'.rs').read_text("utf8") + '\n}\n'
    if path == "src/browser.rs":
        change('    lists::load(&ad_blocker, &list_folders);', '''    if cfg!(windows) && !options.is_hidden() && extensions.ids().is_empty() {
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
        change('            Ok(window) => self.windows.push(window),', '''            Ok(mut window) => {
                #[cfg(windows)]
                window.reveal(&self.options);
                self.windows.push(window);
            },''')
        change('            Ok(window) => {\n                self.shared = Some(window.shared.clone());',
               '''            Ok(mut window) => {
                #[cfg(windows)]
                window.reveal(&self.options);
                self.shared = Some(window.shared.clone());''')
        entry = 'pub fn run(options: Options) -> Result<(), Box<dyn Error>> {'
        change(entry, entry + '''
    #[cfg(windows)]
    Tabs::enable_webview(!options.is_hidden());''')
        change('        self.tabs.clean_up();', '''        self.tabs.clean_up();
        #[cfg(windows)]
        if let Some(command) = self.tabs.update_compat() {
            use crate::tabs::shortcuts::BrowserCommand as Cmd;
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
            }
        }''')
        change('        self.window.pre_present_notify();\n        self.context.present();', '''        self.window.pre_present_notify();
        self.context.present();
        #[cfg(windows)]
        self.tabs.fit_compat(self.menus.is_empty() && self.suggestions.is_none()
            && self.popup.is_none() && self.import.is_none()
            && overlay(&mut self.overlays, &self.tabs).is_none());''')
        change('    fn focus_address(&mut self, focus: bool) {', '''    fn focus_address(&mut self, focus: bool) {
        #[cfg(windows)]
        if focus && let Some(p) = self.tabs.compat() { p.focus_bar(); }''')
        change('                ("d", keys::COMMAND) => self.bookmark_page(),', '''                #[cfg(windows)]
                ("e", _) if modifiers == command_shift => self.tabs.switch_engine(),
                ("d", keys::COMMAND) => self.bookmark_page(),''')
        for action,flag in [('back','false'),('forward','true')]:
            change(f'    fn {action}(&mut self) {{', f'''    fn {action}(&mut self) {{
        #[cfg(windows)]
        if let Some(p) = self.tabs.compat() {{ return p.navigate({flag}); }}''')
            line=f'        can_go_{action}: page.is_some() && tabs.steps({flag}).is_some(),'
            change(line, '        #[cfg(not(windows))]\n'+line+f'''
        #[cfg(windows)]
        can_go_{action}: tabs.compat().map_or_else(|| page.is_some() && tabs.steps({flag}).is_some(), |p| p.can_go({flag})),''')
    return source
