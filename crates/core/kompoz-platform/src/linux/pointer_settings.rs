//! (stage 20) The mouse's settings a Linux desktop gives, as Compose's view configuration takes them (Windows'
//! platform reads `GetDoubleClickTime` and the like, Android's ViewConfiguration): the double click time (the double
//! tap's timeout), how far apart a double click's two clicks may be, the drag threshold (the touch slop), the text
//! cursor's blink.
//!
//! Where each desktop keeps them, as its own toolkit reads them:
//! - KDE Plasma (`XDG_CURRENT_DESKTOP` has `KDE`): kdeglobals' `[KDE]` group, `DoubleClickInterval`, `StartDragDist`,
//!   `CursorBlinkRate` (a whole blink, on and off; 0: none), as Qt's KDE platform theme reads them — the user's file
//!   over the system's (`$XDG_CONFIG_DIRS`), Qt's defaults (400 ms, 10 px, 1000 ms) for a key not there; followed as
//!   KConfig writes the file anew ([`KdeGlobals`], inotify on the user's config directory).
//! - GNOME and the GTK desktops: GSettings' `org.gnome.desktop.peripherals.mouse` `double-click` and `drag-threshold`
//!   and `org.gnome.desktop.interface` `cursor-blink` and `cursor-blink-time`, through the settings portal (which
//!   serves them on GNOME, and on KDE as kde-gtk-config copies kdeglobals there): [`portal`](super::portal).
//! - On X11 the XSETTINGS manager's (gsd-xsettings, xfsettingsd, KDE's xsettingsd, LXQt's…): `Net/DoubleClickTime`,
//!   `Net/DoubleClickDistance`, `Net/DndDragThreshold`, `Net/CursorBlink`, `Net/CursorBlinkTime`, what GTK takes
//!   there before GSettings — read and followed by the X11 platform ([`parse_xsettings`]).
//!
//! Where none says, the double click time is 400 ms: GTK's (`gtk-double-click-time`), GSettings', Qt's and KDE's
//! default — the desktops' own, against Compose's fixed 300 ms (Compose for desktop's DefaultViewConfiguration
//! doesn't read the system's), which a person used to the desktop's 400 ms misses (two clicks 350 ms apart two
//! clicks); the rest Compose's.

use kompoz_graphics::{Density, Size};
use kompoz_ui::platform::ViewConfiguration;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The double click time where the desktop says none (GTK's, GSettings', Qt's and KDE's default), ms.
pub const DEFAULT_DOUBLE_CLICK_MS: u32 = 400;

/// The shortest double click time a desktop is taken at, ms: GNOME's and KDE's settings go no lower; a shorter one
/// (a value misread, or written by hand) would leave no double click at all — as none told, the next source's or
/// the default.
pub const MIN_DOUBLE_CLICK_MS: u32 = 100;

/// The longest double click time a desktop is taken at, ms (a longer one is this).
pub const MAX_DOUBLE_CLICK_MS: u32 = 5000;

/// The mouse's settings a desktop gives (none: it doesn't say). Lengths in the desktop's logical px (a dp at
/// scale 1); blink times a whole blink, on and off, as GTK and Qt give them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PointerSettings {
    /// The longest time between a double click's clicks, ms.
    pub double_click_ms: Option<u32>,
    /// How far apart a double click's clicks may be (each way), px.
    pub double_click_distance: Option<u32>,
    /// How far a press moves before it is a drag, px.
    pub drag_threshold: Option<u32>,
    /// Whether the text cursor blinks.
    pub cursor_blink: Option<bool>,
    /// A whole blink of the text cursor (on, then off), ms.
    pub cursor_blink_ms: Option<u32>,
}

impl PointerSettings {
    /// These, `other`'s where these say none.
    pub fn or(self, other: PointerSettings) -> PointerSettings {
        PointerSettings {
            double_click_ms: self.double_click_ms.or(other.double_click_ms),
            double_click_distance: self.double_click_distance.or(other.double_click_distance),
            drag_threshold: self.drag_threshold.or(other.drag_threshold),
            cursor_blink: self.cursor_blink.or(other.cursor_blink),
            cursor_blink_ms: self.cursor_blink_ms.or(other.cursor_blink_ms),
        }
    }

    /// KDE's, Qt's defaults (its platform theme's for a kdeglobals key not there).
    pub const KDE_DEFAULTS: PointerSettings = PointerSettings {
        double_click_ms: Some(400),
        double_click_distance: None,
        drag_threshold: Some(10),
        cursor_blink: Some(true),
        cursor_blink_ms: Some(1000),
    };

    /// What the desktop gives, from its sources: on KDE (`kde`) kdeglobals' (`kdeglobals`: none where the file
    /// couldn't be read), Qt's defaults for a key not there; elsewhere (and on a KDE whose kdeglobals can't be read)
    /// the XSETTINGS manager's (`xsettings`, X11), then GSettings' through the portal (`portal`). A double click time
    /// under [`MIN_DOUBLE_CLICK_MS`] is taken as none told (the next source's).
    pub fn of_desktop(
        kde: bool,
        kdeglobals: Option<PointerSettings>,
        xsettings: Option<PointerSettings>,
        portal: PointerSettings,
    ) -> PointerSettings {
        let (kdeglobals, xsettings, portal) =
            (kdeglobals.map(PointerSettings::usable), xsettings.map(PointerSettings::usable), portal.usable());
        match kdeglobals {
            Some(k) if kde => k.or(PointerSettings::KDE_DEFAULTS),
            _ => {
                let others = xsettings.unwrap_or_default().or(portal);
                if kde { others.or(PointerSettings::KDE_DEFAULTS) } else { others }
            }
        }
    }

    /// These without a double click time too short to be one (under [`MIN_DOUBLE_CLICK_MS`]: as none told).
    pub fn usable(self) -> PointerSettings {
        PointerSettings { double_click_ms: self.double_click_ms.filter(|&ms| ms >= MIN_DOUBLE_CLICK_MS), ..self }
    }

    /// The view configuration at `scale` px per dp: the double tap's timeout the double click time (400 ms where
    /// none is told, or one too short; at most [`MAX_DOUBLE_CLICK_MS`]), its area the double click distance each way,
    /// the touch slop the drag threshold, the cursor's blink half a blink (none where it doesn't blink); the rest
    /// Compose's at that density.
    pub fn view_configuration(&self, scale: f32) -> ViewConfiguration {
        let base = ViewConfiguration::for_density(Density::new(scale.max(0.1), 1.0));
        let ms = self.usable().double_click_ms.unwrap_or(DEFAULT_DOUBLE_CLICK_MS).min(MAX_DOUBLE_CLICK_MS);
        let double_tap = Duration::from_millis(u64::from(ms));
        let px = |v: u32| v as f32 * scale;
        ViewConfiguration {
            double_tap_timeout: double_tap,
            double_tap_min_time: base.double_tap_min_time.min(double_tap),
            touch_slop: self.drag_threshold.map_or(base.touch_slop, |d| px(d).max(1.0)),
            double_click_area: self.double_click_distance.map(|d| Size::new(px(d * 2), px(d * 2))),
            cursor_blink_interval: match (self.cursor_blink, self.cursor_blink_ms) {
                (Some(false), _) | (_, Some(0)) => None,
                (_, Some(ms)) => Some(Duration::from_millis(u64::from(ms.min(20_000) / 2).max(50))),
                (_, None) => base.cursor_blink_interval,
            },
            ..base
        }
    }
}

/// Whether the desktop is KDE Plasma (`XDG_CURRENT_DESKTOP` names it, as Qt picks its KDE platform theme by).
pub fn kde_desktop(current_desktop: &str) -> bool {
    current_desktop.split(':').any(|d| d.eq_ignore_ascii_case("KDE"))
}

// ---------------------------------------------------------------------------------------------------------------
// kdeglobals

/// kdeglobals' `[KDE]` group's settings in `text` (KConfig's INI: `[Group]` lines, `Key=Value`, a key's `[$i]`
/// and the like after its name, `#` comments); none for a key not there or not a number.
pub fn parse_kdeglobals(text: &str) -> PointerSettings {
    let mut settings = PointerSettings::default();
    let mut in_kde = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            // (`[KDE]` alone: a nested group `[KDE][Other]` is another)
            in_kde = line == "[KDE]" || line.strip_prefix("[KDE]").is_some_and(|rest| rest.starts_with("[$"));
            continue;
        }
        if !in_kde {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        // (a key's options, `Key[$i]`; a localized one, `Key[tr]`, isn't the key)
        let key = match key.find('[') {
            Some(at) if key[at..].starts_with("[$") => &key[..at],
            Some(_) => continue,
            None => key,
        };
        let number = value.trim().parse::<i64>().ok().filter(|v| *v >= 0).map(|v| v.min(u32::MAX as i64) as u32);
        match key {
            "DoubleClickInterval" => settings.double_click_ms = number.filter(|&v| v > 0),
            "StartDragDist" => settings.drag_threshold = number,
            "CursorBlinkRate" => {
                settings.cursor_blink_ms = number;
                settings.cursor_blink = number.map(|v| v > 0);
            }
            _ => {}
        }
    }
    settings
}

/// The kdeglobals files, the most important last: `$XDG_CONFIG_DIRS`' (`/etc/xdg` without it), then the user's
/// (`config_home`).
pub fn kdeglobals_files(config_home: &Path, config_dirs: &str) -> Vec<PathBuf> {
    let dirs: Vec<&str> = config_dirs.split(':').filter(|d| !d.is_empty()).collect();
    let dirs = if dirs.is_empty() { vec!["/etc/xdg"] } else { dirs };
    let mut files: Vec<PathBuf> = dirs.iter().rev().map(|d| Path::new(d).join("kdeglobals")).collect();
    files.push(config_home.join("kdeglobals"));
    files
}

/// What the kdeglobals `files` say (the later over the earlier); none where none of them could be read.
pub fn read_kdeglobals(files: &[PathBuf]) -> Option<PointerSettings> {
    let mut read = None::<PointerSettings>;
    for file in files {
        if let Ok(text) = std::fs::read_to_string(file) {
            read = Some(parse_kdeglobals(&text).or(read.unwrap_or_default()));
        }
    }
    read
}

/// The user's config directory (`$XDG_CONFIG_HOME`, else `~/.config`).
pub fn config_home() -> Option<PathBuf> {
    match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|home| PathBuf::from(home).join(".config")),
    }
}

pub use watch::KdeGlobals;

mod watch {
    use super::super::desktop::Notify;
    use super::super::sys::{self, PollFd};
    use super::{PointerSettings, read_kdeglobals};
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::{AsFd, AsRawFd, OwnedFd};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;
    use std::time::Duration;

    /// kdeglobals' settings, read now and again as KConfig writes the user's file anew (inotify on its directory: it
    /// writes a new file and moves it in), on a thread of its own that notifies as they change.
    pub struct KdeGlobals {
        settings: Arc<Mutex<Option<PointerSettings>>>,
        /// What wakes the thread to stop (an eventfd), and the thread.
        thread: Option<(Arc<OwnedFd>, JoinHandle<()>)>,
    }

    impl KdeGlobals {
        /// Reads `files` (the most important last: the user's, in `config_home`, followed) and follows them;
        /// `notify` is called on the thread as what they say changes.
        pub fn new(config_home: PathBuf, files: Vec<PathBuf>, notify: Notify) -> KdeGlobals {
            let settings = Arc::new(Mutex::new(read_kdeglobals(&files)));
            let thread = (|| {
                let inotify = sys::inotify().ok()?;
                let mask = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_CREATE | libc::IN_DELETE;
                sys::inotify_add_watch(inotify.as_fd(), &config_home, mask).ok()?;
                let stop = Arc::new(sys::eventfd().ok()?);
                let (shared, wake) = (settings.clone(), stop.clone());
                let thread = std::thread::Builder::new()
                    .name("kompoz-kdeglobals".into())
                    .spawn(move || run(&shared, File::from(inotify), &wake, &files, &notify))
                    .ok()?;
                Some((stop, thread))
            })();
            KdeGlobals { settings, thread }
        }

        /// What they say now (none: none could be read).
        pub fn settings(&self) -> Option<PointerSettings> {
            *self.settings.lock().unwrap_or_else(|e| e.into_inner())
        }

        /// Whether they are followed.
        pub fn listening(&self) -> bool {
            self.thread.as_ref().is_some_and(|(_, t)| !t.is_finished())
        }
    }

    impl Drop for KdeGlobals {
        fn drop(&mut self) {
            if let Some((stop, thread)) = self.thread.take() {
                let _ = sys::eventfd_write(stop.as_fd(), 1);
                let _ = thread.join();
            }
        }
    }

    fn run(
        shared: &Mutex<Option<PointerSettings>>,
        mut inotify: File,
        stop: &OwnedFd,
        files: &[PathBuf],
        notify: &Notify,
    ) {
        let user_file = files.last().and_then(|f| f.file_name()).map(|n| n.to_os_string()).unwrap_or_default();
        loop {
            let mut fds = [PollFd::readable(stop.as_raw_fd()), PollFd::readable(inotify.as_raw_fd())];
            if sys::poll(&mut fds, None).is_err() || fds[0].ready {
                return;
            }
            if !fds[1].ready || !written(&mut inotify, Path::new(&user_file)) {
                continue;
            }
            // (the rest of a change written in steps; stopping meanwhile ends the wait)
            let mut fds = [PollFd::readable(stop.as_raw_fd())];
            if sys::poll(&mut fds, Some(Duration::from_millis(50))).is_ok_and(|n| n > 0) {
                return;
            }
            written(&mut inotify, Path::new(&user_file));
            let now = read_kdeglobals(files);
            let mut settings = shared.lock().unwrap_or_else(|e| e.into_inner());
            if *settings != now {
                *settings = now;
                drop(settings);
                notify();
            }
        }
    }

    /// Whether the events read name the file `name` (other files in the directory are not).
    fn written(inotify: &mut File, name: &Path) -> bool {
        let name = name.as_os_str().as_encoded_bytes();
        let mut ours = false;
        let mut buf = [0u8; 4096];
        while let Ok(n) = inotify.read(&mut buf) {
            if n == 0 {
                break;
            }
            // struct inotify_event: wd (i32), mask, cookie, len (u32s), then the name, NUL-padded to len.
            let mut at = 0;
            while at + 16 <= n {
                let len = u32::from_ne_bytes(buf[at + 12..at + 16].try_into().expect("4 bytes")) as usize;
                let named = &buf[at + 16..(at + 16 + len).min(n)];
                let named = &named[..named.iter().position(|&b| b == 0).unwrap_or(named.len())];
                ours |= named == name;
                at += 16 + len;
            }
        }
        ours
    }
}

// ---------------------------------------------------------------------------------------------------------------
// XSETTINGS

/// The settings in an XSETTINGS manager's `_XSETTINGS_SETTINGS` property (the XSETTINGS specification's format: its
/// byte order, a serial, the settings — each its type, name, serial and value, padded to 4 bytes); none where it
/// isn't that.
pub fn parse_xsettings(bytes: &[u8]) -> Option<PointerSettings> {
    let big = match *bytes.first()? {
        0 => false, // LSBFirst
        1 => true,  // MSBFirst
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b: [u8; 2] = bytes.get(at..at + 2)?.try_into().ok()?;
        Some(if big { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) })
    };
    let pad = |n: usize| (n + 3) & !3;
    let count = u32_at(8)?;
    let mut settings = PointerSettings::default();
    let mut at = 12;
    for _ in 0..count {
        let kind = *bytes.get(at)?;
        let name_len = usize::from(u16_at(at + 2)?);
        let name = bytes.get(at + 4..at + 4 + name_len)?;
        at += 4 + pad(name_len) + 4; // (the name, then the setting's last-change serial)
        let int = match kind {
            0 => {
                let v = u32_at(at)? as i32;
                at += 4;
                Some(v)
            }
            1 => {
                let len = u32_at(at)? as usize;
                at += 4 + pad(len);
                bytes.get(..at)?;
                None
            }
            2 => {
                at += 8;
                None
            }
            _ => return None,
        };
        let Some(v) = int else { continue };
        let positive = (v > 0).then_some(v as u32);
        match name {
            b"Net/DoubleClickTime" => settings.double_click_ms = positive,
            b"Net/DoubleClickDistance" => settings.double_click_distance = (v >= 0).then_some(v as u32),
            b"Net/DndDragThreshold" => settings.drag_threshold = (v >= 0).then_some(v as u32),
            b"Net/CursorBlink" => settings.cursor_blink = Some(v != 0),
            b"Net/CursorBlinkTime" => settings.cursor_blink_ms = positive,
            _ => {}
        }
    }
    Some(settings)
}

#[cfg(test)]
/// An XSETTINGS property of `settings` (name, an int or a string), in `big`-endian order or little.
pub(crate) fn xsettings(big: bool, settings: &[(&str, Result<i32, &str>)]) -> Vec<u8> {
    let u16b = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let u32b = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let padded = |out: &mut Vec<u8>, b: &[u8]| {
        out.extend_from_slice(b);
        out.resize(out.len() + (4 - b.len() % 4) % 4, 0);
    };
    let mut out = vec![u8::from(big), 0, 0, 0];
    out.extend(u32b(7)); // (the manager's serial)
    out.extend(u32b(settings.len() as u32));
    for (name, value) in settings {
        out.push(if value.is_ok() { 0 } else { 1 });
        out.push(0);
        out.extend(u16b(name.len() as u16));
        padded(&mut out, name.as_bytes());
        out.extend(u32b(3)); // (its last change's serial)
        match value {
            Ok(v) => out.extend(u32b(*v as u32)),
            Err(s) => {
                out.extend(u32b(s.len() as u32));
                padded(&mut out, s.as_bytes());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn kdeglobals_kde_group_is_read() {
        let text = "[General]\nDoubleClickInterval=900\n\n[KDE]\nAnimationDurationFactor=0.25\n\
                    DoubleClickInterval = 550\nStartDragDist[$i]=14\nCursorBlinkRate[tr]=5\n# CursorBlinkRate=1\n\
                    [KDE][Other]\nCursorBlinkRate=0\n";
        let s = parse_kdeglobals(text);
        assert_eq!(s.double_click_ms, Some(550), "the [KDE] group's, not [General]'s");
        assert_eq!(s.drag_threshold, Some(14), "a key's [$i] option");
        assert_eq!((s.cursor_blink, s.cursor_blink_ms), (None, None), "neither a localized key nor a nested group");
        let off = parse_kdeglobals("[KDE]\nCursorBlinkRate=0\nDoubleClickInterval=abc\n");
        assert_eq!((off.cursor_blink, off.cursor_blink_ms, off.double_click_ms), (Some(false), Some(0), None));
        // The user's file over the system's, the system's where the user's says none; none where none is there.
        let dir = TestDir::new("kdeglobals-read");
        let (system, user) = (dir.join("xdg"), dir.join("home"));
        std::fs::create_dir_all(&system).unwrap();
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(system.join("kdeglobals"), "[KDE]\nDoubleClickInterval=600\nStartDragDist=20\n").unwrap();
        std::fs::write(user.join("kdeglobals"), "[KDE]\nDoubleClickInterval=300\n").unwrap();
        let files = kdeglobals_files(&user, system.to_str().unwrap());
        assert_eq!(files, [system.join("kdeglobals"), user.join("kdeglobals")]);
        let s = read_kdeglobals(&files).expect("read");
        assert_eq!((s.double_click_ms, s.drag_threshold), (Some(300), Some(20)));
        assert_eq!(read_kdeglobals(&[dir.join("none")]), None);
        assert_eq!(kdeglobals_files(&user, ""), [PathBuf::from("/etc/xdg/kdeglobals"), user.join("kdeglobals")]);
    }

    #[test]
    fn xsettings_are_read_in_either_byte_order() {
        for big in [false, true] {
            let bytes = xsettings(
                big,
                &[
                    ("Gtk/FontName", Err("Noto Sans,  10")),
                    ("Net/DoubleClickTime", Ok(450)),
                    ("Net/ThemeName", Err("Adwaita")),
                    ("Net/DoubleClickDistance", Ok(6)),
                    ("Net/DndDragThreshold", Ok(9)),
                    ("Net/CursorBlink", Ok(0)),
                    ("Net/CursorBlinkTime", Ok(1200)),
                ],
            );
            let s = parse_xsettings(&bytes).expect("an XSETTINGS property");
            assert_eq!(
                s,
                PointerSettings {
                    double_click_ms: Some(450),
                    double_click_distance: Some(6),
                    drag_threshold: Some(9),
                    cursor_blink: Some(false),
                    cursor_blink_ms: Some(1200),
                },
                "big-endian: {big}"
            );
            assert_eq!(parse_xsettings(&bytes[..bytes.len() - 2]), None, "cut short");
        }
        assert_eq!(parse_xsettings(&xsettings(false, &[])), Some(PointerSettings::default()));
        assert_eq!(parse_xsettings(&[2, 0, 0, 0]), None);
        assert_eq!(parse_xsettings(&[]), None);
    }

    #[test]
    fn the_desktops_sources_in_their_order() {
        let kdeglobals = PointerSettings { double_click_ms: Some(700), ..Default::default() };
        let xsettings = PointerSettings { double_click_ms: Some(500), drag_threshold: Some(4), ..Default::default() };
        let portal = PointerSettings { double_click_ms: Some(600), cursor_blink_ms: Some(1200), ..Default::default() };
        // KDE: kdeglobals', Qt's defaults for the rest (not GTK's copies).
        let kde = PointerSettings::of_desktop(true, Some(kdeglobals), Some(xsettings), portal);
        assert_eq!((kde.double_click_ms, kde.drag_threshold, kde.cursor_blink_ms), (Some(700), Some(10), Some(1000)));
        // A KDE whose kdeglobals can't be read: the others, then Qt's defaults.
        let kde = PointerSettings::of_desktop(true, None, None, portal);
        assert_eq!((kde.double_click_ms, kde.drag_threshold), (Some(600), Some(10)));
        // Elsewhere: XSETTINGS, then GSettings (kdeglobals left alone).
        let other = PointerSettings::of_desktop(false, Some(kdeglobals), Some(xsettings), portal);
        assert_eq!(
            (other.double_click_ms, other.drag_threshold, other.cursor_blink_ms),
            (Some(500), Some(4), Some(1200))
        );
        assert_eq!(
            PointerSettings::of_desktop(false, None, None, PointerSettings::default()),
            PointerSettings::default()
        );
        assert!(kde_desktop("KDE") && kde_desktop("ubuntu:KDE") && !kde_desktop("GNOME") && !kde_desktop(""));
    }

    #[test]
    fn the_settings_are_the_view_configuration() {
        // None told: the desktops' 400 ms, Compose's slop and blink at the scale.
        let c = PointerSettings::default().view_configuration(2.0);
        assert_eq!(c.double_tap_timeout_millis(), 400);
        let base = ViewConfiguration::for_density(Density::new(2.0, 1.0));
        assert_eq!(
            (c.touch_slop, c.double_click_area, c.cursor_blink_interval),
            (base.touch_slop, None, base.cursor_blink_interval)
        );
        let s = PointerSettings {
            double_click_ms: Some(550),
            double_click_distance: Some(5),
            drag_threshold: Some(8),
            cursor_blink: Some(true),
            cursor_blink_ms: Some(1200),
        };
        let c = s.view_configuration(1.5);
        assert_eq!(c.double_tap_timeout, Duration::from_millis(550));
        assert_eq!(c.double_tap_min_time, ViewConfiguration::default().double_tap_min_time);
        assert_eq!(c.touch_slop, 12.0);
        assert_eq!(c.double_click_area, Some(Size::new(15.0, 15.0)));
        assert_eq!(c.cursor_blink_interval, Some(Duration::from_millis(600)), "half a blink");
        assert_eq!(c.long_press_timeout, ViewConfiguration::default().long_press_timeout);
        let off = PointerSettings { cursor_blink: Some(false), cursor_blink_ms: Some(1200), ..Default::default() };
        assert_eq!(off.view_configuration(1.0).cursor_blink_interval, None);
        // Too short to be a double click time (a value misread): the default; too long: at most 5 s.
        for ms in [1, 20, 99] {
            let short = PointerSettings { double_click_ms: Some(ms), ..Default::default() }.view_configuration(1.0);
            assert_eq!((short.double_tap_timeout_millis(), short.double_tap_min_time_millis()), (400, 40), "{ms} ms");
        }
        let shortest = PointerSettings { double_click_ms: Some(100), ..Default::default() }.view_configuration(1.0);
        assert_eq!(shortest.double_tap_timeout_millis(), 100);
        let long = PointerSettings { double_click_ms: Some(60_000), ..Default::default() };
        assert_eq!(long.view_configuration(1.0).double_tap_timeout_millis(), 5000);
    }

    /// (stage 20) The Yurt desktop (`XDG_CURRENT_DESKTOP=Yurt`: cosmic-comp, no kdeglobals, no XSETTINGS on
    /// Wayland, GSettings through xdg-desktop-portal-gtk): not KDE, GSettings' double click time; one too short in a
    /// source (a misread value) the next one's, the default where none is left.
    #[test]
    fn yurt_takes_gsettings_and_leaves_out_a_double_click_time_too_short() {
        assert!(!kde_desktop("Yurt"));
        let gsettings = PointerSettings { double_click_ms: Some(400), drag_threshold: Some(8), ..Default::default() };
        let s = PointerSettings::of_desktop(kde_desktop("Yurt"), None, None, gsettings);
        assert_eq!(s.view_configuration(1.0).double_tap_timeout_millis(), 400);
        let tiny = PointerSettings { double_click_ms: Some(4), ..Default::default() };
        let s = PointerSettings::of_desktop(false, None, Some(tiny), gsettings);
        assert_eq!(s.double_click_ms, Some(400), "XSETTINGS' 4 ms left out: GSettings'");
        let s = PointerSettings::of_desktop(false, None, None, tiny);
        assert_eq!((s.double_click_ms, s.view_configuration(1.0).double_tap_timeout_millis()), (None, 400));
    }

    #[test]
    fn kdeglobals_written_anew_is_told() {
        let dir = TestDir::new("kdeglobals-watch");
        let file = dir.join("kdeglobals");
        std::fs::write(&file, "[KDE]\nDoubleClickInterval=400\n").unwrap();
        let (told, heard) = std::sync::mpsc::channel();
        let watch =
            KdeGlobals::new(dir.to_path_buf(), vec![file.clone()], std::sync::Arc::new(move || _ = told.send(())));
        assert!(watch.listening());
        assert_eq!(watch.settings().and_then(|s| s.double_click_ms), Some(400));
        // Another file in the directory: nothing told.
        std::fs::write(dir.join("other"), "x").unwrap();
        assert!(heard.recv_timeout(Duration::from_millis(100)).is_err(), "another file isn't kdeglobals");
        // KConfig's way: a new file moved in. (The event comes at once; the bound is only for a machine under load.)
        let new = dir.join("kdeglobals.new");
        std::fs::write(&new, "[KDE]\nDoubleClickInterval=650\n").unwrap();
        std::fs::rename(&new, &file).unwrap();
        heard.recv_timeout(Duration::from_secs(60)).expect("the new kdeglobals told");
        assert_eq!(watch.settings().and_then(|s| s.double_click_ms), Some(650));
        assert!(heard.recv_timeout(Duration::from_millis(100)).is_err(), "told once");
        drop(watch);
    }
}
