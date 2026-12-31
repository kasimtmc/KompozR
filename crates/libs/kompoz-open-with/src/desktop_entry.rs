//! (stage 21) The freedesktop Desktop Entry files of apps (the Desktop Entry Specification 1.5): a `.desktop` file
//! read ([`DesktopEntry::parse`]: its `[Desktop Entry]` group, its localized keys as the user's locale picks them,
//! the value escapes `\s \n \t \r \\`), whether it is an app to show on this desktop ([`DesktopEntry::is_shown_in`],
//! `Hidden`, `TryExec`), and its `Exec` line made into the commands that open files ([`DesktopEntry::commands`]:
//! quoting, the field codes `%f %F %u %U %i %c %k %%`, the deprecated ones left out).
//!
//! Plain Rust, tested on every host.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A locale as the specification matches localized keys by: `lang_COUNTRY.ENCODING@MODIFIER`'s parts.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct EntryLocale {
    pub lang: String,
    pub country: Option<String>,
    pub modifier: Option<String>,
}

impl EntryLocale {
    /// `de_DE.UTF-8@euro`'s parts; none for `C`, `POSIX` or nothing.
    pub fn parse(locale: &str) -> Option<EntryLocale> {
        let (rest, modifier) = match locale.split_once('@') {
            Some((r, m)) => (r, Some(m.to_string())),
            None => (locale, None),
        };
        let rest = rest.split('.').next().unwrap_or("");
        let (lang, country) = match rest.split_once('_') {
            Some((l, c)) => (l, Some(c.to_string())),
            None => (rest, None),
        };
        if lang.is_empty() || lang == "C" || lang == "POSIX" {
            return None;
        }
        Some(EntryLocale { lang: lang.to_string(), country, modifier })
    }

    /// The user's (`LC_ALL`, else `LC_MESSAGES`, else `LANG`).
    pub fn from_env() -> Option<EntryLocale> {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .find(|v| !v.is_empty())
            .and_then(|v| EntryLocale::parse(&v))
    }

    /// The keys' locales it takes, the best first (`lang_COUNTRY@MODIFIER`, `lang_COUNTRY`, `lang@MODIFIER`,
    /// `lang`).
    fn candidates(&self) -> Vec<String> {
        let mut c = Vec::new();
        if let (Some(country), Some(modifier)) = (&self.country, &self.modifier) {
            c.push(format!("{}_{country}@{modifier}", self.lang));
        }
        if let Some(country) = &self.country {
            c.push(format!("{}_{country}", self.lang));
        }
        if let Some(modifier) = &self.modifier {
            c.push(format!("{}@{modifier}", self.lang));
        }
        c.push(self.lang.clone());
        c
    }
}

/// A `.desktop` file's `[Desktop Entry]` group.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DesktopEntry {
    /// Its keys, as written (`Name`, `Name[de]`), their values unescaped.
    keys: HashMap<String, String>,
}

/// A string value's escapes (`\s \n \t \r \\`) undone; an unknown one kept as it is.
pub fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// A list value (`a;b;c;`, `\;` a `;` of an item) split.
pub fn list(value: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut item = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(';') => item.push(';'),
                Some(other) => {
                    item.push('\\');
                    item.push(other);
                }
                None => item.push('\\'),
            },
            ';' => items.push(std::mem::take(&mut item)),
            c => item.push(c),
        }
    }
    if !item.is_empty() {
        items.push(item);
    }
    items.into_iter().map(|i| unescape(i.trim())).filter(|i| !i.is_empty()).collect()
}

impl DesktopEntry {
    /// The `[Desktop Entry]` group of a file's text (comments, blank lines and the other groups left out; a key
    /// given twice: its first); none where there is no such group.
    pub fn parse(text: &str) -> Option<DesktopEntry> {
        let mut keys = HashMap::new();
        let mut in_group = false;
        let mut found = false;
        for line in text.lines() {
            let line = line.trim_start();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                in_group = line.trim_end() == "[Desktop Entry]";
                found |= in_group;
                continue;
            }
            if !in_group {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                keys.entry(k.trim().to_string()).or_insert_with(|| v.trim().to_string());
            }
        }
        found.then_some(DesktopEntry { keys })
    }

    /// The file at `path` read.
    pub fn read(path: &Path) -> Option<DesktopEntry> {
        DesktopEntry::parse(&std::fs::read_to_string(path).ok()?)
    }

    /// A key's value as written (not unescaped: the `Exec` line's, whose quoting has its own escapes).
    pub fn raw(&self, key: &str) -> Option<&str> {
        self.keys.get(key).map(String::as_str)
    }

    /// A string key's value.
    pub fn string(&self, key: &str) -> Option<String> {
        self.raw(key).map(unescape)
    }

    /// A localized key's value in `locale`'s best language there is, else its own.
    pub fn localized(&self, key: &str, locale: Option<&EntryLocale>) -> Option<String> {
        if let Some(locale) = locale {
            for l in locale.candidates() {
                if let Some(v) = self.raw(&format!("{key}[{l}]")) {
                    return Some(unescape(v));
                }
            }
        }
        self.string(key)
    }

    /// A boolean key's value (`true`; anything else, or none: false).
    pub fn boolean(&self, key: &str) -> bool {
        self.raw(key) == Some("true")
    }

    /// A list key's items.
    pub fn list(&self, key: &str) -> Vec<String> {
        self.raw(key).map(list).unwrap_or_default()
    }

    /// Whether it is an app (`Type=Application`; an older file without `Type` is taken as one).
    pub fn is_application(&self) -> bool {
        self.raw("Type").is_none_or(|t| t == "Application")
    }

    /// Whether it is one to show on a desktop of these names (`XDG_CURRENT_DESKTOP`'s, as written: `KDE`,
    /// `GNOME`, `ubuntu:GNOME` split): not `Hidden` (a deleted entry), its `OnlyShowIn` naming one of them where it
    /// has one, its `NotShowIn` none.
    pub fn is_shown_in(&self, desktops: &[String]) -> bool {
        if self.boolean("Hidden") {
            return false;
        }
        let only = self.list("OnlyShowIn");
        if !only.is_empty() && !only.iter().any(|d| desktops.contains(d)) {
            return false;
        }
        !self.list("NotShowIn").iter().any(|d| desktops.contains(d))
    }

    /// Whether its `TryExec` program is there (an absolute path to an executable file, or a name on `path`); true
    /// without one.
    pub fn try_exec_found(&self, path: &[PathBuf]) -> bool {
        match self.string("TryExec") {
            Some(program) if !program.is_empty() => find_program(&program, path).is_some(),
            _ => true,
        }
    }

    /// Whether it opens files of `mime_type` by its own `MimeType` key.
    pub fn declares(&self, mime_type: &str) -> bool {
        self.list("MimeType").iter().any(|t| t.eq_ignore_ascii_case(mime_type))
    }

    /// The commands its `Exec` line makes to open `files` (none: start it without any): several where it takes one
    /// file at a time (`%f`, `%u`: one command per file, as GLib starts them), one otherwise. `name` is its `%c`,
    /// `desktop_file` its `%k`. A line that has none of the file codes gets the files after its arguments (as KDE
    /// starts such an app). An error where its line can't be split (an unclosed quote) or is empty.
    pub fn commands(&self, files: &[PathBuf], name: &str, desktop_file: &Path) -> Result<Vec<Vec<String>>, String> {
        let exec = self.raw("Exec").ok_or("no Exec line")?;
        let args = split_exec(&unescape(exec))?;
        if args.is_empty() {
            return Err("an empty Exec line".into());
        }
        let icon = self.string("Icon").filter(|i| !i.is_empty());
        let codes: Vec<char> = args.iter().flat_map(|a| field_codes(a)).collect();
        let one_at_a_time =
            !codes.iter().any(|c| matches!(c, 'F' | 'U')) && codes.iter().any(|c| matches!(c, 'f' | 'u'));
        let takes_files = codes.iter().any(|c| matches!(c, 'f' | 'F' | 'u' | 'U'));
        let batches: Vec<&[PathBuf]> =
            if one_at_a_time && files.len() > 1 { files.chunks(1).collect() } else { vec![files] };
        let mut commands = Vec::new();
        for batch in batches {
            let mut out = Vec::new();
            for arg in &args {
                match arg.as_str() {
                    "%F" => out.extend(batch.iter().map(|f| f.to_string_lossy().into_owned())),
                    "%U" => out.extend(batch.iter().map(|f| file_uri(f))),
                    "%i" => {
                        if let Some(icon) = &icon {
                            out.push("--icon".into());
                            out.push(icon.clone());
                        }
                    }
                    _ => {
                        if let Some(expanded) = expand(arg, batch, name, desktop_file) {
                            out.push(expanded);
                        }
                    }
                }
            }
            if !takes_files {
                out.extend(batch.iter().map(|f| f.to_string_lossy().into_owned()));
            }
            commands.push(out);
        }
        Ok(commands)
    }
}

/// The field codes in an argument (`%f` → `f`; `%%` isn't one).
fn field_codes(arg: &str) -> Vec<char> {
    let mut codes = Vec::new();
    let mut chars = arg.chars();
    while let Some(c) = chars.next() {
        if c == '%'
            && let Some(code) = chars.next()
            && code != '%'
        {
            codes.push(code);
        }
    }
    codes
}

/// An argument with its field codes expanded (`%f` the first file, `%u` its URI, `%c` the name, `%k` the file,
/// `%%` a `%`; `%F` and `%U` in an argument with other text, as `%f` and `%u`; the deprecated and unknown codes
/// left out); none where it was a lone code that gives nothing (`%f` without a file).
fn expand(arg: &str, files: &[PathBuf], name: &str, desktop_file: &Path) -> Option<String> {
    let mut out = String::new();
    let mut chars = arg.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('f' | 'F') => {
                if let Some(f) = files.first() {
                    out.push_str(&f.to_string_lossy());
                }
            }
            Some('u' | 'U') => {
                if let Some(f) = files.first() {
                    out.push_str(&file_uri(f));
                }
            }
            Some('c') => out.push_str(name),
            Some('k') => out.push_str(&desktop_file.to_string_lossy()),
            _ => {} // (%i alone is its own; %d %D %n %N %v %m deprecated: nothing)
        }
    }
    (!out.is_empty() || field_codes(arg).is_empty()).then_some(out)
}

/// An `Exec` line (its string escapes already undone) split into its arguments: spaces between them; a double
/// quoted one may have spaces, and `\"`, `` \` ``, `\$` and `\\` in it are those characters.
pub fn split_exec(line: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut arg = String::new();
    let mut has_arg = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' => {
                if has_arg {
                    args.push(std::mem::take(&mut arg));
                    has_arg = false;
                }
            }
            '"' => {
                has_arg = true;
                loop {
                    match chars.next() {
                        None => return Err(format!("an unclosed quote in the Exec line {line:?}")),
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(e @ ('"' | '`' | '$' | '\\')) => arg.push(e),
                            Some(other) => {
                                arg.push('\\');
                                arg.push(other);
                            }
                            None => return Err(format!("an unclosed quote in the Exec line {line:?}")),
                        },
                        Some(other) => arg.push(other),
                    }
                }
            }
            c => {
                has_arg = true;
                arg.push(c);
            }
        }
    }
    if has_arg {
        args.push(arg);
    }
    Ok(args)
}

/// Where the program `program` is: itself where it is a path (with a `/`), else the first executable file of that
/// name in `path`'s directories.
pub fn find_program(program: &str, path: &[PathBuf]) -> Option<PathBuf> {
    let executable = |p: &Path| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        {
            p.is_file()
        }
    };
    if program.contains('/') {
        let p = PathBuf::from(program);
        return executable(&p).then_some(p);
    }
    path.iter().map(|d| d.join(program)).find(|p| executable(p))
}

/// The directories of `PATH`.
pub fn env_path() -> Vec<PathBuf> {
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default()
}

/// A path's `file://` URI (its bytes other than the unreserved ones and `/` percent-encoded, RFC 3986).
pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    };
    #[cfg(not(unix))]
    let bytes = path.to_string_lossy().replace('\\', "/").into_bytes();
    for b in bytes {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}
