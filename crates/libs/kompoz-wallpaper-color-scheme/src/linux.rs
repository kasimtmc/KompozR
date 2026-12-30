//! The wallpaper's own colors on Linux desktops, the way Android 12 takes them from the wallpaper: the
//! wallpaper found (KDE Plasma's, GNOME's and the desktops' that keep its
//! settings, Cinnamon's, MATE's, Xfce's, Yurt's), decoded small and its palette picked
//! ([`DynamicTonalPalette::from_image`], what Windows' backend shares: [`palette`](crate::palette)) on
//! a thread of its own, and again whenever it changes — told by inotify when the desktop's settings files are
//! written, looked at again every 30 seconds (a picture replaced in place); it notifies as each palette comes. A
//! palette is worked out on a thread of its own again, which stopping (the app quitting) never waits for. (Stage 20
//! U2: the core's desktop services' until then.)

use crate::palette::{PaletteWork, report_unusable};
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

/// The settings files whose writing may change the wallpaper (KDE's, its activities', dconf's, Xfce's, Yurt's
/// Kilim's), and Yurt's settings directory (made in `$XDG_CONFIG_HOME` after the watch started: watched from then on).
const SETTINGS_FILES: [&str; 6] = [
    "plasma-org.kde.plasma.desktop-appletsrc",
    "kactivitymanagerdrc",
    "user",
    "xfce4-desktop.xml",
    KILIM_SETTINGS,
    YURT_CONFIG_DIR,
];

/// The inotify events that say a settings file was written whole or moved in (as KConfig, dconf and the others
/// write theirs), or a settings directory made.
const SETTINGS_EVENTS: u32 = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_CREATE;

/// The Yurt desktop, as `XDG_CURRENT_DESKTOP` names it.
const YURT_DESKTOP: &str = "Yurt";

/// Yurt's settings directory in `$XDG_CONFIG_HOME`.
const YURT_CONFIG_DIR: &str = "yurt";

/// The settings of Kilim, the program drawing Yurt's wallpaper, in [`YURT_CONFIG_DIR`].
const KILIM_SETTINGS: &str = "kilim.toml";

/// Yurt's own wallpaper, where Kilim's settings name none that is there (one picture for the light and the dark
/// theme).
pub const YURT_DEFAULT_WALLPAPER: &str = "/usr/share/backgrounds/yurt/gol-kiyisinda-yurtlar.webp";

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

/// Where Yurt's wallpaper is, as `kilim` (the text of Kilim's settings, `$XDG_CONFIG_HOME/yurt/kilim.toml`; empty
/// where there are none) says, as Kilim itself finds it: the picture its `gorsel` names (a TOML string; an absolute
/// path, or one that starts with `~/`, which is under `home`, `$HOME`; a relative one names nothing, nor does `~/`
/// with no `home`; `~user/` isn't opened), else `default` (Yurt's own, [`YURT_DEFAULT_WALLPAPER`]) where the
/// settings name none or the picture they name isn't there; none where the default isn't there either. One picture
/// for the light and the dark theme. `is_file` says whether a path is a file.
pub fn yurt_wallpaper_from_config(
    kilim: &str,
    home: Option<&str>,
    default: &str,
    is_file: &dyn Fn(&str) -> bool,
) -> Option<String> {
    crate::toml::top_level_string(kilim, "gorsel")
        .and_then(|path| match path.strip_prefix("~/") {
            Some(rest) => {
                home.filter(|home| !home.is_empty()).map(|home| format!("{}/{rest}", home.trim_end_matches('/')))
            }
            None => Some(path),
        })
        .filter(|path| Path::new(path).is_absolute() && is_file(path))
        .or_else(|| is_file(default).then(|| default.to_string()))
}

/// Whether `XDG_CURRENT_DESKTOP`'s value (a list split by `:`) names `name`, its case aside.
fn desktop_names(desktops: &str, name: &str) -> bool {
    desktops.split(':').any(|d| d.trim().eq_ignore_ascii_case(name))
}

/// Watches Yurt's settings directory (Kilim's settings) where it is; again once it was made (a watch added again is
/// the same one).
fn watch_yurt_settings(inotify: BorrowedFd<'_>, config_home: &Path) {
    let _ = sys::inotify_add_watch(inotify, &config_home.join(YURT_CONFIG_DIR), SETTINGS_EVENTS);
}

/// Where the wallpaper is, as the desktop says, for the dark theme or the light one; none if it doesn't say.
pub fn find_wallpaper(dark: bool, options: &WallpaperOptions) -> Option<String> {
    let desktop = options.desktop.to_lowercase();
    let found = if desktop_names(&options.desktop, YURT_DESKTOP) {
        let kilim =
            std::fs::read_to_string(options.config_home.join(YURT_CONFIG_DIR).join(KILIM_SETTINGS)).unwrap_or_default();
        // (A picture the settings name that isn't there is told once: why the wallpaper's colors are the default's.)
        let is_file = |path: &str| {
            let file = Path::new(path).is_file();
            if !file && path != YURT_DEFAULT_WALLPAPER {
                report_unusable(path);
            }
            file
        };
        let home = std::env::var("HOME").ok();
        yurt_wallpaper_from_config(&kilim, home.as_deref(), YURT_DEFAULT_WALLPAPER, &is_file).unwrap_or_default()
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
    palette: Mutex<Option<DynamicTonalPalette>>,
}

impl Shared {
    /// The palette now: told if it changed.
    fn tell(&self, value: Option<DynamicTonalPalette>) {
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
                // The settings directories watched for files written whole or moved in (as KConfig and dconf write).
                let inotify = sys::inotify().ok().map(|fd| {
                    let config = &options.config_home;
                    for dir in [config.clone(), config.join("dconf"), config.join("xfce4/xfconf/xfce-perchannel-xml")] {
                        let _ = sys::inotify_add_watch(fd.as_fd(), &dir, SETTINGS_EVENTS);
                    }
                    if desktop_names(&options.desktop, YURT_DESKTOP) {
                        watch_yurt_settings(fd.as_fd(), config); // (and again as it waits: `run`)
                    }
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
fn run(shared: &Shared, wake: &Arc<OwnedFd>, mut inotify: Option<File>, options: &WallpaperOptions) {
    // The wallpaper whose palette was told last, and the one whose palette is being worked out.
    let mut told: Option<Key> = None;
    let mut working: Option<(Key, Work)> = None;
    let yurt = desktop_names(&options.desktop, YURT_DESKTOP);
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
            shared.tell(palette);
        } else if told.as_ref() == Some(&key) {
            working = None; // (back to the one told before another's palette came: that one stops)
        } else if working.as_ref().is_none_or(|(k, _)| *k != key) {
            working = None; // (one for a wallpaper no longer shown stops)
            match path {
                Some(path) => working = Some((key, Work::start(path, wake))),
                None => {
                    told = Some(key);
                    shared.tell(None);
                }
            }
        }
        if yurt && let Some(inotify) = &inotify {
            // (Its settings directory made, or made again, since: watched from now on.)
            watch_yurt_settings(inotify.as_fd(), &options.config_home);
        }
        wait_for_change(wake, inotify.as_mut());
    }
    // (A palette still being worked out is told to stop as `working` goes, and not waited for.)
}

/// Waits for a change: a settings file written (then the rest of the change, 300 ms), the theme changed, a palette
/// worked out or stopping, or a while (30 seconds with inotify, else 3).
fn wait_for_change(wake: &OwnedFd, inotify: Option<&mut File>) {
    let Some(inotify) = inotify else {
        let mut fds = [PollFd::readable(wake.as_raw_fd())];
        if sys::poll(&mut fds, Some(Duration::from_secs(3))).is_ok() && fds[0].ready {
            let _ = sys::eventfd_read(wake.as_fd());
        }
        return;
    };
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
            return;
        }
    }
}

/// Whether the files the events read name were among the settings files (other files in ~/.config are not).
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
            let len = u32::from_ne_bytes(buf[at + 12..at + 16].try_into().expect("4 bytes")) as usize;
            let name = &buf[at + 16..(at + 16 + len).min(n)];
            let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(name.len())];
            if SETTINGS_FILES.iter().any(|f| f.as_bytes() == name) {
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

    /// Yurt's wallpaper as Kilim finds it: the settings' picture, else the default, else none; the machine's files
    /// never looked at (`is_file` says which are there).
    #[test]
    fn yurt_s_wallpaper_is_kilim_s() {
        const DEFAULT: &str = "/usr/share/backgrounds/yurt/default.webp";
        let there = |files: &'static [&'static str]| move |path: &str| files.contains(&path);
        let both = there(&["/home/me/Pictures/göl.webp", DEFAULT]);
        let find = |kilim: &str, is_file: &dyn Fn(&str) -> bool| {
            yurt_wallpaper_from_config(kilim, Some("/home/me"), DEFAULT, is_file)
        };
        // The settings name a picture that is there.
        let settings = "# Kilim\ngorsel = \"/home/me/Pictures/göl.webp\"\n";
        assert_eq!(find(settings, &both).as_deref(), Some("/home/me/Pictures/göl.webp"));
        assert_eq!(find("gorsel = '/home/me/Pictures/göl.webp'", &both).as_deref(), Some("/home/me/Pictures/göl.webp"));
        // No settings, settings without `gorsel`, an empty or relative one, one that isn't a string: the default.
        assert_eq!(find("", &both).as_deref(), Some(DEFAULT));
        assert_eq!(find("# nothing yet\nother = 1\n", &both).as_deref(), Some(DEFAULT));
        assert_eq!(find("gorsel = \"\"", &both).as_deref(), Some(DEFAULT));
        assert_eq!(
            find("gorsel = \"Pictures/göl.webp\"", &there(&["Pictures/göl.webp", DEFAULT])).as_deref(),
            Some(DEFAULT)
        );
        assert_eq!(find("gorsel = 3", &both).as_deref(), Some(DEFAULT));
        // `~/` is under `$HOME`, as Kilim opens it; `~user/` isn't opened, and `~/` with no `$HOME` names nothing.
        assert_eq!(find("gorsel = \"~/Pictures/göl.webp\"", &both).as_deref(), Some("/home/me/Pictures/göl.webp"));
        let user = there(&["~me/Pictures/göl.webp", "/home/me/Pictures/göl.webp", DEFAULT]);
        assert_eq!(find("gorsel = \"~me/Pictures/göl.webp\"", &user).as_deref(), Some(DEFAULT));
        assert_eq!(
            yurt_wallpaper_from_config("gorsel = \"~/Pictures/göl.webp\"", None, DEFAULT, &both).as_deref(),
            Some(DEFAULT)
        );
        assert_eq!(
            yurt_wallpaper_from_config("gorsel = \"~/Pictures/göl.webp\"", Some("/home/me/"), DEFAULT, &both)
                .as_deref(),
            Some("/home/me/Pictures/göl.webp")
        );
        // The picture the settings name isn't there (moved or deleted): the default.
        assert_eq!(find("gorsel = \"/home/me/moved.png\"", &both).as_deref(), Some(DEFAULT));
        // The default isn't there either: none (no colors taken).
        assert_eq!(find("gorsel = \"/home/me/moved.png\"", &there(&[])), None);
        assert_eq!(find("", &there(&[])), None);
        // (The settings' picture there, the default not: the settings'.)
        assert_eq!(
            find(settings, &there(&["/home/me/Pictures/göl.webp"])).as_deref(),
            Some("/home/me/Pictures/göl.webp")
        );
    }

    /// `find_wallpaper` on Yurt reads `$XDG_CONFIG_HOME/yurt/kilim.toml` (a scratch config directory here).
    #[test]
    fn yurt_s_settings_are_read_from_its_config_directory() {
        let home = std::env::temp_dir().join(format!("kompoz-wallpaper-yurt-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("yurt")).unwrap();
        let picture = home.join("göl.jpg");
        std::fs::write(&picture, b"not decoded here").unwrap();
        std::fs::write(home.join("yurt/kilim.toml"), format!("gorsel = \"{}\"\n", picture.display())).unwrap();
        let options = WallpaperOptions { config_home: home.clone(), desktop: "ubuntu:Yurt".into(), enabled: true };
        assert_eq!(find_wallpaper(false, &options).as_deref(), picture.to_str());
        assert_eq!(find_wallpaper(true, &options).as_deref(), picture.to_str()); // (one picture for both themes)
        // (Another desktop doesn't read Yurt's settings.)
        let other = WallpaperOptions { desktop: "Sway".into(), ..options };
        assert_eq!(find_wallpaper(false, &other), None);
        let _ = std::fs::remove_dir_all(&home);
    }
}
