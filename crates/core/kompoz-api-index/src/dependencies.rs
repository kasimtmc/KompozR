//! (stage 20) A `Cargo.toml`'s dependencies as its text writes them, each with where it is: what the language
//! server's compatibility warnings are put on, and what an edit of the file changes — a version's own characters
//! between its quotes, a feature added to a list, a dependency's line added ([`crate::add`]) —, nothing else of the
//! file (its layout, comments and the other keys stay as they are). One reader for the `kompoz` tool and the
//! language server.
//!
//! Every way a manifest writes a dependency is read:
//!
//! ```toml
//! [dependencies]
//! kompoz-camera = "0.4"                                   # a version alone
//! kompoz-media = { version = "0.4", features = ["hls"] }  # an inline table
//! kompoz-qr.version = "0.4"                               # dotted keys
//! maps = { package = "kompoz-maps", version = "1" }       # renamed: the package is `kompoz-maps`
//! kompoz-ui = { workspace = true }                        # the workspace's: [workspace.dependencies] has it
//!
//! [dependencies.kompoz-video]                             # a table of its own
//! version = "0.4"
//!
//! [target.'cfg(unix)'.dev-dependencies]                   # a platform's, a kind's
//! [workspace.dependencies]                                # a workspace's
//! ```
//!
//! A text being edited needn't be valid TOML: a statement that doesn't read is passed over, to the next line.

use std::ops::Range;

/// The table a dependency is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    /// `[dependencies]`, a platform's too.
    Normal,
    /// `[dev-dependencies]`.
    Dev,
    /// `[build-dependencies]`.
    Build,
    /// `[workspace.dependencies]`: what the members' `workspace = true` take.
    Workspace,
}

/// A string of the manifest: what it says, and where its characters are (between its quotes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub value: String,
    /// The byte range of the characters between the quotes.
    pub inner: Range<usize>,
}

impl Text {
    /// The byte range of the string with its quotes.
    pub fn outer(&self) -> Range<usize> {
        self.inner.start - 1..self.inner.end + 1
    }
}

/// A dependency of a manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its key, as written.
    pub key: String,
    /// The package it is: `package = "…"`, else its key.
    pub package: String,
    pub table: Table,
    /// Where it is: its key and value on the key's line (a table of its own: its name in the header).
    pub span: Range<usize>,
    /// Its version requirement, where it has one.
    pub version: Option<Text>,
    /// `path = …`: whatever is in that folder.
    pub path: bool,
    /// `git = …`: whatever the repository has.
    pub git: bool,
    /// `workspace = true`: the workspace's `[workspace.dependencies]` says what it is.
    pub workspace: bool,
    /// The keys that say where it comes from (`path`, `git`, `tag`, `branch`, `rev`, `registry`), as written.
    pub source: Vec<(String, String)>,
    /// The value after its key (`key = "0.4"`, `key = { … }`): where it is, and whether it is an inline table.
    pub value: Option<(Range<usize>, bool)>,
    /// Its `features`: the list's strings, and where the list is (with its brackets).
    pub features: Option<(Vec<Text>, Range<usize>)>,
    /// Where it has no value of its own, what a key of it is written after: `kompoz.` (dotted keys:
    /// `kompoz.version = …`), nothing in a table of its own (`[dependencies.kompoz]`).
    pub keys: Option<String>,
    /// The end of its last statement (of its header, for a table of its own without one): where a new key's line
    /// goes.
    pub end: usize,
}

impl Entry {
    /// Whether its version is what chooses the package (a registry's): not a path's or a Git repository's, which
    /// are whatever is there.
    pub fn by_version(&self) -> bool {
        self.version.is_some() && !self.path && !self.git
    }
}

/// A value, as far as a dependency's keys need it.
enum Val {
    Text(Text),
    Bool(bool),
    /// An inline table's keys and values, and where it is (with its braces).
    Inline(Vec<(String, Val)>, Range<usize>),
    /// A list's strings, and where it is (with its brackets).
    List(Vec<Text>, Range<usize>),
    Other,
}

struct Scanner<'a> {
    s: &'a str,
    at: usize,
}

impl Scanner<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.as_bytes().get(self.at).copied()
    }

    /// Past spaces and tabs.
    fn blanks(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.at += 1;
        }
    }

    /// Past spaces, line ends and comments (inside an array or between statements).
    fn space(&mut self) {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\r' | b'\n') => self.at += 1,
                Some(b'#') => self.line_end(),
                _ => return,
            }
        }
    }

    /// To the end of the line (its line end not passed).
    fn line_end(&mut self) {
        self.at = self.s[self.at..].find('\n').map_or(self.s.len(), |i| self.at + i);
    }

    fn eat(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    /// A string on one line: `"…"` (its escapes read) or `'…'`.
    fn string(&mut self) -> Option<Text> {
        let quote = self.peek().filter(|q| matches!(q, b'"' | b'\''))?;
        let start = self.at + 1;
        let mut value = String::new();
        let mut chars = self.s[start..].char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '\n' => return None,
                c if c as u32 == u32::from(quote) => {
                    self.at = start + i + 1;
                    return Some(Text { value, inner: start..start + i });
                }
                '\\' if quote == b'"' => match chars.next()?.1 {
                    'n' => value.push('\n'),
                    't' => value.push('\t'),
                    'r' => value.push('\r'),
                    // (`\uXXXX`, `\UXXXXXXXX`: not in a version or a name; the characters as they are)
                    other => value.push(other),
                },
                c => value.push(c),
            }
        }
        None
    }

    /// A key's dotted segments (`kompoz-qr.version`, `target.'cfg(unix)'.dependencies`), each with where it is.
    fn key(&mut self) -> Option<Vec<(String, Range<usize>)>> {
        let mut out = Vec::new();
        loop {
            self.blanks();
            let start = self.at;
            let segment = match self.peek()? {
                b'"' | b'\'' => {
                    let t = self.string()?;
                    (t.value, start..self.at)
                }
                _ => {
                    while self.peek().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
                        self.at += 1;
                    }
                    if self.at == start {
                        return None;
                    }
                    (self.s[start..self.at].to_string(), start..self.at)
                }
            };
            out.push(segment);
            self.blanks();
            if !self.eat(b'.') {
                return Some(out);
            }
        }
    }

    fn value(&mut self) -> Option<Val> {
        self.blanks();
        match self.peek()? {
            b'"' | b'\'' => {
                // (a multi-line string: none of a dependency's keys is one)
                let q = &self.s[self.at..self.at + 1];
                let triple = q.repeat(3);
                if self.s[self.at..].starts_with(&triple) {
                    let end = self.s[self.at + 3..].find(&triple)?;
                    self.at += end + 6;
                    return Some(Val::Other);
                }
                self.string().map(Val::Text)
            }
            b'{' => {
                let open = self.at;
                self.at += 1;
                let mut members = Vec::new();
                loop {
                    self.space();
                    if self.eat(b'}') {
                        return Some(Val::Inline(members, open..self.at));
                    }
                    let key = self.key()?;
                    if !self.eat(b'=') {
                        return None;
                    }
                    let value = self.value()?;
                    // (`a.b = …` inside an inline table: no key of a dependency's)
                    if let [(name, _)] = key.as_slice() {
                        members.push((name.clone(), value));
                    }
                    self.space();
                    if !self.eat(b',') && self.peek() != Some(b'}') {
                        return None;
                    }
                }
            }
            b'[' => {
                let open = self.at;
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.space();
                    if self.eat(b']') {
                        return Some(Val::List(items, open..self.at));
                    }
                    if let Val::Text(item) = self.value()? {
                        items.push(item);
                    }
                    self.space();
                    if !self.eat(b',') && self.peek() != Some(b']') {
                        return None;
                    }
                }
            }
            _ => {
                let start = self.at;
                while self
                    .peek()
                    .is_some_and(|b| !matches!(b, b',' | b'}' | b']' | b'#' | b'\n' | b'\r' | b' ' | b'\t'))
                {
                    self.at += 1;
                }
                match &self.s[start..self.at] {
                    "" => None,
                    "true" => Some(Val::Bool(true)),
                    "false" => Some(Val::Bool(false)),
                    _ => Some(Val::Other),
                }
            }
        }
    }
}

/// The dependencies table a header's segments name, and the one dependency it is the table of
/// (`[dependencies.foo]`).
fn dependencies_table(path: &[(String, Range<usize>)]) -> Option<(Table, Option<&(String, Range<usize>)>)> {
    let names: Vec<&str> = path.iter().map(|(n, _)| n.as_str()).collect();
    let (table, rest) = match names.as_slice() {
        ["workspace", "dependencies", rest @ ..] => (Table::Workspace, rest.len()),
        ["target", _, kind, rest @ ..] | [kind, rest @ ..] => {
            let table = match *kind {
                "dependencies" => Table::Normal,
                "dev-dependencies" | "dev_dependencies" => Table::Dev,
                "build-dependencies" | "build_dependencies" => Table::Build,
                _ => return None,
            };
            (table, rest.len())
        }
        _ => return None,
    };
    match rest {
        0 => Some((table, None)),
        1 => Some((table, path.last())),
        _ => None,
    }
}

/// Sets what `key = value` says of a dependency.
fn set(entry: &mut Entry, key: &str, value: Val) {
    match (key, value) {
        ("version", Val::Text(t)) => entry.version = Some(t),
        ("package", Val::Text(t)) => entry.package = t.value,
        ("path" | "git" | "tag" | "branch" | "rev" | "registry", Val::Text(t)) => {
            entry.path |= key == "path";
            entry.git |= key == "git";
            entry.source.push((key.to_string(), t.value));
        }
        ("workspace", Val::Bool(b)) => entry.workspace = b,
        ("features", Val::List(items, span)) => entry.features = Some((items, span)),
        _ => {}
    }
}

/// The dependencies of a manifest's text, in its order.
pub fn entries(text: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    // (the table the statements are in: a dependencies table, and the one dependency it is the table of)
    let mut table: Option<(Table, Option<usize>)> = None;
    let mut s = Scanner { s: text, at: 0 };
    let entry_at = |out: &mut Vec<Entry>, table: Table, key: &str, span: Range<usize>| -> usize {
        match out.iter().position(|e| e.table == table && e.key == key) {
            Some(i) => i,
            None => {
                out.push(Entry {
                    key: key.to_string(),
                    package: key.to_string(),
                    table,
                    span: span.clone(),
                    version: None,
                    path: false,
                    git: false,
                    workspace: false,
                    source: Vec::new(),
                    value: None,
                    features: None,
                    keys: None,
                    end: span.end,
                });
                out.len() - 1
            }
        }
    };
    loop {
        s.space();
        let Some(first) = s.peek() else { break };
        let start = s.at;
        if first == b'[' {
            s.at += 1;
            // (`[[bin]]`: an array of tables, none of them dependencies)
            let array = s.eat(b'[');
            let path = s.key();
            table = match path.as_deref().filter(|_| !array && s.eat(b']')).and_then(dependencies_table) {
                Some((t, Some((name, span)))) => {
                    let i = entry_at(&mut out, t, name, span.clone());
                    out[i].keys = Some(String::new());
                    out[i].end = s.at;
                    Some((t, Some(i)))
                }
                Some((t, None)) => Some((t, None)),
                None => None,
            };
            s.line_end();
            continue;
        }
        let statement = s.key().filter(|_| s.eat(b'=')).and_then(|key| Some((key, s.value()?)));
        let end = s.at;
        s.line_end();
        let (Some((t, one)), Some((key, value))) = (table, statement) else { continue };
        // (the statement on its key's line: a value over several lines is marked on its first)
        let line_end = text[start..end].find('\n').map_or(end, |i| start + i);
        match (one, key.as_slice()) {
            (Some(i), [(name, _)]) => {
                set(&mut out[i], name, value);
                out[i].end = end;
            }
            (None, [(name, _)]) => {
                let i = entry_at(&mut out, t, name, start..line_end);
                out[i].end = end;
                match value {
                    Val::Text(v) => {
                        out[i].value = Some((v.outer(), false));
                        out[i].version = Some(v);
                    }
                    Val::Inline(members, span) => {
                        out[i].value = Some((span, true));
                        for (k, v) in members {
                            set(&mut out[i], &k, v);
                        }
                    }
                    _ => {}
                }
            }
            (None, [(name, at), (sub, _)]) => {
                let i = entry_at(&mut out, t, name, start..line_end);
                out[i].end = end;
                out[i].keys = Some(format!("{}.", &text[at.clone()]));
                set(&mut out[i], sub, value);
            }
            _ => {}
        }
    }
    out
}

/// Where the manifest's `[dependencies]` table ends: the end of its last statement (of its header, where it has
/// none) — where a new dependency's line goes. None where the manifest has no such table.
pub fn dependencies_end(text: &str) -> Option<usize> {
    let mut s = Scanner { s: text, at: 0 };
    let mut end = None;
    let mut inside = false;
    loop {
        s.space();
        let Some(first) = s.peek() else { return end };
        if first == b'[' {
            if inside {
                return end;
            }
            s.at += 1;
            let array = s.eat(b'[');
            let path = s.key().filter(|_| !array && s.eat(b']'));
            inside = matches!(path.as_deref(), Some([(name, _)]) if name == "dependencies");
            if inside {
                end = Some(s.at);
            }
            s.line_end();
            continue;
        }
        let read = s.key().filter(|_| s.eat(b'=')).and_then(|_| s.value()).is_some();
        if !read {
            s.line_end();
        }
        if inside {
            end = Some(s.at);
        }
        s.line_end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"[package]
name = "app"
version = "0.1.0"   # not a dependency's

[dependencies]
# KompozR
kompoz = { version = "0.3", features = ["material3", "media"] }  # the umbrella
kompoz-camera = "0.4"
kompoz-qr.version = '0.4.1'
maps = { package = "kompoz-maps", version = "1", default-features = false }
kompoz-ui = { workspace = true }
kompoz-video.workspace = true
local = { path = "../local", version = "0.2" }
forked = { git = "https://example.org/forked", rev = "abc" }
many = { version = "2", features = [
    "a",  # one
    "b",
] }
serde = "1"

[dependencies.kompoz-media]
version = "0.4.0"
features = ["hls"]

[target.'cfg(unix)'.dev-dependencies]
kompoz-test = "0.3"

[build-dependencies]
kompoz-platform = { version = "0.3", default-features = false }

[[bin]]
name = "app"

[workspace.dependencies]
kompoz-ui = "0.3.0"

[workspace.dependencies.kompoz-video]
version = "0.3.2"

[features]
default = ["kompoz/media"]
"#;

    fn entry<'a>(all: &'a [Entry], key: &str, table: Table) -> &'a Entry {
        all.iter().find(|e| e.key == key && e.table == table).unwrap_or_else(|| panic!("no {key}"))
    }

    #[test]
    fn every_way_a_dependency_is_written() {
        let all = entries(MANIFEST);
        let keys: Vec<&str> = all.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "kompoz",
                "kompoz-camera",
                "kompoz-qr",
                "maps",
                "kompoz-ui",
                "kompoz-video",
                "local",
                "forked",
                "many",
                "serde",
                "kompoz-media",
                "kompoz-test",
                "kompoz-platform",
                "kompoz-ui",
                "kompoz-video"
            ]
        );
        let text = |r: &Range<usize>| &MANIFEST[r.clone()];
        let version = |key: &str, table: Table| entry(&all, key, table).version.clone().unwrap();
        // (a version's characters between its quotes, with its quotes)
        let camera = version("kompoz-camera", Table::Normal);
        assert_eq!((camera.value.as_str(), text(&camera.inner), text(&camera.outer())), ("0.4", "0.4", "\"0.4\""));
        assert_eq!(text(&entry(&all, "kompoz-camera", Table::Normal).span), "kompoz-camera = \"0.4\"");
        assert_eq!(text(&version("kompoz", Table::Normal).inner), "0.3");
        assert!(text(&entry(&all, "kompoz", Table::Normal).span).ends_with("\"media\"] }"));
        assert_eq!(text(&version("kompoz-qr", Table::Normal).outer()), "'0.4.1'");
        // (renamed: the package's name)
        let maps = entry(&all, "maps", Table::Normal);
        assert_eq!((maps.package.as_str(), maps.version.as_ref().unwrap().value.as_str()), ("kompoz-maps", "1"));
        assert!(maps.by_version());
        // (the workspace's)
        let ui = entry(&all, "kompoz-ui", Table::Normal);
        assert!(ui.workspace && ui.version.is_none() && !ui.by_version());
        assert!(entry(&all, "kompoz-video", Table::Normal).workspace);
        assert_eq!(version("kompoz-ui", Table::Workspace).value, "0.3.0");
        let video = entry(&all, "kompoz-video", Table::Workspace);
        assert_eq!((text(&video.span), video.version.as_ref().unwrap().value.as_str()), ("kompoz-video", "0.3.2"));
        // (a path's and a Git repository's: versions don't choose them)
        let local = entry(&all, "local", Table::Normal);
        assert!(local.path && local.version.is_some() && !local.by_version());
        let forked = entry(&all, "forked", Table::Normal);
        assert!(forked.git && forked.version.is_none() && !forked.by_version());
        // (a value over several lines: marked on its first)
        assert_eq!(text(&entry(&all, "many", Table::Normal).span), "many = { version = \"2\", features = [");
        assert_eq!(version("many", Table::Normal).value, "2");
        // (a table of its own, a platform's, a kind's)
        let media = entry(&all, "kompoz-media", Table::Normal);
        assert_eq!((text(&media.span), text(&media.version.as_ref().unwrap().inner)), ("kompoz-media", "0.4.0"));
        assert_eq!(version("kompoz-test", Table::Dev).value, "0.3");
        // (what an edit needs of them: the value, the features' list, the keys of its source, where its keys go)
        let kompoz = entry(&all, "kompoz", Table::Normal);
        let (value, inline) = kompoz.value.clone().unwrap();
        assert!(inline && text(&value).starts_with("{ version") && text(&value).ends_with("] }"));
        let (features, list) = kompoz.features.clone().unwrap();
        assert_eq!(features.iter().map(|f| f.value.as_str()).collect::<Vec<_>>(), ["material3", "media"]);
        assert_eq!(text(&list), "[\"material3\", \"media\"]");
        assert_eq!(entry(&all, "kompoz-camera", Table::Normal).value, Some((camera.outer(), false)));
        assert_eq!(entry(&all, "many", Table::Normal).features.as_ref().unwrap().0.len(), 2);
        assert_eq!(
            forked.source,
            [("git".to_string(), "https://example.org/forked".to_string()), ("rev".to_string(), "abc".to_string())]
        );
        let qr = entry(&all, "kompoz-qr", Table::Normal);
        assert_eq!(
            (qr.keys.as_deref(), &MANIFEST[..qr.end]),
            (Some("kompoz-qr."), MANIFEST.split_inclusive("'0.4.1'").next().unwrap())
        );
        assert_eq!((media.keys.as_deref(), media.value.is_none()), (Some(""), true));
        assert!(MANIFEST[..media.end].ends_with("features = [\"hls\"]"));
        assert!(MANIFEST[..dependencies_end(MANIFEST).unwrap()].ends_with("serde = \"1\""));
        assert_eq!(dependencies_end("[package]\nname = \"a\"\n"), None);
        assert_eq!(dependencies_end("[dependencies]   # none yet\n\n[features]\n"), Some(14));
        assert_eq!(version("kompoz-platform", Table::Build).value, "0.3");
    }

    #[test]
    fn a_text_being_edited_is_read_as_far_as_it_reads() {
        let text = "[dependencies]\nkompoz-camera = \"0.4\nbroken = { version = \nkompoz-qr = \"0.4\"\n= 3\n[dependencies\nx = \"1\"\n[dev-dependencies]\ny = { version = \"2\" } # note\n";
        let all = entries(text);
        let said: Vec<(&str, Option<&str>)> =
            all.iter().map(|e| (e.key.as_str(), e.version.as_ref().map(|v| v.value.as_str()))).collect();
        assert_eq!(said, [("kompoz-qr", Some("0.4")), ("y", Some("2"))]);
        assert_eq!(all[1].table, Table::Dev);
        assert!(entries("").is_empty() && entries("[dependencies]").is_empty());
        // (a string's escapes, a quoted key, Windows' line ends)
        let all = entries("[dependencies]\r\n\"kompoz-camera\" = { version = \"0.4\", registry = \"my\\\"own\" }\r\n");
        assert_eq!((all[0].key.as_str(), all[0].version.as_ref().unwrap().value.as_str()), ("kompoz-camera", "0.4"));
    }
}
