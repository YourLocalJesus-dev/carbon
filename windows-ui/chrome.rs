//! Paint native Win32 controls without replacing their accessibility or input handlers.
use super::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;

#[derive(Clone, Copy, Default)]
pub(super) struct Style {
    pub scale: f64,
    pub palette: usize,
    pub rail: i32,
    pub icons: HFONT,
    pub active: usize,
    pub contrast: bool,
    pub saved: bool,
    pub wide: bool,
}
thread_local! {
    pub(super) static STYLE:std::cell::Cell<Style>=std::cell::Cell::new(Style::default());
    static HOT:std::cell::Cell<HWND>=const{std::cell::Cell::new(0)};
}

pub(super) fn high_contrast() -> bool {
    #[repr(C)]
    struct Contrast {
        size: u32,
        flags: u32,
        scheme: *mut u16,
    }
    let mut info = Contrast {
        size: std::mem::size_of::<Contrast>() as u32,
        flags: 0,
        scheme: std::ptr::null_mut(),
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.size,
            (&mut info as *mut Contrast).cast(),
            0,
        ) != 0
            && info.flags & 1 != 0
    }
}

const fn rgb(hex: u32) -> u32 {
    hex.swap_bytes() >> 8
}
// Frame, strip, accent and hover, shared with the Settings previews.
fn palette(index: usize) -> [u32; 4] {
    match index {
        1 => [0xf4f1fc, 0xe5def7, 0x6042b0, 0xded5f5],
        2 => [0xfff5ee, 0xf6e1d3, 0xa34422, 0xf7d6bd],
        3 => [0xf1f5fd, 0xdce7fa, 0x2d539e, 0xcbdcf5],
        _ => [0xf7f9fa, 0xe5edee, 0x10665e, 0xd4e3e3],
    }
    .map(rgb)
}

const WHITE: u32 = rgb(0xffffff);

const TEXT: u32 = rgb(0x20333f);
const EDGE: u32 = rgb(0xd8e2e5);

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}
fn box_fill(dc: HDC, r: RECT, color: u32) {
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
    }
}
fn rounded(dc: HDC, r: RECT, d: i32, fill: u32, stroke: u32) {
    unsafe {
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(DC_PEN));
        SetDCBrushColor(dc, fill);
        SetDCPenColor(dc, stroke);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, d, d);
    }
}
fn text(dc: HDC, font: HFONT, mut r: RECT, s: &str, color: u32, center: bool) {
    unsafe {
        SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            wide(s).as_ptr(),
            -1,
            &mut r,
            DT_SINGLELINE
                | DT_VCENTER
                | DT_NOPREFIX
                | DT_END_ELLIPSIS
                | if center { DT_CENTER } else { DT_LEFT },
        );
    }
}

pub(super) fn background(h: HWND, dc: HDC, clip: RECT) {
    let theme = STYLE.get();
    let [bar, strip, accent, _] = palette(theme.palette);
    unsafe {
        if theme.contrast || theme.scale == 0. {
            FillRect(dc, &clip, GetSysColorBrush(COLOR_BTNFACE));
            return;
        }
        let k = |v: i32| (v as f64 * theme.scale).round() as i32;
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let rail = k(theme.rail);
        let find = IsWindowVisible(GetDlgItem(h, TERM as i32)) != 0;
        box_fill(dc, clip, bar);
        box_fill(dc, rect(0, 0, r.right, k(44)), strip);
        box_fill(dc, rect(0, 0, rail, r.bottom), strip);
        box_fill(dc, rect(rail - 1, 0, rail, r.bottom), EDGE);
        box_fill(dc, rect(k(10), k(47), rail - k(10), k(47) + 1), EDGE);
        let y = k(if find { 136 } else { 92 });
        box_fill(dc, rect(rail, y - 1, r.right, y), EDGE);
        let focused = GetFocus() == GetDlgItem(h, ADDRESS as i32);
        rounded(
            dc,
            rect(rail + k(155), k(50), r.right - k(50), k(86)),
            k(24),
            WHITE,
            if focused { accent } else { EDGE },
        );
        if find {
            rounded(
                dc,
                rect(rail + k(10), k(94), r.right - k(239), k(130)),
                k(20),
                WHITE,
                EDGE,
            );
        }
    }
}

fn glyph(id: usize, saved: bool) -> char {
    // Segoe MDL2 Assets ships with Windows 10 and 11.
    let code = match id {
        BACK => 0xe72b,
        FORWARD | GO => 0xe72a,
        RELOAD => 0xe72c,
        HOME => 0xe80f,
        STAR if saved => 0xe735,
        STAR => 0xe734,
        MARKS => 0xe8a4,
        HISTORY => 0xe81c,
        NEW => 0xe710,
        CLOSE | END_FIND => 0xe711,
        NEXT => 0xe76c,
        FIND | FIND_LABEL => 0xe721,
        LOCATION_LABEL => 0xe774,
        DOWNLOADS => 0xe896,
        MATCH_NEXT => 0xe70d,
        MATCH_PREV => 0xe70e,
        UNLOAD => 0xe945,
        CLEAR_DATA => 0xe74d,
        TOOLS => 0xe943,
        SETTINGS => 0xe713,
        SIDEBAR => 0xe700,
        _ => 0xe8a5,
    };
    char::from_u32(code).unwrap()
}

fn paint_control(h: HWND, dc: HDC, id: usize) {
    let t = STYLE.get();
    let [bar, strip, accent, hover] = palette(t.palette);
    let k = |v: i32| (v as f64 * t.scale).round() as i32;
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let width = r.right;
        let height = r.bottom;
        let tab = id >= TAB;
        let active = tab && id == t.active;
        let hot = HOT.get() == h;
        let down = SendMessageW(h, BM_GETSTATE, 0, 0) & BST_PUSHED as isize != 0;
        let enabled = IsWindowEnabled(h) != 0;
        let tool = (ELEMENTS..=DISMISS).contains(&id);
        let rail = matches!(
            id,
            SIDEBAR | TOOLS | SETTINGS | DOWNLOADS | MARKS | HISTORY | UNLOAD | CLEAR_DATA
        );
        let on_white = matches!(id, GO | STAR | LOCATION_LABEL | FIND_LABEL | CLOSE);
        let bg = if on_white {
            WHITE
        } else if rail || tab || matches!(id, NEW | NEXT) {
            strip
        } else {
            bar
        };
        let color = if tool && !enabled {
            accent
        } else if !enabled {
            rgb(0xa6b4ba)
        } else if (id == STAR && t.saved) || id == GO || id == SIDEBAR {
            accent
        } else {
            TEXT
        };
        let font = SendMessageW(h, WM_GETFONT, 0, 0);
        box_fill(dc, r, bg);
        if tool && !enabled {
            box_fill(dc, rect(k(5), height - k(2), width - k(5), height), accent);
        } else if active {
            rounded(dc, r, k(17), WHITE, EDGE);
            rounded(
                dc,
                rect(k(9), k(10), k(12), height - k(10)),
                k(3),
                accent,
                accent,
            );
        } else if enabled && (hot || down) && id != SEARCH {
            let c = if down { strip } else { hover };
            rounded(dc, r, k(14), c, c);
        }
        if tool || tab || matches!(id, SEARCH | NEXT) || (rail && t.wide) {
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), 256);
            let label = String::from_utf16_lossy(&buf[..n as usize]).replace("&&", "&");
            if tab {
                if !active && !hot {
                    box_fill(
                        dc,
                        rect(width - k(1), k(10), width, height - k(10)),
                        rgb(0xbccacc),
                    );
                }
                text(
                    dc,
                    font,
                    rect(
                        k(if active { 20 } else { 12 }),
                        0,
                        width - k(if active { 34 } else { 10 }),
                        height,
                    ),
                    &label,
                    color,
                    false,
                );
            } else if tool || matches!(id, SEARCH | NEXT) {
                text(dc, font, r, &label, color, true);
            } else {
                text(
                    dc,
                    t.icons,
                    rect(0, 0, k(38), height),
                    &glyph(id, t.saved).to_string(),
                    color,
                    true,
                );
                text(
                    dc,
                    font,
                    rect(k(44), 0, width - k(3), height),
                    &label,
                    color,
                    false,
                );
            }
        } else {
            text(dc, t.icons, r, &glyph(id, t.saved).to_string(), color, true);
        }
        if GetFocus() == h {
            let outline = rect(1, 1, width - 1, height - 1);
            DrawFocusRect(dc, &outline);
        }
    }
}

// Use the native menu so keyboard navigation and high contrast are automatic.
fn tab_menu(h: HWND, id: usize) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu == 0 {
            return;
        }
        for (action, name) in [
            (NEW, "New tab\tCtrl+T"),
            (DUPLICATE, "Duplicate tab\tCtrl+Shift+K"),
            (RELOAD, "Reload\tF5"),
            (MUTE, "Toggle sound\tCtrl+M"),
            (0, ""),
            (MOVE_LEFT, "Move left"),
            (MOVE_RIGHT, "Move right"),
            (TABS, "Search tabs\tCtrl+Shift+A"),
            (0, ""),
            (REOPEN, "Reopen closed tab"),
            (CLOSE, "Close tab\tCtrl+W"),
        ] {
            AppendMenuW(
                menu,
                if action == 0 { MF_SEPARATOR } else { MF_STRING },
                action,
                wide(name).as_ptr(),
            );
        }
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut rect);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            rect.left,
            rect.bottom,
            0,
            GetParent(h),
            std::ptr::null(),
        ) as usize;
        DestroyMenu(menu);
        match cmd {
            0 => {}
            CLOSE => send(CLOSE_SLOT + id - TAB),
            NEW | TABS | REOPEN => send(cmd),
            _ => {
                send(id);
                send(cmd);
            }
        }
    }
}
// SAFETY: one GUI thread owns each native child and its paint DC.
pub(super) unsafe extern "system" fn child(
    h: HWND,
    m: u32,
    w: usize,
    l: isize,
    id: usize,
    _: usize,
) -> isize {
    unsafe {
        if (TAB..TAB + 6).contains(&id) {
            if m == WM_MBUTTONUP {
                send(CLOSE_SLOT + id - TAB);
                return 0;
            }
            if m == WM_CONTEXTMENU {
                tab_menu(h, id);
                return 0;
            }
        }
        if STYLE.get().contrast || matches!(id, ADDRESS | TERM) {
            let result = DefSubclassProc(h, m, w, l);
            if m == WM_SETFOCUS || m == WM_KILLFOCUS {
                InvalidateRect(GetParent(h), std::ptr::null(), 0);
            }
            return result;
        }
        match m {
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(h, &mut ps);
                // Present the complete button at once, including selection and text.
                let mut area: RECT = std::mem::zeroed();
                GetClientRect(h, &mut area);
                let mem = CreateCompatibleDC(dc);
                let bitmap = CreateCompatibleBitmap(dc, area.right, area.bottom);
                if mem != 0 && bitmap != 0 {
                    let old = SelectObject(mem, bitmap);
                    paint_control(h, mem, id);
                    BitBlt(dc, 0, 0, area.right, area.bottom, mem, 0, 0, SRCCOPY);
                    SelectObject(mem, old);
                } else {
                    let saved = SaveDC(dc);
                    paint_control(h, dc, id);
                    RestoreDC(dc, saved);
                }
                if bitmap != 0 {
                    DeleteObject(bitmap);
                }
                if mem != 0 {
                    DeleteDC(mem);
                }
                EndPaint(h, &ps);
                return 0;
            }
            WM_MOUSEMOVE if HOT.get() != h => {
                HOT.set(h);
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
                InvalidateRect(h, std::ptr::null(), 0);
            }
            WM_MOUSELEAVE => {
                if HOT.get() == h {
                    HOT.set(0);
                }
                InvalidateRect(h, std::ptr::null(), 0);
            }
            _ => {}
        }
        let result = DefSubclassProc(h, m, w, l);
        if matches!(
            m,
            WM_SETFOCUS
                | WM_KILLFOCUS
                | WM_ENABLE
                | WM_SETTEXT
                | BM_SETSTATE
                | WM_LBUTTONDOWN
                | WM_LBUTTONUP
        ) {
            InvalidateRect(h, std::ptr::null(), 0);
        }
        result
    }
}

// Exercise the GDI painter on an in-memory surface in the isolated test window.
// Draw just our controls, never the desktop or the website underneath.
#[cfg(test)]
impl Bar {
    #[allow(dead_code)]
    pub(crate) fn preview_toolbar(&self, name: &str) {
        unsafe {
            let mut area: RECT = std::mem::zeroed();
            GetClientRect(self.parent, &mut area);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = area.right;
            info.bmiHeader.biHeight = -area.bottom;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut ptr = std::ptr::null_mut();
            let dc = CreateCompatibleDC(0);
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, 0, 0);
            assert_ne!(bitmap, 0);
            let original = SelectObject(dc, bitmap);
            background(self.parent, dc, area);
            // CLOSE shares the active tab's bounds and is painted last.
            for id in (0..self.controls.len())
                .filter(|i| *i != CLOSE)
                .chain([CLOSE])
            {
                let h = self.controls[id];
                if h == 0 || GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
                    continue;
                }
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(h, &mut r);
                let mut origin = POINT {
                    x: r.left,
                    y: r.top,
                };
                ScreenToClient(self.parent, &mut origin);
                let saved = SaveDC(dc);
                SetViewportOrgEx(dc, origin.x, origin.y, std::ptr::null_mut());
                IntersectClipRect(dc, 0, 0, r.right - r.left, r.bottom - r.top);
                if matches!(id, ADDRESS | TERM) {
                    SendMessageW(h, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
                } else {
                    paint_control(h, dc, id);
                }
                RestoreDC(dc, saved);
            }
            GdiFlush();
            let pixels = std::slice::from_raw_parts(
                ptr.cast::<u8>(),
                (area.right * area.bottom * 4) as usize,
            );
            let mut data = Vec::from(*b"BM");
            data.extend_from_slice(&((54 + pixels.len()) as u32).to_le_bytes());
            data.extend_from_slice(&[0, 0, 0, 0, 54, 0, 0, 0]);
            data.extend_from_slice(std::slice::from_raw_parts(
                (&info.bmiHeader as *const BITMAPINFOHEADER).cast::<u8>(),
                40,
            ));
            data.extend_from_slice(pixels);
            SelectObject(dc, original);
            DeleteObject(bitmap);
            DeleteDC(dc);
            std::fs::write(name, data).unwrap();
        }
    }
}
