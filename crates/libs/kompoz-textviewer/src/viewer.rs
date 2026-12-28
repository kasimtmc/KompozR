//! The viewer: its state ([`TextViewerState`]: the document, its rows as they are found, the language, the search)
//! and the composable showing it ([`TextViewer`]).

use crate::document::{INDEX_STEP, ROWS_PER_BLOCK, TextDocument, TextMatch, search_rows};
use crate::syntax::{HighlightState, SyntaxLanguage, Token, TokenClass};
use kompoz_coroutines::{LaunchedEffect, delay_ms, with_background};
use kompoz_foundation::lazy::{LazyColumn, LazyListScope, LazyListState};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, Dp, IntOffset, TextUnit, TextUnitType};
use kompoz_material3::{LocalTextStyle, MaterialTheme, Text};
use kompoz_runtime::{MutableState, kompozable, mutable_state_of, named_args, remember, remember_keyed};
use kompoz_text::{AnnotatedString, FontFamily, Range, SpanStyle, TextAlign, TextStyle};
use kompoz_ui::platform::LocalDensity;
use kompoz_ui::text::remember_text_measurer;
use kompoz_ui::{Alignment, Modifier};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// The most matches a search keeps ([`TextViewerState::is_search_truncated`] past them).
pub const MAX_MATCHES: usize = 1_000_000;

/// Rows a search reads in one step, off the UI thread.
const SEARCH_STEP: u64 = 20_000;

/// Blocks of highlighted rows kept.
const HIGHLIGHT_CACHE: usize = 128;

/// How far back (in blocks) highlighting starts, from nothing open, where what is open before a block isn't known
/// yet: a block comment or a string longer than that is taken as closed.
const HIGHLIGHT_LOOKBACK: u64 = crate::HIGHLIGHT_LOOKBACK_BLOCKS;

/// What a search looks for.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct SearchQuery {
    text: String,
    ignore_case: bool,
}

/// What is open at each block's start, and the blocks' tokens, for a document in a language.
#[derive(Default)]
struct Highlights {
    /// What is open at block `i`'s start (block 0: nothing), where it was found from the start.
    states: Vec<Option<HighlightState>>,
    blocks: HashMap<u64, Rc<Vec<Vec<Token>>>>,
}

struct Inner {
    document: RefCell<Option<Arc<TextDocument>>>,
    /// Moves when the document or its rows change (what reads rows recomposes).
    version: MutableState<u64>,
    rows: MutableState<u64>,
    lines: MutableState<u64>,
    max_columns: MutableState<usize>,
    loading: MutableState<bool>,
    progress: MutableState<f32>,
    error: MutableState<Option<String>>,
    /// The language set; none: the document's own (its name's, its first line's).
    language: MutableState<Option<SyntaxLanguage>>,
    detected: MutableState<Option<SyntaxLanguage>>,
    highlights: RefCell<Highlights>,
    list: LazyListState,
    horizontal: ScrollState,
    query: MutableState<SearchQuery>,
    matches: RefCell<Rc<Vec<TextMatch>>>,
    match_count: MutableState<usize>,
    searching: MutableState<bool>,
    truncated: MutableState<bool>,
    current: MutableState<Option<usize>>,
    /// A character's width and the gutter's in the last layout, px (where a match scrolls sideways to).
    advance: Cell<f32>,
    gutter: Cell<f32>,
}

/// A text viewer's state (as Compose's `LazyListState` is a list's): the document shown and its rows as they are
/// found, its language, its search and where it is scrolled. Made by [`remember_text_viewer_state`] (a file) or
/// [`remember_text_viewer_state_of`] (any [`TextDocument`]); clones are the same state.
///
/// Kotlin: `TextViewerState`
#[derive(Clone)]
pub struct TextViewerState {
    inner: Rc<Inner>,
}

impl PartialEq for TextViewerState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl std::fmt::Debug for TextViewerState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextViewerState").field("rows", &self.inner.rows.peek()).finish()
    }
}

impl TextViewerState {
    /// A state without a document, scrolled by `list` (its rows) and `horizontal` (sideways, rows not wrapped).
    pub fn new(list: LazyListState, horizontal: ScrollState) -> TextViewerState {
        TextViewerState {
            inner: Rc::new(Inner {
                document: RefCell::new(None),
                version: mutable_state_of(0),
                rows: mutable_state_of(0),
                lines: mutable_state_of(0),
                max_columns: mutable_state_of(0),
                loading: mutable_state_of(false),
                progress: mutable_state_of(0.0),
                error: mutable_state_of(None),
                language: mutable_state_of(None),
                detected: mutable_state_of(None),
                highlights: RefCell::new(Highlights::default()),
                list,
                horizontal,
                query: mutable_state_of(SearchQuery::default()),
                matches: RefCell::new(Rc::new(Vec::new())),
                match_count: mutable_state_of(0),
                searching: mutable_state_of(false),
                truncated: mutable_state_of(false),
                current: mutable_state_of(None),
                advance: Cell::new(0.0),
                gutter: Cell::new(0.0),
            }),
        }
    }

    /// The document shown, if one is.
    pub fn document(&self) -> Option<Arc<TextDocument>> {
        self.inner.version.get();
        self.inner.document.borrow().clone()
    }

    /// The rows found so far (all of them once loaded).
    pub fn row_count(&self) -> u64 {
        self.inner.rows.get()
    }

    /// The lines found so far.
    pub fn line_count(&self) -> u64 {
        self.inner.lines.get()
    }

    /// Whether its rows are still being found (a big file's are shown as they are).
    pub fn is_loading(&self) -> bool {
        self.inner.loading.get()
    }

    /// How much of the document was read for its rows, 0 to 1.
    pub fn load_progress(&self) -> f32 {
        self.inner.progress.get()
    }

    /// Why the document couldn't be opened or read, if it couldn't.
    pub fn error(&self) -> Option<String> {
        self.inner.error.get()
    }

    /// The language its text is highlighted in: the one set, else the document's (by its name, else its first
    /// line); none: plain text.
    pub fn language(&self) -> Option<SyntaxLanguage> {
        self.inner.language.get().or_else(|| self.inner.detected.get())
    }

    /// Sets the language (none: the document's own again).
    pub fn set_language(&self, language: Option<SyntaxLanguage>) {
        *self.inner.highlights.borrow_mut() = Highlights::default();
        self.inner.language.set(language);
    }

    /// The list's state (where its rows are scrolled).
    pub fn list_state(&self) -> LazyListState {
        self.inner.list.clone()
    }

    /// The sideways scroll (rows not wrapped).
    pub fn horizontal_scroll_state(&self) -> ScrollState {
        self.inner.horizontal.clone()
    }

    /// Row `row` (from 0) as found so far.
    pub fn row(&self, row: u64) -> Option<crate::TextRow> {
        self.document()?.row(row)
    }

    /// The text of rows `from` to `to` (excluded), lines ended by `\n` (what copying them gives).
    pub fn text(&self, from: u64, to: u64) -> String {
        self.document().map(|d| d.text(from, to)).unwrap_or_default()
    }

    /// Opens the file at `path` and finds its rows, a piece at a time off the UI thread, until all are found (or the
    /// coroutine is cancelled): what [`remember_text_viewer_state`] runs.
    pub async fn open(&self, path: impl Into<String>) {
        let path = path.into();
        self.clear();
        self.inner.loading.set(true);
        match with_background(move || TextDocument::open(&path)).await {
            Ok(document) => self.load(Arc::new(document)).await,
            Err(e) => {
                self.inner.error.set(Some(e.to_string()));
                self.inner.loading.set(false);
            }
        }
    }

    /// Shows `document` and finds its rows, a piece at a time off the UI thread (rows found before are kept).
    pub async fn load(&self, document: Arc<TextDocument>) {
        self.clear();
        let inner = &self.inner;
        *inner.document.borrow_mut() = Some(document.clone());
        inner.detected.set(SyntaxLanguage::for_file_name(document.name()));
        inner.loading.set(true);
        self.bump();
        loop {
            let d = document.clone();
            let step = with_background(move || d.index_more(INDEX_STEP)).await;
            inner.rows.set(document.row_count());
            inner.lines.set(document.line_count());
            inner.max_columns.set(document.max_columns());
            inner.progress.set(document.index_progress());
            if inner.detected.peek().is_none()
                && let Some(first) = document.row(0)
            {
                inner.detected.set(SyntaxLanguage::for_first_line(&first.text));
            }
            self.bump();
            match step {
                Ok(true) => {}
                Ok(false) => break,
                Err(e) => {
                    inner.error.set(Some(e.to_string()));
                    break;
                }
            }
        }
        inner.loading.set(false);
    }

    fn clear(&self) {
        let inner = &self.inner;
        *inner.document.borrow_mut() = None;
        *inner.highlights.borrow_mut() = Highlights::default();
        *inner.matches.borrow_mut() = Rc::new(Vec::new());
        inner.rows.set(0);
        inner.lines.set(0);
        inner.max_columns.set(0);
        inner.progress.set(0.0);
        inner.error.set(None);
        inner.detected.set(None);
        inner.match_count.set(0);
        inner.current.set(None);
        inner.truncated.set(false);
        self.bump();
    }

    fn bump(&self) {
        let v = self.inner.version.peek();
        self.inner.version.set(v + 1);
    }

    // ---- search

    /// Searches the document for `query` (`ignore_case`: its characters' case aside), a piece at a time off the UI
    /// thread, the matches coming as they are found; an empty query clears the search.
    pub fn search(&self, query: &str, ignore_case: bool) {
        self.inner.query.set(SearchQuery { text: query.to_string(), ignore_case });
    }

    /// Clears the search.
    pub fn clear_search(&self) {
        self.search("", false);
    }

    /// What is searched for (empty: nothing).
    pub fn search_query(&self) -> String {
        self.inner.query.get().text
    }

    /// The matches found so far, in the document's order.
    pub fn matches(&self) -> Rc<Vec<TextMatch>> {
        self.inner.match_count.get();
        self.inner.matches.borrow().clone()
    }

    /// How many matches were found so far.
    pub fn match_count(&self) -> usize {
        self.inner.match_count.get()
    }

    /// Whether the search is still going.
    pub fn is_searching(&self) -> bool {
        self.inner.searching.get()
    }

    /// Whether the search stopped at [`MAX_MATCHES`].
    pub fn is_search_truncated(&self) -> bool {
        self.inner.truncated.get()
    }

    /// The match selected (its index among the matches), if one is.
    pub fn current_match_index(&self) -> Option<usize> {
        self.inner.current.get()
    }

    /// The match selected, if one is.
    pub fn current_match(&self) -> Option<TextMatch> {
        let i = self.current_match_index()?;
        self.matches().get(i).copied()
    }

    /// Selects the next match (the first after the last) and scrolls to it.
    pub async fn next_match(&self) {
        let n = self.inner.match_count.peek();
        if n == 0 {
            return;
        }
        let next = self.inner.current.peek().map_or(0, |c| (c + 1) % n);
        self.select_match(next).await;
    }

    /// Selects the match before (the last before the first) and scrolls to it.
    pub async fn previous_match(&self) {
        let n = self.inner.match_count.peek();
        if n == 0 {
            return;
        }
        let previous = self.inner.current.peek().map_or(n - 1, |c| (c + n - 1) % n);
        self.select_match(previous).await;
    }

    /// Selects match `index` and scrolls to it (where it isn't in view: its row a few from the top; sideways to it
    /// where rows aren't wrapped).
    pub async fn select_match(&self, index: usize) {
        let Some(m) = self.inner.matches.borrow().get(index).copied() else { return };
        self.inner.current.set(Some(index));
        self.scroll_to_row(m.row).await;
        let advance = self.inner.advance.get();
        let h = &self.inner.horizontal;
        if advance > 0.0 && h.max_value() > 0 {
            let column = self.row(m.row).map_or(0, |r| r.text[..m.start.min(r.text.len())].chars().count());
            let x = (column as f32 * advance) as i32;
            let view = (h.viewport_size() as f32 - self.inner.gutter.get()).max(advance) as i32;
            if x < h.value() || x + ((m.end - m.start) as f32 * advance) as i32 > h.value() + view {
                h.scroll_to((x - view / 3).max(0)).await;
            }
        }
    }

    /// Scrolls to row `row` where it isn't in view: it a few rows from the top.
    pub async fn scroll_to_row(&self, row: u64) {
        let list = &self.inner.list;
        let visible = list.layout_info().visible_items_info();
        let shown =
            visible.len() > 2 && visible.iter().skip(1).take(visible.len() - 2).any(|item| item.index() as u64 == row);
        if !shown {
            list.scroll_to_item(row.saturating_sub(3).min(i32::MAX as u64) as i32).await;
        }
    }

    /// Scrolls to line `line_number` (from 1).
    pub async fn scroll_to_line(&self, line_number: u64) {
        let Some(document) = self.document() else { return };
        let row = with_background(move || document.row_of_line(line_number)).await;
        self.inner.list.scroll_to_item(row.min(i32::MAX as u64) as i32).await;
    }

    /// Runs the search (its query's), the matches set as they are found: what [`remember_text_viewer_state`]
    /// relaunches as the query or the document changes.
    pub async fn run_search(&self) {
        let inner = &self.inner;
        let query = inner.query.peek();
        *inner.matches.borrow_mut() = Rc::new(Vec::new());
        inner.match_count.set(0);
        inner.current.set(None);
        inner.truncated.set(false);
        let Some(document) = inner.document.borrow().clone() else { return };
        if query.text.is_empty() {
            inner.searching.set(false);
            return;
        }
        inner.searching.set(true);
        let mut row = 0;
        let mut first = true;
        loop {
            let total = document.row_count();
            if row >= total {
                if !inner.loading.peek() {
                    break;
                }
                delay_ms(50).await;
                continue;
            }
            let to = (row + SEARCH_STEP).min(total);
            let left = MAX_MATCHES - inner.match_count.peek();
            let (d, q) = (document.clone(), query.clone());
            let found = with_background(move || search_rows(&d, &q.text, q.ignore_case, row, to, left)).await;
            let count = {
                let mut matches = inner.matches.borrow_mut();
                Rc::make_mut(&mut matches).extend_from_slice(&found);
                matches.len()
            };
            inner.match_count.set(count);
            if first && count > 0 {
                first = false;
                // (the first match from the top row in view)
                let top = inner.list.first_visible_item_index().max(0) as u64;
                let starting = inner.matches.borrow().iter().position(|m| m.row >= top);
                if let Some(i) = starting {
                    self.select_match(i).await;
                } else if !inner.loading.peek() && to >= total {
                    self.select_match(0).await;
                } else {
                    first = true;
                }
            }
            if count >= MAX_MATCHES {
                inner.truncated.set(true);
                break;
            }
            row = to;
        }
        if first && inner.match_count.peek() > 0 {
            self.select_match(0).await;
        }
        inner.searching.set(false);
    }

    // ---- highlighting

    /// Row `row`'s tokens in the language (none: plain text).
    fn tokens(&self, document: &TextDocument, row: u64) -> Vec<Token> {
        let Some(language) = self.language() else { return Vec::new() };
        let block = row / ROWS_PER_BLOCK as u64;
        let tokens = self.block_tokens(document, &language, block);
        tokens.get((row % ROWS_PER_BLOCK as u64) as usize).cloned().unwrap_or_default()
    }

    fn block_tokens(&self, document: &TextDocument, language: &SyntaxLanguage, block: u64) -> Rc<Vec<Vec<Token>>> {
        if let Some(t) = self.inner.highlights.borrow().blocks.get(&block) {
            return t.clone();
        }
        // (what is open at the block's start: from the last block it is known at, else from a few blocks back)
        let (mut from, mut state, mut known) = {
            let h = self.inner.highlights.borrow();
            let last_known = (0..=block.min(h.states.len() as u64))
                .rev()
                .find(|&b| b == 0 || h.states.get(b as usize).is_some_and(Option::is_some));
            match last_known {
                Some(b) if block - b <= HIGHLIGHT_LOOKBACK => {
                    (b, if b == 0 { HighlightState::Normal } else { h.states[b as usize].unwrap_or_default() }, true)
                }
                _ => (block.saturating_sub(HIGHLIGHT_LOOKBACK), HighlightState::Normal, false),
            }
        };
        let rows_per = ROWS_PER_BLOCK as u64;
        let mut result = Rc::new(Vec::new());
        while from <= block {
            let rows = document.rows(from * rows_per, (from + 1) * rows_per);
            let mut tokens = Vec::with_capacity(rows.len());
            for r in &rows {
                let (t, next) = language.highlight(&r.text, state, r.ends_line);
                tokens.push(t);
                state = next;
            }
            let complete = rows.len() == ROWS_PER_BLOCK;
            let tokens = Rc::new(tokens);
            let mut h = self.inner.highlights.borrow_mut();
            if complete {
                if known {
                    let i = from as usize + 1;
                    if h.states.len() <= i {
                        h.states.resize(i + 1, None);
                    }
                    h.states[i] = Some(state);
                }
                if h.blocks.len() >= HIGHLIGHT_CACHE {
                    h.blocks.clear();
                }
                h.blocks.insert(from, tokens.clone());
            } else {
                known = false;
            }
            if from == block {
                result = tokens;
            }
            from += 1;
        }
        result
    }

    /// A row as the viewer draws it: its text, its tokens' colors, its matches' backgrounds.
    fn annotated(&self, document: &TextDocument, row: u64, text: &str, colors: &TextViewerColors) -> AnnotatedString {
        let mut spans: Vec<Range<SpanStyle>> = Vec::new();
        for t in self.tokens(document, row) {
            let color = colors.of(t.class);
            if color != Color::Unspecified && t.end <= text.len() {
                spans.push(Range::new(SpanStyle { color, ..SpanStyle::Default }, t.start, t.end));
            }
        }
        let matches = self.matches();
        if !matches.is_empty() {
            let current = self.current_match();
            let first = matches.partition_point(|m| m.row < row);
            for m in matches[first..].iter().take_while(|m| m.row == row) {
                let background = if Some(*m) == current { colors.current_match } else { colors.search_match };
                if m.end <= text.len() {
                    spans.push(Range::new(SpanStyle { background, ..SpanStyle::Default }, m.start, m.end));
                }
            }
        }
        AnnotatedString::with_styles(text.to_string(), spans, Vec::new())
    }
}

/// A viewer's state for the file at `path`: the file opened and its rows found off the UI thread (shown as they
/// are), opened again as `path` changes; its search run as it is set ([`TextViewerState::search`]).
///
/// Kotlin: `rememberTextViewerState(path: String): TextViewerState`
#[kompozable]
pub fn remember_text_viewer_state(path: impl Into<String>) -> TextViewerState {
    let path: String = path.into();
    let state = remember_state();
    let s = state.clone();
    LaunchedEffect(path.clone(), async move { s.open(path).await });
    run_search_effect(state.clone());
    state
}

/// A viewer's state for `document` (bytes in memory, an app's own source): its rows found off the UI thread,
/// found again for another document.
///
/// Kotlin: `rememberTextViewerState(document: TextDocument): TextViewerState`
#[kompozable]
pub fn remember_text_viewer_state_of(document: Arc<TextDocument>) -> TextViewerState {
    let state = remember_state();
    let s = state.clone();
    let key = Arc::as_ptr(&document) as usize;
    LaunchedEffect(key, async move { s.load(document).await });
    run_search_effect(state.clone());
    state
}

#[kompozable]
fn remember_state() -> TextViewerState {
    let list = remember_lazy_list_state();
    let horizontal = remember_scroll_state();
    remember(move || TextViewerState::new(list, horizontal))
}

#[kompozable]
fn run_search_effect(state: TextViewerState) {
    let key = (
        state.inner.query.get(),
        state.inner.version.get() == 0,
        state.inner.document.borrow().as_ref().map(|d| Arc::as_ptr(d) as usize),
    );
    let s = state.clone();
    LaunchedEffect(key, async move { s.run_search().await });
}

/// A viewer's colors: its background, text, line numbers, each token class's, its matches' backgrounds.
///
/// Kotlin: `TextViewerColors`
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TextViewerColors {
    pub background: Color,
    pub text: Color,
    pub line_number: Color,
    pub gutter_background: Color,
    pub keyword: Color,
    pub type_name: Color,
    pub string: Color,
    pub comment: Color,
    pub number: Color,
    pub annotation: Color,
    pub search_match: Color,
    pub current_match: Color,
}

impl TextViewerColors {
    /// A token class's color (the text's own for plain text: [`Color::Unspecified`]).
    pub fn of(&self, class: TokenClass) -> Color {
        match class {
            TokenClass::Plain => Color::Unspecified,
            TokenClass::Keyword => self.keyword,
            TokenClass::Type => self.type_name,
            TokenClass::String => self.string,
            TokenClass::Comment => self.comment,
            TokenClass::Number => self.number,
            TokenClass::Annotation => self.annotation,
        }
    }
}

/// The viewer's defaults (Compose's `…Defaults` objects).
///
/// Kotlin: `TextViewerDefaults`
pub struct TextViewerDefaults;

impl TextViewerDefaults {
    /// The theme's colors: Material 3's surface, its text and line numbers, token colors for a light or a dark
    /// surface, its tertiary container behind matches, its primary container behind the selected one.
    #[track_caller]
    pub fn colors() -> TextViewerColors {
        let scheme = MaterialTheme::color_scheme();
        let dark = scheme.surface.luminance() < 0.5;
        let c = Color::from_argb;
        let (keyword, type_name, string, comment, number, annotation) = if dark {
            (c(0xFFCF8E6D), c(0xFF4EC9B0), c(0xFF6AAB73), c(0xFF7A7E85), c(0xFF2AACB8), c(0xFFB3AE60))
        } else {
            (c(0xFF0033B3), c(0xFF007A7A), c(0xFF067D17), c(0xFF8C8C8C), c(0xFF1750EB), c(0xFF9E880D))
        };
        TextViewerColors {
            background: scheme.surface,
            text: scheme.on_surface,
            line_number: scheme.on_surface_variant,
            gutter_background: scheme.surface_container_low,
            keyword,
            type_name,
            string,
            comment,
            number,
            annotation,
            search_match: named_args!(scheme.tertiary_container.copy(alpha = 0.7)),
            current_match: scheme.primary_container,
        }
    }

    /// The theme's text style in the monospace font, 13 sp.
    #[track_caller]
    pub fn text_style() -> TextStyle {
        LocalTextStyle.current().merge(TextStyle {
            font_family: Some(FontFamily::Monospace),
            font_size: TextUnit::new(13.0, TextUnitType::Sp),
            line_height: TextUnit::new(18.0, TextUnitType::Sp),
            ..TextStyle::Default
        })
    }
}

/// A text file's viewer: its rows in a lazy list (only those in view composed, the file read a block at a time —
/// a file of gigabytes as one of a few lines), its lines' numbers beside them (kept in view as it scrolls sideways),
/// its text highlighted in its language ([`TextViewerState::language`]), its search's matches marked, in a
/// monospace font. `soft_wrap`: rows wrapped to its width (else as long as they are, scrolled sideways);
/// `selectable`: its text selected and copied as a `SelectionContainer`'s; `scrollbar`: a scrollbar at its end
/// (desktop's). Without a document it is empty; [`TextViewerState::error`] says why one couldn't be read.
///
/// Kotlin: `TextViewer(state: TextViewerState, modifier: Modifier = Modifier, lineNumbers: Boolean = true, softWrap: Boolean = false, selectable: Boolean = true, scrollbar: Boolean = true, textStyle: TextStyle = TextViewerDefaults.textStyle(), colors: TextViewerColors = TextViewerDefaults.colors())`
#[allow(clippy::too_many_arguments)]
#[kompozable]
pub fn TextViewer(
    state: TextViewerState,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] line_numbers: bool,
    #[default(false)] soft_wrap: bool,
    #[default(true)] selectable: bool,
    #[default(true)] scrollbar: bool,
    #[default(None)] text_style: Option<TextStyle>,
    #[default(None)] colors: Option<TextViewerColors>,
) {
    let style = text_style.unwrap_or_else(TextViewerDefaults::text_style);
    let colors = colors.unwrap_or_else(TextViewerDefaults::colors);
    let style = style.merge(TextStyle { color: colors.text, ..TextStyle::Default });
    let density = LocalDensity.current();
    let measurer = remember_text_measurer();
    // (a character's width in the monospace font: the rows' width, the gutter's)
    let advance = remember_keyed(style.clone(), || {
        let layout = named_args!(measurer.measure("0000000000", style = style.clone()));
        layout.size.width as f32 / 10.0
    });
    let rows = state.row_count();
    let lines = state.line_count().max(1);
    let digits = lines.to_string().len().max(3);
    let pad = 8.0 * density.density;
    let gutter_px = if line_numbers { digits as f32 * advance + 2.0 * pad } else { 0.0 };
    state.inner.advance.set(advance);
    state.inner.gutter.set(gutter_px);
    let content_px = gutter_px + state.inner.max_columns.get() as f32 * advance + 2.0 * pad;
    let to_dp = |px: f32| Dp(px / density.density);
    let (gutter_dp, content_dp, pad_dp) = (to_dp(gutter_px), to_dp(content_px.ceil()), to_dp(pad));
    let version = state.inner.version.get();
    let _ = version;
    let horizontal = state.horizontal_scroll_state();
    let s = state.clone();
    let style_row = style.clone();
    let row_content = Rc::new(move |index: i32| {
        let Some(document) = s.document() else { return };
        let Some(row) = document.row(index as u64) else { return };
        let text = s.annotated(&document, index as u64, &row.text, &colors);
        let number = if row.is_continuation { String::new() } else { row.line_number.to_string() };
        let (h, style) = (horizontal.clone(), style_row.clone());
        named_args!(Row(
            modifier = if soft_wrap { Modifier.fill_max_width() } else { Modifier },
            content = move || {
                if line_numbers {
                    let h = h.clone();
                    named_args!(Box(
                        modifier = Modifier
                            .width(gutter_dp)
                            .offset_px(move |_| IntOffset::new(if soft_wrap { 0 } else { h.value() }, 0))
                            .z_index(1.0)
                            .background(colors.gutter_background),
                        content = || {
                            named_args!(Text(
                                number.clone(),
                                modifier = Modifier.fill_max_width().padding_hv(horizontal = pad_dp),
                                color = colors.line_number,
                                text_align = Some(TextAlign::End),
                                max_lines = 1,
                                soft_wrap = false,
                                style = style.clone(),
                            ));
                        },
                    ));
                }
                named_args!(Text(
                    text.clone(),
                    modifier = Modifier.padding_hv(horizontal = pad_dp),
                    soft_wrap = soft_wrap,
                    max_lines = if soft_wrap { usize::MAX } else { 1 },
                    style = style.clone(),
                ));
            },
        ));
    });
    let list_state = state.list_state();
    let list = Rc::new(move |list_modifier: Modifier| {
        let row_content = row_content.clone();
        named_args!(LazyColumn(
            modifier = list_modifier,
            state = Some(list_state.clone()),
            content = move |scope: &mut LazyListScope| {
                let row_content = row_content.clone();
                named_args!(scope.items(rows.min(i32::MAX as u64) as i32, item_content = move |i| row_content(i)));
            },
        ));
    });
    let body = {
        let list = list.clone();
        let horizontal = state.horizontal_scroll_state();
        move || {
            if soft_wrap {
                list(Modifier.fill_max_size());
            } else {
                let list = list.clone();
                named_args!(Box(
                    modifier = Modifier.fill_max_size().horizontal_scroll(&horizontal),
                    content = move || list(Modifier.fill_max_height().width(content_dp)),
                ));
            }
        }
    };
    let list_state = state.list_state();
    named_args!(Box(
        modifier = modifier.background(colors.background).clip_to_bounds(),
        content = move || {
            if selectable {
                let body = body.clone();
                named_args!(SelectionContainer(content = body));
            } else {
                body();
            }
            if scrollbar {
                let adapter = remember_scrollbar_adapter(list_state.clone());
                named_args!(VerticalScrollbar(
                    adapter,
                    modifier = Modifier.align(Alignment::CenterEnd).fill_max_height()
                ));
            }
        },
    ));
}
