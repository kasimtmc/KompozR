//! A rich text's HTML, in and out: the tags and inline styles rich text editors write (Compose Rich Editor's
//! `setHtml` / `toHtml`).

use crate::model::{HeadingStyle, ListKind, RichModel, RichParagraph, RichRun, span_add};
use kompoz_graphics::{Color, TextUnit, TextUnitType};
use kompoz_text::{
    BaselineShift, FontFamily, FontStyle, FontWeight, ParagraphStyle, SpanStyle, TextAlign, TextDecoration,
};

fn trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\r', '\n'])
}

/// `&amp;`, `&#252;`, `&#x1F600;` and the named ones written often (`&nbsp;` a plain space).
pub(crate) fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        if !rest.starts_with('&') {
            let c = rest.chars().next().expect("a character");
            out.push(c);
            i += c.len_utf8();
            continue;
        }
        let decoded = rest.find(';').filter(|&semi| semi <= 10).and_then(|semi| {
            let name = &rest[1..semi];
            let cp = if let Some(num) = name.strip_prefix('#') {
                match num.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => num.parse::<u32>().ok(),
                }
            } else {
                const NAMED: [(&str, u32); 20] = [
                    ("amp", '&' as u32),
                    ("lt", '<' as u32),
                    ("gt", '>' as u32),
                    ("quot", '"' as u32),
                    ("apos", '\'' as u32),
                    ("nbsp", 0xA0),
                    ("copy", 0xA9),
                    ("reg", 0xAE),
                    ("hellip", 0x2026),
                    ("mdash", 0x2014),
                    ("ndash", 0x2013),
                    ("laquo", 0xAB),
                    ("raquo", 0xBB),
                    ("euro", 0x20AC),
                    ("lsquo", 0x2018),
                    ("rsquo", 0x2019),
                    ("ldquo", 0x201C),
                    ("rdquo", 0x201D),
                    ("bull", 0x2022),
                    ("middot", 0xB7),
                ];
                NAMED.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
            }?;
            let c = if cp == 0xA0 { ' ' } else { char::from_u32(cp)? };
            Some((c, semi + 1))
        });
        match decoded {
            Some((c, used)) => {
                out.push(c);
                i += used;
            }
            None => {
                out.push('&');
                i += 1;
            }
        }
    }
    out
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            _ => out.push(c),
        }
    }
    out
}

/// CSS colors: `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(…)`, `rgba(…)` and the named ones written often.
fn css_color(v: &str) -> Option<Color> {
    let s = trim(v).to_ascii_lowercase();
    if let Some(h) = s.strip_prefix('#') {
        let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
        if h.len() != 6 && h.len() != 8 {
            return None;
        }
        let x = u32::from_str_radix(&h, 16).ok()?;
        return Some(if h.len() == 6 {
            Color::from_argb(0xFF00_0000 | x)
        } else {
            Color::from_argb(x.rotate_right(8))
        });
    }
    if s.starts_with("rgb") {
        let (open, close) = (s.find('(')?, s.find(')')?);
        let inner = s.get(open + 1..close)?.replace([',', '/', '%'], " ");
        let mut v4 = [0.0f32, 0.0, 0.0, 1.0];
        let mut n = 0;
        for part in inner.split_whitespace() {
            if n == 4 {
                break;
            }
            let Ok(f) = part.parse::<f32>() else { break };
            v4[n] = f;
            n += 1;
        }
        if n < 3 {
            return None;
        }
        let alpha = if v4[3] > 1.0 { v4[3] / 100.0 } else { v4[3] };
        return Some(Color::new(v4[0] / 255.0, v4[1] / 255.0, v4[2] / 255.0, alpha));
    }
    const NAMED: [(&str, u32); 20] = [
        ("black", 0xFF000000),
        ("white", 0xFFFFFFFF),
        ("red", 0xFFFF0000),
        ("green", 0xFF008000),
        ("blue", 0xFF0000FF),
        ("yellow", 0xFFFFFF00),
        ("orange", 0xFFFFA500),
        ("purple", 0xFF800080),
        ("gray", 0xFF808080),
        ("grey", 0xFF808080),
        ("pink", 0xFFFFC0CB),
        ("brown", 0xFFA52A2A),
        ("cyan", 0xFF00FFFF),
        ("magenta", 0xFFFF00FF),
        ("navy", 0xFF000080),
        ("teal", 0xFF008080),
        ("lime", 0xFF00FF00),
        ("maroon", 0xFF800000),
        ("olive", 0xFF808000),
        ("silver", 0xFFC0C0C0),
    ];
    NAMED.iter().find(|(n, _)| *n == s).map(|(_, c)| Color::from_argb(*c))
}

/// A CSS length in sp: px and pt (as dp), em (of 16).
fn css_length(v: &str) -> Option<f32> {
    let s = trim(v).to_ascii_lowercase();
    let number_end = s
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || (*i == 0 && (*c == '-' || *c == '+'))))
        .map_or(s.len(), |(i, _)| i);
    let f: f32 = s[..number_end].parse().ok()?;
    match trim(&s[number_end..]) {
        "pt" => Some(f * 4.0 / 3.0),
        "em" | "rem" => Some(f * 16.0),
        _ => Some(f),
    }
}

fn hex_of(c: Color) -> String {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    if c.alpha() < 1.0 {
        format!("#{:02x}{:02x}{:02x}{:02x}", byte(c.red()), byte(c.green()), byte(c.blue()), byte(c.alpha()))
    } else {
        format!("#{:02x}{:02x}{:02x}", byte(c.red()), byte(c.green()), byte(c.blue()))
    }
}

/// A number as `%g` writes it (no trailing zeros).
fn number(v: f32) -> String {
    format!("{v}")
}

struct Tag {
    name: String,
    closing: bool,
    self_closing: bool,
    attributes: Vec<(String, String)>,
}

impl Tag {
    fn attribute(&self, key: &str) -> &str {
        self.attributes.iter().find(|(k, _)| k == key).map_or("", |(_, v)| v.as_str())
    }
}

/// A tag, from what is between its `<` and `>`.
fn parse_tag(s: &str) -> Tag {
    let b = s.as_bytes();
    let mut t = Tag { name: String::new(), closing: false, self_closing: false, attributes: Vec::new() };
    let mut i = 0;
    if b.first() == Some(&b'/') {
        t.closing = true;
        i += 1;
    }
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'-') {
        t.name.push(b[i].to_ascii_lowercase() as char);
        i += 1;
    }
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < b.len() && b[i] == b'/' {
            t.self_closing = true;
            i += 1;
            continue;
        }
        let key_start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        let key = s[key_start..i].to_ascii_lowercase();
        if key.is_empty() {
            i += 1;
            continue;
        }
        let mut value = String::new();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i] as char;
                i += 1;
                let end = s[i..].find(q).map_or(s.len(), |e| i + e);
                value = s[i..end].to_string();
                i = end + 1;
            } else {
                let start = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = s[start..i].to_string();
            }
        }
        t.attributes.push((key, decode_entities(&value)));
    }
    t
}

/// What a style attribute says of a run, and of a paragraph.
fn apply_style(css: &str, mut run: Option<&mut RichRun>, mut paragraph: Option<&mut ParagraphStyle>) {
    for decl in css.split(';') {
        let Some((key, value)) = decl.split_once(':') else { continue };
        let key = trim(key).to_ascii_lowercase();
        let value = trim(value).to_ascii_lowercase();
        if let Some(run) = run.as_deref_mut() {
            let s = &mut run.style;
            match key.as_str() {
                "color" => s.color = css_color(&value).unwrap_or(Color::Unspecified),
                "background-color" | "background" => s.background = css_color(&value).unwrap_or(Color::Unspecified),
                "font-weight" => {
                    if value == "bold" || value == "bolder" {
                        s.font_weight = Some(FontWeight::Bold);
                    } else if value == "normal" {
                        s.font_weight = Some(FontWeight::Normal);
                    } else if value.starts_with(|c: char| c.is_ascii_digit()) {
                        let digits: String = value.chars().take_while(|c| c.is_ascii_digit()).collect();
                        s.font_weight = digits.parse().ok().map(FontWeight::new);
                    }
                }
                "font-style" => {
                    s.font_style = Some(if value == "italic" || value == "oblique" {
                        FontStyle::Italic
                    } else {
                        FontStyle::Normal
                    });
                }
                "text-decoration" | "text-decoration-line" => {
                    let mut lines = Vec::new();
                    if value.contains("underline") {
                        lines.push(TextDecoration::Underline);
                    }
                    if value.contains("line-through") {
                        lines.push(TextDecoration::LineThrough);
                    }
                    if !lines.is_empty() {
                        let d = TextDecoration::combine(&lines);
                        span_add(s, &SpanStyle { text_decoration: Some(d), ..SpanStyle::Default });
                    }
                }
                "font-size" => {
                    if let Some(v) = css_length(&value) {
                        s.font_size = TextUnit::new(v, TextUnitType::Sp);
                    }
                }
                "letter-spacing" => {
                    if let Some(v) = css_length(&value) {
                        s.letter_spacing = TextUnit::new(v, TextUnitType::Sp);
                    }
                }
                "font-family" if value.contains("mono") => s.font_family = Some(FontFamily::Monospace),
                _ => {}
            }
        }
        if let Some(p) = paragraph.as_deref_mut()
            && key == "text-align"
        {
            match value.as_str() {
                "center" => p.text_align = TextAlign::Center,
                "right" => p.text_align = TextAlign::Right,
                "left" => p.text_align = TextAlign::Left,
                "justify" => p.text_align = TextAlign::Justify,
                "end" => p.text_align = TextAlign::End,
                "start" => p.text_align = TextAlign::Start,
                _ => {}
            }
        }
    }
}

fn is_block(name: &str) -> bool {
    const BLOCKS: [&str; 19] = [
        "p",
        "div",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "li",
        "blockquote",
        "pre",
        "tr",
        "section",
        "article",
        "header",
        "footer",
        "dt",
        "dd",
        "figcaption",
    ];
    BLOCKS.contains(&name)
}

fn heading_of(name: &str) -> Option<HeadingStyle> {
    let b = name.as_bytes();
    (b.len() == 2 && b[0] == b'h' && (b'1'..=b'6').contains(&b[1]))
        .then(|| HeadingStyle::of_level((b[1] - b'0') as i32))
}

#[derive(Default)]
struct HtmlReader {
    m: RichModel,
    styles: Vec<RichRun>,
    lists: Vec<ListKind>,
    align_stack: Vec<ParagraphStyle>,
    heading: HeadingStyle,
    in_item: i32,
    pre: i32,
    breaks: i32,
    used: bool,
    empty: bool,
    pending_break: bool,
    space: bool,
    opened_by_block: bool,
}

impl HtmlReader {
    fn read(mut self, html: &str) -> RichModel {
        self.empty = true;
        self.styles.push(RichRun::default());
        let mut i = 0;
        while i < html.len() {
            let rest = &html[i..];
            if rest.starts_with('<') {
                if let Some(comment) = rest.strip_prefix("<!--") {
                    i = comment.find("-->").map_or(html.len(), |e| i + 4 + e + 3);
                    continue;
                }
                let Some(end) = rest.find('>') else { break };
                let inside = &rest[1..end];
                i += end + 1;
                if inside.is_empty() || inside.starts_with('!') || inside.starts_with('?') {
                    continue;
                }
                let t = parse_tag(inside);
                if matches!(t.name.as_str(), "style" | "script" | "head" | "title") {
                    if !t.closing && !t.self_closing {
                        // (their contents aren't text)
                        let close = format!("</{}", t.name);
                        i = html[i..].to_ascii_lowercase().find(&close).map_or(html.len(), |c| i + c);
                    }
                    continue;
                }
                self.tag(&t);
                continue;
            }
            let next = rest.find('<').map_or(html.len(), |n| i + n);
            self.text(&decode_entities(&html[i..next]));
            i = next;
        }
        for _ in 1..self.breaks {
            self.open_paragraph(self.context());
        }
        self.m.normalize();
        self.m
    }

    fn open_paragraph(&mut self, p: RichParagraph) {
        if !self.used {
            // (the model's first, empty paragraph)
            self.used = true;
        } else {
            self.m.append("\n", &RichRun::default());
        }
        *self.m.paragraphs.last_mut().expect("a paragraph") = p;
        self.empty = true;
        self.opened_by_block = false;
        self.pending_break = false;
        self.space = false;
    }

    fn context(&self) -> RichParagraph {
        let mut p = RichParagraph::default();
        if let Some(list) = self.lists.last()
            && self.in_item > 0
        {
            p.list = *list;
            p.level = self.lists.len() as i32;
        }
        p.style = self.align_stack.last().cloned().unwrap_or(ParagraphStyle::Default);
        p
    }

    fn text(&mut self, raw: &str) {
        let mut s = String::new();
        if self.pre > 0 {
            s = raw.to_string();
        } else {
            // (white space collapsed, as HTML shows it)
            for c in raw.chars() {
                if matches!(c, ' ' | '\n' | '\t' | '\r') {
                    if !self.space && !(self.empty && !self.pending_break && s.is_empty()) {
                        s.push(' ');
                    }
                    self.space = true;
                } else {
                    s.push(c);
                    self.space = false;
                }
            }
            if self.empty && s.starts_with(' ') {
                s.remove(0);
            }
        }
        if s.is_empty() {
            return;
        }
        if !self.used || self.pending_break {
            self.open_paragraph(self.context());
        }
        while self.breaks > 0 {
            self.open_paragraph(self.context());
            self.breaks -= 1;
        }
        let style = self.styles.last().cloned().unwrap_or_default();
        if self.pre > 0 {
            // A <pre>'s lines: paragraphs of their own, as code.
            let mut lines = s.split('\n').peekable();
            while let Some(line) = lines.next() {
                if !line.is_empty() {
                    self.m.append(line, &style);
                }
                if lines.peek().is_some() {
                    self.open_paragraph(self.context());
                }
            }
        } else {
            self.m.append(&s, &style);
        }
        self.empty = false;
    }

    fn tag(&mut self, t: &Tag) {
        let n = t.name.as_str();
        if n == "br" {
            // (the one in an empty block, <p><br></p>, holds its line open: no line more)
            if self.used && self.empty && self.opened_by_block && !self.pending_break {
                self.opened_by_block = false;
                return;
            }
            if !self.used {
                self.open_paragraph(self.context());
            }
            // (made as text follows: one at a block's end shows no line)
            self.breaks += 1;
            return;
        }
        if n == "hr" || n == "ul" || n == "ol" || is_block(n) {
            // (the line breaks before a block: but the last)
            for _ in 1..self.breaks {
                self.open_paragraph(self.context());
            }
            self.breaks = 0;
        }
        if n == "hr" {
            self.open_paragraph(RichParagraph::default());
            self.m.append("---", &RichRun::default());
            self.pending_break = true;
            return;
        }
        if n == "ul" || n == "ol" {
            if t.closing {
                self.lists.pop();
            } else {
                self.lists.push(if n == "ol" { ListKind::Ordered } else { ListKind::Unordered });
            }
            self.pending_break = true;
            return;
        }
        if is_block(n) {
            if t.closing {
                if n == "pre" {
                    self.pre -= 1;
                }
                if n == "li" {
                    self.in_item = (self.in_item - 1).max(0);
                }
                if n != "li" {
                    self.align_stack.pop();
                }
                if heading_of(n).is_some() {
                    self.heading = HeadingStyle::Normal;
                }
                self.pending_break = true;
                return;
            }
            let mut style = self.align_stack.last().cloned().unwrap_or(ParagraphStyle::Default);
            apply_style(t.attribute("style"), None, Some(&mut style));
            if t.attribute("align") == "center" {
                style.text_align = TextAlign::Center;
            }
            if n != "li" {
                self.align_stack.push(style.clone());
            }
            if n == "li" {
                self.in_item += 1;
            }
            if n == "pre" {
                self.pre += 1;
            }
            let mut p = self.context();
            p.style = style;
            if let Some(h) = heading_of(n) {
                self.heading = h;
            }
            p.heading = self.heading;
            self.open_paragraph(p);
            self.opened_by_block = true;
            return;
        }
        if n == "td" || n == "th" {
            if !t.closing && !self.empty {
                self.m.append(" | ", &RichRun::default());
            }
            return;
        }
        // Inline: a style of what is inside.
        const INLINE: [&str; 23] = [
            "b", "strong", "i", "em", "cite", "dfn", "u", "ins", "s", "strike", "del", "code", "kbd", "samp", "tt",
            "a", "span", "font", "mark", "sup", "sub", "small", "big",
        ];
        if !INLINE.contains(&n) {
            return;
        }
        if t.closing {
            if self.styles.len() > 1 {
                self.styles.pop();
            }
            return;
        }
        if t.self_closing {
            return;
        }
        let mut r = self.styles.last().cloned().unwrap_or_default();
        match n {
            "b" | "strong" => r.style.font_weight = Some(FontWeight::Bold),
            "i" | "em" | "cite" | "dfn" => r.style.font_style = Some(FontStyle::Italic),
            "u" | "ins" => span_add(
                &mut r.style,
                &SpanStyle { text_decoration: Some(TextDecoration::Underline), ..SpanStyle::Default },
            ),
            "s" | "strike" | "del" => span_add(
                &mut r.style,
                &SpanStyle { text_decoration: Some(TextDecoration::LineThrough), ..SpanStyle::Default },
            ),
            "code" | "kbd" | "samp" | "tt" => r.code = true,
            "a" => r.link = t.attribute("href").to_string(),
            "mark" => r.style.background = Color::from_argb(0xFFFF_EB3B),
            "sup" => r.style.baseline_shift = Some(BaselineShift::Superscript),
            "sub" => r.style.baseline_shift = Some(BaselineShift::Subscript),
            "small" => r.style.font_size = TextUnit::new(0.8, TextUnitType::Em),
            "big" => r.style.font_size = TextUnit::new(1.25, TextUnitType::Em),
            "font" => {
                if let Some(c) = css_color(t.attribute("color")) {
                    r.style.color = c;
                }
            }
            _ => {}
        }
        apply_style(t.attribute("style"), Some(&mut r), None);
        self.styles.push(r);
    }
}

/// A model of `html`'s text, styles, links, headings, lists and alignments.
pub(crate) fn model_of_html(html: &str) -> RichModel {
    HtmlReader::default().read(html)
}

/// A run's text with its tags around it.
fn run_html(r: &RichRun, text: &str) -> String {
    let mut body = escape(text);
    let s = &r.style;
    let mut css = String::new();
    if s.color.is_specified() {
        css += &format!("color: {}; ", hex_of(s.color));
    }
    if s.background.is_specified() {
        css += &format!("background-color: {}; ", hex_of(s.background));
    }
    if s.font_size.is_sp() {
        css += &format!("font-size: {}px; ", number(s.font_size.value()));
    }
    if s.font_size.is_em() {
        css += &format!("font-size: {}em; ", number(s.font_size.value()));
    }
    if s.letter_spacing.is_specified() {
        css += &format!("letter-spacing: {}px; ", number(s.letter_spacing.value()));
    }
    if let Some(w) = s.font_weight
        && w.weight != 400
        && w.weight != 700
    {
        css += &format!("font-weight: {}; ", w.weight);
    }
    if s.font_family == Some(FontFamily::Monospace) {
        css += "font-family: monospace; ";
    }
    if !css.is_empty() {
        let decls = trim(&css);
        let decls = decls.strip_suffix(';').unwrap_or(decls);
        body = format!("<span style=\"{decls}\">{body}</span>");
    }
    let d = s.text_decoration.unwrap_or(TextDecoration::None);
    if s.baseline_shift == Some(BaselineShift::Superscript) {
        body = format!("<sup>{body}</sup>");
    }
    if s.baseline_shift == Some(BaselineShift::Subscript) {
        body = format!("<sub>{body}</sub>");
    }
    if r.code {
        body = format!("<code>{body}</code>");
    }
    if d.contains(TextDecoration::LineThrough) {
        body = format!("<s>{body}</s>");
    }
    if d.contains(TextDecoration::Underline) {
        body = format!("<u>{body}</u>");
    }
    if s.font_style == Some(FontStyle::Italic) {
        body = format!("<i>{body}</i>");
    }
    if s.font_weight.is_some_and(|w| w.weight == 700) {
        body = format!("<b>{body}</b>");
    }
    if !r.link.is_empty() {
        body = format!("<a href=\"{}\">{body}</a>", escape(&r.link));
    }
    body
}

fn paragraph_style_css(p: &ParagraphStyle) -> &'static str {
    match p.text_align {
        TextAlign::Center => " style=\"text-align: center\"",
        TextAlign::Right => " style=\"text-align: right\"",
        TextAlign::Left => " style=\"text-align: left\"",
        TextAlign::Justify => " style=\"text-align: justify\"",
        TextAlign::End => " style=\"text-align: end\"",
        _ => "",
    }
}

/// The model's HTML: paragraphs, headings, lists (nested), runs as tags and inline styles.
pub(crate) fn html_of_model(m: &RichModel) -> String {
    let mut out = String::new();
    let starts = m.paragraph_starts();
    // (the lists open, outermost first)
    let mut open: Vec<ListKind> = Vec::new();
    let close_to = |out: &mut String, open: &mut Vec<ListKind>, depth: usize| {
        while open.len() > depth {
            *out += if open.pop() == Some(ListKind::Ordered) { "</ol>" } else { "</ul>" };
        }
    };
    for i in 0..m.paragraphs.len().min(starts.len()) {
        let p = &m.paragraphs[i];
        let start = starts[i];
        let end = if i + 1 < starts.len() { starts[i + 1] - 1 } else { m.text.len() };
        let mut body = String::new();
        for r in &m.runs {
            let (s, e) = (r.start.max(start), r.end.min(end));
            if s < e {
                body += &run_html(r, &m.text[s..e]);
            }
        }
        let css = paragraph_style_css(&p.style);
        if p.list != ListKind::None {
            let level = p.level.clamp(1, 8) as usize;
            if open.len() >= level && open[level - 1] != p.list {
                close_to(&mut out, &mut open, level - 1);
            }
            close_to(&mut out, &mut open, level);
            while open.len() < level {
                out += if p.list == ListKind::Ordered { "<ol>" } else { "<ul>" };
                open.push(p.list);
            }
            out += &format!("<li{css}>{body}</li>");
            continue;
        }
        close_to(&mut out, &mut open, 0);
        if p.heading != HeadingStyle::Normal {
            let h = format!("h{}", p.heading.level());
            out += &format!("<{h}{css}>{body}</{h}>");
        } else {
            out += &format!("<p{css}>{}</p>", if body.is_empty() { "<br>" } else { &body });
        }
    }
    close_to(&mut out, &mut open, 0);
    out
}
