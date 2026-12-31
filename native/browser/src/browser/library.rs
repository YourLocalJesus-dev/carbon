//! Internal tabs. Only the visible page owns drawing buffers or a result set.
mod preferences;
use super::bookmark_bar::Choice;
use super::{Browser, Key, KeyEvent, Library, NamedKey, keys};
use crate::{
    canvas::{Canvas, Color},
    strip,
};
use carbon::downloads::{self, State};
use std::sync::mpsc::{Receiver, TryRecvError};
use url::Url;
use vello_cpu::kurbo::Rect;

type Visits = Vec<(String, String, i64)>;
enum Origin {
    Setting(String, preferences::Action),
    Bookmark(crate::bookmarks::Place),
    Visit(String),
    File(downloads::Item),
}
struct Row {
    title: String,
    detail: String,
    source: Origin,
}

pub(super) struct Page {
    kind: Library,
    canvas: Canvas,
    query: String,
    offset: usize,
    capacity: usize,
    revision: Option<u64>,
    waiting: Option<Receiver<Visits>>,
    rows: Vec<Row>,
    failed: bool,
    dirty: bool,
    layout: (f64, f64, f64, winit::window::Theme),
    searching: bool,
    refresh: std::cell::Cell<bool>,
}

const TOP: f64 = 130.;
const ROW: f64 = 64.;

impl Page {
    fn invalidate(&mut self) {
        self.revision = None;
        self.waiting = None;
        self.rows.clear();
        self.failed = false;
        self.dirty = true;
    }
    fn has_next(&self) -> bool {
        self.rows.len() > self.capacity
    }
    fn turn(&mut self, forward: bool) {
        if forward && !self.has_next() || !forward && self.offset == 0 {
            return;
        }
        self.offset = if forward {
            self.offset + self.capacity
        } else {
            self.offset.saturating_sub(self.capacity)
        };
        self.invalidate();
    }
}

impl Browser {
    pub(super) fn invalidate_preferences(&self) {
        if let Some(p) = &self.library
            && matches!(p.kind, Library::Settings | Library::Bookmarks)
        {
            p.refresh.set(true);
            self.window.request_redraw();
        }
    }

    pub(super) fn open_library(&mut self, kind: Library) {
        if self.tabs.is_fullscreen.get() {
            return;
        }
        self.close_popup();
        self.close_find_bar();
        self.tabs.open_library(kind);
        self.focus_address(false);
        self.update_library();
        self.window.request_redraw();
    }

    pub(super) fn update_library(&mut self) {
        let Some(kind) = self.tabs.library() else {
            self.library = None;
            return;
        };
        let room = self.room();
        let scale = room.scale;
        let width = ((room.width - room.left) / scale).clamp(1., 840.);
        let height = ((room.height - room.top) / scale).clamp(1., 1040.);
        let layout = (width, height, scale, self.theme);
        if self.library.as_ref().is_none_or(|p| p.kind != kind) {
            self.library = Some(Page {
                kind,
                canvas: Canvas::new(self.context.clone()),
                query: String::new(),
                offset: 0,
                capacity: 0,
                revision: None,
                waiting: None,
                rows: vec![],
                failed: false,
                dirty: true,
                layout,
                searching: false,
                refresh: std::cell::Cell::new(false),
            });
        }
        let p = self.library.as_mut().unwrap();
        let capacity = ((height - TOP - 52.) / ROW).floor().max(1.) as usize;
        if p.capacity != capacity {
            p.capacity = capacity;
            p.offset = 0;
            p.invalidate();
        }
        if p.layout != layout {
            p.layout = layout;
            p.dirty = true;
        }
        if p.refresh.take() {
            p.invalidate();
        }
        if matches!(kind, Library::Settings | Library::Bookmarks) && p.revision.is_none() {
            let offset = p.offset;
            let query = p.query.clone();
            let rows = if kind == Library::Settings {
                self.options(&query, offset, capacity + 1)
            } else {
                self.bookmarks
                    .as_ref()
                    .map(|b| preferences::saved(b, &query, offset, capacity + 1))
                    .unwrap_or_default()
            };
            let p = self.library.as_mut().unwrap();
            p.rows = rows;
            p.revision = Some(0);
        }
        let p = self.library.as_mut().unwrap();
        match kind {
            Library::Settings | Library::Bookmarks => {}
            Library::History => {
                if let Some(history) = self
                    .history
                    .as_ref()
                    .filter(|_| !crate::private::is_private())
                {
                    let history = history.borrow();
                    if p.revision != Some(history.revision) {
                        p.revision = Some(history.revision);
                        p.waiting = Some(history.recent(p.query.clone(), p.offset, capacity + 1));
                    }
                    if let Some(rx) = &p.waiting {
                        match rx.try_recv() {
                            Err(TryRecvError::Empty) => {}
                            result => {
                                p.failed = result.is_err();
                                p.waiting = None;
                                p.rows = result
                                    .unwrap_or_default()
                                    .into_iter()
                                    .map(|(url, title, time)| {
                                        let now = std::time::SystemTime::now()
                                            .duration_since(std::time::UNIX_EPOCH)
                                            .unwrap_or_default()
                                            .as_secs();
                                        let minutes =
                                            now.saturating_sub(time.max(0) as u64 / 1000) / 60;
                                        let age = match minutes {
                                            0 => "Now".into(),
                                            1..60 => format!("{minutes}m ago"),
                                            60..1440 => format!("{}h ago", minutes / 60),
                                            _ => format!("{}d ago", minutes / 1440),
                                        };
                                        Row {
                                            title: if title.is_empty() {
                                                url.clone()
                                            } else {
                                                title
                                            },
                                            detail: format!("{age}   ·   {url}"),
                                            source: Origin::Visit(url),
                                        }
                                    })
                                    .collect();
                                p.dirty = true;
                            }
                        }
                    }
                } else {
                    p.failed = true;
                }
            }
            Library::Downloads => {
                if let Some(d) = &self.downloads {
                    let version = d.version();
                    if p.revision != Some(version) {
                        p.revision = Some(version);
                        p.rows = d
                            .library_items(&p.query, p.offset, capacity + 1)
                            .into_iter()
                            .map(|file| {
                                let status = match file.state {
                                    State::Asking => "Click to save",
                                    State::Done => "Completed",
                                    State::Running => "Downloading",
                                    State::Stopped => "Cancelled",
                                    State::Failed(_) => "Failed",
                                };
                                let size = if file.received < 1024 {
                                    format!("{} B", file.received)
                                } else {
                                    format!("{:.1} KiB", file.received as f64 / 1024.)
                                };
                                Row {
                                    title: file.name.clone(),
                                    detail: format!("{status}   ·   {size}   ·   {}", file.url),
                                    source: Origin::File(file),
                                }
                            })
                            .collect();
                        p.dirty = true;
                    }
                } else {
                    p.failed = true;
                }
            }
        }
        if p.waiting.is_none() && p.rows.is_empty() && p.offset > 0 {
            p.offset = 0;
            p.invalidate();
            self.window.request_redraw();
        }
        if p.dirty {
            self.window.request_redraw();
        }
    }

    pub(super) fn turn_library(&mut self, forward: bool) {
        if let Some(p) = &mut self.library {
            p.turn(forward);
            self.update_library();
        }
    }

    pub(super) fn library_key(&mut self, event: &KeyEvent) -> bool {
        let Some(p) = self.library.as_mut() else {
            return false;
        };
        match &event.logical_key {
            Key::Named(NamedKey::PageDown) => {
                self.turn_library(true);
                return true;
            }
            Key::Named(NamedKey::PageUp) => {
                self.turn_library(false);
                return true;
            }
            Key::Character(s) if self.modifiers == keys::COMMAND && s.eq_ignore_ascii_case("f") => {
                p.searching = true;
                p.dirty = true;
                self.window.request_redraw();
                return true;
            }
            _ if self.modifiers.control_key()
                || self.modifiers.alt_key()
                || self.modifiers.super_key() =>
            {
                return false;
            }
            Key::Named(NamedKey::Escape) if p.searching || !p.query.is_empty() => {
                p.query.clear();
                p.searching = false;
            }
            Key::Named(NamedKey::Backspace) if p.searching => {
                p.query.pop();
            }
            _ => {
                let Some(s) = event
                    .text
                    .as_ref()
                    .filter(|s| !s.chars().any(char::is_control))
                else {
                    return false;
                };
                p.searching = true;
                if p.query.len() < 128 {
                    p.query.push_str(s);
                }
            }
        }
        p.offset = 0;
        p.invalidate();
        self.update_library();
        true
    }

    pub(super) fn click_library(&mut self) {
        self.focus_address(false);
        let room = self.room();
        let Some(p) = self.library.as_mut() else {
            return;
        };
        let (w, _, s, _) = p.layout;
        let x = (f64::from(self.cursor.x) - (room.width + room.left - w * s) / 2.) / s;
        let y = (f64::from(self.cursor.y) - room.top) / s;
        if x < 0. || x >= w {
            return;
        }
        p.searching = (72.0..116.0).contains(&y);
        p.dirty = true;
        self.window.request_redraw();
        if p.searching {
            if x > w - 60. {
                p.query.clear();
                p.offset = 0;
                p.invalidate();
                self.update_library();
            }
            return;
        }
        if (20.0..62.0).contains(&y) && x > w - 148. {
            match p.kind {
                Library::Settings => self.open_library(Library::Bookmarks),
                Library::Bookmarks => {
                    if self.bookmarks.as_ref().is_some_and(|b| b.can_undo()) {
                        self.choose(Choice::Undo, false);
                    } else {
                        self.open_library(Library::Settings);
                    }
                }
                Library::History => self.open_history_menu(),
                Library::Downloads => {
                    if let Some(d) = &self.downloads {
                        downloads::show_folder(&d.folder());
                    }
                }
            }
            return;
        }
        if y < TOP {
            return;
        }
        let i = ((y - TOP) / ROW) as usize;
        if i >= p.capacity {
            if x > w - 190. && y < TOP + ROW * p.capacity as f64 + 48. {
                self.turn_library(x > w - 94.);
            }
            return;
        }
        let Some(row) = p.rows.get(i) else { return };
        let action = x > w - 110.;
        match &row.source {
            Origin::Setting(_, option) => {
                let option = option.clone();
                self.apply_option(option);
                return;
            }
            Origin::Bookmark(place) => {
                let choice = if action {
                    Choice::Edit(place.clone())
                } else {
                    Choice::Open(place.clone())
                };
                self.choose(choice, false);
                return;
            }
            Origin::Visit(url) if action => {
                if let Some(h) = &self.history {
                    h.borrow_mut().forget(url);
                }
            }
            Origin::Visit(url) => {
                if let Ok(url) = Url::parse(url) {
                    self.go(url, true, true);
                    return;
                }
            }
            Origin::File(file) => {
                if let Some(d) = &self.downloads {
                    if action {
                        if file.state.is_active() {
                            d.stop(file.id)
                        } else {
                            d.forget(&[file.id])
                        }
                    } else if file.state == State::Asking {
                        d.answer(file.id, true);
                    } else if file.state == State::Done {
                        downloads::show_in_folder(&file.path);
                    }
                }
            }
        }
        p.invalidate();
        self.update_library();
    }

    pub(super) fn draw_library(&mut self) {
        let room = self.room();
        let Some(p) = self.library.as_mut() else {
            return;
        };
        let (w, h, s, theme) = p.layout;
        let left = ((room.left + room.width - w * s) / 2.).round() as i32;
        if p.dirty {
            p.dirty = false;
            let c = strip::colors(theme);
            let more = p.has_next();
            let canvas = &mut p.canvas;
            canvas.begin((w * s) as u32, (h * s) as u32);
            let rect = |x: f64, y: f64, right: f64, bottom: f64| {
                Rect::new(x * s, y * s, right * s, bottom * s)
            };
            canvas.fill(&rect(0., 0., w, h), c.front);
            let fonts = &mut self.fonts;
            let mut label = |canvas: &mut Canvas,
                             t: &str,
                             x: f64,
                             y: f64,
                             size: f64,
                             color: Color,
                             end: f64| {
                if end <= x {
                    return;
                }
                let text = t
                    .chars()
                    .take(220)
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect::<String>();
                let size = (size * s) as f32;
                let line = fonts.line(&text, size);
                canvas.clip(rect(x, y - 32., end, y + 7.));
                canvas.text(&line, size, (x * s, y * s), color);
                canvas.unclip();
            };
            let (heading, top_action, search, empty_text, footnote) = match p.kind {
                Library::Settings => (
                    "Settings",
                    "Bookmarks",
                    "Search settings",
                    "No settings available",
                    "Select a setting to change it",
                ),
                Library::Bookmarks => (
                    "Bookmarks",
                    if self.bookmarks.as_ref().is_some_and(|b| b.can_undo()) {
                        "Undo change"
                    } else {
                        "Settings"
                    },
                    "Search bookmarks and folders",
                    "Press Ctrl+D on a website to save it",
                    "Select a page to open it · Edit to move or remove",
                ),
                Library::History => (
                    "History",
                    "Manage history",
                    "Search history",
                    "No visits yet",
                    "Open a visit in a new tab",
                ),
                Library::Downloads => (
                    "Downloads",
                    "Open folder",
                    "Search downloads",
                    "No downloads this session",
                    "Select a file to show it in its folder",
                ),
            };
            label(canvas, heading, 22., 50., 25., c.text, w - 144.);
            label(canvas, top_action, w - 140., 48., 14., c.accent, w - 10.);
            canvas.fill(
                &rect(18., 72., w - 18., 116.).to_rounded_rect(10. * s),
                c.field,
            );
            let hint = if p.searching {
                "Type to search…"
            } else {
                search
            };
            label(
                canvas,
                if p.query.is_empty() { hint } else { &p.query },
                32.,
                99.,
                15.,
                if p.searching { c.accent } else { c.text },
                w - 62.,
            );
            if !p.query.is_empty() {
                label(canvas, "×", w - 49., 100., 20., c.text, w - 16.);
            }
            if p.rows.is_empty() {
                let empty = if p.failed {
                    "Unavailable in this window"
                } else if p.waiting.is_some() {
                    "Loading…"
                } else if !p.query.is_empty() {
                    "No matches"
                } else {
                    empty_text
                };
                label(canvas, empty, 24., 169., 15., c.faint, w - 20.);
            }
            for (i, row) in p.rows.iter().take(p.capacity).enumerate() {
                let y = TOP + ROW * i as f64;
                let button = match &row.source {
                    Origin::Setting(value, _) => value.as_str(),
                    Origin::Bookmark(_) => "Edit",
                    Origin::File(f) if f.state.is_active() => "Cancel",
                    _ => "Remove",
                };
                let value_x = w - if p.kind == Library::Settings { 122. } else { 98. };
                label(canvas, &row.title, 24., y + 24., 15., c.text, value_x - 18.);
                label(canvas, &row.detail, 24., y + 45., 13., c.faint, value_x - 18.);
                label(canvas, button, value_x, y + 34., 14., c.accent, w - 12.);
                canvas.fill(&rect(22., y + 60., w - 22., y + 61.), c.field);
            }
            let foot = TOP + p.capacity as f64 * ROW + 28.;
            let footer = if w > 550. {
                format!("Page {}   ·   {footnote}", 1 + p.offset / p.capacity)
            } else {
                format!("Page {}", 1 + p.offset / p.capacity)
            };
            label(canvas, &footer, 24., foot, 13., c.faint, w - 198.);
            if p.offset > 0 {
                label(canvas, "Previous", w - 185., foot, 14., c.accent, w - 94.);
            }
            if more {
                label(canvas, "Next", w - 83., foot, 14., c.accent, w - 10.);
            }
            canvas.finish_static();
        }
        p.canvas.show(left, room.top.round() as i32);
    }
}
