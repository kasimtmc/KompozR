//! A `mime` directory's text files, read where it has no `mime.cache`: `globs2` (`weight:type:pattern[:flags]`;
//! else the older `globs`, `type:pattern` of weight 50), `magic` (`MIME-Magic\0\n`, then `[priority:type]` sections
//! of `[indent]>offset=<length><value>[&mask][~word size][+range length]` lines), `aliases` and `subclasses`
//! (`type other` lines).

use super::{DirData, Magic, Matchlet, RawGlob};
use std::path::Path;

/// The directory's data; none where it has none of the files.
pub(crate) fn read(dir: &Path) -> Option<DirData> {
    let file = |name: &str| std::fs::read(dir.join(name)).ok();
    let globs2 = file("globs2");
    let globs = if globs2.is_none() { file("globs") } else { None };
    let magic = file("magic");
    let aliases = file("aliases");
    let subclasses = file("subclasses");
    if globs2.is_none() && globs.is_none() && magic.is_none() && aliases.is_none() && subclasses.is_none() {
        return None;
    }
    let text = |b: &Option<Vec<u8>>| b.as_deref().map(String::from_utf8_lossy).unwrap_or_default().into_owned();
    Some(DirData {
        globs: match &globs2 {
            Some(_) => parse_globs2(&text(&globs2)),
            None => parse_globs(&text(&globs)),
        },
        magic: magic.as_deref().map(parse_magic).unwrap_or_default(),
        aliases: pairs(&text(&aliases)),
        parents: pairs(&text(&subclasses)),
    })
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim_end).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// `globs2`'s lines.
pub(crate) fn parse_globs2(text: &str) -> Vec<RawGlob> {
    lines(text)
        .filter_map(|line| {
            let mut parts = line.splitn(3, ':');
            let weight = parts.next()?.parse().ok()?;
            let mime = parts.next()?.to_string();
            let rest = parts.next()?;
            // (flags after the pattern: `cs` the one the specification has; a pattern may have a `:` of its own)
            let (pattern, case_sensitive) = match rest.rsplit_once(':') {
                Some((p, flags)) if flags.split(',').all(|f| f.chars().all(|c| c.is_ascii_alphanumeric())) => {
                    (p, flags.split(',').any(|f| f == "cs"))
                }
                _ => (rest, false),
            };
            Some(RawGlob { weight, mime, pattern: pattern.to_string(), case_sensitive })
        })
        .collect()
}

/// The older `globs`' lines.
pub(crate) fn parse_globs(text: &str) -> Vec<RawGlob> {
    lines(text)
        .filter_map(|line| {
            let (mime, pattern) = line.split_once(':')?;
            Some(RawGlob { weight: 50, mime: mime.to_string(), pattern: pattern.to_string(), case_sensitive: false })
        })
        .collect()
}

fn pairs(text: &str) -> Vec<(String, String)> {
    lines(text)
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            Some((w.next()?.to_string(), w.next()?.to_string()))
        })
        .collect()
}

struct Bytes<'a> {
    b: &'a [u8],
    at: usize,
}

impl Bytes<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        let yes = self.peek() == Some(c);
        if yes {
            self.at += 1;
        }
        yes
    }

    fn number(&mut self) -> Option<usize> {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        std::str::from_utf8(&self.b[start..self.at]).ok()?.parse().ok()
    }

    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }

    /// Past the next newline (a line it can't read left out, as xdgmime does).
    fn skip_line(&mut self) {
        while let Some(c) = self.peek() {
            self.at += 1;
            if c == b'\n' {
                break;
            }
        }
    }
}

/// `magic`'s rules; none for a file that isn't one.
pub(crate) fn parse_magic(bytes: &[u8]) -> Vec<Magic> {
    let Some(body) = bytes.strip_prefix(b"MIME-Magic\0\n") else { return Vec::new() };
    let mut r = Bytes { b: body, at: 0 };
    let mut rules: Vec<Magic> = Vec::new();
    while r.peek().is_some() {
        if r.eat(b'[') {
            let start = r.at;
            while r.peek().is_some_and(|c| c != b']' && c != b'\n') {
                r.at += 1;
            }
            let header = String::from_utf8_lossy(&r.b[start..r.at]).into_owned();
            r.skip_line();
            match header.split_once(':') {
                Some((priority, mime)) => rules.push(Magic {
                    priority: priority.parse().unwrap_or(50),
                    mime: mime.to_string(),
                    matchlets: Vec::new(),
                }),
                // (a section that can't be read: its lines are left out with it)
                None => rules.push(Magic { priority: 0, mime: String::new(), matchlets: Vec::new() }),
            }
            continue;
        }
        let line = matchlet_line(&mut r);
        if let (Some((indent, m)), Some(rule)) = (line, rules.last_mut()) {
            attach(&mut rule.matchlets, indent, m);
        }
    }
    rules.retain(|r| !r.mime.is_empty());
    rules
}

/// One matchlet line: its indent and its matchlet (none where it can't be read: the line is left out).
fn matchlet_line(r: &mut Bytes<'_>) -> Option<(usize, Matchlet)> {
    let start = r.at;
    let parsed = (|| {
        let indent = if r.peek()?.is_ascii_digit() { r.number()? } else { 0 };
        if !r.eat(b'>') {
            return None;
        }
        let offset = r.number()?;
        if !r.eat(b'=') {
            return None;
        }
        let len = r.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)?;
        let mut value = r.take(len)?.to_vec();
        let mut mask = if r.eat(b'&') { Some(r.take(len)?.to_vec()) } else { None };
        let word = if r.eat(b'~') { r.number()? } else { 1 };
        let range = if r.eat(b'+') { r.number()? } else { 1 };
        if !r.eat(b'\n') {
            return None;
        }
        host_order(word, &mut value, mask.as_mut());
        Some((indent, Matchlet { start: offset, range: range.max(1), value, mask, children: Vec::new() }))
    })();
    if parsed.is_none() {
        r.at = start;
        r.skip_line();
    }
    parsed
}

/// A host-order word's value and mask (`word` 2 or 4 bytes), written big-endian: swapped on a little-endian
/// machine.
pub(crate) fn host_order(word: usize, value: &mut [u8], mask: Option<&mut Vec<u8>>) {
    if matches!(word, 2 | 4) && cfg!(target_endian = "little") && value.len().is_multiple_of(word) {
        value.chunks_mut(word).for_each(<[u8]>::reverse);
        if let Some(m) = mask {
            m.chunks_mut(word).for_each(<[u8]>::reverse);
        }
    }
}

/// `m` put under the last matchlet of indent `indent - 1` (a top one for 0); left out where there is none.
fn attach(list: &mut Vec<Matchlet>, indent: usize, m: Matchlet) {
    if indent == 0 {
        list.push(m);
        return;
    }
    if let Some(last) = list.last_mut() {
        attach(&mut last.children, indent - 1, m);
    }
}
