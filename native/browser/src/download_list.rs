//! The list of downloads under their button.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use carbon::downloads::{Item, State, size};
use servo::{DevicePoint, WindowRenderingContext};
use vello_cpu::kurbo::Rect;
use winit::window::Theme;

use crate::canvas::Canvas;
use crate::overlay::Room;
use crate::strip::{self, CROSS, draw_lines, rounded, scaled};
use crate::text::Fonts;

const WIDTH: f64 = 340.0;
const ROW: f64 = 54.0;
const FOOT: f64 = 34.0;
const PADDING: f64 = 6.0;
const STOP: f64 = 24.0;
const ANSWER: (f64, f64) = (58.0, 28.0);
const ANSWER_DELAY: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, PartialEq)]
enum Target {
    /// Its place in the list.
    Item(usize),
    Stop(usize),
    Save(usize),
    Refuse(usize),
    Clear,
}

/// What a click asks for.
pub enum Wish {
    Nothing,
    Show(PathBuf),
    Stop(u64),
    Save(u64),
    Clear,
}

pub struct DownloadList {
    canvas: Canvas,
    /// The latest first.
    items: Vec<Item>,
    /// On the window, in pixels of the screen.
    place: Rect,
    scale: f64,
    hovered: Option<Target>,
    is_drawn: bool,
    opened_at: Instant,
}

impl DownloadList {
    pub fn new(window: Rc<WindowRenderingContext>) -> Self {
        Self {
            canvas: Canvas::new(window),
            items: Vec::new(),
            place: Rect::ZERO,
            scale: 1.0,
            hovered: None,
            is_drawn: false,
            opened_at: Instant::now(),
        }
    }

    /// Takes the downloads as they are now. `right` is where the button ends, in pixels of the
    /// screen.
    pub fn update(&mut self, items: Vec<Item>, right: f64, room: Room) {
        let most = (room.height - room.top) / room.scale - FOOT - 2.0 * PADDING;
        let most = (most / ROW).clamp(1.0, 8.0) as usize;
        self.items = items.into_iter().rev().take(most).collect();
        self.scale = room.scale;
        let height = self.items.len().max(1) as f64 * ROW + FOOT + 2.0 * PADDING;
        let left = (right - WIDTH * room.scale).max(0.0).round();
        self.place = Rect::new(
            left,
            room.top,
            left + (WIDTH * room.scale).round(),
            room.top + (height * room.scale).round(),
        );
        self.is_drawn = false;
    }

    /// On the window, in pixels of the screen.
    pub fn area(&self) -> Rect {
        self.place
    }

    pub fn contains(&self, point: DevicePoint) -> bool {
        self.place
            .contains((f64::from(point.x), f64::from(point.y)))
    }

    fn at(&self, point: DevicePoint) -> Option<Target> {
        if !self.contains(point) {
            return None;
        }
        let x = (f64::from(point.x) - self.place.x0) / self.scale;
        let y = (f64::from(point.y) - self.place.y0) / self.scale;
        for (index, item) in self.items.iter().enumerate() {
            let row = row(index);
            if !row.contains((x, y)) {
                continue;
            }
            return match item.state {
                State::Asking if answer_button(row, 1).contains((x, y)) => {
                    Some(Target::Save(index))
                }
                State::Asking if answer_button(row, 0).contains((x, y)) => {
                    Some(Target::Refuse(index))
                }
                State::Running if stop_button(row).contains((x, y)) => Some(Target::Stop(index)),
                State::Done => Some(Target::Item(index)),
                _ => None,
            };
        }
        let is_on_foot = y > self.place.height() / self.scale - FOOT - PADDING;
        (is_on_foot && self.can_clear()).then_some(Target::Clear)
    }

    fn can_clear(&self) -> bool {
        self.items.iter().any(|item| !item.state.is_active())
    }

    /// Returns whether it looks different now.
    pub fn mouse_moved(&mut self, point: DevicePoint) -> bool {
        let hovered = self.at(point);
        let is_changed = hovered != self.hovered;
        self.hovered = hovered;
        self.is_drawn &= !is_changed;
        is_changed
    }

    pub fn click(&self, point: DevicePoint) -> Wish {
        match self.at(point) {
            Some(Target::Item(index)) => Wish::Show(self.items[index].path.clone()),
            Some(Target::Stop(index)) => Wish::Stop(self.items[index].id),
            Some(Target::Save(index)) if self.opened_at.elapsed() >= ANSWER_DELAY => {
                Wish::Save(self.items[index].id)
            }
            Some(Target::Save(_)) => Wish::Nothing,
            Some(Target::Refuse(index)) => Wish::Stop(self.items[index].id),
            Some(Target::Clear) => Wish::Clear,
            None => Wish::Nothing,
        }
    }

    pub fn draw(&mut self, fonts: &mut Fonts, theme: Theme) {
        if !self.is_drawn {
            self.is_drawn = true;
            self.draw_picture(fonts, theme);
        }
        self.canvas
            .show(self.place.x0 as i32, self.place.y0.round() as i32);
    }

    fn draw_picture(&mut self, fonts: &mut Fonts, theme: Theme) {
        let colors = strip::colors(theme);
        let scale = self.scale;
        let can_clear = self.can_clear();
        let canvas = &mut self.canvas;
        let (width, height) = (self.place.width() / scale, self.place.height() / scale);
        canvas.begin(self.place.width() as u32, self.place.height() as u32);
        let whole = scaled(Rect::new(0.0, 0.0, width, height), scale);
        canvas.fill(&whole, colors.faint);
        canvas.fill(&whole.inset(-scale.round().max(1.0)), colors.front);
        let (large, small) = (
            (strip::TEXT_SIZE * scale) as f32,
            ((strip::TEXT_SIZE - 1.5) * scale) as f32,
        );

        for (index, item) in self.items.iter().enumerate() {
            let row = row(index);
            if self.hovered == Some(Target::Item(index)) {
                canvas.fill(&rounded(row, 6.0, scale), colors.hover);
            }
            let is_running = item.state == State::Running;
            let is_asking = item.state == State::Asking;
            let left = row.x0 + 10.0;
            let right = if is_running {
                stop_button(row).x0 - 6.0
            } else if is_asking {
                answer_button(row, 1).x0 - 8.0
            } else {
                row.x1 - 10.0
            };
            let mut text = |text: &str, size, y: f64, color| {
                let line = fonts.line(text, size);
                canvas.clip(scaled(Rect::new(left, row.y0, right, row.y1), scale));
                canvas.text(&line, size, (left * scale, (row.y0 + y) * scale), color);
                canvas.unclip();
            };
            let color = match item.state {
                State::Asking | State::Running | State::Done => colors.text,
                _ => colors.faint,
            };
            text(&item.name, large, 21.0, color);
            let status = status(item, self.hovered == Some(Target::Item(index)));
            text(&status, small, 38.0, colors.faint);
            if is_asking {
                for (place, label, target) in [
                    (1, "Save", Target::Save(index)),
                    (0, "Cancel", Target::Refuse(index)),
                ] {
                    let area = answer_button(row, place);
                    let is_hovered = self.hovered == Some(target);
                    let back = if is_hovered { colors.hover } else { colors.field };
                    canvas.fill(&rounded(area, 6.0, scale), back);
                    let line = fonts.line(label, small);
                    let x = area.center().x * scale - f64::from(line.width) / 2.0;
                    let color = if place == 1 { colors.accent } else { colors.text };
                    canvas.text(&line, small, (x, (area.center().y + 4.0) * scale), color);
                }
            }
            if !is_running {
                continue;
            }
            let line = Rect::new(left, row.y1 - 8.0, right, row.y1 - 5.0);
            canvas.fill(&rounded(line, 1.5, scale), colors.field);
            if let Some(length) = item.length.filter(|length| *length > 0) {
                let part = (item.received as f64 / length as f64).clamp(0.0, 1.0);
                let done = Rect::new(line.x0, line.y0, line.x0 + line.width() * part, line.y1);
                canvas.fill(&rounded(done, 1.5, scale), colors.accent);
            }
            let stop = stop_button(row);
            if self.hovered == Some(Target::Stop(index)) {
                canvas.fill(&rounded(stop, 5.0, scale), colors.hover);
            }
            draw_lines(canvas, stop.center(), CROSS, scale, colors.text);
        }

        let mut center = |text: &str, y: f64, color| {
            let line = fonts.line(text, small);
            let x = (self.place.width() - f64::from(line.width)) / 2.0;
            canvas.text(&line, small, (x, y * scale), color);
        };
        if self.items.is_empty() {
            center("No downloads", PADDING + ROW / 2.0 + 4.0, colors.faint);
        }
        if can_clear {
            let color = if self.hovered == Some(Target::Clear) {
                colors.accent
            } else {
                colors.text
            };
            center("Clear list", height - PADDING - FOOT / 2.0 + 4.0, color);
        }
        self.canvas.finish();
    }
}

fn row(index: usize) -> Rect {
    let top = PADDING + index as f64 * ROW;
    Rect::new(PADDING, top, WIDTH - PADDING, top + ROW)
}

fn stop_button(row: Rect) -> Rect {
    Rect::from_center_size((row.x1 - 8.0 - STOP / 2.0, row.center().y), (STOP, STOP))
}

fn answer_button(row: Rect, place: usize) -> Rect {
    let right = row.x1 - 8.0 - place as f64 * (ANSWER.0 + 6.0);
    let center = (right - ANSWER.0 / 2.0, row.center().y);
    Rect::from_center_size(center, ANSWER)
}

fn status(item: &Item, is_hovered: bool) -> String {
    match (&item.state, item.length) {
        (State::Asking, Some(length)) => format!("{} from {}", size(length), item.site()),
        (State::Asking, None) => format!("From {}", item.site()),
        (State::Running, Some(length)) => {
            format!("{} of {}", size(item.received), size(length))
        }
        (State::Running, None) => size(item.received),
        (State::Done, _) if is_hovered => "Show in folder".into(),
        (State::Done, _) => size(item.received),
        (State::Stopped, _) => "Stopped".into(),
        (State::Failed(error), _) => format!("Failed: {error}"),
    }
}
