use super::*;
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Controls::Dialogs::*, WindowsAndMessaging::*},
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn paths(buf: &[u16]) -> Vec<PathBuf> {
    let mut parts = buf
        .split(|c| *c == 0)
        .take_while(|s| !s.is_empty())
        .map(OsString::from_wide);
    let Some(first) = parts.next() else {
        return vec![];
    };
    let base = PathBuf::from(first);
    let files: Vec<_> = parts.map(|name| base.join(name)).collect();
    if files.is_empty() { vec![base] } else { files }
}
fn pick(owner: HWND, multiple: bool) -> Vec<PathBuf> {
    let mut buf = vec![0u16; 65536];
    let filter = wide("All files\0*.*\0");
    // The system dialog writes only into the supplied UTF-16 buffer.
    unsafe {
        let mut dlg: OPENFILENAMEW = std::mem::zeroed();
        dlg.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        dlg.hwndOwner = owner;
        dlg.lpstrFile = buf.as_mut_ptr();
        dlg.nMaxFile = buf.len() as u32;
        dlg.lpstrFilter = filter.as_ptr();
        dlg.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_HIDEREADONLY;
        if multiple {
            dlg.Flags |= OFN_ALLOWMULTISELECT;
        }
        if GetOpenFileNameW(&mut dlg) == 0 {
            return vec![];
        }
    }
    paths(&buf)
}

struct Menu(HMENU);
impl Menu {
    fn new() -> Self {
        Self(unsafe { CreatePopupMenu() })
    }
    fn item(&self, id: usize, title: &str, enabled: bool, checked: bool) {
        let flags = if enabled { 0 } else { MF_GRAYED } | if checked { MF_CHECKED } else { 0 };
        let label = wide(&title.replace('&', "&&").replace(['\0', '\t'], " "));
        unsafe {
            AppendMenuW(self.0, flags, id + 1, label.as_ptr());
        }
    }
    fn choose(&self, owner: HWND) -> Option<usize> {
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            let n = TrackPopupMenu(
                self.0,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                owner,
                std::ptr::null(),
            );
            (n as usize).checked_sub(1)
        }
    }
}
impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.0);
        }
    }
}

pub fn show(state: &mut State, control: servo::EmbedderControl) {
    use servo::{
        ContextMenuItem, EmbedderControl as Control, SelectElementOptionOrOptgroup as Entry,
    };
    let owner = handle(&state.parent);
    match control {
        Control::FilePicker(mut picker) => {
            if picker.select_directory() {
                picker.dismiss();
                state
                    .bar
                    .error("Use Carbon Compatibility to upload folders.");
                return;
            }
            let files = pick(owner, picker.allow_select_multiple());
            if files.is_empty() {
                picker.dismiss()
            } else {
                picker.select(&files);
                picker.submit()
            }
        }
        Control::ContextMenu(menu) => {
            let popup = Menu::new();
            for (i, entry) in menu.items().iter().enumerate() {
                match entry {
                    ContextMenuItem::Separator => unsafe {
                        AppendMenuW(popup.0, MF_SEPARATOR, 0, std::ptr::null());
                    },
                    ContextMenuItem::Item { label, enabled, .. } => {
                        popup.item(i, label, *enabled, false)
                    }
                }
            }
            let n = menu.items().len();
            let info = menu.element_info();
            let link = info
                .link_url
                .clone()
                .or_else(|| info.image_url.clone())
                .filter(library::safe);
            if link.is_some() {
                popup.item(n + 2, "Save link as...", true, false);
            }
            popup.item(n, "Find in page", true, false);
            popup.item(n + 1, "Bookmark this page", true, false);
            let Some(i) = popup.choose(owner) else { return };
            if let Some(ContextMenuItem::Item {
                action,
                enabled: true,
                ..
            }) = menu.items().get(i)
            {
                let action = *action;
                menu.select(action);
            } else {
                menu.dismiss();
                if i == n + 2 {
                    if let Some(u) = link {
                        downloads::start(state, u);
                    }
                } else {
                    state.command(if i == n { FIND } else { STAR });
                }
            }
        }
        Control::SelectElement(mut select) => {
            let mut chosen = select.selected_options();
            loop {
                let menu = Menu::new();
                let mut ids = vec![];
                let mut add = |o: &servo::SelectElementOption| {
                    menu.item(ids.len(), &o.label, !o.is_disabled, chosen.contains(&o.id));
                    ids.push(o.id);
                };
                for entry in select.options() {
                    match entry {
                        Entry::Option(o) => add(o),
                        Entry::Optgroup { label, options } => {
                            menu.item(60000, label, false, false);
                            for o in options {
                                add(o);
                            }
                        }
                    }
                }
                if select.allow_select_multiple() {
                    menu.item(ids.len(), "Done", true, false);
                }
                let Some(i) = menu.choose(owner) else { return };
                let Some(&id) = ids.get(i) else { break };
                if !select.allow_select_multiple() {
                    chosen = vec![id];
                    break;
                }
                if chosen.contains(&id) {
                    chosen.retain(|v| *v != id)
                } else {
                    chosen.push(id)
                }
            }
            select.select(chosen);
            select.submit();
        }
        Control::SimpleDialog(d) => {
            let title = wide(&format!(
                "Carbon — {}",
                state
                    .view()
                    .url()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_default()
            ));
            let message = wide(d.message());
            let flags = match &d {
                servo::SimpleDialog::Alert(_) => MB_OK,
                servo::SimpleDialog::Confirm(_) => MB_OKCANCEL | MB_DEFBUTTON2,
                servo::SimpleDialog::Prompt(_) => {
                    d.dismiss();
                    return;
                }
            };
            if unsafe { MessageBoxW(owner, message.as_ptr(), title.as_ptr(), flags) } == IDOK {
                d.confirm()
            } else {
                d.dismiss()
            }
        }
        _ => {}
    }
}

pub fn find(state: &mut State, id: usize) {
    if id == END_FIND {
        state.bar.show_find(&state.parent, false);
        state.bar.focus();
        return;
    }
    if id == SEARCH {
        if state.bar.finding {
            state.bar.status("Press Enter");
        }
        return;
    }
    if id == FIND || !state.bar.finding {
        state.bar.show_find(&state.parent, true);
        state.bar.status("Press Enter");
        return;
    }
    let term = state.bar.input(TERM);
    if term.is_empty() {
        state.bar.status("");
        return;
    }
    let step = if term != state.bar.query {
        0
    } else if id == MATCH_PREV {
        -1
    } else {
        1
    };
    state.bar.query = term.clone();
    // Encode every UTF-16 unit, including quotes and line breaks, as a JS string escape.
    let encoded = term
        .encode_utf16()
        .map(|u| format!("\\u{u:04x}"))
        .collect::<String>();
    let script = format!("({})(\"{}\",{})", include_str!("find.js"), encoded, step);
    let proxy = state.surface.proxy.clone();
    let tab = state.view().id();
    state.view().evaluate_javascript(script, move |result| {
        let status = match result {
            Ok(servo::JSValue::String(s)) => s,
            _ => "Unavailable".into(),
        };
        let _ = proxy.send_event(Action::Matches(tab, term, status));
    });
}
#[test]
fn picker_paths() {
    assert!(paths(&[0]).is_empty());
    assert_eq!(
        paths(&wide("C:\\Temp\\a.txt\0")),
        vec![PathBuf::from("C:\\Temp\\a.txt")]
    );
    assert_eq!(
        paths(&wide("C:\\Temp\0a.txt\0b.txt\0")),
        vec![
            PathBuf::from("C:\\Temp\\a.txt"),
            PathBuf::from("C:\\Temp\\b.txt")
        ]
    );
}
