use super::*;
use gtk::gdk::ModifierType as Mods;
use wk::{
    FindControllerExt, WebContextExt, WebInspectorExt, WebViewExt, WebsiteDataManagerExtManual,
};

impl Browser {
    fn button(self: &Rc<Self>, row: &gtk::Box, text: &str, key: &'static str) -> gtk::Button {
        let b = gtk::Button::with_label(text);
        let a = self.clone();
        b.connect_clicked(move |_| a.action(key));
        b.set_tooltip_text(Some(key));
        row.pack_start(&b, false, false, 0);
        b
    }
    pub fn setup(self: &Rc<Self>) {
        let shell = gtk::Box::new(Vertical, 0);
        self.win.add(&shell);
        self.top.set_border_width(5);
        shell.pack_start(&self.top, false, false, 0);
        for (name, key) in [
            ("☰", "Sidebar"),
            ("←", "Back"),
            ("→", "Forward"),
            ("↻", "Reload"),
            ("⌂", "Home"),
        ] {
            self.button(&self.top, name, key);
        }
        self.address
            .set_placeholder_text(Some("Search or enter an address"));
        self.top.pack_start(&self.address, true, true, 0);
        self.top.add(&self.star);
        self.star
            .set_tooltip_text(Some("Bookmark this page (Ctrl+D)"));
        self.top.add(&self.counter);
        self.counter
            .set_tooltip_text(Some("Search tabs (Ctrl+Shift+A)"));
        self.button(&self.top, "+", "New tab");
        let body = gtk::Box::new(Horizontal, 0);
        shell.pack_start(&body, true, true, 0);
        body.pack_start(&self.side, false, false, 0);
        self.side.set_border_width(5);
        for key in [
            "Bookmarks",
            "History",
            "Downloads",
            "DevTools",
            "Unload",
            "Clear data",
            "Settings",
        ] {
            self.button(&self.side, key, key);
        }
        self.book.set_scrollable(true);
        body.pack_start(&self.book, true, true, 0);
        body.pack_start(&self.dock, false, false, 0);
        self.dock.set_size_request(340, -1);
        self.dock.set_border_width(5);
        let tools = gtk::Box::new(Horizontal, 4);
        self.dock.pack_start(&tools, false, false, 0);
        for label in [
            "Elements", "Styles", "Network", "Timing", "Media", "Console",
        ] {
            self.mode.append_text(label)
        }
        self.mode.set_active(Some(0));
        tools.pack_start(&self.mode, true, true, 0);
        let reports = gtk::MenuButton::new();
        reports.set_label("Reports ▾");
        let menu = gtk::Menu::new();
        let engine = gtk::MenuItem::with_label("Web Inspector    Shift+F12");
        let app = self.clone();
        engine.connect_activate(move |_| app.action("Inspector"));
        menu.append(&engine);
        menu.append(&gtk::SeparatorMenuItem::new());
        let mut group = "";
        let mut sub = gtk::Menu::new();
        for (index, report) in carbon_core::reports::ALL.iter().enumerate() {
            if group != report.group {
                group = report.group;
                let item = gtk::MenuItem::with_label(group);
                sub = gtk::Menu::new();
                item.set_submenu(Some(&sub));
                menu.append(&item);
            }
            let item = gtk::MenuItem::with_label(report.name);
            let app = self.clone();
            item.connect_activate(move |_| app.show_report(index));
            sub.append(&item);
        }
        menu.show_all();
        reports.set_popup(Some(&menu));
        tools.pack_start(&reports, false, false, 0);
        let app = self.clone();
        self.mode.connect_changed(move |mode| {
            if let Some(i) = mode.active() {
                app.selected_report.set(None);
                app.ticket.set(app.ticket.get() + 1);
                app.command.set_text("");
                app.command.set_placeholder_text(Some(match i {
                    0 | 1 => "CSS selector (default body)",
                    2 => "Filter resource names",
                    5 => "Only run JavaScript you understand",
                    _ => "Run to refresh",
                }));
                if i != 5 {
                    app.inspect()
                } else {
                    app.report
                        .buffer()
                        .unwrap()
                        .set_text("Enter a JavaScript expression for this page.")
                }
            }
        });
        self.button(&tools, "Run", "Run");
        self.button(&tools, "×", "Hide tools");
        self.command
            .set_placeholder_text(Some("CSS selector, filter or console command"));
        self.dock.pack_start(&self.command, false, false, 0);
        self.report.set_editable(false);
        self.report.set_monospace(true);
        self.report.set_wrap_mode(gtk::WrapMode::WordChar);
        let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        scroll.add(&self.report);
        self.dock.pack_start(&scroll, true, true, 0);
        shell.pack_start(&self.find, false, false, 0);
        self.find.pack_start(&self.query, true, true, 0);
        self.query.set_placeholder_text(Some("Find in page"));
        for key in ["Previous", "Next", "Done"] {
            self.button(&self.find, key, key);
        }
        shell.pack_start(&self.status, false, false, 0);
        shell.show_all();
        self.top.set_widget_name("navigation");
        self.side.set_widget_name("sidebar");
        self.dock.set_widget_name("inspector");
        if let Some(screen) = gdk::Screen::default() {
            gtk::StyleContext::add_provider_for_screen(
                &screen,
                &self.css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        self.dock.hide();
        self.find.hide();
        self.style();
        let a = self.clone();
        self.address.connect_activate(move |_| a.go(false));
        let a = self.clone();
        self.command.connect_activate(move |_| a.inspect());
        let a = self.clone();
        self.star.connect_clicked(move |_| a.action("Bookmark"));
        let a = self.clone();
        self.counter.connect_clicked(move |_| a.list("Tabs"));
        let a = self.clone();
        self.query.connect_changed(move |_| a.search());
        let a = self.clone();
        self.query.connect_activate(move |_| a.action("Next"));
        let a = self.clone();
        self.win.connect_key_press_event(move |_, e| {
            let name = e.keyval().name().unwrap_or_default().to_lowercase();
            a.key(&name, e.state()).into()
        });
        let a = self.clone();
        self.book.connect_switch_page(move |_, _, i| {
            if let Some(t) = a.tab_at(i) {
                a.realize(&t, None);
            }
            a.find.hide();
            a.dock.hide();
            a.ticket.set(a.ticket.get() + 1);
            let a = a.clone();
            glib::idle_add_local_once(move || {
                a.refresh(true);
                a.checkpoint(false);
            });
        });
        let a = self.clone();
        self.book.connect_page_reordered(move |_, _, _| {
            a.refresh(false);
            a.checkpoint(false);
        });
        let a = self.clone();
        self.win.connect_delete_event(move |_, _| {
            a.checkpoint(true);
            gtk::main_quit();
            glib::Propagation::Stop
        });
    }
    pub fn style(&self) {
        let cfg = self.settings.borrow().options;
        for (b, (icon, name)) in self.side.children().iter().zip([
            ("★", "Bookmarks"),
            ("◷", "History"),
            ("↓", "Downloads"),
            ("‹›", "DevTools"),
            ("Ⅱ", "Unload"),
            ("⌫", "Clear data"),
            ("⚙", "Settings"),
        ]) {
            if let Some(b) = b.downcast_ref::<gtk::Button>() {
                b.set_label(if cfg.wide() { name } else { icon })
            }
        }
        let accent = ["#146559", "#6042b0", "#a34422", "#2d539e"][cfg.palette()];
        let css = include_str!("chrome.css").replace("@accent@", accent);
        if let Err(e) = self.css.load_from_data(css.as_bytes()) {
            eprintln!("{e}");
        }
    }
    pub fn fullscreen(&self, on: bool) {
        self.full.set(on);
        self.top.set_visible(!on);
        self.side.set_visible(!on);
        self.book.set_show_tabs(!on);
        self.status.set_visible(!on);
        if on {
            self.dock.hide();
            self.find.hide();
            self.win.fullscreen()
        } else {
            self.win.unfullscreen()
        }
    }
    fn go(self: &Rc<Self>, new: bool) {
        let result = self.settings.borrow().resolve(&self.address.text());
        match result {
            Ok(url) if new => self.open(Some(url)),
            Ok(url) => {
                if let Some(v) = self.view() {
                    v.grab_focus();
                    v.load_uri(url.as_str())
                }
            }
            Err(msg) => self.status.set_text(msg),
        }
    }
    fn search(&self) {
        if let Some(c) = self.view().and_then(|v| v.find_controller()) {
            let text = self.query.text();
            if text.is_empty() {
                c.search_finish()
            } else {
                c.search(
                    &text,
                    (wk::FindOptions::CASE_INSENSITIVE | wk::FindOptions::WRAP_AROUND).bits(),
                    10000,
                );
            }
        }
    }
    pub(super) fn show_report(self: &Rc<Self>, index: usize) {
        self.mode.set_active(None);
        self.selected_report.set(Some(index));
        self.command.set_text("");
        self.command.set_placeholder_text(Some(&format!(
            "Filter {}",
            carbon_core::reports::ALL[index].name
        )));
        self.inspect();
    }
    fn inspect(self: &Rc<Self>) {
        let Some(v) = self.view() else { return };
        let mode = self.mode.active_text().unwrap_or_default();
        let q = serde_json::to_string(self.command.text().as_str()).unwrap();
        let js = if let Some(index) = self.selected_report.get() {
            format!(
                "decodeURIComponent({})",
                carbon_core::reports::ALL[index].script(self.command.text().as_str())
            )
        } else {
            format!(
                "decodeURIComponent(({})(\"{}\",{}))",
                carbon_core::INSPECT_JS,
                mode,
                q
            )
        };
        let a = self.clone();
        let ticket = self.ticket.get() + 1;
        self.ticket.set(ticket);
        v.evaluate_javascript(&js, None, None, gio::Cancellable::NONE, move |r| {
            if a.ticket.get() == ticket {
                a.report
                    .buffer()
                    .unwrap()
                    .set_text(&r.map(|x| x.to_string()).unwrap_or_else(|e| e.to_string()));
            }
        });
    }
    fn list(self: &Rc<Self>, kind: &str) {
        let dialog = gtk::Dialog::with_buttons(
            Some(kind),
            Some(&self.win),
            gtk::DialogFlags::MODAL,
            &[("Close", gtk::ResponseType::Cancel)],
        );
        dialog.set_default_size(620, 420);
        let search = gtk::SearchEntry::new();
        let rows = gtk::ListBox::new();
        let sc = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        sc.add(&rows);
        dialog.content_area().pack_start(&search, false, false, 4);
        dialog.content_area().pack_start(&sc, true, true, 4);
        let mut entries = Vec::new();
        if kind == "Tabs" {
            for i in 0..self.book.n_pages() {
                let t = self.tab_at(i).unwrap();
                entries.push(format!(
                    "{}   {}   {}",
                    i + 1,
                    t.label.text(),
                    t.saved
                        .borrow()
                        .url
                        .as_ref()
                        .filter(|u| library::safe(u))
                        .map(Url::as_str)
                        .unwrap_or("")
                ));
            }
        } else {
            let data = if kind == "Bookmarks" {
                self.marks.borrow()
            } else {
                self.history.borrow()
            };
            entries.extend(data.items.iter().map(ToString::to_string));
        }
        for entry in &entries {
            let l = gtk::Label::new(Some(entry));
            l.set_xalign(0.0);
            l.set_margin_top(7);
            l.set_margin_bottom(7);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            rows.add(&l);
        }
        let list = rows.clone();
        let names = entries.clone();
        search.connect_search_changed(move |s| {
            for (row, name) in list.children().iter().zip(&names) {
                row.set_visible(name.to_lowercase().contains(&s.text().to_lowercase()));
            }
        });
        let d = dialog.downgrade();
        rows.connect_row_activated(move |list, r| {
            list.select_row(Some(r));
            if let Some(d) = d.upgrade() {
                d.response(gtk::ResponseType::Ok)
            }
        });
        dialog.show_all();
        search.grab_focus();
        if dialog.run() == gtk::ResponseType::Ok
            && let Some(r) = rows.selected_row()
        {
            let i = r.index() as usize;
            if kind == "Tabs" {
                self.select(i as u32)
            } else if let Ok(u) = Url::parse(&entries[i]) {
                self.open(Some(u))
            }
        }
        dialog.close();
    }
    pub fn action(self: &Rc<Self>, key: &str) {
        let Some(v) = self.view() else { return };
        let t = self.current().unwrap();
        let i = self.book.current_page().unwrap();
        let n = self.book.n_pages();
        if self.full.get()
            && matches!(
                key,
                "Address"
                    | "New tab"
                    | "Next tab"
                    | "Previous tab"
                    | "Close"
                    | "Find"
                    | "Settings"
                    | "DevTools"
            )
        {
            self.fullscreen(false);
        }
        match key {
            "Address" => {
                self.address.grab_focus();
                self.address.select_region(0, -1);
            }
            "Back" => v.go_back(),
            "Forward" => v.go_forward(),
            "Reload" => v.reload(),
            "Home" => self.home(&v),
            "New tab" => self.open(None),
            "Duplicate" => self.open(web(&v)),
            "Close" => self.close(&t),
            "Reopen" => {
                let url = self.closed.borrow_mut().pop();
                if url.is_some() {
                    self.open(url)
                }
            }
            "Next tab" => self.select((i + 1) % n),
            "Previous tab" => self.select((i + n - 1) % n),
            "Move left" => self.book.reorder_child(&t.page, Some(i.saturating_sub(1))),
            "Move right" => self.book.reorder_child(&t.page, Some((i + 1).min(n - 1))),
            "Bookmark" => {
                if let Some(u) = web(&v) {
                    if self.marks.borrow_mut().toggle(u).is_err() {
                        self.status.set_text("Could not update bookmarks")
                    }
                    self.refresh(false);
                }
            }
            "History" | "Bookmarks" | "Tabs" => self.list(key),
            "Settings" => {
                let u = self.settings.borrow().resolve("carbon://settings").unwrap();
                self.open(Some(u))
            }
            "Sidebar" => {
                let _ = self.settings.borrow_mut().sidebar();
                self.style();
            }
            "Mute" => {
                v.set_is_muted(!v.is_muted());
                t.saved.borrow_mut().muted = v.is_muted();
                self.checkpoint(false);
            }
            "Zoom in" => v.set_zoom_level((v.zoom_level() + 0.1).min(5.0)),
            "Zoom out" => v.set_zoom_level((v.zoom_level() - 0.1).max(0.25)),
            "Reset" => v.set_zoom_level(1.0),
            "Fullscreen" => self.fullscreen(!self.full.get()),
            "Find" => {
                self.find.show();
                self.query.grab_focus();
                self.query.select_region(0, -1);
                self.search();
            }
            "Next" | "Previous" if !self.find.is_visible() => self.action("Find"),
            "Next" | "Previous" | "Done" => {
                if let Some(c) = v.find_controller() {
                    match key {
                        "Next" => c.search_next(),
                        "Previous" => c.search_previous(),
                        _ => {
                            c.search_finish();
                            self.find.hide();
                            v.grab_focus();
                        }
                    }
                }
            }
            "Unload" => {
                if confirm(
                    &self.win,
                    "Unload inactive pages? Unsaved forms on them may be lost. Playing audio stays active.",
                ) {
                    for other in self.tabs.borrow().iter() {
                        if Rc::ptr_eq(other, &t) || other.saved.borrow().url.is_none() {
                            continue;
                        }
                        if other
                            .view
                            .borrow()
                            .as_ref()
                            .is_some_and(|x| !x.is_playing_audio())
                            && let Some(view) = other.view.take()
                        {
                            other.page.remove(&view);
                        }
                    }
                }
            }
            "Clear data" => {
                if confirm(
                    &self.win,
                    "Clear browsing history, cookies and site data? This can sign you out.",
                ) {
                    self.closed.borrow_mut().clear();
                    if self.history.borrow_mut().clear().is_err() {
                        self.status.set_text("Could not clear history")
                    }
                    if let Some(m) = self.context.website_data_manager() {
                        m.clear(
                            wk::WebsiteDataTypes::ALL,
                            glib::TimeSpan::from_seconds(0),
                            gio::Cancellable::NONE,
                            |r| {
                                if let Err(e) = r {
                                    eprintln!("{e}")
                                }
                            },
                        );
                    }
                }
            }
            "Downloads" => {
                if let Some(dir) = glib::user_special_dir(glib::UserDirectory::Downloads) {
                    let _ = gio::AppInfo::launch_default_for_uri(
                        &gio::File::for_path(dir).uri(),
                        gio::AppLaunchContext::NONE,
                    );
                }
            }
            "External" => {
                if let Some(u) = web(&v) {
                    let _ = gio::AppInfo::launch_default_for_uri(
                        u.as_str(),
                        gio::AppLaunchContext::NONE,
                    );
                }
            }
            "Save" => {
                if let Some(u) = web(&v) {
                    v.download_uri(u.as_str());
                }
            }
            "Print" => script(&v, "window.print()"),
            "Inspector" => {
                if let Some(inspector) = v.inspector() {
                    inspector.show()
                }
            }
            "Run" => self.inspect(),
            "Hide tools" => self.dock.hide(),
            "DevTools" if self.dock.is_visible() => self.dock.hide(),
            "Elements" | "DevTools" | "Console" => {
                self.mode
                    .set_active(Some(if key == "Console" { 5 } else { 0 }));
                self.command.set_text("");
                self.dock.show();
                self.command.grab_focus();
                if key != "Console" {
                    self.inspect()
                } else {
                    self.report
                        .buffer()
                        .unwrap()
                        .set_text("Only run JavaScript you understand.")
                }
            }
            "Esc" => {
                if self.full.get() {
                    self.fullscreen(false)
                } else if self.find.is_visible() {
                    self.action("Done")
                } else {
                    self.dock.hide();
                    self.refresh(true);
                    v.grab_focus();
                }
            }
            _ => {}
        }
    }
    fn key(self: &Rc<Self>, name: &str, state: Mods) -> bool {
        let ctrl = state.contains(Mods::CONTROL_MASK);
        let shift = state.contains(Mods::SHIFT_MASK);
        let alt = state.contains(Mods::MOD1_MASK);
        let action = match name {
            "escape"
                if self.full.get()
                    || self.dock.is_visible()
                    || self.find.is_visible()
                    || self.address.has_focus() =>
            {
                "Esc"
            }
            "f11" => "Fullscreen",
            "f5" => "Reload",
            "f6" => "Address",
            "f12" if shift => "Inspector",
            "f12" => "DevTools",
            "f3" if shift => "Previous",
            "f3" => "Next",
            "return" if alt && self.address.has_focus() => {
                self.go(true);
                return true;
            }
            "return" if shift && self.query.has_focus() => "Previous",
            "left" if alt => "Back",
            "right" if alt => "Forward",
            "home" if alt => "Home",
            "d" if alt => "Address",
            _ if !ctrl => return false,
            "a" if shift => "Tabs",
            "t" if shift => "Reopen",
            "k" if shift => "Duplicate",
            "m" if shift => "Unload",
            "b" if shift => "Sidebar",
            "i" if shift => "DevTools",
            "c" if shift => "Elements",
            "j" if shift => "Console",
            "o" if shift => "External",
            "delete" if shift => "Clear data",
            "page_up" if shift => "Move left",
            "page_down" if shift => "Move right",
            "t" => "New tab",
            "l" => "Address",
            "w" | "f4" => "Close",
            "r" => "Reload",
            "m" => "Mute",
            "tab" if shift => "Previous tab",
            "tab" | "page_down" => "Next tab",
            "iso_left_tab" | "page_up" => "Previous tab",
            "d" => "Bookmark",
            "h" => "History",
            "b" => "Bookmarks",
            "f" => "Find",
            "g" if shift => "Previous",
            "g" => "Next",
            "comma" => "Settings",
            "j" => "Downloads",
            "s" => "Save",
            "p" => "Print",
            "plus" | "equal" | "kp_add" => "Zoom in",
            "minus" | "kp_subtract" => "Zoom out",
            "0" => "Reset",
            _ => {
                if let Ok(i @ 1..=9) = name.parse::<u32>() {
                    self.select(if i == 9 {
                        self.book.n_pages() - 1
                    } else {
                        i - 1
                    });
                    return true;
                } else {
                    return false;
                }
            }
        };
        self.action(action);
        true
    }
}
