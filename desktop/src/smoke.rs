use super::*;
use servo::{EmbedderControl, JSValue};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use winit::platform::pump_events::EventLoopExtPumpEvents;

struct Server(std::process::Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "Opens a hidden Servo test window and a local Python server"]
fn local_browser() -> Result<(), Box<dyn std::error::Error>> {
    let mut server = Server(
        Command::new("python")
            .args(["../tools/browser-check.py", "0"])
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let mut address = String::new();
    BufReader::new(server.0.stdout.take().unwrap()).read_line(&mut address)?;
    assert!(address.starts_with("http://127.0.0.1:"));
    let home = Url::parse(address.trim())?;
    let profile = std::env::temp_dir().join(format!(
        "CarbonServoTests-{}-{}",
        std::process::id(),
        home.port().unwrap()
    ));
    std::fs::create_dir_all(&profile)?;
    let file = profile.join("sample.txt");
    downloads::download(&home.join("sample.txt")?, &file)?;
    assert_eq!(std::fs::read(&file)?, b"Carbon file check\n");
    assert!(downloads::download(&home.join("sample.txt")?, &file).is_err());
    assert_eq!(std::fs::read(&file)?, b"Carbon file check\n");
    println!("Direct download and overwrite prevention passed");
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut events = EventLoop::<Action>::with_user_event()
        .with_any_thread(true)
        .build()?;
    let mut app = Browser {
        next_frame: None,
        wake: Wake(events.create_proxy(), Default::default()),
        home,
        state: None,
        profile,
    };
    let mut pump = |app: &mut Browser, ms| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            events.pump_app_events(Some(Duration::from_millis(20)), app);
            if let Some(s) = &app.state {
                s.view().paint();
                s.surface.context.present();
            }
        }
    };
    for _ in 0..60 {
        pump(&mut app, 200);
        if app
            .state
            .as_ref()
            .is_some_and(|s| s.view().page_title().as_deref() == Some("Carbon browser check"))
        {
            break;
        }
    }
    pump(&mut app, 1700);
    let state = app.state.as_mut().unwrap();
    assert_eq!(
        state.view().page_title().as_deref(),
        Some("Carbon browser check")
    );
    let original = state.surface.window.inner_size();
    state.command(TOOLS);
    assert!(state.surface.window.inner_size().height < original.height);
    pump(&mut app, 750);
    let state = app.state.as_mut().unwrap();
    assert!(
        state.bar.input(OUTPUT).contains("body"),
        "{}",
        state.bar.input(OUTPUT)
    );
    state.command(CONSOLE);
    state.bar.set_entry("6 * 7");
    state.command(RUN);
    pump(&mut app, 750);
    let state = app.state.as_mut().unwrap();
    assert!(
        state.bar.input(OUTPUT).contains("42"),
        "{}",
        state.bar.input(OUTPUT)
    );
    state.command(DISMISS);
    assert_eq!(state.surface.window.inner_size(), original);
    println!("Docked Elements and Console passed");
    state.command(SIDEBAR);
    assert!(state.surface.window.inner_size().width < original.width);
    state.command(SIDEBAR);
    assert_eq!(state.surface.window.inner_size(), original);
    pump(&mut app, 500);
    let mut click = |app: &mut Browser, selector: &str, button: servo::MouseButton| {
        let view = app.state.as_ref().unwrap().view().clone();
        let target = view.clone();
        view.evaluate_javascript(format!("(()=>{{const r=document.querySelector('#{selector}').getBoundingClientRect();return [(r.x+10)*devicePixelRatio,(r.y+8)*devicePixelRatio]}})()"),move|result|{
            if let Ok(JSValue::Array(v))=result{
                if let [JSValue::Number(x),JSValue::Number(y)]=v.as_slice(){
                    let point=DevicePoint::new(*x as f32,*y as f32);
                    target.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point.into())));
                    for action in [MouseButtonAction::Down,MouseButtonAction::Up]{
                        target.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(action,button,point.into())));
                    }
                }
            }
        });
        for _ in 0..50 {
            pump(app, 100);
            if !app
                .state
                .as_ref()
                .unwrap()
                .surface
                .controls
                .borrow()
                .is_empty()
            {
                break;
            }
        }

        app.state
            .as_ref()
            .unwrap()
            .surface
            .controls
            .take()
            .into_iter()
            .map(|(_, c)| c)
            .collect::<Vec<_>>()
    };
    let menus = click(&mut app, "download", servo::MouseButton::Secondary);
    assert!(
        menus.iter().any(
            |c| matches!(c,EmbedderControl::ContextMenu(m) if m.element_info().link_url.is_some())
        ),
        "missing link context menu"
    );
    drop(menus);
    println!("Right-click link menu received");
    let mut selected = false;
    for c in click(&mut app, "colour", servo::MouseButton::Primary) {
        if let EmbedderControl::SelectElement(mut s) = c {
            s.select(vec![1]);
            s.submit();
            selected = true;
        }
    }
    assert!(selected, "missing dropdown");
    let mut picked = false;
    for c in click(&mut app, "file", servo::MouseButton::Primary) {
        if let EmbedderControl::FilePicker(mut p) = c {
            p.select(std::slice::from_ref(&file));
            p.submit();
            picked = true;
        }
    }
    assert!(picked, "missing file picker request");
    pump(&mut app, 750);
    let state = app.state.as_mut().unwrap();
    state.command(FIND);
    state.bar.set_find_text("orchid");
    pump(&mut app, 250);
    app.state.as_mut().unwrap().command(MATCH_NEXT);
    pump(&mut app, 500);
    let first = app.state.as_ref().unwrap().bar.input(SEARCH);
    app.state.as_mut().unwrap().command(MATCH_NEXT);
    pump(&mut app, 500);
    let second = app.state.as_ref().unwrap().bar.input(SEARCH);
    println!("Find {first}, {second}");
    let state = app.state.as_mut().unwrap();
    state.command(END_FIND);
    state.view().evaluate_javascript(
        "document.getElementById('name').value='test';document.forms[0].requestSubmit()",
        |_| {},
    );
    pump(&mut app, 1800);
    let (tx, rx) = std::sync::mpsc::channel();
    app.state.as_ref().unwrap().view().evaluate_javascript(
        "document.body.innerText",
        move |value| {
            let _ = tx.send(format!("{value:?}"));
        },
    );
    pump(&mut app, 500);
    let result = rx.try_recv()?;
    assert!(result.contains("Form and sample file received"), "{result}");
    assert_eq!(first, "1 of 2");
    assert_eq!(second, "2 of 2");
    let state = app.state.as_mut().unwrap();
    let media = state.home.join("media")?;
    state.open_url(media.clone());
    for _ in 0..50 {
        pump(&mut app, 200);
        if app.state.as_ref().unwrap().view().page_title().as_deref()
            == Some("Carbon playback check")
        {
            break;
        }
    }
    pump(&mut app, 1200);
    let state = app.state.as_mut().unwrap();
    state.view().evaluate_javascript(
        "const a=document.querySelector('audio');a.muted=true;a.play().catch(()=>{});",
        |_| {},
    );
    // GStreamer can spend several seconds initializing devices on first use.
    let mut advancing = false;
    for _ in 0..30 {
        pump(&mut app, 350);
        let (tx, rx) = std::sync::mpsc::channel();
        app.state.as_ref().unwrap().view().evaluate_javascript(
            "[video.currentTime, audio.currentTime, video.readyState, audio.readyState, video.paused, audio.paused]",
            move |r| { let _ = tx.send(r); },
        );
        pump(&mut app, 150);
        let Ok(times) = rx.try_recv() else { continue };
        println!("Servo media clocks, readiness, paused flags: {times:?}");
        if matches!(times, Ok(JSValue::Array(ref values)) if matches!(values.as_slice(),[JSValue::Number(v),JSValue::Number(a),..] if *v>0. && *a>0.))
        {
            advancing = true;
            break;
        }
    }
    let state = app.state.as_mut().unwrap();
    state.command(FULLSCREEN);
    assert!(state.bar.full);
    state.command(LEAVE_FULL);
    assert!(!state.bar.full);
    let id = state.view().id();
    state.surface.proxy.send_event(Action::Crashed(id)).unwrap();
    pump(&mut app, 1200);
    let state = app.state.as_mut().unwrap();
    assert!(state.crashed.contains(&state.view().id()));
    state.command(RELOAD);
    pump(&mut app, 1300);
    let state = app.state.as_mut().unwrap();
    assert_eq!(state.view().url(), Some(media.clone()));
    assert_eq!(state.tabs.len(), 2);
    let active_id = state.view().id();
    state.unload_background();
    assert!(state.tabs[0].is_none());
    assert_eq!(state.view().id(), active_id);
    state.select(0);
    assert!(state.tabs[0].is_some());
    state.select(1);
    let kept = state.view().id();
    state.command(MOVE_LEFT);
    assert_eq!(state.active, 0);
    assert_eq!(state.view().id(), kept);
    state.command(MOVE_RIGHT);
    state.command(SETTINGS);
    pump(&mut app, 1300);
    let state = app.state.as_mut().unwrap();
    assert_eq!(state.bar.text(), "carbon://settings");
    state.view().evaluate_javascript("document.getElementById('engine').selectedIndex=1;document.querySelectorAll('.pick button')[2].click()",|_|{});
    pump(&mut app, 750);
    let state = app.state.as_mut().unwrap();
    assert_eq!(state.bar.settings.options.engine().0, "Google");
    assert_eq!(state.bar.settings.options.palette(), 2);
    state
        .view()
        .evaluate_javascript("document.querySelectorAll('nav a')[2].click()", |_| {});
    pump(&mut app, 1100);
    let state = app.state.as_mut().unwrap();
    assert_eq!(state.bar.text(), "carbon://terms");
    assert_eq!(state.view().page_title().as_deref(), Some("Terms of use"));
    state.command(CLOSE);
    state.select(1);
    state.checkpoint(true);
    let dir = app.profile.clone();
    drop(app);
    let (_, restored) = Session::start(&dir, |_| panic!("expected clean shutdown"));
    assert_eq!(restored.active, 1);
    assert_eq!(restored.tabs[1].url, Some(media));
    println!("Servo fullscreen, simulated crash, retry and session verified");
    assert!(advancing, "media did not advance");
    Ok(())
}
