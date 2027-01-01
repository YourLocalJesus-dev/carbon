// The browser's own keys while a page has the focus, by the numbers that Windows gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BrowserCommand {
    #[cfg(windows)]
    Tasks,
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
    LibraryHistory,
    Settings,
    Bookmarks,
    OpenFile,
    #[cfg_attr(windows, allow(dead_code))]
    Page(PageCommand),
}

/// What WebView2 sees to by itself, and WebKit leaves to the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(windows, allow(dead_code))]
pub(crate) enum PageCommand {
    Reload,
    Go(bool),
    Find,
    FindNext(bool),
    Print,
    Zoom(Option<bool>),
    Downloads,
    /// From 1. The last tab is 9.
    Select(usize),
    CloseWindow,
    /// Closes menus and leaves the address bar.
    Dismiss,
}

pub(crate) fn shortcut(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<BrowserCommand> {
    use BrowserCommand::*;
    if alt {
        return None;
    } // includes AltGr
    Some(match (key, ctrl, shift) {
        #[cfg(windows)]
        (0x1b, false, true) => Tasks,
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
        (0xbc, true, false) => Settings,
        (0x4f, true, true) => Bookmarks,
        (0x48, true, false) => LibraryHistory,
        (0x4a, true, false) => Page(PageCommand::Downloads),
        (0x4f, true, false) => OpenFile,
        _ => return None,
    })
}

#[cfg(any(not(windows), test))]
pub(crate) fn system_shortcut(
    key: u32,
    command: bool,
    shift: bool,
    alt: bool,
) -> Option<BrowserCommand> {
    use PageCommand::*;
    const IS_MAC: bool = cfg!(target_os = "macos");
    if alt {
        // On a Mac these move the cursor in a text box by a word.
        let is_arrow = matches!(key, 0x25 | 0x27) && !command && !shift && !IS_MAC;
        return is_arrow.then_some(BrowserCommand::Page(Go(key == 0x27)));
    }
    Some(BrowserCommand::Page(match (key, command, shift) {
        (0x52, true, _) | (0x74, _, _) => Reload,
        (0xdb | 0xdd, true, false) if IS_MAC => Go(key == 0xdd),
        (0x46, true, false) => Find,
        (0x47, true, _) | (0x72, false, _) => FindNext(!shift),
        (0x50, true, false) => Print,
        (0xbb, true, _) => Zoom(Some(true)),
        (0xbd, true, false) => Zoom(Some(false)),
        (0x30, true, false) => Zoom(None),
        (0x4a, true, false) => Downloads,
        (0x31..=0x39, true, false) => Select((key - 0x30) as usize),
        (0x57, true, true) => CloseWindow,
        _ => return None,
    }))
}

/// The same numbers for the keys of X11. 0 for those that no shortcut has.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn from_x11(key: u32) -> u32 {
    match key {
        0x61..=0x7a => key - 0x20,
        0x30..=0x39 | 0x41..=0x5a => key,
        // The number pad.
        0xffb0..=0xffb9 => key - 0xffb0 + 0x30,
        0xffbe..=0xffc9 => key - 0xffbe + 0x70,
        0xff09 | 0xfe20 => 0x09,
        0xff55 => 0x21,
        0xff56 => 0x22,
        0xff51 => 0x25,
        0xff53 => 0x27,
        0xffff => 0x2e,
        0x2b | 0x3d | 0xffab => 0xbb,
        0x2d | 0xffad => 0xbd,
        _ => 0,
    }
}

/// The same numbers for what a key on a Mac types without its modifiers.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn from_mac(letter: char) -> u32 {
    match letter {
        'a'..='z' | 'A'..='Z' | '0'..='9' => letter.to_ascii_uppercase() as u32,
        '\t' | '\u{19}' => 0x09,
        // The key that a Mac calls Delete.
        '\u{7f}' | '\u{f728}' => 0x2e,
        '\u{f704}'..='\u{f70f}' => letter as u32 - 0xf704 + 0x70,
        '\u{f72c}' => 0x21,
        '\u{f72d}' => 0x22,
        '+' | '=' => 0xbb,
        '-' => 0xbd,
        '[' => 0xdb,
        ']' => 0xdd,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{BrowserCommand::*, PageCommand, from_mac, from_x11, shortcut, system_shortcut};
    #[test]
    fn system_keys_reach_the_browser() {
        let page = |key, command, shift, alt| system_shortcut(key, command, shift, alt);
        for from in [from_x11(0x72), from_x11(0x52), from_mac('r'), from_mac('R')] {
            assert_eq!(page(from, true, false, false), Some(Page(PageCommand::Reload)));
        }
        assert_eq!(page(from_x11(0xffc2), false, false, false), Some(Page(PageCommand::Reload)));
        assert_eq!(page(from_mac('\u{f708}'), false, false, false), Some(Page(PageCommand::Reload)));
        assert_eq!(shortcut(from_x11(0xffc8), false, false, false), Some(Fullscreen));
        assert_eq!(shortcut(from_mac('\u{f70e}'), false, false, false), Some(Fullscreen));
        assert_eq!(shortcut(from_x11(0xfe20), true, true, false), Some(Step(false)));
        assert_eq!(page(from_x11(0x33), true, false, false), Some(Page(PageCommand::Select(3))));
        // Letters alone, and AltGr, are the page's.
        for key in 0x20..0x7f {
            assert_eq!(page(from_x11(key), false, false, false), None);
            assert_eq!(page(from_x11(key), true, false, true), None);
        }
    }
    #[test]
    fn library_keys() {
        #[cfg(windows)]
        assert_eq!(shortcut(0x1b, false, true, false), Some(Tasks));
        assert_eq!(shortcut(0x1b, true, true, false), None);
        assert_eq!(shortcut(0x1b, false, false, false), None);
        assert_eq!(shortcut(0xbc, true, false, false), Some(Settings));
        assert_eq!(shortcut(0x4f, true, true, false), Some(Bookmarks));
        assert_eq!(shortcut(0x4f, true, false, false), Some(OpenFile));
        assert_eq!(shortcut(0x48, true, false, false), Some(LibraryHistory));
        assert_eq!(shortcut(0x4a, true, false, false), Some(Page(PageCommand::Downloads)));
        assert_eq!(shortcut(0x2e, true, true, false), Some(History));
        assert_eq!(shortcut(0x48, false, false, false), None);
    }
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
