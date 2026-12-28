// Windows virtual keys received by the WebView2 controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BrowserCommand {
    SwitchEngine,
    Address,
    NewTab,
    CloseTab,
    Step(bool),
    Bookmark,
    Reopen,
    Window(bool),
    Fullscreen,
    ToggleBar,
    History,
    OpenFile,
}

pub(crate) fn shortcut(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<BrowserCommand> {
    use BrowserCommand::*;
    if alt {
        return None;
    } // includes AltGr
    Some(match (key, ctrl, shift) {
        (0x45, true, true) => SwitchEngine,
        (0x45 | 0x4b | 0x4c, true, false) | (0x75, false, false) => Address,
        (0x54, true, false) => NewTab,
        (0x54, true, true) => Reopen,
        (0x57 | 0x73, true, false) => CloseTab,
        (0x09, true, _) => Step(!shift),
        (0x21 | 0x22, true, false) => Step(key == 0x22),
        (0x44, true, false) => Bookmark,
        (0x4e, true, _) => Window(shift),
        (0x7a, false, false) => Fullscreen,
        (0x42, true, true) => ToggleBar,
        (0x2e, true, true) => History,
        (0x4f, true, false) => OpenFile,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{BrowserCommand::*, shortcut};
    #[test]
    fn address_and_engine_do_not_conflict() {
        for key in [0x45, 0x4b, 0x4c] {
            assert_eq!(shortcut(key, true, false, false), Some(Address));
        }
        assert_eq!(shortcut(0x75, false, false, false), Some(Address));
        assert_eq!(shortcut(0x45, true, true, false), Some(SwitchEngine));
    }
    #[test]
    fn ctrl_tab_and_page_keys() {
        for (key, shift, forward) in [
            (9, false, true),
            (9, true, false),
            (0x21, false, false),
            (0x22, false, true),
        ] {
            assert_eq!(shortcut(key, true, shift, false), Some(Step(forward)));
        }
        assert_eq!(shortcut(0x73, true, false, false), Some(CloseTab));
        assert_eq!(shortcut(0x54, true, true, false), Some(Reopen));
    }
    #[test]
    fn preserve_page_input_and_altgr() {
        for k in 0..256 {
            assert_eq!(shortcut(k, true, false, true), None);
            assert_eq!(shortcut(k, true, true, true), None);
        }
        for k in 0x41..=0x5a {
            assert_eq!(shortcut(k, false, false, false), None);
        }
        assert_eq!(shortcut(0x46, true, false, false), None);
        assert_eq!(shortcut(0x7a, false, false, false), Some(Fullscreen));
        assert_eq!(shortcut(0x4e, true, true, false), Some(Window(true)));
    }
}
