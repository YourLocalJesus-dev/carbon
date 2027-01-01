// Tabs whose websites open in the system's own web view: WebView2 on Windows, WebKitGTK on Linux
// and WKWebView on macOS. `Page` is what differs. All of it runs on the thread with the windows.
use super::shortcuts::BrowserCommand;
use super::{Seen, Tabs};
use crate::{picture, strip};
use carbon::ad_block::{AdBlocker, lists::Folders};
use carbon::downloads::Downloads;
pub(crate) use page::Page;
#[cfg(target_os = "linux")]
pub(crate) use page::{arm, event_loop, pump};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use std::sync::atomic::{AtomicBool, Ordering};
use url::Url;
use vello_cpu::Pixmap;

/// A site's icon is not to be larger, in bytes.
const LARGEST_ICON: usize = 1 << 20;
/// Names the best picture that the page has for itself. Drawings are left out, which nothing here can
/// read.
const FIND_ICON: &str = r#"(() => {
    const links = [...document.querySelectorAll('link[rel~="icon" i], link[rel~="apple-touch-icon" i]')];
    const isPicture = ({ href, type }) => href && !/svg/i.test(type) && !/\.svg([?#]|$)/i.test(href) && !/^data:image\/svg/i.test(href);
    const size = ({ rel, sizes }) => parseInt(sizes?.value) || (/apple/i.test(rel) ? 180 : 16);
    // The smallest that is sharp enough.
    const order = (link) => size(link) >= 32 ? size(link) : 1000 - size(link);
    const best = links.filter(isPicture).sort((a, b) => order(a) - order(b))[0];
    return best?.href ?? new URL('/favicon.ico', location.href).href;
})()"#;

thread_local! {
    static PREFER_SERVO: Cell<bool> = const { Cell::new(false) };
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static WAKER: RefCell<Option<Box<dyn servo::EventLoopWaker>>> = const { RefCell::new(None) };
    static DOWNLOADS: RefCell<Option<Downloads>> = const { RefCell::new(None) };
    static DOWNLOADER: RefCell<Option<servo::Downloader>> = const { RefCell::new(None) };
}

/// Gives the web views what the engine's own pages use too.
pub(crate) fn connect(
    blocker: &Arc<AdBlocker>,
    folders: &Folders,
    downloads: Option<&Downloads>,
    downloader: servo::Downloader,
) {
    #[cfg(not(windows))]
    blocking::set_up(blocker.clone(), folders.clone());
    // WebView2 has no filters for these lists.
    #[cfg(windows)]
    let _ = (blocker, folders);
    DOWNLOADS.set(downloads.cloned());
    DOWNLOADER.set(Some(downloader));
}

/// What the shield says about a website while blocking is on.
pub(crate) fn blocking_status() -> &'static str {
    #[cfg(windows)]
    return "Ads are only blocked in Servo tabs";
    #[cfg(not(windows))]
    blocking::status()
}

fn downloads() -> Option<Downloads> {
    DOWNLOADS.with_borrow(Clone::clone)
}

/// For other threads.
fn waker() -> Option<Box<dyn servo::EventLoopWaker>> {
    WAKER.with_borrow(|waker| waker.as_ref().map(|waker| waker.clone_box()))
}

pub(super) fn matches(url: &Url) -> bool {
    ENABLED.with(Cell::get) && is_web(url) && !PREFER_SERVO.get()
}

/// Only the watch page itself. Music, embeds and live control rooms stay on the ordinary schedule.
pub(super) fn youtube_player(url: &Url) -> bool {
    cfg!(windows)
        && matches!(url.host_str(), Some("www.youtube.com" | "youtube.com" | "m.youtube.com"))
        && (url.path() == "/watch" || url.path().starts_with("/shorts/"))
}

/// A script that says where the page is scrolled to, or null if closing its web view would lose
/// something. What a site stores for one tab ends with the web view.
fn may_close() -> String {
    format!(
        "(() => {{ try {{ if (sessionStorage.length || document.querySelector('iframe, [contenteditable], select option:checked:not([selected])')) return null; }} catch {{ return null; }} return {}; }})()",
        super::MAY_SLEEP
    )
}

fn is_web(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

/// In pixels of the screen: left, top, right and bottom.
pub(crate) type Bounds = (i32, i32, i32, i32);

// Each web view is checked on every browser turn. An empty mailbox must
// not take a mutex or write to a shared cache line while other tabs animate.
struct Mailbox<T> {
    ready: AtomicBool,
    slot: Mutex<Option<T>>,
}

impl<T> Default for Mailbox<T> {
    fn default() -> Self {
        Self {
            ready: AtomicBool::new(false),
            slot: Mutex::new(None),
        }
    }
}

impl<T> Mailbox<T> {
    fn send(&self, value: T) {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        *slot = Some(value);
        self.ready.store(true, Ordering::Release);
    }

    fn take(&self) -> Option<T> {
        if !self.ready.load(Ordering::Acquire) {
            return None;
        }
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        self.ready.store(false, Ordering::Release);
        slot.take()
    }
}

#[derive(Clone, Default)]
struct Answer(Arc<Mailbox<(String, Option<Url>)>>);

impl Answer {
    fn set_with_initiator(&self, text: String, initiator: Option<Url>) {
        self.0.send((text, initiator));
    }
    fn take(&self) -> Option<String> {
        self.take_with_initiator().map(|(text, _)| text)
    }
    fn take_with_initiator(&self) -> Option<(String, Option<Url>)> {
        self.0.take()
    }
}

/// What a page has reported and the window has not taken in yet, on every system.
#[derive(Default)]
struct State {
    dirty: Cell<bool>,
    failed: Cell<bool>,
    renderer_lost: Cell<bool>,
    browser_lost: Cell<bool>,
    retried: Cell<bool>,
    loading: Cell<bool>,
    /// Whether there is something to show.
    started: Cell<bool>,
    full: Cell<Option<bool>>,
    action: Cell<Option<BrowserCommand>>,
    // URL and whether the new tab should take focus.
    popup: RefCell<Option<(Url, bool)>>,
    /// Asking the web view each time costs a call for every movement of the mouse.
    can_go: Cell<(bool, bool)>,
    found: Answer,
    may_rest: Answer,
    resting: Cell<bool>,
    tried_to_rest: Cell<Option<Instant>>,
    /// Whether the page that shows has been asked for its icon.
    has_asked: Cell<bool>,
    icon: Answer,
    /// Where the icon is from that the tab has or waits for.
    icon_from: RefCell<Option<String>>,
    picture: Arc<Mailbox<Pixmap>>,
}

impl State {
    /// Wakes the event loop, which then draws once. Asking for a redraw here would draw the old
    /// state first, and never come while the window is minimized.
    fn changed(&self) {
        self.dirty.set(true);
        wake();
    }
    /// Fetches the icon that the page has named, if it is another one.
    fn fetch_icon(&self, size: u32) {
        // Keep the origin captured when the page's script was issued. Do not infer it from
        // the favicon URL: that would let a page make a request appear to originate locally.
        let Some((text, Some(initiator))) = self.icon.take_with_initiator() else {
            return;
        };
        let Some(named) = serde_json::from_str::<String>(&text).ok() else {
            return;
        };
        if self.icon_from.borrow().as_ref() == Some(&named) {
            return;
        }
        let url = Url::parse(&named).ok().filter(|url| is_web(url) || url.scheme() == "data");
        let (Some(url), Some(downloader), Some(waker)) =
            (url, DOWNLOADER.with_borrow(Clone::clone), waker())
        else {
            return;
        };
        self.icon_from.replace(Some(named));
        let place = self.picture.clone();
        // Without the thread there is no icon.
        let _ = std::thread::Builder::new().name("Icon".into()).spawn(move || {
            let picture = downloader
                .get_from(url, &initiator, LARGEST_ICON)
                .and_then(|bytes| std::panic::catch_unwind(|| picture::from_bytes(&bytes, size)).ok()?);
            if let Some(picture) = picture {
                place.send(picture);
                waker.wake();
            }
        });
    }
    fn fail(&self) {
        self.failed.set(true);
        self.changed();
    }
}

fn wake() {
    WAKER.with_borrow(|waker| {
        if let Some(waker) = waker {
            waker.wake();
        }
    });
}

impl Page {
    #[cfg(windows)]
    pub(super) fn resting(&self) -> bool {
        self.state.resting.get()
    }
    pub(crate) fn can_go(&self, forward: bool) -> bool {
        let (back, ahead) = self.state.can_go.get();
        if forward { ahead } else { back }
    }
    /// Which of the found places shows, from 1, and how many there are.
    pub(crate) fn take_found(&self) -> Option<(usize, usize)> {
        serde_json::from_str(&self.state.found.take()?).ok()
    }
    pub(crate) fn find(&self, script: &str) {
        self.script(script, Some(&self.state.found));
    }
    pub(crate) fn stop_finding(&self, script: &str) {
        self.script(script, None);
    }
}

impl Tabs {
    pub(crate) fn apply_preferences(&self, settings: &crate::settings::Settings) {
        PREFER_SERVO.set(settings.prefer_servo);
        self.adaptive_rest.set(cfg!(windows) && settings.sleep_after_minutes.is_none());
        let delay = match settings.sleep_after_minutes {
            None => Some(super::SLEEP_AFTER),
            Some(minutes) => Duration::try_from_secs_f32(minutes * 60.0).ok().filter(|d| !d.is_zero()),
        };
        self.sleep_after.set(delay);
    }

    pub(crate) fn enable_webview(enabled: bool, waker: Box<dyn servo::EventLoopWaker>) {
        ENABLED.with(|v| v.set(enabled));
        WAKER.set(Some(waker));
    }
    pub(crate) fn compat(&self) -> Option<Rc<Page>> {
        self.tabs.borrow().get(self.active.get())?.compat.clone()
    }
    pub(crate) fn switch_engine(&self) {
        if let Some(url) = self.url().filter(is_web) {
            self.load_in(url, self.compat().is_none());
        }
    }
    /// `covered` is how much of the top of the page the browser needs for itself, and `holes` are
    /// where it has something over the page.
    pub(crate) fn fit_compat(&self, visible: bool, covered: u32, holes: &[Bounds]) {
        let size = self.window.inner_size();
        let bounds = (
            self.side_width() as i32,
            (self.strip_height() + covered) as i32,
            size.width as i32,
            size.height as i32,
        );
        // Windows gives a minimized window no size. Its page must not go on drawing.
        let visible = visible
            && bounds.2 > bounds.0
            && bounds.3 > bounds.1
            && self.window.is_minimized() != Some(true);
        for (index, tab) in self.tabs.borrow().iter().enumerate() {
            if let Some(p) = &tab.compat {
                p.display(visible && index == self.active.get(), bounds, holes);
            }
        }
    }
    /// Lets pages rest that nobody has looked at for a while. Returns when to come again.
    pub(super) fn rest_compat(&self, now: Instant, sleep_after: Duration) -> Option<Instant> {
        // Keep the most recently used background page warm under tab pressure.
        // Explicit sleep settings always take precedence.
        let tabs = self.tabs.borrow();
        let adaptive = self.adaptive_rest.get() && tabs.len() >= 4;
        let warm = if adaptive {
            tabs.iter().filter(|t| t.compat.is_some()).filter_map(|t| t.left_at).max()
        } else { None };
        let first_check = if tabs.len() >= 8 { 30 } else if tabs.len() >= 6 { 45 } else { 90 };
        let mut next: Option<Instant> = None;
        for tab in tabs.iter() {
            let (Some(left_at), Some(p)) = (tab.left_at, &tab.compat) else {
                continue;
            };
            if p.state.resting.get() || !tab.has_page || tab.is_loading || tab.is_lively {
                continue;
            }
            // One that plays something or would lose what was typed is asked again later.
            let tried = p.state.tried_to_rest.get();
            // An idle player can keep scripts and video buffers around even with just two tabs.
            // Ask once on the automatic setting, then return to the normal retry interval.
            let video = tab.url.as_ref().filter(|url| youtube_player(url));
            let delay = if self.adaptive_rest.get() && video.is_some() && tried.is_none() {
                sleep_after.min(Duration::from_secs(12))
            } else if adaptive && tried.is_none() && warm != Some(left_at) {
                sleep_after.min(Duration::from_secs(first_check))
            } else { sleep_after };
            let mut due = tried.map_or(left_at, |tried| tried.max(left_at)) + delay;
            if due <= now {
                p.state.tried_to_rest.set(Some(now));
                if let Some(url) = video {
                    // Never discard a watch page. Restoring a URL loses playback position.
                    p.script_with_initiator(
                        include_str!("compat/paused_video.js"),
                        Some(&p.state.may_rest),
                        Some(url.clone()),
                    );
                } else {
                    p.rest();
                }
                due = now + sleep_after;
            }
            next = Some(next.map_or(due, |next| next.min(due)));
        }
        next
    }
    pub(crate) fn update_compat(&self) -> Option<BrowserCommand> {
        #[cfg(windows)]
        page::cancel_stopped();
        #[cfg(not(target_os = "macos"))]
        page::answer_downloads();
        let link = self
            .tabs
            .borrow_mut()
            .get_mut(self.active.get())
            .and_then(|t| t.compat_link.take());
        if let Some(url) = link {
            self.load(url);
        }
        #[cfg(not(windows))]
        blocking::poll();
        let icon_size = (strip::ICON * self.window.scale_factor()).round() as u32;
        let mut action = None;
        let mut popup = None;
        let mut full = None;
        let mut fallback = Vec::new();
        let mut recovery = Vec::new();
        for (index, tab) in self.tabs.borrow_mut().iter_mut().enumerate() {
            let Some(view) = tab.compat.as_ref() else { continue };
            let state = &view.state;
            if !state.dirty.get()
                && !state.may_rest.0.ready.load(Ordering::Acquire)
                && !state.icon.0.ready.load(Ordering::Acquire)
                && !state.picture.ready.load(Ordering::Acquire)
            {
                continue;
            }
            let p = view.clone();
            let state = &p.state;
            if let Some((answer, player)) = state.may_rest.take_with_initiator()
                && tab.left_at.is_some()
                && !tab.is_lively && index != self.active.get()
                && state.tried_to_rest.get().is_some_and(|tried| Some(tried) >= tab.left_at)
                && !tab.is_loading && !state.loading.get()
                // Only a positive reply from the same watch page allows suspension.
                && (player.is_none() || (answer == "true" && p.source() == player))
            {
                if answer.starts_with('[') {
                    p.discard(&answer);
                } else {
                    // Only Windows can let a page rest without closing it.
                    #[cfg(windows)]
                    p.suspend();
                }
            }
            state.fetch_icon(icon_size);
            let picture = state.picture.take();
            if let Some(picture) = picture {
                tab.icon = Some(Arc::new(picture));
                self.is_changed.set(true);
            }
            if !state.dirty.take() {
                continue;
            }
            self.is_changed.set(true);
            if state.browser_lost.get() || state.renderer_lost.take() {
                recovery.push((index, p.clone()));
                continue;
            }
            if state.failed.get() {
                fallback.push((index, tab.url.clone().unwrap_or_else(|| p.initial.clone())));
                continue;
            }
            // Never replay stale actions after returning to a background tab.
            let pending = (state.action.take(), state.popup.take(), state.full.take());
            if self.active.get() == index {
                (action, popup, full) = pending;
            }
            if !p.is_ready() {
                continue;
            }
            tab.is_loading = state.loading.get();
            state.can_go.set((p.has_history(false), p.has_history(true)));
            if let Some(url) = p.source().filter(is_web) {
                // Another site must not go by this one's icon.
                if tab.url.as_ref().is_some_and(|old| old.host_str() != url.host_str()) {
                    tab.icon = None;
                    state.icon_from.take();
                }
                tab.url = Some(url);
            }
            if tab.is_loading {
                state.has_asked.set(false);
            } else if !state.has_asked.replace(true) {
                // Capture the page URL natively when issuing the script. Its asynchronous
                // result carries this initiator, even if navigation happens before it returns.
                p.script_with_initiator(FIND_ICON, Some(&state.icon), p.source());
            }
            if let Some(title) = p.title() {
                // Those with messages say so in their title, and have to stay awake for it.
                tab.is_lively |= tab.left_at.is_some()
                    && !tab.is_loading
                    && tab.has_page
                    && !tab.title.is_empty()
                    && tab.title != title;
                tab.title = title;
            }
            if !tab.is_loading
                && let Some(url) = tab.url.clone()
            {
                tab.has_page = true;
                if !crate::private::is_private()
                    && tab.noted.as_ref().is_none_or(|(last, _)| last != &url)
                {
                    tab.noted = Some((url.clone(), Instant::now()));
                    self.seen.borrow_mut().push(Seen::Visit {
                        url,
                        title: tab.title.clone(),
                        about: String::new(),
                        is_typed: std::mem::take(&mut tab.is_chosen),
                    });
                }
            }
        }
        // Reload the same web view once to keep profile, history and origin intact. A second
        // failure waits for a manual retry instead of looping.
        for (index, p) in recovery {
            if index == self.active.get() {
                self.set_fullscreen(false);
            }
            let recovered =
                !p.state.browser_lost.get() && !p.state.retried.replace(true) && p.retry();
            if !recovered {
                let mut tabs = self.tabs.borrow_mut();
                let tab = &mut tabs[index];
                tab.compat = None;
                tab.title = "This page crashed. Reload it to try again.".into();
                tab.is_loading = false;
                tab.has_page = false;
                tab.icon = None;
                self.is_switched.set(true);
            }
        }
        for (index, url) in fallback {
            let page = self.new_page(url);
            if self.active.get() != index {
                page.hide();
            }
            let mut tabs = self.tabs.borrow_mut();
            tabs[index].compat = None;
            tabs[index].webview = Some(page);
        }
        if let Some(full) = full {
            self.set_fullscreen(full);
        }
        if let Some((url, activate)) = popup {
            self.open(Some(url), activate);
        }
        action
    }
}

#[cfg(not(windows))]
mod content_rules;
#[cfg(not(windows))]
mod blocking;
#[cfg(windows)]
#[path = "compat/webview.rs"]
mod page;
#[cfg(not(windows))]
#[path = "compat/webkit.rs"]
mod page;
