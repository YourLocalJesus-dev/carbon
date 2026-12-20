use super::{Action, Url};
#[path = "glass.rs"]
mod glass;
pub const SIDE_TOGGLE: usize = 14;
pub const OPEN_EXTERNAL: usize = 15;
use std::cell::OnceCell;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        Controls::{EM_SETCUEBANNER, EM_SETSEL},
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
fn handle(w: &Window) -> HWND {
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
    if let Some(value) = unsafe { glass::message(h, m, w, l) } {
        return value;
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
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let alt = unsafe { GetKeyState(VK_MENU as i32) } < 0;
    let edit = unsafe { GetDlgCtrlID(msg.hwnd) } == ADDRESS as i32;
    let key = msg.wParam as u16;
    let cmd = match key {
        VK_RETURN if edit => GO,
        VK_ESCAPE if edit => CANCEL,
        VK_A if edit && ctrl => ADDRESS,
        VK_L if ctrl => ADDRESS,
        VK_O if ctrl && unsafe { GetKeyState(VK_SHIFT as i32) } < 0 => OPEN_EXTERNAL,
        VK_S if ctrl => SIDE_TOGGLE,
        VK_T if ctrl => NEW,
        VK_W if ctrl => CLOSE,
        VK_D if ctrl => STAR,
        VK_H if ctrl => HISTORY,
        VK_B if ctrl => MARKS,
        VK_TAB if ctrl => NEXT,
        VK_R if ctrl => RELOAD,
        VK_LEFT if alt => BACK,
        VK_RIGHT if alt => FORWARD,
        VK_F5 => RELOAD,
        VK_F6 => HOME,
        VK_F7 => BACK,
        VK_F8 => FORWARD,
        _ => return false,
    };
    if msg.lParam & (1 << 30) == 0 {
        send(cmd)
    }
    true
}

pub struct Bar {
    parent: HWND,
    page: HWND,
    controls: Vec<HWND>,
    width: i32,
    expanded: bool,
    side: i32,
    scale: f64,
    font: HFONT,
}
impl Bar {
    pub fn new(parent: &Window, page: &Window, proxy: EventLoopProxy<Action>) -> Self {
        PROXY.with(|p| {
            let _ = p.set(proxy);
        });
        let mut bar = Self {
            parent: handle(parent),
            page: handle(page),
            controls: vec![0; TAB + 6],
            width: 0,
            expanded: false,
            side: 68,
            scale: 1.,
            font: 0,
        };
        // SAFETY: both windows outlive all calls on Bar. Windows owns and destroys the child controls.
        unsafe {
            assert_ne!(SetWindowSubclass(bar.parent, Some(callback), 1, 0), 0);
            for (id, label) in [
                (BACK, "Back"),
                (FORWARD, "Forward"),
                (RELOAD, "Reload"),
                (HOME, "Home"),
                (GO, "Go"),
                (STAR, "Save"),
                (MARKS, "Bookmarks"),
                (HISTORY, "History"),
                (NEW, "+ New tab"),
                (CLOSE, "Close tab"),
                (NEXT, "Next tab"),
                (ADDRESS, ""),
                (SIDE_TOGGLE, "Sidebar"),
            ]
            .into_iter()
            .chain((TAB..TAB + 6).map(|i| (i, "")))
            {
                let edit = id == ADDRESS;
                let style = WS_CHILD
                    | WS_VISIBLE
                    | if edit {
                        ES_AUTOHSCROLL as u32
                    } else {
                        BS_OWNERDRAW as u32
                    };
                let h = CreateWindowExW(
                    0,
                    wide(if edit { "EDIT" } else { "BUTTON" }).as_ptr(),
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
                if !edit {
                    SetWindowSubclass(h, Some(glass::track), 2, 0);
                }
            }
            SendMessageW(
                bar.controls[ADDRESS],
                EM_SETCUEBANNER,
                1,
                wide("Search DuckDuckGo or enter a website").as_ptr() as isize,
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
                    -(15. * scale).round() as i32,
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
        self.scale = scale;
        let size = parent.inner_size().to_logical::<i32>(self.scale);
        let w = size.width;
        self.width = w;
        self.side = if self.expanded && w >= 800 { 174 } else { 68 };
        let side = self.side;
        glass::layout(scale, side);
        // SAFETY: the parent HWND is valid until Bar drops.
        unsafe {
            InvalidateRect(self.parent, std::ptr::null(), 0);
        }
        for (id, x) in [(BACK, side + 5), (FORWARD, side + 42), (RELOAD, side + 79)] {
            self.place(self.controls[id], x, 54, 34, 33);
        }
        for (i, id) in [SIDE_TOGGLE, HOME, MARKS, HISTORY].into_iter().enumerate() {
            self.place(self.controls[id], 14, 82 + i as i32 * 50, side - 28, 40);
        }
        self.place(self.controls[ADDRESS], side + 156, 60, w - side - 253, 22);
        self.place(self.controls[STAR], w - 94, 55, 32, 31);
        self.place(self.controls[GO], w - 61, 55, 32, 31);
        self.place(self.controls[CLOSE], w - 52, 10, 36, 34);
        self.place(self.controls[NEXT], w - 92, 10, 36, 34);
        let pw = w - side - 16;
        let ph = (size.height - 108).max(1);
        self.place(self.page, side + 6, 99, pw, ph);
        // SAFETY: Windows owns the region on success. Release it ourselves on failure.
        unsafe {
            let px = |n: i32| (n as f64 * scale).round() as i32;
            let region = CreateRoundRectRgn(0, 0, px(pw) + 1, px(ph) + 1, px(28), px(28));
            if region != 0 && SetWindowRgn(self.page, region, 1) == 0 {
                DeleteObject(region);
            }
        }
    }
    pub fn toggle(&mut self, parent: &Window) {
        self.expanded = !self.expanded;
        self.layout(parent);
    }
    fn capacity(&self) -> usize {
        ((self.width - self.side - 154) / 128).clamp(1, 6) as usize
    }
    pub fn update(&self, tabs: &[String], active: usize, saved: bool) {
        let n = self.capacity();
        let start = active.saturating_sub(n - 1);
        let width = ((self.width - self.side - 154) / n.min(tabs.len()) as i32).clamp(98, 224);
        glass::select(TAB + active - start, saved);
        self.place(
            self.controls[NEW],
            self.side + 10 + width * n.min(tabs.len()) as i32,
            10,
            36,
            34,
        );
        // SAFETY: control handles remain live and Windows copies all titles synchronously.
        unsafe {
            for i in 0..6 {
                let h = self.controls[TAB + i];
                if i >= n || i + start >= tabs.len() {
                    ShowWindow(h, SW_HIDE);
                    continue;
                }
                self.place(h, self.side + 6 + i as i32 * width, 9, width - 6, 36);
                let title = tabs[start + i]
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(120)
                    .collect::<String>();
                SetWindowTextW(h, wide(&title).as_ptr());
                InvalidateRect(h, std::ptr::null(), 0);
                ShowWindow(h, SW_SHOWNA);
            }
            SetWindowTextW(
                self.controls[STAR],
                wide(if saved { "Unsave" } else { "Save" }).as_ptr(),
            );
        }
    }
    pub fn index(&self, id: usize, active: usize) -> usize {
        active.saturating_sub(self.capacity() - 1) + id - TAB
    }
    // SAFETY: all methods below use live controls on their owning thread. UTF-16 buffers
    // are terminated and kept alive for the synchronous Win32 calls.
    pub fn text(&self) -> String {
        unsafe {
            let h = self.controls[ADDRESS];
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
                rect.right,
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
            for &h in &self.controls {
                if h != 0 {
                    DestroyWindow(h);
                }
            }
            if self.font != 0 {
                DeleteObject(self.font);
            }
        }
    }
}
