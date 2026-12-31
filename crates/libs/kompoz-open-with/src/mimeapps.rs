//! (stage 21) Which apps open which types on a freedesktop desktop (the MIME Applications Associations
//! specification 1.0.1, the Desktop Entry Specification's ids and directories): the XDG directories ([`XdgDirs`]),
//! the apps of their `applications` directories ([`Apps::scan`]: each desktop file id once, the first directory's),
//! the `mimeapps.list` files of every location, in their order (the desktop's own `<desktop>-mimeapps.list` before
//! each `mimeapps.list`; the config directories before the data directories' `applications`), and from them a
//! type's apps ([`Apps::for_types`]: the `[Default Applications]`, then the `[Added Associations]` and the desktop
//! files' `MimeType`, less the `[Removed Associations]` of a list before them), and "make default" written into the
//! user's own list as GLib writes it ([`set_default`]).
//!
//! Plain Rust over the files, tested on every host.

use crate::desktop_entry::{self, DesktopEntry, EntryLocale};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The XDG base directories and the desktop's names, as the environment gives them (a test's own).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct XdgDirs {
    /// `XDG_CONFIG_HOME` (`~/.config`): the user's `mimeapps.list`, the one "make default" writes.
    pub config_home: PathBuf,
    /// `XDG_CONFIG_DIRS` (`/etc/xdg`).
    pub config_dirs: Vec<PathBuf>,
    /// `XDG_DATA_HOME` (`~/.local/share`): the user's apps.
    pub data_home: PathBuf,
    /// `XDG_DATA_DIRS` (`/usr/local/share:/usr/share`).
    pub data_dirs: Vec<PathBuf>,
    /// `XDG_CURRENT_DESKTOP`'s names, as written (`KDE`; `ubuntu:GNOME` two).
    pub desktops: Vec<String>,
}

fn env_dirs(var: &str, default: &str) -> Vec<PathBuf> {
    let value = std::env::var(var).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string());
    value.split(':').filter(|d| d.starts_with('/')).map(PathBuf::from).collect()
}

fn env_dir(var: &str, home_relative: &str) -> PathBuf {
    match std::env::var(var) {
        Ok(v) if v.starts_with('/') => PathBuf::from(v),
        _ => PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(home_relative),
    }
}

impl XdgDirs {
    /// The process's (the specification's defaults where a variable isn't set or isn't absolute).
    pub fn from_env() -> XdgDirs {
        XdgDirs {
            config_home: env_dir("XDG_CONFIG_HOME", ".config"),
            config_dirs: env_dirs("XDG_CONFIG_DIRS", "/etc/xdg"),
            data_home: env_dir("XDG_DATA_HOME", ".local/share"),
            data_dirs: env_dirs("XDG_DATA_DIRS", "/usr/local/share:/usr/share"),
            desktops: std::env::var("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .split(':')
                .filter(|d| !d.is_empty())
                .map(str::to_string)
                .collect(),
        }
    }

    /// The `applications` directories, the first the strongest (the user's, then the data directories').
    pub fn application_dirs(&self) -> Vec<PathBuf> {
        std::iter::once(&self.data_home).chain(&self.data_dirs).map(|d| d.join("applications")).collect()
    }

    /// The `mimeapps.list` files of a directory, the desktop's own first (`kde-mimeapps.list`, lowercase).
    fn lists_in(&self, dir: &Path) -> Vec<PathBuf> {
        let mut lists: Vec<PathBuf> =
            self.desktops.iter().map(|d| dir.join(format!("{}-mimeapps.list", d.to_lowercase()))).collect();
        lists.push(dir.join("mimeapps.list"));
        lists
    }

    /// Where the lists and the apps are, in the specification's order: the config directories' lists, then each
    /// `applications` directory's lists and its apps.
    fn sources(&self) -> Vec<Source> {
        let mut sources = Vec::new();
        for dir in std::iter::once(&self.config_home).chain(&self.config_dirs) {
            sources.extend(self.lists_in(dir).into_iter().map(Source::List));
        }
        for (i, dir) in self.application_dirs().iter().enumerate() {
            sources.extend(self.lists_in(dir).into_iter().map(Source::List));
            sources.push(Source::Apps(i));
        }
        sources
    }

    /// The list "make default" writes: the user's own (`$XDG_CONFIG_HOME/mimeapps.list`).
    pub fn user_list(&self) -> PathBuf {
        self.config_home.join("mimeapps.list")
    }
}

enum Source {
    List(PathBuf),
    /// The apps of the `applications` directory of this index.
    Apps(usize),
}

/// A `mimeapps.list`'s three groups, by type (lowercase).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MimeAppsList {
    pub defaults: HashMap<String, Vec<String>>,
    pub added: HashMap<String, Vec<String>>,
    pub removed: HashMap<String, Vec<String>>,
}

impl MimeAppsList {
    /// A list's text read (other groups and comments left out; a type given twice in a group: its first).
    pub fn parse(text: &str) -> MimeAppsList {
        let mut list = MimeAppsList::default();
        let mut group: Option<&mut HashMap<String, Vec<String>>> = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                group = match line {
                    "[Default Applications]" => Some(&mut list.defaults),
                    "[Added Associations]" => Some(&mut list.added),
                    "[Removed Associations]" => Some(&mut list.removed),
                    _ => None,
                };
                continue;
            }
            if let (Some(g), Some((k, v))) = (group.as_deref_mut(), line.split_once('=')) {
                g.entry(k.trim().to_ascii_lowercase()).or_insert_with(|| desktop_entry::list(v));
            }
        }
        list
    }

    fn read(path: &Path) -> Option<MimeAppsList> {
        std::fs::read_to_string(path).ok().map(|t| MimeAppsList::parse(&t))
    }
}

/// An installed app: its desktop file id, where its file is, what it says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DesktopApp {
    pub id: String,
    pub file: PathBuf,
    pub entry: DesktopEntry,
    /// The index of the `applications` directory it is of.
    dir: usize,
}

impl DesktopApp {
    /// Its name in `locale` (its id where it has none).
    pub fn name(&self, locale: Option<&EntryLocale>) -> String {
        self.entry.localized("Name", locale).filter(|n| !n.is_empty()).unwrap_or_else(|| self.id.clone())
    }

    /// Its icon: a theme's name, or a file where its `Icon` is a path.
    pub fn icon(&self) -> Option<crate::AppIcon> {
        let icon = self.entry.string("Icon").filter(|i| !i.is_empty())?;
        Some(if icon.starts_with('/') {
            crate::AppIcon::File(PathBuf::from(icon))
        } else {
            crate::AppIcon::Named(icon)
        })
    }
}

/// The apps of the `applications` directories: every desktop file id once (the strongest directory's file; one
/// there that is hidden, not an app, not for this desktop or without its `TryExec` program hides those under it).
#[derive(Clone, Debug, Default)]
pub struct Apps {
    dirs: XdgDirs,
    /// The apps that can be used, by id.
    apps: HashMap<String, DesktopApp>,
    /// Each directory's usable apps' ids, sorted.
    by_dir: Vec<Vec<String>>,
}

/// The desktop files under `dir` (its subdirectories' too): their ids (the path below `dir` with `/` as `-`).
fn desktop_files(dir: &Path) -> Vec<(String, PathBuf)> {
    fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() || (kind.is_symlink() && path.is_dir()) {
                if depth < 8 {
                    walk(root, &path, depth + 1, out);
                }
            } else if path.extension().is_some_and(|x| x == "desktop")
                && let Ok(rel) = path.strip_prefix(root)
            {
                // (its parts joined, whatever separator the paths here have)
                let parts: Vec<_> = rel.iter().map(|p| p.to_string_lossy()).collect();
                let id = parts.join("-");
                out.push((id, path));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, 0, &mut out);
    out
}

impl Apps {
    /// The apps of `dirs`' directories, as they are now; `path` the directories `TryExec` programs are looked for in.
    pub fn scan(dirs: &XdgDirs, path: &[PathBuf]) -> Apps {
        let mut seen = HashSet::new();
        let mut apps = HashMap::new();
        let mut by_dir = Vec::new();
        for (i, dir) in dirs.application_dirs().iter().enumerate() {
            let mut ids = Vec::new();
            let mut files = desktop_files(dir);
            files.sort();
            for (id, file) in files {
                if !seen.insert(id.clone()) {
                    continue; // (a stronger directory's file of that id)
                }
                let Some(entry) = DesktopEntry::read(&file) else { continue };
                let usable = entry.is_application()
                    && entry.is_shown_in(&dirs.desktops)
                    && entry.try_exec_found(path)
                    && (entry.raw("Exec").is_some() || entry.boolean("DBusActivatable"));
                if usable {
                    ids.push(id.clone());
                    apps.insert(id.clone(), DesktopApp { id, file, entry, dir: i });
                }
            }
            by_dir.push(ids);
        }
        Apps { dirs: dirs.clone(), apps, by_dir }
    }

    /// The app of an id, if it is installed and can be used.
    pub fn get(&self, id: &str) -> Option<&DesktopApp> {
        self.apps.get(id)
    }

    /// The apps for `types` (a type then its parents, the nearest first), each once: the default first (the first
    /// installed one a list's `[Default Applications]` names for the type, the nearest type's first; else the
    /// first app of the type's associations), then the type's associations, then its parents'.
    pub fn for_types(&self, types: &[String]) -> (Vec<&DesktopApp>, Option<&DesktopApp>) {
        let sources = self.dirs.sources();
        let lists: Vec<(usize, MimeAppsList)> = sources
            .iter()
            .enumerate()
            .filter_map(|(i, s)| match s {
                Source::List(p) => MimeAppsList::read(p).map(|l| (i, l)),
                Source::Apps(_) => None,
            })
            .collect();
        let list_at = |i: usize| lists.iter().find(|(at, _)| *at == i).map(|(_, l)| l);
        let mut all: Vec<&DesktopApp> = Vec::new();
        let mut default = None;
        for t in types {
            let t = t.to_ascii_lowercase();
            if default.is_none() {
                default =
                    lists.iter().filter_map(|(_, l)| l.defaults.get(&t)).flatten().find_map(|id| self.apps.get(id));
            }
            let mut removed: HashSet<&str> = HashSet::new();
            let mut associated: Vec<&DesktopApp> = Vec::new();
            for (i, source) in sources.iter().enumerate() {
                match source {
                    Source::List(_) => {
                        let Some(l) = list_at(i) else { continue };
                        for id in l.added.get(&t).into_iter().flatten() {
                            if !removed.contains(id.as_str())
                                && let Some(app) = self.apps.get(id)
                            {
                                associated.push(app);
                            }
                        }
                        removed.extend(l.removed.get(&t).into_iter().flatten().map(String::as_str));
                    }
                    Source::Apps(dir) => {
                        for id in self.by_dir.get(*dir).into_iter().flatten() {
                            let app = &self.apps[id];
                            if app.dir == *dir && !removed.contains(id.as_str()) && app.entry.declares(&t) {
                                associated.push(app);
                            }
                        }
                    }
                }
            }
            if default.is_none() {
                default = associated.first().copied();
            }
            for app in associated {
                if !all.iter().any(|a| a.id == app.id) {
                    all.push(app);
                }
            }
        }
        if let Some(d) = default {
            all.retain(|a| a.id != d.id);
            all.insert(0, d);
        }
        (all, default)
    }
}

// ---- "Make default" ------------------------------------------------------------------------------------------------

/// A list's lines with `group`'s `key` set to `value` (its line replaced where it has one, else added at the
/// group's end; the group added at the end where there is none), or taken out (`value` none); the other lines as
/// they were.
fn set_key(lines: &mut Vec<String>, group: &str, key: &str, value: Option<&str>) {
    let header = format!("[{group}]");
    let start = lines.iter().position(|l| l.trim() == header);
    let Some(start) = start else {
        if let Some(v) = value {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(header);
            lines.push(format!("{key}={v}"));
        }
        return;
    };
    let end =
        lines[start + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |e| start + 1 + e);
    let at =
        (start + 1..end).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key)));
    match (at, value) {
        (Some(i), Some(v)) => lines[i] = format!("{key}={v}"),
        (Some(i), None) => {
            lines.remove(i);
        }
        (None, Some(v)) => {
            // (after the group's last key, before the blank lines that end it)
            let mut i = end;
            while i > start + 1 && lines[i - 1].trim().is_empty() {
                i -= 1;
            }
            lines.insert(i, format!("{key}={v}"));
        }
        (None, None) => {}
    }
}

fn joined(ids: &[String]) -> String {
    ids.iter().map(|i| format!("{};", i.replace(';', "\\;"))).collect()
}

/// `text` (a `mimeapps.list`'s, maybe empty) with `app_id` made the default of `mime_type`, as GLib's
/// `g_app_info_set_as_default_for_type` writes it: the type's `[Default Applications]` the app, its
/// `[Added Associations]` the app first (the others after it), and the app out of its `[Removed Associations]`.
pub fn with_default(text: &str, app_id: &str, mime_type: &str) -> String {
    let list = MimeAppsList::parse(text);
    let t = mime_type.to_ascii_lowercase();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    set_key(&mut lines, "Default Applications", mime_type, Some(&joined(&[app_id.to_string()])));
    let mut added = vec![app_id.to_string()];
    added.extend(list.added.get(&t).into_iter().flatten().filter(|i| *i != app_id).cloned());
    set_key(&mut lines, "Added Associations", mime_type, Some(&joined(&added)));
    if let Some(removed) = list.removed.get(&t) {
        let rest: Vec<String> = removed.iter().filter(|i| *i != app_id).cloned().collect();
        set_key(&mut lines, "Removed Associations", mime_type, (!rest.is_empty()).then(|| joined(&rest)).as_deref());
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// `app_id` made the default of `mime_type` in the user's own list ([`XdgDirs::user_list`]), written whole (a
/// file beside it renamed over it).
pub fn set_default(dirs: &XdgDirs, app_id: &str, mime_type: &str) -> std::io::Result<()> {
    let path = dirs.user_list();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    std::fs::create_dir_all(&dirs.config_home)?;
    let temporary = dirs.config_home.join(format!(".mimeapps.list.{}.kompoz", std::process::id()));
    std::fs::write(&temporary, with_default(&text, app_id, mime_type))?;
    std::fs::rename(&temporary, &path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}
