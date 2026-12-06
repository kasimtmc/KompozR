//! (stage 17 A1) What KompozWindow (the activity's window for a video: picture-in-picture, brightness, orientation,
//! the system bars) is told, as plain Rust tested on every host: the picture-in-picture parameters' encoding (what
//! KompozWindow.kt's `decode` reads, big-endian as Java's ByteBuffer), the system bars' codes.
//!
//! The encoding: an `i32` of flags, the aspect ratio and the expanded one (`i32` numerator and denominator each), the
//! source rect hint (`i32` left, top, right, bottom), the title and the subtitle (each an `i32` length and UTF-8),
//! the actions (an `i32` count, then each: its `i64` id, `i32` flags, title, content description, and its icon — an
//! `i32` kind, then an encoded image's bytes, `i32` length first, or a resource's package and name), and the close
//! action where the flags say there is one.

use kompoz_lifecycle::{PictureInPictureParams, RemoteAction, RemoteActionIcon};
use kompoz_ui::activity_window::{SystemBarsBehavior, SystemBarsType};

// The flags (KompozWindow.kt's).
pub const HAS_ASPECT: i32 = 1;
pub const HAS_EXPANDED: i32 = 2;
pub const HAS_HINT: i32 = 4;
pub const AUTO_ENTER_SET: i32 = 8;
pub const AUTO_ENTER: i32 = 16;
pub const SEAMLESS_SET: i32 = 32;
pub const SEAMLESS: i32 = 64;
pub const HAS_TITLE: i32 = 128;
pub const HAS_SUBTITLE: i32 = 256;
pub const HAS_CLOSE: i32 = 512;
pub const HAS_ACTIONS: i32 = 1024;
pub const ACTION_ENABLED: i32 = 1;
pub const ACTION_SHOWS_ICON: i32 = 2;
pub const ICON_DATA: i32 = 0;
pub const ICON_RESOURCE: i32 = 1;

fn int(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn string(out: &mut Vec<u8>, s: &str) {
    int(out, s.len() as i32);
    out.extend_from_slice(s.as_bytes());
}

fn action(out: &mut Vec<u8>, a: &RemoteAction) {
    out.extend_from_slice(&(a.id() as i64).to_be_bytes());
    let flags =
        if a.is_enabled() { ACTION_ENABLED } else { 0 } | if a.should_show_icon() { ACTION_SHOWS_ICON } else { 0 };
    int(out, flags);
    string(out, a.title());
    string(out, a.content_description());
    match a.icon() {
        RemoteActionIcon::Data(data) => {
            int(out, ICON_DATA);
            int(out, data.len() as i32);
            out.extend_from_slice(data);
        }
        RemoteActionIcon::Resource { package, name } => {
            int(out, ICON_RESOURCE);
            string(out, package);
            string(out, name);
        }
    }
}

/// The parameters as KompozWindow reads them.
pub fn encode_params(p: &PictureInPictureParams) -> Vec<u8> {
    let mut flags = 0;
    let mut set = |on: bool, flag: i32| {
        if on {
            flags |= flag;
        }
    };
    set(p.aspect_ratio().is_some(), HAS_ASPECT);
    set(p.expanded_aspect_ratio().is_some(), HAS_EXPANDED);
    set(p.source_rect_hint().is_some(), HAS_HINT);
    // (Android's defaults where the app set none: auto-enter off, seamless resize on — told as set either way)
    set(true, AUTO_ENTER_SET);
    set(p.is_auto_enter_enabled(), AUTO_ENTER);
    set(true, SEAMLESS_SET);
    set(p.is_seamless_resize_enabled(), SEAMLESS);
    set(p.title().is_some(), HAS_TITLE);
    set(p.subtitle().is_some(), HAS_SUBTITLE);
    set(p.close_action().is_some(), HAS_CLOSE);
    set(p.has_set_actions(), HAS_ACTIONS);
    let mut out = Vec::new();
    int(&mut out, flags);
    let ratio = |r: Option<kompoz_lifecycle::Rational>| r.map_or((0, 0), |r| (r.numerator(), r.denominator()));
    for (n, d) in [ratio(p.aspect_ratio()), ratio(p.expanded_aspect_ratio())] {
        int(&mut out, n);
        int(&mut out, d);
    }
    let hint = p.source_rect_hint().map_or([0; 4], |r| [r.left, r.top, r.right, r.bottom]);
    for v in hint {
        int(&mut out, v);
    }
    string(&mut out, p.title().unwrap_or(""));
    string(&mut out, p.subtitle().unwrap_or(""));
    int(&mut out, p.actions().len() as i32);
    for a in p.actions() {
        action(&mut out, a);
    }
    if let Some(close) = p.close_action() {
        action(&mut out, close);
    }
    out
}

/// The system bars' codes KompozWindow's `setSystemBarsHidden` takes: (0, 0) all shown.
pub fn system_bars_codes(hidden: Option<(SystemBarsType, SystemBarsBehavior)>) -> (i32, i32) {
    match hidden {
        None => (0, 0),
        Some((types, behavior)) => (
            match types {
                SystemBarsType::SystemBars => 1,
                SystemBarsType::StatusBars => 2,
                SystemBarsType::NavigationBars => 3,
            },
            match behavior {
                SystemBarsBehavior::ShowTransientBarsBySwipe => 0,
                SystemBarsBehavior::Default => 1,
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_graphics::IntRect;
    use kompoz_lifecycle::{PictureInPictureParamsBuilder, Rational};

    /// Reads the encoding back as KompozWindow.kt does.
    struct Reader<'a>(&'a [u8]);

    impl Reader<'_> {
        fn int(&mut self) -> i32 {
            let (v, rest) = self.0.split_at(4);
            self.0 = rest;
            i32::from_be_bytes(v.try_into().unwrap())
        }
        fn long(&mut self) -> i64 {
            let (v, rest) = self.0.split_at(8);
            self.0 = rest;
            i64::from_be_bytes(v.try_into().unwrap())
        }
        fn string(&mut self) -> String {
            let n = self.int() as usize;
            let (v, rest) = self.0.split_at(n);
            self.0 = rest;
            String::from_utf8(v.to_vec()).unwrap()
        }
    }

    #[test]
    fn parameters_are_encoded_as_kompoz_window_reads_them() {
        let play = RemoteAction(
            RemoteActionIcon::create_with_resource("android", "ic_media_pause"),
            "Duraklat",
            "Videoyu duraklat",
            || {},
        );
        play.set_should_show_icon(false);
        let close =
            RemoteAction(RemoteActionIcon::create_with_data(&[0x89, b'P', b'N', b'G'], 0, 4), "Kapat", "", || {});
        let p = PictureInPictureParamsBuilder()
            .set_aspect_ratio(Some(Rational(16, 9)))
            .set_source_rect_hint(Some(IntRect::new(0, 120, 1080, 728)))
            .set_auto_enter_enabled(true)
            .set_seamless_resize_enabled(false)
            .set_title(Some("Tatil".into()))
            .set_actions(vec![play.clone()])
            .set_close_action(Some(close.clone()))
            .build();
        let bytes = encode_params(&p);
        let mut r = Reader(&bytes);
        let flags = r.int();
        assert_eq!(
            flags,
            HAS_ASPECT | HAS_HINT | AUTO_ENTER_SET | AUTO_ENTER | SEAMLESS_SET | HAS_TITLE | HAS_CLOSE | HAS_ACTIONS
        );
        assert_eq!((r.int(), r.int(), r.int(), r.int()), (16, 9, 0, 0));
        assert_eq!([r.int(), r.int(), r.int(), r.int()], [0, 120, 1080, 728]);
        assert_eq!((r.string(), r.string()), ("Tatil".to_string(), String::new()));
        assert_eq!(r.int(), 1);
        assert_eq!(r.long(), play.id() as i64);
        assert_eq!(r.int(), ACTION_ENABLED);
        assert_eq!((r.string(), r.string()), ("Duraklat".to_string(), "Videoyu duraklat".to_string()));
        assert_eq!(r.int(), ICON_RESOURCE);
        assert_eq!((r.string(), r.string()), ("android".to_string(), "ic_media_pause".to_string()));
        assert_eq!(r.long(), close.id() as i64);
        assert_eq!(r.int(), ACTION_ENABLED | ACTION_SHOWS_ICON);
        assert_eq!((r.string(), r.string()), ("Kapat".to_string(), String::new()));
        assert_eq!(r.int(), ICON_DATA);
        assert_eq!(r.int(), 4);
        assert_eq!(r.0, [0x89, b'P', b'N', b'G']);
        // Nothing set: Android's defaults told, no actions set.
        let mut r = Reader(&encode_params(&PictureInPictureParamsBuilder().build()));
        assert_eq!(r.int(), AUTO_ENTER_SET | SEAMLESS_SET | SEAMLESS);
    }

    #[test]
    fn system_bars_are_told_by_their_codes() {
        assert_eq!(system_bars_codes(None), (0, 0));
        assert_eq!(
            system_bars_codes(Some((SystemBarsType::SystemBars, SystemBarsBehavior::ShowTransientBarsBySwipe))),
            (1, 0)
        );
        assert_eq!(system_bars_codes(Some((SystemBarsType::StatusBars, SystemBarsBehavior::Default))), (2, 1));
        assert_eq!(system_bars_codes(Some((SystemBarsType::NavigationBars, SystemBarsBehavior::Default))), (3, 1));
    }
}
