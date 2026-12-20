// Integration follows Servo 0.9's winit_minimal example (MPL-2.0).
// https://github.com/servo/servo/blob/v0.9.0/components/servo/examples/winit_minimal.rs
use euclid::Scale;
use servo::{
    DevicePoint, EventLoopWaker, InputEvent, Modifiers, MouseButtonAction, MouseButtonEvent,
    MouseMoveEvent, RenderingContext, Servo, ServoBuilder, WebView, WebViewBuilder,
    WebViewDelegate, WheelDelta, WheelEvent, WheelMode, WindowRenderingContext,
};
use std::rc::Rc;
use url::Url;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    raw_window_handle::{HasDisplayHandle, HasWindowHandle},
    window::{Window, WindowId},
};

#[derive(Clone)]
struct Wake(EventLoopProxy<()>);
impl EventLoopWaker for Wake {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        let _ = self.0.send_event(());
    }
}

struct Surface {
    context: Rc<WindowRenderingContext>,
    window: Window,
}
impl WebViewDelegate for Surface {
    fn notify_url_changed(&self, _: WebView, url: Url) {
        let origin = if url.scheme() == "file" {
            "Engine check".to_owned()
        } else {
            url.origin().ascii_serialization()
        };
        self.window.set_title(&format!("Carbon — {origin}"));
    }

    fn notify_new_frame_ready(&self, _: WebView) {
        self.window.request_redraw();
    }
}

struct Tab {
    view: WebView,
    engine: Servo,
    surface: Rc<Surface>,
    cursor: DevicePoint,
}
struct Browser {
    wake: Wake,
    home: Url,
    tab: Option<Tab>,
}

impl ApplicationHandler<()> for Browser {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.tab.is_some() {
            return;
        }
        let window = events
            .create_window(Window::default_attributes().with_title("Carbon — Engine trial"))
            .expect("Window creation failed");
        let context = Rc::new(
            WindowRenderingContext::new(
                events.display_handle().unwrap(),
                window.window_handle().unwrap(),
                window.inner_size(),
            )
            .expect("Graphics initialization failed"),
        );
        context
            .make_current()
            .expect("Cannot activate graphics context");
        let engine = ServoBuilder::default()
            .event_loop_waker(Box::new(self.wake.clone()))
            .build();
        let surface = Rc::new(Surface { window, context });
        let view = WebViewBuilder::new(&engine, surface.context.clone())
            .delegate(surface.clone())
            .url(self.home.clone())
            .hidpi_scale_factor(Scale::new(surface.window.scale_factor() as f32))
            .build();
        view.set_focused(true);
        self.tab = Some(Tab {
            view,
            engine,
            surface,
            cursor: DevicePoint::default(),
        });
    }
    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        if let Some(tab) = &self.tab {
            tab.engine.spin_event_loop();
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(tab) = &mut self.tab else { return };
        let view = &tab.view;
        match event {
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                match event.logical_key {
                    Key::Named(NamedKey::F5) => view.reload(),
                    Key::Named(NamedKey::F6) => view.load(self.home.clone()),
                    Key::Named(NamedKey::F7) => {
                        view.go_back(1);
                    }
                    Key::Named(NamedKey::F8) => {
                        view.go_forward(1);
                    }
                    _ => {}
                }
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
            WindowEvent::CloseRequested => {
                self.tab.take();
                events.exit();
                return;
            }
            WindowEvent::Focused(f) => view.set_focused(f),
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => view.resize(size),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                view.set_hidpi_scale_factor(Scale::new(scale_factor as f32))
            }
            WindowEvent::RedrawRequested => {
                view.paint();
                tab.surface.context.present();
            }
            WindowEvent::CursorMoved { position, .. } => {
                tab.cursor = DevicePoint::new(position.x as f32, position.y as f32);
                view.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(
                    tab.cursor.into(),
                )));
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                let action = if state == ElementState::Pressed {
                    MouseButtonAction::Down
                } else {
                    MouseButtonAction::Up
                };
                view.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                    action,
                    servo::MouseButton::Primary,
                    tab.cursor.into(),
                )));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y, mode) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x as f64, y as f64, WheelMode::DeltaLine),
                    MouseScrollDelta::PixelDelta(p) => (p.x, p.y, WheelMode::DeltaPixel),
                };
                view.notify_input_event(InputEvent::Wheel(WheelEvent::new(
                    WheelDelta { x, y, z: 0., mode },
                    tab.cursor.into(),
                    Modifiers::default(),
                )));
            }
            _ => {}
        }
        tab.engine.spin_event_loop();
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("TLS initialization failed");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../preview/index.html")
        .canonicalize()?;
    let home = Url::from_file_path(path).map_err(|_| "Cannot find Carbon start page")?;
    let events = EventLoop::<()>::with_user_event().build()?;
    let mut app = Browser {
        wake: Wake(events.create_proxy()),
        home,
        tab: None,
    };
    events.run_app(&mut app)?;
    Ok(())
}
