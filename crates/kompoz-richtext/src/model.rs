//! A rich text's model: its text, the runs of character styles over it and its paragraphs (each a line of the
//! text), and how it is shown — the list markers before items, headings' sizes, the styles of links and code
//! spans. Offsets are bytes of the text (UTF-8), as the rest of KompozR's text.

use kompoz_graphics::{Color, TextUnit, TextUnitType};
use kompoz_material3::Typography;
use kompoz_text::{
    AnnotatedString, AnnotatedStringBuilder, FontFamily, FontWeight, LineBreak, LinkAnnotation, ParagraphStyle,
    SpanStyle, TextAlign, TextDecoration, TextDirection, TextIndent, TextLinkStyles, TextStyle,
};

/// A paragraph's heading level (Compose Rich Editor's heading styles; `Normal`: a paragraph of body text), in the
/// theme's typography.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HeadingStyle {
    #[default]
    Normal,
    H1,
    H2,
    H3,
    H4,
    H5,
    H6,
}

impl HeadingStyle {
    /// The heading of level 1 to 6 (anything else: `Normal`).
    pub fn of_level(level: i32) -> HeadingStyle {
        match level {
            1 => HeadingStyle::H1,
            2 => HeadingStyle::H2,
            3 => HeadingStyle::H3,
            4 => HeadingStyle::H4,
            5 => HeadingStyle::H5,
            6 => HeadingStyle::H6,
            _ => HeadingStyle::Normal,
        }
    }

    /// Its level, 1 to 6 (`Normal`: 0).
    pub fn level(self) -> i32 {
        self as i32
    }
}

/// A stretch of the text with one style: its characters' SpanStyle, a link's URL, a code span.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RichRun {
    pub start: usize,
    pub end: usize,
    pub style: SpanStyle,
    pub link: String,
    pub code: bool,
}

impl Default for RichRun {
    fn default() -> Self {
        RichRun { start: 0, end: 0, style: SpanStyle::Default, link: String::new(), code: false }
    }
}

impl RichRun {
    pub fn over(start: usize, end: usize) -> RichRun {
        RichRun { start, end, ..RichRun::default() }
    }

    fn same_style(&self, o: &RichRun) -> bool {
        self.style == o.style && self.link == o.link && self.code == o.code
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ListKind {
    #[default]
    None,
    Ordered,
    Unordered,
}

/// A paragraph (a line of the text): its style, heading, and the list it is an item of (level 1 the outermost).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RichParagraph {
    pub style: ParagraphStyle,
    pub list: ListKind,
    pub level: i32,
    pub heading: HeadingStyle,
}

impl Default for RichParagraph {
    fn default() -> Self {
        RichParagraph { style: ParagraphStyle::Default, list: ListKind::None, level: 1, heading: HeadingStyle::Normal }
    }
}

// ---- styles' fields, one by one ------------------------------------------------------------------------------

/// A style's field that may be given or not (an `Option`, an unspecified color or unit, an unspecified enum).
trait Slot: Clone + PartialEq {
    fn is_set(&self) -> bool;
    fn unset() -> Self;
}

impl<T: Clone + PartialEq> Slot for Option<T> {
    fn is_set(&self) -> bool {
        self.is_some()
    }
    fn unset() -> Self {
        None
    }
}

impl Slot for Color {
    fn is_set(&self) -> bool {
        self.is_specified()
    }
    fn unset() -> Self {
        Color::Unspecified
    }
}

impl Slot for TextUnit {
    fn is_set(&self) -> bool {
        self.is_specified()
    }
    fn unset() -> Self {
        TextUnit::Unspecified
    }
}

impl Slot for TextAlign {
    fn is_set(&self) -> bool {
        *self != TextAlign::Unspecified
    }
    fn unset() -> Self {
        TextAlign::Unspecified
    }
}

impl Slot for TextDirection {
    fn is_set(&self) -> bool {
        *self != TextDirection::Unspecified
    }
    fn unset() -> Self {
        TextDirection::Unspecified
    }
}

impl Slot for LineBreak {
    fn is_set(&self) -> bool {
        self.is_specified()
    }
    fn unset() -> Self {
        LineBreak::Unspecified
    }
}

/// Calls `$f!(field)` for each field of a SpanStyle but its decoration (combined lines: handled on their own).
macro_rules! each_span_field {
    ($f:ident) => {
        $f!(font_size);
        $f!(font_weight);
        $f!(font_style);
        $f!(font_family);
        $f!(color);
        $f!(background);
        $f!(letter_spacing);
        $f!(font_feature_settings);
        $f!(brush);
        $f!(shadow);
        $f!(baseline_shift);
        $f!(draw_style);
        $f!(text_geometric_transform);
    };
}

macro_rules! each_paragraph_field {
    ($f:ident) => {
        $f!(text_align);
        $f!(text_direction);
        $f!(line_height);
        $f!(line_height_style);
        $f!(text_indent);
        $f!(line_break);
    };
}

fn decoration(d: Option<TextDecoration>) -> TextDecoration {
    d.unwrap_or(TextDecoration::None)
}

fn some_decoration(d: TextDecoration) -> Option<TextDecoration> {
    if d == TextDecoration::None { None } else { Some(d) }
}

/// `a` and `b`'s lines, `keep` deciding each one.
fn lines_where(keep: impl Fn(TextDecoration) -> bool) -> TextDecoration {
    let kept: Vec<TextDecoration> =
        [TextDecoration::Underline, TextDecoration::LineThrough].into_iter().filter(|l| keep(*l)).collect();
    TextDecoration::combine(&kept)
}

/// Whether `on` has every field `style` sets (its decoration's lines among them).
pub(crate) fn span_has(on: &SpanStyle, style: &SpanStyle) -> bool {
    let mut all = true;
    macro_rules! check {
        ($f:ident) => {
            if Slot::is_set(&style.$f) && on.$f != style.$f {
                all = false;
            }
        };
    }
    each_span_field!(check);
    let d = decoration(style.text_decoration);
    if d != TextDecoration::None && !decoration(on.text_decoration).contains(d) {
        all = false;
    }
    all
}

/// `style`'s fields set on `on` (its decoration's lines added).
pub(crate) fn span_add(on: &mut SpanStyle, style: &SpanStyle) {
    macro_rules! add {
        ($f:ident) => {
            if Slot::is_set(&style.$f) {
                on.$f = style.$f.clone();
            }
        };
    }
    each_span_field!(add);
    if style.text_decoration.is_some() {
        let both = TextDecoration::combine(&[decoration(on.text_decoration), decoration(style.text_decoration)]);
        on.text_decoration = some_decoration(both);
    }
}

/// `style`'s fields taken out of `on` where it has them (its decoration's lines taken away).
pub(crate) fn span_remove(on: &mut SpanStyle, style: &SpanStyle) {
    macro_rules! remove {
        ($f:ident) => {
            if Slot::is_set(&style.$f) && on.$f == style.$f {
                on.$f = Slot::unset();
            }
        };
    }
    each_span_field!(remove);
    if let (Some(have), Some(take)) = (on.text_decoration, style.text_decoration) {
        on.text_decoration = some_decoration(lines_where(|l| have.contains(l) && !take.contains(l)));
    }
}

/// What `a` and `b` have in common.
pub(crate) fn span_common(a: &SpanStyle, b: &SpanStyle) -> SpanStyle {
    let mut out = SpanStyle::Default;
    macro_rules! common {
        ($f:ident) => {
            if a.$f == b.$f {
                out.$f = a.$f.clone();
            }
        };
    }
    each_span_field!(common);
    let (da, db) = (decoration(a.text_decoration), decoration(b.text_decoration));
    out.text_decoration = some_decoration(lines_where(|l| da.contains(l) && db.contains(l)));
    out
}

pub(crate) fn paragraph_has(on: &ParagraphStyle, style: &ParagraphStyle) -> bool {
    let mut all = true;
    macro_rules! check {
        ($f:ident) => {
            if Slot::is_set(&style.$f) && on.$f != style.$f {
                all = false;
            }
        };
    }
    each_paragraph_field!(check);
    all
}

pub(crate) fn paragraph_add(on: &mut ParagraphStyle, style: &ParagraphStyle) {
    macro_rules! add {
        ($f:ident) => {
            if Slot::is_set(&style.$f) {
                on.$f = style.$f.clone();
            }
        };
    }
    each_paragraph_field!(add);
}

pub(crate) fn paragraph_remove(on: &mut ParagraphStyle, style: &ParagraphStyle) {
    macro_rules! remove {
        ($f:ident) => {
            if Slot::is_set(&style.$f) && on.$f == style.$f {
                on.$f = Slot::unset();
            }
        };
    }
    each_paragraph_field!(remove);
}

pub(crate) fn paragraph_common(a: &ParagraphStyle, b: &ParagraphStyle) -> ParagraphStyle {
    let mut out = ParagraphStyle::Default;
    macro_rules! common {
        ($f:ident) => {
            if a.$f == b.$f {
                out.$f = a.$f.clone();
            }
        };
    }
    each_paragraph_field!(common);
    out
}

// ---- the model -----------------------------------------------------------------------------------------------

/// The runs cover the text end to end (merged where their styles are the same); a paragraph for each line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RichModel {
    pub text: String,
    pub runs: Vec<RichRun>,
    pub paragraphs: Vec<RichParagraph>,
}

impl Default for RichModel {
    fn default() -> Self {
        RichModel { text: String::new(), runs: Vec::new(), paragraphs: vec![RichParagraph::default()] }
    }
}

impl RichModel {
    /// `text`, plain: one run, its paragraphs plain.
    pub fn plain(text: &str) -> RichModel {
        let mut m = RichModel { text: text.to_string(), ..RichModel::default() };
        if !text.is_empty() {
            m.runs.push(RichRun::over(0, text.len()));
        }
        m.normalize();
        m
    }

    /// `offset` within the text, at the start of the character it falls in (an offset given in code may fall
    /// inside one: a byte of a UTF-8 sequence).
    pub fn boundary(&self, offset: usize) -> usize {
        let mut o = offset.min(self.text.len());
        while !self.text.is_char_boundary(o) {
            o -= 1;
        }
        o
    }

    pub fn paragraph_starts(&self) -> Vec<usize> {
        let mut starts = vec![0];
        starts.extend(self.text.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i + 1));
        starts
    }

    pub fn paragraph_at(&self, offset: usize) -> usize {
        self.text.as_bytes()[..offset.min(self.text.len())].iter().filter(|b| **b == b'\n').count()
    }

    /// The paragraph's range, without its line break.
    pub fn paragraph_range(&self, index: usize) -> (usize, usize) {
        let starts = self.paragraph_starts();
        let start = starts[index.min(starts.len() - 1)];
        let end = self.text[start..].find('\n').map_or(self.text.len(), |e| start + e);
        (start, end)
    }

    pub fn run_at(&self, offset: usize) -> Option<&RichRun> {
        self.runs.iter().find(|r| offset >= r.start && offset < r.end)
    }

    fn split_at(&mut self, at: usize) {
        if let Some(i) = self.runs.iter().position(|r| at > r.start && at < r.end) {
            let mut tail = self.runs[i].clone();
            tail.start = at;
            self.runs[i].end = at;
            self.runs.insert(i + 1, tail);
        }
    }

    pub fn normalize(&mut self) {
        let mut out: Vec<RichRun> = Vec::with_capacity(self.runs.len());
        for r in self.runs.drain(..) {
            if r.end <= r.start {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.end == r.start && last.same_style(&r) => last.end = r.end,
                _ => out.push(r),
            }
        }
        self.runs = out;
        // (the paragraphs: one per line of the text)
        let count = self.text.bytes().filter(|b| *b == b'\n').count() + 1;
        self.paragraphs.resize(count, RichParagraph::default());
    }

    /// What text typed at `at` takes: the style of the character before it in its paragraph (or after it, at a
    /// paragraph's start); a link or code span only inside one, not at its ends.
    pub fn insertion_style(&self, at: usize) -> RichRun {
        let line_char = |o: Option<usize>| o.filter(|&o| o < self.text.len() && self.text.as_bytes()[o] != b'\n');
        let before = line_char(at.checked_sub(1)).and_then(|o| self.run_at(o));
        let after = line_char(Some(at)).and_then(|o| self.run_at(o));
        let base = before.or(after).or_else(|| at.checked_sub(1).and_then(|o| self.run_at(o)));
        let mut style = base.cloned().unwrap_or_default();
        match (before, after) {
            (Some(b), Some(a)) => {
                if b.link != a.link {
                    style.link.clear();
                }
                if !b.code || !a.code {
                    style.code = false;
                }
            }
            _ => {
                style.link.clear();
                style.code = false;
            }
        }
        style
    }

    pub fn insert(&mut self, at: usize, s: &str, style: &RichRun) {
        let at = self.boundary(at);
        if s.is_empty() {
            return;
        }
        // The paragraphs: each new line splits the one it is typed in; the new ones go on as it was (a list's
        // item), but after a heading's end, a paragraph of body text.
        let index = self.paragraph_at(at);
        let (ps, pe) = self.paragraph_range(index);
        let lines = s.bytes().filter(|b| *b == b'\n').count();
        if lines > 0 {
            let mut next = self.paragraphs[index].clone();
            if at == pe && next.heading != HeadingStyle::Normal {
                next.heading = HeadingStyle::Normal;
            }
            for _ in 0..lines {
                self.paragraphs.insert(index + 1, next.clone());
            }
            if at == ps && pe > ps {
                // (a new line before a paragraph's text: the empty one before it is plain)
                let style = self.paragraphs[index + 1].style.clone();
                self.paragraphs[index] = RichParagraph { style, ..RichParagraph::default() };
            }
        }
        self.text.insert_str(at, s);
        let n = s.len();
        self.split_at(at);
        for r in &mut self.runs {
            if r.start >= at {
                r.start += n;
                r.end += n;
            }
        }
        let mut added = style.clone();
        added.start = at;
        added.end = at + n;
        let where_ = self.runs.iter().position(|r| r.start >= at + n).unwrap_or(self.runs.len());
        self.runs.insert(where_, added);
        self.normalize();
    }

    pub fn erase(&mut self, from: usize, to: usize) {
        let from = self.boundary(from);
        let to = self.boundary(to).max(from);
        if from == to {
            return;
        }
        let first = self.paragraph_at(from);
        let lines = self.text.as_bytes()[from..to].iter().filter(|b| **b == b'\n').count();
        // (the paragraphs it joins: the first keeps its own, unless it lost all its text and the next one goes on)
        if lines > 0 {
            let (ps, _) = self.paragraph_range(first);
            let emptied = from == ps;
            let kept = if emptied { self.paragraphs[first + lines].clone() } else { self.paragraphs[first].clone() };
            self.paragraphs.drain(first + 1..first + 1 + lines);
            self.paragraphs[first] = kept;
        }
        self.text.replace_range(from..to, "");
        let n = to - from;
        for r in &mut self.runs {
            if r.end <= from {
            } else if r.start >= to {
                r.start -= n;
                r.end -= n;
            } else {
                let s = r.start.min(from);
                let e = if r.end >= to { r.end - n } else { from };
                r.start = s;
                r.end = e.max(s);
            }
        }
        self.normalize();
    }

    pub fn replace(&mut self, from: usize, to: usize, s: &str, style: &RichRun) {
        self.erase(from, to);
        self.insert(from, s, style);
    }

    pub fn style_range(&mut self, from: usize, to: usize, mut change: impl FnMut(&mut RichRun)) {
        let (from, to) = (self.boundary(from), self.boundary(to));
        if from >= to {
            return;
        }
        self.split_at(from);
        self.split_at(to);
        for r in &mut self.runs {
            if r.start >= from && r.end <= to {
                change(r);
            }
        }
        self.normalize();
    }

    pub fn slice(&self, from: usize, to: usize) -> RichModel {
        let from = self.boundary(from);
        let to = self.boundary(to).max(from);
        let mut out = RichModel { text: self.text[from..to].to_string(), ..RichModel::default() };
        for r in &self.runs {
            let (s, e) = (r.start.max(from), r.end.min(to));
            if s >= e {
                continue;
            }
            let mut c = r.clone();
            c.start = s - from;
            c.end = e - from;
            out.runs.push(c);
        }
        let (a, b) = (self.paragraph_at(from), self.paragraph_at(to));
        out.paragraphs = self.paragraphs[a..=b].to_vec();
        out.normalize();
        out
    }

    pub fn insert_model(&mut self, at: usize, other: &RichModel) {
        let at = self.boundary(at);
        if other.text.is_empty() {
            return;
        }
        let index = self.paragraph_at(at);
        let had_text = {
            let (s, e) = self.paragraph_range(index);
            e > s
        };
        self.insert(at, &other.text, &RichRun::default());
        // Its runs in place of the plain ones; its paragraphs over those it made (the first joins the one it went
        // into: its list or heading only if that one had none).
        let end = at + other.text.len();
        self.style_range(at, end, |r| *r = RichRun::over(r.start, r.end));
        for r in &other.runs {
            let mut c = r.clone();
            c.start += at;
            c.end += at;
            let (cs, ce) = (c.start, c.end);
            self.style_range(cs, ce, |x| {
                let (s, e) = (x.start, x.end);
                *x = c.clone();
                x.start = s;
                x.end = e;
            });
        }
        for (i, op) in other.paragraphs.iter().enumerate() {
            let p = &mut self.paragraphs[index + i];
            if i == 0 && had_text && p.list != ListKind::None {
                continue;
            }
            *p = op.clone();
        }
        self.normalize();
    }

    /// Text appended with a style (building one from HTML or Markdown).
    pub fn append(&mut self, s: &str, style: &RichRun) {
        let at = self.text.len();
        self.insert(at, s, style);
    }
}

// ---- how it is shown -----------------------------------------------------------------------------------------

/// 1 a, 26 z, 27 aa.
fn to_letters(mut n: i32) -> String {
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        s.push(b'a' + (n % 26) as u8);
        n /= 26;
    }
    s.reverse();
    String::from_utf8(s).expect("ASCII")
}

fn to_roman(mut n: i32) -> String {
    const NUMERALS: [(i32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut s = String::new();
    for (v, r) in NUMERALS {
        while n >= v {
            s += r;
            n -= v;
        }
    }
    s
}

/// The marker shown before each paragraph ("• ", "◦ ", "1. ", "a. ", "i. "; none outside lists).
pub(crate) fn list_markers(paragraphs: &[RichParagraph]) -> Vec<String> {
    let mut out = vec![String::new(); paragraphs.len()];
    let mut counters = [0i32; 8];
    for (i, p) in paragraphs.iter().enumerate() {
        if p.list == ListKind::None {
            counters = [0; 8];
            continue;
        }
        let level = p.level.clamp(1, 7) as usize;
        for c in counters.iter_mut().skip(level + 1) {
            *c = 0;
        }
        if p.list == ListKind::Unordered {
            const BULLETS: [&str; 3] = ["•", "◦", "▪"];
            counters[level] = 0;
            out[i] = format!("{} ", BULLETS[(level - 1) % 3]);
        } else {
            counters[level] += 1;
            let n = counters[level];
            let number = match (level - 1) % 3 {
                0 => n.to_string(),
                1 => to_letters(n),
                _ => to_roman(n),
            };
            out[i] = format!("{number}. ");
        }
    }
    out
}

/// A heading's type style: the theme's headline and title styles, bold.
pub(crate) fn heading_style(heading: HeadingStyle, t: &Typography) -> TextStyle {
    let mut s = match heading {
        HeadingStyle::H1 => t.headline_large.clone(),
        HeadingStyle::H2 => t.headline_medium.clone(),
        HeadingStyle::H3 => t.headline_small.clone(),
        HeadingStyle::H4 => t.title_large.clone(),
        HeadingStyle::H5 => t.title_medium.clone(),
        HeadingStyle::H6 => t.title_small.clone(),
        HeadingStyle::Normal => TextStyle::Default,
    };
    s.font_weight = Some(FontWeight::Bold);
    s
}

/// What a rich text's looks are where its HTML and Markdown say nothing (Compose Rich Editor's RichTextConfig's
/// values).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ConfigValues {
    pub link_color: Color,
    pub link_text_decoration: TextDecoration,
    pub code_span_color: Color,
    pub code_span_background_color: Color,
    pub ordered_list_indent: i32,
    pub unordered_list_indent: i32,
    pub exit_list_on_empty_item: bool,
    pub list_typing_shortcuts_enabled: bool,
    pub heading_typing_shortcuts_enabled: bool,
    pub inline_typing_shortcuts_enabled: bool,
    pub list_marker_style: SpanStyle,
}

impl Default for ConfigValues {
    fn default() -> Self {
        ConfigValues {
            link_color: Color::Unspecified,
            link_text_decoration: TextDecoration::Underline,
            code_span_color: Color::Unspecified,
            code_span_background_color: Color::Unspecified,
            ordered_list_indent: 38,
            unordered_list_indent: 38,
            exit_list_on_empty_item: true,
            list_typing_shortcuts_enabled: true,
            heading_typing_shortcuts_enabled: false,
            inline_typing_shortcuts_enabled: false,
            list_marker_style: SpanStyle::Default,
        }
    }
}

/// What showing it needs from around: the theme, a list marker's width (sp), Text's links or a field's.
pub(crate) struct ShowEnv {
    pub typography: Typography,
    pub primary: Color,
    pub code_background: Color,
    /// A marker's width in sp, where a measurer is at hand.
    pub measure: Option<Box<dyn Fn(&str) -> f32>>,
    /// The text's size (sp): a marker's width is estimated from it where nothing measures.
    pub font_size: f32,
    /// LinkAnnotations (a Text's, opened); else the links' look alone (a field's).
    pub links: bool,
}

/// The text as shown, and each paragraph's start in the model and its marker's length, for mapping offsets.
pub(crate) struct ShownRichText {
    pub text: AnnotatedString,
    pub paragraph_starts: Vec<usize>,
    pub marker_lengths: Vec<usize>,
}

impl ShownRichText {
    pub fn to_shown(&self, offset: usize) -> usize {
        let extra: usize = self
            .paragraph_starts
            .iter()
            .zip(&self.marker_lengths)
            .take_while(|(s, _)| **s <= offset)
            .map(|(_, m)| *m)
            .sum();
        offset + extra
    }

    pub fn to_value(&self, shown: usize) -> usize {
        let mut extra = 0;
        let n = self.paragraph_starts.len();
        for i in 0..n {
            // (where its marker begins in what is shown)
            let start = self.paragraph_starts[i] + extra;
            let next =
                if i + 1 < n { self.paragraph_starts[i + 1] + extra + self.marker_lengths[i] } else { usize::MAX };
            if shown < next || i + 1 == n {
                if shown < start + self.marker_lengths[i] {
                    // (on the marker: the paragraph's start)
                    return self.paragraph_starts[i];
                }
                return shown - extra - self.marker_lengths[i];
            }
            extra += self.marker_lengths[i];
        }
        shown
    }
}

pub(crate) fn show_rich_text(m: &RichModel, config: &ConfigValues, env: &ShowEnv) -> ShownRichText {
    let markers = list_markers(&m.paragraphs);
    let starts = m.paragraph_starts();
    let mut b = AnnotatedStringBuilder::new();
    let link_color = if config.link_color.is_specified() { config.link_color } else { env.primary };
    let span_of = |r: &RichRun| {
        let mut s = r.style.clone();
        if r.code {
            let mut code = SpanStyle {
                font_family: Some(FontFamily::Monospace),
                background: if config.code_span_background_color.is_specified() {
                    config.code_span_background_color
                } else {
                    env.code_background
                },
                ..SpanStyle::Default
            };
            if config.code_span_color.is_specified() {
                code.color = config.code_span_color;
            }
            span_add(&mut code, &s);
            s = code;
        }
        if !r.link.is_empty() && !env.links {
            // (Text's links get their style from the link itself)
            if s.color.is_unspecified() {
                s.color = link_color;
            }
            s.text_decoration =
                Some(TextDecoration::combine(&[decoration(s.text_decoration), config.link_text_decoration]));
        }
        s
    };
    let mut out_starts = Vec::new();
    let mut marker_lengths = Vec::new();
    let count = m.paragraphs.len().min(starts.len());
    for i in 0..count {
        let p = &m.paragraphs[i];
        let ps = starts[i];
        let pe = if i + 1 < starts.len() { starts[i + 1] - 1 } else { m.text.len() };
        out_starts.push(ps);
        marker_lengths.push(markers[i].len());
        let mut paragraph = p.style.clone();
        let heading = heading_style(p.heading, &env.typography);
        if p.heading != HeadingStyle::Normal && paragraph.line_height.is_unspecified() {
            paragraph.line_height = heading.line_height;
        }
        if p.list != ListKind::None {
            let indent =
                if p.list == ListKind::Ordered { config.ordered_list_indent } else { config.unordered_list_indent };
            let start = indent as f32 * (p.level - 1).max(0) as f32;
            let marker = match &env.measure {
                Some(measure) => measure(&markers[i]),
                None => markers[i].chars().count() as f32 * env.font_size * 0.5,
            };
            if paragraph.text_indent.is_none() {
                paragraph.text_indent = Some(TextIndent::new(
                    TextUnit::new(start, TextUnitType::Sp),
                    TextUnit::new(start + marker, TextUnitType::Sp),
                ));
            }
        }
        let last = i + 1 == count;
        b.with_style(paragraph, |b| {
            if p.heading != HeadingStyle::Normal {
                b.push_style(SpanStyle {
                    font_size: heading.font_size,
                    font_weight: heading.font_weight,
                    ..SpanStyle::Default
                });
            }
            if !markers[i].is_empty() {
                b.with_style(config.list_marker_style.clone(), |b| b.append(markers[i].as_str()));
            }
            for r in &m.runs {
                let (s, e) = (r.start.max(ps), r.end.min(pe));
                if s >= e {
                    continue;
                }
                let piece = &m.text[s..e];
                let style = span_of(r);
                if !r.link.is_empty() && env.links {
                    let link_style = SpanStyle {
                        color: link_color,
                        text_decoration: Some(config.link_text_decoration),
                        ..SpanStyle::Default
                    };
                    let link = LinkAnnotation::url_with(
                        r.link.clone(),
                        Some(TextLinkStyles::new(Some(link_style), None, None, None)),
                        None,
                    );
                    b.with_link(link, |b| b.with_style(style, |b| b.append(piece)));
                } else {
                    b.with_style(style, |b| b.append(piece));
                }
            }
            if p.heading != HeadingStyle::Normal {
                b.pop();
            }
            if !last {
                b.append("\n");
            }
        });
    }
    ShownRichText { text: b.to_annotated_string(), paragraph_starts: out_starts, marker_lengths }
}
