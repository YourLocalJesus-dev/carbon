#![windows_subsystem = "windows"]
// The controller, COM handlers and native windows all live on the same STA.
use std::{path::PathBuf, sync::mpsc};
use url::Url;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::*,
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    platform::windows::{EventLoopBuilderExtWindows, WindowAttributesExtWindows},
    raw_window_handle::HasWindowHandle,
    window::{Window, WindowId},
};
#[path = "../../windows-ui/bar.rs"]
mod bar;
mod browser;
mod tab;
use bar::*;
use browser::*;
use carbon_core::{library, session, settings};
use library::Library;
use session::{Saved, Session, Snapshot};
use tab::*;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Debug)]
enum Action {
    Command(usize),
    Report(u64, String),
    PageFull(u64, bool),
    Audio(u64),
    RendererLost(u64),
    BrowserLost,
    DataCleared(bool),
    Popup(u64),
    MatchCount(u64),
    Refresh(u64, bool),
    Internal(u64, String, String),
}

struct App {
    profile: PathBuf,
    proxy: EventLoopProxy<Action>,
    env: ICoreWebView2Environment,
    browser: Option<Browser>,
}
impl App {
    fn create(&self, events: &ActiveEventLoop) -> Result<Browser> {
        let parent = events.create_window(
            Window::default_attributes()
                .with_title("Carbon Compatibility")
                .with_visible(!cfg!(test))
                .with_inner_size(LogicalSize::new(1100, 760))
                .with_min_inner_size(LogicalSize::new(680, 320))
                .with_clip_children(true),
        )?;
        // The parent is dropped after all tabs and the child window.
        let attrs = unsafe {
            Window::default_attributes().with_parent_window(Some(parent.window_handle()?.as_raw()))
        };
        let page = events.create_window(
            attrs
                .with_decorations(false)
                .with_resizable(false)
                .with_clip_children(true),
        )?;
        let bar = Bar::new(&parent, &page, self.proxy.clone(), &self.profile);
        let (session, previous) =
            Session::start_with_policy(&self.profile, bar.settings.options.restore(), |n| {
                bar.recover(n)
            });
        let mut browser = Browser {
            session,
            page_full: false,
            tabs: vec![],
            active: 0,
            next_id: 0,
            closed: vec![],
            env: self.env.clone(),
            proxy: self.proxy.clone(),
            marks: Library::open(self.profile.join("bookmarks.txt"))?,
            history: Library::open(self.profile.join("history.txt"))?,
            bar,
            page,
            parent,
        };
        browser.restore(previous)?;
        let requested = std::env::args()
            .nth(1)
            .and_then(|s| Url::parse(&s).ok())
            .filter(library::safe);
        if requested.is_some() || browser.tabs.is_empty() {
            browser.open(requested)?;
        }
        Ok(browser)
    }
}
impl ApplicationHandler<Action> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.browser.is_none() {
            match self.create(events) {
                Ok(b) => self.browser = Some(b),
                Err(e) => {
                    if cfg!(test) {
                        panic!("{e}")
                    } else {
                        alert(&e.to_string());
                    }
                    events.exit();
                }
            }
        }
    }
    fn user_event(&mut self, events: &ActiveEventLoop, event: Action) {
        if matches!(event, Action::BrowserLost) {
            if let Some(mut b) = self.browser.take() {
                b.checkpoint(false);
                drop(b);
                alert(
                    "The WebView2 browser process stopped. Reopen Carbon Compatibility to recover your tabs.",
                );
                events.exit();
            }
            return;
        }
        if let Some(b) = self.browser.as_mut()
            && let Err(e) = b.event(event)
        {
            b.bar.error(&e.to_string());
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(b) = self.browser.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested if id == b.parent.id() => {
                b.checkpoint(true);
                self.browser.take();
                events.exit();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if id == b.parent.id() {
                    b.bar.layout(&b.parent);
                    let _ = b.refresh(false);
                }
                let _ = b.tab().resize(&b.page);
            }
            WindowEvent::Moved(_) => unsafe {
                let _ = b.tab().controller.NotifyParentWindowPositionChanged();
            },
            _ => {}
        }
    }
}
fn alert(message: &str) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            &HSTRING::from("Carbon Compatibility"),
            MB_ICONERROR,
        );
    }
}
fn run() -> Result<()> {
    let profile =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing profile directory")?)
            .join("CarbonCompatibility");
    let profile = library::profile(profile)?;
    std::fs::create_dir_all(&profile)?;
    let env = environment(profile.join("WebView2"))?;
    let mut builder = EventLoop::<Action>::with_user_event();
    builder.with_msg_hook(|ptr| unsafe { bar::hook(ptr) });
    let events = builder.build()?;
    let mut app = App {
        env,
        profile,
        proxy: events.create_proxy(),
        browser: None,
    };
    events.run_app(&mut app)?;
    Ok(())
}
fn main() {
    // All controllers and the shared environment drop before COM shuts down.
    unsafe {
        if let Err(e) = CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() {
            alert(&e.to_string());
            return;
        }
        if let Err(e) = run() {
            alert(&e.to_string());
        }
        CoUninitialize();
    }
}

#[cfg(test)]
mod smoke;
