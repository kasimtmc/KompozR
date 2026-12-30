//! The wallpaper's own colors on Linux desktops, the way Android 12 takes them from the wallpaper: the
//! wallpaper found (KDE Plasma's, GNOME's and the desktops' that keep its
//! settings, Cinnamon's, MATE's, Xfce's), decoded small and its palette picked
//! ([`DynamicTonalPalette::from_image`], what Windows' backend shares: [`palette`](crate::palette)) on
//! a thread of its own, and again whenever it changes — told by inotify when the desktop's settings files are
//! written, moved in, deleted or moved away (their directories too, watched again where they are made again), looked
//! at again every 30 seconds (a picture replaced in place); it notifies as each palette comes. A
//! palette is worked out on a thread of its own again, which stopping (the app quitting) never waits for. (Stage 20
//! U2: the core's desktop services' until then.)
//!
//! Yurt is the one desktop whose wallpaper's color is its own setting, for every app alike: its Kilim (the program
//! drawing the wallpaper, a KompozR app) works the palette out with this library ([`palette_of`]) and writes it, with
//! where it comes from, in a palette file ([`yurt_palette_file`]: `$XDG_CONFIG_HOME/yurt/kilim-palet.toml`, the
//! format [`palette`](crate::palette)'s); on Yurt the apps read that file, followed as Kilim writes it again, and no
//! picture is decoded. A file not there, unreadable or not of the format is no palette.

use crate::palette::{PaletteSource, PaletteWork, WallpaperPalette, read_palette_file, report_unusable};
use crate::{Notify, WallpaperSource};
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_platform_sys::unix::sys::{self, PollFd};
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

/// The settings files whose writing or deleting may change the wallpaper (KDE's, its activities', dconf's, Xfce's,
/// the palette file Yurt's Kilim writes), and the directories they are in ([`settings_dirs`]: made after the watch
/// started, or deleted and made again, watched from then on).
const SETTINGS_NAMES: [&str; 10] = [
    "plasma-org.kde.plasma.desktop-appletsrc",
    "kactivitymanagerdrc",
    "user",
    "xfce4-desktop.xml",
    YURT_PALETTE_FILE,
    DCONF_DIR,
    XFCE_DIRS[0],
    XFCE_DIRS[1],
    XFCE_DIRS[2],
    YURT_CONFIG_DIR,
];

/// The inotify events that say a settings file was written whole or moved in (as KConfig, dconf and the others
/// write theirs), deleted or moved away, or a settings directory made, deleted or moved; and that a watched directory
/// itself was deleted or moved away.
const SETTINGS_EVENTS: u32 = libc::IN_CLOSE_WRITE
    | libc::IN_MOVED_TO
    | libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MOVED_FROM
    | libc::IN_DELETE_SELF
    | libc::IN_MOVE_SELF;

/// The events watched in a directory on the way to a settings directory (Xfce's `xfce4/xfconf`): directories made,
/// deleted or moved in it, and it deleted or moved away (no file written there counts).
const PATH_EVENTS: u32 = libc::IN_CREATE
    | libc::IN_MOVED_TO
    | libc::IN_DELETE
    | libc::IN_MOVED_FROM
    | libc::IN_DELETE_SELF
    | libc::IN_MOVE_SELF
    | libc::IN_ONLYDIR;

/// The events that say a watched directory itself went away (deleted, or moved: its watch stopped, to be added again
/// where a directory of its name is there again).
const SELF_EVENTS: u32 = libc::IN_DELETE_SELF | libc::IN_MOVE_SELF;

/// dconf's settings directory in `$XDG_CONFIG_HOME` (its `user` file).
const DCONF_DIR: &str = "dconf";

/// Xfce's settings directory in `$XDG_CONFIG_HOME`, as its path's parts (its `xfce4-desktop.xml`).
const XFCE_DIRS: [&str; 3] = ["xfce4", "xfconf", "xfce-perchannel-xml"];

/// The Yurt desktop, as `XDG_CURRENT_DESKTOP` names it.
const YURT_DESKTOP: &str = "Yurt";

/// Yurt's settings directory in `$XDG_CONFIG_HOME`.
const YURT_CONFIG_DIR: &str = "yurt";

/// The palette file Kilim, the program drawing Yurt's wallpaper, writes in [`YURT_CONFIG_DIR`].
const YURT_PALETTE_FILE: &str = "kilim-palet.toml";

/// Where the desktop keeps its settings, and which desktop it is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WallpaperOptions {
    /// `$XDG_CONFIG_HOME` (else `~/.config`).
    pub config_home: PathBuf,
    /// `$XDG_CURRENT_DESKTOP` ("KDE", "GNOME", "ubuntu:GNOME").
    pub desktop: String,
    /// Not `KOMPOZ_NO_WALLPAPER_COLORS`.
    pub enabled: bool,
}

impl WallpaperOptions {
    pub fn from_env() -> WallpaperOptions {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let config_home = var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(var("HOME").unwrap_or_default()).join(".config"));
        WallpaperOptions {
            config_home,
            desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
            enabled: std::env::var_os("KOMPOZ_NO_WALLPAPER_COLORS").is_none(),
        }
    }
}

/// A path from a `file://` URI (or a path as it is), `%XX` decoded.
fn path_from_uri(s: &str) -> String {
    let s = s.strip_prefix("file://").unwrap_or(s);
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A command's output, trimmed; empty if it couldn't run.
fn command_output(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// A gsettings key's value as a path (its quotes and `file://` taken off); empty if it has none.
fn gsetting(schema: &str, key: &str) -> String {
    let v = command_output("gsettings", &["get", schema, key]);
    let v = v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')).unwrap_or(&v);
    if v.is_empty() { String::new() } else { path_from_uri(v) }
}

fn xfce_wallpaper() -> String {
    let properties = command_output("xfconf-query", &["-c", "xfce4-desktop", "-l"]);
    properties
        .lines()
        .find(|line| line.ends_with("/last-image"))
        .map(|line| command_output("xfconf-query", &["-c", "xfce4-desktop", "-p", line]))
        .unwrap_or_default()
}

/// A directory's files' names, sorted.
fn list_dir(dir: &str) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().is_file())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// The area a KDE package's picture's name says ("5120x2880.png"): 0 if it says none.
fn named_area(file: &str) -> i64 {
    let stem = Path::new(file).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let n = digits(&stem);
    let Some(rest) = stem[n..].strip_prefix('x') else { return 0 };
    let m = digits(rest);
    match (stem[..n].parse::<i64>(), rest[..m].parse::<i64>()) {
        (Ok(w), Ok(h)) => w * h,
        _ => 0,
    }
}

/// A KDE wallpaper package's picture (/usr/share/wallpapers/Next/): the biggest in contents/images
/// (images_dark for the dark theme, where it has one), by the WxH its name says.
fn package_image(dir: &str, dark: bool, read_dir: &dyn Fn(&str) -> Vec<String>) -> Option<String> {
    let subs: &[&str] = if dark { &["/contents/images_dark", "/contents/images"] } else { &["/contents/images"] };
    for sub in subs {
        let mut best: Option<(i64, String)> = None;
        for f in read_dir(&format!("{dir}{sub}")) {
            let area = named_area(&f);
            if best.as_ref().is_none_or(|(b, _)| area > *b) {
                best = Some((area, f));
            }
        }
        if let Some((_, file)) = best {
            return Some(format!("{dir}{sub}/{file}"));
        }
    }
    None
}

/// Where KDE Plasma's wallpaper is, as `config` (the text of plasma-org.kde.plasma.desktop-appletsrc) says, for
/// the dark theme or the light one: the desktop (not a panel) of the first screen, in `activity` (the current one's
/// id, or empty), showing a picture; a package's best picture. A desktop whose picture isn't there (a file moved or
/// deleted, a package without pictures) is passed over for the next best one; none if no desktop shows a picture
/// that is there. Panels never count: Plasma shows the desktop's picture, not a panel's (whose wallpaper settings
/// are kept but never shown). `read_dir` lists a directory's files; `is_file` says whether a path is a file.
pub fn kde_wallpaper_from_config(
    config: &str,
    activity: &str,
    dark: bool,
    read_dir: &dyn Fn(&str) -> Vec<String>,
    is_file: &dyn Fn(&str) -> bool,
) -> Option<String> {
    // [Containments][N] has the desktop's activity, screen, location and wallpaper plugin;
    // [Containments][N][Wallpaper][org.kde.image][General] its Image.
    #[derive(Default)]
    struct Containment {
        keys: std::collections::HashMap<String, String>,
        image: String,
    }
    let mut containments: std::collections::BTreeMap<String, Containment> = Default::default();
    let mut section: Option<String> = None;
    let mut image_section = false;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            section = None;
            image_section = false;
            let Some(rest) = line.strip_prefix("[Containments][") else { continue };
            let Some(close) = rest.find(']') else { continue };
            let (id, rest) = (&rest[..close], &rest[close + 1..]);
            if rest.is_empty() {
                section = Some(id.to_string());
            } else if rest == "[Wallpaper][org.kde.image][General]" {
                section = Some(id.to_string());
                image_section = true;
            }
            continue;
        }
        let (Some(id), Some((key, value))) = (&section, line.split_once('=')) else { continue };
        let c = containments.entry(id.clone()).or_default();
        if image_section {
            if key == "Image" {
                c.image = value.to_string();
            }
        } else {
            c.keys.insert(key.to_string(), value.to_string());
        }
    }
    let key = |c: &Containment, k: &str| c.keys.get(k).cloned().unwrap_or_default();
    let mut ranked: Vec<(i32, &str)> = Vec::new();
    for c in containments.values() {
        if c.image.is_empty() || key(c, "wallpaperplugin") != "org.kde.image" {
            continue;
        }
        let location = key(c, "location");
        if !location.is_empty() && location != "0" {
            continue; // a panel's
        }
        let score = if key(c, "lastScreen") == "0" { 2 } else { 0 }
            + if !activity.is_empty() && key(c, "activityId") == activity { 1 } else { 0 };
        ranked.push((score, &c.image));
    }
    // The best first; among equals the config's order (a stable sort).
    ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    ranked.into_iter().find_map(|(_, image)| {
        let mut path = path_from_uri(image);
        if path.ends_with('/') {
            path.pop();
        }
        package_image(&path, dark, read_dir).or_else(|| is_file(&path).then_some(path))
    })
}

/// Where Yurt's palette file is under `config_home` (`$XDG_CONFIG_HOME`): `yurt/kilim-palet.toml`.
fn yurt_palette_file_in(config_home: &Path) -> PathBuf {
    config_home.join(YURT_CONFIG_DIR).join(YURT_PALETTE_FILE)
}

/// Where Yurt's palette file is, as the environment says: `$XDG_CONFIG_HOME/yurt/kilim-palet.toml` (else
/// `~/.config/yurt/kilim-palet.toml`). What Yurt's Kilim writes ([`write_palette_file`](crate::palette::write_palette_file))
/// and this library reads on Yurt: the wallpaper's palette and where it comes from (the module's docs).
pub fn yurt_palette_file() -> PathBuf {
    yurt_palette_file_in(&WallpaperOptions::from_env().config_home)
}

/// Whether `XDG_CURRENT_DESKTOP`'s value (a list split by `:`) names `name`, its case aside.
fn desktop_names(desktops: &str, name: &str) -> bool {
    desktops.split(':').any(|d| d.trim().eq_ignore_ascii_case(name))
}

/// The directories watched for the desktop's settings files, and the events watched in each: `$XDG_CONFIG_HOME` (KDE's
/// files, and the settings directories made or deleted there); on Yurt its settings directory (Kilim's palette file);
/// on the others dconf's and Xfce's (the directories on the way to Xfce's for directories alone).
fn settings_dirs(options: &WallpaperOptions) -> Vec<(PathBuf, u32)> {
    let config = &options.config_home;
    let mut dirs = vec![(config.clone(), SETTINGS_EVENTS)];
    if desktop_names(&options.desktop, YURT_DESKTOP) {
        dirs.push((config.join(YURT_CONFIG_DIR), SETTINGS_EVENTS));
    } else {
        dirs.push((config.join(DCONF_DIR), SETTINGS_EVENTS));
        let mut xfce = config.clone();
        for (i, part) in XFCE_DIRS.iter().enumerate() {
            xfce.push(part);
            let events = if i + 1 == XFCE_DIRS.len() { SETTINGS_EVENTS } else { PATH_EVENTS };
            dirs.push((xfce.clone(), events));
        }
    }
    dirs
}

/// Watches the settings directories that are there ([`settings_dirs`]); again before each wait, so that one made
/// since (or deleted and made again) is watched from then on (a watch added again where it is is the same one).
fn watch_settings(inotify: BorrowedFd<'_>, options: &WallpaperOptions) {
    for (dir, events) in settings_dirs(options) {
        let _ = sys::inotify_add_watch(inotify, &dir, events);
    }
}

/// Where the wallpaper is, as the desktop says, for the dark theme or the light one; none if it doesn't say. None on
/// Yurt, whose wallpaper's palette is the one Kilim writes, no picture read ([`yurt_palette_file`]).
pub fn find_wallpaper(dark: bool, options: &WallpaperOptions) -> Option<String> {
    let desktop = options.desktop.to_lowercase();
    let found = if desktop_names(&options.desktop, YURT_DESKTOP) {
        String::new()
    } else if desktop.contains("kde") {
        let config = std::fs::read_to_string(options.config_home.join("plasma-org.kde.plasma.desktop-appletsrc"))
            .unwrap_or_default();
        if config.is_empty() {
            return None;
        }
        let activities = std::fs::read_to_string(options.config_home.join("kactivitymanagerdrc")).unwrap_or_default();
        let activity = activities
            .lines()
            .filter_map(|line| line.strip_prefix("currentActivity="))
            .next_back()
            .map(|a| a.trim().to_string())
            .unwrap_or_default();
        // (A desktop's picture that isn't there is told once: why the wallpaper's colors are another picture's.)
        let is_file = |path: &str| {
            let file = Path::new(path).is_file();
            if !file {
                report_unusable(path);
            }
            file
        };
        kde_wallpaper_from_config(&config, &activity, dark, &list_dir, &is_file)
            .or_else(|| {
                // Plasma's default, never changed (or no desktop's picture is there).
                let next = "/usr/share/wallpapers/Next";
                Path::new(next).is_dir().then(|| package_image(next, dark, &list_dir)).flatten()
            })
            .unwrap_or_default()
    } else if desktop.contains("cinnamon") {
        gsetting("org.cinnamon.desktop.background", "picture-uri")
    } else if desktop.contains("mate") {
        gsetting("org.mate.background", "picture-filename")
    } else if desktop.contains("xfce") {
        xfce_wallpaper()
    } else if ["gnome", "unity", "budgie", "pantheon"].iter().any(|d| desktop.contains(d)) {
        let image = if dark { gsetting("org.gnome.desktop.background", "picture-uri-dark") } else { String::new() };
        if image.is_empty() { gsetting("org.gnome.desktop.background", "picture-uri") } else { image }
    } else {
        String::new()
    };
    (!found.is_empty()).then_some(found)
}

/// The wallpaper's palette (what Windows' backend shares: [`palette`](crate::palette)).
pub use crate::palette::palette_of;

/// A palette being worked out, waking the wallpaper's thread (its eventfd) when it comes.
struct Work(PaletteWork);

impl Work {
    fn start(path: String, wake: &Arc<OwnedFd>) -> Work {
        let wake = wake.clone();
        Work(PaletteWork::start(path, move || {
            let _ = sys::eventfd_write(wake.as_fd(), 1);
        }))
    }

    fn take(&self) -> Option<Option<DynamicTonalPalette>> {
        self.0.take()
    }
}

struct Shared {
    notify: Notify,
    running: AtomicBool,
    dark: AtomicBool,
    palette: Mutex<Option<WallpaperPalette>>,
}

impl Shared {
    /// The palette now (a picture's: the wallpaper's), told if it changed.
    fn tell_picture(&self, value: Option<DynamicTonalPalette>) {
        self.tell(value.map(|palette| WallpaperPalette { palette, source: PaletteSource::Wallpaper }));
    }

    /// The palette now and where it comes from: told if either changed.
    fn tell(&self, value: Option<WallpaperPalette>) {
        {
            let mut palette = self.palette.lock().unwrap_or_else(|e| e.into_inner());
            if *palette == value {
                return;
            }
            *palette = value;
        }
        (self.notify)();
    }
}

/// The wallpaper's color scheme: the wallpaper found and followed on a thread of its own, the palettes of its colors
/// picked (what Material 3's wallpaper color schemes are made from).
pub struct WallpaperColorScheme {
    shared: Arc<Shared>,
    /// What wakes the thread (an eventfd: the theme changed, stopping), and the thread.
    thread: Option<(Arc<OwnedFd>, JoinHandle<()>)>,
}

impl WallpaperColorScheme {
    /// Starts looking (nothing comes where none is found), for the dark theme or the light one; `notify` is called
    /// on its thread as each palette comes.
    pub fn new(dark_theme: bool, notify: Notify, options: WallpaperOptions) -> WallpaperColorScheme {
        let shared = Arc::new(Shared {
            notify,
            running: AtomicBool::new(true),
            dark: AtomicBool::new(dark_theme),
            palette: Mutex::new(None),
        });
        let thread = options
            .enabled
            .then(|| {
                let wake = Arc::new(sys::eventfd().ok()?);
                // The settings directories watched for files written whole or moved in (as KConfig and dconf write),
                // deleted or moved away (and watched again before each wait: `wait_for_change`).
                let inotify = sys::inotify().ok().map(|fd| {
                    watch_settings(fd.as_fd(), &options);
                    File::from(fd)
                });
                let (shared, their_wake) = (shared.clone(), wake.clone());
                let thread = std::thread::Builder::new()
                    .name("kompoz-wallpaper".into())
                    .spawn(move || run(&shared, &their_wake, inotify, &options))
                    .ok()?;
                Some((wake, thread))
            })
            .flatten();
        WallpaperColorScheme { shared, thread }
    }

    /// Whether it was started: it notifies when the palette is learned or changes.
    pub fn listening(&self) -> bool {
        self.thread.is_some()
    }

    /// The latest palette; none: no wallpaper found (or it couldn't be read).
    pub fn palette(&self) -> Option<DynamicTonalPalette> {
        self.wallpaper_palette().map(|p| p.palette)
    }

    /// The latest palette and where it comes from (the wallpaper's on every desktop but Yurt, where it is what Kilim's
    /// palette file says); none: no wallpaper found (or it couldn't be read).
    pub fn wallpaper_palette(&self) -> Option<WallpaperPalette> {
        *self.shared.palette.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Some wallpapers have a picture for the dark theme (KDE's packages, GNOME's picture-uri-dark).
    pub fn set_dark_theme(&self, dark: bool) {
        if self.shared.dark.swap(dark, Ordering::SeqCst) != dark {
            self.wake();
        }
    }

    fn wake(&self) {
        if let Some((wake, _)) = &self.thread {
            let _ = sys::eventfd_write(wake.as_fd(), 1);
        }
    }
}

impl WallpaperSource for WallpaperColorScheme {
    fn palette(&self) -> Option<DynamicTonalPalette> {
        WallpaperColorScheme::palette(self)
    }

    fn wallpaper_palette(&self) -> Option<WallpaperPalette> {
        WallpaperColorScheme::wallpaper_palette(self)
    }

    fn set_dark_theme(&self, dark: bool) {
        WallpaperColorScheme::set_dark_theme(self, dark);
    }
}

/// The library's source on Wayland and X11: the desktop's wallpaper as the environment says where it is, for the
/// system's theme now.
pub(crate) fn source(notify: Notify) -> Option<Box<dyn WallpaperSource>> {
    let dark = kompoz_ui::platform::current_system_theme() == kompoz_ui::platform::SystemTheme::Dark;
    let colors = WallpaperColorScheme::new(dark, notify, WallpaperOptions::from_env());
    colors.listening().then(|| Box::new(colors) as Box<dyn WallpaperSource>)
}

impl Drop for WallpaperColorScheme {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::SeqCst);
        self.wake();
        if let Some((_, thread)) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Which wallpaper: its path and its file's time.
type Key = (Option<String>, Option<SystemTime>);

/// The thread: the wallpaper read whenever it may have changed (its path or its file's time differ), its palette
/// worked out on a thread of its own ([`Work`]) and told when it comes, unless the wallpaper changed again by then.
/// On Yurt Kilim's palette file read instead ([`run_yurt`]).
fn run(shared: &Shared, wake: &Arc<OwnedFd>, mut inotify: Option<File>, options: &WallpaperOptions) {
    if desktop_names(&options.desktop, YURT_DESKTOP) {
        return run_yurt(shared, wake, inotify, options);
    }
    // The wallpaper whose palette was told last, and the one whose palette is being worked out.
    let mut told: Option<Key> = None;
    let mut working: Option<(Key, Work)> = None;
    while shared.running.load(Ordering::SeqCst) {
        let path = find_wallpaper(shared.dark.load(Ordering::SeqCst), options);
        let stamp = path.as_ref().and_then(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        let key: Key = (path.clone(), stamp);
        let ready = working.as_ref().filter(|(k, _)| *k == key).and_then(|(_, work)| work.take());
        if let Some(palette) = ready {
            working = None;
            if palette.is_none()
                && let Some(path) = &key.0
            {
                report_unusable(path);
            }
            told = Some(key);
            shared.tell_picture(palette);
        } else if told.as_ref() == Some(&key) {
            working = None; // (back to the one told before another's palette came: that one stops)
        } else if working.as_ref().is_none_or(|(k, _)| *k != key) {
            working = None; // (one for a wallpaper no longer shown stops)
            match path {
                Some(path) => working = Some((key, Work::start(path, wake))),
                None => {
                    told = Some(key);
                    shared.tell_picture(None);
                }
            }
        }
        wait_for_change(wake, inotify.as_mut(), options);
    }
    // (A palette still being worked out is told to stop as `working` goes, and not waited for.)
}

/// The thread on Yurt: Kilim's palette file read whenever it may have changed (Kilim writes it again as the
/// wallpaper or the setting changes), its palette told where it changed.
fn run_yurt(shared: &Shared, wake: &OwnedFd, mut inotify: Option<File>, options: &WallpaperOptions) {
    let file = yurt_palette_file_in(&options.config_home);
    while shared.running.load(Ordering::SeqCst) {
        shared.tell(file.to_str().and_then(read_palette_file));
        wait_for_change(wake, inotify.as_mut(), options);
    }
}

/// Waits for a change: a settings file written, moved in, deleted or moved away, or a settings directory made or gone
/// (then the rest of the change, 300 ms), the theme changed, a palette worked out or stopping, or a while (30 seconds
/// with inotify, else 3). The settings directories made since (or made again) are watched as it starts and as a change
/// settled, before the files are read again.
fn wait_for_change(wake: &OwnedFd, inotify: Option<&mut File>, options: &WallpaperOptions) {
    let Some(inotify) = inotify else {
        let mut fds = [PollFd::readable(wake.as_raw_fd())];
        if sys::poll(&mut fds, Some(Duration::from_secs(3))).is_ok() && fds[0].ready {
            let _ = sys::eventfd_read(wake.as_fd());
        }
        return;
    };
    watch_settings(inotify.as_fd(), options);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return;
        }
        let mut fds = [PollFd::readable(wake.as_raw_fd()), PollFd::readable(inotify.as_raw_fd())];
        if sys::poll(&mut fds, Some(left)).is_err() {
            return;
        }
        if fds[0].ready {
            let _ = sys::eventfd_read(wake.as_fd());
            return;
        }
        if fds[1].ready && settings_written(inotify) {
            // The rest of the change (unless woken meanwhile: then the next wait returns at once).
            let mut fds = [PollFd::readable(wake.as_raw_fd())];
            let _ = sys::poll(&mut fds, Some(Duration::from_millis(300)));
            settings_written(inotify);
            // (A settings directory made meanwhile watched before its files are read: none written after is missed.)
            watch_settings(inotify.as_fd(), options);
            return;
        }
    }
}

/// Whether the events read were the settings files' or their directories' (other files in ~/.config are not), or a
/// watched directory's own going away (one moved away is watched there no more: its watch stopped, the directory
/// watched again where one of its name is there again).
fn settings_written(inotify: &mut File) -> bool {
    let mut ours = false;
    let mut buf = [0u8; 4096];
    while let Ok(n) = inotify.read(&mut buf) {
        if n == 0 {
            break;
        }
        // struct inotify_event: wd (i32), mask, cookie, len (u32s), then the name, NUL-padded to len.
        let mut at = 0;
        while at + 16 <= n {
            let word = |i: usize| u32::from_ne_bytes(buf[at + i..at + i + 4].try_into().expect("4 bytes"));
            let (wd, mask, len) = (word(0) as i32, word(4), word(12) as usize);
            let name = &buf[at + 16..(at + 16 + len).min(n)];
            let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(name.len())];
            if mask & SELF_EVENTS != 0 {
                if mask & libc::IN_MOVE_SELF != 0 {
                    // (Its watch would follow it where it went; a deleted one's the kernel stops.)
                    let _ = sys::inotify_rm_watch(inotify.as_fd(), wd);
                }
                ours = true;
            } else if SETTINGS_NAMES.iter().any(|f| f.as_bytes() == name) {
                ours = true;
            }
            at += 16 + len;
        }
    }
    ours
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_and_package_names_are_read() {
        assert_eq!(path_from_uri("file:///home/me/Other%20Pics/a.jpg"), "/home/me/Other Pics/a.jpg");
        assert_eq!(path_from_uri("/plain/path%2"), "/plain/path%2");
        assert_eq!(named_area("5120x2880.png"), 5120 * 2880);
        assert_eq!(named_area("1920x1080-dark.jpg"), 1920 * 1080);
        assert_eq!(named_area("screenshot.png"), 0);
        assert_eq!(named_area("x10.png"), 0);
    }

    #[test]
    fn yurt_is_named_in_the_desktops_list() {
        assert!(desktop_names("Yurt", YURT_DESKTOP));
        assert!(desktop_names("yurt", YURT_DESKTOP));
        assert!(desktop_names("GNOME:YURT", YURT_DESKTOP));
        assert!(desktop_names("Yurt:GNOME", YURT_DESKTOP));
        assert!(!desktop_names("Yurtish", YURT_DESKTOP));
        assert!(!desktop_names("", YURT_DESKTOP));
        assert!(!desktop_names("KDE", YURT_DESKTOP));
    }

    /// The directories watched: `$XDG_CONFIG_HOME` and Yurt's on Yurt; elsewhere dconf's and Xfce's, the ones on the
    /// way to Xfce's for directories alone; each settings directory's name among the names that count (its making or
    /// deleting wakes the watch, then it is watched again).
    #[test]
    fn settings_directories_are_watched() {
        let home = PathBuf::from("/home/me/.config");
        let options =
            |desktop: &str| WallpaperOptions { config_home: home.clone(), desktop: desktop.into(), enabled: true };
        assert_eq!(
            settings_dirs(&options("Yurt")),
            [(home.clone(), SETTINGS_EVENTS), (home.join("yurt"), SETTINGS_EVENTS)]
        );
        assert_eq!(
            settings_dirs(&options("KDE")),
            [
                (home.clone(), SETTINGS_EVENTS),
                (home.join("dconf"), SETTINGS_EVENTS),
                (home.join("xfce4"), PATH_EVENTS),
                (home.join("xfce4/xfconf"), PATH_EVENTS),
                (home.join("xfce4/xfconf/xfce-perchannel-xml"), SETTINGS_EVENTS),
            ]
        );
        for desktop in ["Yurt", "XFCE", "GNOME"] {
            for (dir, _) in settings_dirs(&options(desktop)).iter().skip(1) {
                let name = dir.file_name().unwrap().to_str().unwrap();
                assert!(SETTINGS_NAMES.contains(&name), "{name}");
            }
        }
        for events in [SETTINGS_EVENTS, PATH_EVENTS] {
            assert_eq!(events & (libc::IN_DELETE | libc::IN_MOVED_FROM), libc::IN_DELETE | libc::IN_MOVED_FROM);
            assert_eq!(events & SELF_EVENTS, SELF_EVENTS);
        }
        assert_eq!(PATH_EVENTS & libc::IN_CLOSE_WRITE, 0, "no file written on the way counts");
    }

    /// On Yurt the palette is the one in `$XDG_CONFIG_HOME/yurt/kilim-palet.toml` (a scratch config directory here),
    /// its source with it; no picture is looked for.
    #[test]
    fn yurt_s_palette_file_is_in_its_config_directory() {
        let home = std::env::temp_dir().join(format!("kompoz-wallpaper-yurt-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(yurt_palette_file_in(&home), home.join("yurt/kilim-palet.toml"));
        let options = WallpaperOptions { config_home: home.clone(), desktop: "ubuntu:Yurt".into(), enabled: true };
        assert_eq!(find_wallpaper(false, &options), None);
        assert_eq!(find_wallpaper(true, &options), None);
        let _ = std::fs::remove_dir_all(&home);
    }
}
