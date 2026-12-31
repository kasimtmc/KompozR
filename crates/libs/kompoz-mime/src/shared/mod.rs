//! (stage 21, feature `shared-mime-info`, Linux) The desktop's own MIME database: the freedesktop shared MIME info
//! of the XDG data directories (`$XDG_DATA_HOME/mime`, then each of `$XDG_DATA_DIRS`' `mime`), read as GLib's
//! xdgmime reads it — a directory's `mime.cache` where it has one ([`cache`]), else its text files ([`text`]:
//! `globs2` or `globs`, `magic`, `aliases`, `subclasses`) —, the directories merged as the specification says (a
//! higher one's `__NOGLOBS__` and `__NOMAGIC__` take a type's globs and magic of the lower ones away). Read once, as
//! it is first asked for ([`system`]).
//!
//! Its answers follow xdgmime's and GIO's (`g_content_type_guess`): a name's types by its literal globs, then the
//! longest simple `*.ext` suffix, then the other globs, the most weighted and then the longest pattern first, case
//! insensitive unless a glob says it is case-sensitive; bytes' type by the magic of the highest priority that
//! matches; a file's by its name where one glob type matches it, else its bytes deciding among them.

mod cache;
mod text;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// A glob of a directory as read: `weight:type:pattern[:cs]`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RawGlob {
    pub weight: u32,
    pub mime: String,
    pub pattern: String,
    pub case_sensitive: bool,
}

/// A magic rule: its priority, its type, its matchlets (any of which matching is a match).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Magic {
    pub priority: u32,
    pub mime: String,
    pub matchlets: Vec<Matchlet>,
}

/// One test of a magic rule: `value` (under `mask`) at an offset from `start` to `start + range - 1`, then any of
/// its children (none: it alone).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Matchlet {
    pub start: usize,
    pub range: usize,
    pub value: Vec<u8>,
    pub mask: Option<Vec<u8>>,
    pub children: Vec<Matchlet>,
}

impl Matchlet {
    fn matches_here(&self, data: &[u8]) -> bool {
        let n = self.value.len();
        for i in self.start..self.start.saturating_add(self.range.max(1)) {
            // (as xdgmime: past the data's end no later offset can match)
            if i.saturating_add(n) > data.len() {
                return false;
            }
            let window = &data[i..i + n];
            let same = match &self.mask {
                Some(mask) => (0..n).all(|j| window[j] & mask[j] == self.value[j] & mask[j]),
                None => window == self.value.as_slice(),
            };
            if same {
                return true;
            }
        }
        false
    }

    fn matches(&self, data: &[u8]) -> bool {
        self.matches_here(data) && (self.children.is_empty() || self.children.iter().any(|c| c.matches(data)))
    }

    fn extent(&self) -> usize {
        let own = self.start + self.range.max(1) - 1 + self.value.len();
        self.children.iter().map(Matchlet::extent).fold(own, usize::max)
    }

    fn is_marker(&self, marker: &[u8]) -> bool {
        self.value == marker
    }
}

/// What one `mime` directory has.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DirData {
    pub globs: Vec<RawGlob>,
    pub magic: Vec<Magic>,
    pub aliases: Vec<(String, String)>,
    pub parents: Vec<(String, String)>,
}

const NOGLOBS: &str = "__NOGLOBS__";
const NOMAGIC: &[u8] = b"__NOMAGIC__";

/// A glob's kind: a whole name, a simple suffix (`*.ext`: what follows the `*`), or a pattern.
#[derive(Clone, Debug)]
enum Kind {
    Literal,
    Suffix(String),
    Pattern,
}

#[derive(Clone, Debug)]
struct Glob {
    pattern: String,
    kind: Kind,
    mime: String,
    weight: u32,
    case_sensitive: bool,
}

/// The merged database of the XDG data directories.
#[derive(Debug, Default)]
pub(crate) struct Database {
    globs: Vec<Glob>,
    magic: Vec<Magic>,
    max_extent: usize,
    aliases: HashMap<String, String>,
    parents: HashMap<String, Vec<String>>,
    types: HashSet<String>,
}

/// How many glob types are taken for a name (xdgmime's `MAX_GLOBS`).
const MAX_GLOBS: usize = 10;

/// GIO's: a sniffed type of this priority or more wins over the name's types.
const STRONG_MAGIC: u32 = 80;

impl Database {
    /// The databases of `dirs` (each a `mime` directory, the most important first) merged; none where none of them
    /// has one.
    pub(crate) fn load(dirs: &[PathBuf]) -> Option<Database> {
        let read: Vec<DirData> = dirs.iter().filter_map(|d| read_dir(d)).collect();
        (!read.is_empty()).then(|| Database::merge(read))
    }

    /// Directories' data (the most important first) merged.
    pub(crate) fn merge(dirs: Vec<DirData>) -> Database {
        let mut globs: Vec<RawGlob> = Vec::new();
        let mut magic: Vec<Magic> = Vec::new();
        let mut aliases = HashMap::new();
        let mut parents: HashMap<String, Vec<String>> = HashMap::new();
        // (the least important first: a more important directory's markers take the lower ones' away)
        for dir in dirs.into_iter().rev() {
            let noglobs: HashSet<&str> =
                dir.globs.iter().filter(|g| g.pattern == NOGLOBS).map(|g| g.mime.as_str()).collect();
            globs.retain(|g| !noglobs.contains(g.mime.as_str()));
            // (a glob a directory has twice for a type is its first: `globs2` has a case-sensitive one again without
            // its flag, for older readers, as xdgmime keeps the first)
            let mut seen: HashSet<(&str, &str)> = HashSet::new();
            globs.extend(
                dir.globs
                    .iter()
                    .filter(|g| g.pattern != NOGLOBS && seen.insert((g.mime.as_str(), g.pattern.as_str())))
                    .cloned(),
            );
            let nomagic: HashSet<&str> = dir
                .magic
                .iter()
                .filter(|m| m.matchlets.iter().any(|l| l.is_marker(NOMAGIC)))
                .map(|m| m.mime.as_str())
                .collect();
            magic.retain(|m| !nomagic.contains(m.mime.as_str()));
            magic.extend(dir.magic.iter().filter(|m| !m.matchlets.iter().any(|l| l.is_marker(NOMAGIC))).cloned());
            for (alias, name) in dir.aliases {
                aliases.insert(alias, name);
            }
            let mut own: Vec<(String, Vec<String>)> = Vec::new();
            for (t, p) in dir.parents {
                match own.iter_mut().find(|(x, _)| *x == t) {
                    Some((_, list)) => list.push(p),
                    None => own.push((t, vec![p])),
                }
            }
            for (t, mut list) in own {
                let older = parents.remove(&t).unwrap_or_default();
                for p in older {
                    if !list.contains(&p) {
                        list.push(p);
                    }
                }
                parents.insert(t, list);
            }
        }
        // (the highest priority first; equal ones as read)
        magic.sort_by_key(|m| std::cmp::Reverse(m.priority));
        let max_extent = magic.iter().flat_map(|m| &m.matchlets).map(Matchlet::extent).max().unwrap_or(0);
        let mut types = HashSet::new();
        types.extend(globs.iter().map(|g| g.mime.clone()));
        types.extend(magic.iter().map(|m| m.mime.clone()));
        types.extend(aliases.values().cloned());
        for (t, list) in &parents {
            types.insert(t.clone());
            types.extend(list.iter().cloned());
        }
        let globs = globs
            .into_iter()
            .map(|g| {
                let wild = |s: &str| s.contains(['*', '?', '[']);
                let kind = if !wild(&g.pattern) {
                    Kind::Literal
                } else if let Some(rest) = g.pattern.strip_prefix('*').filter(|r| !r.is_empty() && !wild(r)) {
                    Kind::Suffix(rest.to_string())
                } else {
                    Kind::Pattern
                };
                Glob { pattern: g.pattern, kind, mime: g.mime, weight: g.weight, case_sensitive: g.case_sensitive }
            })
            .collect();
        Database { globs, magic, max_extent, aliases, parents, types }
    }

    /// The type `mime_type` (normalized) is another name of, if it is one.
    pub(crate) fn unalias(&self, mime_type: &str) -> Option<&str> {
        self.aliases.get(mime_type).map(String::as_str)
    }

    /// The parents the database gives `mime_type` (its main name).
    pub(crate) fn parents(&self, mime_type: &str) -> &[String] {
        self.parents.get(mime_type).map_or(&[], Vec::as_slice)
    }

    /// Whether the database knows `mime_type` (its main name).
    pub(crate) fn has_type(&self, mime_type: &str) -> bool {
        self.types.contains(mime_type)
    }

    /// How many of a file's first bytes its magic reads at most.
    pub(crate) fn max_extent(&self) -> usize {
        self.max_extent
    }

    /// The types a file's name (its last segment) has by the globs, the likeliest first (xdgmime's
    /// `_xdg_glob_hash_lookup_file_name`): its literal globs; else the longest simple suffixes, and where they give
    /// fewer than two, the other patterns. A glob not case-sensitive is matched against the name in lowercase.
    pub(crate) fn globs(&self, name: &str) -> Vec<&str> {
        let lower = name.to_ascii_lowercase();
        let passes = [(lower.as_str(), false), (name, true)];
        let allowed = |g: &Glob, case_check: bool| case_check || !g.case_sensitive;
        let mut found: Vec<&Glob> = Vec::new();
        for (n, case_check) in passes {
            found.extend(
                self.globs
                    .iter()
                    .filter(|g| matches!(g.kind, Kind::Literal) && allowed(g, case_check) && g.pattern == n),
            );
            if !found.is_empty() {
                break;
            }
        }
        if found.is_empty() {
            for (n, case_check) in passes {
                if found.len() >= 2 {
                    break;
                }
                // (the suffix tree's deepest node with a type: the longest suffix that matches)
                let matching: Vec<&Glob> = self
                    .globs
                    .iter()
                    .filter(|g| {
                        matches!(&g.kind, Kind::Suffix(s) if n.len() > s.len() && n.ends_with(s.as_str()))
                            && allowed(g, case_check)
                    })
                    .collect();
                let longest = matching.iter().map(|g| g.pattern.len()).max().unwrap_or(0);
                found.extend(matching.into_iter().filter(|g| g.pattern.len() == longest));
            }
            for (n, case_check) in passes {
                if found.len() >= 2 {
                    break;
                }
                found.extend(
                    self.globs.iter().filter(|g| {
                        matches!(g.kind, Kind::Pattern) && allowed(g, case_check) && fnmatch(&g.pattern, n)
                    }),
                );
            }
        }
        // (the most weighted first, then the longest pattern)
        found.sort_by(|a, b| b.weight.cmp(&a.weight).then(b.pattern.len().cmp(&a.pattern.len())));
        let mut types: Vec<&str> = Vec::new();
        for g in found {
            if !types.contains(&g.mime.as_str()) {
                types.push(&g.mime);
            }
        }
        types.truncate(MAX_GLOBS);
        types
    }

    /// The type of the highest priority whose magic matches `data`, and that priority.
    pub(crate) fn magic(&self, data: &[u8]) -> Option<(&str, u32)> {
        self.magic.iter().find(|m| m.matchlets.iter().any(|l| l.matches(data))).map(|m| (m.mime.as_str(), m.priority))
    }

    /// The type of files of `extension` by the simple globs `*.<extension>`: the most weighted.
    pub(crate) fn by_extension(&self, extension: &str) -> Option<&str> {
        let lower = format!(".{}", extension.to_ascii_lowercase());
        let exact = format!(".{extension}");
        self.globs
            .iter()
            .filter(|g| match &g.kind {
                Kind::Suffix(s) => {
                    if g.case_sensitive {
                        *s == exact
                    } else {
                        *s == lower
                    }
                }
                _ => false,
            })
            .fold(None, |best: Option<&Glob>, g| match best {
                Some(b) if b.weight >= g.weight => Some(b),
                _ => Some(g),
            })
            .map(|g| g.mime.as_str())
    }

    /// The extension of `mime_type`'s (its main name) most weighted simple glob not case-sensitive (`*.ext`).
    pub(crate) fn extension_of(&self, mime_type: &str) -> Option<&str> {
        self.globs
            .iter()
            .filter(|g| g.mime == mime_type && !g.case_sensitive)
            .filter_map(|g| match &g.kind {
                Kind::Suffix(s) => s.strip_prefix('.').filter(|e| !e.is_empty()).map(|e| (g.weight, e)),
                _ => None,
            })
            .fold(None, |best: Option<(u32, &str)>, (w, e)| match best {
                Some(b) if b.0 >= w => Some(b),
                _ => Some((w, e)),
            })
            .map(|(_, e)| e)
    }
}

// ---- The library's answers where the database is in use: its own first, the table's for what it says nothing of

impl Database {
    /// `mime_type` by its main name: the database's (its aliases), else the table's.
    pub(crate) fn canonical(&self, mime_type: &str) -> String {
        let mime = crate::normalize_mime_type(mime_type);
        match self.unalias(&mime) {
            Some(name) => name.to_string(),
            None => crate::own_canonical(&mime),
        }
    }

    /// `mime_type`'s direct parents: the database's (by their main names), then the specification's.
    pub(crate) fn parents_of(&self, mime_type: &str) -> Vec<String> {
        let mime = self.canonical(mime_type);
        let mut list: Vec<String> = Vec::new();
        for p in self.parents(&mime) {
            let p = self.canonical(p);
            if p != mime && !list.contains(&p) {
                list.push(p);
            }
        }
        crate::implicit_parents(&mime, &mut list);
        list
    }

    /// Whether `mime_type` is `supertype` or a kind of it, by this database.
    pub(crate) fn is_a(&self, mime_type: &str, supertype: &str) -> bool {
        crate::is_a_with(mime_type, supertype, &|m| self.canonical(m), &|m| self.parents_of(m))
    }

    /// A file's name's (its last segment) type: the likeliest of its globs, else the table's.
    pub(crate) fn type_of_name(&self, file: &str) -> Option<&str> {
        self.globs(file).first().copied().or_else(|| crate::own_type_of_file_name(file))
    }

    /// Bytes' type: the magic's, else the table's.
    pub(crate) fn type_of_bytes(&self, bytes: &[u8]) -> Option<&str> {
        self.magic(bytes).map(|(t, _)| t).or_else(|| crate::magic::guess_content_type_from_bytes(bytes))
    }

    /// A file's type as GIO's `g_content_type_guess` makes it (what the desktop's file managers show): a folder's
    /// and a device's, a FIFO's and a socket's their `inode/…` types; a name with one glob type that type; else its
    /// first bytes read — a magic match of priority 80 or more wins, else the first of the name's types that is a
    /// kind of the sniffed type, else the first of the name's types; a name with none: the magic's type, else the
    /// table's by the name, else by the bytes. None where nothing tells.
    pub(crate) fn type_of_file(&self, path: &Path) -> Option<&str> {
        use std::os::unix::fs::FileTypeExt;
        let meta = std::fs::metadata(path);
        if let Ok(m) = &meta {
            let kind = m.file_type();
            let special = if kind.is_dir() {
                Some(crate::MIME_TYPE_DIR)
            } else if kind.is_char_device() {
                Some("inode/chardevice")
            } else if kind.is_block_device() {
                Some("inode/blockdevice")
            } else if kind.is_fifo() {
                Some("inode/fifo")
            } else if kind.is_socket() {
                Some("inode/socket")
            } else {
                None
            };
            if special.is_some() {
                return special;
            }
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let candidates = name.as_deref().map(|n| self.globs(n)).unwrap_or_default();
        if candidates.len() == 1 {
            return Some(candidates[0]);
        }
        let head = meta.is_ok().then(|| read_head(path, crate::SNIFF_LENGTH.max(self.max_extent()))).flatten();
        let magic = head.as_deref().and_then(|h| self.magic(h));
        if candidates.is_empty() {
            return magic
                .map(|(t, _)| t)
                .or_else(|| name.as_deref().and_then(crate::own_type_of_file_name))
                .or_else(|| head.as_deref().and_then(crate::magic::guess_content_type_from_bytes));
        }
        let sniffed =
            magic.or_else(|| head.as_deref().and_then(crate::magic::guess_content_type_from_bytes).map(|t| (t, 0)));
        if let Some((t, priority)) = sniffed {
            if priority >= STRONG_MAGIC {
                return Some(t);
            }
            if let Some(c) = candidates.iter().find(|c| self.is_a(c, t)) {
                return Some(c);
            }
        }
        Some(candidates[0])
    }
}

/// A file's first `n` bytes (at most a MiB); none where it can't be read.
fn read_head(path: &Path, n: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let n = n.min(1 << 20);
    let mut head = Vec::with_capacity(n);
    std::fs::File::open(path).ok()?.take(n as u64).read_to_end(&mut head).ok()?;
    Some(head)
}

/// A `mime` directory's data: its `mime.cache` where it has a readable one, else its text files; none where it has
/// neither.
fn read_dir(dir: &Path) -> Option<DirData> {
    if let Ok(bytes) = std::fs::read(dir.join("mime.cache"))
        && let Ok(data) = cache::parse(&bytes)
    {
        return Some(data);
    }
    text::read(dir)
}

/// The XDG data directories' `mime` directories, the most important first: `$XDG_DATA_HOME` (else
/// `~/.local/share`), then `$XDG_DATA_DIRS` (else `/usr/local/share:/usr/share`); a relative one is left out, as the
/// specification says.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn data_dirs() -> Vec<PathBuf> {
    let absolute = |p: &str| (!p.is_empty() && p.starts_with('/')).then(|| PathBuf::from(p));
    let mut dirs = Vec::new();
    let home = std::env::var("XDG_DATA_HOME")
        .ok()
        .and_then(|h| absolute(&h))
        .or_else(|| std::env::var("HOME").ok().and_then(|h| absolute(&h)).map(|h| h.join(".local/share")));
    dirs.extend(home);
    let data = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty());
    let data = data.as_deref().unwrap_or("/usr/local/share:/usr/share");
    dirs.extend(data.split(':').filter_map(absolute));
    let mut seen = HashSet::new();
    dirs.into_iter().map(|d| d.join("mime")).filter(|d| seen.insert(d.clone())).collect()
}

/// The system's database, read once as first asked for; none where no directory has one. (A crate's unit tests
/// have none: they test the table, the database's own tests load theirs.)
pub(crate) fn system() -> Option<&'static Database> {
    #[cfg(test)]
    {
        None
    }
    #[cfg(not(test))]
    {
        static DB: std::sync::OnceLock<Option<Database>> = std::sync::OnceLock::new();
        DB.get_or_init(|| Database::load(&data_dirs())).as_ref()
    }
}

/// Whether `name` matches the shell pattern `pattern` as `fnmatch(pattern, name, 0)`: `*` any characters (`/`
/// too), `?` one, `[…]` one of a set (`!` or `^` first: not of it; `a-z` ranges), `\` taking the next as it is.
pub(crate) fn fnmatch(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    matches_at(&p, &n)
}

fn matches_at(p: &[char], n: &[char]) -> bool {
    // (iterative with one backtrack point for `*`: linear in practice, never exponential)
    let (mut pi, mut ni) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        if pi < p.len() {
            match p[pi] {
                '*' => {
                    star = Some((pi, ni));
                    pi += 1;
                    continue;
                }
                '?' => {
                    pi += 1;
                    ni += 1;
                    continue;
                }
                '[' => match set_at(p, pi, n[ni]) {
                    Some((true, next)) => {
                        pi = next;
                        ni += 1;
                        continue;
                    }
                    Some((false, _)) => {}
                    // (an unclosed `[` is itself)
                    None if n[ni] == '[' => {
                        pi += 1;
                        ni += 1;
                        continue;
                    }
                    None => {}
                },
                '\\' if pi + 1 < p.len() => {
                    if p[pi + 1] == n[ni] {
                        pi += 2;
                        ni += 1;
                        continue;
                    }
                }
                c => {
                    if c == n[ni] {
                        pi += 1;
                        ni += 1;
                        continue;
                    }
                }
            }
        }
        match star {
            Some((sp, sn)) => {
                pi = sp + 1;
                ni = sn + 1;
                star = Some((sp, sn + 1));
            }
            None => return false,
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// The set at `p[at]` (`[`): whether `c` is in it, and where the pattern goes on; none where it isn't closed (a
/// plain `[` then).
fn set_at(p: &[char], at: usize, c: char) -> Option<(bool, usize)> {
    let mut i = at + 1;
    let negated = matches!(p.get(i), Some('!' | '^'));
    if negated {
        i += 1;
    }
    let mut found = false;
    let mut first = true;
    while i < p.len() {
        if p[i] == ']' && !first {
            return Some((found != negated, i + 1));
        }
        first = false;
        let lo = p[i];
        if i + 2 < p.len() && p[i + 1] == '-' && p[i + 2] != ']' {
            if lo <= c && c <= p[i + 2] {
                found = true;
            }
            i += 3;
        } else {
            if lo == c {
                found = true;
            }
            i += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests;
