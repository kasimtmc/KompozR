//! What every platform — and every KompozR library's platform backend — needs of the system without a platform
//! library: the log, the app's id and name, the app's files (as they are, the platform's assets, or next to the
//! program), the program's directory, the app's cache directory, the language the environment asks for. A platform
//! sets what is its own (its log sink, its assets, its cache directory, what stamps its content URIs).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, RwLock};

/// Where log lines go (stderr until a platform says).
pub type LogSink = fn(&str);

static SINK: RwLock<Option<LogSink>> = RwLock::new(None);

/// A line into the platform's log (stderr until it says where: [`set_log_sink`]). Any thread.
pub fn log(message: &str) {
    match *SINK.read().unwrap_or_else(|e| e.into_inner()) {
        Some(sink) => sink(message),
        None => eprintln!("{message}"),
    }
}

/// Where log lines go from now on (none: stderr).
pub fn set_log_sink(sink: Option<LogSink>) {
    *SINK.write().unwrap_or_else(|e| e.into_inner()) = sink;
}

/// The app's id as [`set_app_id`] made it (none: before an app ran).
static APP_ID: RwLock<Option<String>> = RwLock::new(None);

/// The app's id (reverse DNS, `dev.kompozr.showcase`; else the program's name): what the desktop knows the app's
/// windows by — Wayland's app_id, X11's WM_CLASS, Windows' AppUserModelID, the macOS log's subsystem —, matching its
/// packages' (the desktop entry's name and `StartupWMClass`, the Flatpak's id, the bundle's identifier). Set as the
/// app starts (kompoz-platform's `App::id`, `kompoz::app_id!()`); before that, what it would be without one. On
/// Android, the app's package name (`Context.getPackageName()`, set as the process's runtime starts: the program
/// there is `app_process64`).
pub fn app_id() -> String {
    if let Some(id) = &*APP_ID.read().unwrap_or_else(|e| e.into_inner()) {
        return id.clone();
    }
    resolved_app_id(None)
}

/// The app's id from now on: Flatpak's (`FLATPAK_ID`: the sandbox's, which its portals and the compositor know the
/// app by), else `KOMPOZ_APP_ID` (a launcher's or a test's), else `id` (the app's own), else the program's name.
pub fn set_app_id(id: Option<&str>) {
    *APP_ID.write().unwrap_or_else(|e| e.into_inner()) = Some(resolved_app_id(id));
}

/// The app's name as [`set_app_name`] made it.
static APP_NAME: RwLock<Option<String>> = RwLock::new(None);

/// (stage 19) The app's name as people see it (its title: what the desktop's notifications are signed with); before
/// an app ran, the program's name.
pub fn app_name() -> String {
    if let Some(name) = &*APP_NAME.read().unwrap_or_else(|e| e.into_inner()) {
        return name.clone();
    }
    program_name().unwrap_or_else(|| "KompozR".to_string())
}

/// The app's name from now on (empty: the program's).
pub fn set_app_name(name: &str) {
    let name = Some(name.trim().to_string()).filter(|n| !n.is_empty());
    *APP_NAME.write().unwrap_or_else(|e| e.into_inner()) = name;
}

/// (stage 20) The app's icon: straight RGBA pixels, the top row first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AppIcon {
    pub width: i32,
    pub height: i32,
    pub rgba: std::sync::Arc<[u8]>,
}

/// (stage 20) Where an icon of the app's comes from, the most important last (its order is the priority): a tray
/// icon's, a window's, the app's own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum AppIconSource {
    /// A tray icon's (the app's where nothing else gives one: an app of no window).
    Tray,
    /// A window's `icon` (as the window is composed).
    Window,
    /// The app's own (`application(icon = …)`, `App::icon`, the icon its manifest declares).
    Explicit,
}

/// The app's icons as [`set_app_icon_of`] made them, by source (a tray's, a window's, the app's own).
static APP_ICONS: RwLock<[Option<AppIcon>; 3]> = RwLock::new([None, None, None]);

/// (stage 20) The app's icon: its own (`application(icon = …)`, `App::icon`, [`set_app_icon`]), else its first
/// window's `icon`, else its first tray icon's — painted by the platform as they are given, before any window is
/// drawn (none where nothing gave one): what a system service shows of the app where the system knows no icon of its
/// own for it (Linux's notifications of an app run from its build folder, with no icon installed under its id;
/// Windows' of an unpackaged app). Any thread.
pub fn app_icon() -> Option<AppIcon> {
    let icons = APP_ICONS.read().unwrap_or_else(|e| e.into_inner());
    [AppIconSource::Explicit, AppIconSource::Window, AppIconSource::Tray]
        .iter()
        .find_map(|&s| icons[s as usize].clone())
}

/// (stage 20) The icon `source` gives the app now (none: none).
pub fn app_icon_of(source: AppIconSource) -> Option<AppIcon> {
    APP_ICONS.read().unwrap_or_else(|e| e.into_inner())[source as usize].clone()
}

/// The app's own icon from now on (none: it gives none, a window's or a tray's is the app's then); a picture
/// without its pixels is none. Any thread.
pub fn set_app_icon(icon: Option<AppIcon>) {
    set_app_icon_of(AppIconSource::Explicit, icon);
}

/// (stage 20) The icon `source` gives the app from now on (the platform's, as it paints a window's or a tray's); a
/// picture without its pixels is none. Any thread.
pub fn set_app_icon_of(source: AppIconSource, icon: Option<AppIcon>) {
    let icon = icon.filter(|i| i.width > 0 && i.height > 0 && i.rgba.len() >= i.width as usize * i.height as usize * 4);
    APP_ICONS.write().unwrap_or_else(|e| e.into_inner())[source as usize] = icon;
}

fn resolved_app_id(id: Option<&str>) -> String {
    let set = |name: &str| std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    set("FLATPAK_ID")
        .or_else(|| set("KOMPOZ_APP_ID"))
        .or_else(|| id.map(str::trim).filter(|i| !i.is_empty()).map(String::from))
        .or_else(program_name)
        .unwrap_or_else(|| "kompozr".to_string())
}

/// The program's name: its file's, without a directory or an extension (`showcase`, `showcase.exe`'s too).
pub fn program_name() -> Option<String> {
    let path = std::env::current_exe().ok().or_else(|| std::env::args_os().next().map(PathBuf::from))?;
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    (!stem.is_empty()).then_some(stem)
}

/// The directory the program's binary is in; none where it can't be told.
pub fn program_directory() -> Option<&'static Path> {
    static DIRECTORY: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIRECTORY
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
            exe.parent().map(Path::to_path_buf)
        })
        .as_deref()
}

/// What reads the platform's own assets (Android's APK), if it has them.
pub type AssetReader = Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

static ASSETS: RwLock<Option<AssetReader>> = RwLock::new(None);
static CACHE: Mutex<Option<Option<PathBuf>>> = Mutex::new(None);

/// The platform's assets from now on.
pub fn set_asset_reader(reader: Option<AssetReader>) {
    *ASSETS.write().unwrap_or_else(|e| e.into_inner()) = reader;
}

/// A file's bytes: the path as it is, or the platform's assets', or (a relative one) next to the
/// program; none if none of them has it (or it is empty).
pub fn read_file(path: &str) -> Option<Vec<u8>> {
    if path.is_empty() {
        return None;
    }
    let plain = |p: &Path| std::fs::read(p).ok().filter(|b| !b.is_empty());
    if let Some(bytes) = plain(Path::new(path)) {
        return Some(bytes);
    }
    if let Some(reader) = ASSETS.read().unwrap_or_else(|e| e.into_inner()).as_ref()
        && let Some(bytes) = reader(path).filter(|b| !b.is_empty())
    {
        return Some(bytes);
    }
    let absolute = path.starts_with('/') || path.starts_with('\\') || path.as_bytes().get(1) == Some(&b':');
    if absolute {
        return None;
    }
    program_directory().and_then(|dir| plain(&dir.join(path)))
}

/// What tells the file [`read_file`] reads for `path` from what it was before it was changed: its modified time and
/// size (a `content://` URI's as far as its provider tells them); none for the platform's assets, or no file.
pub fn file_stamp(path: &str) -> Option<String> {
    #[cfg(target_os = "android")]
    if path.starts_with("content://") {
        return crate::android::content::content_stamp(path);
    }
    let plain = |p: &Path| {
        let file = std::fs::metadata(p).ok().filter(|m| m.is_file() && m.len() > 0)?;
        // (nanoseconds from 1970 on, or before it)
        let time = match file.modified().ok()?.duration_since(std::time::UNIX_EPOCH) {
            Ok(since) => since.as_nanos() as i128,
            Err(before) => -(before.duration().as_nanos() as i128),
        };
        Some(format!("{time}-{}", file.len()))
    };
    if path.is_empty() {
        return None;
    }
    // (A relative one next to the program; an absolute one joined to it is itself.)
    plain(Path::new(path)).or_else(|| plain(&program_directory()?.join(path)))
}

/// A name that makes a directory of `app_name`: its letters, digits, '-', '_', '.' and anything beyond ASCII,
/// the rest '_'; never empty, never hidden.
fn directory_name(app_name: &str) -> String {
    let mut name: String = app_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') || !c.is_ascii() { c } else { '_' })
        .collect();
    if name.is_empty() || name.starts_with('.') {
        name.insert_str(0, "app");
    }
    name
}

/// The app's own cache directory: the platform's (set with [`set_cache_directory`]),
/// else `$XDG_CACHE_HOME/kompoz/<app>` (`~/.cache/kompoz/<app>` without it) on Linux, the system's elsewhere; none
/// where there is none. Not made: what writes there makes it.
pub fn app_cache_directory(app_name: &str) -> Option<PathBuf> {
    if let Some(set) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return set.clone();
    }
    let name = directory_name(app_name);
    let var = |v: &str| kompoz_runtime::environment::var_os(v).filter(|s| !s.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return var("HOME").map(|home| home.join("Library").join("Caches").join(name));
    }
    if cfg!(windows) {
        return var("LOCALAPPDATA").map(|local| local.join("KompozR").join(name));
    }
    if let Some(xdg) = var("XDG_CACHE_HOME") {
        return Some(xdg.join("kompoz").join(name));
    }
    var("HOME").map(|home| home.join(".cache").join("kompoz").join(name))
}

/// The platform's own cache directory (Android's), or none where there is none.
pub fn set_cache_directory(directory: Option<PathBuf>) {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(directory);
}

/// The language the environment asks for (`LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG`;
/// "tr_TR.UTF-8" is "tr"), else the one the system says the user prefers first
/// ([`system_languages`](kompoz_runtime::environment::system_languages): Windows' `GetUserDefaultLocaleName`, what
/// the Android, web and macOS platforms say: "tr-TR" is "tr"); none if neither says.
pub fn preferred_language() -> Option<String> {
    let language_of =
        |tag: &str| -> String { tag.chars().take_while(|c| !matches!(c, '_' | '.' | '@' | '-')).collect() };
    for name in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        let Some(value) = kompoz_runtime::environment::var(name) else { continue };
        let language = language_of(value.split(':').next().unwrap_or(""));
        if !language.is_empty() && language != "C" && language != "POSIX" {
            return Some(language);
        }
    }
    let system = kompoz_runtime::environment::system_languages();
    system.first().map(|tag| language_of(tag)).filter(|l| !l.is_empty() && l != "und")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_apps_own_icon_wins_then_a_windows_then_a_trays() {
        let icon = |v: u8| AppIcon { width: 1, height: 1, rgba: vec![v; 4].into() };
        set_app_icon_of(AppIconSource::Tray, Some(icon(1)));
        assert_eq!(app_icon(), Some(icon(1)));
        set_app_icon_of(AppIconSource::Window, Some(icon(2)));
        assert_eq!(app_icon(), Some(icon(2)));
        set_app_icon(Some(icon(3)));
        assert_eq!(app_icon(), Some(icon(3)));
        assert_eq!(app_icon_of(AppIconSource::Window), Some(icon(2)));
        set_app_icon(Some(AppIcon { width: 2, height: 2, rgba: vec![0; 4].into() }));
        assert_eq!(app_icon(), Some(icon(2)), "a picture short of its pixels is none");
        set_app_icon_of(AppIconSource::Window, None);
        assert_eq!(app_icon(), Some(icon(1)));
        set_app_icon_of(AppIconSource::Tray, None);
        assert_eq!(app_icon(), None);
    }

    #[test]
    fn app_names_make_directories() {
        assert_eq!(directory_name("Kompoz Sayaç"), "Kompoz_Sayaç");
        assert_eq!(directory_name(".hidden"), "app.hidden");
        assert_eq!(directory_name(""), "app");
        assert_eq!(directory_name("a/b:c"), "a_b_c");
    }
}
