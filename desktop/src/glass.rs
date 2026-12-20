//! Static glass for native Win32 controls. All drawing stays on the UI thread.
//! No screen capture, GPU readback or background animation timer is needed.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED, WM_MOUSELEAVE};
thread_local! {
    static SCALE:Cell<f64>=const{Cell::new(1.)};
    static SIDE:Cell<i32>=const{Cell::new(68)};
    static ACTIVE:Cell<usize>=const{Cell::new(TAB)};
    static HOT:Cell<HWND>=const{Cell::new(0)};
    static SAVED:Cell<bool>=const{Cell::new(false)};
    static FOCUS:Cell<bool>=const{Cell::new(false)};
    static CONTRAST:Cell<bool>=const{Cell::new(false)};
}
const BASE: u32 = 0x101e2a;
const INK: u32 = 0xe6f2f4;
const MINT: u32 = 0x93f4dc;
const FIELD: u32 = 0x223847;
fn color(rgb: u32) -> u32 {
    (rgb & 0xff00) | ((rgb & 255) << 16) | (rgb >> 16)
}
fn px(v: i32) -> i32 {
    (v as f64 * SCALE.get()).round() as i32
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn blend(a: u32, b: u32, i: i32, n: i32) -> u32 {
    let mut c = 0;
    for shift in [0, 8, 16] {
        let start = ((a >> shift) & 255) as i32;
        let end = ((b >> shift) & 255) as i32;
        c |= ((start + (end - start) * i / n.max(1)) as u32) << shift;
    }
    c
}
pub fn layout(scale: f64, side: i32) {
    SCALE.set(scale);
    SIDE.set(side);
    sync_contrast();
}
fn sync_contrast() {
    // HIGHCONTRASTW from winuser.h. The system writes the flags into this struct.
    #[repr(C)]
    struct HighContrast {
        size: u32,
        flags: u32,
        scheme: *mut u16,
    }
    let mut hc = HighContrast {
        size: std::mem::size_of::<HighContrast>() as u32,
        flags: 0,
        scheme: std::ptr::null_mut(),
    };
    // SAFETY: the mutable buffer has the size and layout required by SPI_GETHIGHCONTRAST.
    if unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.size, (&raw mut hc).cast(), 0) } != 0
    {
        CONTRAST.set(hc.flags & 1 != 0);
    }
}
fn system(index: i32) -> u32 {
    // SAFETY: GetSysColor only reads this Windows color index.
    color(unsafe { GetSysColor(index) })
}
pub fn select(active: usize, saved: bool) {
    ACTIVE.set(active);
    SAVED.set(saved);
}

// SAFETY: every DC is borrowed from WM_PAINT or WM_DRAWITEM. Pens and brushes
// are stock objects. Restore selected fonts before releasing their handles.
fn fill(dc: HDC, r: RECT, c: u32) {
    unsafe {
        SetDCBrushColor(dc, color(c));
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
    }
}
fn pill(dc: HDC, r: RECT, radius: i32, top: u32, bottom: u32, edge: u32) {
    let h = r.bottom - r.top;
    let radius = radius.min(h / 2).max(1);
    for i in 0..h {
        let distance = (radius as f64 - (i.min(h - i - 1) as f64 + 0.5)).max(0.);
        let dx = (radius as f64 - ((radius * radius) as f64 - distance * distance).sqrt()).round()
            as i32;
        let w = r.right - r.left - 2 * dx;
        fill(
            dc,
            rect(r.left + dx, r.top + i, w, 1),
            blend(edge, bottom, i, h),
        );
        if i > 0 && i < h - 1 {
            fill(
                dc,
                rect(r.left + dx + 1, r.top + i, w - 2, 1),
                blend(top, bottom, i, h),
            );
        }
    }
}
fn label(dc: HDC, s: &str, mut r: RECT, c: u32, size: i32, face: &str, weight: i32, align: u32) {
    unsafe {
        let f = CreateFontW(
            -px(size),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide(face).as_ptr(),
        );
        let old = SelectObject(dc, f);
        SetTextColor(dc, color(c));
        SetBkMode(dc, TRANSPARENT as i32);
        DrawTextW(
            dc,
            wide(s).as_ptr(),
            -1,
            &mut r,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align,
        );
        SelectObject(dc, old);
        DeleteObject(f);
    }
}
fn glyph(dc: HDC, s: &str, r: RECT, c: u32, size: i32) {
    label(dc, s, r, c, size, "Segoe MDL2 Assets", 400, DT_CENTER)
}
fn control(d: &DRAWITEMSTRUCT) {
    let id = d.CtlID as usize;
    let dc = d.hDC;
    let r = d.rcItem;
    let w = r.right;
    let h = r.bottom;
    let hover = HOT.get() == d.hwndItem;
    let down = d.itemState & ODS_SELECTED != 0;
    let active = id == ACTIVE.get();
    let side = matches!(id, HOME | MARKS | HISTORY | SIDE_TOGGLE);
    let field = matches!(id, STAR | GO);
    let mut text = [0u16; 256];
    let n = unsafe { GetWindowTextW(d.hwndItem, text.as_mut_ptr(), 256) };
    let name = String::from_utf16_lossy(&text[..n as usize]);
    fill(
        dc,
        r,
        if field {
            FIELD
        } else if side {
            0x162936
        } else {
            BASE
        },
    );
    let ink = if down || active || id == GO || id == STAR && SAVED.get() {
        MINT
    } else if hover {
        0xffffff
    } else {
        INK
    };
    let ink = if CONTRAST.get() {
        let highlight = active || hover || down;
        fill(
            dc,
            r,
            system(if highlight {
                COLOR_HIGHLIGHT
            } else {
                COLOR_WINDOW
            }),
        );
        system(if highlight {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_WINDOWTEXT
        })
    } else {
        ink
    };
    if CONTRAST.get() {
        if active {
            fill(dc, rect(0, h - px(2), w, px(2)), ink);
        }
    } else if active {
        pill(dc, r, px(13), 0x436571, 0x254451, 0x7399a3);
    } else if hover || down {
        pill(dc, r, px(11), 0x385564, 0x243c4c, 0x59717f);
    } else if id >= TAB {
        pill(dc, r, px(12), 0x203341, 0x192d3a, 0x334958);
    }
    if id >= TAB {
        glyph(
            dc,
            if name == "New tab" {
                "\u{e80f}"
            } else {
                "\u{e774}"
            },
            rect(px(6), 0, px(28), h),
            ink,
            14,
        );
        label(
            dc,
            &name,
            rect(px(38), 0, w - px(48), h),
            ink,
            14,
            "Segoe UI",
            if active { 600 } else { 400 },
            DT_LEFT,
        );
        return;
    }
    let icon = match id {
        BACK => "\u{e72b}",
        FORWARD | GO => "\u{e72a}",
        RELOAD => "\u{e72c}",
        HOME => "\u{e80f}",
        NEW => "\u{e710}",
        CLOSE => "\u{e711}",
        NEXT => "\u{e70d}",
        HISTORY => "\u{e81c}",
        MARKS => "\u{e8f1}",
        STAR if SAVED.get() => "\u{e735}",
        STAR => "\u{e734}",
        SIDE_TOGGLE => "\u{e700}",
        _ => "",
    };
    if side && w > px(70) {
        glyph(dc, icon, rect(0, 0, px(42), h), ink, 16);
        label(
            dc,
            &name,
            rect(px(44), 0, w - px(46), h),
            ink,
            14,
            "Segoe UI",
            500,
            DT_LEFT,
        );
    } else {
        glyph(dc, icon, r, ink, if id == CLOSE { 13 } else { 16 });
    }
}
fn background(parent: HWND) {
    // SAFETY: paint only inside the parent's update region. WS_CLIPCHILDREN
    // excludes the Servo page and native controls from this DC.
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(parent, &mut ps);
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(parent, &mut r);
        let w = r.right;
        let h = r.bottom;
        let side = px(SIDE.get());
        if CONTRAST.get() {
            fill(dc, r, system(COLOR_WINDOW));
            label(
                dc,
                "C",
                rect(0, px(20), side, px(42)),
                system(COLOR_WINDOWTEXT),
                24,
                "Segoe UI",
                700,
                DT_CENTER,
            );
            let outline = rect(side + px(119), px(51), w - side - px(133), px(39));
            FrameRect(
                dc,
                &outline,
                GetSysColorBrush(if FOCUS.get() {
                    COLOR_HIGHLIGHT
                } else {
                    COLOR_WINDOWTEXT
                }),
            );
            EndPaint(parent, &ps);
            return;
        }
        fill(dc, r, BASE);
        pill(
            dc,
            rect(px(8), px(8), side - px(16), h - px(16)),
            px(21),
            0x243e4c,
            0x162936,
            0x516873,
        );
        fill(dc, rect(px(10), px(80), side - px(20), px(201)), 0x162936);
        let logo = rect((side - px(34)) / 2, px(24), px(34), px(34));
        pill(dc, logo, px(13), 0xb2ffea, 0x69d8c6, 0xe9ffff);
        label(dc, "C", logo, 0x0e3540, 23, "Segoe UI", 700, DT_CENTER);
        let x = side + px(119);
        pill(
            dc,
            rect(x, px(51), w - x - px(14), px(39)),
            px(20),
            0x314959,
            0x1b303e,
            if FOCUS.get() { MINT } else { 0x577080 },
        );
        fill(dc, rect(x + px(14), px(54), w - x - px(42), px(33)), FIELD);
        glyph(
            dc,
            "\u{e721}",
            rect(x + px(7), px(51), px(27), px(39)),
            0xacc6d2,
            14,
        );
        EndPaint(parent, &ps);
    }
}
// SAFETY: called by the owning window's subclass for synchronous system messages.
pub unsafe fn message(h: HWND, m: u32, w: usize, l: isize) -> Option<isize> {
    unsafe {
        match m {
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
                sync_contrast();
                RedrawWindow(h, std::ptr::null(), 0, RDW_INVALIDATE | RDW_ALLCHILDREN);
                None
            }
            WM_PAINT => {
                background(h);
                Some(0)
            }
            WM_ERASEBKGND => Some(1),
            WM_DRAWITEM if w != 0 && l != 0 => {
                control(&*(l as *const DRAWITEMSTRUCT));
                Some(1)
            }
            WM_CTLCOLOREDIT if !CONTRAST.get() => {
                SetTextColor(w as HDC, color(INK));
                SetBkColor(w as HDC, color(FIELD));
                SetDCBrushColor(w as HDC, color(FIELD));
                Some(GetStockObject(DC_BRUSH))
            }
            WM_COMMAND if w & 65535 == ADDRESS => {
                let note = (w >> 16) as u32;
                if note == EN_SETFOCUS || note == EN_KILLFOCUS {
                    FOCUS.set(note == EN_SETFOCUS);
                    InvalidateRect(h, std::ptr::null(), 0);
                }
                None
            }
            _ => None,
        }
    }
}
// SAFETY: lifetime is tied to each native button. Only repaint hover transitions.
pub unsafe extern "system" fn track(
    h: HWND,
    m: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    unsafe {
        if m == WM_MOUSEMOVE && HOT.get() != h {
            HOT.set(h);
            TrackMouseEvent(&mut TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            });
            InvalidateRect(h, std::ptr::null(), 0);
        } else if m == WM_MOUSELEAVE {
            if HOT.get() == h {
                HOT.set(0);
            }
            InvalidateRect(h, std::ptr::null(), 0);
        }
        DefSubclassProc(h, m, w, l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_tab_paints_at_both_scales_and_in_contrast_mode() {
        // Render through the real owner-draw path without changing Windows settings.
        // SAFETY: use an in-memory DC, restore the original bitmap before deletion.
        unsafe {
            let dc = CreateCompatibleDC(0);
            assert_ne!(dc, 0);
            let bitmap = CreateBitmap(336, 51, 1, 32, std::ptr::null());
            assert_ne!(bitmap, 0);
            let prev = SelectObject(dc, bitmap);
            assert_ne!(prev, 0);
            let mut item: DRAWITEMSTRUCT = std::mem::zeroed();
            item.hDC = dc;
            item.CtlID = TAB as u32;
            select(TAB, false);
            for scale in [1.0, 1.5] {
                layout(scale, 68);
                item.rcItem = rect(0, 0, px(224), px(34));
                CONTRAST.set(false);
                control(&item);
                let light = GetPixel(dc, px(100), px(5));
                let dark = GetPixel(dc, px(100), px(29));
                assert_ne!(light, dark);
                CONTRAST.set(true);
                control(&item);
                assert_eq!(GetPixel(dc, px(100), px(5)), GetSysColor(COLOR_HIGHLIGHT));
                assert_eq!(
                    GetPixel(dc, px(100), px(34) - 1),
                    GetSysColor(COLOR_HIGHLIGHTTEXT)
                );
            }
            SelectObject(dc, prev);
            DeleteObject(bitmap);
            DeleteDC(dc);
        }
    }
}
