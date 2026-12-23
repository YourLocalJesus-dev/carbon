//! Run with --self-test under a real GTK display, with an isolated profile.
use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::{Duration, Instant},
};
use wk::FindControllerExt;

fn wait(name: &str, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(28),
            "Timed out waiting for {name}"
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(3));
    }
    println!("PASS {name}");
}

pub fn run(app: &Rc<Browser>) {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = Url::parse(&format!("http://{}/", server.local_addr().unwrap())).unwrap();
    std::thread::spawn(move || {
        for stream in server.incoming().flatten() {
            let mut c = stream;
            let _ = c.set_read_timeout(Some(Duration::from_secs(2)));
            let mut b = [0u8; 4096];
            let _ = c.read(&mut b);
            let _ = write!(
                c,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<title>Test</title><h1>orchid</h1><form><input required></form><script>document.title=document.querySelector('form').checkValidity()?'Error':'Rendered'</script>"
            );
        }
    });
    wait("GTK window and new tab", || {
        app.win.is_mapped() && app.view().unwrap().title().as_deref() == Some("New tab")
    });
    app.address.set_text(url.as_str());
    app.address.emit_activate();
    wait("HTTP JavaScript form validation", || {
        app.view().unwrap().title().as_deref() == Some("Rendered")
    });
    app.action("Bookmark");
    assert_eq!(app.marks.borrow().items.first(), Some(&url));
    assert!(app.history.borrow().items.contains(&url));
    app.action("Zoom in");
    assert!(app.view().unwrap().zoom_level() > 1.0);
    app.action("Mute");
    assert!(app.view().unwrap().is_muted());
    app.action("Find");
    app.query.set_text("orchid");
    assert_eq!(
        app.view()
            .unwrap()
            .find_controller()
            .unwrap()
            .search_text()
            .as_deref(),
        Some("orchid")
    );
    app.action("Done");
    app.action("Elements");
    wait("Carbon Elements inspector", || {
        let b = app.report.buffer().unwrap();
        b.text(&b.start_iter(), &b.end_iter(), false)
            .is_some_and(|s| s.contains("h1"))
    });
    app.action("Settings");
    wait("internal settings", || {
        app.view()
            .unwrap()
            .title()
            .is_some_and(|s| s.contains("Settings") || s.contains("Preferences"))
    });
    script(
        &app.view().unwrap(),
        "document.getElementById('engine').selectedIndex=2;save()",
    );
    wait("settings saved", || {
        app.settings.borrow().options.engine().0 == "Brave Search"
    });
    app.action("Close");
    for _ in 1..10 {
        app.action("New tab");
    }
    assert_eq!(app.counter.label().as_deref(), Some("10 / 10"));
    app.action("Next tab");
    assert_eq!(app.book.current_page(), Some(0));
    app.action("Previous tab");
    assert_eq!(app.book.current_page(), Some(9));
    for _ in 1..10 {
        app.action("Close");
    }
    assert_eq!(app.book.n_pages(), 1);
    assert!(app.view().unwrap().is_muted());
    app.checkpoint(true);
    println!("PASS ten tabs, wraparound, mute, zoom, find, bookmarks, history and checkpoint");
}
