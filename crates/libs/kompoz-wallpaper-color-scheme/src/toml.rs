//! Top-level values read from a TOML document (TOML 1.0): what the wallpaper's palette file says (the palette Yurt's
//! Kilim writes for the apps: [`palette`](crate::palette)), without a TOML crate. Just enough of TOML to find a key:
//! every other key's value is skipped as TOML writes it (strings, arrays and inline tables across lines, comments), so
//! nothing in them is taken for the key; the key is looked for before the document's first table (whose keys are
//! that table's).

/// The value of the top-level key `key` of a TOML document as `value` reads it; none if the document has no such key
/// before its first table, `value` reads none there (its value isn't of that kind), or the document isn't TOML up to
/// it.
fn top_level<T>(toml: &str, key: &str, value: impl Fn(&mut Reader<'_>) -> Option<T>) -> Option<T> {
    let mut reader = Reader { text: toml.strip_prefix('\u{feff}').unwrap_or(toml), at: 0 };
    loop {
        reader.skip_blank_lines();
        match reader.peek() {
            None | Some(b'[') => return None, // (the end, or a table: no top-level key after it)
            _ => {}
        }
        let path = reader.key_path()?;
        if reader.next() != Some(b'=') {
            return None;
        }
        reader.skip_spaces();
        if path.len() == 1 && path[0] == key {
            let value = value(&mut reader)?;
            return reader.line_ends().then_some(value);
        }
        reader.skip_value()?;
        if !reader.line_ends() {
            return None;
        }
    }
}

/// The top-level key `key`'s string (a basic or literal string, on one line or multi-line, its escapes read).
pub(crate) fn top_level_string(toml: &str, key: &str) -> Option<String> {
    top_level(toml, key, |r| r.string())
}

/// The top-level key `key`'s integer: decimal digits, a sign before them or not (TOML's other ways of writing one,
/// `_` between digits, hex, octal and binary, are not read: none).
pub(crate) fn top_level_integer(toml: &str, key: &str) -> Option<i64> {
    top_level(toml, key, |r| r.integer())
}

/// The top-level key `key`'s array of strings (each a basic or literal string, on one line or multi-line), across
/// lines, comments in it; none if it isn't an array or one of its values isn't a string.
pub(crate) fn top_level_strings(toml: &str, key: &str) -> Option<Vec<String>> {
    top_level(toml, key, |r| r.strings())
}

/// A TOML document read from its start.
struct Reader<'a> {
    text: &'a str,
    /// Where it is (a byte's index, always at a character's start).
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.at += 1;
        Some(b)
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.text[self.at..].starts_with(prefix)
    }

    /// Spaces and tabs.
    fn skip_spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.at += 1;
        }
    }

    /// A comment, to its line's end (the newline left).
    fn skip_comment(&mut self) {
        if self.peek() == Some(b'#') {
            while !matches!(self.peek(), None | Some(b'\n')) && !self.starts_with("\r\n") {
                self.at += 1;
            }
        }
    }

    /// A newline (LF or CRLF), if one is here.
    fn newline(&mut self) -> bool {
        if self.starts_with("\r\n") {
            self.at += 2;
            true
        } else if self.peek() == Some(b'\n') {
            self.at += 1;
            true
        } else {
            false
        }
    }

    /// Blank lines and comments.
    fn skip_blank_lines(&mut self) {
        loop {
            self.skip_spaces();
            self.skip_comment();
            if !self.newline() {
                return;
            }
        }
    }

    /// Whether only spaces and a comment are left on the line (its newline then taken), or the document ends.
    fn line_ends(&mut self) -> bool {
        self.skip_spaces();
        self.skip_comment();
        self.newline() || self.peek().is_none()
    }

    /// A key and the spaces after it: its parts (bare, `"basic"` or `'literal'`, not multi-line) split by dots.
    fn key_path(&mut self) -> Option<Vec<String>> {
        let mut path = Vec::new();
        loop {
            self.skip_spaces();
            let part = match self.peek()? {
                b'"' | b'\'' if self.starts_with("\"\"\"") || self.starts_with("'''") => return None,
                b'"' | b'\'' => self.string()?,
                _ => {
                    let start = self.at;
                    while self.peek().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                        self.at += 1;
                    }
                    if self.at == start {
                        return None;
                    }
                    self.text[start..self.at].to_string()
                }
            };
            path.push(part);
            self.skip_spaces();
            if self.peek() != Some(b'.') {
                return Some(path);
            }
            self.at += 1;
        }
    }

    /// The string here (basic, literal, multi-line basic or multi-line literal), its escapes read; none if there is
    /// none or it is broken (unclosed, a bad escape, a control character TOML doesn't allow in it).
    fn string(&mut self) -> Option<String> {
        let quote = self.peek().filter(|q| matches!(q, b'"' | b'\''))? as char;
        let basic = quote == '"';
        let multi_line = self.text.as_bytes()[self.at..].starts_with(&[quote as u8; 3]);
        self.at += if multi_line { 3 } else { 1 };
        if multi_line {
            self.newline(); // (a newline right after the opening quotes isn't the string's)
        }
        let mut out = String::new();
        loop {
            let c = self.text[self.at..].chars().next()?;
            if c == quote {
                if !multi_line {
                    self.at += 1;
                    return Some(out);
                }
                let run = self.text.as_bytes()[self.at..].iter().take_while(|&&b| b == quote as u8).count();
                self.at += run;
                if run < 3 {
                    out.extend(std::iter::repeat_n(quote, run));
                    continue;
                }
                // (Up to two quotes of the text may come right before the closing three.)
                if run > 5 {
                    return None;
                }
                out.extend(std::iter::repeat_n(quote, run - 3));
                return Some(out);
            }
            if basic && c == '\\' {
                self.at += 1;
                self.escape(multi_line, &mut out)?;
                continue;
            }
            match c {
                '\n' if multi_line => {}
                '\r' if multi_line && self.starts_with("\r\n") => {}
                '\t' => {}
                c if c.is_control() => return None, // (a newline in a one-line string too)
                _ => {}
            }
            out.push(c);
            self.at += c.len_utf8();
        }
    }

    /// A basic string's escape after its backslash, put in `out`; in a multi-line one a line-ending backslash too (the
    /// whitespace and newlines after it aren't the string's).
    fn escape(&mut self, multi_line: bool, out: &mut String) -> Option<()> {
        let unicode = |r: &mut Self, digits: usize| {
            let hex = r.text.get(r.at..r.at + digits).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
            r.at += digits;
            char::from_u32(u32::from_str_radix(hex, 16).ok()?)
        };
        let c = match self.peek()? {
            b'b' => '\u{8}',
            b't' => '\t',
            b'n' => '\n',
            b'f' => '\u{c}',
            b'r' => '\r',
            b'"' => '"',
            b'\\' => '\\',
            b'u' => {
                self.at += 1;
                out.push(unicode(self, 4)?);
                return Some(());
            }
            b'U' => {
                self.at += 1;
                out.push(unicode(self, 8)?);
                return Some(());
            }
            b' ' | b'\t' | b'\r' | b'\n' if multi_line => {
                self.skip_spaces();
                if !self.newline() {
                    return None;
                }
                loop {
                    self.skip_spaces();
                    if !self.newline() {
                        return Some(());
                    }
                }
            }
            _ => return None,
        };
        self.at += 1;
        out.push(c);
        Some(())
    }

    /// A decimal integer here, a sign before it or not.
    fn integer(&mut self) -> Option<i64> {
        let start = self.at;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.at += 1;
        }
        let digits = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.at += 1;
        }
        if self.at == digits || self.peek().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.') {
            return None;
        }
        self.text[start..self.at].parse().ok()
    }

    /// Blank space in an array: spaces, newlines and comments.
    fn skip_array_space(&mut self) {
        loop {
            self.skip_spaces();
            self.skip_comment();
            if !self.newline() {
                return;
            }
        }
    }

    /// An array of strings here (a comma after the last one or not).
    fn strings(&mut self) -> Option<Vec<String>> {
        if self.next() != Some(b'[') {
            return None;
        }
        let mut out = Vec::new();
        loop {
            self.skip_array_space();
            if self.peek() == Some(b']') {
                self.at += 1;
                return Some(out);
            }
            out.push(self.string()?);
            self.skip_array_space();
            match self.next()? {
                b',' => {}
                b']' => return Some(out),
                _ => return None,
            }
        }
    }

    /// A value of any kind, skipped: a string, an array or an inline table (to its closing bracket, across lines,
    /// comments in an array too), else a number, a boolean or a date and time (to its line's end or its comment).
    fn skip_value(&mut self) -> Option<()> {
        match self.peek()? {
            b'"' | b'\'' => self.string().map(drop),
            b'[' | b'{' => {
                let mut depth = 0usize;
                loop {
                    match self.peek()? {
                        b'"' | b'\'' => {
                            self.string()?;
                        }
                        b'#' => self.skip_comment(),
                        b'[' | b'{' => {
                            depth += 1;
                            self.at += 1;
                        }
                        b']' | b'}' => {
                            depth -= 1;
                            self.at += 1;
                            if depth == 0 {
                                return Some(());
                            }
                        }
                        _ => self.at += self.text[self.at..].chars().next()?.len_utf8(),
                    }
                }
            }
            _ => {
                let start = self.at;
                while !matches!(self.peek(), None | Some(b'#' | b'\n')) && !self.starts_with("\r\n") {
                    self.at += self.text[self.at..].chars().next()?.len_utf8();
                }
                (self.at > start).then_some(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{top_level_integer, top_level_string, top_level_strings};

    /// (A string key's: `gorsel`, a path, here.)
    fn gorsel(toml: &str) -> Option<String> {
        top_level_string(toml, "gorsel")
    }

    #[test]
    fn integers_are_read() {
        assert_eq!(top_level_integer("version = 1\n", "version"), Some(1));
        assert_eq!(top_level_integer("# x\nversion=+12 # twelve", "version"), Some(12));
        assert_eq!(top_level_integer("version = -3", "version"), Some(-3));
        for bad in ["version = 1.0", "version = 1_0", "version = 0x1", "version = \"1\"", "version = ", "version = 1a"]
        {
            assert_eq!(top_level_integer(bad, "version"), None, "{bad}");
        }
    }

    #[test]
    fn arrays_of_strings_are_read() {
        let strings = |toml: &str| top_level_strings(toml, "a");
        assert_eq!(strings("a = []"), Some(vec![]));
        assert_eq!(strings("a = [\"x\", 'y']"), Some(vec!["x".to_string(), "y".to_string()]));
        assert_eq!(
            strings("a = [\n  \"x\", # one\n  \"y\",\n]\nb = 1\n"),
            Some(vec!["x".to_string(), "y".to_string()])
        );
        assert_eq!(strings("b = [1, 2]\na = [\"z\"]"), Some(vec!["z".to_string()]));
        for bad in ["a = [1]", "a = [\"x\" \"y\"]", "a = [\"x\",,]", "a = [\"x\"", "a = \"x\"", "a = [\"x\"] y"] {
            assert_eq!(strings(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_key_s_string_is_read() {
        assert_eq!(gorsel("gorsel = \"/a/b.webp\"").as_deref(), Some("/a/b.webp"));
        assert_eq!(gorsel("gorsel=\"/a/b.png\"\n").as_deref(), Some("/a/b.png"));
        assert_eq!(gorsel("  gorsel\t=  '/a/b.jpg'   # the picture\r\n").as_deref(), Some("/a/b.jpg"));
        // (Its key quoted.)
        assert_eq!(gorsel("\"gorsel\" = '/q.png'").as_deref(), Some("/q.png"));
        assert_eq!(gorsel("'gorsel' = '/q.png'").as_deref(), Some("/q.png"));
        // (Comments, blank lines and other keys before it, a table after it.)
        let doc = "# Kilim\n\n\
                   other = 3\nlist = [1, \"gorsel = '/no'\", # a comment\n  2]\ninline = { a = 1, b = \"x\" }\n\
                   date = 1979-05-27 07:32:00Z\nml = \"\"\"\ngorsel = \"/no\"\n[table]\n\"\"\"\n\
                   gorsel = \"/yes.webp\"\n\n[table]\ngorsel = \"/table.webp\"\n";
        assert_eq!(gorsel(doc).as_deref(), Some("/yes.webp"));
    }

    #[test]
    fn escapes_and_string_kinds_are_toml_s() {
        assert_eq!(gorsel(r#"gorsel = "/a\\b \"c\" \t\u00e7\U0001F600""#).as_deref(), Some("/a\\b \"c\" \tç😀"));
        // (Literal strings keep backslashes.)
        assert_eq!(gorsel(r"gorsel = 'C:\no\escapes'").as_deref(), Some(r"C:\no\escapes"));
        assert_eq!(gorsel("gorsel = \"/yurtlar/göl kıyısı.webp\"").as_deref(), Some("/yurtlar/göl kıyısı.webp"));
        // (Multi-line: the first newline dropped, a line-ending backslash joining lines, quotes before the end.)
        assert_eq!(gorsel("gorsel = \"\"\"\n/a/\\\n    b.webp\"\"\"").as_deref(), Some("/a/b.webp"));
        assert_eq!(gorsel("gorsel = '''\n/a/'b'.png'''").as_deref(), Some("/a/'b'.png"));
        assert_eq!(gorsel("gorsel = \"\"\"/a\"\"\"\"\"").as_deref(), Some("/a\"\""));
        assert_eq!(gorsel("gorsel = \"\"").as_deref(), Some(""));
    }

    #[test]
    fn no_string_for_the_key() {
        assert_eq!(gorsel(""), None);
        assert_eq!(gorsel("# only a comment\n"), None);
        assert_eq!(gorsel("other = \"/a.webp\""), None);
        assert_eq!(gorsel("gorsel_x = \"/a.webp\""), None);
        // (In a table, or a dotted key: not the top-level key.)
        assert_eq!(gorsel("[kilim]\ngorsel = \"/a.webp\""), None);
        assert_eq!(gorsel("gorsel.x = \"/a.webp\""), None);
        // (Not a string.)
        assert_eq!(gorsel("gorsel = 3"), None);
        assert_eq!(gorsel("gorsel = [\"/a.webp\"]"), None);
        // (Broken: unclosed, a bad escape, a newline in a one-line string, something after the value, no `=`.)
        assert_eq!(gorsel("gorsel = \"/a.webp"), None);
        assert_eq!(gorsel("gorsel = \"/a\\q.webp\""), None);
        assert_eq!(gorsel("gorsel = \"/a\n.webp\""), None);
        assert_eq!(gorsel("gorsel = \"/a.webp\" x"), None);
        assert_eq!(gorsel("gorsel \"/a.webp\""), None);
        assert_eq!(gorsel("other = \ngorsel = \"/a.webp\""), None);
    }
}
