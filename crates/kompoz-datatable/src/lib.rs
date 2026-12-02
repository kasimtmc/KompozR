//! A table of rows under a header of columns — orders, files, people. Compose has none; this is compose-data-table's
//! API (Sean Proctor's, after Flutter's DataTable), with what big tables need on top: rows composed as they come into
//! view, a header that stays as they scroll, columns frozen at the start as the rest scrolls sideways, columns the
//! user widens by dragging their header's edge, sorting from the header. The C++ Kompoz's port (stage 16 C2):
//!
//! ```text
//! DataTable(
//!     columns = listOf(
//!         DataColumn(width = TableColumnWidth.Fixed(64.dp)) { Text("No") },
//!         DataColumn(onSort = { index, ascending -> sortBy(index, ascending) }) { Text("Ad") },
//!         DataColumn(alignment = Alignment.End, width = TableColumnWidth.Wrap) { Text("Tutar") },
//!     ),
//!     sortColumnIndex = sortIndex, sortAscending = ascending, frozenColumns = 1,
//!     modifier = Modifier.fillMaxSize(),
//! ) {
//!     items(orders, key = { it.id }) { order ->
//!         row(selected = order.id in chosen, onClick = { toggle(order.id) }) {
//!             cell { Text("${order.no}") }
//!             cell { Text(order.customer) }
//!             cell { Text(order.total) }
//!         }
//!     }
//! }
//! ```
//!
//! The table's block is a lazy list's: `item { row { } }` adds one row (`row_item` in Rust), `items(…) { … row {
//! } }` a row for each element (keyed, as a LazyColumn's items); in a row, `cell { }` a cell for each column, in
//! order. A column is as wide as its [`TableColumnWidth`] says: `Fixed`, a `Fraction` of the table, `Wrap` (its widest
//! cell seen yet, the header's included) or a share (`Flex`) of what the others leave, no narrower than its widest cell
//! seen; dragged at its header's end edge (`resizable`), the width the user gave it.

#![allow(non_snake_case, non_upper_case_globals)]

use kompoz_foundation::lazy::{LazyColumn, LazyListScope, LazyListState};
use kompoz_foundation::prelude::*;
use kompoz_foundation::scroll::ScrollState;
use kompoz_graphics::{Color, Dp, IntOffset, LayoutDirection, Offset};
use kompoz_material_icons_core::Icons;
use kompoz_material3::{LocalTextStyle, MaterialTheme, VectorIcon};
use kompoz_runtime::{
    KompozitionLocal, KompozitionLocalProvider, MutableState, Saveable, SavedValue, key, kompozable, mutable_state_of,
    named, named_args, remember, remember_saveable,
};
use kompoz_ui::alignment::HorizontalAlignment;
use kompoz_ui::input::{PointerInputChange, PointerInputScope};
use kompoz_ui::layout::{LayoutCoordinates, Measurable, MeasureScope, measure_policy};
use kompoz_ui::media_query::{PointerPrecision, media_query};
use kompoz_ui::platform::{LocalDensity, LocalLayoutDirection, PointerIcon};
use kompoz_ui::semantics::SemanticsConfiguration;
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Constraints, Layout, MeasureResult, Modifier};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

// ---- Columns ------------------------------------------------------------------------------------------------------

/// How wide a column is (compose-data-table's `TableColumnWidth`): fixed, a share of what the others leave, as wide
/// as its widest cell, a part of the table's width.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TableColumnWidth {
    Fixed(Dp),
    Flex(f32),
    Wrap,
    Fraction(f32),
}

/// A column (compose-data-table's `DataColumn`): its header, how wide it is, where its cells' content sits, what a
/// click on its header does (sorting: told the column and the way, ascending first, then the other way), whether
/// the user may widen it.
#[derive(Clone)]
pub struct DataColumn {
    pub alignment: HorizontalAlignment,
    pub width: TableColumnWidth,
    pub on_sort: Option<Rc<dyn Fn(i32, bool)>>,
    pub resizable: bool,
    pub header: Rc<dyn Fn()>,
}

/// A column of a table (compose-data-table's `DataColumn`): `header` its header's content.
///
/// Kotlin: `DataColumn(alignment: Alignment.Horizontal = Alignment.Start, width: TableColumnWidth = TableColumnWidth.Flex(1f), onSort: ((columnIndex: Int, ascending: Boolean) -> Unit)? = null, resizable: Boolean = true, header: @Kompozable () -> Unit)`
#[named(type)]
pub fn DataColumn(
    #[default(Alignment::Start)] alignment: HorizontalAlignment,
    #[default(TableColumnWidth::Flex(1.0))] width: TableColumnWidth,
    #[default(None)] on_sort: Option<Rc<dyn Fn(i32, bool)>>,
    #[default(true)] resizable: bool,
    header: impl Fn() + 'static,
) -> DataColumn {
    DataColumn { alignment, width, on_sort, resizable, header: Rc::new(header) }
}

/// The table's measures (Material's data table's).
pub struct DataTableDefaults;

impl DataTableDefaults {
    pub const HeaderHeight: Dp = Dp(56.0);
    pub const RowHeight: Dp = Dp(52.0);
    pub const HorizontalPadding: Dp = Dp(16.0);
    /// The least a drag leaves a column.
    pub const MinColumnWidth: Dp = Dp(40.0);
}

// ---- The state ----------------------------------------------------------------------------------------------------

struct Data {
    list: LazyListState,
    horizontal: ScrollState,
    /// The widths the user dragged the columns to (dp).
    user_widths: MutableState<Vec<Option<f32>>>,
    /// From the last layout: each column's width and start (px from the table's start), and all of them.
    widths: RefCell<Vec<f32>>,
    starts: RefCell<Vec<f32>>,
    total: Cell<f32>,
    /// Each column's widest cell seen yet (its padding in), the header's apart: Wrap columns are as wide, Flex ones
    /// no narrower than their header.
    wrap: RefCell<Vec<f32>>,
    header: RefCell<Vec<f32>>,
    /// A cell wider than its column was: laid out again.
    grew: MutableState<i32>,
    /// The columns' widths changed: the rows laid out again.
    widened: MutableState<i32>,
}

/// A table's scroll positions (down its rows, along its columns) and the widths the user gave its columns. Saved
/// with the app's state. Clones are the same state.
#[derive(Clone)]
pub struct DataTableState {
    data: Rc<Data>,
}

impl PartialEq for DataTableState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
    }
}

impl Default for DataTableState {
    fn default() -> Self {
        DataTableState::new()
    }
}

impl DataTableState {
    /// A state at the table's top start, no column widened.
    ///
    /// Kotlin: `DataTableState()`
    pub fn new() -> DataTableState {
        DataTableState::with(LazyListState::new(0, 0), ScrollState::new(0), Vec::new())
    }

    fn with(list: LazyListState, horizontal: ScrollState, widths: Vec<Option<f32>>) -> DataTableState {
        DataTableState {
            data: Rc::new(Data {
                list,
                horizontal,
                user_widths: mutable_state_of(widths),
                widths: RefCell::new(Vec::new()),
                starts: RefCell::new(Vec::new()),
                total: Cell::new(0.0),
                wrap: RefCell::new(Vec::new()),
                header: RefCell::new(Vec::new()),
                grew: mutable_state_of(0),
                widened: mutable_state_of(0),
            }),
        }
    }

    /// Its rows' list state.
    pub fn list_state(&self) -> LazyListState {
        self.data.list.clone()
    }

    /// Its sideways scroll.
    pub fn horizontal_scroll(&self) -> ScrollState {
        self.data.horizontal.clone()
    }

    /// The width the user dragged column `index` to, if any. Observable.
    pub fn column_width(&self, index: i32) -> Option<Dp> {
        let widths = self.data.user_widths.get();
        usize::try_from(index).ok().and_then(|i| widths.get(i).copied().flatten()).map(Dp)
    }

    /// Sets column `index`'s width (no narrower than [`DataTableDefaults::MinColumnWidth`]).
    pub fn set_column_width(&self, index: i32, width: Dp) {
        let Ok(i) = usize::try_from(index) else { return };
        let mut widths = self.data.user_widths.peek();
        if widths.len() <= i {
            widths.resize(i + 1, None);
        }
        widths[i] = Some(width.0.max(DataTableDefaults::MinColumnWidth.0));
        self.data.user_widths.set(widths);
    }

    /// Forgets the widths the user gave the columns.
    pub fn reset_column_widths(&self) {
        self.data.user_widths.set(Vec::new());
    }
}

/// Saved as its rows' scroll, its sideways scroll and the widths the user gave (the C++ Kompoz's
/// `Saver<DataTableState>`).
impl Saveable for DataTableState {
    fn save(&self) -> SavedValue {
        SavedValue::list([
            LazyListState::saver().save(&self.data.list),
            SavedValue::Int(self.data.horizontal.value() as i64),
            SavedValue::list(
                self.data.user_widths.peek().iter().map(|w| SavedValue::Double(w.map_or(-1.0, |w| w as f64))),
            ),
        ])
    }

    fn restore(saved: &SavedValue) -> Option<DataTableState> {
        let [list, across, widths] = saved.as_list()? else { return None };
        let list = LazyListState::saver().restore(list)?;
        let SavedValue::Int(across) = across else { return None };
        let widths = widths
            .as_list()?
            .iter()
            .map(|w| match w {
                SavedValue::Double(w) => Some(if *w >= 0.0 { Some(*w as f32) } else { None }),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(DataTableState::with(list, ScrollState::new(*across as i32), widths))
    }
}

/// A table's state, kept across compositions and saved with the app's state.
///
/// Kotlin: `rememberDataTableState(): DataTableState`
#[kompozable]
pub fn remember_data_table_state() -> DataTableState {
    remember_saveable(DataTableState::new)
}

// ---- What the rows need of their table ------------------------------------------------------------------------------

struct Options {
    sort_column_index: i32,
    sort_ascending: bool,
    frozen_columns: i32,
    header_height: Dp,
    row_height: Dp,
    horizontal_padding: Dp,
    header_background_color: Option<Color>,
    background_color: Option<Color>,
}

struct TableContext {
    state: DataTableState,
    columns: Vec<DataColumn>,
    options: Options,
}

#[derive(Clone)]
struct Table(Rc<RefCell<TableContext>>);

impl PartialEq for Table {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

static LocalDataTable: KompozitionLocal<Option<Table>> = KompozitionLocal::new(|| None);

/// What a child of a row (or of the header) is, for the row's layout.
#[derive(Clone)]
enum Part {
    /// A cell, with the alignment it was given (its column's otherwise).
    Cell(Option<Rc<HorizontalAlignment>>),
    /// The backdrop under the frozen cells.
    Backdrop,
    /// A column's resize handle (the header's).
    Handle,
}

impl PartialEq for Part {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Part::Cell(a), Part::Cell(b)) => match (a.as_deref(), b.as_deref()) {
                (Some(HorizontalAlignment::Bias(a)), Some(HorizontalAlignment::Bias(b)))
                | (Some(HorizontalAlignment::Absolute(a)), Some(HorizontalAlignment::Absolute(b))) => a == b,
                (Some(HorizontalAlignment::Custom(a)), Some(HorizontalAlignment::Custom(b))) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            },
            (Part::Backdrop, Part::Backdrop) | (Part::Handle, Part::Handle) => true,
            _ => false,
        }
    }
}

impl fmt::Debug for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Part::Cell(_) => "Cell",
            Part::Backdrop => "Backdrop",
            Part::Handle => "Handle",
        })
    }
}

fn part_of(m: &dyn Measurable) -> Option<Part> {
    m.layout_id().and_then(|id| id.as_any().downcast_ref::<Part>().cloned())
}

/// The widths the columns take in `width` px.
fn lay_out_columns(d: &Data, columns: &[DataColumn], width: f32, dp: f32) {
    let n = columns.len();
    d.wrap.borrow_mut().resize(n, 0.0);
    d.header.borrow_mut().resize(n, 0.0);
    let (wrap, header) = (d.wrap.borrow().clone(), d.header.borrow().clone());
    let user = d.user_widths.get();
    let user_of = |i: usize| user.get(i).copied().flatten().map(|w| w * dp);
    let mut w = vec![0.0f32; n];
    let (mut taken, mut weights) = (0.0, 0.0);
    for (i, c) in columns.iter().enumerate() {
        w[i] = match (user_of(i), c.width) {
            (Some(u), _) => u,
            (None, TableColumnWidth::Fixed(f)) => f.0 * dp,
            (None, TableColumnWidth::Fraction(f)) => width * f,
            (None, TableColumnWidth::Wrap) => wrap[i].max(header[i]),
            (None, TableColumnWidth::Flex(weight)) => {
                weights += weight;
                continue;
            }
        };
        taken += w[i];
    }
    let left = (width - taken).max(0.0);
    for (i, c) in columns.iter().enumerate() {
        if let (TableColumnWidth::Flex(weight), None) = (c.width, user_of(i)) {
            let share = if weights > 0.0 { left * weight / weights } else { 0.0 };
            w[i] = share.max(header[i]).max(wrap[i]).max(DataTableDefaults::MinColumnWidth.0 * dp).round();
        }
    }
    let mut starts = vec![0.0f32; n];
    let mut x = 0.0;
    for i in 0..n {
        starts[i] = x;
        x += w[i];
    }
    if w != *d.widths.borrow() || starts != *d.starts.borrow() {
        *d.widths.borrow_mut() = w;
        *d.starts.borrow_mut() = starts;
        d.widened.set(d.widened.peek() + 1); // (the rows read it: measured again)
    }
    d.total.set(x);
}

/// A row's (or the header's) cells under their columns, its frozen ones (and their backdrop) where the scroll leaves
/// them, the header's resize handles at the columns' ends.
fn row_measure(
    s: &MeasureScope,
    measurables: &[&dyn Measurable],
    c: Constraints,
    table: &Table,
    min_height: Dp,
    header: bool,
) -> MeasureResult {
    let t = table.0.borrow();
    let d = &t.state.data;
    d.widened.get(); // (laid out again when the widths change)
    let n = t.columns.len();
    let frozen = t.options.frozen_columns.clamp(0, n as i32) as usize;
    let scroll = if frozen > 0 { d.horizontal.value() } else { 0 }; // (read here: only laid out again as it scrolls)
    let (widths, starts) = (d.widths.borrow().clone(), d.starts.borrow().clone());
    let width_of = |i: usize| widths.get(i).copied().unwrap_or(0.0).round() as i32;
    let start_of = |i: usize| starts.get(i).copied().unwrap_or(0.0).round() as i32;
    let mut cells = Vec::new();
    let mut handles = Vec::new();
    let mut backdrop = None;
    for m in measurables {
        match part_of(*m) {
            Some(Part::Backdrop) => backdrop = Some(*m),
            Some(Part::Handle) => handles.push(*m),
            Some(Part::Cell(alignment)) => cells.push((*m, alignment)),
            None => cells.push((*m, None)),
        }
    }
    let mut height = s.density().to_px(min_height).round() as i32;
    let mut placed = Vec::new();
    for (i, (cell, alignment)) in cells.iter().enumerate().take(n) {
        let width = width_of(i);
        let column = &t.columns[i];
        // A Wrap or Flex column's cells (and a header) tell their own widths (their intrinsic ones: a layout is
        // measured once), to learn them — a Flex one is no narrower than its widest cell: none wraps when the table
        // overflows; then each fits its column.
        let wraps = column.width == TableColumnWidth::Wrap;
        let flexes = matches!(column.width, TableColumnWidth::Flex(_));
        if wraps || flexes || header {
            let own = cell.max_intrinsic_width(Constraints::Infinity) as f32;
            let mut seen = if header { d.header.borrow_mut() } else { d.wrap.borrow_mut() };
            if seen.len() > i && own > seen[i] + 0.5 {
                seen[i] = own;
                if wraps || flexes {
                    d.grew.set(d.grew.peek() + 1);
                }
            }
        }
        let p = cell.measure(Constraints::new(0, width.max(0), 0, Constraints::Infinity));
        height = height.max(p.height());
        let align = alignment.as_deref().cloned().unwrap_or_else(|| column.alignment.clone());
        placed.push((p, align, start_of(i), width, i < frozen));
    }
    let backdrop = backdrop.map(|b| {
        let width = if frozen > 0 { start_of(frozen - 1) + width_of(frozen - 1) } else { 0 };
        b.measure(Constraints::fixed(width, (height - 1).max(0))) // (the row's divider under it shows)
    });
    let handles: Vec<_> = handles
        .iter()
        .take(n.min(widths.len()))
        .enumerate()
        .map(|(i, h)| {
            let h = h.measure(Constraints::new(0, Constraints::Infinity, height, height));
            let x = start_of(i) + width_of(i) - h.width() / 2 + if i < frozen { scroll } else { 0 };
            (h, x)
        })
        .collect();
    let total = d.total.get().round() as i32;
    let size = c.constrain_size(kompoz_graphics::IntSize::new(total, height));
    s.layout(size.width, size.height, move |p| {
        for (cell, align, start, width, fixed) in &placed {
            let x = start + align.align(cell.width(), *width, LayoutDirection::Ltr);
            let y = (height - cell.height()) / 2;
            p.place_relative_at(
                cell,
                IntOffset::new(x + if *fixed { scroll } else { 0 }, y),
                if *fixed { 2.0 } else { 0.0 },
            );
        }
        if let Some(b) = &backdrop {
            p.place_relative_at(b, IntOffset::new(scroll, 0), 1.0);
        }
        for (h, x) in &handles {
            p.place_relative_at(h, IntOffset::new(*x, 0), 3.0);
        }
    })
}

/// The line under a row (and the header).
fn divider(m: Modifier, line: Color) -> Modifier {
    m.draw_behind(move |d| {
        let size = d.size();
        named_args!(d.draw_line(
            line,
            Offset::new(0.0, size.height - 0.5),
            Offset::new(size.width, size.height - 0.5),
            stroke_width = 1.0
        ));
    })
}

/// The backdrop under a row's frozen cells: the row's own color over the table's.
#[kompozable]
fn FrozenBackdrop(under: Color, color: Color) {
    Box(modifier = Modifier.layout_id(Part::Backdrop).background(under).background(color));
}

/// The header (composed again with its table: `composed` counts the table's compositions): each column's, sorted ones with their arrow, a click sorting those with `on_sort`; a handle at each
/// resizable column's end that the user drags to widen it.
#[kompozable]
fn TableHeader(table: Table, composed: u64) {
    let _ = composed; // (the table's composition it comes from: composed again with it, its columns and sorting new)
    let scheme = MaterialTheme::color_scheme();
    let typography = MaterialTheme::typography();
    let strings = LocalStrings.current();
    let rtl = LocalLayoutDirection.current() == LayoutDirection::Rtl;
    let density = LocalDensity.current();
    let (columns, state, sort_index, ascending, header_height, padding, background, under) = {
        let t = table.0.borrow();
        let o = &t.options;
        let under = o.background_color.unwrap_or(scheme.surface);
        (
            t.columns.clone(),
            t.state.clone(),
            o.sort_column_index,
            o.sort_ascending,
            o.header_height,
            o.horizontal_padding,
            o.header_background_color.unwrap_or(under),
            under,
        )
    };
    let fine = media_query(|m| m.pointer_precision() == PointerPrecision::Fine);
    let reach = Dp(if fine { 8.0 } else { 24.0 });
    let m = divider(Modifier.background(background), scheme.outline_variant);
    let policy_table = table.clone();
    Layout(
        content = || {
            for (i, column) in columns.iter().enumerate() {
                let sorted = sort_index == i as i32;
                let description = sorted.then(|| {
                    if ascending { strings.sorted_ascending.clone() } else { strings.sorted_descending.clone() }
                });
                let mut cell = Modifier.layout_id(Part::Cell(None)).semantics_with(
                    false,
                    move |c: &mut SemanticsConfiguration| {
                        if let Some(d) = &description {
                            c.set_state_description(d.clone());
                        }
                        c.heading();
                    },
                );
                if let Some(on_sort) = column.on_sort.clone() {
                    cell = cell.clickable(move || on_sort(i as i32, if sorted { !ascending } else { true }));
                }
                let header = column.header.clone();
                let title = typography.title_small.clone();
                let arrow = scheme.on_surface_variant;
                key(&("header", i as i32), || {
                    Box(
                        modifier = cell
                            .clone()
                            .height_in_with(header_height, Dp::Unspecified)
                            .padding_hv_with(padding, Dp(0.0)),
                        content_alignment = Alignment::CenterStart,
                        content = || {
                            Row(
                                horizontal_arrangement = Arrangement::spaced_by(Dp(4.0)),
                                vertical_alignment = Alignment::CenterVertically,
                                content = || {
                                    KompozitionLocalProvider(&[LocalTextStyle.provides(title.clone())], || header());
                                    if sorted {
                                        VectorIcon(
                                            if ascending {
                                                Icons::Filled::KeyboardArrowUp()
                                            } else {
                                                Icons::Filled::KeyboardArrowDown()
                                            },
                                            None,
                                            modifier = Modifier.size(Dp(18.0)),
                                            tint = arrow,
                                        );
                                    }
                                },
                            );
                        },
                    );
                });
            }
            // The resize handles: a drag follows the pointer in the window from where it began (the handle moves
            // with the column's end under the pointer: its own moves wouldn't say how far it went).
            for (i, column) in columns.iter().enumerate() {
                let resizable = column.resizable;
                let state = state.clone();
                key(&("handle", i as i32), || {
                    if !resizable {
                        Box(modifier = Modifier.layout_id(Part::Handle).width(Dp(0.0)));
                        return;
                    }
                    let placed: Rc<RefCell<Option<LayoutCoordinates>>> = remember(|| Rc::new(RefCell::new(None)));
                    let (seen, at) = (placed.clone(), placed.clone());
                    let state = state.clone();
                    Box(modifier = Modifier
                        .layout_id(Part::Handle)
                        .width(reach)
                        .fill_max_height()
                        .pointer_hover_icon(PointerIcon::ResizeHorizontal)
                        .on_globally_positioned(move |c: &LayoutCoordinates| *seen.borrow_mut() = Some(c.clone()))
                        .pointer_input((i as i32, rtl), move |s: PointerInputScope| {
                            let (state, at) = (state.clone(), at.clone());
                            async move {
                                let window = move |at: &RefCell<Option<LayoutCoordinates>>, local: Offset| {
                                    at.borrow()
                                        .as_ref()
                                        .filter(|c| c.is_attached())
                                        .map_or(local.x, |c| c.local_to_window(local).x)
                                };
                                let start = Rc::new(Cell::new((0.0f32, 0.0f32)));
                                let (begin, follow) = (start.clone(), start);
                                let (began, followed) = (state.clone(), state);
                                let (a1, a2) = (at.clone(), at);
                                s.detect_drag_gestures(move |change, _| {
                                    change.consume();
                                    let (pointer, width) = follow.get();
                                    let moved = window(&a2, change.position) - pointer;
                                    let dp = density.density;
                                    followed
                                        .set_column_width(i as i32, Dp(width + if rtl { -moved } else { moved } / dp));
                                })
                                .on_drag_start_with(move |_, slop: &PointerInputChange, over: Offset| {
                                    let p = slop.position - over; // (as the gesture's own amounts add up)
                                    let dp = density.density;
                                    let width = began.column_width(i as i32).map_or_else(
                                        || began.data.widths.borrow().get(i).copied().unwrap_or(0.0) / dp,
                                        |w| w.0,
                                    );
                                    begin.set((window(&a1, p), width));
                                })
                                .await;
                            }
                        }));
                });
            }
            FrozenBackdrop(under, background);
        },
        modifier = m,
        measure_policy = measure_policy(move |s: &MeasureScope, ms: &[&dyn Measurable], c: Constraints| {
            row_measure(s, ms, c, &policy_table, header_height, true)
        }),
    );
}

// ---- The table ----------------------------------------------------------------------------------------------------

/// A table (compose-data-table's `DataTable`, with big tables' extras): `columns`' header above the rows `content`
/// adds to its lazy list (`item { row { … } }`, `items(…) { … row { … } }`), the header staying as they scroll; the column
/// `sort_column_index` shown sorted (its arrow, `sort_ascending` or not); the first `frozen_columns` staying as the
/// rest scrolls sideways (on `background_color`, the scheme's surface by default); rows `row_height` tall at least,
/// the header `header_height` (on `header_background_color`), the cells `horizontal_padding` in from their
/// columns' edges. Without a state, one of its own.
///
/// Kotlin: `DataTable(columns: List<DataColumn>, modifier: Modifier = Modifier, state: DataTableState = rememberDataTableState(), sortColumnIndex: Int = -1, sortAscending: Boolean = true, frozenColumns: Int = 0, headerHeight: Dp = 56.dp, rowHeight: Dp = 52.dp, horizontalPadding: Dp = 16.dp, headerBackgroundColor: Color = Color.Unspecified, backgroundColor: Color = Color.Unspecified, content: LazyListScope.() -> Unit)`
#[allow(clippy::too_many_arguments)]
#[kompozable]
pub fn DataTable(
    columns: Vec<DataColumn>,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] state: Option<DataTableState>,
    #[default(-1)] sort_column_index: i32,
    #[default(true)] sort_ascending: bool,
    #[default(0)] frozen_columns: i32,
    #[default(DataTableDefaults::HeaderHeight)] header_height: Dp,
    #[default(DataTableDefaults::RowHeight)] row_height: Dp,
    #[default(DataTableDefaults::HorizontalPadding)] horizontal_padding: Dp,
    #[default(None)] header_background_color: Option<Color>,
    #[default(None)] background_color: Option<Color>,
    content: impl Fn(&mut LazyListScope) + 'static,
) {
    let own = remember_data_table_state();
    let state = state.unwrap_or(own);
    let options = Options {
        sort_column_index,
        sort_ascending,
        frozen_columns,
        header_height,
        row_height,
        horizontal_padding,
        header_background_color,
        background_color,
    };
    let table = remember(|| {
        Table(Rc::new(RefCell::new(TableContext {
            state: state.clone(),
            columns: Vec::new(),
            options: Options { ..options },
        })))
    });
    *table.0.borrow_mut() = TableContext { state: state.clone(), columns, options };
    let surface = background_color.unwrap_or(MaterialTheme::color_scheme().surface);
    let compositions = remember(|| Rc::new(Cell::new(0u64)));
    compositions.set(compositions.get() + 1);
    let composed = compositions.get();
    let density = LocalDensity.current();
    let (outer, stack, header) = (table.clone(), table.clone(), table.clone());
    let content = Rc::new(content);
    KompozitionLocalProvider(&[LocalDataTable.provides(Some(table.clone()))], || {
        // The table's width decides its columns'; the header and the rows, as wide as those, scroll sideways together.
        Layout(
            content = || {
                Box(
                    modifier = Modifier.horizontal_scroll(&state.horizontal_scroll()),
                    content = || {
                        Layout(
                            content = || {
                                TableHeader(header.clone(), composed);
                                let content = content.clone();
                                named_args!(LazyColumn(
                                    state = Some(state.list_state()),
                                    content = move |s: &mut LazyListScope| content(s),
                                ));
                            },
                            measure_policy =
                                measure_policy(move |s: &MeasureScope, ms: &[&dyn Measurable], c: Constraints| {
                                    stack_measure(s, ms, c, &stack)
                                }),
                        );
                    },
                );
            },
            modifier = modifier.background(surface).clip_to_bounds(),
            measure_policy = measure_policy(move |s: &MeasureScope, ms: &[&dyn Measurable], c: Constraints| {
                let t = outer.0.borrow();
                let d = &t.state.data;
                d.grew.get(); // (a Wrap column widened: laid out again)
                let width = if c.has_bounded_width() { c.max_width } else { c.min_width };
                lay_out_columns(d, &t.columns, width as f32, density.density);
                let placed: Vec<_> =
                    ms.iter().map(|m| m.measure(Constraints::new(width, width, c.min_height, c.max_height))).collect();
                let height = placed.last().map_or(c.min_height, |p| p.height());
                let height = c.constrain_height(height);
                s.layout(width, height, move |p| {
                    for placeable in &placed {
                        p.place(placeable, 0, 0);
                    }
                })
            }),
        );
    });
}

/// The header above the rows, both as wide as the columns.
fn stack_measure(s: &MeasureScope, ms: &[&dyn Measurable], c: Constraints, table: &Table) -> MeasureResult {
    let t = table.0.borrow();
    let d = &t.state.data;
    d.widened.get();
    let width = (d.total.get().round() as i32).max(c.min_width);
    let bounded = c.has_bounded_height();
    let mut height = if bounded { c.max_height } else { 0 };
    let head = ms.first().map(|m| m.measure(Constraints::new(width, width, 0, Constraints::Infinity)));
    let head_height = head.as_ref().map_or(0, |h| h.height());
    let body = ms.get(1).map(|m| {
        let rest = if bounded { (height - head_height).max(0) } else { Constraints::Infinity };
        m.measure(Constraints::new(width, width, 0, rest))
    });
    if !bounded {
        height = head_height + body.as_ref().map_or(0, |b| b.height());
    }
    let size = c.constrain_size(kompoz_graphics::IntSize::new(width, height));
    s.layout(size.width, size.height, move |p| {
        if let Some(h) = &head {
            p.place_at(h, IntOffset::new(0, 0), 1.0);
        }
        if let Some(b) = &body {
            p.place_at(b, IntOffset::new(0, head_height), 0.0);
        }
    })
}

// ---- Rows and cells -----------------------------------------------------------------------------------------------

/// Rows added to a table's block (its lazy list) directly, each its own item.
pub trait DataTableRows {
    /// A row of the table as an item of its own: `item { row(…) { … } }` (Kotlin's syntax writes that: there `row`
    /// is [`data_table_row`], the composable, wherever it is called — in an item's content, as `items(…) { row { … }
    /// }` — so a block's `row` doesn't capture the block).
    ///
    /// Kotlin: `rowItem(selected: Boolean = false, onClick: (() -> Unit)? = null, content: @Kompozable () -> Unit)`
    fn row_item(&mut self, selected: bool, on_click: Option<Rc<dyn Fn()>>, content: impl Fn() + 'static);
}

impl DataTableRows for LazyListScope {
    fn row_item(&mut self, selected: bool, on_click: Option<Rc<dyn Fn()>>, content: impl Fn() + 'static) {
        let content: Rc<dyn Fn()> = Rc::new(content);
        named_args!(self.item(
            content = move || {
                let (on_click, content) = (on_click.clone(), content.clone());
                named_args!(data_table_row(selected = selected, on_click = on_click, content = move || content()));
            }
        ));
    }
}

/// A row of a table (compose-data-table's `row`), in an item's content (`items(…) { row { … } }`, `item { row { … }
/// }`): `selected` shows it so (and says so to accessibility services), `on_click` makes it clickable; `content` its
/// cells (`cell { … }`).
///
/// Kotlin: `row(selected: Boolean = false, onClick: (() -> Unit)? = null, content: @Kompozable () -> Unit)`
#[kompozable]
pub fn data_table_row(
    #[default(false)] selected: bool,
    #[default(None)] on_click: Option<Rc<dyn Fn()>>,
    content: impl Fn() + 'static,
) {
    let Some(table) = LocalDataTable.current() else {
        panic!("kompoz: row {{ … }} outside a DataTable's block");
    };
    let scheme = MaterialTheme::color_scheme();
    let (row_height, under) = {
        let t = table.0.borrow();
        (t.options.row_height, t.options.background_color.unwrap_or(scheme.surface))
    };
    let background = if selected { scheme.secondary_container } else { Color::Transparent };
    let mut m = divider(Modifier.background(background), scheme.outline_variant);
    if let Some(on_click) = on_click {
        m = m.clickable(move || on_click());
    }
    let m = m.semantics_with(true, move |c: &mut SemanticsConfiguration| c.set_selected(selected));
    let policy = table.clone();
    Layout(
        content = || {
            content();
            FrozenBackdrop(under, background);
        },
        modifier = m,
        measure_policy = measure_policy(move |s: &MeasureScope, ms: &[&dyn Measurable], c: Constraints| {
            row_measure(s, ms, c, &policy, row_height, false)
        }),
    );
}

/// A cell of a row (compose-data-table's `cell`): its content where its column says, or `alignment`.
///
/// Kotlin: `cell(alignment: Alignment.Horizontal? = null, content: @Kompozable () -> Unit)`
#[kompozable]
pub fn data_table_cell(#[default(None)] alignment: Option<HorizontalAlignment>, content: impl Fn() + 'static) {
    let padding = LocalDataTable
        .current()
        .map_or(DataTableDefaults::HorizontalPadding, |t| t.0.borrow().options.horizontal_padding);
    Box(
        modifier = Modifier.layout_id(Part::Cell(alignment.map(Rc::new))).padding_hv_with(padding, Dp(0.0)),
        content = || content(),
    );
}

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        DataColumn, DataTable, DataTableDefaults, DataTableRows, DataTableState, TableColumnWidth, data_table_cell,
        data_table_row, remember_data_table_state,
    };
}
