//! What the Windows platform's tray icons and notifications decide without Win32 (tested on every host): what the
//! notification area's callbacks say (NOTIFYICON_VERSION_4's: the event and the icon in lParam, the anchor in
//! wParam) and what each does — Compose Desktop's Tray on Windows: a right click (or the keyboard's menu key, Shift+F10)
//! opens the menu, a double click (or Enter on the icon) is `on_action`, as AWT's TrayIcon there — or, with the
//! tray's `action_on_single_click` (stage 19), a single click, a double click then one action —; a click on a
//! notification is its tray icon's `on_action` too —; the texts as Shell_NotifyIcon's fields hold them; a
//! notification's icon flags; a picture fitted to the size the taskbar asks for at its DPI.

use crate::app::TrayImage;
use kompoz_ui::window::{Notification, NotificationType};

// The callbacks' events (winuser.h, shellapi.h).
pub const WM_CONTEXTMENU: u32 = 0x007B;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const NIN_SELECT: u32 = 0x0400;
/// NIN_SELECT | NINF_KEY: Enter (or Space) on the icon the keyboard reached.
pub const NIN_KEYSELECT: u32 = 0x0401;
pub const NIN_BALLOONSHOW: u32 = 0x0402;
pub const NIN_BALLOONHIDE: u32 = 0x0403;
pub const NIN_BALLOONTIMEOUT: u32 = 0x0404;
pub const NIN_BALLOONUSERCLICK: u32 = 0x0405;

// A notification's icon (shellapi.h's NIIF_*).
pub const NIIF_NONE: u32 = 0;
pub const NIIF_INFO: u32 = 1;
pub const NIIF_WARNING: u32 = 2;
pub const NIIF_ERROR: u32 = 3;
pub const NIIF_USER: u32 = 4;
pub const NIIF_LARGE_ICON: u32 = 0x20;

/// How many UTF-16 units each of NOTIFYICONDATAW's texts holds, its terminating zero among them.
pub const TIP_UNITS: usize = 128;
pub const INFO_UNITS: usize = 256;
pub const INFO_TITLE_UNITS: usize = 64;

/// A NOTIFYICON_VERSION_4 callback as it came: its event, its icon's id, where it happened (the screen's pixels: the
/// pointer's, or the icon's for the keyboard's).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Callback {
    pub event: u32,
    pub icon: u32,
    pub x: i32,
    pub y: i32,
}

impl Callback {
    /// The callback message's parameters: lParam's low word the event, its high word the icon; wParam the anchor's
    /// x and y (signed words: a monitor left of or above the primary one).
    pub fn of(w: usize, l: isize) -> Callback {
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
pub enum Reaction {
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
pub fn reaction(event: u32, has_menu: bool, single_click: bool) -> Reaction {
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
pub fn single_click_repeats(since_ms: Option<u64>, double_click_ms: u32) -> bool {
    since_ms.is_some_and(|ms| ms <= u64::from(double_click_ms))
}

/// `text` as a NOTIFYICONDATAW field of `units` UTF-16 units: cut to fit with its zero (never between a surrogate
/// pair's halves), then the zero.
pub fn field(text: &str, units: usize) -> Vec<u16> {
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
pub fn notification_texts(n: &Notification) -> (&str, &str) {
    if n.message.is_empty() { ("", n.title.as_str()) } else { (n.title.as_str(), n.message.as_str()) }
}

/// A notification's icon: its type's (Windows' information, warning and error icons), or for one without a type the
/// tray icon's picture where there is one (`NIIF_USER`, large), as Linux's server shows it; else none.
pub fn info_flags(kind: NotificationType, has_picture: bool) -> u32 {
    match kind {
        NotificationType::Info => NIIF_INFO,
        NotificationType::Warning => NIIF_WARNING,
        NotificationType::Error => NIIF_ERROR,
        NotificationType::None if has_picture => NIIF_USER | NIIF_LARGE_ICON,
        NotificationType::None => NIIF_NONE,
    }
}

/// The picture of `images` for an icon of `size` by `size` pixels: one of that size as it is, else the smallest
/// larger one (else the largest) scaled to it — each pixel the average of what it covers, by its alpha (no dark
/// fringes) —; none without pictures.
pub fn fit_image(images: &[TrayImage], size: i32) -> Option<TrayImage> {
    let usable = |i: &&TrayImage| i.width > 0 && i.height > 0 && i.rgba.len() >= (i.width * i.height * 4) as usize;
    let images: Vec<&TrayImage> = images.iter().filter(usable).collect();
    if size <= 0 || images.is_empty() {
        return None;
    }
    if let Some(exact) = images.iter().find(|i| i.width == size && i.height == size) {
        return Some((*exact).clone());
    }
    let source = images
        .iter()
        .filter(|i| i.width >= size && i.height >= size)
        .min_by_key(|i| i.width * i.height)
        .or_else(|| images.iter().max_by_key(|i| i.width * i.height))?;
    Some(scaled(source, size, size))
}

/// `image` scaled to `width` by `height` by area: each pixel the average of the source's it covers (their parts),
/// colors weighted by their alpha.
pub fn scaled(image: &TrayImage, width: i32, height: i32) -> TrayImage {
    let (sw, sh) = (image.width as f64, image.height as f64);
    let (kx, ky) = (sw / width as f64, sh / height as f64);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for dy in 0..height {
        let (y0, y1) = (dy as f64 * ky, (dy + 1) as f64 * ky);
        for dx in 0..width {
            let (x0, x1) = (dx as f64 * kx, (dx + 1) as f64 * kx);
            let (mut weight, mut alpha, mut color) = (0.0, 0.0, [0.0f64; 3]);
            let mut sy = y0.floor() as i32;
            while (sy as f64) < y1 && sy < image.height {
                let wy = (y1.min(sy as f64 + 1.0) - y0.max(sy as f64)).max(0.0);
                let mut sx = x0.floor() as i32;
                while (sx as f64) < x1 && sx < image.width {
                    let wx = (x1.min(sx as f64 + 1.0) - x0.max(sx as f64)).max(0.0);
                    let w = wx * wy;
                    let p = &image.rgba[((sy * image.width + sx) * 4) as usize..][..4];
                    let a = p[3] as f64 * w;
                    weight += w;
                    alpha += a;
                    for (c, v) in color.iter_mut().zip(p) {
                        *c += *v as f64 * a;
                    }
                    sx += 1;
                }
                sy += 1;
            }
            let channel = |v: f64| v.round().clamp(0.0, 255.0) as u8;
            if alpha > 0.0 {
                rgba.extend(color.iter().map(|c| channel(c / alpha)));
            } else {
                rgba.extend([0, 0, 0]);
            }
            rgba.push(channel(if weight > 0.0 { alpha / weight } else { 0.0 }));
        }
    }
    TrayImage { width, height, rgba }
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

    #[test]
    fn pictures_fit_the_taskbars_size() {
        let solid = |size: i32, rgba: [u8; 4]| TrayImage {
            width: size,
            height: size,
            rgba: rgba.repeat((size * size) as usize),
        };
        let images = [solid(16, [255, 0, 0, 255]), solid(24, [0, 255, 0, 255]), solid(32, [0, 0, 255, 255])];
        assert_eq!(fit_image(&images, 24).unwrap(), images[1], "the size there as it is");
        let twenty = fit_image(&images, 20).unwrap();
        assert_eq!((twenty.width, &twenty.rgba[..4]), (20, &[0, 255, 0, 255][..]), "the next larger, scaled");
        let large = fit_image(&images, 40).unwrap();
        assert_eq!((large.width, &large.rgba[..4]), (40, &[0, 0, 255, 255][..]), "the largest, scaled up");
        assert_eq!(fit_image(&[], 16), None);
        // Averages weighted by alpha: a transparent pixel's color doesn't darken its opaque neighbour.
        let half = TrayImage { width: 2, height: 1, rgba: vec![255, 255, 255, 255, 0, 0, 0, 0] };
        assert_eq!(scaled(&half, 1, 1).rgba, [255, 255, 255, 128]);
    }
}
