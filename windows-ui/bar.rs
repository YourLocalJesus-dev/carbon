#[path = "chrome.rs"]
mod chrome;
#[path = "dock.rs"]
mod dock;
pub use dock::*;
use windows_sys::Win32::UI::Controls::{
    TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTS_ALWAYSTIP, TTS_NOPREFIX,
    TTTOOLINFOW,
};
pub const SETTINGS: usize = 49;
pub const SIDEBAR: usize = 38;
pub const RESTYLE: usize = 39;
use super::{Action, Url};
pub const REOPEN: usize = 14;
pub const PREVIOUS: usize = 16;
pub const ZOOM_IN: usize = 17;
pub const ZOOM_OUT: usize = 18;
pub const ZOOM_RESET: usize = 19;
pub const MUTE: usize = 32;
pub const LEAVE_FULL: usize = 33;
thread_local! {static IMMERSIVE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
pub const FULLSCREEN: usize = 20;
pub const OPEN_EXTERNAL: usize = 15;
use std::cell::OnceCell;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        Controls::{EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETSEL},
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};
use winit::{
    event_loop::EventLoopProxy,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub const BACK: usize = 1;
pub const FORWARD: usize = 2;
pub const RELOAD: usize = 3;
pub const HOME: usize = 4;
pub const GO: usize = 5;
pub const STAR: usize = 6;
pub const MARKS: usize = 7;
pub const HISTORY: usize = 8;
pub const NEW: usize = 9;
pub const CLOSE: usize = 10;
pub const NEXT: usize = 11;
pub const ADDRESS: usize = 12;
pub const CANCEL: usize = 13;
pub const FIND: usize = 21;
pub const TERM: usize = 22;
pub const MATCH_NEXT: usize = 23;
pub const MATCH_PREV: usize = 24;
pub const END_FIND: usize = 25;
pub const SEARCH: usize = 26;
pub const DOWNLOADS: usize = 27;
pub const PRINT: usize = 28;
pub const SAVE_AS: usize = 29;
pub const GO_NEW: usize = 30;

const LOCATION_LABEL: usize = 36;
const FIND_LABEL: usize = 37;
pub const UNLOAD: usize = 35;
pub const CLEAR_DATA: usize = 34;
thread_local! {static OWNER:std::cell::Cell<HWND>=const{std::cell::Cell::new(0)};}
const ORDER: &[usize] = &[
    TAB,
    TAB + 1,
    TAB + 2,
    TAB + 3,
    TAB + 4,
    TAB + 5,
    SIDEBAR,
    SETTINGS,
    TOOLS,
    DOWNLOADS,
    UNLOAD,
    CLEAR_DATA,
    FIND,
    NEW,
    NEXT,
    CLOSE,
    BACK,
    FORWARD,
    RELOAD,
    HOME,
    ADDRESS,
    GO,
    STAR,
    MARKS,
    HISTORY,
    TERM,
    MATCH_PREV,
    MATCH_NEXT,
    END_FIND,
    ELEMENTS,
    STYLES,
    NETWORK,
    TIMING,
    MEDIA,
    CONSOLE,
    REPORTS,
    TABS,
    ENTRY,
    RUN,
    OUTPUT,
    RESULTS,
    DISMISS,
];

pub const NUMBER: usize = 40;
pub const LAST: usize = 48;
pub const CLOSE_SLOT: usize = 70;
pub const LAST_SLOT: usize = CLOSE_SLOT + 5;
pub const TAB: usize = 100;
thread_local! {static PROXY:OnceCell<EventLoopProxy<Action>>=const{OnceCell::new()};}
fn send(id: usize) {
    PROXY.with(|p| {
        if let Some(p) = p.get() {
            let _ = p.send_event(Action::Command(id));
        }
    });
}
fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}
pub fn handle(w: &Window) -> HWND {
    let RawWindowHandle::Win32(h) = w.window_handle().unwrap().as_raw() else {
        unreachable!()
    };
    h.hwnd.get()
}

// SAFETY: installed only on our winit parent. Queue commands to avoid reentering Servo.
unsafe extern "system" fn callback(
    h: HWND,
    m: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    if m == WM_SETTINGCHANGE || m == WM_SYSCOLORCHANGE {
        send(RESTYLE);
    }
    if m == WM_PAINT {
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            chrome::background(h, dc, ps.rcPaint);
            EndPaint(h, &ps);
        }
        return 0;
    }
    if m == WM_COMMAND && w & 65535 == ENTRY && w >> 16 == EN_CHANGE as usize {
        if unsafe { IsWindowVisible(GetDlgItem(h, RESULTS as i32)) } != 0 {
            send(FILTER);
        }
        return 0;
    }
    if m == WM_COMMAND && w & 65535 == RESULTS && w >> 16 == LBN_DBLCLK as usize {
        send(RUN);
        return 0;
    }
    if m == WM_COMMAND && w & 65535 == TERM && (w >> 16) == EN_CHANGE as usize {
        send(SEARCH);
        return 0;
    }
    if m == WM_COMMAND && w >> 16 == 0 && l != 0 {
        send(w & 65535);
        return 0;
    }
    unsafe { DefSubclassProc(h, m, w, l) }
}

// SAFETY: winit supplies a live MSG for the duration of this hook on the GUI thread.
pub unsafe fn hook(ptr: *const std::ffi::c_void) -> bool {
    let msg = unsafe { &*ptr.cast::<MSG>() };
    if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
        return false;
    }
    let control = unsafe { GetDlgCtrlID(msg.hwnd) } as usize;
    let owner = OWNER.get();
    let toolbar = owner != 0 && unsafe { GetParent(msg.hwnd) } == owner && ORDER.contains(&control);
    if toolbar && unsafe { GetKeyState(VK_CONTROL as i32) >= 0 && GetKeyState(VK_MENU as i32) >= 0 }
    {
        match msg.wParam as u16 {
            VK_TAB => {
                let pos = ORDER.iter().position(|id| *id == control).unwrap();
                unsafe {
                    let back = GetKeyState(VK_SHIFT as i32) < 0;
                    for n in 1..=ORDER.len() {
                        let index = (pos + if back { ORDER.len() - n } else { n }) % ORDER.len();
                        let id = ORDER[index];
                        let child = GetDlgItem(owner, id as i32);
                        if child != 0 && IsWindowVisible(child) != 0 && IsWindowEnabled(child) != 0
                        {
                            SendMessageW(
                                owner,
                                WM_CHANGEUISTATE,
                                (UIS_CLEAR | (UISF_HIDEFOCUS << 16)) as usize,
                                0,
                            );
                            SetFocus(child);
                            if matches!(id, ADDRESS | TERM) {
                                SendMessageW(child, EM_SETSEL, 0, -1);
                            }
                            break;
                        }
                    }
                }
                return true;
            }
            VK_RETURN if !matches!(control, ADDRESS | TERM | ENTRY | OUTPUT | RESULTS) => {
                if msg.lParam & (1 << 30) == 0 {
                    send(control);
                }
                return true;
            }
            VK_ESCAPE if (ELEMENTS..=DISMISS).contains(&control) => {
                send(DISMISS);
                return true;
            }
            VK_F6 | VK_ESCAPE if control != TERM => {
                send(CANCEL);
                return true;
            }
            _ => {}
        }
    }
    if toolbar && matches!(control, ENTRY | OUTPUT | RESULTS) {
        match msg.wParam as u16 {
            VK_ESCAPE => {
                send(DISMISS);
                return true;
            }
            VK_RETURN if control != OUTPUT => {
                if msg.lParam & (1 << 30) == 0 {
                    send(RUN)
                }
                return true;
            }
            VK_UP | VK_DOWN if control == ENTRY => unsafe {
                let list = GetDlgItem(owner, RESULTS as i32);
                if IsWindowVisible(list) != 0 {
                    let at = SendMessageW(list, LB_GETCURSEL, 0, 0);
                    let delta = if msg.wParam as u16 == VK_UP { -1 } else { 1 };
                    SendMessageW(list, LB_SETCURSEL, (at + delta).max(0) as usize, 0);
                    return true;
                }
            },
            VK_A if control != RESULTS && unsafe { GetKeyState(VK_CONTROL as i32) } < 0 => {
                unsafe {
                    SendMessageW(msg.hwnd, EM_SETSEL, 0, -1);
                }
                return true;
            }
            _ => {}
        }
    }
    if toolbar && control == TERM {
        match msg.wParam as u16 {
            VK_RETURN => {
                send(if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 {
                    MATCH_PREV
                } else {
                    MATCH_NEXT
                });
                return true;
            }
            VK_ESCAPE => {
                send(END_FIND);
                return true;
            }
            VK_A if unsafe { GetKeyState(VK_CONTROL as i32) } < 0 => {
                unsafe {
                    SendMessageW(msg.hwnd, EM_SETSEL, 0, -1);
                }
                return true;
            }
            _ => {}
        }
    }
    let edit = toolbar && control == ADDRESS;
    let Some(cmd) = shortcut(msg.wParam as u16, edit) else {
        return false;
    };
    if msg.lParam & (1 << 30) == 0 {
        send(cmd)
    }
    true
}
pub fn shortcut(key: u16, edit: bool) -> Option<usize> {
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let alt = unsafe { GetKeyState(VK_MENU as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    keys(key, edit, ctrl, alt, shift)
}
fn keys(key: u16, edit: bool, ctrl: bool, alt: bool, shift: bool) -> Option<usize> {
    if ctrl && alt {
        return None;
    } // allow AltGr characters in forms
    Some(match key {
        VK_RETURN if edit && alt => GO_NEW,
        VK_F12 if shift => ENGINE_TOOLS,
        VK_F12 => TOOLS,
        VK_I if ctrl && shift => TOOLS,
        VK_J if ctrl && shift => CONSOLE,
        VK_C if ctrl && shift => ELEMENTS,
        VK_A if ctrl && shift => TABS,
        VK_K if ctrl && shift => DUPLICATE,
        VK_PRIOR if ctrl && shift => MOVE_LEFT,
        VK_NEXT if ctrl && shift => MOVE_RIGHT,
        VK_OEM_COMMA if ctrl => SETTINGS,
        VK_D if alt => ADDRESS,
        VK_HOME if alt => HOME,
        VK_F6 => ADDRESS,
        VK_DELETE if ctrl && shift => CLEAR_DATA,
        VK_K | VK_E if ctrl => ADDRESS,
        VK_F if ctrl => FIND,
        VK_F3 => {
            if shift {
                MATCH_PREV
            } else {
                MATCH_NEXT
            }
        }
        VK_G if ctrl => {
            if shift {
                MATCH_PREV
            } else {
                MATCH_NEXT
            }
        }
        VK_J if ctrl => DOWNLOADS,
        VK_P if ctrl => PRINT,
        VK_S if ctrl => SAVE_AS,
        VK_F4 if ctrl => CLOSE,
        VK_NEXT if ctrl => NEXT,
        VK_PRIOR if ctrl => PREVIOUS,
        VK_1..=VK_9 if ctrl => NUMBER + (key - VK_1) as usize,

        VK_T if ctrl && shift => REOPEN,
        VK_TAB if ctrl && shift => PREVIOUS,
        VK_OEM_PLUS | VK_ADD if ctrl => ZOOM_IN,
        VK_OEM_MINUS | VK_SUBTRACT if ctrl => ZOOM_OUT,
        VK_0 if ctrl => ZOOM_RESET,
        VK_F11 => FULLSCREEN,
        VK_ESCAPE if IMMERSIVE.get() => LEAVE_FULL,
        VK_M if ctrl && shift => UNLOAD,
        VK_M if ctrl => MUTE,
        VK_RETURN if edit => GO,
        VK_ESCAPE if edit => CANCEL,
        VK_A if edit && ctrl => ADDRESS,
        VK_L if ctrl && !shift => ADDRESS,
        VK_O if ctrl && shift => OPEN_EXTERNAL,

        VK_T if ctrl => NEW,
        VK_W if ctrl => CLOSE,
        VK_D if ctrl => STAR,
        VK_H if ctrl => HISTORY,
        VK_B if ctrl && shift => SIDEBAR,
        VK_B if ctrl => MARKS,
        VK_TAB if ctrl => NEXT,
        VK_R if ctrl => RELOAD,
        VK_LEFT if alt => BACK,
        VK_RIGHT if alt => FORWARD,
        VK_F5 => RELOAD,

        VK_F7 => BACK,
        VK_F8 => FORWARD,
        _ => return None,
    })
}

pub struct Bar {
    parent: HWND,
    page: HWND,
    controls: Vec<HWND>,
    width: i32,
    pub profile_label: String,
    last_tabs: std::cell::RefCell<Option<(i32, Vec<String>, bool, usize, usize)>>,

    scale: f64,
    font: HFONT,
    icons: HFONT,
    tips: HWND,
    tip_labels: Vec<Vec<u16>>,
    pub dock: Dock,
    pub settings: crate::settings::Settings,
    rail: i32,
    contrast: bool,
    pub finding: bool,
    pub full: bool,
    pub query: String,
}
impl Bar {
    pub fn new(
        parent: &Window,
        page: &Window,
        proxy: EventLoopProxy<Action>,
        profile: &std::path::Path,
    ) -> Self {
        PROXY.with(|p| {
            let _ = p.set(proxy);
        });
        let mut bar = Self {
            parent: handle(parent),
            page: handle(page),
            controls: vec![0; TAB + 6],
            width: 0,
            last_tabs: Default::default(),
            profile_label: std::env::var("CARBON_PROFILE")
                .map(|n| format!(" [{n}]"))
                .unwrap_or_default(),

            scale: 1.,
            font: 0,
            icons: 0,
            tips: 0,
            tip_labels: vec![],
            dock: Dock::default(),
            settings: crate::settings::Settings::load(profile),
            rail: 54,
            contrast: false,
            finding: false,
            full: false,
            query: String::new(),
        };
        // SAFETY: both windows outlive all calls on Bar. Windows owns and destroys the child controls.
        unsafe {
            OWNER.set(bar.parent);
            assert_ne!(SetWindowSubclass(bar.parent, Some(callback), 1, 0), 0);
            bar.tips = CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                std::ptr::null(),
                WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
                0,
                0,
                0,
                0,
                bar.parent,
                0,
                0,
                std::ptr::null(),
            );
            for (id, label) in [
                (SIDEBAR, "Sidebar"),
                (SETTINGS, "Settings"),
                (TOOLS, "DevTools"),
                (UNLOAD, "Free memory"),
                (CLEAR_DATA, "Clear data"),
                (BACK, "Back"),
                (FORWARD, "Forward"),
                (RELOAD, "Reload"),
                (HOME, "Home"),
                (GO, "Go"),
                (STAR, "Save"),
                (MARKS, "Bookmarks"),
                (HISTORY, "History"),
                (NEW, "+ New tab"),
                (CLOSE, "Close"),
                (NEXT, "Next"),
                (LOCATION_LABEL, "Address"),
                (ADDRESS, ""),
                (FIND, "Find"),
                (DOWNLOADS, "Downloads"),
                (FIND_LABEL, "Find"),
                (TERM, ""),
                (MATCH_NEXT, "Next"),
                (MATCH_PREV, "Previous"),
                (END_FIND, "Done"),
                (SEARCH, ""),
            ]
            .into_iter()
            .chain((TAB..TAB + 6).map(|i| (i, "")))
            {
                let edit = id == ADDRESS || id == TERM;
                let style = WS_CHILD
                    | WS_CLIPSIBLINGS
                    | WS_VISIBLE
                    | if edit {
                        ES_AUTOHSCROLL as u32
                    } else {
                        BS_PUSHBUTTON as u32
                    };
                let h = CreateWindowExW(
                    0,
                    wide(if edit {
                        "EDIT"
                    } else if matches!(id, SEARCH | LOCATION_LABEL | FIND_LABEL) {
                        "STATIC"
                    } else {
                        "BUTTON"
                    })
                    .as_ptr(),
                    wide(label).as_ptr(),
                    style,
                    0,
                    0,
                    0,
                    0,
                    bar.parent,
                    id as isize,
                    0,
                    std::ptr::null(),
                );
                assert_ne!(h, 0);
                bar.controls[id] = h;
                assert_ne!(SetWindowSubclass(h, Some(chrome::child), id, 0), 0);
                if !edit
                    && id < TAB
                    && !matches!(id, SEARCH | LOCATION_LABEL | FIND_LABEL)
                    && bar.tips != 0
                {
                    let tip = match id {
                        SETTINGS => "Settings  (Ctrl+,)",
                        TOOLS => "Carbon DevTools  (F12)",
                        SIDEBAR => "Toggle sidebar  (Ctrl+Shift+B)",
                        UNLOAD => "Unload background tabs  (Ctrl+Shift+M)",
                        CLEAR_DATA => "Clear browsing data  (Ctrl+Shift+Delete)",
                        STAR => "Toggle bookmark  (Ctrl+D)",
                        NEW => "New tab  (Ctrl+T)",
                        NEXT => "Next tab (Ctrl+Tab) | Search all tabs (Ctrl+Shift+A)",
                        CLOSE => "Close tab  (Ctrl+W)",
                        _ => label,
                    };
                    let mut info: TTTOOLINFOW = std::mem::zeroed();
                    info.cbSize = std::mem::size_of::<TTTOOLINFOW>() as u32;
                    info.hwnd = bar.parent;
                    info.uId = h as usize;
                    info.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
                    let mut tip = wide(tip);
                    info.lpszText = tip.as_mut_ptr();
                    bar.tip_labels.push(tip);
                    SendMessageW(
                        bar.tips,
                        TTM_ADDTOOLW,
                        0,
                        (&info as *const TTTOOLINFOW) as isize,
                    );
                }
            }
            SendMessageW(
                bar.controls[TERM],
                EM_SETCUEBANNER,
                1,
                wide("Find in page").as_ptr() as isize,
            );
            SendMessageW(bar.controls[TERM], EM_SETLIMITTEXT, 512, 0);
            SendMessageW(
                bar.controls[ADDRESS],
                EM_SETCUEBANNER,
                1,
                wide(&format!(
                    "Search {} or enter a website",
                    bar.settings.options.engine().0
                ))
                .as_ptr() as isize,
            );
        }
        bar.layout(parent);
        bar
    }
    fn place(&self, h: HWND, x: i32, y: i32, w: i32, height: i32) {
        let px = |v: i32| (v as f64 * self.scale).round() as i32;
        // SAFETY: h belongs to this parent and is used on the UI thread.
        unsafe {
            MoveWindow(h, px(x), px(y), px(w), px(height), 1);
        }
    }
    pub fn layout(&mut self, parent: &Window) {
        let scale = parent.scale_factor();
        if self.font == 0 || self.scale != scale {
            // SAFETY: controls share the owned font. Replace every reference before
            // releasing the previous font on a display change.
            unsafe {
                let font = CreateFontW(
                    -(14. * scale).round() as i32,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    wide("Segoe UI").as_ptr(),
                );
                let icons = CreateFontW(
                    -(16. * scale).round() as i32,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    wide("Segoe MDL2 Assets").as_ptr(),
                );
                if icons != 0 {
                    if self.icons != 0 {
                        DeleteObject(self.icons);
                    }
                    self.icons = icons;
                }
                if font != 0 {
                    for &h in &self.controls {
                        if h != 0 {
                            SendMessageW(h, WM_SETFONT, font as usize, 1);
                        }
                    }
                    if self.font != 0 {
                        DeleteObject(self.font);
                    }
                    self.font = font;
                }
            }
        }
        self.last_tabs.take();
        self.scale = scale;
        let size = parent.inner_size().to_logical::<i32>(self.scale);
        let w = size.width;
        self.width = w;
        if self.full {
            self.place(self.page, 0, 0, w.max(1), size.height.max(1));
            return;
        }
        self.contrast = chrome::high_contrast();
        let wide = self.settings.options.wide() || self.contrast;
        let rail = if wide { 166 } else { 54 };
        self.rail = rail;
        let hc = self.contrast;
        chrome::STYLE.set(chrome::Style {
            scale,
            rail,
            icons: self.icons,
            wide,
            contrast: hc,
            palette: self.settings.options.palette(),
            ..chrome::STYLE.get()
        });
        unsafe {
            InvalidateRect(self.parent, std::ptr::null(), 0);
            for &h in &self.controls {
                if h != 0 {
                    InvalidateRect(h, std::ptr::null(), 0);
                }
            }
        }
        let step = ((size.height - 60) / 7).clamp(32, 44);
        for (i, id) in [
            SIDEBAR, MARKS, HISTORY, DOWNLOADS, TOOLS, UNLOAD, CLEAR_DATA, SETTINGS,
        ]
        .into_iter()
        .enumerate()
        {
            let y = match i {
                0 => 5,
                4..=7 => size.height - (8 - i as i32) * step - 4,
                _ => 56 + (i as i32 - 1) * step,
            };
            self.place(self.controls[id], 7, y, rail - 14, step.min(40) - 2);
        }
        let mut x = rail + 7;
        for (id, normal, contrast) in [
            (BACK, 36, 43),
            (FORWARD, 36, 63),
            (RELOAD, 36, 56),
            (HOME, 36, 48),
        ] {
            let width = if hc { contrast } else { normal };
            self.place(self.controls[id], x, 52, width, 32);
            x += width;
        }
        let right = if hc { w - 157 } else { w - 120 };
        let label = if hc { 59 } else { 30 };
        self.place(self.controls[LOCATION_LABEL], x + 8, 55, label, 26);
        self.place(
            self.controls[ADDRESS],
            x + 8 + label,
            56,
            (right - x - label - 12).max(12),
            24,
        );
        self.place(self.controls[GO], right, 54, if hc { 40 } else { 28 }, 28);
        self.place(
            self.controls[STAR],
            if hc { w - 116 } else { w - 86 },
            54,
            if hc { 64 } else { 28 },
            28,
        );
        self.place(self.controls[FIND], w - 49, 51, 46, 34);
        self.place(self.controls[NEXT], w - 96, 6, 90, 32);
        let plus = if hc { 82 } else { 36 };
        self.place(self.controls[NEW], w - 100 - plus, 6, plus, 32);
        for (id, x, width) in [
            (FIND_LABEL, rail + 15, 40),
            (TERM, rail + 57, w - rail - 304),
            (SEARCH, w - 235, 94),
            (MATCH_PREV, w - 140, if hc { 67 } else { 40 }),
            (
                MATCH_NEXT,
                if hc { w - 73 } else { w - 98 },
                if hc { 35 } else { 40 },
            ),
            (
                END_FIND,
                if hc { w - 38 } else { w - 56 },
                if hc { 37 } else { 46 },
            ),
        ] {
            self.place(
                self.controls[id],
                x,
                if id == TERM { 100 } else { 96 },
                width.max(1),
                if id == TERM { 24 } else { 32 },
            );
            unsafe {
                ShowWindow(
                    self.controls[id],
                    if self.finding { SW_SHOWNA } else { SW_HIDE },
                );
            }
        }
        let y = if self.finding { 136 } else { 92 };
        let dock = self.dock_layout(w, size.height, y);
        self.place(
            self.page,
            rail,
            y,
            (w - rail).max(1),
            (size.height - y - dock).max(1),
        );
    }
    pub fn settings_event(&mut self, parent: &Window, url: &Url, title: &str) -> Option<String> {
        let previous = self.settings.options;
        let js = self.settings.receive(url, title)?;
        if previous != self.settings.options {
            self.layout(parent);
            unsafe {
                SendMessageW(
                    self.controls[ADDRESS],
                    EM_SETCUEBANNER,
                    1,
                    wide(&format!(
                        "Search {} or enter a website",
                        self.settings.options.engine().0
                    ))
                    .as_ptr() as isize,
                );
            }
        }
        Some(js)
    }
    pub fn sidebar(&mut self, parent: &Window, toggle: bool) {
        if toggle && self.settings.sidebar().is_err() {
            self.error("Could not save sidebar preference.");
        }
        self.layout(parent);
    }
    pub fn set_full(&mut self, parent: &Window, full: bool) {
        if self.full == full {
            return;
        }
        if full {
            self.close_dock(parent);
        }
        self.full = full;
        IMMERSIVE.set(full);
        if full {
            self.finding = false;
            self.query.clear();
        }
        for &h in &self.controls[..TAB] {
            if h != 0 {
                unsafe {
                    ShowWindow(h, if full { SW_HIDE } else { SW_SHOWNA });
                }
            }
        }
        if full {
            for &h in &self.controls[TAB..] {
                unsafe {
                    ShowWindow(h, SW_HIDE);
                }
            }
        }
        parent.set_fullscreen(full.then_some(winit::window::Fullscreen::Borderless(None)));
        self.layout(parent);
        self.focus();
    }
    pub fn confirm_unload(&self) -> bool {
        unsafe {
            MessageBoxW(self.parent,wide("Free memory by unloading background web pages? Their addresses stay in the tab bar and reload when selected. Unsaved work, page history and playback in unloaded tabs will be lost.").as_ptr(),wide("Carbon — Unload background tabs").as_ptr(), MB_YESNO|MB_DEFBUTTON2|MB_ICONWARNING)==IDYES
        }
    }
    pub fn confirm_clear(&self, sites: bool) -> bool {
        let scope = if sites {
            "Clear history, closed tabs, cookies, site storage, cached files and site settings for this profile? You may be signed out. Open sites can recreate data."
        } else {
            "Clear history and closed tabs for this profile? Site data will remain."
        };
        unsafe {
            MessageBoxW(
                self.parent,
                wide(&format!(
                    "{scope}\n\nOpen tabs, session addresses, downloads and bookmarks will remain."
                ))
                .as_ptr(),
                wide(&format!(
                    "Carbon{} — Clear browsing data",
                    self.profile_label
                ))
                .as_ptr(),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
            ) == IDYES
        }
    }
    pub fn recover(&self, count: usize) -> bool {
        let message = format!(
            "Carbon closed unexpectedly. Restore {count} tabs? Choose No to start with a blank tab."
        );
        unsafe {
            MessageBoxW(
                self.parent,
                wide(&message).as_ptr(),
                wide("Restore Carbon session").as_ptr(),
                MB_YESNO | MB_ICONQUESTION,
            ) == IDYES
        }
    }
    fn strip_width(&self) -> i32 {
        self.width - self.rail - if self.contrast { 194 } else { 148 }
    }
    fn capacity(&self) -> usize {
        (self.strip_width() / 138).clamp(1, 6) as usize
    }
    pub fn navigation(&self, back: bool, forward: bool) {
        unsafe {
            EnableWindow(self.controls[BACK], back as i32);
            EnableWindow(self.controls[FORWARD], forward as i32);
        }
    }
    // Format only the visible tab strip. Frequent title and history events
    // should not re-layout and repaint identical native controls.
    pub fn update(
        &self,
        count: usize,
        active: usize,
        saved: bool,
        title: impl Fn(usize) -> String,
    ) {
        if self.full || count == 0 {
            return;
        }
        let n = self.capacity().min(count);
        let start = active.saturating_sub(n - 1);
        let width = (self.strip_width() / n as i32).clamp(80, 224);
        let active_slot = active - start;
        let labels = (start..start + n)
            .map(|i| {
                let text = title(i)
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(120)
                    .collect::<String>()
                    .replace('&', "&&");
                let text = if count > n {
                    format!("{}  {text}", i + 1)
                } else {
                    text
                };
                if self.contrast && i == active {
                    format!("[{text}]")
                } else {
                    text
                }
            })
            .collect::<Vec<_>>();
        let next = (width, labels, saved, active, count);
        let mut style = chrome::STYLE.get();
        if style.active == TAB + active_slot && self.last_tabs.borrow().as_ref() == Some(&next) {
            return;
        }
        style.active = TAB + active_slot;
        style.saved = saved;
        chrome::STYLE.set(style);
        let left = self.rail + 8;
        unsafe {
            let position = format!("{} / {}", active + 1, count);
            SetWindowTextW(self.controls[NEXT], wide(&position).as_ptr());
            let close = if self.contrast { 49 } else { 26 };
            self.place(
                self.controls[CLOSE],
                left + width * (active_slot as i32 + 1) - close - 9,
                9,
                close,
                26,
            );
            for i in 0..6 {
                let h = self.controls[TAB + i];
                if let Some(label) = next.1.get(i) {
                    let reserve = if self.contrast && i == active_slot {
                        close + 7
                    } else {
                        0
                    };
                    self.place(h, left + i as i32 * width, 5, width - 4 - reserve, 34);
                    SetWindowTextW(h, wide(label).as_ptr());
                    ShowWindow(h, SW_SHOWNA);
                } else {
                    ShowWindow(h, SW_HIDE);
                }
            }
            SetWindowTextW(
                self.controls[STAR],
                wide(if saved { "Unsave" } else { "Save" }).as_ptr(),
            );
        }
        self.last_tabs.replace(Some(next));
    }
    pub fn index(&self, id: usize, active: usize) -> usize {
        active.saturating_sub(self.capacity() - 1) + id - TAB
    }
    // SAFETY: all methods below use live controls on their owning thread. UTF-16 buffers
    // are terminated and kept alive for the synchronous Win32 calls.
    pub fn text(&self) -> String {
        self.input(ADDRESS)
    }
    pub fn show_find(&mut self, parent: &Window, show: bool) {
        if self.finding != show {
            self.finding = show;
            self.query.clear();
            self.status("");
            self.layout(parent);
        }
        if show {
            unsafe {
                SetFocus(self.controls[TERM]);
                SendMessageW(self.controls[TERM], EM_SETSEL, 0, -1);
            }
        }
    }
    #[cfg(test)]
    #[allow(dead_code)]
    pub fn set_find_text(&self, text: &str) {
        unsafe {
            SetWindowTextW(self.controls[TERM], wide(text).as_ptr());
        }
    }
    #[cfg(test)]
    pub fn set_entry(&self, text: &str) {
        unsafe {
            SetWindowTextW(self.controls[ENTRY], wide(text).as_ptr());
        }
    }
    pub fn status(&self, s: &str) {
        unsafe {
            SetWindowTextW(self.controls[SEARCH], wide(s).as_ptr());
        }
    }
    pub fn input(&self, id: usize) -> String {
        unsafe {
            let h = self.controls[id];
            let mut buf = vec![0; GetWindowTextLengthW(h) as usize + 1];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }
    pub fn set(&self, s: &str) {
        unsafe {
            SetWindowTextW(self.controls[ADDRESS], wide(s).as_ptr());
        }
    }
    pub fn editing(&self) -> bool {
        unsafe { GetFocus() == self.controls[ADDRESS] }
    }
    pub fn edit(&self) {
        unsafe {
            SetFocus(self.controls[ADDRESS]);
            SendMessageW(self.controls[ADDRESS], EM_SETSEL, 0, -1);
        }
    }
    pub fn focus(&self) {
        unsafe {
            SetFocus(self.page);
        }
    }
    pub fn open_external(&self, url: &Url) {
        if !super::library::safe(url) {
            return;
        }
        // SAFETY: only a user shortcut reaches this path. Pass the complete
        // HTTP(S) URL directly to the Windows handler without a command shell.
        let result = unsafe {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                self.parent,
                wide("open").as_ptr(),
                wide(url.as_str()).as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if result <= 32 {
            self.error("Windows could not open this link. Check your default browser settings.");
        }
    }
    #[allow(dead_code)] // WebView2 supplies its own downloads UI.
    pub fn information(&self, msg: &str) {
        unsafe {
            MessageBoxW(
                self.parent,
                wide(msg).as_ptr(),
                wide("Carbon").as_ptr(),
                MB_ICONINFORMATION,
            );
        }
    }
    pub fn error(&self, msg: &str) {
        unsafe {
            MessageBoxW(
                self.parent,
                wide(msg).as_ptr(),
                wide("Carbon").as_ptr(),
                MB_ICONWARNING,
            );
        }
    }
    pub fn menu(&self, id: usize, urls: &[Url]) -> i32 {
        unsafe {
            let m = CreatePopupMenu();
            if urls.is_empty() {
                AppendMenuW(m, MF_GRAYED, 0, wide("No saved pages yet").as_ptr());
            }
            if id == HISTORY && !urls.is_empty() {
                AppendMenuW(m, 0, 1, wide("Clear history…").as_ptr());
                AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
            }
            for (i, u) in urls.iter().enumerate() {
                let label = u
                    .as_str()
                    .chars()
                    .take(100)
                    .collect::<String>()
                    .replace('&', "&&");
                AppendMenuW(m, 0, i + 2, wide(&label).as_ptr());
            }
            let mut rect: RECT = std::mem::zeroed();
            GetWindowRect(self.controls[id], &mut rect);
            let choice = TrackPopupMenu(
                m,
                TPM_RETURNCMD | TPM_LEFTALIGN | TPM_NONOTIFY,
                rect.left,
                rect.bottom,
                0,
                self.parent,
                std::ptr::null(),
            );
            DestroyMenu(m);
            if choice == 1
                && MessageBoxW(
                    self.parent,
                    wide("Clear all saved browsing history?").as_ptr(),
                    wide("Carbon").as_ptr(),
                    MB_YESNO | MB_DEFBUTTON2,
                ) != IDYES
            {
                return 0;
            }
            choice
        }
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        // SAFETY: the parent outlives Bar. Destroy each control before its font.
        unsafe {
            if self.tips != 0 {
                DestroyWindow(self.tips);
            }
            for &h in &self.controls {
                if h != 0 {
                    DestroyWindow(h);
                }
            }
            if self.icons != 0 {
                DeleteObject(self.icons);
            }
            if self.font != 0 {
                DeleteObject(self.font);
            }
        }
    }
}

pub fn zoom(value: f64, id: usize) -> f64 {
    match id {
        ZOOM_IN => (value + 0.1).min(3.),
        ZOOM_OUT => (value - 0.1).max(0.3),
        _ => 1.,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn essential_shortcuts() {
        for (key, command) in [
            (VK_A, TABS),
            (VK_I, TOOLS),
            (VK_J, CONSOLE),
            (VK_K, DUPLICATE),
            (VK_NEXT, MOVE_RIGHT),
            (VK_PRIOR, MOVE_LEFT),
        ] {
            assert_eq!(keys(key, false, true, false, true), Some(command));
        }
        assert_eq!(keys(VK_L, false, true, false, true), None);
        assert_eq!(keys(VK_L, false, true, false, false), Some(ADDRESS));
        assert_eq!(keys(VK_B, false, true, false, true), Some(SIDEBAR));
        assert_eq!(keys(VK_B, false, true, false, false), Some(MARKS));
        assert_eq!(keys(VK_M, false, true, false, true), Some(UNLOAD));
        assert_eq!(keys(VK_M, false, true, false, false), Some(MUTE));
        assert_eq!(keys(VK_DELETE, false, true, false, true), Some(CLEAR_DATA));
        assert_eq!(keys(VK_DELETE, true, false, false, true), None);
        assert_eq!(keys(VK_TAB, false, false, false, false), None);
        assert_eq!(keys(VK_9, false, true, false, false), Some(LAST));
        assert_eq!(keys(VK_F3, false, false, false, true), Some(MATCH_PREV));
        assert_eq!(keys(VK_RETURN, true, false, true, false), Some(GO_NEW));
        assert_eq!(keys(VK_RETURN, false, false, false, false), None);
        assert_eq!(keys(VK_E, false, true, true, false), None);
        assert_eq!(keys(VK_J, false, true, false, false), Some(DOWNLOADS));
    }
    #[test]
    fn zoom_limits() {
        assert_eq!(zoom(3., ZOOM_IN), 3.);
        assert_eq!(zoom(0.3, ZOOM_OUT), 0.3);
        assert_eq!(zoom(2., ZOOM_RESET), 1.);
    }
}
