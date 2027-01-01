use super::{Request, Tabs, Update, counters::Meter};
use std::{
    ptr::{null, null_mut},
    sync::mpsc::{Receiver, TryRecvError},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{COLOR_BTNFACE, CreateFontW, DeleteObject, InvalidateRect},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const TABS: usize = 101;
const SWITCH: usize = 102;
const CLOSE: usize = 103;
const ACTION: u32 = WM_APP + 1;

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Windows supplies the window and parameters. No Rust references
    // cross the callback boundary, including during synchronous notifications.
    unsafe {
        match msg {
            WM_COMMAND => {
                let id = wp & 0xffff;
                if id == SWITCH || id == CLOSE || (id == TABS && wp >> 16 == LBN_DBLCLK as usize) {
                    PostMessageW(hwnd, ACTION, id, 0);
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn fill(list: HWND, lines: impl Iterator<Item = String>, selected: Option<usize>) {
    // SAFETY: list belongs to this thread. LB_ADDSTRING copies each terminated
    // string before SendMessage returns.
    unsafe {
        let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for line in lines {
            SendMessageW(list, LB_ADDSTRING, 0, wide(&line).as_ptr() as isize);
        }
        if let Some(index) = selected {
            SendMessageW(list, LB_SETCURSEL, index, 0);
        }
        SendMessageW(list, LB_SETTOPINDEX, top as usize, 0);
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null(), 1);
    }
}

pub(super) fn run(
    scale: f64,
    mut tabs: Tabs,
    updates: Receiver<Update>,
    send: impl Fn(Request) -> bool,
) {
    // SAFETY: the window, controls and fonts are created, used and destroyed
    // on this thread. No handles are sent over the browser channels.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = w!("CarbonTasks");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE as usize + 1) as _,
            ..Default::default()
        };
        // The class can already exist after reopening the manager.
        RegisterClassW(&wc);
        let px = |n: i32| (n as f64 * scale).round() as i32;
        let frame = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut bounds = windows_sys::Win32::Foundation::RECT {
            right: px(660),
            bottom: px(476),
            ..Default::default()
        };
        AdjustWindowRect(&mut bounds, frame, 0);
        let hwnd = CreateWindowExW(
            0,
            class,
            w!("Task manager - Carbon Native"),
            frame,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let font =
            |face, weight| CreateFontW(-px(15), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face);
        let mono = font(w!("Consolas"), 400);
        let ui = font(w!("Segoe UI"), 400);
        let bold = font(w!("Segoe UI"), 600);
        let control = |class, text: &str, id: usize, style: u32, x, y, width, height, font| {
            let c = CreateWindowExW(
                0,
                class,
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                px(x),
                px(y),
                px(width),
                px(height),
                hwnd,
                id as _,
                instance,
                null(),
            );
            SendMessageW(c, WM_SETFONT, font as usize, 0);
            c
        };
        let list = WS_BORDER | WS_VSCROLL | WS_TABSTOP | LBS_NOINTEGRALHEIGHT as u32;
        control(
            w!("STATIC"),
            "Tabs in this window",
            0,
            0,
            16,
            12,
            300,
            24,
            bold,
        );
        let tab_list = control(
            w!("LISTBOX"),
            "",
            TABS,
            list | LBS_NOTIFY as u32,
            16,
            40,
            628,
            124,
            mono,
        );
        control(
            w!("BUTTON"),
            "Switch to tab",
            SWITCH,
            WS_TABSTOP,
            410,
            172,
            112,
            32,
            ui,
        );
        control(
            w!("BUTTON"),
            "Close tab",
            CLOSE,
            WS_TABSTOP,
            532,
            172,
            112,
            32,
            ui,
        );
        control(
            w!("STATIC"),
            "Browser processes",
            0,
            0,
            16,
            212,
            300,
            24,
            bold,
        );
        control(
            w!("STATIC"),
            "Process            PID       CPU   Private RAM        Commit",
            0,
            0,
            22,
            242,
            614,
            22,
            mono,
        );
        let processes = control(w!("LISTBOX"), "", 104, list, 16, 265, 628, 136, mono);
        let total = control(w!("STATIC"), "", 105, 0, 22, 408, 614, 23, mono);
        control(
            w!("STATIC"),
            "CPU is per logical core. Processes can serve multiple tabs. A dash means unavailable.",
            0,
            0,
            16,
            437,
            628,
            36,
            ui,
        );
        let mut meter = Meter::default();
        let mut outstanding = false;
        let selected = || SendMessageW(tab_list, LB_GETCURSEL, 0, 0) as usize;
        let show_tabs = |tabs: &Tabs, selected| {
            fill(
                tab_list,
                tabs.iter().map(|(_, title)| title.clone()),
                selected,
            )
        };
        show_tabs(&tabs, None);
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(tab_list);
        SetTimer(hwnd, 1, 1000, None);
        PostMessageW(hwnd, WM_TIMER, 1, 0);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER && msg.hwnd == hwnd {
                loop {
                    match updates.try_recv() {
                        Ok(Update::Tabs(new)) => {
                            outstanding = false;
                            if tabs != new {
                                let id = tabs.get(selected()).map(|row| row.0);
                                let keep = new.iter().position(|row| Some(row.0) == id);
                                tabs = new;
                                show_tabs(&tabs, keep);
                            }
                        }
                        Ok(Update::Raise) => {
                            if IsIconic(hwnd) != 0 {
                                ShowWindow(hwnd, SW_RESTORE);
                            }
                            SetForegroundWindow(hwnd);
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            DestroyWindow(hwnd);
                            break;
                        }
                    }
                }
                if IsWindow(hwnd) == 0 || IsIconic(hwnd) != 0 {
                    continue;
                }
                if !outstanding {
                    outstanding = send(Request::Refresh);
                }
                let (summary, rows) = meter.read();
                fill(processes, rows.into_iter(), None);
                SetWindowTextW(total, wide(&summary).as_ptr());
                continue;
            }
            if msg.message == ACTION && msg.hwnd == hwnd {
                if let Some(&(id, _)) = tabs.get(selected()) {
                    if msg.wParam == CLOSE {
                        send(Request::Close(id));
                    } else {
                        send(Request::Activate(id));
                    }
                }
                continue;
            }
            if msg.message == WM_KEYDOWN && msg.wParam == VK_ESCAPE as usize {
                DestroyWindow(hwnd);
                continue;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
        for f in [mono, ui, bold] {
            DeleteObject(f);
        }
    }
}
