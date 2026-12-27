use super::*;
use std::time::{Duration, Instant};
use winit::platform::pump_events::EventLoopExtPumpEvents;

fn inspect(t: &Tab, script: &str) -> Result<String> {
    let web = t.web.clone();
    let script = HSTRING::from(script);
    let (tx, rx) = mpsc::channel();
    ExecuteScriptCompletedHandler::wait_for_async_operation(
        Box::new(move |h| unsafe {
            web.ExecuteScript(&script, &h)
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |hr, value| {
            hr?;
            let _ = tx.send(value);
            Ok(())
        }),
    )?;
    Ok(rx.recv()?)
}

// Exercise the bundled new tab CSS without changing the user's Windows theme.
fn forced_colors(tab: &Tab, enabled: bool) -> Result<()> {
    let web = tab.web.clone();
    let features = if enabled {
        r#"{"features":[{"name":"forced-colors","value":"active"}]}"#
    } else {
        r#"{"features":[]}"#
    };
    CallDevToolsProtocolMethodCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            web.CallDevToolsProtocolMethod(
                &HSTRING::from("Emulation.setEmulatedMedia"),
                &HSTRING::from(features),
                &handler,
            )
            .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(|hr, _| hr),
    )?;
    Ok(())
}

#[test]
#[ignore = "Starts a WebView2 window and requests external test sites"]
fn live_browser() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let profile = std::env::temp_dir().join(format!(
        "CarbonTests-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    std::fs::create_dir_all(&profile)?;
    let env = environment(profile.join("WebView2"))?;
    let mut builder = EventLoop::<Action>::with_user_event();
    builder.with_any_thread(true);
    let mut events = builder.build()?;
    let mut app = App {
        profile,
        env,
        proxy: events.create_proxy(),
        browser: None,
    };
    let mut pump = |app: &mut App, ms| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            events.pump_app_events(Some(Duration::from_millis(30)), app);
        }
    };
    pump(&mut app, 1200);
    if std::env::var_os("CARBON_LOCAL_TEST").is_some() {
        local_checks(&mut app, &mut pump)?;
        drop(app);
        drop(events);
        unsafe {
            CoUninitialize();
        }
        return Ok(());
    }
    let b = app.browser.as_mut().unwrap();
    assert_eq!(b.tabs.len(), 1);
    b.bar.set("techfoundry.in");
    b.event(Action::Command(GO))?;
    pump(&mut app, 11000);
    let b = app.browser.as_mut().unwrap();
    println!(
        "TechFoundry {} {}",
        b.tab().title(),
        inspect(
            b.tab(),
            "[document.readyState,typeof window.lenis,document.querySelector('canvas')?.width,Array.from(document.images).filter(i=>i.complete&&!i.naturalWidth).length,typeof MediaSource]"
        )?
    );
    assert!(
        b.tab()
            .url()
            .is_some_and(|u| u.host_str().unwrap_or_default().ends_with("techfoundry.in"))
    );
    assert_eq!(
        inspect(
            b.tab(),
            "typeof window.lenis==='object' && document.querySelector('canvas')?.width>300"
        )?,
        "true"
    );
    inspect(b.tab(), "window.scrollTo(0,2800)")?;
    pump(&mut app, 2500);
    let b = app.browser.as_mut().unwrap();
    println!(
        "Scroll and lazy image width {}",
        inspect(
            b.tab(),
            "[window.scrollY,document.querySelector('img[src*=r00tgeist]')?.naturalWidth]"
        )?
    );
    assert_eq!(inspect(b.tab(), "scrollY>0")?, "true");
    b.event(Action::Command(STAR))?;
    assert_eq!(b.marks.items.len(), 1);
    b.event(Action::Command(ZOOM_IN))?;
    b.event(Action::Command(ZOOM_RESET))?;
    b.event(Action::Command(NEW))?;
    assert_eq!(b.tabs.len(), 2);
    b.bar.set("https://form.techfoundry.in/");
    b.event(Action::Command(GO))?;
    pump(&mut app, 9000);
    let b = app.browser.as_mut().unwrap();
    println!(
        "Form {} {}",
        b.tab().title(),
        inspect(
            b.tab(),
            "[document.querySelector('canvas')?.width,!!document.createElement('canvas').getContext('webgl2')]"
        )?
    );
    assert_eq!(
        inspect(
            b.tab(),
            "document.querySelector('canvas')?.width>300 && !!document.createElement('canvas').getContext('webgl2')"
        )?,
        "true"
    );
    b.event(Action::Command(PREVIOUS))?;
    assert_eq!(b.tab().url().as_ref(), b.marks.items.first());
    b.event(Action::Command(NEXT))?;
    b.event(Action::Command(CLOSE))?;
    b.event(Action::Command(REOPEN))?;
    pump(&mut app, 3000);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(
        b.tab().url().unwrap().host_str(),
        Some("form.techfoundry.in")
    );
    let b = app.browser.as_mut().unwrap();
    // Mute the test controller before opening YouTube, without touching system audio.
    b.event(Action::Command(MUTE))?;
    b.parent.set_visible(true);
    b.bar.set("https://www.youtube.com/watch?v=aqz-KE-bpKQ");
    b.event(Action::Command(GO))?;
    pump(&mut app, 9500);
    let b = app.browser.as_mut().unwrap();
    println!("Video page {}", b.tab().title());
    inspect(
        b.tab(),
        "(()=>{const v=document.querySelector('video');if(v){v.muted=true;v.play().catch(()=>{})}})()",
    )?;
    pump(&mut app, 5000);
    const SAMPLE: &str = "(()=>{const v=document.querySelector('video');if(!v)return null;const q=v.getVideoPlaybackQuality();return [v.videoWidth,v.videoHeight,v.currentTime,q.totalVideoFrames,q.droppedVideoFrames,v.paused,v.readyState,document.visibilityState,v.error?.code,v.webkitAudioDecodedByteCount]})()";
    let b = app.browser.as_mut().unwrap();
    println!("Playback start {}", inspect(b.tab(), SAMPLE)?);
    inspect(
        b.tab(),
        "(()=>{const v=document.querySelector('video');if(!v)return;window.carbonFrames=0;window.carbonWaits=0;v.addEventListener('waiting',()=>window.carbonWaits++);const frame=()=>{window.carbonFrames++;v.requestVideoFrameCallback(frame)};v.requestVideoFrameCallback(frame)})()",
    )?;
    let now = Instant::now();
    pump(&mut app, 15000);
    let b = app.browser.as_mut().unwrap();
    println!(
        "Playback end {} elapsed {:?} callbacks and waits {}",
        inspect(b.tab(), SAMPLE)?,
        now.elapsed(),
        inspect(b.tab(), "[window.carbonFrames,window.carbonWaits]")?
    );
    assert_eq!(
        inspect(
            b.tab(),
            "Array.from(document.querySelectorAll('video')).some(v=>v.currentTime>0 && v.videoWidth>0 && !v.paused && !v.error)"
        )?,
        "true"
    );
    b.event(Action::Command(FULLSCREEN))?;
    pump(&mut app, 1500);
    let b = app.browser.as_mut().unwrap();
    assert!(b.bar.full);
    println!(
        "F11 {:?} page {:?} playback {}",
        b.parent.inner_size(),
        b.page.inner_size(),
        inspect(b.tab(), SAMPLE)?
    );
    assert_eq!(b.parent.inner_size(), b.page.inner_size());
    b.event(Action::Command(LEAVE_FULL))?;
    pump(&mut app, 700);
    let b = app.browser.as_mut().unwrap();
    let id = b.active;
    let before = inspect(b.tab(), "document.querySelector('video').currentTime")?.parse::<f64>()?;
    b.event(Action::Command(PREVIOUS))?;
    pump(&mut app, 4000);
    let b = app.browser.as_mut().unwrap();
    println!(
        "Background {}",
        inspect(b.tabs[id].live().unwrap(), SAMPLE)?
    );
    let after = inspect(
        b.tabs[id].live().unwrap(),
        "document.querySelector('video').currentTime",
    )?
    .parse::<f64>()?;
    assert!(after > before + 1.0, "background playback paused");
    b.event(Action::Command(NEXT))?;
    pump(&mut app, 1300);
    let b = app.browser.as_mut().unwrap();
    println!("Resumed {}", inspect(b.tab(), SAMPLE)?);
    assert_eq!(b.active, id);
    assert!(b.tab().saved.muted);
    b.event(Action::Command(BACK))?;
    pump(&mut app, 3000);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(
        b.tab().url().unwrap().host_str(),
        Some("form.techfoundry.in")
    );
    assert!(!b.history.items.is_empty());
    drop(app);
    drop(events);
    unsafe {
        CoUninitialize();
    }
    Ok(())
}
// The server binds to loopback on a random port and never writes submissions.
struct TestServer(std::process::Child);
impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn local_checks(app: &mut App, pump: &mut impl FnMut(&mut App, u64)) -> Result<()> {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let mut server = TestServer(
        Command::new("python")
            .args(["../tools/browser-check.py", "0"])
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let mut address = String::new();
    BufReader::new(server.0.stdout.take().unwrap()).read_line(&mut address)?;
    assert!(address.starts_with("http://127.0.0.1:"));
    for count in 2..=10 {
        let b = app.browser.as_mut().unwrap();
        b.event(Action::Command(NEW))?;
        assert_eq!(b.active + 1, count);
        assert_eq!(b.bar.input(NEXT), format!("{count} / {count}"));
        assert_eq!(
            b.tabs
                .iter()
                .filter_map(Slot::live)
                .filter(|t| t.foreground.get())
                .count(),
            1
        );
        pump(app, 80);
    }
    let b = app.browser.as_mut().unwrap();
    b.event(Action::Command(NEXT))?;
    assert_eq!(b.active, 0);
    b.event(Action::Command(PREVIOUS))?;
    assert_eq!(b.active, 9);
    for _ in 1..10 {
        b.event(Action::Command(CLOSE))?;
    }
    assert_eq!(b.bar.input(NEXT), "1 / 1");
    let b = app.browser.as_mut().unwrap();
    b.event(Action::Command(SETTINGS))?;
    for _ in 0..100 {
        pump(app, 100);
        if app.browser.as_ref().unwrap().bar.text() == "carbon://settings" {
            break;
        }
    }
    let b = app.browser.as_mut().unwrap();
    if std::env::var_os("CARBON_PREVIEW_TEST").is_some() {
        let web = b.tab().web.clone();
        CallDevToolsProtocolMethodCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                web.CallDevToolsProtocolMethod(
                    &HSTRING::from("Page.captureScreenshot"),
                    &HSTRING::from("{}"),
                    &handler,
                )
                .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(|hr, data| {
                hr?;
                std::fs::write("../.local/settings.json", data).unwrap();
                Ok(())
            }),
        )?;
    }
    assert_eq!(b.bar.text(), "carbon://settings");
    inspect(
        b.tab(),
        "document.getElementById('engine').selectedIndex=2;document.querySelectorAll('.pick button')[1].click()",
    )?;
    pump(app, 750);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(b.bar.settings.options.engine().0, "Brave Search");
    assert_eq!(b.bar.settings.options.palette(), 1);
    inspect(b.tab(), "document.querySelectorAll('nav a')[1].click()")?;
    pump(app, 700);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(b.bar.text(), "carbon://privacy");
    assert_eq!(b.tab().title(), "Privacy policy");
    b.event(Action::Command(BACK))?;
    pump(app, 800);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(b.bar.text(), "carbon://settings");
    b.event(Action::Command(NEW))?;
    pump(app, 750);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(
        inspect(b.tab(), "document.querySelector('form').action")?,
        r#""https://search.brave.com/search""#
    );
    b.event(Action::Command(CLOSE))?;
    b.event(Action::Command(CLOSE))?;
    pump(app, 500);
    let dir = app.profile.join("downloads");
    std::fs::create_dir_all(&dir)?;
    let b = app.browser.as_mut().unwrap();
    unsafe {
        b.tab()
            .web
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .SetDefaultDownloadFolderPath(&HSTRING::from(dir.as_os_str()))?;
        let mut on = BOOL::default();
        b.tab()
            .web
            .Settings()?
            .AreDefaultContextMenusEnabled(&mut on)?;
        assert!(on.as_bool());
    }
    println!(
        "Home dimensions {}",
        inspect(
            b.tab(),
            "[innerWidth,document.documentElement.scrollWidth,document.getElementById('alpine')?.getBoundingClientRect().width,document.querySelectorAll('nav a').length,document.querySelectorAll('script,canvas').length]"
        )?
    );
    assert_eq!(
        inspect(
            b.tab(),
            "document.querySelectorAll('nav a').length===5 && document.documentElement.scrollWidth<=innerWidth && Math.abs(document.querySelector('#alpine').getBoundingClientRect().width-innerWidth)<1 && !document.querySelector('script,canvas')"
        )?,
        "true"
    );
    if std::env::var_os("CARBON_PREVIEW_TEST").is_some() {
        b.bar.preview_toolbar("../.local/native9.bmp");
        let web = b.tab().web.clone();
        CallDevToolsProtocolMethodCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                web.CallDevToolsProtocolMethod(
                    &HSTRING::from("Page.captureScreenshot"),
                    &HSTRING::from("{}"),
                    &handler,
                )
                .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(|hr, data| {
                hr?;
                std::fs::write("../.local/newtab9.json", data).unwrap();
                Ok(())
            }),
        )?;
    }
    for report in carbon_core::reports::ALL.iter() {
        let js = format!("decodeURIComponent({})", report.script(""));
        let result = inspect(b.tab(), &js)?;
        assert!(
            result.contains(report.name) && !result.contains("Report unavailable"),
            "{}: {result}",
            report.name
        );
    }
    println!(
        "All {} report commands returned valid snapshots",
        carbon_core::reports::ALL.len()
    );
    let initial = b.page.inner_size();
    b.event(Action::Command(TOOLS))?;
    assert!(b.page.inner_size().height < initial.height);
    for (mode, check) in [
        (ELEMENTS, "form"),
        (STYLES, "display"),
        (NETWORK, "resources"),
        (TIMING, "Viewport"),
        (MEDIA, "No video"),
        (CONSOLE, "42"),
    ] {
        let b = app.browser.as_mut().unwrap();
        b.event(Action::Command(mode))?;
        if mode == CONSOLE {
            b.bar.set_entry("6 * 7");
            b.event(Action::Command(RUN))?;
        }
        pump(app, 550);
        let report = app.browser.as_ref().unwrap().bar.input(OUTPUT);
        assert!(report.contains(check), "mode {mode}: {report}");
    }
    let b = app.browser.as_mut().unwrap();
    b.event(Action::Command(DISMISS))?;
    assert_eq!(b.page.inner_size(), initial);
    b.event(Action::Command(DUPLICATE))?;
    assert_eq!(b.active, 1);
    b.event(Action::Command(MOVE_LEFT))?;
    assert_eq!(b.active, 0);
    b.event(Action::Command(MOVE_RIGHT))?;
    b.event(Action::Command(TABS))?;
    b.bar.set_entry("New tab");
    b.event(Action::Command(FILTER))?;
    b.event(Action::Command(RUN))?;
    assert_eq!(b.active, 0);
    b.event(Action::Command(NEXT))?;
    b.event(Action::Command(CLOSE))?;
    b.event(Action::Command(DUPLICATE))?;
    let kept = b.tab().id;
    b.event(Action::Command(CLOSE_SLOT))?;
    assert_eq!(b.tab().id, kept);
    assert_eq!(b.active, 0);
    assert_eq!(b.tabs.len(), 1);
    println!("Docked tools, tab search, duplication, background close and reordering passed");
    pump(app, 500);
    let b = app.browser.as_mut().unwrap();
    b.event(Action::Command(SIDEBAR))?;
    assert!(b.page.inner_size().width < initial.width);
    if std::env::var_os("CARBON_PREVIEW_TEST").is_some() {
        b.bar.preview_toolbar("../.local/wide9.bmp");
    }
    b.event(Action::Command(SIDEBAR))?;
    assert_eq!(initial, b.page.inner_size());
    assert_eq!(
        inspect(
            b.tab(),
            "getComputedStyle(document.querySelector('form')).backgroundColor"
        )?,
        r#""rgb(249, 251, 252)""#
    );
    println!("Sidebar resize, local illustration and links verified");
    forced_colors(b.tab(), true)?;
    pump(app, 500);
    let b = app.browser.as_mut().unwrap();
    println!(
        "Contrast diagnostics {}",
        inspect(
            b.tab(),
            r#"[matchMedia('(forced-colors: active)').matches,devicePixelRatio,getComputedStyle(document.body).color,getComputedStyle(document.body).backgroundColor,...['input','button'].map(sel=>getComputedStyle(document.querySelector(sel)).borderTopWidth)]"#
        )?
    );
    assert_eq!(
        inspect(
            b.tab(),
            r#"matchMedia('(forced-colors: active)').matches &&
        getComputedStyle(document.body).color !== getComputedStyle(document.body).backgroundColor &&
        ['input','button'].every(sel => parseFloat(getComputedStyle(document.querySelector(sel)).borderTopWidth) >= 1.0)"#
        )?,
        "true"
    );
    forced_colors(b.tab(), false)?;
    println!("New tab contrast and input borders verified in forced colors");
    b.bar.set(address.trim());
    b.event(Action::Command(GO))?;
    pump(app, 1500);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(b.tab().title(), "Carbon browser check");
    b.event(Action::Command(FIND))?;
    b.bar.set_find_text("orchid");
    pump(app, 1000);
    let b = app.browser.as_mut().unwrap();
    println!("Find {}", b.bar.input(SEARCH));
    assert_eq!(b.bar.input(SEARCH), "1 of 2");
    b.event(Action::Command(MATCH_NEXT))?;
    pump(app, 600);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(b.bar.input(SEARCH), "2 of 2");
    b.event(Action::Command(MATCH_PREV))?;
    pump(app, 600);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(b.bar.input(SEARCH), "1 of 2");
    b.bar.set_find_text("missing-word-54");
    pump(app, 500);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(b.bar.input(SEARCH), "No matches");
    b.event(Action::Command(END_FIND))?;
    assert_eq!(
        inspect(b.tab(), "document.forms[0].checkValidity()")?,
        "false"
    );
    inspect(b.tab(), "document.getElementById('download').click()")?;
    pump(app, 3000);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(
        std::fs::read(dir.join("carbon-check.txt"))?,
        b"Carbon file check\n"
    );
    println!("Downloaded file contents verified");
    b.event(Action::Command(DOWNLOADS))?;
    // Use synthetic bytes, never select a real user file in an automated test.
    inspect(
        b.tab(),
        r#"(()=>{
      const f=document.forms[0],dt=new DataTransfer();
      f.elements.name.value='Carbon';
      f.elements.colour.value='Green';
      dt.items.add(new File(['Carbon file check\n'],'carbon-check.txt',{type:'text/plain'}));
      f.elements.file.files=dt.files;
      f.requestSubmit()
    })()"#,
    )?;
    pump(app, 1500);
    let b = app.browser.as_mut().unwrap();
    assert!(inspect(b.tab(), "document.body.innerText")?.contains("Form and sample file received"));
    println!("Multipart upload and form verified");
    let media = Url::parse(address.trim())?.join("media")?;
    b.open(Some(media.clone()))?;
    let hidden = b.tabs[0].live().unwrap();
    assert!(!hidden.foreground.get());
    assert!(b.tab().foreground.get());
    unsafe {
        let mut level = COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL;
        hidden
            .web
            .cast::<ICoreWebView2_19>()?
            .MemoryUsageTargetLevel(&mut level)?;
        assert_eq!(level, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
        b.tab()
            .web
            .cast::<ICoreWebView2_19>()?
            .MemoryUsageTargetLevel(&mut level)?;
        assert_eq!(level, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
    }
    println!("Hidden and active memory targets verified");
    inspect(
        hidden,
        "void Notification.requestPermission().then(value=>window.permissionResult=value)",
    )?;
    println!("Requested hidden notification");
    b.event(Action::Command(MUTE))?;
    pump(app, 1800);
    let b = app.browser.as_mut().unwrap();
    inspect(
        b.tab(),
        "(()=>{const a=document.querySelector('audio');a.muted=true;a.play().catch(()=>{})})()",
    )?;
    pump(app, 1400);
    let b = app.browser.as_mut().unwrap();
    println!("Reading hidden notification result");
    let permission = inspect(b.tabs[0].live().unwrap(), "window.permissionResult")?;
    assert_eq!(permission, r#""denied""#, "background notification result");
    println!("Background notification request denied");
    println!(
        "Local media {}",
        inspect(
            b.tab(),
            "Array.from(document.querySelectorAll('video,audio'),v=>[v.readyState,v.currentTime,v.error?.code])"
        )?
    );
    assert_eq!(
        inspect(
            b.tab(),
            "Array.from(document.querySelectorAll('video,audio')).filter(v=>v.currentTime>0&&!v.paused&&!v.error).length"
        )?,
        "2"
    );
    assert!(b.tab().saved.muted);
    let id = b.tab().id;
    b.event(Action::PageFull(id, true))?;
    assert!(b.bar.full);
    b.event(Action::PageFull(id, false))?;
    assert!(!b.bar.full);
    b.event(Action::RendererLost(id))?;
    pump(app, 800);
    let b = app.browser.as_mut().unwrap();
    assert!(b.tab().crashed);
    assert_eq!(b.tab().saved.url, Some(media.clone()));
    b.event(Action::Command(RELOAD))?;
    for _ in 0..100 {
        pump(app, 100);
        let current = app.browser.as_ref().unwrap().tab();
        if !current.crashed && current.url().as_ref() == Some(&media) {
            break;
        }
    }
    let b = app.browser.as_mut().unwrap();
    assert_eq!(b.tab().url(), Some(media.clone()));
    assert!(!b.tab().crashed);
    println!("Simulated renderer failure and F5 retry passed");
    b.checkpoint(true);
    // Release the lock and all controllers, then restore from the actual disk snapshot.
    let (non_owner, _) = Session::start(&app.profile, |_| panic!());
    b.session = non_owner;
    b.tabs.clear();
    let (session, previous) = Session::start(&app.profile, |_| panic!("unclean close"));
    b.session = session;
    assert_eq!(previous.active, 1);
    assert_eq!(previous.tabs.len(), 2);
    b.restore(previous)?;
    for _ in 0..100 {
        pump(app, 100);
        if app.browser.as_ref().unwrap().tab().url().as_ref() == Some(&media) {
            break;
        }
    }
    let b = app.browser.as_mut().unwrap();
    assert!(b.tabs[0].live().is_none());
    assert_eq!(b.tab().url(), Some(media));
    assert!(b.tab().saved.muted);
    let mut muted = BOOL::default();
    unsafe {
        b.tab().web.cast::<ICoreWebView2_8>()?.IsMuted(&mut muted)?;
    }
    assert!(muted.as_bool());
    println!("Session order, deferred restore and tab mute verified");
    b.event(Action::Command(PREVIOUS))?;
    pump(app, 500);
    let b = app.browser.as_mut().unwrap();
    assert_eq!(b.active, 0);
    assert!(b.tabs[0].live().is_some());
    let active_id = b.tab().id;
    b.tabs[1].live_mut().unwrap().playing = true;
    b.unload_background()?;
    assert!(b.tabs[1].live().is_some());
    b.tabs[1].live_mut().unwrap().playing = false;
    b.unload_background()?;
    assert!(b.tabs[1].live().is_none());
    assert_eq!(b.tab().id, active_id);
    b.event(Action::Command(CLOSE))?;
    assert_eq!(b.active, 0);
    assert_eq!(b.tabs.len(), 1);
    pump(app, 1200);
    let b = app.browser.as_mut().unwrap();
    inspect(
        b.tab(),
        "localStorage.setItem('carbonTest','yes');document.cookie='testcookie=1; path=/'",
    )?;
    const STORED: &str =
        "[localStorage.getItem('carbonTest'),document.cookie.includes('testcookie=1')]";
    assert_eq!(inspect(b.tab(), STORED)?, r#"["yes",true]"#);
    b.clear_data()?;
    for _ in 0..100 {
        pump(app, 100);
        if inspect(app.browser.as_ref().unwrap().tab(), STORED)? == "[null,false]" {
            break;
        }
    }
    let b = app.browser.as_mut().unwrap();
    assert!(b.history.items.is_empty() && b.closed.is_empty());
    assert_eq!(inspect(b.tab(), STORED)?, "[null,false]");
    println!("Test profile cookies, local storage and Carbon history cleared");
    b.checkpoint(true);
    Ok(())
}
