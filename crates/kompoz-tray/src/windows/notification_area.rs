//! What the Windows backend's tray icons and notifications decide without Win32 (tested on every host): what the
//! notification area's callbacks say (NOTIFYICON_VERSION_4's: the event and the icon in lParam, the anchor in
//! wParam) and what each does — Compose Desktop's Tray on Windows: a right click (or the keyboard's menu key, Shift+F10)
//! opens the menu, a double click (or Enter on the icon) is `on_action`, as AWT's TrayIcon there — or, with the
//! tray's `action_on_single_click` (stage 19), a single click, a double click then one action —; a click on a
//! notification is its tray icon's `on_action` too —; the texts as Shell_NotifyIcon's fields hold them; a
//! notification's icon flags; a picture fitted to the size the taskbar asks for at its DPI.

use kompoz_notifications::{Notification, NotificationType};

// The callbacks' events (winuser.h, shellapi.h).
pub(crate) const WM_CONTEXTMENU: u32 = 0x007B;
pub(crate) const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub(crate) const NIN_SELECT: u32 = 0x0400;
/// NIN_SELECT | NINF_KEY: Enter (or Space) on the icon the keyboard reached.
pub(crate) const NIN_KEYSELECT: u32 = 0x0401;
pub(crate) const NIN_BALLOONSHOW: u32 = 0x0402;
pub(crate) const NIN_BALLOONHIDE: u32 = 0x0403;
pub(crate) const NIN_BALLOONTIMEOUT: u32 = 0x0404;
pub(crate) const NIN_BALLOONUSERCLICK: u32 = 0x0405;

// A notification's icon (shellapi.h's NIIF_*).
pub(crate) const NIIF_NONE: u32 = 0;
pub(crate) const NIIF_INFO: u32 = 1;
pub(crate) const NIIF_WARNING: u32 = 2;
pub(crate) const NIIF_ERROR: u32 = 3;
pub(crate) const NIIF_USER: u32 = 4;
pub(crate) const NIIF_LARGE_ICON: u32 = 0x20;

/// How many UTF-16 units each of NOTIFYICONDATAW's texts holds, its terminating zero among them.
pub(crate) const TIP_UNITS: usize = 128;
pub(crate) const INFO_UNITS: usize = 256;
pub(crate) const INFO_TITLE_UNITS: usize = 64;

/// A NOTIFYICON_VERSION_4 callback as it came: its event, its icon's id, where it happened (the screen's pixels: the
/// pointer's, or the icon's for the keyboard's).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Callback {
    pub event: u32,
    pub icon: u32,
    pub x: i32,
    pub y: i32,
}

impl Callback {
    /// The callback message's parameters: lParam's low word the event, its high word the icon; wParam the anchor's
    /// x and y (signed words: a monitor left of or above the primary one).
    pub(crate) fn of(w: usize, l: isize) -> Callback {
        let word = |v: usize, shift: u32| ((v >> shift) & 0xffff) as u16;
        Callback {
            event: word(l as usize, 0) as u32,
            icon: word(l as usize, 16) as u32,
            x: word(w, 0) as i16 as i32,
            y: word(w, 16) as i16 as i32,
        }
    }
}

/// What a callback does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Reaction {
    /// The icon's `on_action`.
    Action,
    /// Its menu opens at the callback's anchor.
    Menu,
    /// Its notification was clicked: the icon's `on_action`, and the notification gone.
    NotificationClicked,
    /// Its notification went away unclicked (timed out, closed, replaced).
    NotificationGone,
    Nothing,
}

/// What `event` does on an icon with a menu or without one: Compose Desktop's rule on Windows (its Tray's KDoc,
/// AWT's TrayIcon): the menu on the context menu's event (a right click, the menu key, Shift+F10), `on_action` on a
/// double click and on Enter; a single click does nothing (it would also be a double click's first). A click on a
/// notification is `on_action` (AWT's ActionEvent of a message's click). With `single_click` (the tray's
/// `action_on_single_click`), a click (NIN_SELECT, as its button comes up) is `on_action` and a double click's second
/// click nothing more ([`single_click_repeats`] tells a double click's own NIN_SELECT apart).
pub(crate) fn reaction(event: u32, has_menu: bool, single_click: bool) -> Reaction {
    match event {
        NIN_SELECT if single_click => Reaction::Action,
        WM_LBUTTONDBLCLK if single_click => Reaction::Nothing,
        WM_LBUTTONDBLCLK | NIN_KEYSELECT => Reaction::Action,
        WM_CONTEXTMENU if has_menu => Reaction::Menu,
        NIN_BALLOONUSERCLICK => Reaction::NotificationClicked,
        NIN_BALLOONHIDE | NIN_BALLOONTIMEOUT => Reaction::NotificationGone,
        // (A single click, a notification shown, the pointer's moves and other buttons: nothing.)
        NIN_SELECT | NIN_BALLOONSHOW => Reaction::Nothing,
        _ => Reaction::Nothing,
    }
}

/// (stage 19) Whether a click acted on by a single click ([`reaction`]'s `single_click`) is the second of a double
/// click — `since_ms` after the one before that acted, within the system's double click time —: one action for a
/// double click (the shell sends a NIN_SELECT for each of its clicks).
pub(crate) fn single_click_repeats(since_ms: Option<u64>, double_click_ms: u32) -> bool {
    since_ms.is_some_and(|ms| ms <= u64::from(double_click_ms))
}

/// `text` as a NOTIFYICONDATAW field of `units` UTF-16 units: cut to fit with its zero (never between a surrogate
/// pair's halves), then the zero.
pub(crate) fn field(text: &str, units: usize) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::with_capacity(units);
    let mut buffer = [0u16; 2];
    for c in text.chars() {
        let encoded = c.encode_utf16(&mut buffer);
        if out.len() + encoded.len() > units - 1 {
            break;
        }
        out.extend_from_slice(encoded);
    }
    out.push(0);
    out
}

/// A notification's title and text as the shell shows them: the text is what makes a notification (an empty one
/// takes it away), so a notification with a title only shows it as its text.
pub(crate) fn notification_texts(n: &Notification) -> (&str, &str) {
    if n.message.is_empty() { ("", n.title.as_str()) } else { (n.title.as_str(), n.message.as_str()) }
}

/// A notification's icon: its type's (Windows' information, warning and error icons), or for one without a type the
/// tray icon's picture where there is one (`NIIF_USER`, large), as Linux's server shows it; else none.
pub(crate) fn info_flags(kind: NotificationType, has_picture: bool) -> u32 {
    match kind {
        NotificationType::Info => NIIF_INFO,
        NotificationType::Warning => NIIF_WARNING,
        NotificationType::Error => NIIF_ERROR,
        NotificationType::None if has_picture => NIIF_USER | NIIF_LARGE_ICON,
        NotificationType::None => NIIF_NONE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callbacks_carry_the_event_the_icon_and_the_anchor() {
        let l = ((3u32 << 16) | WM_CONTEXTMENU) as isize;
        let w = ((0xFFF6u32 << 16) | 1200) as usize; // (y = -10: a monitor above the primary one)
        assert_eq!(Callback::of(w, l), Callback { event: WM_CONTEXTMENU, icon: 3, x: 1200, y: -10 });
    }

    #[test]
    fn compose_desktops_clicks_on_windows() {
        assert_eq!(reaction(WM_CONTEXTMENU, true, false), Reaction::Menu);
        assert_eq!(reaction(WM_CONTEXTMENU, false, false), Reaction::Nothing, "no menu to open");
        assert_eq!(reaction(WM_LBUTTONDBLCLK, true, false), Reaction::Action);
        assert_eq!(reaction(NIN_KEYSELECT, false, false), Reaction::Action);
        assert_eq!(reaction(NIN_SELECT, true, false), Reaction::Nothing, "a single click: a double click's first");
        assert_eq!(reaction(NIN_BALLOONUSERCLICK, true, false), Reaction::NotificationClicked);
        assert_eq!(reaction(NIN_BALLOONTIMEOUT, true, false), Reaction::NotificationGone);
        assert_eq!(reaction(NIN_BALLOONHIDE, false, false), Reaction::NotificationGone);
        assert_eq!(reaction(NIN_BALLOONSHOW, true, false), Reaction::Nothing);
    }

    /// (stage 19) `action_on_single_click`: a click is the action, a double click one action (its second click's
    /// NIN_SELECT within the double click time, its WM_LBUTTONDBLCLK nothing); the menu and Enter as before.
    #[test]
    fn a_single_click_acts_where_the_tray_asks() {
        assert_eq!(reaction(NIN_SELECT, true, true), Reaction::Action);
        assert_eq!(reaction(WM_LBUTTONDBLCLK, true, true), Reaction::Nothing);
        assert_eq!(reaction(NIN_KEYSELECT, true, true), Reaction::Action);
        assert_eq!(reaction(WM_CONTEXTMENU, true, true), Reaction::Menu);
        assert_eq!(reaction(NIN_BALLOONUSERCLICK, false, true), Reaction::NotificationClicked);
        assert!(!single_click_repeats(None, 500));
        assert!(single_click_repeats(Some(120), 500));
        assert!(!single_click_repeats(Some(501), 500));
    }

    #[test]
    fn texts_fit_their_fields() {
        assert_eq!(field("Aç", 8), vec![0x41, 0xE7, 0]);
        let long = "x".repeat(200);
        assert_eq!(field(&long, TIP_UNITS).len(), TIP_UNITS);
        // (A surrogate pair isn't cut in two: left out whole.)
        let emoji = format!("{}😀", "a".repeat(INFO_TITLE_UNITS - 2));
        let f = field(&emoji, INFO_TITLE_UNITS);
        assert_eq!((f.len(), f[f.len() - 2], f[f.len() - 1]), (INFO_TITLE_UNITS - 1, 'a' as u16, 0));
        let n = Notification::new("Başlık", "", NotificationType::Info);
        assert_eq!(notification_texts(&n), ("", "Başlık"));
        let n = Notification::new("Başlık", "İleti", NotificationType::Info);
        assert_eq!(notification_texts(&n), ("Başlık", "İleti"));
        assert_eq!(info_flags(NotificationType::Warning, true), NIIF_WARNING);
        assert_eq!(info_flags(NotificationType::None, true), NIIF_USER | NIIF_LARGE_ICON);
        assert_eq!(info_flags(NotificationType::None, false), NIIF_NONE);
    }
}
