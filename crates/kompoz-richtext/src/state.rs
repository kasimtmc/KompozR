//! [`RichTextState`] (Compose Rich Editor's): a rich text's model, the field value it is edited through, what is
//! typed next, its configuration ([`RichTextConfig`]) and its undo history ([`RichTextHistory`]).

use crate::html::{html_of_model, model_of_html};
use crate::markdown::{markdown_of_model, model_of_annotated_string, model_of_markdown};
use crate::model::{
    ConfigValues, HeadingStyle, ListKind, RichModel, RichParagraph, RichRun, ShowEnv, paragraph_add, paragraph_common,
    paragraph_has, paragraph_remove, show_rich_text, span_add, span_common, span_has, span_remove,
};
use kompoz_graphics::Color;
use kompoz_material3::{MaterialTheme, Typography, light_color_scheme};
use kompoz_runtime::clock::Instant;
use kompoz_runtime::{
    MutableState, SavedValue, Saver, in_composition, kompozable, mutable_state_of, named_args, remember_saveable_with,
};
use kompoz_text::input::TextFieldValue;
use kompoz_text::{AnnotatedString, FontStyle, FontWeight, ParagraphStyle, SpanStyle, TextDecoration, TextRange};
use std::cell::{RefCell, RefMut};
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

/// The model and selection before a step of the history.
#[derive(Clone)]
struct Step {
    model: RichModel,
    selection: TextRange,
}

struct Data {
    model: RichModel,
    config: ConfigValues,
    /// What is typed next at `typing_at` (a style toggled with no selection).
    typing: Option<RichRun>,
    typing_at: usize,
    undo: Vec<Step>,
    redo: Vec<Step>,
    history_limit: usize,
    coalesce_window: Duration,
    last_edit_at: Option<Instant>,
    last_was_typing: bool,
    restoring: bool,
    grouping: i32,
    group_recorded: bool,
}

struct Inner {
    data: RefCell<Data>,
    /// The field's value: the model's text and the selection (what the editor's field edits).
    value: MutableState<TextFieldValue>,
    /// Counted up as the model changes: what shows it reads it.
    version: MutableState<u64>,
    /// Counted up as the history changes: `canUndo` and `canRedo` read it.
    history_version: MutableState<u64>,
}

/// A rich text (Compose Rich Editor's `RichTextState`, com.mohamedrejeb.richeditor): its text and its styles —
/// character styles (`SpanStyle`), links and code spans, and each paragraph's style (`ParagraphStyle`), heading
/// ([`HeadingStyle`]) and list (ordered, unordered, nested). Its toggle and add functions change the selection's
/// text (with no selection, what is typed next); [`current_span_style`](Self::current_span_style) and the `is_…`
/// functions tell the selection's, for a toolbar. Typed text takes the style before it; Enter continues a list (an
/// empty item leaves it), Backspace at an item's start leaves the list; Tab and Shift+Tab nest an item deeper and
/// back. "- ", "* " and "1. " at a paragraph's start make lists, and with the config's shortcuts "# " headings and
/// `**bold**`, `*italic*`, `` `code` ``, `~~strike~~`. Ctrl+B, Ctrl+I and Ctrl+U toggle bold, italic and underline;
/// Ctrl+Z and Ctrl+Shift+Z (Ctrl+Y) undo and redo through [`history`](Self::history). [`set_html`](Self::set_html)
/// / [`to_html`](Self::to_html) and [`set_markdown`](Self::set_markdown) / [`to_markdown`](Self::to_markdown) read
/// and write it.
///
/// Its reads are observable (what reads them in a composition is composed again as it changes). Clones share it.
#[derive(Clone)]
pub struct RichTextState(Rc<Inner>);

impl PartialEq for RichTextState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for RichTextState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_tuple("RichTextState").field(&self.0.data.borrow().model.text).finish()
    }
}

impl Default for RichTextState {
    fn default() -> Self {
        RichTextState::new()
    }
}

fn ordered(r: TextRange) -> (usize, usize) {
    (r.start.min(r.end), r.start.max(r.end))
}

/// The theme's where there is a composition, else Material's defaults.
pub(crate) fn show_env(links: bool, font_size: f32) -> ShowEnv {
    let (typography, scheme) = if in_composition() {
        (MaterialTheme::typography(), MaterialTheme::color_scheme())
    } else {
        (Typography::default(), light_color_scheme())
    };
    ShowEnv {
        typography,
        primary: scheme.primary,
        // (seen on any surface: the text's color, faint)
        code_background: named_args!(scheme.on_surface.copy(alpha = 0.1)),
        measure: None,
        font_size,
        links,
    }
}

impl RichTextState {
    /// An empty rich text, its history keeping 100 steps, typing within half a second one step.
    pub fn new() -> RichTextState {
        RichTextState::with_history(100, 500)
    }

    /// An empty rich text, its history keeping `history_limit` steps, typing within `coalesce_window_ms` of the
    /// last edit one step with it.
    pub fn with_history(history_limit: i32, coalesce_window_ms: i64) -> RichTextState {
        RichTextState(Rc::new(Inner {
            data: RefCell::new(Data {
                model: RichModel::default(),
                config: ConfigValues::default(),
                typing: None,
                typing_at: 0,
                undo: Vec::new(),
                redo: Vec::new(),
                history_limit: history_limit.max(1) as usize,
                coalesce_window: Duration::from_millis(coalesce_window_ms.max(0) as u64),
                last_edit_at: None,
                last_was_typing: false,
                restoring: false,
                grouping: 0,
                group_recorded: false,
            }),
            value: mutable_state_of(TextFieldValue::from_text("", TextRange::at(0), None)),
            version: mutable_state_of(0),
            history_version: mutable_state_of(0),
        }))
    }

    /// Its saver: its HTML and selection (Compose Rich Editor's `RichTextState.Saver`).
    pub fn saver() -> Saver<RichTextState> {
        Saver::new(
            |s: &RichTextState| {
                let sel = s.selection();
                SavedValue::list([
                    SavedValue::from(s.to_html().as_str()),
                    SavedValue::from(sel.start as i64),
                    SavedValue::from(sel.end as i64),
                ])
            },
            |saved: &SavedValue| {
                let l = saved.as_list()?;
                if l.len() != 3 {
                    return None;
                }
                let html = l[0].as_str()?;
                let s = RichTextState::new();
                s.set_html(html);
                s.history().clear();
                let (a, e) = (l[1].as_int().unwrap_or(0).max(0) as usize, l[2].as_int().unwrap_or(0).max(0) as usize);
                s.set_selection(TextRange::new(a, e));
                Some(s)
            },
        )
    }

    fn data(&self) -> RefMut<'_, Data> {
        self.0.data.borrow_mut()
    }

    /// (read in a composition: composed again as it changes)
    fn observe(&self) {
        let _ = self.0.version.get();
    }

    fn changed(&self) {
        self.0.version.set(self.0.version.peek() + 1);
    }

    fn history_changed(&self) {
        self.0.history_version.set(self.0.history_version.peek() + 1);
    }

    fn current_value(&self) -> TextFieldValue {
        self.0.value.peek()
    }

    /// The model brought to the field's text, where something else changed that (plain from there).
    fn sync_model(&self) {
        let text = self.current_value().text().to_string();
        let mut d = self.data();
        if d.model.text != text {
            d.model = RichModel::plain(&text);
        }
    }

    /// A step of the history: the model and selection as they are, before a change.
    fn record(&self, typing: bool) {
        let selection = self.current_value().selection();
        let mut d = self.data();
        if d.restoring {
            return;
        }
        let now = Instant::now();
        if d.grouping > 0 {
            if d.group_recorded {
                return;
            }
            d.group_recorded = true;
        } else if typing
            && d.last_was_typing
            && d.last_edit_at.is_some_and(|at| now.saturating_duration_since(at) <= d.coalesce_window)
            && !d.undo.is_empty()
        {
            d.last_edit_at = Some(now);
            return;
        }
        let model = d.model.clone();
        d.undo.push(Step { model, selection });
        if d.undo.len() > d.history_limit {
            d.undo.remove(0);
        }
        d.redo.clear();
        d.last_was_typing = typing;
        d.last_edit_at = Some(now);
        drop(d);
        self.history_changed();
    }

    /// The field's text and selection set to the model's (an edit in code, not the user's).
    fn push_to_field(&self, selection: TextRange) {
        let text = {
            let mut d = self.data();
            d.typing = None;
            d.model.text.clone()
        };
        let n = text.len();
        let selection = TextRange::new(selection.start.min(n), selection.end.min(n));
        self.0.value.set(TextFieldValue::from_text(&text, selection, None));
        self.changed();
    }

    /// What the user typed, pasted or deleted (the editor's field's new value): the runs and paragraphs follow,
    /// with what Enter and Backspace do in lists and the typing shortcuts.
    pub(crate) fn user_edit(&self, new: TextFieldValue) {
        let old = self.current_value();
        let before = old.text().to_string();
        let after = new.text().to_string();
        {
            let mut d = self.data();
            if d.model.text != before {
                // (changed elsewhere: plain from here)
                d.model = RichModel::plain(&before);
            }
        }
        if before == after {
            // (the selection moved, or the composition)
            self.0.value.set(new);
            self.changed();
            return;
        }
        // The edit: what was taken out and put in between the common start and end (whole characters).
        let (bb, ab) = (before.as_bytes(), after.as_bytes());
        let max = bb.len().min(ab.len());
        let mut prefix = 0;
        while prefix < max && bb[prefix] == ab[prefix] {
            prefix += 1;
        }
        while prefix > 0 && (!before.is_char_boundary(prefix) || !after.is_char_boundary(prefix)) {
            prefix -= 1;
        }
        let mut suffix = 0;
        while suffix < max - prefix && bb[bb.len() - 1 - suffix] == ab[ab.len() - 1 - suffix] {
            suffix += 1;
        }
        while suffix > 0 && (!before.is_char_boundary(bb.len() - suffix) || !after.is_char_boundary(ab.len() - suffix))
        {
            suffix -= 1;
        }
        let from = prefix;
        let removed_end = bb.len() - suffix;
        let inserted = after[prefix..ab.len() - suffix].to_string();
        let old_selection = old.selection();

        // Enter on an empty list item: out of the list (a level back first).
        if inserted == "\n" && removed_end == from && self.data().config.exit_list_on_empty_item {
            let index = self.data().model.paragraph_at(from);
            let (ps, pe) = self.data().model.paragraph_range(index);
            let in_list = self.data().model.paragraphs[index].list != ListKind::None;
            if in_list && ps == pe {
                self.record(false);
                let mut d = self.data();
                let p = &mut d.model.paragraphs[index];
                if p.level > 1 {
                    p.level -= 1;
                } else {
                    p.list = ListKind::None;
                    p.level = 1;
                }
                drop(d);
                // (the field keeps its text: the new line isn't made)
                self.0.value.set(old);
                self.changed();
                return;
            }
        }
        // Backspace at a list item's start: out of the list.
        if inserted.is_empty()
            && removed_end == from + 1
            && bb[from] == b'\n'
            && old_selection.collapsed()
            && old_selection.start == from + 1
        {
            let index = self.data().model.paragraph_at(from + 1);
            if self.data().model.paragraphs[index].list != ListKind::None {
                self.record(false);
                let mut d = self.data();
                d.model.paragraphs[index].list = ListKind::None;
                d.model.paragraphs[index].level = 1;
                drop(d);
                self.0.value.set(old);
                self.changed();
                return;
            }
        }
        self.record(true);
        let mut d = self.data();
        let typed_here = d.typing.is_some() && d.typing_at == from;
        let mut style = match (&d.typing, typed_here && removed_end == from) {
            (Some(t), true) => t.clone(),
            _ => d.model.insertion_style(from),
        };
        if removed_end > from {
            let mut at = d.model.insertion_style(if from < removed_end { from + 1 } else { from });
            if let Some(r) = d.model.run_at(from) {
                // (what replaces a selection takes its first character's style)
                at = r.clone();
            }
            at.link.clear();
            if !typed_here {
                style = at;
            }
            if let Some(r) = d.model.run_at(from)
                && !r.link.is_empty()
                && d.model.run_at(removed_end - 1).is_some_and(|e| e.link == r.link)
                && removed_end - from < r.end - r.start
            {
                // (a link's text changed inside it: still the link)
                style.link = r.link.clone();
            }
        }
        d.model.replace(from, removed_end, &inserted, &style);
        if !inserted.is_empty() {
            d.typing = None;
        }
        let mut caret = from + inserted.len();
        let mut rewritten = false;
        // Typing shortcuts at a paragraph's start: "- ", "* ", "1. " lists, "# " headings.
        if inserted == " " {
            let index = d.model.paragraph_at(from);
            let (ps, _) = d.model.paragraph_range(index);
            let head = d.model.text[ps..caret].to_string();
            let list = d.model.paragraphs[index].list;
            let mut made: Option<(ListKind, HeadingStyle)> = None;
            if d.config.list_typing_shortcuts_enabled && list == ListKind::None {
                if head == "- " || head == "* " || head == "+ " {
                    made = Some((ListKind::Unordered, HeadingStyle::Normal));
                } else if head.len() >= 3
                    && head.ends_with(". ")
                    && head[..head.len() - 2].bytes().all(|c| c.is_ascii_digit())
                {
                    made = Some((ListKind::Ordered, HeadingStyle::Normal));
                }
            }
            if d.config.heading_typing_shortcuts_enabled
                && made.is_none()
                && (2..=7).contains(&head.len())
                && head.ends_with(' ')
                && head[..head.len() - 1].bytes().all(|c| c == b'#')
            {
                made = Some((ListKind::None, HeadingStyle::of_level(head.len() as i32 - 1)));
            }
            if let Some((kind, heading)) = made {
                d.model.erase(ps, caret);
                let p = &mut d.model.paragraphs[index];
                if kind != ListKind::None {
                    p.list = kind;
                    p.level = 1;
                } else {
                    p.heading = heading;
                }
                caret = ps;
                rewritten = true;
            }
        }
        // Inline shortcuts: the closing **, *, _, `, ~~ makes what it closes bold, italic, code, struck.
        if d.config.inline_typing_shortcuts_enabled && inserted.len() == 1 && "*_`~".contains(inserted.as_str()) {
            let index = d.model.paragraph_at(from);
            let (ps, _) = d.model.paragraph_range(index);
            let line = d.model.text[ps..caret].to_string();
            type Apply = fn(&mut RichRun);
            let marks: [(&str, Apply); 6] = [
                ("**", |r| r.style.font_weight = Some(FontWeight::Bold)),
                ("__", |r| r.style.font_weight = Some(FontWeight::Bold)),
                ("~~", |r| {
                    span_add(
                        &mut r.style,
                        &SpanStyle { text_decoration: Some(TextDecoration::LineThrough), ..SpanStyle::Default },
                    )
                }),
                ("*", |r| r.style.font_style = Some(FontStyle::Italic)),
                ("_", |r| r.style.font_style = Some(FontStyle::Italic)),
                ("`", |r| r.code = true),
            ];
            for (delimiter, apply) in marks {
                let dl = delimiter.len();
                if line.len() < 2 * dl + 1 || !line.ends_with(delimiter) {
                    continue;
                }
                let Some(open) = line[..line.len() - dl].rfind(delimiter) else { continue };
                if open + dl >= line.len() - dl {
                    continue;
                }
                let lb = line.as_bytes();
                // (one of a ** pair)
                if dl == 1 && open > 0 && lb[open - 1] == delimiter.as_bytes()[0] {
                    continue;
                }
                if lb[open + dl] == b' ' {
                    continue;
                }
                let (a, e) = (ps + open, ps + line.len());
                d.model.erase(e - dl, e);
                d.model.erase(a, a + dl);
                d.model.style_range(a, e - 2 * dl, apply);
                caret = e - 2 * dl;
                let mut next = d.model.insertion_style(caret);
                if delimiter == "`" {
                    next.code = false;
                }
                d.typing = Some(next);
                d.typing_at = caret;
                rewritten = true;
                break;
            }
        }
        let text = d.model.text.clone();
        if d.typing.is_some() && rewritten {
            d.typing_at = caret;
        }
        drop(d);
        if rewritten {
            self.0.value.set(TextFieldValue::from_text(&text, TextRange::at(caret), None));
        } else {
            self.0.value.set(new);
        }
        self.changed();
    }

    /// A change to styles (not text): one history step, shown again.
    fn style_change(&self, change: impl FnOnce(&mut Data)) {
        self.sync_model();
        self.record(false);
        change(&mut self.data());
        self.changed();
    }

    /// `f` for each paragraph the selection is in.
    fn each_paragraph(d: &mut Data, selection: TextRange, mut f: impl FnMut(&mut RichParagraph)) {
        let (a, e) = ordered(selection);
        let (first, last) = (d.model.paragraph_at(a), d.model.paragraph_at(e));
        let n = d.model.paragraphs.len();
        for p in d.model.paragraphs[first.min(n)..(last + 1).min(n)].iter_mut() {
            f(p);
        }
    }

    /// The runs a range covers (with none: the style typing there gets).
    fn runs_in(d: &Data, range: TextRange) -> Vec<RichRun> {
        let (a, e) = ordered(range);
        if a == e {
            return vec![match &d.typing {
                Some(t) if d.typing_at == a => t.clone(),
                _ => d.model.insertion_style(a),
            }];
        }
        d.model.runs.iter().filter(|r| r.end > a && r.start < e).cloned().collect()
    }

    /// The whole link at the selection: the runs around it with its URL.
    fn link_around(d: &Data, selection: TextRange) -> Option<(usize, usize)> {
        let (a, e) = ordered(selection);
        let mut r = d.model.run_at(a);
        if r.is_none_or(|r| r.link.is_empty()) && a > 0 {
            r = d.model.run_at(a - 1);
        }
        let r = r.filter(|r| !r.link.is_empty())?;
        let (mut s, mut t) = (r.start, r.end);
        let mut grew = true;
        while grew {
            grew = false;
            for x in &d.model.runs {
                if x.link != r.link {
                    continue;
                }
                if x.end == s {
                    s = x.start;
                    grew = true;
                }
                if x.start == t {
                    t = x.end;
                    grew = true;
                }
            }
        }
        if e > t {
            return None;
        }
        Some((s, t))
    }

    /// With no selection: what is typed next, changed by `change`.
    fn change_typing(&self, change: impl FnOnce(&mut RichRun)) {
        self.sync_model();
        let caret = self.current_value().selection().start;
        let mut d = self.data();
        let mut t = match &d.typing {
            Some(t) if d.typing_at == caret => t.clone(),
            _ => d.model.insertion_style(caret),
        };
        change(&mut t);
        d.typing = Some(t);
        d.typing_at = caret;
        drop(d);
        self.changed();
    }

    // ---- What it holds (observable) ----

    /// The text as shown: its styles, list markers ("• ", "1. ") and links (Compose Rich Editor's
    /// `annotatedString`).
    pub fn annotated_string(&self) -> AnnotatedString {
        self.observe();
        self.sync_model();
        let size = if in_composition() { MaterialTheme::typography().body_large.font_size.value() } else { 16.0 };
        let env = show_env(true, if size.is_nan() { 16.0 } else { size });
        let d = self.0.data.borrow();
        show_rich_text(&d.model, &d.config, &env).text
    }

    /// The text as shown, its markers measured by `measure` (sp): what [`RichText`](crate::RichText) shows.
    pub(crate) fn shown(&self, env: &ShowEnv) -> crate::model::ShownRichText {
        self.observe();
        self.sync_model();
        let d = self.0.data.borrow();
        show_rich_text(&d.model, &d.config, env)
    }

    /// The editor field's value: the text and the selection (Compose Rich Editor's `textFieldValue`).
    pub fn text_field_value(&self) -> TextFieldValue {
        self.0.value.get()
    }

    /// The selection (Compose Rich Editor's `selection`).
    pub fn selection(&self) -> TextRange {
        self.0.value.get().selection()
    }

    /// The selection set (clamped to the text).
    pub fn set_selection(&self, selection: TextRange) {
        self.sync_model();
        let v = self.current_value();
        let n = v.text().len();
        let selection = TextRange::new(selection.start.min(n), selection.end.min(n));
        self.0.value.set(TextFieldValue::new(v.annotated_string().clone(), selection, None));
    }

    /// The style all of `range` has (Compose Rich Editor's `getSpanStyle`).
    pub fn get_span_style(&self, range: TextRange) -> SpanStyle {
        self.observe();
        self.sync_model();
        let d = self.0.data.borrow();
        Self::runs_in(&d, range).iter().map(|r| r.style.clone()).reduce(|a, b| span_common(&a, &b)).unwrap_or_default()
    }

    /// The style the selection has all of (with no selection: what is typed next).
    pub fn current_span_style(&self) -> SpanStyle {
        self.get_span_style(self.selection())
    }

    /// The paragraph style all of `range`'s paragraphs have (Compose Rich Editor's `getParagraphStyle`).
    pub fn get_paragraph_style(&self, range: TextRange) -> ParagraphStyle {
        self.observe();
        self.sync_model();
        let d = self.0.data.borrow();
        let (a, e) = ordered(range);
        let (first, last) = (d.model.paragraph_at(a), d.model.paragraph_at(e));
        let n = d.model.paragraphs.len();
        d.model.paragraphs[first.min(n)..(last + 1).min(n)]
            .iter()
            .map(|p| p.style.clone())
            .reduce(|a, b| paragraph_common(&a, &b))
            .unwrap_or_default()
    }

    /// The paragraph style all of the selection's paragraphs have.
    pub fn current_paragraph_style(&self) -> ParagraphStyle {
        self.get_paragraph_style(self.selection())
    }

    /// The selection's first paragraph's heading.
    pub fn current_heading_style(&self) -> HeadingStyle {
        self.observe();
        self.sync_model();
        let selection = self.selection();
        let d = self.0.data.borrow();
        let i = d.model.paragraph_at(ordered(selection).0);
        d.model.paragraphs.get(i).map_or(HeadingStyle::Normal, |p| p.heading)
    }

    /// Whether the selection is in a link.
    pub fn is_link(&self) -> bool {
        self.observe();
        self.sync_model();
        let selection = self.selection();
        Self::link_around(&self.0.data.borrow(), selection).is_some()
    }

    /// The text of the link at the selection.
    pub fn selected_link_text(&self) -> Option<String> {
        self.observe();
        self.sync_model();
        let selection = self.selection();
        let d = self.0.data.borrow();
        Self::link_around(&d, selection).map(|(s, t)| d.model.text[s..t].to_string())
    }

    /// The URL of the link at the selection.
    pub fn selected_link_url(&self) -> Option<String> {
        self.observe();
        self.sync_model();
        let selection = self.selection();
        let d = self.0.data.borrow();
        Self::link_around(&d, selection).and_then(|(s, _)| d.model.run_at(s).map(|r| r.link.clone()))
    }

    /// Whether all the selection is a code span (with none: what is typed next).
    pub fn is_code_span(&self) -> bool {
        self.observe();
        self.sync_model();
        let selection = self.selection();
        let runs = Self::runs_in(&self.0.data.borrow(), selection);
        !runs.is_empty() && runs.iter().all(|r| r.code)
    }

    fn all_paragraphs(&self, kind: ListKind) -> bool {
        self.observe();
        self.sync_model();
        let selection = self.selection();
        let mut all = true;
        Self::each_paragraph(&mut self.data(), selection, |p| all = all && p.list == kind);
        all
    }

    /// Whether all the selection's paragraphs are items of ordered lists.
    pub fn is_ordered_list(&self) -> bool {
        self.all_paragraphs(ListKind::Ordered)
    }

    /// Whether all the selection's paragraphs are items of unordered lists.
    pub fn is_unordered_list(&self) -> bool {
        self.all_paragraphs(ListKind::Unordered)
    }

    /// Whether the selection's paragraphs are items of lists of one kind.
    pub fn is_list(&self) -> bool {
        self.is_ordered_list() || self.is_unordered_list()
    }

    /// Its configuration (Compose Rich Editor's `config`).
    pub fn config(&self) -> RichTextConfig {
        RichTextConfig(self.clone())
    }

    /// Its undo history.
    pub fn history(&self) -> RichTextHistory {
        RichTextHistory(self.clone())
    }

    // ---- Character styles ----

    /// `style` on all of the selection's text, or off where all of it has it (with no selection: what is typed
    /// next).
    pub fn toggle_span_style(&self, span_style: SpanStyle) {
        if span_has(&self.current_span_style(), &span_style) {
            self.remove_span_style(span_style);
        } else {
            self.add_span_style(span_style);
        }
    }

    /// `style` on the selection's text (with no selection: what is typed next).
    pub fn add_span_style(&self, span_style: SpanStyle) {
        let selection = self.selection();
        if selection.collapsed() {
            self.change_typing(|r| span_add(&mut r.style, &span_style));
        } else {
            self.add_span_style_in(span_style, selection);
        }
    }

    /// `style` on `text_range`'s text.
    ///
    /// Kotlin: `addSpanStyle(spanStyle: SpanStyle, textRange: TextRange)`
    pub fn add_span_style_in(&self, span_style: SpanStyle, text_range: TextRange) {
        let (a, e) = ordered(text_range);
        if a == e {
            return;
        }
        self.style_change(|d| d.model.style_range(a, e, |r| span_add(&mut r.style, &span_style)));
    }

    /// `style` off the selection's text (with no selection: what is typed next).
    pub fn remove_span_style(&self, span_style: SpanStyle) {
        let selection = self.selection();
        if selection.collapsed() {
            self.change_typing(|r| span_remove(&mut r.style, &span_style));
        } else {
            self.remove_span_style_in(span_style, selection);
        }
    }

    /// `style` off `text_range`'s text.
    ///
    /// Kotlin: `removeSpanStyle(spanStyle: SpanStyle, textRange: TextRange)`
    pub fn remove_span_style_in(&self, span_style: SpanStyle, text_range: TextRange) {
        let (a, e) = ordered(text_range);
        if a == e {
            return;
        }
        self.style_change(|d| d.model.style_range(a, e, |r| span_remove(&mut r.style, &span_style)));
    }

    // ---- The selection's paragraphs ----

    /// `style` on the selection's paragraphs, or off where all of them have it.
    pub fn toggle_paragraph_style(&self, paragraph_style: ParagraphStyle) {
        if paragraph_has(&self.current_paragraph_style(), &paragraph_style) {
            self.remove_paragraph_style(paragraph_style);
        } else {
            self.add_paragraph_style(paragraph_style);
        }
    }

    pub fn add_paragraph_style(&self, paragraph_style: ParagraphStyle) {
        let selection = self.selection();
        self.style_change(|d| Self::each_paragraph(d, selection, |p| paragraph_add(&mut p.style, &paragraph_style)));
    }

    pub fn remove_paragraph_style(&self, paragraph_style: ParagraphStyle) {
        let selection = self.selection();
        self.style_change(|d| Self::each_paragraph(d, selection, |p| paragraph_remove(&mut p.style, &paragraph_style)));
    }

    /// The selection's paragraphs made headings of `heading` (`Normal`: body text).
    pub fn set_heading_style(&self, heading_style: HeadingStyle) {
        let selection = self.selection();
        self.style_change(|d| Self::each_paragraph(d, selection, |p| p.heading = heading_style));
    }

    // ---- Links ----

    /// `text` inserted after the selection, a link to `url`.
    pub fn add_link(&self, text: String, url: String) {
        if text.is_empty() {
            return;
        }
        self.sync_model();
        self.record(false);
        let (_, e) = ordered(self.selection());
        {
            let mut d = self.data();
            let mut style = d.model.insertion_style(e);
            style.link = url;
            style.code = false;
            d.model.insert(e, &text, &style);
        }
        self.push_to_field(TextRange::at(e + text.len()));
    }

    /// The selection's text made a link to `url`.
    pub fn add_link_to_selection(&self, url: String) {
        self.add_link_to_text_range(url, self.selection());
    }

    /// `text_range`'s text made a link to `url`.
    pub fn add_link_to_text_range(&self, url: String, text_range: TextRange) {
        let (a, e) = ordered(text_range);
        if a == e {
            return;
        }
        self.style_change(|d| d.model.style_range(a, e, |r| r.link = url.clone()));
    }

    /// The link at the selection taken to `url`.
    pub fn update_link(&self, url: String) {
        self.sync_model();
        let selection = self.selection();
        let Some((s, t)) = Self::link_around(&self.0.data.borrow(), selection) else { return };
        self.style_change(|d| d.model.style_range(s, t, |r| r.link = url.clone()));
    }

    /// The link at the selection (and the selection's links) made text.
    pub fn remove_link(&self) {
        self.sync_model();
        let selection = self.selection();
        let around = Self::link_around(&self.0.data.borrow(), selection);
        let (a, e) = ordered(selection);
        let (s, t) = around.map_or((a, e), |(s, t)| (s.min(a), t.max(e)));
        if s == t {
            return;
        }
        self.style_change(|d| d.model.style_range(s, t, |r| r.link.clear()));
    }

    // ---- Code spans ----

    pub fn toggle_code_span(&self) {
        if self.is_code_span() {
            self.remove_code_span();
        } else {
            self.add_code_span();
        }
    }

    pub fn add_code_span(&self) {
        let selection = self.selection();
        if selection.collapsed() {
            return self.change_typing(|r| r.code = true);
        }
        let (a, e) = ordered(selection);
        self.style_change(|d| d.model.style_range(a, e, |r| r.code = true));
    }

    pub fn remove_code_span(&self) {
        let selection = self.selection();
        if selection.collapsed() {
            return self.change_typing(|r| r.code = false);
        }
        let (a, e) = ordered(selection);
        self.style_change(|d| d.model.style_range(a, e, |r| r.code = false));
    }

    // ---- Lists ----

    fn set_list(&self, kind: ListKind) {
        let selection = self.selection();
        self.style_change(|d| {
            Self::each_paragraph(d, selection, |p| {
                if p.list == ListKind::None {
                    p.level = 1;
                }
                p.list = kind;
            })
        });
    }

    fn unset_list(&self, kind: ListKind) {
        let selection = self.selection();
        self.style_change(|d| {
            Self::each_paragraph(d, selection, |p| {
                if p.list == kind {
                    p.list = ListKind::None;
                    p.level = 1;
                }
            })
        });
    }

    pub fn add_ordered_list(&self) {
        self.set_list(ListKind::Ordered);
    }
    pub fn add_unordered_list(&self) {
        self.set_list(ListKind::Unordered);
    }
    pub fn remove_ordered_list(&self) {
        self.unset_list(ListKind::Ordered);
    }
    pub fn remove_unordered_list(&self) {
        self.unset_list(ListKind::Unordered);
    }
    pub fn toggle_ordered_list(&self) {
        if self.is_ordered_list() { self.remove_ordered_list() } else { self.add_ordered_list() }
    }
    pub fn toggle_unordered_list(&self) {
        if self.is_unordered_list() { self.remove_unordered_list() } else { self.add_unordered_list() }
    }

    /// Whether the selection's item can go a level deeper: under an item of a list before it at least as deep.
    pub fn can_increase_list_level(&self) -> bool {
        self.observe();
        self.sync_model();
        let (a, _) = ordered(self.selection());
        let d = self.0.data.borrow();
        let first = d.model.paragraph_at(a);
        if first == 0 {
            return false;
        }
        let ps = &d.model.paragraphs;
        if ps[first].list == ListKind::None || ps[first - 1].list == ListKind::None {
            return false;
        }
        ps[first - 1].level >= ps[first].level && ps[first].level < 7
    }

    /// Whether any of the selection's items is nested.
    pub fn can_decrease_list_level(&self) -> bool {
        self.observe();
        self.sync_model();
        let selection = self.selection();
        let mut any = false;
        Self::each_paragraph(&mut self.data(), selection, |p| any = any || (p.list != ListKind::None && p.level > 1));
        any
    }

    pub fn increase_list_level(&self) {
        if !self.can_increase_list_level() {
            return;
        }
        let selection = self.selection();
        self.style_change(|d| {
            Self::each_paragraph(d, selection, |p| {
                if p.list != ListKind::None && p.level < 7 {
                    p.level += 1;
                }
            })
        });
    }

    pub fn decrease_list_level(&self) {
        let selection = self.selection();
        self.style_change(|d| {
            Self::each_paragraph(d, selection, |p| {
                if p.list != ListKind::None && p.level > 1 {
                    p.level -= 1;
                }
            })
        });
    }

    // ---- Text ----

    /// The text set to `text`, with no styles, the caret at its end.
    pub fn set_text(&self, text: &str) {
        self.sync_model();
        self.record(false);
        self.data().model = RichModel::plain(text);
        self.push_to_field(TextRange::at(text.len()));
    }

    /// `text_range`'s text replaced by `text` (in the style of its first character, or the style typed there).
    pub fn replace_text_range(&self, text_range: TextRange, text: &str) {
        self.sync_model();
        self.record(false);
        let a;
        {
            let mut d = self.data();
            let n = d.model.text.len();
            let (s, e) = ordered(text_range);
            a = s.min(n);
            let e = e.clamp(a, n);
            let style = match d.model.run_at(a) {
                Some(r) if e > a => r.clone(),
                _ => d.model.insertion_style(a),
            };
            d.model.replace(a, e, text, &style);
        }
        self.push_to_field(TextRange::at(a + text.len()));
    }

    pub fn add_text_at_index(&self, index: usize, text: &str) {
        self.replace_text_range(TextRange::at(index), text);
    }

    pub fn add_text_after_selection(&self, text: &str) {
        let (_, e) = ordered(self.selection());
        self.replace_text_range(TextRange::at(e), text);
    }

    pub fn remove_text_range(&self, text_range: TextRange) {
        self.replace_text_range(text_range, "");
    }

    pub fn remove_selected_text(&self) {
        self.replace_text_range(self.selection(), "");
    }

    pub fn replace_selected_text(&self, text: &str) {
        self.replace_text_range(self.selection(), text);
    }

    /// No text, no styles.
    pub fn clear(&self) {
        self.set_text("");
    }

    /// Its text, without styles or markers.
    pub fn to_text(&self) -> String {
        self.observe();
        self.sync_model();
        self.0.data.borrow().model.text.clone()
    }

    /// `text_range`'s text.
    ///
    /// Kotlin: `toText(textRange: TextRange)`
    pub fn to_text_in(&self, text_range: TextRange) -> String {
        let t = self.to_text();
        let (a, e) = ordered(text_range);
        let a = a.min(t.len());
        t[a..e.clamp(a, t.len())].to_string()
    }

    /// Its text and styles set to `text`'s: its span and paragraph styles, its links.
    pub fn set_annotated_string(&self, text: &AnnotatedString) {
        self.set_model(model_of_annotated_string(text));
    }

    fn set_model(&self, model: RichModel) {
        self.sync_model();
        self.record(false);
        let n = model.text.len();
        self.data().model = model;
        self.push_to_field(TextRange::at(n));
    }

    fn insert_model(&self, inserted: RichModel, position: usize) {
        self.sync_model();
        self.record(false);
        let position = {
            let mut d = self.data();
            let position = position.min(d.model.text.len());
            d.model.insert_model(position, &inserted);
            position
        };
        self.push_to_field(TextRange::at(position + inserted.text.len()));
    }

    // ---- HTML and Markdown ----

    /// Its text and styles read from `html`: paragraphs, headings, lists, links, the tags and inline styles rich
    /// text editors write.
    pub fn set_html(&self, html: &str) {
        self.set_model(model_of_html(html));
    }

    /// Its HTML.
    pub fn to_html(&self) -> String {
        self.observe();
        self.sync_model();
        html_of_model(&self.0.data.borrow().model)
    }

    /// `text_range`'s HTML.
    ///
    /// Kotlin: `toHtml(textRange: TextRange)`
    pub fn to_html_in(&self, text_range: TextRange) -> String {
        self.observe();
        self.sync_model();
        let (a, e) = ordered(text_range);
        html_of_model(&self.0.data.borrow().model.slice(a, e))
    }

    /// `html` inserted at `position`.
    pub fn insert_html(&self, html: &str, position: usize) {
        self.insert_model(model_of_html(html), position);
    }

    pub fn insert_html_after_selection(&self, html: &str) {
        let (_, e) = ordered(self.selection());
        self.insert_html(html, e);
    }

    /// Its text and styles read from `markdown` (CommonMark and GitHub's).
    pub fn set_markdown(&self, markdown: &str) {
        self.set_model(model_of_markdown(markdown));
    }

    /// Its Markdown.
    pub fn to_markdown(&self) -> String {
        self.observe();
        self.sync_model();
        markdown_of_model(&self.0.data.borrow().model)
    }

    /// `text_range`'s Markdown.
    ///
    /// Kotlin: `toMarkdown(textRange: TextRange)`
    pub fn to_markdown_in(&self, text_range: TextRange) -> String {
        self.observe();
        self.sync_model();
        let (a, e) = ordered(text_range);
        markdown_of_model(&self.0.data.borrow().model.slice(a, e))
    }

    /// `markdown` inserted at `position`.
    pub fn insert_markdown(&self, markdown: &str, position: usize) {
        self.insert_model(model_of_markdown(markdown), position);
    }

    pub fn insert_markdown_after_selection(&self, markdown: &str) {
        let (_, e) = ordered(self.selection());
        self.insert_markdown(markdown, e);
    }
}

/// How a rich text looks where its HTML and Markdown say nothing (Compose Rich Editor's `RichTextConfig`, its
/// state's `config`): links', code spans' and lists' looks, and which typing shortcuts work. Read and set
/// (observable: what shows it changes with it).
#[derive(Clone, PartialEq, Debug)]
pub struct RichTextConfig(RichTextState);

macro_rules! config_property {
    ($(#[$doc:meta])* $ty:ty, $name:ident, $setter:ident) => {
        $(#[$doc])*
        pub fn $name(&self) -> $ty {
            self.0.observe();
            self.0.0.data.borrow().config.$name.clone()
        }
        pub fn $setter(&self, value: $ty) {
            self.0.data().config.$name = value;
            self.0.changed();
        }
    };
}

impl RichTextConfig {
    config_property!(
        /// A link's color (unspecified: the scheme's primary).
        Color,
        link_color,
        set_link_color
    );
    config_property!(
        /// A link's lines (underlined).
        TextDecoration,
        link_text_decoration,
        set_link_text_decoration
    );
    config_property!(
        /// A code span's text color (unspecified: the text's).
        Color,
        code_span_color,
        set_code_span_color
    );
    config_property!(
        /// A code span's background (unspecified: `onSurface` at 10%).
        Color,
        code_span_background_color,
        set_code_span_background_color
    );
    config_property!(
        /// The sp each level of an ordered list goes in (38).
        i32,
        ordered_list_indent,
        set_ordered_list_indent
    );
    config_property!(
        /// The sp each level of an unordered list goes in (38).
        i32,
        unordered_list_indent,
        set_unordered_list_indent
    );
    config_property!(
        /// Whether Enter on an empty item leaves the list (true).
        bool,
        exit_list_on_empty_item,
        set_exit_list_on_empty_item
    );
    config_property!(
        /// Whether "- " and "1. " at a paragraph's start make lists (true).
        bool,
        list_typing_shortcuts_enabled,
        set_list_typing_shortcuts_enabled
    );
    config_property!(
        /// Whether "# " at a paragraph's start makes a heading (false).
        bool,
        heading_typing_shortcuts_enabled,
        set_heading_typing_shortcuts_enabled
    );
    config_property!(
        /// Whether `**bold**`, `*italic*`, `` `code` `` and `~~strike~~` typed make their styles (false).
        bool,
        inline_typing_shortcuts_enabled,
        set_inline_typing_shortcuts_enabled
    );
    config_property!(
        /// The bullets' and numbers' own style.
        SpanStyle,
        list_marker_style,
        set_list_marker_style
    );

    /// The sp each level of a list goes in (both kinds': the ordered ones' read).
    pub fn list_indent(&self) -> i32 {
        self.ordered_list_indent()
    }

    /// Both kinds of lists' indent.
    pub fn set_list_indent(&self, value: i32) {
        {
            let mut d = self.0.data();
            d.config.ordered_list_indent = value;
            d.config.unordered_list_indent = value;
        }
        self.0.changed();
    }
}

/// A rich text's undo history (its state's `history`): what is typed comes back a burst at a time (edits within
/// the coalescing window of each other), each style change a step of its own.
#[derive(Clone, PartialEq, Debug)]
pub struct RichTextHistory(RichTextState);

impl RichTextHistory {
    /// Whether there is a step to undo (observable).
    pub fn can_undo(&self) -> bool {
        let _ = self.0.0.history_version.get();
        !self.0.0.data.borrow().undo.is_empty()
    }

    /// Whether there is a step to redo (observable).
    pub fn can_redo(&self) -> bool {
        let _ = self.0.0.history_version.get();
        !self.0.0.data.borrow().redo.is_empty()
    }

    fn travel(&self, back: bool) {
        let s = &self.0;
        let empty = {
            let d = s.0.data.borrow();
            if back { d.undo.is_empty() } else { d.redo.is_empty() }
        };
        if empty {
            return;
        }
        s.sync_model();
        let selection = s.current_value().selection();
        let step = {
            let mut guard = s.data();
            let d = &mut *guard;
            let now = Step { model: d.model.clone(), selection };
            let (from, to) = if back { (&mut d.undo, &mut d.redo) } else { (&mut d.redo, &mut d.undo) };
            to.push(now);
            let step = from.pop().expect("a step");
            d.restoring = true;
            d.model = step.model.clone();
            step
        };
        s.push_to_field(step.selection);
        {
            let mut d = s.data();
            d.restoring = false;
            d.last_was_typing = false;
        }
        s.history_changed();
    }

    /// The text and styles back to before the last step.
    pub fn undo(&self) {
        self.travel(true);
    }

    /// The step undone last made again.
    pub fn redo(&self) {
        self.travel(false);
    }

    /// No steps to undo or redo.
    pub fn clear(&self) {
        {
            let mut d = self.0.data();
            d.undo.clear();
            d.redo.clear();
        }
        self.0.history_changed();
    }

    /// The steps kept (100), the oldest dropped.
    pub fn limit(&self) -> i32 {
        self.0.0.data.borrow().history_limit as i32
    }

    pub fn set_limit(&self, limit: i32) {
        let mut d = self.0.data();
        d.history_limit = limit.max(1) as usize;
        while d.undo.len() > d.history_limit {
            d.undo.remove(0);
        }
    }

    /// What `changes` does, one step.
    pub fn group(&self, changes: impl FnOnce()) {
        {
            let mut d = self.0.data();
            if d.grouping == 0 {
                d.group_recorded = false;
            }
            d.grouping += 1;
        }
        changes();
        let mut d = self.0.data();
        d.grouping -= 1;
        if d.grouping == 0 {
            d.last_was_typing = false;
        }
    }
}

/// A [`RichTextState`] remembered and saved (Compose Rich Editor's `rememberRichTextState()`): its history keeping
/// `history_limit` steps, typing within `coalesce_window_ms` one step; `init` (its first content) run once, as the
/// state is made, leaving no step to undo.
///
/// Kotlin: `rememberRichTextState(historyLimit: Int = 100, coalesceWindowMs: Long = 500, init: RichTextState.() -> Unit = {})`
#[kompozable]
pub fn remember_rich_text_state(
    #[default(100)] history_limit: i32,
    #[default(500)] coalesce_window_ms: i64,
    #[default(|_: &RichTextState| {})] init: impl FnOnce(&RichTextState),
) -> RichTextState {
    remember_saveable_with(&RichTextState::saver(), move || {
        let s = RichTextState::with_history(history_limit, coalesce_window_ms);
        init(&s);
        // (its first content: no step to undo)
        s.history().clear();
        s
    })
}
