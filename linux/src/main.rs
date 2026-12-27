//! Native Linux host. All GTK and WebKit objects stay on the GTK thread.
mod controls;
mod smoke;

use carbon_core::{library, session, settings};
use gtk::{
    Orientation::{Horizontal, Vertical},
    gdk, gio, glib,
    prelude::*,
};
use library::Library;
use session::{Saved, Session, Snapshot};
use settings::Settings;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};
use url::Url;
use webkit2gtk::{
    self as wk, CookieManagerExt, DownloadExt, PolicyDecisionExt, ResponsePolicyDecisionExt,
    SettingsExt, WebContextExt, WebViewExt,
};

struct Tab {
    page: gtk::Box,
    label: gtk::Label,
    saved: RefCell<Saved>,
    view: RefCell<Option<wk::WebView>>,
}
struct Browser {
    win: gtk::Window,
    top: gtk::Box,
    book: gtk::Notebook,
    address: gtk::Entry,
    counter: gtk::Button,
    star: gtk::Button,
    side: gtk::Box,
    find: gtk::Box,
    query: gtk::Entry,
    dock: gtk::Box,
    report: gtk::TextView,
    mode: gtk::ComboBoxText,
    selected_report: Cell<Option<usize>>,
    css: gtk::CssProvider,
    command: gtk::Entry,
    status: gtk::Label,
    context: wk::WebContext,
    settings: RefCell<Settings>,
    history: RefCell<Library>,
    marks: RefCell<Library>,
    closed: RefCell<Vec<Url>>,
    tabs: RefCell<Vec<Rc<Tab>>>,
    session: RefCell<Session>,
    full: Cell<bool>,
    ticket: Cell<u64>,
}

fn uri(v: &wk::WebView) -> Option<Url> {
    Url::parse(v.uri()?.as_str()).ok()
}
fn web(v: &wk::WebView) -> Option<Url> {
    uri(v).filter(library::safe)
}
fn script(v: &wk::WebView, js: &str) {
    v.evaluate_javascript(js, None, None, gio::Cancellable::NONE, |_| {});
}
fn confirm(win: &gtk::Window, message: &str) -> bool {
    let d = gtk::MessageDialog::new(
        Some(win),
        gtk::DialogFlags::MODAL,
        gtk::MessageType::Question,
        gtk::ButtonsType::YesNo,
        message,
    );
    let yes = d.run() == gtk::ResponseType::Yes;
    d.close();
    yes
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    glib::set_prgname(Some("carbon-browser"));
    gtk::init()?;
    let test = std::env::args().nth(1).as_deref() == Some("--self-test");
    let root = if test {
        use std::os::unix::fs::DirBuilderExt;
        let p = std::env::temp_dir().join(format!(
            "carbon-test-{}-{}",
            std::process::id(),
            glib::monotonic_time()
        ));
        std::fs::DirBuilder::new().mode(0o700).create(&p)?;
        p
    } else {
        library::profile(glib::user_data_dir().join("carbon"))?
    };
    std::fs::create_dir_all(&root)?;
    let app = Browser::start(root.clone())?;
    if test {
        smoke::run(&app);
        std::fs::remove_dir_all(root)?;
    } else {
        gtk::main();
    }
    Ok(())
}

impl Browser {
    fn start(root: PathBuf) -> Result<Rc<Self>, Box<dyn std::error::Error>> {
        let config = Settings::load(&root);
        let win = gtk::Window::new(gtk::WindowType::Toplevel);
        win.set_default_size(1150, 760);
        win.set_title("Carbon");
        let (session, previous) =
            Session::start_with_policy(&root, config.options.restore(), |n| {
                confirm(
                    &win,
                    &format!("Carbon closed unexpectedly. Restore {n} tabs?"),
                )
            });
        let manager = wk::WebsiteDataManager::builder()
            .base_data_directory(root.join("WebKit").to_string_lossy().as_ref())
            .base_cache_directory(root.join("Cache").to_string_lossy().as_ref())
            .build();
        let context = wk::WebContext::with_website_data_manager(&manager);
        if let Some(c) = context.cookie_manager() {
            c.set_persistent_storage(
                &root.join("cookies.sqlite").to_string_lossy(),
                wk::CookiePersistentStorage::Sqlite,
            );
        }
        let app = Rc::new(Self {
            win,
            context,
            session: RefCell::new(session),
            settings: RefCell::new(config),
            marks: RefCell::new(Library::open(root.join("bookmarks.txt"))?),
            history: RefCell::new(Library::open(root.join("history.txt"))?),
            closed: Default::default(),
            tabs: Default::default(),
            ticket: Default::default(),
            full: Default::default(),
            top: gtk::Box::new(Horizontal, 4),
            book: gtk::Notebook::new(),
            address: gtk::Entry::new(),
            counter: gtk::Button::new(),
            star: gtk::Button::new(),
            side: gtk::Box::new(Vertical, 4),
            find: gtk::Box::new(Horizontal, 4),
            query: gtk::Entry::new(),
            dock: gtk::Box::new(Vertical, 4),
            report: gtk::TextView::new(),
            mode: gtk::ComboBoxText::new(),
            selected_report: Cell::new(None),
            css: gtk::CssProvider::new(),
            command: gtk::Entry::new(),
            status: gtk::Label::new(None),
        });
        app.setup();
        app.downloads();
        let first = previous.active;
        for saved in previous.tabs {
            app.append(saved, None);
        }
        if app.book.n_pages() == 0 {
            app.open(None);
        } else {
            app.select(first as u32);
        }
        app.win.show();
        app.checkpoint(false);
        Ok(app)
    }
    fn tab_at(&self, i: u32) -> Option<Rc<Tab>> {
        let page = self.book.nth_page(Some(i))?;
        self.tabs
            .borrow()
            .iter()
            .find(|tab| tab.page == page)
            .cloned()
    }
    fn current(&self) -> Option<Rc<Tab>> {
        self.tab_at(self.book.current_page()?)
    }
    fn view(&self) -> Option<wk::WebView> {
        self.current()?.view.borrow().clone()
    }
    fn checkpoint(&self, clean: bool) {
        let Some(active) = self.book.current_page() else {
            return;
        };
        let tabs = (0..self.book.n_pages())
            .filter_map(|i| self.tab_at(i).map(|t| t.saved.borrow().clone()))
            .collect::<Vec<_>>();
        if tabs.len() != self.book.n_pages() as usize {
            return;
        }
        let mut s = self.session.borrow_mut();
        s.save(
            &Snapshot {
                active: active as usize,
                tabs,
            },
            clean,
        );
        if s.failed {
            self.status.set_text("Could not save session");
        }
    }
    fn append(self: &Rc<Self>, saved: Saved, related: Option<&wk::WebView>) -> Rc<Tab> {
        let name = saved
            .url
            .as_ref()
            .and_then(Url::host_str)
            .unwrap_or("New tab");
        let label = gtk::Label::new(Some(name));
        label.set_max_width_chars(20);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let tab = Rc::new(Tab {
            page: gtk::Box::new(Vertical, 0),
            label,
            saved: RefCell::new(saved),
            view: Default::default(),
        });
        let header = gtk::Box::new(Horizontal, 6);
        header.add(&tab.label);
        let close = gtk::Button::with_label("×");
        close.set_relief(gtk::ReliefStyle::None);
        let app = self.clone();
        let t = tab.clone();
        close.connect_clicked(move |_| app.close(&t));
        header.add(&close);
        header.show_all();
        tab.page.show();
        self.tabs.borrow_mut().push(tab.clone());
        if let Some(parent) = related {
            self.realize(&tab, Some(parent));
        }
        self.book.append_page(&tab.page, Some(&header));
        self.book.set_tab_reorderable(&tab.page, true);
        tab
    }
    fn select(self: &Rc<Self>, i: u32) {
        if let Some(tab) = self.tab_at(i) {
            self.realize(&tab, None);
            self.book.set_current_page(Some(i));
            self.refresh(true);
            self.checkpoint(false);
        }
    }
    fn open(self: &Rc<Self>, url: Option<Url>) {
        let blank = url.is_none();
        self.append(Saved { url, muted: false }, None);
        self.select(self.book.n_pages() - 1);
        if blank {
            self.address.grab_focus();
        }
    }
    fn close(self: &Rc<Self>, t: &Rc<Tab>) {
        let Some(i) = self.book.page_num(&t.page) else {
            return;
        };
        if let Some(u) = t.saved.borrow().url.clone().filter(library::safe) {
            let mut c = self.closed.borrow_mut();
            if c.len() == 20 {
                c.remove(0);
            }
            c.push(u);
        }
        self.book.remove_page(Some(i));
        self.tabs.borrow_mut().retain(|x| !Rc::ptr_eq(x, t));
        t.view.take();
        if let Some(i) = self.book.current_page() {
            self.select(i)
        } else {
            self.open(None)
        }
    }
    fn refresh(&self, address: bool) {
        let Some(v) = self.view() else { return };
        if address {
            let label = uri(&v)
                .and_then(|u| {
                    self.settings
                        .borrow()
                        .address(&u)
                        .map(str::to_owned)
                        .or_else(|| library::safe(&u).then(|| u.to_string()))
                })
                .unwrap_or_default();
            self.address.set_text(&label);
        }
        let marked = web(&v).is_some_and(|u| self.marks.borrow().items.contains(&u));
        self.star.set_label(if marked { "★" } else { "☆" });
        self.counter.set_label(&format!(
            "{} / {}",
            self.book.current_page().unwrap() + 1,
            self.book.n_pages()
        ));
        self.win.set_title(&format!(
            "{} — Carbon",
            v.title().as_deref().unwrap_or("New tab")
        ));
    }
    fn home(&self, v: &wk::WebView) {
        let options = self.settings.borrow().options;
        if let Ok(c) = gdk::RGBA::parse(&format!("#{:06x}", options.home_background())) {
            v.set_background_color(&c);
        }
        v.load_html(&options.home(), Some("about:blank"));
    }
    fn realize(self: &Rc<Self>, tab: &Rc<Tab>, related: Option<&wk::WebView>) {
        if tab.view.borrow().is_some() {
            return;
        }
        let v = match related {
            Some(parent) => wk::WebView::with_related_view(parent),
            None => wk::WebView::with_context(&self.context),
        };
        let opts = WebViewExt::settings(&v).unwrap();
        opts.set_enable_developer_extras(true);
        opts.set_enable_fullscreen(true);
        opts.set_media_playback_allows_inline(true);
        v.set_is_muted(tab.saved.borrow().muted);
        tab.view.replace(Some(v.clone()));
        tab.page.pack_start(&v, true, true, 0);
        let a = self.clone();
        let weak = Rc::downgrade(tab);
        v.connect_load_changed(move |v, event| {
            let Some(t) = weak.upgrade() else { return };
            if event == wk::LoadEvent::Started && a.view().as_ref() == Some(v) {
                a.ticket.set(a.ticket.get() + 1);
                a.command.set_text("");
                a.report
                    .buffer()
                    .unwrap()
                    .set_text("Page changed. Run a new inspection.");
            }
            if event == wk::LoadEvent::Committed {
                if let Some(url) = web(v) {
                    v.set_background_color(&gdk::RGBA::WHITE);
                    if a.history.borrow_mut().visit(url).is_err() {
                        a.status.set_text("Could not save history")
                    }
                }
                t.saved.borrow_mut().url = web(v);
                a.checkpoint(false);
                if a.view().as_ref() == Some(v) {
                    a.refresh(!a.address.has_focus())
                }
            }
        });
        let a = self.clone();
        let weak = Rc::downgrade(tab);
        v.connect_title_notify(move |v| {
            let Some(t) = weak.upgrade() else { return };
            let title = v.title().unwrap_or_default();
            if let Some(url) = uri(v) {
                let link = a.settings.borrow().link(&url, &title);
                if let Some(link) = link {
                    v.load_uri(link.as_str());
                    return;
                }
                let sync = a.settings.borrow_mut().receive(&url, &title);
                if let Some(js) = sync {
                    script(v, &js);
                    a.style();
                    return;
                }
            }
            t.label
                .set_text(if title.is_empty() { "New tab" } else { &title });
            if a.view().as_ref() == Some(v) {
                a.refresh(false);
            }
        });
        let a = self.clone();
        v.connect_uri_notify(move |v| {
            if a.view().as_ref() == Some(v) && !a.address.has_focus() {
                a.refresh(true)
            }
        });
        let a = self.clone();
        v.connect_create(move |parent, _| {
            let t = a.append(Saved::default(), Some(parent));
            a.select(a.book.n_pages() - 1);
            t.view.borrow().clone().map(|v| v.upcast())
        });
        let a = self.clone();
        let weak = Rc::downgrade(tab);
        v.connect_close(move |_| {
            if let Some(t) = weak.upgrade() {
                a.close(&t)
            }
        });
        let a = self.clone();
        v.connect_enter_fullscreen(move |v| {
            if a.view().as_ref() == Some(v) {
                a.fullscreen(true);
                false
            } else {
                true
            }
        });
        let a = self.clone();
        v.connect_leave_fullscreen(move |_| {
            a.fullscreen(false);
            false
        });
        let weak = Rc::downgrade(tab);
        v.connect_web_process_terminated(move |_, _| {
            if let Some(t) = weak.upgrade() {
                t.label.set_text("Stopped · F5 to retry")
            }
        });
        v.connect_decide_policy(|_, p, _| {
            if let Some(response) = p.downcast_ref::<wk::ResponsePolicyDecision>()
                && !response.is_mime_type_supported()
            {
                p.download();
                return true;
            }
            false
        });
        if related.is_none() {
            let url = tab.saved.borrow().url.clone();
            if let Some(u) = url {
                v.load_uri(u.as_str())
            } else {
                self.home(&v)
            }
        }
        v.show();
    }
    fn downloads(&self) {
        let status = self.status.clone();
        self.context.connect_download_started(move |_, d| {
            d.connect_decide_destination(|d, suggested| {
                let dir = glib::user_special_dir(glib::UserDirectory::Downloads)
                    .unwrap_or_else(|| glib::home_dir().join("Downloads"));
                let _ = std::fs::create_dir_all(&dir);
                let name = std::path::Path::new(suggested)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|n| !n.starts_with('.'))
                    .unwrap_or("download");
                let mut path = dir.join(name);
                for n in 1..=10000 {
                    if !path.exists() {
                        break;
                    }
                    path = dir.join(format!("{n}-{name}"));
                }
                if let Ok(u) = Url::from_file_path(path) {
                    d.set_allow_overwrite(false);
                    d.set_destination(u.as_str());
                    true
                } else {
                    false
                }
            });
            status.set_text("Downloading…");
            let failed = Rc::new(Cell::new(false));
            let f = failed.clone();
            let s = status.clone();
            d.connect_failed(move |_, _| {
                f.set(true);
                s.set_text("Download failed")
            });
            let s = status.clone();
            d.connect_finished(move |_| {
                if !failed.get() {
                    s.set_text("Download complete")
                }
            });
        });
    }
}
