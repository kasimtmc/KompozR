//! KompozR's icon themes, a KompozR library (stage 21): a named icon of the desktop's icon theme found at the size
//! and scale wanted — what a `.desktop` file's `Icon=org.kde.okular` names, kompoz-open-with's `AppIcon.Named` —, the
//! theme the desktop uses now and those installed, and a file type's icon on every desktop: the same API on every
//! platform, with a query of what this platform can do ([`is_icon_theme_available`]).
//!
//! ```text
//! val file = lookupIcon("org.kde.okular", 48, density.toInt())          // a path: PNG, SVG or XPM
//! val icon = fileTypeIcon("/home/me/report.pdf", 32, 1)                  // IconImage.File or IconImage.Pixels
//! if (isIconThemeAvailable(IconThemeFeature.NamedIcons)) Text(currentIconTheme()?.name ?: "")
//! ```
//!
//! - **Linux**: the freedesktop.org Icon Theme specification ([`freedesktop`]): the theme's `index.theme`, its parents
//!   (`Inherits`), its directories' sizes and scales (`Fixed`, `Scalable`, `Threshold`), `hicolor` after them and the
//!   unthemed icons last, everything read kept (re-read where a directory changed). The theme is the desktop's
//!   ([`current`]): KDE's `kdeglobals`, the X11 desktop's XSETTINGS, GNOME's settings through the desktop portal, GTK's
//!   `settings.ini`. A file type's icon is its MIME type's (kompoz-mime: the shared MIME database's type of the file,
//!   its parents) by the names GIO gives it (`application-pdf`, the database's `icons` and `generic-icons`,
//!   `<media>-x-generic`), found in the theme: [`IconImage::File`].
//! - **Windows**: no icon themes ([`IconThemeFeature::NamedIcons`] isn't available); a file type's icon is the shell's
//!   (`SHGetFileInfo` of the file, or of the type's extension, the system image list of the size nearest:
//!   16, 32, 48 or 256 pixels), drawn in pixels: [`IconImage::Pixels`].
//! - **macOS**: no icon themes; a file type's icon is NSWorkspace's (`iconForFile`, `iconForContentType` of the type's
//!   `UTType`), drawn in pixels at the size wanted.
//! - Android, the web and the headless platform have neither (none, false).
//!
//! The lookups are quick once a theme was read (its directories' names are kept); the first reads a theme's folders:
//! an app looking up many at once does it off the UI thread. See docs/limits.md.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` has it as `kompoz::icon_theme` (feature `icon-theme`; with
//! `open-with` too, `AppIcon::resolved` looks an app's named icon up here).

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(target_os = "linux")]
pub mod current;
#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod freedesktop;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_runtime::KotlinProperties;
use std::path::{Path, PathBuf};

/// What [`is_icon_theme_available`] is asked about.
///
/// Kotlin: `IconThemeFeature`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IconThemeFeature {
    /// Icons looked up by name in the desktop's icon theme: [`lookup_icon`], [`current_icon_theme`] (Linux).
    NamedIcons,
    /// A file's or a type's icon: [`file_type_icon`], [`mime_type_icon`] (Linux, Windows, macOS).
    FileTypeIcons,
}

/// Whether this platform can do `feature`: what an app shows the desktop's icons by (else its own).
///
/// Kotlin: `isIconThemeAvailable(feature: IconThemeFeature): Boolean`
pub fn is_icon_theme_available(feature: IconThemeFeature) -> bool {
    match feature {
        IconThemeFeature::NamedIcons => cfg!(target_os = "linux"),
        IconThemeFeature::FileTypeIcons => cfg!(any(target_os = "linux", windows, target_os = "macos")),
    }
}

/// An icon, as the platform gives it.
///
/// Kotlin: `IconImage`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum IconImage {
    /// An image file of the theme's (PNG, SVG or XPM).
    File(PathBuf),
    /// Its pixels (Windows', macOS's): `width` × `height`, 4 bytes each — red, green, blue and alpha, not
    /// premultiplied —, row by row from the top.
    Pixels { width: u32, height: u32, rgba: Vec<u8> },
}

/// An installed icon theme.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct IconThemeInfo {
    /// What it is named by: its folder's name (`breeze-dark`, `Adwaita`, `Papirus`).
    pub id: String,
    /// Its name as the user sees it, in the user's language where it has one.
    pub name: String,
    pub comment: Option<String>,
    /// The themes it falls back to, in their order (`hicolor` comes after them all).
    pub inherits: Vec<String>,
    /// The icon that shows it best (its `Example`: `folder`).
    pub example: Option<String>,
}

/// The desktop's icon theme now (KDE's, the X11 desktop's, GNOME's, GTK's: the module's docs), where it is
/// installed; `hicolor`'s where the desktop names none. None where there are no icon themes.
///
/// Kotlin: `currentIconTheme(): IconThemeInfo?`
pub fn current_icon_theme() -> Option<IconThemeInfo> {
    #[cfg(target_os = "linux")]
    {
        let themes = freedesktop::IconThemes::session();
        current::current().and_then(|id| themes.theme(&id)).or_else(|| themes.theme(freedesktop::HICOLOR))
    }
    #[cfg(not(target_os = "linux"))]
    None
}

/// The icon themes installed, by their names (those a theme's settings page offers; none hidden).
///
/// Kotlin: `installedIconThemes(): List<IconThemeInfo>`
pub fn installed_icon_themes() -> Vec<IconThemeInfo> {
    #[cfg(target_os = "linux")]
    return freedesktop::IconThemes::session().installed();
    #[cfg(not(target_os = "linux"))]
    Vec::new()
}

#[cfg(target_os = "linux")]
fn current_id() -> String {
    current::current().unwrap_or_else(|| freedesktop::HICOLOR.to_string())
}

/// The file of the icon `name` (`org.kde.okular`, `folder-documents`) in the desktop's icon theme, nearest to `size`
/// points at `scale` pixels a point (`lookupIcon("folder", 24, 2)`: a 48-pixel icon, or the theme's scalable one): the
/// theme's, a theme's it inherits, `hicolor`'s, an unthemed one's. None where there is none (or no icon themes).
///
/// Kotlin: `lookupIcon(name: String, size: Int, scale: Int): String?`
pub fn lookup_icon(name: &str, size: u32, scale: u32) -> Option<PathBuf> {
    lookup_first_icon(&[name], size, scale)
}

/// The file of the first of `names` the desktop's icon theme has (an icon and its fallbacks, each tried in a theme
/// before the themes it inherits), as [`lookup_icon`].
///
/// Kotlin: `lookupFirstIcon(names: List<String>, size: Int, scale: Int): String?`
pub fn lookup_first_icon<S: AsRef<str>>(names: &[S], size: u32, scale: u32) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
        freedesktop::IconThemes::session().lookup(&current_id(), &names, size, scale)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (names, size, scale);
        None
    }
}

/// The icon of the file at `path` (its type's; on Windows and macOS the file's own where it has one: a program's), at
/// `size` points and `scale`; none where there is none (or this platform has none: [`is_icon_theme_available`]).
///
/// Kotlin: `fileTypeIcon(path: String, size: Int, scale: Int): IconImage?`
pub fn file_type_icon(path: impl AsRef<Path>, size: u32, scale: u32) -> Option<IconImage> {
    let path = path.as_ref();
    #[cfg(target_os = "linux")]
    {
        let mime = if path.is_dir() {
            "inode/directory".to_string()
        } else {
            kompoz_mime::guess_content_type_from_file(path).unwrap_or("application/octet-stream").to_string()
        };
        mime_type_icon(&mime, size, scale)
    }
    #[cfg(windows)]
    return windows::file_icon(path, size.max(1) * scale.max(1));
    #[cfg(target_os = "macos")]
    return macos::file_icon(path, size.max(1) * scale.max(1));
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        let _ = (path, size, scale);
        None
    }
}

/// The icon of files of `mime_type` (`application/pdf`; a folder's `inode/directory`), as [`file_type_icon`].
///
/// Kotlin: `mimeTypeIcon(mimeType: String, size: Int, scale: Int): IconImage?`
pub fn mime_type_icon(mime_type: &str, size: u32, scale: u32) -> Option<IconImage> {
    let mime = kompoz_mime::canonical_mime_type(mime_type);
    if mime.is_empty() {
        return None;
    }
    #[cfg(target_os = "linux")]
    {
        let names: Vec<String> = if mime == "inode/directory" {
            vec!["folder".to_string(), "inode-directory".to_string()]
        } else {
            freedesktop::MimeIcons::session().names(&mime, &kompoz_mime::mime_type_parents(&mime))
        };
        lookup_first_icon(&names, size, scale).map(IconImage::File)
    }
    #[cfg(windows)]
    return windows::type_icon(&mime, size.max(1) * scale.max(1));
    #[cfg(target_os = "macos")]
    return macos::type_icon(&mime, size.max(1) * scale.max(1));
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        let _ = (size, scale);
        None
    }
}

/// Everything read of the themes forgotten (and the desktop's theme read again): after the user chose another theme
/// or installed one, the next lookups read them anew.
///
/// Kotlin: `reloadIconThemes()`
pub fn reload_icon_themes() {
    #[cfg(target_os = "linux")]
    {
        current::forget();
        freedesktop::IconThemes::session().reload();
    }
}
