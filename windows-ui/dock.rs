//! A native child panel, created only on first use. No timers or extra web views.
use super::*;
pub const TOOLS: usize = 50;
pub const ELEMENTS: usize = 51;
pub const STYLES: usize = 52;
pub const NETWORK: usize = 53;
pub const TIMING: usize = 54;
pub const MEDIA: usize = 55;
pub const CONSOLE: usize = 56;
pub const REPORTS: usize = 57;
pub const TABS: usize = 58;
pub const ENTRY: usize = 59;
pub const RUN: usize = 60;
pub const OUTPUT: usize = 61;
pub const RESULTS: usize = 62;
pub const DISMISS: usize = 63;
pub const FILTER: usize = 68;
pub const DUPLICATE: usize = 64;
pub const MOVE_LEFT: usize = 65;
pub const MOVE_RIGHT: usize = 66;
pub const ENGINE_TOOLS: usize = 67;

const LABELS: [&str; 8] = [
    "Elements",
    "Styles",
    "Network",
    "Timing",
    "Media",
    "Console",
    "Reports ▾",
    "Tabs",
];

#[derive(Default)]
pub struct Dock {
    pub mode: usize,
    last: usize,
    ticket: u64,
    indices: Vec<usize>,
    report: usize,
}
pub enum Request {
    Done,
    Select(usize),
    Inspect(u64, String),
}
impl Bar {
    fn pick_report(&self) -> Option<usize> {
        // TrackPopupMenu owns neither the root nor its submenus.
        unsafe {
            let menu = CreatePopupMenu();
            const ENGINE: usize = 0x7000;
            AppendMenuW(
                menu,
                MF_STRING,
                ENGINE,
                wide("Engine tools\tShift+F12").as_ptr(),
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            let mut group = "";
            let mut sub = 0;
            for (i, item) in carbon_core::reports::ALL.iter().enumerate() {
                if item.group != group {
                    group = item.group;
                    sub = CreatePopupMenu();
                    AppendMenuW(menu, MF_POPUP, sub as usize, wide(group).as_ptr());
                }
                let flags = if self.dock.mode == REPORTS && self.dock.report == i {
                    MF_CHECKED
                } else {
                    MF_STRING
                };
                AppendMenuW(sub, flags, i + 1, wide(item.name).as_ptr());
            }
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(self.controls[REPORTS], &mut r);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY,
                r.left,
                r.bottom,
                0,
                self.parent,
                std::ptr::null_mut(),
            );
            DestroyMenu(menu);
            if cmd as usize == ENGINE {
                send(ENGINE_TOOLS);
                return None;
            }
            (cmd as usize).checked_sub(1)
        }
    }
    fn create_dock(&mut self) {
        if self.controls[ENTRY] != 0 {
            return;
        }
        unsafe {
            for id in ELEMENTS..=DISMISS {
                let (class, label, style) = match id {
                    ENTRY => ("EDIT", "", WS_BORDER | ES_AUTOHSCROLL as u32),
                    OUTPUT => (
                        "EDIT",
                        "",
                        WS_VSCROLL
                            | ES_MULTILINE as u32
                            | ES_READONLY as u32
                            | ES_AUTOVSCROLL as u32,
                    ),
                    RESULTS => (
                        "LISTBOX",
                        "",
                        WS_VSCROLL | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32,
                    ),
                    RUN => ("BUTTON", "Run", 0),
                    DISMISS => ("BUTTON", "Close", 0),
                    _ => ("BUTTON", LABELS[id - ELEMENTS], 0),
                };
                let h = CreateWindowExW(
                    0,
                    wide(class).as_ptr(),
                    wide(label).as_ptr(),
                    WS_CHILD | WS_CLIPSIBLINGS | style,
                    0,
                    0,
                    0,
                    0,
                    self.parent,
                    id as isize,
                    0,
                    std::ptr::null(),
                );
                assert_ne!(h, 0);
                self.controls[id] = h;
                SendMessageW(h, WM_SETFONT, self.font as usize, 0);
                if class == "BUTTON" {
                    SetWindowSubclass(h, Some(chrome::child), id, 0);
                }
            }
            SendMessageW(self.controls[ENTRY], EM_SETLIMITTEXT, 1024, 0);
        }
    }
    pub(super) fn dock_layout(&self, w: i32, h: i32, top: i32) -> i32 {
        if self.controls[ENTRY] == 0 {
            return 0;
        }
        let mode = self.dock.mode;
        let open = mode != 0 && !self.full;
        let height = if open {
            (h * 2 / 5).clamp(130, 390).min((h - top - 46).max(0))
        } else {
            0
        };
        let x = self.rail + 6;
        let width = (w - x - 6).max(80);
        let y = h - height;
        let columns = if width < 755 { 5 } else { 9 };
        let step = width / columns;
        let header = if columns == 5 { 64 } else { 34 };
        for id in ELEMENTS..=DISMISS {
            let visible = open
                && match id {
                    OUTPUT => mode != TABS,
                    RESULTS => mode == TABS,
                    _ => true,
                };
            let control = self.controls[id];
            if visible {
                match id {
                    ENTRY => self.place(control, x + 3, y + header + 1, width - 84, 26),
                    RUN => self.place(control, x + width - 77, y + header - 1, 74, 30),
                    OUTPUT | RESULTS => self.place(
                        control,
                        x + 3,
                        y + header + 32,
                        width - 6,
                        (height - header - 37).max(1),
                    ),
                    _ => {
                        let i = if id == DISMISS { 8 } else { id - ELEMENTS } as i32;
                        self.place(
                            control,
                            x + step * (i % columns),
                            y + 2 + 30 * (i / columns),
                            step - 1,
                            29,
                        );
                        unsafe {
                            EnableWindow(control, (id != mode || id == REPORTS) as i32);
                        }
                    }
                }
            }
            unsafe {
                ShowWindow(control, if visible { SW_SHOWNA } else { SW_HIDE });
            }
        }
        height
    }
    pub fn invalidate_report(&mut self) {
        if self.dock.mode == 0 || self.dock.mode == TABS {
            return;
        }
        self.dock.ticket += 1;
        unsafe {
            SetWindowTextW(self.controls[ENTRY], wide("").as_ptr());
            SetWindowTextW(
                self.controls[OUTPUT],
                wide("Page changed. Press Run to inspect this page.").as_ptr(),
            );
        }
    }
    pub fn report(&self, ticket: u64, text: &str) {
        if ticket != self.dock.ticket || self.dock.mode == 0 {
            return;
        }
        let raw = text.trim_matches('"');
        let bytes = format!("v={raw}");
        let decoded = url::form_urlencoded::parse(bytes.as_bytes())
            .next()
            .map(|(_, s)| s.into_owned())
            .unwrap_or_default();
        let result = if decoded.is_empty() || text == "null" {
            "Page unavailable. Try again after loading."
        } else {
            &decoded
        };
        unsafe {
            SetWindowTextW(
                self.controls[OUTPUT],
                wide(&result.replace('\n', "\r\n")).as_ptr(),
            );
        }
    }
    pub fn close_dock(&mut self, parent: &Window) {
        if self.dock.mode == 0 {
            return;
        }
        self.dock.mode = 0;
        self.dock.ticket += 1;
        self.dock.indices.clear();
        unsafe {
            SendMessageW(self.controls[RESULTS], LB_RESETCONTENT, 0, 0);
            for id in [ENTRY, OUTPUT] {
                SetWindowTextW(self.controls[id], wide("").as_ptr());
            }
        }
        self.layout(parent);
        self.focus();
    }
    pub fn tools(
        &mut self,
        parent: &Window,
        cmd: usize,
        count: usize,
        label: impl Fn(usize) -> String,
    ) -> Request {
        let old = self.dock.mode;
        if cmd == DISMISS || (cmd == TOOLS && old != 0) {
            self.close_dock(parent);
            return Request::Done;
        }
        if cmd == FILTER && old != TABS || cmd == RUN && old == 0 {
            return Request::Done;
        }
        if cmd == RUN && old == TABS {
            let choice = unsafe { SendMessageW(self.controls[RESULTS], LB_GETCURSEL, 0, 0) };
            if let Some(&i) = self.dock.indices.get(choice as usize) {
                self.close_dock(parent);
                return Request::Select(i);
            }
            return Request::Done;
        }
        let mode = match cmd {
            TOOLS => self.dock.last.max(ELEMENTS),
            FILTER | RUN => old,
            _ => cmd,
        };
        if cmd == REPORTS {
            let Some(index) = self.pick_report() else {
                return Request::Done;
            };
            self.dock.report = index;
        }
        if mode != old || cmd == REPORTS {
            self.create_dock();
            self.dock.mode = mode;
            if mode != TABS {
                self.dock.last = mode;
            }
            let report_hint = format!(
                "Filter {} results",
                carbon_core::reports::ALL[self.dock.report].name
            );
            let cue = match mode {
                REPORTS => report_hint.as_str(),
                ELEMENTS | STYLES => "CSS selector (default body)",
                NETWORK => "Filter resource names",
                CONSOLE => "JavaScript in this page • never run code you don’t understand",
                TABS => "Search titles or addresses • arrows to choose, Enter to open",
                _ => "Press Run to refresh this snapshot",
            };
            unsafe {
                let field = self.controls[ENTRY];
                if !(matches!(old, ELEMENTS | STYLES) && matches!(mode, ELEMENTS | STYLES)) {
                    SetWindowTextW(field, wide("").as_ptr());
                }
                SendMessageW(field, EM_SETCUEBANNER, 1, wide(cue).as_ptr() as isize);
                SetWindowTextW(
                    self.controls[RUN],
                    wide(if mode == TABS { "Open" } else { "Run" }).as_ptr(),
                );
                EnableWindow(field, (!matches!(mode, TIMING | MEDIA)) as i32);
            }
            self.layout(parent);
        }
        if cmd != FILTER {
            unsafe {
                SetFocus(
                    self.controls[if matches!(mode, TIMING | MEDIA) {
                        RUN
                    } else {
                        ENTRY
                    }],
                );
            }
        }
        let query = self.input(ENTRY);
        if mode == TABS {
            let filter = query.to_lowercase();
            self.dock.indices.clear();
            unsafe {
                let list = self.controls[RESULTS];
                SendMessageW(list, WM_SETREDRAW, 0, 0);
                SendMessageW(list, LB_RESETCONTENT, 0, 0);
                for i in 0..count {
                    let name = label(i);
                    if name.to_lowercase().contains(&filter) {
                        let item = format!(
                            "  {}    {}",
                            i + 1,
                            name.chars()
                                .filter(|c| !c.is_control())
                                .take(180)
                                .collect::<String>()
                        );
                        if SendMessageW(list, LB_ADDSTRING, 0, wide(&item).as_ptr() as isize) >= 0 {
                            self.dock.indices.push(i);
                        }
                    }
                }
                SendMessageW(list, LB_SETCURSEL, 0, 0);
                SendMessageW(list, WM_SETREDRAW, 1, 0);
                InvalidateRect(list, std::ptr::null(), 1);
            }
            return Request::Done;
        }
        self.dock.ticket += 1;
        if mode == CONSOLE && (cmd != RUN || query.trim().is_empty()) {
            unsafe {
                SetWindowTextW(self.controls[OUTPUT],wide("Carbon Console\r\nEnter a JavaScript expression for the current page. Only run code you understand.").as_ptr());
            }
            return Request::Done;
        }
        unsafe {
            SetWindowTextW(self.controls[OUTPUT], wide("Reading page…").as_ptr());
        }
        if mode == REPORTS {
            return Request::Inspect(
                self.dock.ticket,
                carbon_core::reports::ALL[self.dock.report].script(&query),
            );
        }
        let escaped = url::form_urlencoded::byte_serialize(query.as_bytes())
            .collect::<String>()
            .replace('+', "%20");
        Request::Inspect(
            self.dock.ticket,
            format!(
                "{}('{}',decodeURIComponent('{}'))",
                carbon_core::INSPECT_JS,
                LABELS[mode - ELEMENTS],
                escaped
            ),
        )
    }
}
