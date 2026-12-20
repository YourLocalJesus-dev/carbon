#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

// Integration follows Servo 0.9's winit_minimal example (MPL-2.0).
// https://github.com/servo/servo/blob/v0.9.0/components/servo/examples/winit_minimal.rs
use euclid::Scale;
use servo::{
    DevicePoint, EventLoopWaker, InputEvent, Modifiers, MouseButtonAction, MouseButtonEvent,
    MouseMoveEvent, RenderingContext, Servo, ServoBuilder, WebView, WebViewBuilder,
    WebViewDelegate, WheelDelta, WheelEvent, WheelMode, WindowRenderingContext,
};
use std::rc::Rc;
use std::time::{Duration, Instant};
use url::Url;
use winit::event_loop::ControlFlow;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    raw_window_handle::{HasDisplayHandle, HasWindowHandle},
    window::{Window, WindowId},
};

mod bar;
mod library;
use bar::*;
use library::Library;
use servo::WebViewId;
use winit::dpi::LogicalSize;
use winit::platform::windows::{EventLoopBuilderExtWindows, WindowAttributesExtWindows};

#[derive(Debug)]
enum Action {
    Wake,
    Command(usize),
    Changed(WebViewId, Option<Url>),
}
#[derive(Clone)]
struct Wake(EventLoopProxy<Action>);
impl EventLoopWaker for Wake {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        let _ = self.0.send_event(Action::Wake);
    }
}
struct Surface {
    context: Rc<WindowRenderingContext>,
    window: Window,
    proxy: EventLoopProxy<Action>,
}
impl WebViewDelegate for Surface {
    fn notify_url_changed(&self, v: WebView, url: Url) {
        let _ = self.proxy.send_event(Action::Changed(v.id(), Some(url)));
    }
    fn notify_page_title_changed(&self, v: WebView, _: Option<String>) {
        let _ = self.proxy.send_event(Action::Changed(v.id(), None));
    }
    fn notify_new_frame_ready(&self, _: WebView) {
        self.window.request_redraw();
    }
}
struct State {
    tabs: Vec<WebView>,
    active: usize,
    engine: Servo,
    surface: Rc<Surface>,
    bar: Bar,
    parent: Window,
    cursor: DevicePoint,
    home: Url,
    marks: Library,
    history: Library,
    mods: winit::keyboard::ModifiersState,
}
impl State {
    fn view(&self) -> &WebView {
        &self.tabs[self.active]
    }
    fn refresh(&self, address: bool) {
        let titles = self
            .tabs
            .iter()
            .map(|v| {
                v.page_title()
                    .filter(|t| !t.is_empty())
                    .or_else(|| v.url().and_then(|u| u.host_str().map(str::to_owned)))
                    .unwrap_or_else(|| "New tab".into())
            })
            .collect::<Vec<_>>();
        let url = self.view().url();
        let shown = url.as_ref().filter(|u| library::safe(u));
        if address {
            self.bar.set(shown.map(Url::as_str).unwrap_or(""))
        }
        self.parent.set_title(&format!(
            "Carbon — {}",
            shown.and_then(Url::host_str).unwrap_or("New tab")
        ));
        self.bar.update(
            &titles,
            self.active,
            shown.is_some_and(|u| self.marks.items.contains(u)),
        );
    }
    fn open(&mut self) {
        self.open_url(self.home.clone());
    }
    fn open_url(&mut self, url: Url) {
        let home = url == self.home;
        let view = WebViewBuilder::new(&self.engine, self.surface.context.clone())
            .delegate(self.surface.clone())
            .url(url)
            .hidpi_scale_factor(Scale::new(self.parent.scale_factor() as f32))
            .build();
        self.tabs.push(view);
        self.select(self.tabs.len() - 1);
        if home {
            self.bar.edit();
        }
    }
    fn select(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if i != self.active && self.active < self.tabs.len() {
            self.view().set_focused(false);
            self.view().hide();
        }
        self.active = i;
        self.view().show();
        self.view().resize(self.surface.window.inner_size());
        self.view().set_focused(true);
        self.bar.focus();
        self.refresh(true);
        self.surface.window.request_redraw();
    }
    fn navigate(&self, url: Url) {
        self.bar.focus();
        self.bar.set(if library::safe(&url) {
            url.as_str()
        } else {
            ""
        });
        self.view().load(url);
    }
    fn command(&mut self, id: usize) {
        match id {
            OPEN_EXTERNAL => {
                if let Some(url) = self.view().url() {
                    self.bar.open_external(&url);
                }
                return;
            }
            SIDE_TOGGLE => {
                self.bar.toggle(&self.parent);
                self.refresh(false);
                return;
            }
            NEW => {
                self.open();
                return;
            }
            CLOSE => {
                let i = self.active;
                self.view().hide();
                self.tabs.remove(i);
                self.active = usize::MAX;
                if self.tabs.is_empty() {
                    self.open()
                } else {
                    self.select(i.min(self.tabs.len() - 1))
                }
                return;
            }
            NEXT => {
                self.select((self.active + 1) % self.tabs.len());
                return;
            }
            TAB.. => {
                self.select(self.bar.index(id, self.active));
                return;
            }
            ADDRESS => {
                self.bar.edit();
                return;
            }
            CANCEL => {
                self.refresh(true);
            }
            GO => {
                match library::destination(&self.bar.text()) {
                    Ok(u) => self.navigate(u),
                    Err(e) => {
                        self.bar.error(e);
                        self.bar.edit();
                    }
                }
                return;
            }
            RELOAD => self.view().reload(),
            HOME => self.navigate(self.home.clone()),
            BACK => {
                self.view().go_back(1);
            }
            FORWARD => {
                self.view().go_forward(1);
            }
            STAR => {
                if let Some(url) = self.view().url().filter(library::safe) {
                    if self.marks.toggle(url).is_err() {
                        self.bar.error("Could not save bookmarks.")
                    }
                    self.refresh(false);
                } else {
                    self.bar.error("Open a website before saving it.")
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
                    if self.history.clear().is_err() {
                        self.bar.error("Could not clear history.")
                    }
                } else if choice >= 2 {
                    if let Some(url) = list.get(choice as usize - 2) {
                        self.navigate(url.clone());
                    }
                }
            }
            _ => {}
        }
        self.bar.focus();
    }
}
struct Browser {
    next_frame: Option<Instant>,
    wake: Wake,
    home: Url,
    state: Option<State>,
    profile: std::path::PathBuf,
}
impl ApplicationHandler<Action> for Browser {
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(s) = &self.state else { return };
        // Servo needs a heartbeat for requestAnimationFrame, even without OS input.
        // Keep the deadline across unrelated events so input cannot starve animation.
        if s.view().animating() && !s.parent.is_minimized().unwrap_or(false) {
            let now = Instant::now();
            let deadline = self.next_frame.get_or_insert(now);
            if now >= *deadline {
                s.engine.spin_event_loop();
                // Servo dispatches animation callbacks during paint. Windows can
                // coalesce WM_PAINT while an input stream is still arriving.
                if s.view().animating() {
                    s.view().paint();
                    s.surface.context.present();
                }
                *deadline = now + Duration::from_nanos(1_000_000_000 / 60);
            }
            events.set_control_flow(ControlFlow::WaitUntil(*deadline));
        } else {
            self.next_frame = None;
            events.set_control_flow(ControlFlow::Wait);
        }
    }
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let parent = events
            .create_window(
                Window::default_attributes()
                    .with_title("Carbon")
                    .with_theme(Some(winit::window::Theme::Dark))
                    .with_clip_children(true)
                    .with_inner_size(LogicalSize::new(1100, 760))
                    .with_min_inner_size(LogicalSize::new(680, 320)),
            )
            .unwrap();
        // SAFETY: the parent stays alive until the page and rendering context drop.
        let attrs = unsafe {
            Window::default_attributes()
                .with_parent_window(Some(parent.window_handle().unwrap().as_raw()))
        };
        let window = events
            .create_window(attrs.with_decorations(false).with_resizable(false))
            .unwrap();
        let bar = Bar::new(&parent, &window, self.wake.0.clone());
        let context = Rc::new(
            WindowRenderingContext::new(
                events.display_handle().unwrap(),
                window.window_handle().unwrap(),
                window.inner_size(),
            )
            .unwrap(),
        );
        context.make_current().unwrap();
        let mut preferences = servo::Preferences::default();
        preferences.dom_intersection_observer_enabled = true;
        preferences.dom_web_animations_enabled = true;
        preferences.dom_webgl2_enabled = true;
        let engine = ServoBuilder::default()
            .preferences(preferences)
            .event_loop_waker(Box::new(self.wake.clone()))
            .build();
        let surface = Rc::new(Surface {
            window,
            context,
            proxy: self.wake.0.clone(),
        });
        let mut state = State {
            parent,
            bar,
            engine,
            surface,
            home: self.home.clone(),
            cursor: DevicePoint::default(),
            tabs: vec![],
            active: 0,
            marks: Library::open(self.profile.join("bookmarks.txt"))
                .expect("Cannot read bookmarks"),
            history: Library::open(self.profile.join("history.txt")).expect("Cannot read history"),
            mods: Default::default(),
        };
        if let Some(url) = std::env::args()
            .nth(1)
            .and_then(|v| Url::parse(&v).ok())
            .filter(library::safe)
        {
            state.open_url(url);
        } else {
            state.open();
        }
        self.state = Some(state);
    }
    fn user_event(&mut self, _events: &ActiveEventLoop, event: Action) {
        let Some(s) = &mut self.state else { return };
        match event {
            Action::Wake => {}
            Action::Command(id) => s.command(id),
            Action::Changed(id, url) => {
                let address = id == s.view().id() && url.is_some() && !s.bar.editing();
                if let Some(u) = url {
                    if s.history.visit(u).is_err() {
                        s.bar.error("Could not save history.")
                    }
                }
                s.refresh(address);
            }
        }
        s.engine.spin_event_loop();
    }
    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(s) = &mut self.state else { return };
        if id == s.parent.id() {
            match event {
                WindowEvent::CloseRequested => {
                    self.state.take();
                    events.exit();
                }
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    s.bar.layout(&s.parent);
                    s.refresh(false);
                }
                _ => {}
            }
            return;
        }
        let view = &s.tabs[s.active];
        match event {
            WindowEvent::Focused(f) => view.set_focused(f),
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => view.resize(size),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                for v in &s.tabs {
                    v.set_hidpi_scale_factor(Scale::new(scale_factor as f32))
                }
            }
            WindowEvent::RedrawRequested => {
                view.paint();
                s.surface.context.present();
            }
            WindowEvent::ModifiersChanged(m) => s.mods = m.state(),
            WindowEvent::KeyboardInput { event, .. } => {
                let key = match event.logical_key {
                    Key::Character(t) => servo::Key::Character(t.to_string()),
                    Key::Named(n) => servo::Key::Named(match n {
                        NamedKey::Enter => servo::NamedKey::Enter,
                        NamedKey::Backspace => servo::NamedKey::Backspace,
                        NamedKey::Tab => servo::NamedKey::Tab,
                        NamedKey::Delete => servo::NamedKey::Delete,
                        NamedKey::Escape => servo::NamedKey::Escape,
                        NamedKey::ArrowLeft => servo::NamedKey::ArrowLeft,
                        NamedKey::ArrowRight => servo::NamedKey::ArrowRight,
                        NamedKey::ArrowUp => servo::NamedKey::ArrowUp,
                        NamedKey::ArrowDown => servo::NamedKey::ArrowDown,
                        NamedKey::Space => return send_space(view, event.state),
                        _ => return,
                    }),
                    _ => return,
                };
                let mut mods = Modifiers::default();
                if s.mods.control_key() {
                    mods |= Modifiers::CONTROL;
                }
                if s.mods.shift_key() {
                    mods |= Modifiers::SHIFT;
                }
                if s.mods.alt_key() {
                    mods |= Modifiers::ALT;
                }
                view.notify_input_event(InputEvent::Keyboard(
                    servo::KeyboardEvent::new_without_event(
                        key_state(event.state),
                        key,
                        servo::Code::Unidentified,
                        servo::Location::Standard,
                        mods,
                        event.repeat,
                        false,
                    ),
                ));
            }
            WindowEvent::MouseInput {
                button: MouseButton::Back,
                state: ElementState::Pressed,
                ..
            } => {
                view.go_back(1);
            }
            WindowEvent::MouseInput {
                button: MouseButton::Forward,
                state: ElementState::Pressed,
                ..
            } => {
                view.go_forward(1);
            }
            WindowEvent::CursorMoved { position, .. } => {
                s.cursor = DevicePoint::new(position.x as f32, position.y as f32);
                view.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(
                    s.cursor.into(),
                )));
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                if state == ElementState::Pressed {
                    s.bar.focus();
                }
                let action = if state == ElementState::Pressed {
                    MouseButtonAction::Down
                } else {
                    MouseButtonAction::Up
                };
                view.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                    action,
                    servo::MouseButton::Primary,
                    s.cursor.into(),
                )));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y, mode) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        let line = 80.0 * s.parent.scale_factor();
                        (x as f64 * line, y as f64 * line, WheelMode::DeltaPixel)
                    }
                    MouseScrollDelta::PixelDelta(p) => (p.x, p.y, WheelMode::DeltaPixel),
                };
                view.notify_input_event(InputEvent::Wheel(WheelEvent::new(
                    WheelDelta { x, y, z: 0., mode },
                    s.cursor.into(),
                    if s.mods.shift_key() {
                        Modifiers::SHIFT
                    } else {
                        Modifiers::default()
                    },
                )));
            }
            _ => {}
        }

        s.engine.spin_event_loop();
    }
}
fn key_state(s: ElementState) -> servo::KeyState {
    if s == ElementState::Pressed {
        servo::KeyState::Down
    } else {
        servo::KeyState::Up
    }
}
fn send_space(v: &WebView, s: ElementState) {
    v.notify_input_event(InputEvent::Keyboard(
        servo::KeyboardEvent::from_state_and_key(key_state(s), servo::Key::Character(" ".into())),
    ));
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .unwrap();
    let html = url::form_urlencoded::byte_serialize(include_bytes!("newtab.html"))
        .collect::<String>()
        .replace('+', "%20");
    let home = Url::parse(&format!("data:text/html;charset=utf-8,{html}"))?;
    let profile = std::path::PathBuf::from(
        std::env::var_os("LOCALAPPDATA").ok_or("Missing profile directory")?,
    )
    .join("Carbon");
    std::fs::create_dir_all(&profile)?;
    let mut builder = EventLoop::<Action>::with_user_event();
    builder.with_msg_hook(|ptr| unsafe { bar::hook(ptr) });
    let events = builder.build()?;
    let mut app = Browser {
        next_frame: None,
        wake: Wake(events.create_proxy()),
        home,
        state: None,
        profile,
    };
    events.run_app(&mut app)?;
    Ok(())
}
