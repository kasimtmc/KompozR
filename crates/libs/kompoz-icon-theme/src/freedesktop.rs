//! (Linux) The freedesktop.org Icon Theme specification (0.13), as GTK and KDE's KIconLoader read it: the base
//! directories (`$HOME/.icons`, `$XDG_DATA_HOME/icons`, each of `$XDG_DATA_DIRS`' `icons`; `/usr/share/pixmaps` for
//! the unthemed fallback), a theme's `index.theme` (the first base directory's that has one; `Name`, `Comment`,
//! `Inherits`, `Directories` and `ScaledDirectories`, `Hidden`, `Example`) and its directories in every base directory,
//! each directory's `Size`, `Scale`, `Type` (`Fixed`, `Scalable`, `Threshold`), `MinSize`, `MaxSize`, `Threshold`.
//!
//! An icon is looked up as the specification's `FindIcon` does: in the theme, then the themes it inherits (each once,
//! depth first), then `hicolor`, then the base directories themselves; in a theme, a directory whose sizes match the
//! size and scale asked for (its `png`, `svg`, then `xpm`), else the one closest to them (the size times the scale
//! against a directory's; a `Threshold` directory's range is its size give or take its threshold, as GTK has it).
//! Several names (an icon and its fallbacks) are tried each in a theme before the next theme ([`IconThemes::lookup`]).
//!
//! What is read is kept ([`IconThemes`]): each theme's index, each directory's names, each answer. A directory's
//! names are read again where it changed (its modification time, looked at no more than every few seconds), so an
//! icon installed meanwhile is found; [`IconThemes::reload`] forgets everything (another theme chosen).

use crate::IconThemeInfo;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

/// The extensions an icon's file has, in the order looked for.
const EXTENSIONS: [&str; 3] = ["png", "svg", "xpm"];
/// How long a directory's names are taken as they were read before it is looked at again.
const RECHECK: Duration = Duration::from_secs(5);
/// The theme every theme falls back to.
pub const HICOLOR: &str = "hicolor";

/// How a theme directory's icons fit sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryType {
    /// Its size only.
    Fixed,
    /// Any size from its minimum to its maximum (vector icons).
    Scalable,
    /// Its size give or take its threshold.
    Threshold,
}

/// A directory of a theme, as its `index.theme` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeDirectory {
    /// Its path under the theme's folder (`48x48/apps`, `scalable/mimetypes`).
    pub path: String,
    pub size: u32,
    pub scale: u32,
    pub kind: DirectoryType,
    pub min_size: u32,
    pub max_size: u32,
    pub threshold: u32,
    /// Its `Context` (`Applications`, `MimeTypes` …), where it says.
    pub context: Option<String>,
}

impl ThemeDirectory {
    /// The specification's `DirectoryMatchesSize`.
    pub fn matches(&self, size: u32, scale: u32) -> bool {
        if self.scale != scale {
            return false;
        }
        match self.kind {
            DirectoryType::Fixed => self.size == size,
            DirectoryType::Scalable => (self.min_size..=self.max_size).contains(&size),
            DirectoryType::Threshold => {
                (self.size.saturating_sub(self.threshold)..=self.size + self.threshold).contains(&size)
            }
        }
    }

    /// The specification's `DirectorySizeDistance` (a `Threshold` directory's range its size give or take its
    /// threshold, as GTK's): how far its icons are from `size` at `scale`, in pixels.
    pub fn distance(&self, size: u32, scale: u32) -> u32 {
        let wanted = size * scale;
        let (min, max) = match self.kind {
            DirectoryType::Fixed => (self.size, self.size),
            DirectoryType::Scalable => (self.min_size, self.max_size),
            DirectoryType::Threshold => (self.size.saturating_sub(self.threshold), self.size + self.threshold),
        };
        let (min, max) = (min * self.scale, max * self.scale);
        if wanted < min { min - wanted } else { wanted.saturating_sub(max) }
    }
}

/// A theme's `index.theme`, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeIndex {
    /// Its folder's name (what a theme is named by: `Adwaita`, `breeze-dark`).
    pub id: String,
    /// Its `Name` (in the user's language where it has one).
    pub name: String,
    pub comment: Option<String>,
    pub inherits: Vec<String>,
    pub directories: Vec<ThemeDirectory>,
    pub hidden: bool,
    pub example: Option<String>,
}

/// The user's language's `xx_YY@mod` forms, the most particular first (`LC_ALL`, `LC_MESSAGES`, `LANG`), as a desktop
/// entry's localized keys are chosen.
fn locale_forms() -> Vec<String> {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default();
    let raw = raw.split('.').next().unwrap_or("");
    if raw.is_empty() || raw == "C" || raw == "POSIX" {
        return Vec::new();
    }
    let (base, modifier) = match raw.split_once('@') {
        Some((b, m)) => (b, Some(m)),
        None => (raw, None),
    };
    let lang = base.split('_').next().unwrap_or(base);
    let mut forms = Vec::new();
    if let Some(m) = modifier {
        forms.push(format!("{base}@{m}"));
    }
    forms.push(base.to_string());
    if let Some(m) = modifier {
        forms.push(format!("{lang}@{m}"));
    }
    forms.push(lang.to_string());
    forms.dedup();
    forms
}

impl ThemeIndex {
    /// The `index.theme` text of the theme `id`; none where it has no `[Icon Theme]` group.
    pub fn parse(id: &str, text: &str) -> Option<ThemeIndex> {
        let mut groups: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut current: Option<String> = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                current = Some(name.to_string());
                groups.entry(name.to_string()).or_default();
                continue;
            }
            let (Some(group), Some((key, value))) = (&current, line.split_once('=')) else { continue };
            groups.get_mut(group).unwrap().entry(key.trim().to_string()).or_insert_with(|| value.trim().to_string());
        }
        let main = groups.get("Icon Theme")?;
        let list = |key: &str| -> Vec<String> {
            main.get(key)
                .map(|v| v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect())
                .unwrap_or_default()
        };
        let localized = |key: &str| -> Option<String> {
            locale_forms()
                .iter()
                .find_map(|f| main.get(&format!("{key}[{f}]")).cloned())
                .or_else(|| main.get(key).cloned())
        };
        let mut seen = HashSet::new();
        let directories = list("Directories")
            .into_iter()
            .chain(list("ScaledDirectories"))
            .filter(|d| seen.insert(d.clone()))
            .filter_map(|path| {
                let g = groups.get(&path)?;
                let number = |key: &str| g.get(key).and_then(|v| v.parse::<u32>().ok());
                let size = number("Size")?;
                let kind = match g.get("Type").map(String::as_str) {
                    Some("Fixed") => DirectoryType::Fixed,
                    Some("Scalable") => DirectoryType::Scalable,
                    _ => DirectoryType::Threshold,
                };
                Some(ThemeDirectory {
                    size,
                    scale: number("Scale").unwrap_or(1).max(1),
                    kind,
                    min_size: number("MinSize").unwrap_or(size),
                    max_size: number("MaxSize").unwrap_or(size),
                    threshold: number("Threshold").unwrap_or(2),
                    context: g.get("Context").cloned(),
                    path,
                })
            })
            .collect();
        Some(ThemeIndex {
            id: id.to_string(),
            name: localized("Name").filter(|n| !n.is_empty()).unwrap_or_else(|| id.to_string()),
            comment: localized("Comment").filter(|c| !c.is_empty()),
            inherits: list("Inherits"),
            directories,
            hidden: main.get("Hidden").is_some_and(|v| v == "true"),
            example: main.get("Example").cloned().filter(|e| !e.is_empty()),
        })
    }

    fn info(&self) -> IconThemeInfo {
        IconThemeInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            comment: self.comment.clone(),
            inherits: self.inherits.clone(),
            example: self.example.clone(),
        }
    }
}

/// A directory's file names, as last read.
struct Listing {
    names: HashSet<OsString>,
    modified: Option<SystemTime>,
    checked: Instant,
}

/// What is kept between lookups.
#[derive(Default)]
struct Kept {
    /// Each theme's index (none: no such theme), by its id.
    themes: HashMap<String, Option<ThemeIndex>>,
    /// Each directory's names, by its path.
    listings: HashMap<PathBuf, Listing>,
    /// Each lookup's answer: the theme, the names, the size, the scale.
    answers: HashMap<(String, Vec<String>, u32, u32), Option<PathBuf>>,
}

/// The icon themes of a set of base directories (the session's: [`IconThemes::session`]), what is read of them kept.
pub struct IconThemes {
    base_dirs: Vec<PathBuf>,
    fallback_dirs: Vec<PathBuf>,
    kept: Mutex<Kept>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
}

impl IconThemes {
    /// The themes of `base_dirs` (in their order, the first the strongest), the unthemed icons of `fallback_dirs`.
    pub fn at(base_dirs: Vec<PathBuf>, fallback_dirs: Vec<PathBuf>) -> IconThemes {
        IconThemes { base_dirs, fallback_dirs, kept: Mutex::new(Kept::default()) }
    }

    /// The specification's base directories as the environment has them: `$HOME/.icons`, `$XDG_DATA_HOME/icons`,
    /// each of `$XDG_DATA_DIRS`' `icons` (`/usr/local/share:/usr/share` where it is unset); `/usr/share/pixmaps` for
    /// the unthemed icons.
    pub fn from_env() -> IconThemes {
        let mut base = Vec::new();
        if let Some(home) = home() {
            base.push(home.join(".icons"));
        }
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| home().map(|h| h.join(".local/share")));
        base.extend(data_home.map(|d| d.join("icons")));
        let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty());
        let dirs = dirs.as_deref().unwrap_or("/usr/local/share:/usr/share");
        base.extend(dirs.split(':').filter(|d| !d.is_empty()).map(|d| Path::new(d).join("icons")));
        let mut seen = HashSet::new();
        base.retain(|d| seen.insert(d.clone()));
        IconThemes::at(base, vec![PathBuf::from("/usr/share/pixmaps")])
    }

    /// The session's (the environment's base directories, read once).
    pub fn session() -> &'static IconThemes {
        static SESSION: OnceLock<IconThemes> = OnceLock::new();
        SESSION.get_or_init(IconThemes::from_env)
    }

    /// Its base directories, the strongest first.
    pub fn base_dirs(&self) -> &[PathBuf] {
        &self.base_dirs
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Everything read forgotten: read again as it is next asked for (the user chose another theme, installed one).
    pub fn reload(&self) {
        *self.kept() = Kept::default();
    }

    /// The index of the theme `id` (the first base directory's), kept.
    fn index<'k>(&self, kept: &'k mut Kept, id: &str) -> Option<&'k ThemeIndex> {
        if !kept.themes.contains_key(id) {
            let index = (!id.is_empty() && !id.contains('/'))
                .then(|| {
                    self.base_dirs.iter().find_map(|base| {
                        let text = std::fs::read_to_string(base.join(id).join("index.theme")).ok()?;
                        ThemeIndex::parse(id, &text)
                    })
                })
                .flatten();
            kept.themes.insert(id.to_string(), index);
        }
        kept.themes.get(id).and_then(Option::as_ref)
    }

    /// The theme `id`, where it is installed.
    pub fn theme(&self, id: &str) -> Option<IconThemeInfo> {
        let mut kept = self.kept();
        self.index(&mut kept, id).map(ThemeIndex::info)
    }

    /// The themes installed (those not hidden: what a settings page offers), by their names.
    pub fn installed(&self) -> Vec<IconThemeInfo> {
        let mut ids = Vec::new();
        for base in &self.base_dirs {
            let Ok(entries) = std::fs::read_dir(base) else { continue };
            for e in entries.flatten() {
                if e.path().join("index.theme").is_file()
                    && let Some(id) = e.file_name().to_str()
                    && !ids.iter().any(|i| i == id)
                {
                    ids.push(id.to_string());
                }
            }
        }
        let mut kept = self.kept();
        let mut themes: Vec<IconThemeInfo> =
            ids.iter().filter_map(|id| self.index(&mut kept, id).filter(|t| !t.hidden).map(ThemeIndex::info)).collect();
        themes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
        themes
    }

    /// Whether `dir` has the file `name` (its names read once, again where it changed).
    fn has(kept: &mut Kept, dir: &Path, name: &str) -> bool {
        let now = Instant::now();
        let modified = |dir: &Path| std::fs::metadata(dir).and_then(|m| m.modified()).ok();
        let read = |dir: &Path| -> HashSet<OsString> {
            std::fs::read_dir(dir).map(|es| es.flatten().map(|e| e.file_name()).collect()).unwrap_or_default()
        };
        match kept.listings.get_mut(dir) {
            Some(l) if now.duration_since(l.checked) < RECHECK => {}
            Some(l) => {
                l.checked = now;
                let m = modified(dir);
                if m != l.modified {
                    l.modified = m;
                    l.names = read(dir);
                    kept.answers.clear();
                }
            }
            None => {
                let listing = Listing { modified: modified(dir), names: read(dir), checked: now };
                kept.listings.insert(dir.to_path_buf(), listing);
            }
        }
        kept.listings[dir].names.contains(std::ffi::OsStr::new(name))
    }

    /// The specification's `LookupIcon`: `name` in the theme `index` alone, at `size` and `scale`.
    fn lookup_in(&self, kept: &mut Kept, index: &ThemeIndex, name: &str, size: u32, scale: u32) -> Option<PathBuf> {
        let roots: Vec<PathBuf> = self.base_dirs.iter().map(|b| b.join(&index.id)).filter(|r| r.is_dir()).collect();
        for dir in index.directories.iter().filter(|d| d.matches(size, scale)) {
            for root in &roots {
                let folder = root.join(&dir.path);
                for ext in EXTENSIONS {
                    let file = format!("{name}.{ext}");
                    if Self::has(kept, &folder, &file) {
                        return Some(folder.join(file));
                    }
                }
            }
        }
        let mut best: Option<(u32, PathBuf)> = None;
        for dir in &index.directories {
            let distance = dir.distance(size, scale);
            if best.as_ref().is_some_and(|(d, _)| *d <= distance) {
                continue;
            }
            'roots: for root in &roots {
                let folder = root.join(&dir.path);
                for ext in EXTENSIONS {
                    let file = format!("{name}.{ext}");
                    if Self::has(kept, &folder, &file) {
                        best = Some((distance, folder.join(file)));
                        break 'roots;
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// The first of `names` found in the theme `theme` at `size` (in points) and `scale` (pixels a point), as the
    /// specification's `FindBestIcon`: each name tried in a theme, then in the themes it inherits, then `hicolor`,
    /// then (unthemed) in the base and fallback directories. None where no name is anywhere.
    pub fn lookup(&self, theme: &str, names: &[&str], size: u32, scale: u32) -> Option<PathBuf> {
        let names: Vec<&str> = names.iter().copied().filter(|n| !n.is_empty() && !n.contains('/')).collect();
        if names.is_empty() {
            return None;
        }
        let (size, scale) = (size.max(1), scale.max(1));
        let key = (theme.to_string(), names.iter().map(|n| n.to_string()).collect::<Vec<_>>(), size, scale);
        let mut kept = self.kept();
        if let Some(found) = kept.answers.get(&key) {
            // (a file gone meanwhile is looked for again)
            if found.as_ref().is_none_or(|p| p.is_file()) {
                return found.clone();
            }
        }
        let found = self.find(&mut kept, theme, &names, size, scale);
        kept.answers.insert(key, found.clone());
        found
    }

    fn find(&self, kept: &mut Kept, theme: &str, names: &[&str], size: u32, scale: u32) -> Option<PathBuf> {
        // The themes in the order looked in: the theme and its parents, depth first, each once; then hicolor.
        let mut order: Vec<String> = Vec::new();
        let mut stack = vec![theme.to_string()];
        while let Some(id) = stack.pop() {
            if order.contains(&id) {
                continue;
            }
            let Some(index) = self.index(kept, &id) else { continue };
            let parents = index.inherits.clone();
            order.push(id);
            stack.extend(parents.into_iter().rev());
        }
        if !order.iter().any(|t| t == HICOLOR) && self.index(kept, HICOLOR).is_some() {
            order.push(HICOLOR.to_string());
        }
        for id in &order {
            let index = self.index(kept, id)?.clone();
            for name in names {
                if let Some(found) = self.lookup_in(kept, &index, name, size, scale) {
                    return Some(found);
                }
            }
        }
        // (the specification's LookupFallbackIcon)
        for name in names {
            for dir in self.base_dirs.iter().chain(&self.fallback_dirs) {
                for ext in EXTENSIONS {
                    let file = format!("{name}.{ext}");
                    if Self::has(kept, dir, &file) {
                        return Some(dir.join(file));
                    }
                }
            }
        }
        None
    }
}

/// `name`'s generic fallbacks, as GTK's (`GTK_ICON_LOOKUP_GENERIC_FALLBACK`): the name, then each shorter one its
/// dashes make (`text-x-python` → `text-x-python`, `text-x`, `text`).
pub fn generic_fallbacks(name: &str) -> Vec<String> {
    let mut names = vec![name.to_string()];
    let mut rest = name;
    while let Some((head, _)) = rest.rsplit_once('-') {
        if head.is_empty() {
            break;
        }
        names.push(head.to_string());
        rest = head;
    }
    names
}

// ---- A file type's icon names ----------------------------------------------------------------------------------

/// The shared MIME database's icon names (its `icons` and `generic-icons` files, `type:icon` a line, each directory's
/// of `$XDG_DATA_HOME/mime` and `$XDG_DATA_DIRS`' `mime`, the strongest first): a type's own and its generic one.
#[derive(Clone, Debug, Default)]
pub struct MimeIcons {
    icons: HashMap<String, String>,
    generic: HashMap<String, String>,
}

impl MimeIcons {
    /// Read from the `mime` directories `dirs`, the strongest first.
    pub fn at(dirs: &[PathBuf]) -> MimeIcons {
        let mut out = MimeIcons::default();
        for dir in dirs {
            for (file, map) in [("icons", &mut out.icons), ("generic-icons", &mut out.generic)] {
                let Ok(text) = std::fs::read_to_string(dir.join(file)) else { continue };
                for line in text.lines() {
                    if let Some((mime, icon)) = line.trim().split_once(':')
                        && !mime.is_empty()
                        && !icon.is_empty()
                    {
                        map.entry(mime.to_string()).or_insert_with(|| icon.to_string());
                    }
                }
            }
        }
        out
    }

    /// The session's (the XDG data directories', read once).
    pub fn session() -> &'static MimeIcons {
        static SESSION: OnceLock<MimeIcons> = OnceLock::new();
        SESSION.get_or_init(|| {
            let data_home = std::env::var_os("XDG_DATA_HOME")
                .filter(|d| !d.is_empty())
                .map(PathBuf::from)
                .or_else(|| home().map(|h| h.join(".local/share")));
            let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty());
            let dirs = dirs.as_deref().unwrap_or("/usr/local/share:/usr/share");
            let mime: Vec<PathBuf> = data_home
                .into_iter()
                .chain(dirs.split(':').filter(|d| !d.is_empty()).map(PathBuf::from))
                .map(|d| d.join("mime"))
                .collect();
            MimeIcons::at(&mime)
        })
    }

    /// The names a type's icon is looked up by, as GIO's `g_content_type_get_icon` gives them: the database's icon
    /// of the type, the type with `-` for `/` (`application/pdf` → `application-pdf`), then (as GIO's generic ones)
    /// the database's generic icon, the generic icon of each of `parents` (the type's, nearest first) and
    /// `<media>-x-generic`.
    pub fn names(&self, mime_type: &str, parents: &[String]) -> Vec<String> {
        let mut names = Vec::new();
        let mut push = |n: String| {
            if !n.is_empty() && !names.contains(&n) {
                names.push(n)
            }
        };
        if let Some(icon) = self.icons.get(mime_type) {
            push(icon.clone());
        }
        push(mime_type.replace('/', "-"));
        if let Some(icon) = self.generic.get(mime_type) {
            push(icon.clone());
        }
        for parent in parents {
            if let Some(icon) = self.generic.get(parent) {
                push(icon.clone());
            }
        }
        if let Some((media, _)) = mime_type.split_once('/') {
            push(format!("{media}-x-generic"));
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_index_theme_is_read() {
        let index = ThemeIndex::parse(
            "Mine",
            "[Icon Theme]\nName=Mine\nName[tr]=Benim\nComment=Test\nInherits=Parent, hicolor\n\
             Directories=16x16/apps,scalable/apps,48x48/apps,broken\nScaledDirectories=16x16@2/apps\nExample=folder\n\n\
             [16x16/apps]\nSize=16\nType=Fixed\nContext=Applications\n\n[16x16@2/apps]\nSize=16\nScale=2\n\n\
             [scalable/apps]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\n\n[48x48/apps]\nSize=48\nThreshold=4\n",
        )
        .unwrap();
        assert_eq!(index.inherits, ["Parent", "hicolor"]);
        assert_eq!(index.example.as_deref(), Some("folder"));
        let paths: Vec<&str> = index.directories.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(
            paths,
            ["16x16/apps", "scalable/apps", "48x48/apps", "16x16@2/apps"],
            "a directory without a group left out"
        );
        let fixed = &index.directories[0];
        assert_eq!(
            (fixed.kind, fixed.size, fixed.scale, fixed.context.as_deref()),
            (DirectoryType::Fixed, 16, 1, Some("Applications"))
        );
        assert!(fixed.matches(16, 1) && !fixed.matches(16, 2) && !fixed.matches(17, 1));
        let scalable = &index.directories[1];
        assert!(scalable.matches(8, 1) && scalable.matches(512, 1) && !scalable.matches(600, 1));
        assert_eq!(scalable.distance(600, 1), 88);
        let threshold = &index.directories[2];
        assert_eq!(threshold.kind, DirectoryType::Threshold, "the default type");
        assert!(threshold.matches(44, 1) && threshold.matches(52, 1) && !threshold.matches(53, 1));
        assert_eq!((threshold.distance(32, 1), threshold.distance(64, 1), threshold.distance(48, 1)), (12, 12, 0));
        let scaled = &index.directories[3];
        assert!(scaled.matches(16, 2) && !scaled.matches(32, 1));
        assert_eq!((scaled.distance(32, 1), scaled.distance(40, 1)), (0, 4), "16 at 2: 28 to 36 pixels");
        assert_eq!(ThemeIndex::parse("x", "[Other]\nName=x\n"), None);
    }

    #[test]
    fn generic_fallbacks_drop_a_dash_each() {
        assert_eq!(generic_fallbacks("text-x-python"), ["text-x-python", "text-x", "text"]);
        assert_eq!(generic_fallbacks("folder"), ["folder"]);
    }

    #[test]
    fn a_types_names_are_gios() {
        let mut icons = MimeIcons::default();
        icons.icons.insert("application/x-shellscript".into(), "text-x-script".into());
        icons.generic.insert("application/x-shellscript".into(), "text-x-script".into());
        icons.generic.insert("text/plain".into(), "text-x-generic".into());
        assert_eq!(
            icons.names("application/x-shellscript", &["text/plain".into()]),
            ["text-x-script", "application-x-shellscript", "text-x-generic", "application-x-generic"]
        );
        assert_eq!(icons.names("image/png", &[]), ["image-png", "image-x-generic"]);
    }
}
