//! The freedesktop.org recent files list, `recently-used.xbel` ([the desktop bookmark spec]: XBEL with its
//! `bookmark` and `mime` metadata), as GTK's `GtkRecentManager` (GLib's `GBookmarkFile`) and KDE's apps read and
//! write it: a bookmark per file (`href` its `file://` URI, `added`, `modified`, `visited`), its MIME type, the
//! groups it is in, whether it is private, the apps that used it (`name`, `exec`, `modified`, `count`).
//!
//! [`XbelFile`] is a list in a file: each change made under an exclusive lock of the file (another KompozR app's
//! change waits; one that replaced the file meanwhile is seen and its file locked again), written to a new file
//! beside it and renamed over it (a reader never sees half a list), what other apps wrote kept as it was; at most
//! [`XbelFile::with_max_items`] bookmarks kept, the least lately used dropped. Linux's is the user's
//! (`$XDG_DATA_HOME/recently-used.xbel`); Android's the app's own, in its files.
//!
//! [the desktop bookmark spec]: https://www.freedesktop.org/wiki/Specifications/desktop-bookmark-spec/

use crate::xml::{self, Document, Element, Node};
use crate::{RecentApplication, RecentEntry, RecentFile, RecentFilesBackend, RecentFilesError, RecentFilesFeature};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const BOOKMARK_NS: &str = "http://www.freedesktop.org/standards/desktop-bookmarks";
const MIME_NS: &str = "http://www.freedesktop.org/standards/shared-mime-info";
/// The metadata's owner the spec names for its own (`bookmark:` and `mime:`) elements.
const OWNER: &str = "http://freedesktop.org";
/// The largest list read (a bigger file isn't a recent files list: refused, not read into memory).
const MAX_BYTES: u64 = 32 << 20;

// ---- Times: the spec's ISO 8601 (`2026-12-11T15:00:06.274000Z`), as milliseconds since the epoch ---------------------

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The civil date of a day since 1970-01-01.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// An ISO 8601 time (`YYYY-MM-DDTHH:MM:SS`, a fraction, `Z` or an offset `±HH:MM`) as milliseconds since the
/// epoch; a number alone is seconds (an old list's `timestamp`).
pub(crate) fn parse_time(text: &str) -> Option<i64> {
    let t = text.trim();
    if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) {
        return t.parse::<i64>().ok().map(|s| s * 1000);
    }
    let b = t.as_bytes();
    if b.len() < 19
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't' | b' ')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let num =
        |r: std::ops::Range<usize>| t.get(r).filter(|s| s.bytes().all(|c| c.is_ascii_digit()))?.parse::<i64>().ok();
    let (y, mo, d, h, mi, s) = (num(0..4)?, num(5..7)?, num(8..10)?, num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let mut rest = &t[19..];
    let mut ms = 0;
    if let Some(frac) = rest.strip_prefix('.').or_else(|| rest.strip_prefix(',')) {
        let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let first3 = format!("{:0<3}", &frac[..digits.min(3)]);
        ms = first3.parse::<i64>().ok()?;
        rest = &frac[digits..];
    }
    let offset = match rest {
        "" | "Z" | "z" => 0,
        o if o.len() == 6 && (o.starts_with('+') || o.starts_with('-')) && &o[3..4] == ":" => {
            let sign = if o.starts_with('-') { -1 } else { 1 };
            sign * (o[1..3].parse::<i64>().ok()? * 60 + o[4..6].parse::<i64>().ok()?)
        }
        _ => return None,
    };
    let secs = days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + s - offset * 60;
    Some(secs * 1000 + ms)
}

/// Milliseconds since the epoch as GLib writes a time (microseconds, UTC): `2026-12-11T15:00:06.274000Z`.
pub(crate) fn format_time(ms: i64) -> String {
    let (secs, ms) = (ms.div_euclid(1000), ms.rem_euclid(1000));
    let (days, day) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}000Z", day / 3600, day % 3600 / 60, day % 60, ms)
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

// ---- file:// URIs ------------------------------------------------------------------------------------------------

/// A path's `file://` URI as GLib's `g_filename_to_uri` writes it: its bytes percent-encoded but for letters,
/// digits and `-._~!$&'()*+,/:=@`.
pub(crate) fn file_uri(path: &Path) -> String {
    #[cfg(unix)]
    let bytes = std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()).to_vec();
    #[cfg(not(unix))]
    let bytes = path.to_string_lossy().replace('\\', "/").into_bytes();
    let mut out = String::from("file://");
    if !bytes.starts_with(b"/") {
        out.push('/');
    }
    for b in bytes {
        if b.is_ascii_alphanumeric() || b"-._~!$&'()*+,/:=@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A `file://` URI's path (`file:///home/…`, `file://localhost/home/…`); none for another kind of URI.
pub(crate) fn path_of_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.split(['?', '#']).next().unwrap_or(rest).as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(byte) = bytes
                .get(i + 1..i + 3)
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    #[cfg(unix)]
    return Some(PathBuf::from(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(out)));
    #[cfg(not(unix))]
    let path = String::from_utf8_lossy(&out).into_owned();
    // (Windows: as GLib's g_filename_from_uri there, `/C:/a` is `C:\a`)
    #[cfg(windows)]
    let path = {
        let b = path.as_bytes();
        let drive = b.len() >= 3 && b[1].is_ascii_alphabetic() && b[2] == b':';
        path[usize::from(drive)..].replace('/', "\\")
    };
    #[cfg(not(unix))]
    Some(PathBuf::from(path))
}

// ---- The list ----------------------------------------------------------------------------------------------------

/// An empty list as GLib starts one.
pub(crate) fn empty_list() -> Document {
    let mut root = Element::new("xbel");
    root.attributes = vec![
        ("version".into(), "1.0".into()),
        ("xmlns:bookmark".into(), BOOKMARK_NS.into()),
        ("xmlns:mime".into(), MIME_NS.into()),
    ];
    root.children.push(Node::Text("\n".into()));
    Document {
        before: vec![Node::Other("<?xml version=\"1.0\" encoding=\"UTF-8\"?>".into()), Node::Text("\n".into())],
        root,
        after: vec![Node::Text("\n".into())],
    }
}

/// A list's text read; empty (or only spaces) an empty list.
pub(crate) fn read_list(text: &str) -> Result<Document, RecentFilesError> {
    if text.trim().is_empty() {
        return Ok(empty_list());
    }
    let doc = xml::parse(text)
        .map_err(|e| RecentFilesError::Failed(format!("not a recent files list ({} at byte {})", e.1, e.0)))?;
    if doc.root.name != "xbel" {
        return Err(RecentFilesError::Failed("not a recent files list (no xbel element)".into()));
    }
    Ok(doc)
}

/// The prefix a document's root declares for the namespace `ns` (`bookmark`), declared as `wanted` where none is.
fn prefix_for(root: &mut Element, ns: &str, wanted: &str) -> String {
    if let Some((name, _)) = root.attributes.iter().find(|(n, v)| n.starts_with("xmlns:") && v == ns) {
        return name["xmlns:".len()..].to_string();
    }
    root.set_attribute(&format!("xmlns:{wanted}"), ns);
    wanted.to_string()
}

/// The local part of a qualified name whose prefix declares `ns` in `root` (`bookmark:group` → `group`).
fn local<'a>(name: &'a str, prefixes: &[String]) -> Option<&'a str> {
    let (prefix, local) = name.split_once(':')?;
    prefixes.iter().any(|p| p == prefix).then_some(local)
}

/// The prefixes `root` declares for `ns` (a list may declare one twice, as `bookmark` and another name).
fn prefixes(root: &Element, ns: &str) -> Vec<String> {
    let mut out: Vec<String> = root
        .attributes
        .iter()
        .filter(|(n, v)| n.starts_with("xmlns:") && v == ns)
        .map(|(n, _)| n[6..].to_string())
        .collect();
    if out.is_empty() {
        out.push(if ns == MIME_NS { "mime" } else { "bookmark" }.to_string());
    }
    out
}

/// The metadata element of a bookmark the spec's own data is in (`info/metadata[@owner=http://freedesktop.org]`).
fn metadata(bookmark: &Element) -> Option<&Element> {
    bookmark.child("info")?.elements().find(|e| e.name == "metadata" && e.attribute("owner") == Some(OWNER))
}

fn metadata_mut(bookmark: &mut Element) -> &mut Element {
    let info = bookmark.child_or_new("info");
    let at = info
        .children
        .iter()
        .position(|n| matches!(n, Node::Element(e) if e.name == "metadata" && e.attribute("owner") == Some(OWNER)));
    let at = match at {
        Some(at) => at,
        None => {
            let mut m = Element::new("metadata");
            m.set_attribute("owner", OWNER);
            info.children.push(Node::Element(m));
            info.children.len() - 1
        }
    };
    match &mut info.children[at] {
        Node::Element(e) => e,
        _ => unreachable!("the metadata found is an element"),
    }
}

/// An application's `exec` as the list keeps it, read: GLib quotes it (`'okular %u'`), KDE doesn't.
fn unquote_exec(exec: &str) -> String {
    let t = exec.trim();
    if t.len() >= 2 && t.starts_with('\'') && t.ends_with('\'') && !t[1..t.len() - 1].contains('\'') {
        return t[1..t.len() - 1].to_string();
    }
    t.to_string()
}

/// A bookmark as a recent file (none where it isn't a local file's).
fn recent_of(bookmark: &Element, bns: &[String], mns: &[String]) -> Option<RecentFile> {
    let path = path_of_uri(bookmark.attribute("href")?)?;
    let time = |name: &str| bookmark.attribute(name).and_then(parse_time);
    let mut file = RecentFile {
        path,
        mime_type: String::new(),
        added: time("added"),
        modified: time("modified"),
        visited: time("visited"),
        applications: Vec::new(),
        groups: Vec::new(),
        is_private: false,
    };
    if let Some(meta) = metadata(bookmark) {
        for e in meta.elements() {
            if local(&e.name, mns) == Some("mime-type") {
                file.mime_type = e.attribute("type").unwrap_or_default().to_string();
            }
            match local(&e.name, bns) {
                Some("groups") => {
                    file.groups =
                        e.elements().filter(|g| local(&g.name, bns) == Some("group")).map(|g| g.text()).collect()
                }
                Some("applications") => {
                    for a in e.elements().filter(|a| local(&a.name, bns) == Some("application")) {
                        file.applications.push(RecentApplication {
                            name: a.attribute("name").unwrap_or_default().to_string(),
                            exec: unquote_exec(a.attribute("exec").unwrap_or_default()),
                            count: a.attribute("count").and_then(|c| c.trim().parse().ok()).unwrap_or(1),
                            modified: a.attribute("modified").or_else(|| a.attribute("timestamp")).and_then(parse_time),
                        })
                    }
                }
                Some("private") => file.is_private = true,
                _ => {}
            }
        }
    }
    Some(file)
}

/// The local files of a list, the latest used first (by when it was last changed or visited), each once (at its
/// latest).
pub(crate) fn files_of(doc: &Document) -> Vec<RecentFile> {
    let (bns, mns) = (prefixes(&doc.root, BOOKMARK_NS), prefixes(&doc.root, MIME_NS));
    let mut out: Vec<RecentFile> = Vec::new();
    for b in doc.root.elements().filter(|e| e.name == "bookmark") {
        let Some(file) = recent_of(b, &bns, &mns) else { continue };
        match out.iter_mut().find(|f| f.path == file.path) {
            Some(known) if known.last_used() < file.last_used() => *known = file,
            Some(_) => {}
            None => out.push(file),
        }
    }
    out.sort_by_key(|f| std::cmp::Reverse(f.last_used()));
    out
}

/// `entry` noted in the list at `now`: its bookmark made (added now) or found by its path, changed and visited
/// now, its type set, its groups added, its app's count raised (the app added once).
pub(crate) fn add_entry(doc: &mut Document, entry: &RecentEntry, now: i64) {
    let bp = prefix_for(&mut doc.root, BOOKMARK_NS, "bookmark");
    let mp = prefix_for(&mut doc.root, MIME_NS, "mime");
    let stamp = format_time(now);
    let at = doc.root.children.iter().position(|n| {
        matches!(n, Node::Element(e) if e.name == "bookmark"
            && e.attribute("href").and_then(path_of_uri).is_some_and(|p| p == entry.path))
    });
    let at = match at {
        Some(at) => at,
        None => {
            let mut b = Element::new("bookmark");
            b.set_attribute("href", file_uri(&entry.path));
            b.set_attribute("added", stamp.clone());
            // (after the last child's line, before the closing tag's: one bookmark a line, as GLib writes them)
            let end = doc.root.children.len()
                - usize::from(matches!(doc.root.children.last(), Some(Node::Text(t)) if t.trim().is_empty()));
            doc.root.children.insert(end, Node::Text("\n  ".into()));
            doc.root.children.insert(end + 1, Node::Element(b));
            end + 1
        }
    };
    let Node::Element(bookmark) = &mut doc.root.children[at] else { unreachable!("a bookmark is an element") };
    bookmark.set_attribute("modified", stamp.clone());
    bookmark.set_attribute("visited", stamp.clone());
    let meta = metadata_mut(bookmark);
    if !entry.mime_type.is_empty() {
        meta.child_or_new(&format!("{mp}:mime-type")).set_attribute("type", entry.mime_type.clone());
    }
    if !entry.groups.is_empty() {
        let groups = meta.child_or_new(&format!("{bp}:groups"));
        for g in &entry.groups {
            if !groups.elements().any(|e| e.text() == *g) {
                let mut e = Element::new(&format!("{bp}:group"));
                e.children.push(Node::Text(xml::escape(g)));
                groups.children.push(Node::Element(e));
            }
        }
    }
    if !entry.app_name.is_empty() {
        let apps = meta.child_or_new(&format!("{bp}:applications"));
        let app_tag = format!("{bp}:application");
        let found =
            apps.elements_mut().find(|a| a.name == app_tag && a.attribute("name") == Some(entry.app_name.as_str()));
        let app = match found {
            Some(app) => app,
            None => {
                let mut a = Element::new(&app_tag);
                a.set_attribute("name", entry.app_name.clone());
                apps.children.push(Node::Element(a));
                let Some(Node::Element(a)) = apps.children.last_mut() else { unreachable!("just pushed") };
                a
            }
        };
        let count = app.attribute("count").and_then(|c| c.trim().parse::<u32>().ok()).unwrap_or(0);
        // (GLib's: the command quoted for the shell)
        app.set_attribute("exec", format!("'{}'", entry.app_exec.replace('\'', "'\\''")));
        app.set_attribute("modified", stamp);
        app.set_attribute("count", (count.saturating_add(1)).to_string());
        app.attributes.retain(|(n, _)| n != "timestamp");
    }
    if entry.is_private {
        meta.child_or_new(&format!("{bp}:private"));
    }
}

/// The bookmarks of the local file `path` taken out of the list; whether there was one.
pub(crate) fn remove_path(doc: &mut Document, path: &Path) -> bool {
    let before = doc.root.children.len();
    let mut keep = Vec::with_capacity(before);
    for n in std::mem::take(&mut doc.root.children) {
        let is_it = matches!(&n, Node::Element(e) if e.name == "bookmark"
            && e.attribute("href").and_then(path_of_uri).is_some_and(|p| p == path));
        if is_it {
            // (its line's indent goes with it)
            if matches!(keep.last(), Some(Node::Text(t)) if t.trim().is_empty()) {
                keep.pop();
            }
        } else {
            keep.push(n);
        }
    }
    doc.root.children = keep;
    doc.root.children.len() != before
}

/// The list's bookmarks taken out but the `max` latest used (none taken where there are no more).
pub(crate) fn cap(doc: &mut Document, max: usize) {
    let used = |e: &Element| {
        ["modified", "visited", "added"]
            .iter()
            .filter_map(|a| e.attribute(a).and_then(parse_time))
            .max()
            .unwrap_or(i64::MIN)
    };
    let mut times: Vec<i64> = doc
        .root
        .children
        .iter()
        .filter_map(|n| if let Node::Element(e) = n { (e.name == "bookmark").then(|| used(e)) } else { None })
        .collect();
    if times.len() <= max {
        return;
    }
    times.sort_unstable_by(|a, b| b.cmp(a));
    let oldest_kept = times[max - 1];
    // (those used at the oldest kept time: the first of them in the list kept until there are `max`)
    let mut room = max - times.iter().filter(|&&t| t > oldest_kept).count();
    let mut keep = Vec::new();
    for n in std::mem::take(&mut doc.root.children) {
        let drop = match &n {
            Node::Element(e) if e.name == "bookmark" => {
                let t = used(e);
                if t > oldest_kept {
                    false
                } else if t == oldest_kept && room > 0 {
                    room -= 1;
                    false
                } else {
                    true
                }
            }
            _ => false,
        };
        if drop {
            if matches!(keep.last(), Some(Node::Text(t)) if t.trim().is_empty()) {
                keep.pop();
            }
        } else {
            keep.push(n);
        }
    }
    doc.root.children = keep;
}

/// Every bookmark taken out.
pub(crate) fn clear(doc: &mut Document) {
    doc.root.children.retain(|n| !matches!(n, Node::Element(e) if e.name == "bookmark"));
    let only_space = doc.root.children.iter().all(|n| matches!(n, Node::Text(t) if t.trim().is_empty()));
    if only_space {
        doc.root.children = vec![Node::Text("\n".into())];
    }
}

// ---- The list's file ---------------------------------------------------------------------------------------------

/// A recent files list in an XBEL file: Linux's the user's (`recently-used.xbel` in `$XDG_DATA_HOME`), Android's the
/// app's own (module docs).
pub struct XbelFile {
    path: PathBuf,
    max_items: usize,
}

impl XbelFile {
    /// The list in the file `path` (made at the first change where it isn't there), at most 1000 bookmarks.
    pub fn at(path: impl Into<PathBuf>) -> XbelFile {
        XbelFile { path: path.into(), max_items: 1000 }
    }

    /// This list keeping at most `max_items` bookmarks (at least one), the least lately used dropped as a change
    /// is written.
    pub fn with_max_items(self, max_items: usize) -> XbelFile {
        XbelFile { max_items: max_items.max(1), ..self }
    }

    /// The file it is in.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read_text(file: &mut File, path: &Path) -> Result<String, RecentFilesError> {
        if file.metadata().map(|m| m.len()).unwrap_or(0) > MAX_BYTES {
            return Err(RecentFilesError::Failed(format!("{} is too large for a recent files list", path.display())));
        }
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(|e| RecentFilesError::Failed(format!("{}: {e}", path.display())))?;
        Ok(text)
    }

    /// The list read as it is now (no lock: a list is only ever replaced whole).
    fn read(&self) -> Result<Document, RecentFilesError> {
        match File::open(&self.path) {
            Ok(mut file) => read_list(&Self::read_text(&mut file, &self.path)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(empty_list()),
            Err(e) => Err(RecentFilesError::Failed(format!("{}: {e}", self.path.display()))),
        }
    }

    /// The list's file opened (made where it isn't there) and locked, the file at the path the one locked.
    fn lock(&self) -> Result<File, RecentFilesError> {
        let fail = |e: std::io::Error| RecentFilesError::Failed(format!("{}: {e}", self.path.display()));
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(fail)?;
        }
        let open = || -> std::io::Result<File> {
            let mut options = OpenOptions::new();
            options.read(true).write(true).create(true).truncate(false);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let file = options.open(&self.path)?;
            file.lock()?;
            Ok(file)
        };
        // (a change that renamed its file over ours while we waited: the new one is the list, locked again)
        // (as long as others keep replacing it, up to half a minute: one waiting is woken by each change it missed)
        #[cfg(unix)]
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        #[cfg(unix)]
        while std::time::Instant::now() < deadline {
            use std::os::unix::fs::MetadataExt;
            let file = open().map_err(fail)?;
            let locked = file.metadata().map_err(fail)?;
            if std::fs::metadata(&self.path).is_ok_and(|now| now.ino() == locked.ino() && now.dev() == locked.dev()) {
                return Ok(file);
            }
        }
        #[cfg(not(unix))]
        return open().map_err(fail);
        #[cfg(unix)]
        Err(RecentFilesError::Failed(format!("{} keeps being replaced", self.path.display())))
    }

    /// `change` made to the list under its lock, written back where it changed it.
    fn change(&self, change: impl FnOnce(&mut Document) -> bool) -> Result<(), RecentFilesError> {
        let mut file = self.lock()?;
        let mut doc = read_list(&Self::read_text(&mut file, &self.path)?)?;
        if !change(&mut doc) {
            return Ok(());
        }
        cap(&mut doc, self.max_items);
        let text = xml::write(&doc);
        let fail = |e: std::io::Error| RecentFilesError::Failed(format!("{}: {e}", self.path.display()));
        let name = self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let part = self.path.with_file_name(format!(".{name}.{}.part", std::process::id()));
        let written = (|| {
            let mut options = OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let mut out = options.open(&part)?;
            out.write_all(text.as_bytes())?;
            out.sync_all()?;
            std::fs::rename(&part, &self.path)
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        // (the lock, `file`'s, held until the new file is in place)
        written.map_err(fail)
    }
}

impl RecentFilesBackend for XbelFile {
    fn is_available(&self, _: RecentFilesFeature) -> bool {
        true
    }

    fn add(&self, entry: &RecentEntry) -> Result<(), RecentFilesError> {
        let now = now_ms();
        self.change(|doc| {
            add_entry(doc, entry, now);
            true
        })
    }

    fn list(&self) -> Result<Vec<RecentFile>, RecentFilesError> {
        Ok(files_of(&self.read()?))
    }

    fn remove(&self, path: &Path) -> Result<(), RecentFilesError> {
        if !self.path.exists() {
            return Ok(());
        }
        self.change(|doc| remove_path(doc, path))
    }

    fn clear(&self) -> Result<(), RecentFilesError> {
        if !self.path.exists() {
            return Ok(());
        }
        self.change(|doc| {
            let had = doc.root.elements().any(|e| e.name == "bookmark");
            clear(doc);
            had
        })
    }
}

/// The user's list on Linux: `$XDG_DATA_HOME/recently-used.xbel` (an absolute one), else
/// `$HOME/.local/share/recently-used.xbel`, as GTK's and KDE's apps have it; `var` the environment's.
pub(crate) fn user_list_path(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    let data = var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| var("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join("recently-used.xbel"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0" xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks" xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info">
  <bookmark href="file:///home/ali/Belgeler/Rapor%20son.pdf" added="2026-05-29T21:54:34Z" modified="2026-12-11T15:00:06.274000Z" visited="2026-12-11T15:00:06Z">
    <title>Rapor</title>
    <info>
      <metadata owner="http://freedesktop.org">
        <mime:mime-type type="application/pdf"/>
        <bookmark:groups><bookmark:group>okular</bookmark:group></bookmark:groups>
        <bookmark:applications>
          <bookmark:application name="okular" exec="okular %u" modified="2026-12-11T15:00:06Z" count="2"/>
          <bookmark:application name="gedit" exec="&apos;gedit %u&apos;" timestamp="1765000000" count="1"/>
        </bookmark:applications>
      </metadata>
      <metadata owner="http://example.org/other"><x:thing xmlns:x="urn:x">kept</x:thing></metadata>
    </info>
  </bookmark>
  <bookmark href="https://example.org/x" modified="2026-12-20T10:00:00Z"/>
  <bookmark href="file:///home/ali/M%C3%BCzik/a&amp;b.mp3" modified="2026-12-24T09:30:00Z"/>
  <bookmark href="file://localhost/home/ali/notlar.txt" visited="2026-12-01T08:00:00+03:00"><info><metadata owner="http://freedesktop.org"><bookmark:private/></metadata></info></bookmark>
</xbel>
"#;

    fn entry(path: &str, app: &str) -> RecentEntry {
        RecentEntry {
            path: PathBuf::from(path),
            mime_type: "text/plain".into(),
            app_name: app.into(),
            app_exec: format!("{app} %u"),
            groups: vec![],
            is_private: false,
        }
    }

    #[test]
    fn times_are_read_and_written_as_glib_does() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-12-11T15:00:06.274000Z"), Some(1_797_001_206_274));
        assert_eq!(format_time(1_797_001_206_274), "2026-12-11T15:00:06.274000Z");
        assert_eq!(parse_time("2026-12-11T18:00:06+03:00"), Some(1_797_001_206_000), "an offset");
        assert_eq!(parse_time("2026-12-11T15:00:06.5Z"), Some(1_797_001_206_500));
        assert_eq!(parse_time("1765000000"), Some(1_765_000_000_000), "an old list's seconds");
        assert_eq!(format_time(951_782_400_000), "2000-02-29T00:00:00.000000Z", "a leap day");
        for bad in ["", "2026-13-01T00:00:00Z", "2026-12-11 15:00", "2026-12-11T15:00:06Q", "2026-12-11T15:00:06."] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
        for ms in [0, 1, 86_399_999, 1_797_001_206_274, -1_000, 4_102_444_800_000] {
            assert_eq!(parse_time(&format_time(ms)), Some(ms));
        }
    }

    #[test]
    fn file_uris_are_written_and_read_as_glib_does() {
        assert_eq!(file_uri(Path::new("/home/ali/Rapor son.pdf")), "file:///home/ali/Rapor%20son.pdf");
        assert_eq!(file_uri(Path::new("/home/ali/Müzik/a&b#1?.mp3")), "file:///home/ali/M%C3%BCzik/a&b%231%3F.mp3");
        assert_eq!(
            path_of_uri("file:///home/ali/M%C3%BCzik/a&b%231%3F.mp3"),
            Some(PathBuf::from("/home/ali/Müzik/a&b#1?.mp3"))
        );
        assert_eq!(path_of_uri("file://localhost/etc/x"), Some(PathBuf::from("/etc/x")));
        assert_eq!(path_of_uri("https://example.org/x"), None);
        assert_eq!(path_of_uri("file://host/x"), None, "another machine's");
        // GLib's on Windows: backslashes slashes, a slash before the drive letter, and back
        #[cfg(windows)]
        {
            let path = Path::new(r"C:\Users\ali\Rapor son.pdf");
            assert_eq!(file_uri(path), "file:///C:/Users/ali/Rapor%20son.pdf");
            assert_eq!(path_of_uri("file:///C:/Users/ali/Rapor%20son.pdf").as_deref(), Some(path));
        }
    }

    #[test]
    fn local_files_are_listed_the_latest_first_with_their_metadata() {
        let files = files_of(&read_list(LIST).unwrap());
        // (as paths: on Windows their separators are backslashes)
        let paths: Vec<_> = files.iter().map(|f| f.path.as_path()).collect();
        let listed = ["/home/ali/Müzik/a&b.mp3", "/home/ali/Belgeler/Rapor son.pdf", "/home/ali/notlar.txt"];
        assert_eq!(paths, listed.map(Path::new));
        let pdf = &files[1];
        assert_eq!(pdf.mime_type, "application/pdf");
        assert_eq!(pdf.groups, ["okular"]);
        assert_eq!(pdf.added, parse_time("2026-05-29T21:54:34Z"));
        assert_eq!(pdf.applications.len(), 2);
        assert_eq!(
            pdf.applications[0],
            RecentApplication {
                name: "okular".into(),
                exec: "okular %u".into(),
                count: 2,
                modified: parse_time("2026-12-11T15:00:06Z")
            }
        );
        assert_eq!(pdf.applications[1].exec, "gedit %u", "GLib's quotes taken off");
        assert_eq!(pdf.applications[1].modified, Some(1_765_000_000_000), "an old list's timestamp");
        assert!(files[2].is_private);
        assert_eq!(files[2].visited, parse_time("2026-12-01T05:00:00Z"));
        assert!(files_of(&read_list("").unwrap()).is_empty());
        assert!(read_list("<html/>").is_err());
        assert!(read_list("<xbel><bookmark></xbel>").is_err());
    }

    #[test]
    fn a_file_added_is_a_new_bookmark_with_glibs_metadata() {
        let mut doc = empty_list();
        let mut e = entry("/home/ali/Rapor son.txt", "raf");
        e.groups = vec!["raf".into()];
        e.is_private = true;
        add_entry(&mut doc, &e, 1_797_001_206_274);
        let text = xml::write(&doc);
        let t = "2026-12-11T15:00:06.274000Z";
        assert_eq!(
            text,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xbel version=\"1.0\" xmlns:bookmark=\"{BOOKMARK_NS}\" \
                 xmlns:mime=\"{MIME_NS}\">\n  <bookmark href=\"file:///home/ali/Rapor%20son.txt\" added=\"{t}\" \
                 modified=\"{t}\" visited=\"{t}\"><info><metadata owner=\"http://freedesktop.org\"><mime:mime-type \
                 type=\"text/plain\"/><bookmark:groups><bookmark:group>raf</bookmark:group></bookmark:groups>\
                 <bookmark:applications><bookmark:application name=\"raf\" exec=\"&apos;raf %u&apos;\" \
                 modified=\"{t}\" count=\"1\"/></bookmark:applications><bookmark:private/></metadata></info>\
                 </bookmark>\n</xbel>\n"
            )
        );
        let files = files_of(&read_list(&text).unwrap());
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].applications[0].exec, "raf %u");
    }

    #[test]
    fn a_file_added_again_is_its_bookmark_changed_others_data_kept() {
        let mut doc = read_list(LIST).unwrap();
        add_entry(&mut doc, &entry("/home/ali/Belgeler/Rapor son.pdf", "okular"), 1_800_000_000_000);
        add_entry(&mut doc, &entry("/home/ali/Belgeler/Rapor son.pdf", "raf"), 1_800_000_000_000);
        let text = xml::write(&doc);
        assert!(text.contains("<title>Rapor</title>"), "another app's data kept");
        assert!(text.contains("<x:thing xmlns:x=\"urn:x\">kept</x:thing>"));
        assert!(text.contains("href=\"https://example.org/x\""), "a bookmark that isn't a file's kept");
        let files = files_of(&read_list(&text).unwrap());
        assert_eq!(files[0].path, Path::new("/home/ali/Belgeler/Rapor son.pdf"), "now the latest");
        assert_eq!(files[0].added, parse_time("2026-05-29T21:54:34Z"), "when it was added kept");
        assert_eq!((files[0].modified, files[0].visited), (Some(1_800_000_000_000), Some(1_800_000_000_000)));
        assert_eq!(files[0].mime_type, "text/plain", "its type the latest said");
        let okular = files[0].applications.iter().find(|a| a.name == "okular").unwrap();
        assert_eq!((okular.count, okular.exec.as_str()), (3, "okular %u"));
        assert_eq!(files[0].applications.last().unwrap().name, "raf");
        assert_eq!(files.len(), 3, "still each file once");
    }

    #[test]
    fn files_are_removed_and_the_list_cleared_and_capped() {
        let mut doc = read_list(LIST).unwrap();
        assert!(remove_path(&mut doc, Path::new("/home/ali/notlar.txt")));
        assert!(!remove_path(&mut doc, Path::new("/home/ali/none")));
        assert_eq!(files_of(&doc).len(), 2);
        assert!(xml::write(&doc).contains("example.org"));
        let mut capped = read_list(LIST).unwrap();
        cap(&mut capped, 2);
        let text = xml::write(&capped);
        assert!(!text.contains("notlar.txt") && !text.contains("Rapor"), "the least lately used dropped: {text}");
        assert!(text.contains("a&amp;b.mp3") && text.contains("example.org"));
        clear(&mut doc);
        let text = xml::write(&doc);
        assert!(
            files_of(&doc).is_empty() && !text.contains("<bookmark") && text.contains("<xbel version=\"1.0\""),
            "{text}"
        );
    }

    #[test]
    fn a_list_declaring_other_prefixes_is_read_and_changed_by_them() {
        let text = format!(
            "<xbel version=\"1.0\" xmlns:bm=\"{BOOKMARK_NS}\" xmlns:mt=\"{MIME_NS}\"><bookmark href=\"file:///a\" \
             modified=\"2026-01-01T00:00:00Z\"><info><metadata owner=\"http://freedesktop.org\"><mt:mime-type \
             type=\"text/x-a\"/><bm:applications><bm:application name=\"x\" exec=\"x\" count=\"4\"/>\
             </bm:applications></metadata></info></bookmark></xbel>"
        );
        let mut doc = read_list(&text).unwrap();
        assert_eq!(files_of(&doc)[0].mime_type, "text/x-a");
        add_entry(&mut doc, &entry("/a", "x"), 0);
        let files = files_of(&doc);
        assert_eq!(files[0].applications[0].count, 5);
        assert!(!xml::write(&doc).contains("xmlns:bookmark"), "no second prefix declared");
    }

    // (Linux's paths)
    #[cfg(unix)]
    #[test]
    fn the_users_list_is_in_its_data_folder() {
        let env = |vars: &'static [(&'static str, &'static str)]| {
            move |n: &str| vars.iter().find(|(k, _)| *k == n).map(|(_, v)| v.into())
        };
        assert_eq!(
            user_list_path(env(&[("XDG_DATA_HOME", "/d"), ("HOME", "/h")])),
            Some(PathBuf::from("/d/recently-used.xbel"))
        );
        assert_eq!(
            user_list_path(env(&[("XDG_DATA_HOME", "rel"), ("HOME", "/h")])),
            Some(PathBuf::from("/h/.local/share/recently-used.xbel"))
        );
        assert_eq!(user_list_path(env(&[])), None);
    }
}
