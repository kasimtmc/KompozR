//! Markdown read into blocks and inlines: CommonMark's (headings, paragraphs, block quotes, lists, fenced and
//! indented code, thematic breaks, emphasis, code spans, links, images, autolinks, hard breaks, escapes and
//! entities) and GitHub's (tables, task list items, strikethrough, bare URLs). What [`Markdown`](crate::Markdown)
//! shows and a rich text (kompoz-richtext's `RichTextState::set_markdown`) takes in.
//!
//! mikepenz's renderer reads Markdown with JetBrains' parser (`org.intellij.markdown`), whose tree is an AST of
//! offsets into the text; this is the C++ Kompoz's own parser instead, its tree the parts themselves, which is all
//! a renderer and an editor need of it.
//!
//! Positions are bytes; the markup is ASCII, so every split falls between characters.

/// What kind of inline an [`Inline`] is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InlineKind {
    #[default]
    Text,
    Emphasis,
    Strong,
    Strikethrough,
    Code,
    Link,
    Image,
    HardBreak,
    SoftBreak,
    Html,
}

/// A run of a paragraph's (or heading's, or table cell's) text and its markup.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    pub kind: InlineKind,
    /// Text's, Code's, Html's (the tag as written).
    pub text: String,
    /// Link's, Image's.
    pub url: String,
    /// Link's, Image's.
    pub title: String,
    /// Emphasis', Strong's, Strikethrough's, Link's; Image's: its alt text.
    pub children: Vec<Inline>,
}

impl Inline {
    /// A text run.
    pub fn text(text: impl Into<String>) -> Inline {
        Inline { text: text.into(), ..Inline::default() }
    }

    fn of(kind: InlineKind) -> Inline {
        Inline { kind, ..Inline::default() }
    }
}

/// A table column's alignment (GitHub's `:--`, `:-:`, `--:`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TableAlign {
    #[default]
    None,
    Left,
    Center,
    Right,
}

/// What kind of block a [`Block`] is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlockKind {
    #[default]
    Paragraph,
    Heading,
    BlockQuote,
    List,
    ListItem,
    CodeBlock,
    ThematicBreak,
    Table,
    HtmlBlock,
}

/// A block of a Markdown document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    /// Heading's 1..6.
    pub level: i32,
    /// List's.
    pub ordered: bool,
    /// An ordered List's first number.
    pub start: i32,
    /// List's: its items' paragraphs without blank lines between.
    pub tight: bool,
    /// List's: '-', '*', '+' or the ordered one's '.' or ')'.
    pub marker: char,
    /// A task ListItem's.
    pub checked: Option<bool>,
    /// CodeBlock's: in ``` or ~~~ (else indented).
    pub fenced: bool,
    /// CodeBlock's (a fence's language).
    pub info: String,
    /// CodeBlock's text, HtmlBlock's.
    pub literal: String,
    /// Paragraph's, Heading's.
    pub inlines: Vec<Inline>,
    /// BlockQuote's, List's (its items), ListItem's.
    pub children: Vec<Block>,
    /// Table's columns.
    pub aligns: Vec<TableAlign>,
    /// Table's: the header, then the body; each row its cells.
    pub rows: Vec<Vec<Vec<Inline>>>,
}

impl Default for Block {
    fn default() -> Self {
        Block {
            kind: BlockKind::Paragraph,
            level: 0,
            ordered: false,
            start: 1,
            tight: true,
            marker: '-',
            checked: None,
            fenced: false,
            info: String::new(),
            literal: String::new(),
            inlines: Vec::new(),
            children: Vec::new(),
            aligns: Vec::new(),
            rows: Vec::new(),
        }
    }
}

impl Block {
    fn of(kind: BlockKind) -> Block {
        Block { kind, ..Block::default() }
    }
}

/// The blocks of a Markdown document.
pub fn parse(markdown: &str) -> Vec<Block> {
    parse_lines(&split_lines(markdown))
}

/// The inlines of a paragraph's text.
pub fn parse_inlines(text: &str) -> Vec<Inline> {
    let mut nodes = InlineParser::new(trimmed(text)).run();
    merge_texts(&mut nodes);
    nodes
}

/// The text of inlines without their markup (an image's alt text, a heading's anchor).
pub fn plain_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for n in inlines {
        match n.kind {
            InlineKind::Text | InlineKind::Code => out += &n.text,
            InlineKind::SoftBreak => out.push(' '),
            InlineKind::HardBreak => out.push('\n'),
            InlineKind::Html => {}
            _ => out += &plain_text(&n.children),
        }
    }
    out
}

// ---- lines -------------------------------------------------------------------------------------------------

fn split_lines(s: &str) -> Vec<String> {
    let mut lines: Vec<String> = s
        .split('\n')
        .map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            // Tabs to the next stop of four (as CommonMark counts columns).
            let mut expanded = String::with_capacity(line.len());
            for c in line.chars() {
                if c == '\t' {
                    let n = 4 - expanded.len() % 4;
                    expanded.extend(std::iter::repeat_n(' ', n));
                } else {
                    expanded.push(c);
                }
            }
            expanded
        })
        .collect();
    if lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines
}

fn indent_of(line: &str) -> usize {
    line.bytes().take_while(|&b| b == b' ').count()
}

fn blank(line: &str) -> bool {
    line.bytes().all(|b| b == b' ')
}

fn trimmed(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t')
}

fn drop_indent(line: &str, n: usize) -> String {
    line[indent_of(line).min(n)..].to_string()
}

fn thematic_break(line: &str) -> bool {
    if indent_of(line) > 3 {
        return false;
    }
    let mut c = 0u8;
    let mut count = 0;
    for x in line.bytes() {
        if x == b' ' {
            continue;
        }
        if x != b'-' && x != b'*' && x != b'_' {
            return false;
        }
        if c != 0 && x != c {
            return false;
        }
        c = x;
        count += 1;
    }
    count >= 3
}

fn atx_level(line: &str) -> usize {
    let indent = indent_of(line);
    if indent > 3 {
        return 0;
    }
    let t = &line.as_bytes()[indent..];
    let n = t.iter().take_while(|&&b| b == b'#').count();
    if !(1..=6).contains(&n) {
        return 0;
    }
    if n < t.len() && t[n] != b' ' {
        return 0;
    }
    n
}

struct Fence {
    c: u8,
    length: usize,
    indent: usize,
    info: String,
}

fn fence_open(line: &str) -> Option<Fence> {
    let indent = indent_of(line);
    if indent > 3 {
        return None;
    }
    let t = &line[indent..];
    let c = *t.as_bytes().first()?;
    if c != b'`' && c != b'~' {
        return None;
    }
    let n = t.bytes().take_while(|&b| b == c).count();
    if n < 3 {
        return None;
    }
    let info = trimmed(&t[n..]).to_string();
    if c == b'`' && info.contains('`') {
        return None;
    }
    Some(Fence { c, length: n, indent, info })
}

fn fence_closes(line: &str, f: &Fence) -> bool {
    if indent_of(line) > 3 {
        return false;
    }
    let t = trimmed(line);
    t.len() >= f.length && t.bytes().all(|x| x == f.c)
}

struct ListMarker {
    ordered: bool,
    /// '-', '*', '+', or '.' / ')'.
    c: char,
    number: i32,
    /// The column its content starts at.
    content_indent: usize,
    /// Nothing after the marker.
    empty: bool,
}

fn list_marker(line: &str) -> Option<ListMarker> {
    let indent = indent_of(line);
    if indent > 3 {
        return None;
    }
    let t = &line[indent..];
    let b = t.as_bytes();
    let first = *b.first()?;
    let (ordered, c, number, width) = if first == b'-' || first == b'*' || first == b'+' {
        (false, first as char, 0, 1)
    } else {
        let d = b.iter().take(10).take_while(|x| x.is_ascii_digit()).count();
        if d == 0 || d > 9 || d >= b.len() || (b[d] != b'.' && b[d] != b')') {
            return None;
        }
        (true, b[d] as char, t[..d].parse().unwrap_or(0), d + 1)
    };
    let rest = &t[width..];
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    let empty = blank(rest);
    let mut spaces = indent_of(rest);
    if empty || spaces > 4 {
        spaces = 1; // (an indented code block after it: one space is the marker's)
    }
    Some(ListMarker { ordered, c, number, content_indent: indent + width + spaces, empty })
}

fn table_delimiter_row(line: &str) -> Option<Vec<TableAlign>> {
    let mut t = trimmed(line);
    if t.is_empty() || !t.contains('-') {
        return None;
    }
    t = t.strip_prefix('|').unwrap_or(t);
    t = t.strip_suffix('|').unwrap_or(t);
    let mut out = Vec::new();
    for cell in t.split('|') {
        let cell = trimmed(cell);
        if cell.is_empty() {
            return None;
        }
        let left = cell.starts_with(':');
        let right = cell.ends_with(':');
        let from = usize::from(left);
        let to = cell.len() - usize::from(right && cell.len() > 1);
        let dashes = if from <= to { &cell[from..to] } else { "" };
        if dashes.is_empty() || !dashes.bytes().all(|c| c == b'-') {
            return None;
        }
        out.push(match (left, right) {
            (true, true) => TableAlign::Center,
            (true, false) => TableAlign::Left,
            (false, true) => TableAlign::Right,
            _ => TableAlign::None,
        });
    }
    Some(out)
}

fn table_cells(line: &str) -> Vec<String> {
    let mut t = trimmed(line);
    t = t.strip_prefix('|').unwrap_or(t);
    if t.ends_with('|') && !t.ends_with("\\|") {
        t = &t[..t.len() - 1];
    }
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut code = false;
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            cell.push('|');
            chars.next();
        } else if c == '`' {
            code = !code;
            cell.push(c);
        } else if c == '|' && !code {
            cells.push(trimmed(&cell).to_string());
            cell.clear();
        } else {
            cell.push(c);
        }
    }
    cells.push(trimmed(&cell).to_string());
    cells
}

/// Whether a line starts a block that ends a paragraph (a list only with content, an ordered one only at 1:
/// CommonMark's rule).
fn interrupts_paragraph(line: &str) -> bool {
    if blank(line) {
        return true;
    }
    let indent = indent_of(line);
    if indent > 3 {
        return false;
    }
    if atx_level(line) > 0 || thematic_break(line) || fence_open(line).is_some() {
        return true;
    }
    let t = &line.as_bytes()[indent..];
    if t.first() == Some(&b'>') {
        return true;
    }
    if let Some(m) = list_marker(line)
        && !m.empty
        && (!m.ordered || m.number == 1)
    {
        return true;
    }
    if t.len() > 1 && t[0] == b'<' && (t[1].is_ascii_alphabetic() || t[1] == b'/') {
        const BLOCKS: [&str; 20] = [
            "div",
            "p",
            "table",
            "pre",
            "ul",
            "ol",
            "li",
            "blockquote",
            "h1",
            "h2",
            "h3",
            "h4",
            "h5",
            "h6",
            "hr",
            "section",
            "details",
            "summary",
            "dl",
            "figure",
        ];
        let from = if t[1] == b'/' { 2 } else { 1 };
        let name: String = t[from..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase() as char)
            .collect();
        return BLOCKS.contains(&name.as_str());
    }
    false
}

fn joined(lines: &[String]) -> String {
    lines.join("\n")
}

fn parse_lines(lines: &[String]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        if blank(line) {
            i += 1;
            continue;
        }
        let indent = indent_of(line);
        // Indented code.
        if indent >= 4 {
            let mut code = Vec::new();
            while i < lines.len() && (blank(&lines[i]) || indent_of(&lines[i]) >= 4) {
                code.push(drop_indent(&lines[i], 4));
                i += 1;
            }
            while code.last().is_some_and(|l| blank(l)) {
                code.pop();
            }
            blocks.push(Block { literal: joined(&code), ..Block::of(BlockKind::CodeBlock) });
            continue;
        }
        if let Some(f) = fence_open(line) {
            i += 1;
            let mut code = Vec::new();
            while i < lines.len() && !fence_closes(&lines[i], &f) {
                code.push(drop_indent(&lines[i], f.indent));
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push(Block {
                fenced: true,
                info: f.info,
                literal: joined(&code),
                ..Block::of(BlockKind::CodeBlock)
            });
            continue;
        }
        let level = atx_level(line);
        if level > 0 {
            let mut t = trimmed(&line[indent + level..]);
            // (a closing run of #s, after a space)
            let end = t.trim_end_matches('#').len();
            if end == 0 || t.as_bytes()[end - 1] == b' ' {
                t = trimmed(&t[..end]);
            }
            blocks.push(Block { level: level as i32, inlines: parse_inlines(t), ..Block::of(BlockKind::Heading) });
            i += 1;
            continue;
        }
        if thematic_break(line) {
            blocks.push(Block::of(BlockKind::ThematicBreak));
            i += 1;
            continue;
        }
        let t = &line[indent..];
        if t.starts_with('>') {
            let mut inner: Vec<String> = Vec::new();
            while i < lines.len() {
                let l = &lines[i];
                let ind = indent_of(l);
                if ind <= 3 && l.as_bytes().get(ind) == Some(&b'>') {
                    let rest = &l[ind + 1..];
                    inner.push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
                    i += 1;
                } else if !blank(l) && inner.last().is_some_and(|b| !blank(b)) && !interrupts_paragraph(l) {
                    inner.push(l.clone()); // (a lazy continuation of its paragraph)
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(Block { children: parse_lines(&inner), ..Block::of(BlockKind::BlockQuote) });
            continue;
        }
        if let Some(m) = list_marker(line) {
            let mut list = Block {
                ordered: m.ordered,
                start: if m.ordered { m.number } else { 1 },
                marker: m.c,
                ..Block::of(BlockKind::List)
            };
            let mut saw_blank_between = false;
            while i < lines.len() {
                let Some(mm) = list_marker(&lines[i]).filter(|mm| mm.ordered == list.ordered && mm.c == list.marker)
                else {
                    break;
                };
                // The item: its first line's content, then what is indented to its content (or lazy).
                let first = lines[i].get(mm.content_indent..).unwrap_or("").to_string();
                let mut item = vec![first];
                i += 1;
                let mut blank_inside = false;
                while i < lines.len() {
                    let l = &lines[i];
                    if blank(l) {
                        // (a blank line ends the item if what follows isn't indented to it)
                        let mut k = i;
                        while k < lines.len() && blank(&lines[k]) {
                            k += 1;
                        }
                        if k < lines.len() && indent_of(&lines[k]) >= mm.content_indent {
                            while i < k {
                                item.push(String::new());
                                i += 1;
                            }
                            blank_inside = true;
                            continue;
                        }
                        break;
                    }
                    if indent_of(l) >= mm.content_indent {
                        item.push(drop_indent(l, mm.content_indent));
                        i += 1;
                    } else if !blank(item.last().expect("an item's line"))
                        && !interrupts_paragraph(l)
                        && list_marker(l).is_none()
                    {
                        item.push(l.clone()); // lazy
                        i += 1;
                    } else {
                        break;
                    }
                }
                let mut it = Block::of(BlockKind::ListItem);
                // A task item: "[ ] " or "[x] " first.
                let f = item[0].as_bytes();
                if f.len() >= 3
                    && f[0] == b'['
                    && f[2] == b']'
                    && (f.len() == 3 || f[3] == b' ')
                    && matches!(f[1], b' ' | b'x' | b'X')
                {
                    it.checked = Some(f[1] != b' ');
                    item[0] = item[0].get(4..).unwrap_or("").to_string();
                }
                it.children = parse_lines(&item);
                if blank_inside && it.children.len() > 1 {
                    list.tight = false;
                }
                list.children.push(it);
                // Blank lines before the next item make the list loose.
                let mut k = i;
                while k < lines.len() && blank(&lines[k]) {
                    k += 1;
                }
                if k > i
                    && k < lines.len()
                    && let Some(next) = list_marker(&lines[k])
                    && next.ordered == list.ordered
                    && next.c == list.marker
                {
                    saw_blank_between = true;
                    i = k;
                }
            }
            if saw_blank_between {
                list.tight = false;
            }
            blocks.push(list);
            continue;
        }
        // A table: a row of cells, then its delimiter row.
        if line.contains('|')
            && i + 1 < lines.len()
            && let Some(aligns) = table_delimiter_row(&lines[i + 1])
            && table_cells(line).len() == aligns.len()
        {
            let row = |l: &str| {
                let mut raw = table_cells(l);
                raw.resize(aligns.len(), String::new());
                raw.iter().map(|c| parse_inlines(c)).collect::<Vec<_>>()
            };
            let mut b = Block { rows: vec![row(line)], ..Block::of(BlockKind::Table) };
            i += 2;
            while i < lines.len() && !blank(&lines[i]) && !interrupts_paragraph(&lines[i]) {
                b.rows.push(row(&lines[i]));
                i += 1;
            }
            b.aligns = aligns;
            blocks.push(b);
            continue;
        }
        // An HTML block: kept as it is, to its blank line.
        if t.starts_with('<') && interrupts_paragraph(line) {
            let mut html = Vec::new();
            while i < lines.len() && !blank(&lines[i]) {
                html.push(lines[i].clone());
                i += 1;
            }
            blocks.push(Block { literal: joined(&html), ..Block::of(BlockKind::HtmlBlock) });
            continue;
        }
        // A paragraph, to its blank line or a block that interrupts it; a setext heading's underline.
        let mut text = trimmed(line).to_string();
        i += 1;
        let mut setext = 0;
        while i < lines.len() {
            let l = &lines[i];
            let tl = trimmed(l);
            if indent_of(l) <= 3 && !tl.is_empty() && (tl.bytes().all(|c| c == b'=') || tl.bytes().all(|c| c == b'-')) {
                setext = if tl.starts_with('=') { 1 } else { 2 };
                i += 1;
                break;
            }
            if interrupts_paragraph(l) {
                break;
            }
            text.push('\n');
            text += &l[indent_of(l)..];
            i += 1;
        }
        if setext > 0 {
            blocks.push(Block { level: setext, inlines: parse_inlines(&text), ..Block::of(BlockKind::Heading) });
        } else {
            blocks.push(Block { inlines: parse_inlines(&text), ..Block::of(BlockKind::Paragraph) });
        }
    }
    blocks
}

// ---- inlines -----------------------------------------------------------------------------------------------

fn is_punct(c: u8) -> bool {
    c.is_ascii_punctuation()
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\n' | b'\t' | 0)
}

/// The entities written often, and numeric ones: the text and where it ends.
pub(crate) fn entity_at(s: &str, i: usize) -> Option<(String, usize)> {
    let semi = i + s[i..].find(';')?;
    if semi - i > 10 {
        return None;
    }
    let name = &s[i + 1..semi];
    if let Some(num) = name.strip_prefix('#') {
        let (digits, radix) = match num.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, 16),
            None => (num, 10),
        };
        if digits.is_empty() {
            return None;
        }
        let mut cp: u32 = 0;
        for c in digits.chars() {
            cp = cp.saturating_mul(radix).saturating_add(c.to_digit(radix)?);
        }
        let ch = if cp == 0 { '\u{FFFD}' } else { char::from_u32(cp).unwrap_or('\u{FFFD}') };
        return Some((ch.to_string(), semi + 1));
    }
    const NAMED: [(&str, char); 24] = [
        ("amp", '&'),
        ("lt", '<'),
        ("gt", '>'),
        ("quot", '"'),
        ("apos", '\''),
        ("nbsp", '\u{A0}'),
        ("copy", '\u{A9}'),
        ("reg", '\u{AE}'),
        ("trade", '\u{2122}'),
        ("hellip", '\u{2026}'),
        ("mdash", '\u{2014}'),
        ("ndash", '\u{2013}'),
        ("laquo", '\u{AB}'),
        ("raquo", '\u{BB}'),
        ("lsquo", '\u{2018}'),
        ("rsquo", '\u{2019}'),
        ("ldquo", '\u{201C}'),
        ("rdquo", '\u{201D}'),
        ("middot", '\u{B7}'),
        ("times", '\u{D7}'),
        ("euro", '\u{20AC}'),
        ("deg", '\u{B0}'),
        ("larr", '\u{2190}'),
        ("rarr", '\u{2192}'),
    ];
    NAMED.iter().find(|(n, _)| *n == name).map(|(_, c)| (c.to_string(), semi + 1))
}

struct Delimiter {
    /// The Text node holding the run.
    node: usize,
    c: u8,
    count: usize,
    original: usize,
    can_open: bool,
    can_close: bool,
}

struct Bracket {
    node: usize,
    image: bool,
    delimiters_before: usize,
    active: bool,
}

struct InlineParser<'a> {
    s: &'a str,
    text: String,
    nodes: Vec<Inline>,
    delimiters: Vec<Delimiter>,
    brackets: Vec<Bracket>,
}

impl<'a> InlineParser<'a> {
    fn new(s: &'a str) -> Self {
        InlineParser { s, text: String::new(), nodes: Vec::new(), delimiters: Vec::new(), brackets: Vec::new() }
    }

    fn at(&self, i: usize) -> u8 {
        self.s.as_bytes().get(i).copied().unwrap_or(0)
    }

    fn run(mut self) -> Vec<Inline> {
        let s = self.s;
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            if c == b'\\' && i + 1 < b.len() {
                if b[i + 1] == b'\n' {
                    self.flush();
                    self.nodes.push(Inline::of(InlineKind::HardBreak));
                    i += 2;
                    continue;
                }
                if is_punct(b[i + 1]) {
                    self.text.push(b[i + 1] as char);
                    i += 2;
                    continue;
                }
            }
            if c == b'\n' {
                // Two spaces before it: a hard break.
                let hard = self.text.ends_with("  ");
                let kept = self.text.trim_end_matches(' ').len();
                self.text.truncate(kept);
                self.flush();
                self.nodes.push(Inline::of(if hard { InlineKind::HardBreak } else { InlineKind::SoftBreak }));
                i += 1;
                while i < b.len() && b[i] == b' ' {
                    i += 1;
                }
                continue;
            }
            if c == b'&'
                && let Some((e, end)) = entity_at(s, i)
            {
                self.text += &e;
                i = end;
                continue;
            }
            if c == b'`' {
                let n = b[i..].iter().take_while(|&&x| x == b'`').count();
                let mut close = i + n;
                let mut found = false;
                while let Some(at) = s[close..].find('`') {
                    close += at;
                    let m = b[close..].iter().take_while(|&&x| x == b'`').count();
                    if m == n {
                        found = true;
                        break;
                    }
                    close += m;
                }
                if found {
                    let mut code = s[i + n..close].replace('\n', " ");
                    if code.len() >= 2 && code.starts_with(' ') && code.ends_with(' ') && !blank(&code) {
                        code = code[1..code.len() - 1].to_string();
                    }
                    self.flush();
                    self.nodes.push(Inline { kind: InlineKind::Code, text: code, ..Inline::default() });
                    i = close + n;
                } else {
                    self.text.extend(std::iter::repeat_n('`', n));
                    i += n;
                }
                continue;
            }
            if c == b'<'
                && let Some(at) = s[i..].find('>')
            {
                // An autolink <https://…>, <a@b.c>, or a tag kept as HTML.
                let close = i + at;
                let inner = &s[i + 1..close];
                let uri = inner.contains("://") && !inner.contains(' ');
                let mail = !uri && inner.contains('@') && !inner.contains(' ');
                if uri || mail {
                    self.flush();
                    let url = if mail { format!("mailto:{inner}") } else { inner.to_string() };
                    self.nodes.push(Inline {
                        kind: InlineKind::Link,
                        url,
                        children: vec![Inline::text(inner)],
                        ..Inline::default()
                    });
                    i = close + 1;
                    continue;
                }
                if inner.as_bytes().first().is_some_and(|f| f.is_ascii_alphabetic() || *f == b'/' || *f == b'!') {
                    self.flush();
                    self.nodes.push(Inline {
                        kind: InlineKind::Html,
                        text: s[i..=close].to_string(),
                        ..Inline::default()
                    });
                    i = close + 1;
                    continue;
                }
            }
            if c == b'!' && self.at(i + 1) == b'[' {
                self.flush();
                self.brackets.push(Bracket {
                    node: self.nodes.len(),
                    image: true,
                    delimiters_before: self.delimiters.len(),
                    active: true,
                });
                self.nodes.push(Inline::text("!["));
                i += 2;
                continue;
            }
            if c == b'[' {
                self.flush();
                self.brackets.push(Bracket {
                    node: self.nodes.len(),
                    image: false,
                    delimiters_before: self.delimiters.len(),
                    active: true,
                });
                self.nodes.push(Inline::text("["));
                i += 1;
                continue;
            }
            if c == b']' {
                self.flush();
                if self.close_bracket(&mut i) {
                    continue;
                }
                self.text.push(']');
                i += 1;
                continue;
            }
            if c == b'*' || c == b'_' || c == b'~' {
                let n = b[i..].iter().take_while(|&&x| x == c).count();
                if c == b'~' && n != 2 && n != 1 {
                    self.text.extend(std::iter::repeat_n('~', n));
                    i += n;
                    continue;
                }
                let before = if i > 0 { b[i - 1] } else { 0 };
                let after = self.at(i + n);
                let left_flanking = !is_space(after) && (!is_punct(after) || is_space(before) || is_punct(before));
                let right_flanking = !is_space(before) && (!is_punct(before) || is_space(after) || is_punct(after));
                let (mut can_open, mut can_close) = (left_flanking, right_flanking);
                if c == b'_' {
                    can_open = left_flanking && (!right_flanking || is_punct(before));
                    can_close = right_flanking && (!left_flanking || is_punct(after));
                }
                self.flush();
                self.delimiters.push(Delimiter {
                    node: self.nodes.len(),
                    c,
                    count: n,
                    original: n,
                    can_open,
                    can_close,
                });
                self.nodes.push(Inline::text((c as char).to_string().repeat(n)));
                i += n;
                continue;
            }
            // GitHub's bare links: http(s)://… and www.…
            if (c == b'h' || c == b'w')
                && (i == 0 || is_space(b[i - 1]) || matches!(b[i - 1], b'(' | b'*' | b'_'))
                && let rest = &s[i..]
                && (rest.starts_with("http://") || rest.starts_with("https://") || rest.starts_with("www."))
            {
                let rb = rest.as_bytes();
                let mut end = rb.iter().take_while(|&&x| !is_space(x) && x != b'<').count();
                while end > 0 && b"?!.,:*_~'\")".contains(&rb[end - 1]) {
                    if rb[end - 1] == b')' {
                        let opens = rb[..end].iter().filter(|&&x| x == b'(').count();
                        let closes = rb[..end].iter().filter(|&&x| x == b')').count();
                        if opens >= closes {
                            break;
                        }
                    }
                    end -= 1;
                }
                let url = &rest[..end];
                if url.contains('.') && end > 4 {
                    self.flush();
                    let href = if url.starts_with("www.") { format!("http://{url}") } else { url.to_string() };
                    self.nodes.push(Inline {
                        kind: InlineKind::Link,
                        url: href,
                        children: vec![Inline::text(url)],
                        ..Inline::default()
                    });
                    i += end;
                    continue;
                }
            }
            // (a whole character: the text's bytes are copied as they are)
            let ch = s[i..].chars().next().expect("a character");
            self.text.push(ch);
            i += ch.len_utf8();
        }
        self.flush();
        self.process_emphasis(0);
        self.nodes
    }

    fn flush(&mut self) {
        if !self.text.is_empty() {
            let text = std::mem::take(&mut self.text);
            self.nodes.push(Inline::text(text));
        }
    }

    /// `](url "title")` after an open bracket: a link (or an image) of what is between.
    fn close_bracket(&mut self, i: &mut usize) -> bool {
        let Some(open) = self.brackets.pop() else {
            return false;
        };
        if !open.active {
            return false;
        }
        let s = self.s;
        let b = s.as_bytes();
        let mut j = *i + 1;
        if self.at(j) != b'(' {
            return false;
        }
        j += 1;
        while j < b.len() && is_space(b[j]) {
            j += 1;
        }
        let mut url = String::new();
        let mut title = String::new();
        if self.at(j) == b'<' {
            let Some(at) = s[j..].find('>') else {
                return false;
            };
            url = s[j + 1..j + at].to_string();
            j += at + 1;
        } else {
            let mut depth = 0;
            let start = j;
            while j < b.len() && !is_space(b[j]) {
                if b[j] == b'\\' && j + 1 < b.len() {
                    j += 2;
                    continue;
                }
                if b[j] == b'(' {
                    depth += 1;
                }
                if b[j] == b')' {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                j += 1;
            }
            let j_end = j.min(b.len());
            let mut k = start;
            while k < j_end {
                if b[k] == b'\\' && k + 1 < j_end && is_punct(b[k + 1]) {
                    k += 1;
                }
                let ch = s[k..].chars().next().expect("a character");
                url.push(ch);
                k += ch.len_utf8();
            }
            j = j_end;
        }
        while j < b.len() && is_space(b[j]) {
            j += 1;
        }
        if j < b.len() && matches!(b[j], b'"' | b'\'' | b'(') {
            let close = if b[j] == b'(' { ')' } else { b[j] as char };
            let Some(at) = s[j + 1..].find(close) else {
                return false;
            };
            let end = j + 1 + at;
            title = s[j + 1..end].to_string();
            j = end + 1;
            while j < b.len() && is_space(b[j]) {
                j += 1;
            }
        }
        if self.at(j) != b')' {
            return false;
        }
        self.process_emphasis(open.delimiters_before);
        let children = self.nodes.split_off(open.node + 1);
        self.nodes.truncate(open.node);
        let kind = if open.image { InlineKind::Image } else { InlineKind::Link };
        self.nodes.push(Inline { kind, url, title, children, ..Inline::default() });
        if !open.image {
            // (no links in links)
            for b in &mut self.brackets {
                if !b.image {
                    b.active = false;
                }
            }
        }
        self.delimiters.truncate(open.delimiters_before);
        *i = j + 1;
        true
    }

    /// CommonMark's emphasis: closers matched to the nearest openers before them, strong where both have two,
    /// the nodes between them wrapped.
    fn process_emphasis(&mut self, from: usize) {
        let mut closer = from;
        while closer < self.delimiters.len() {
            let (cc, c_can_close, c_can_open, c_original) = {
                let c = &self.delimiters[closer];
                (c.c, c.can_close, c.can_open, c.original)
            };
            if !c_can_close || self.delimiters[closer].count == 0 {
                closer += 1;
                continue;
            }
            let mut matched = false;
            for o in (from..closer).rev() {
                let op = &self.delimiters[o];
                let c_count = self.delimiters[closer].count;
                if op.c != cc || !op.can_open || op.count == 0 {
                    continue;
                }
                if cc == b'~' && op.count != c_count {
                    continue;
                }
                if cc != b'~'
                    && (op.can_close || c_can_open)
                    && (op.original + c_original).is_multiple_of(3)
                    && !(op.original.is_multiple_of(3) && c_original.is_multiple_of(3))
                {
                    continue;
                }
                let used = if cc == b'~' {
                    c_count
                } else if op.count >= 2 && c_count >= 2 {
                    2
                } else {
                    1
                };
                let kind = if cc == b'~' {
                    InlineKind::Strikethrough
                } else if used == 2 {
                    InlineKind::Strong
                } else {
                    InlineKind::Emphasis
                };
                self.delimiters[o].count -= used;
                self.delimiters[closer].count -= used;
                let (op_node, op_count) = (self.delimiters[o].node, self.delimiters[o].count);
                let (c_node, c_count) = (self.delimiters[closer].node, self.delimiters[closer].count);
                self.nodes[op_node].text.truncate(op_count);
                self.nodes[c_node].text.truncate(c_count);
                // What is between them, wrapped.
                let children: Vec<Inline> = self.nodes.drain(op_node + 1..c_node).collect();
                let removed = children.len();
                self.nodes.insert(op_node + 1, Inline { kind, children, ..Inline::default() });
                for d in &mut self.delimiters {
                    if d.node > op_node && d.node < op_node + 1 + removed {
                        d.count = 0; // (inside: done)
                    } else if d.node >= op_node + 1 + removed {
                        d.node = d.node - removed + 1;
                    }
                }
                for d in &mut self.delimiters[o + 1..closer] {
                    d.count = 0;
                }
                matched = true;
                break;
            }
            if !matched || self.delimiters[closer].count == 0 {
                closer += 1;
            }
        }
        // Delimiters left are text; empty runs go.
        self.nodes.retain(|n| !(n.kind == InlineKind::Text && n.text.is_empty()));
        self.delimiters.truncate(from);
    }
}

/// Adjacent texts made one.
fn merge_texts(nodes: &mut Vec<Inline>) {
    let mut out: Vec<Inline> = Vec::with_capacity(nodes.len());
    for mut n in nodes.drain(..) {
        merge_texts(&mut n.children);
        if n.kind == InlineKind::Text && n.text.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(last) if n.kind == InlineKind::Text && last.kind == InlineKind::Text => last.text += &n.text,
            _ => out.push(n),
        }
    }
    *nodes = out;
}
