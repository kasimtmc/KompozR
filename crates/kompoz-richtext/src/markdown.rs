//! A rich text's Markdown, in (through kompoz-markdown's parser) and out (Compose Rich Editor's `setMarkdown` /
//! `toMarkdown`); an AnnotatedString in.

use crate::html::model_of_html;
use crate::model::{HeadingStyle, ListKind, RichModel, RichParagraph, RichRun, paragraph_add, span_add};
use kompoz_graphics::Color;
use kompoz_markdown::parser::{self, Block, BlockKind, Inline, InlineKind};
use kompoz_text::{AnnotatedString, BaselineShift, FontStyle, FontWeight, SpanStyle, TextDecoration};

/// Paragraphs appended one by one, each with its own attributes.
#[derive(Default)]
struct ModelBuilder {
    m: RichModel,
    started: bool,
}

impl ModelBuilder {
    fn paragraph(&mut self, p: RichParagraph) {
        if self.started {
            self.m.append("\n", &RichRun::default());
        }
        self.started = true;
        *self.m.paragraphs.last_mut().expect("a paragraph") = p;
    }

    fn text(&mut self, s: &str, style: &RichRun) {
        if !self.started {
            self.paragraph(RichParagraph::default());
        }
        self.m.append(s, style);
    }
}

fn decorated(d: TextDecoration) -> SpanStyle {
    SpanStyle { text_decoration: Some(d), ..SpanStyle::Default }
}

/// Inline HTML Markdown carries (`<u>`, `<b>`, `<br>`…): what it opens and closes.
fn html_tag(tag: &str, stack: &mut Vec<RichRun>, b: &mut ModelBuilder) {
    let closing = tag.as_bytes().get(1) == Some(&b'/');
    let from = if closing { 2 } else { 1 };
    let name: String = tag
        .get(from..)
        .unwrap_or("")
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if name == "br" {
        let top = stack.last().cloned().unwrap_or_default();
        b.text("\n", &top);
        return;
    }
    const KNOWN: [&str; 13] =
        ["u", "ins", "b", "strong", "i", "em", "s", "del", "strike", "code", "mark", "sup", "sub"];
    if !KNOWN.contains(&name.as_str()) {
        return;
    }
    if closing {
        if stack.len() > 1 {
            stack.pop();
        }
        return;
    }
    let mut r = stack.last().cloned().unwrap_or_default();
    match name.as_str() {
        "u" | "ins" => span_add(&mut r.style, &decorated(TextDecoration::Underline)),
        "b" | "strong" => r.style.font_weight = Some(FontWeight::Bold),
        "i" | "em" => r.style.font_style = Some(FontStyle::Italic),
        "s" | "del" | "strike" => span_add(&mut r.style, &decorated(TextDecoration::LineThrough)),
        "code" => r.code = true,
        "mark" => r.style.background = Color::from_argb(0xFFFF_EB3B),
        "sup" => r.style.baseline_shift = Some(BaselineShift::Superscript),
        "sub" => r.style.baseline_shift = Some(BaselineShift::Subscript),
        _ => {}
    }
    stack.push(r);
}

fn inlines(nodes: &[Inline], stack: &mut Vec<RichRun>, b: &mut ModelBuilder) {
    for n in nodes {
        let mut r = stack.last().cloned().unwrap_or_default();
        match n.kind {
            InlineKind::Text => b.text(&n.text, &r),
            InlineKind::SoftBreak => b.text(" ", &r),
            InlineKind::HardBreak => b.text("\n", &r),
            InlineKind::Code => {
                r.code = true;
                b.text(&n.text, &r);
            }
            InlineKind::Html => html_tag(&n.text, stack, b),
            InlineKind::Image => {
                // (its alt text, as a link to it)
                r.link = n.url.clone();
                let alt = parser::plain_text(&n.children);
                b.text(if alt.is_empty() { &n.url } else { &alt }, &r);
            }
            InlineKind::Emphasis | InlineKind::Strong | InlineKind::Strikethrough | InlineKind::Link => {
                match n.kind {
                    InlineKind::Emphasis => r.style.font_style = Some(FontStyle::Italic),
                    InlineKind::Strong => r.style.font_weight = Some(FontWeight::Bold),
                    InlineKind::Strikethrough => span_add(&mut r.style, &decorated(TextDecoration::LineThrough)),
                    _ => r.link = n.url.clone(),
                }
                stack.push(r);
                let depth = stack.len();
                inlines(&n.children, stack, b);
                stack.truncate(depth - 1);
            }
        }
    }
}

fn list_paragraph(ordered: bool, level: i32) -> RichParagraph {
    RichParagraph {
        list: if ordered { ListKind::Ordered } else { ListKind::Unordered },
        level,
        ..RichParagraph::default()
    }
}

fn blocks(list: &[Block], b: &mut ModelBuilder, list_level: i32) {
    for block in list {
        let mut stack = vec![RichRun::default()];
        match block.kind {
            BlockKind::Paragraph => {
                b.paragraph(RichParagraph::default());
                inlines(&block.inlines, &mut stack, b);
            }
            BlockKind::Heading => {
                b.paragraph(RichParagraph {
                    heading: HeadingStyle::of_level(block.level.clamp(1, 6)),
                    ..RichParagraph::default()
                });
                inlines(&block.inlines, &mut stack, b);
            }
            BlockKind::List => {
                for item in &block.children {
                    let mut first = true;
                    for child in &item.children {
                        if child.kind == BlockKind::List {
                            blocks(std::slice::from_ref(child), b, list_level + 1);
                            continue;
                        }
                        if first && matches!(child.kind, BlockKind::Paragraph | BlockKind::Heading) {
                            b.paragraph(list_paragraph(block.ordered, list_level + 1));
                            if let Some(checked) = item.checked {
                                b.text(if checked { "[x] " } else { "[ ] " }, &RichRun::default());
                            }
                            inlines(&child.inlines, &mut stack, b);
                        } else {
                            blocks(std::slice::from_ref(child), b, list_level);
                        }
                        first = false;
                    }
                    if first {
                        b.paragraph(list_paragraph(block.ordered, list_level + 1));
                    }
                }
            }
            BlockKind::BlockQuote | BlockKind::ListItem => blocks(&block.children, b, list_level),
            BlockKind::CodeBlock => {
                for line in block.literal.split('\n') {
                    b.paragraph(RichParagraph::default());
                    if !line.is_empty() {
                        b.text(line, &RichRun { code: true, ..RichRun::default() });
                    }
                }
            }
            BlockKind::ThematicBreak => {
                b.paragraph(RichParagraph::default());
                b.text("---", &RichRun::default());
            }
            BlockKind::Table => {
                for row in &block.rows {
                    b.paragraph(RichParagraph::default());
                    for (c, cell) in row.iter().enumerate() {
                        if c > 0 {
                            b.text(" | ", &RichRun::default());
                        }
                        inlines(cell, &mut stack, b);
                    }
                }
            }
            BlockKind::HtmlBlock => {
                let html = model_of_html(&block.literal);
                if html.text.is_empty() && html.paragraphs.len() <= 1 {
                    continue;
                }
                b.paragraph(RichParagraph::default());
                let at = b.m.text.len();
                b.m.insert_model(at, &html);
            }
        }
    }
}

/// What Markdown can say of a run: links, bold, italic, struck, underlined (as HTML), code.
#[derive(Clone, PartialEq)]
struct MdStyle {
    link: String,
    bold: bool,
    italic: bool,
    strike: bool,
    underline: bool,
    code: bool,
}

fn md_style_of(r: &RichRun) -> MdStyle {
    let d = r.style.text_decoration.unwrap_or(TextDecoration::None);
    MdStyle {
        link: r.link.clone(),
        bold: r.style.font_weight.is_some_and(|w| w.weight >= 600),
        italic: r.style.font_style == Some(FontStyle::Italic),
        strike: d.contains(TextDecoration::LineThrough),
        underline: d.contains(TextDecoration::Underline),
        code: r.code,
    }
}

fn escaped(s: &str, line_start: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, c) in s.chars().enumerate() {
        if "\\`*_[]<>~".contains(c) || (line_start && i == 0 && matches!(c, '#' | '-' | '+' | '>')) {
            out.push('\\');
        }
        out.push(c);
    }
    // (a paragraph starting "1. " would be a list)
    if line_start {
        let d = out.bytes().take_while(|c| c.is_ascii_digit()).count();
        if d > 0 && matches!(out.as_bytes().get(d), Some(b'.' | b')')) {
            out.insert(d, '\\');
        }
    }
    out
}

fn code_span(s: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in s.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest + 1);
    let pad = s.starts_with('`') || s.ends_with('`') || s.starts_with(' ');
    let p = if pad { " " } else { "" };
    format!("{fence}{p}{s}{p}{fence}")
}

fn paragraph_markdown(m: &RichModel, start: usize, end: usize) -> String {
    // Runs as Markdown sees them, adjacent equal ones made one.
    let mut pieces: Vec<(MdStyle, String)> = Vec::new();
    for r in &m.runs {
        let (s, e) = (r.start.max(start), r.end.min(end));
        if s >= e {
            continue;
        }
        let st = md_style_of(r);
        let text = &m.text[s..e];
        match pieces.last_mut() {
            Some((last, t)) if *last == st => *t += text,
            _ => pieces.push((st, text.to_string())),
        }
    }
    let mut out = String::new();
    let word = |c: char| c.is_alphanumeric() || !c.is_ascii();
    let punct = |c: char| c.is_ascii_punctuation();
    for (k, (st, raw)) in pieces.iter().enumerate() {
        // Spaces stay outside the markers (** a ** isn't bold).
        let Some(a) = raw.find(|c| c != ' ') else {
            out += raw;
            continue;
        };
        let z = raw.rfind(|c| c != ' ').expect("a character not a space");
        let z = z + raw[z..].chars().next().expect("a character").len_utf8();
        let (lead, core, trail) = (&raw[..a], &raw[a..z], &raw[z..]);
        let mut body = if st.code { code_span(core) } else { escaped(core, out.is_empty() && lead.is_empty()) };
        // Inside a word, next to punctuation, ** and * don't open or close (CommonMark's flanking rule): the HTML
        // tags instead, which Markdown takes in.
        let before = if lead.is_empty() { out.chars().last().unwrap_or(' ') } else { ' ' };
        let after =
            if !trail.is_empty() { ' ' } else { pieces.get(k + 1).and_then(|(_, t)| t.chars().next()).unwrap_or(' ') };
        let core_first = core.chars().next().expect("a character");
        let core_last = core.chars().last().expect("a character");
        let html = (word(before) && punct(core_first)) || (word(after) && punct(core_last));
        if st.strike {
            body = if html { format!("<s>{body}</s>") } else { format!("~~{body}~~") };
        }
        if st.italic {
            body = if html { format!("<em>{body}</em>") } else { format!("*{body}*") };
        }
        if st.bold {
            body = if html { format!("<strong>{body}</strong>") } else { format!("**{body}**") };
        }
        if st.underline {
            body = format!("<u>{body}</u>");
        }
        if !st.link.is_empty() {
            body = format!("[{body}]({})", st.link);
        }
        out += lead;
        out += &body;
        out += trail;
    }
    out
}

/// A model of `markdown`'s blocks: paragraphs, headings, lists (nested), code as code spans, quotes' and tables'
/// text, inline HTML's styles.
pub(crate) fn model_of_markdown(markdown: &str) -> RichModel {
    let mut b = ModelBuilder::default();
    blocks(&parser::parse(markdown), &mut b, 0);
    b.m.normalize();
    b.m
}

/// The model's Markdown: headings, lists (nested four spaces a level), emphasis, links, code; what Markdown can't
/// say (underline, emphasis inside a word next to punctuation, an empty paragraph) in HTML it takes in.
pub(crate) fn markdown_of_model(m: &RichModel) -> String {
    let mut out = String::new();
    let starts = m.paragraph_starts();
    let mut counters = [0i32; 9];
    let mut previous_list = false;
    // (the outermost list the items are in)
    let mut top_kind = ListKind::None;
    for i in 0..m.paragraphs.len().min(starts.len()) {
        let p = &m.paragraphs[i];
        let start = starts[i];
        let end = if i + 1 < starts.len() { starts[i + 1] - 1 } else { m.text.len() };
        let list = p.list != ListKind::None;
        // (items of one list a line apart; a list after another kind, or after text, a blank line apart)
        if i > 0 {
            out += if list && previous_list && (p.level > 1 || top_kind == p.list) { "\n" } else { "\n\n" };
        }
        if list && p.level <= 1 {
            top_kind = p.list;
        }
        let body = paragraph_markdown(m, start, end);
        if list {
            let level = p.level.clamp(1, 8) as usize;
            for c in counters.iter_mut().skip(level + 1) {
                *c = 0;
            }
            out += &" ".repeat(4 * (level - 1));
            if p.list == ListKind::Ordered {
                counters[level] += 1;
                out += &format!("{}. ", counters[level]);
            } else {
                counters[level] = 0;
                out += "- ";
            }
            out += &body;
        } else {
            counters = [0; 9];
            if p.heading != HeadingStyle::Normal {
                out += &format!("{} {body}", "#".repeat(p.heading.level() as usize));
            } else if body.is_empty() {
                out += "<br>";
            } else {
                out += &body;
            }
        }
        previous_list = list;
    }
    out
}

/// A model of `text`: its span styles, links (URLs) and paragraph styles.
pub(crate) fn model_of_annotated_string(text: &AnnotatedString) -> RichModel {
    let mut m = RichModel::plain(text.text());
    for span in text.span_styles() {
        m.style_range(span.start, span.end, |r| span_add(&mut r.style, &span.item));
    }
    for link in text.get_link_annotations(0, text.len()) {
        if let Some(url) = link.item.as_url().filter(|u| !u.is_empty()) {
            let url = url.to_string();
            m.style_range(link.start, link.end, |r| r.link = url.clone());
        }
    }
    for ps in text.paragraph_styles() {
        let first = m.paragraph_at(ps.start);
        let last = m.paragraph_at(ps.start.max(ps.end.saturating_sub(1)));
        for i in first..=last.min(m.paragraphs.len() - 1) {
            paragraph_add(&mut m.paragraphs[i].style, &ps.item);
        }
    }
    m
}
