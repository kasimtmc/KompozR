//! Two panes side by side (or one over the other) with a splitter between them that the user drags to share the
//! room — a file tree and an editor, a list and its details. Compose has none; this is Compose Multiplatform's
//! SplitPane (org.jetbrains.compose.splitpane), the C++ Kompoz's port (stage 16 C2):
//!
//! ```text
//! val state = rememberSplitPaneState(initialPositionPercentage = 0.3f)
//! HorizontalSplitPane(splitPaneState = state) {
//!     first(minSize = 200.dp) { FileTree() }
//!     second(minSize = 300.dp) { Editor() }
//!     splitter {
//!         visiblePart { Box(Modifier.width(1.dp).fillMaxHeight().background(MaterialTheme.colorScheme.outlineVariant)) }
//!         handle { Box(Modifier.markAsHandle().cursorForHorizontalResize().width(9.dp).fillMaxHeight()) }
//!     }
//! }
//! ```
//!
//! The splitter's place is `position_percentage` of the way between where the first pane is at its `min_size` and
//! where the second one is at its own (0: the first at its least). Without `splitter { }` it is a 1 dp line (the
//! scheme's `outline_variant`) with a handle over it as wide as the pointer needs (8 dp for a mouse, 24 for a
//! finger). The handle (`Modifier.mark_as_handle()`) is dragged; KompozR's (the C++ Kompoz's), it also takes the
//! keyboard focus (the arrow keys along the split move it 16 dp, with Shift 64, Home and End to the ends) and is a
//! slider to accessibility services (its place, set from them). Right to left, a horizontal one has its first pane
//! at the right.

#![allow(non_snake_case, non_upper_case_globals, clippy::upper_case_acronyms)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::{Density, Dp, LayoutDirection, Offset};
use kompoz_material3::MaterialTheme;
use kompoz_runtime::{
    KompozitionLocal, KompozitionLocalProvider, MutableState, Saveable, SavedValue, kompozable, mutable_state_of,
    named, remember_saveable,
};
use kompoz_ui::input::{Key, KeyEvent, KeyEventType, PointerInputChange, PointerInputScope};
use kompoz_ui::layout::{LayoutCoordinates, Measurable, MeasureScope, measure_policy};
use kompoz_ui::media_query::{PointerPrecision, media_query};
use kompoz_ui::platform::{LocalDensity, LocalLayoutDirection, PointerIcon};
use kompoz_ui::semantics::{ProgressBarRangeInfo, SemanticsConfiguration};
use kompoz_ui::{Constraints, Layout, Modifier};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

// ---- The state ----------------------------------------------------------------------------------------------------

struct Data {
    percentage: MutableState<f32>,
    move_enabled: MutableState<bool>,
    /// Where the splitter can be, from the last layout (px along the split).
    min_position: Cell<f32>,
    max_position: Cell<f32>,
}

/// Where a split pane's splitter is, and whether the user may move it (Compose Multiplatform's `SplitPaneState`).
/// Clones are the same state.
#[derive(Clone)]
pub struct SplitPaneState {
    data: Rc<Data>,
}

impl PartialEq for SplitPaneState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
    }
}

impl SplitPaneState {
    /// A state with the splitter `initial_position_percentage` of the way (kept within 0..1).
    ///
    /// Kotlin: `SplitPaneState(initialPositionPercentage: Float, moveEnabled: Boolean)`
    pub fn new(initial_position_percentage: f32, move_enabled: bool) -> SplitPaneState {
        SplitPaneState {
            data: Rc::new(Data {
                percentage: mutable_state_of(initial_position_percentage.clamp(0.0, 1.0)),
                move_enabled: mutable_state_of(move_enabled),
                min_position: Cell::new(0.0),
                max_position: Cell::new(0.0),
            }),
        }
    }

    /// Where the splitter is, from 0 (the first pane at its `min_size`) to 1 (the second at its own). Observable.
    pub fn position_percentage(&self) -> f32 {
        self.data.percentage.get()
    }

    /// Moves the splitter there (kept within 0..1).
    pub fn set_position_percentage(&self, position_percentage: f32) {
        let at = position_percentage.clamp(0.0, 1.0);
        if self.data.percentage.peek() != at {
            self.data.percentage.set(at);
        }
    }

    /// Whether the user can move it (code still can). Observable.
    pub fn move_enabled(&self) -> bool {
        self.data.move_enabled.get()
    }

    pub fn set_move_enabled(&self, move_enabled: bool) {
        if self.data.move_enabled.peek() != move_enabled {
            self.data.move_enabled.set(move_enabled);
        }
    }

    /// Where the splitter is, px along the split from where its room begins (the last layout's room).
    fn splitter_position(&self) -> f32 {
        let (min, max) = (self.data.min_position.get(), self.data.max_position.get());
        (max - min) * self.data.percentage.peek()
    }

    /// The splitter `position` px into its room (kept within it).
    fn move_splitter_to(&self, position: f32) {
        let room = self.data.max_position.get() - self.data.min_position.get();
        if room > 0.0 {
            self.set_position_percentage(position.clamp(0.0, room) / room);
        }
    }

    /// Moves the splitter `delta` px towards the second pane (back with a negative one), within its room (Compose
    /// Multiplatform's `dispatchRawMovement`).
    pub fn dispatch_raw_movement(&self, delta: f32) {
        let (min, max) = (self.data.min_position.get(), self.data.max_position.get());
        let room = max - min;
        if room <= 0.0 {
            return;
        }
        self.set_position_percentage((room * self.data.percentage.peek() + delta).clamp(0.0, room) / room);
    }
}

/// Saved as its place and whether it moves (the C++ Kompoz's `Saver<SplitPaneState>`).
impl Saveable for SplitPaneState {
    fn save(&self) -> SavedValue {
        SavedValue::list([
            SavedValue::Double(self.data.percentage.peek() as f64),
            SavedValue::Bool(self.data.move_enabled.peek()),
        ])
    }

    fn restore(saved: &SavedValue) -> Option<SplitPaneState> {
        match saved.as_list()? {
            [SavedValue::Double(at), SavedValue::Bool(enabled)] => Some(SplitPaneState::new(*at as f32, *enabled)),
            _ => None,
        }
    }
}

/// A split pane's state, kept across compositions and saved with the app's state (Compose Multiplatform's
/// `rememberSplitPaneState`).
///
/// Kotlin: `rememberSplitPaneState(initialPositionPercentage: Float = 0f, moveEnabled: Boolean = true): SplitPaneState`
#[kompozable]
pub fn remember_split_pane_state(
    #[default(0.0)] initial_position_percentage: f32,
    #[default(true)] move_enabled: bool,
) -> SplitPaneState {
    remember_saveable(|| SplitPaneState::new(initial_position_percentage, move_enabled))
}

// ---- What a split pane's block says -------------------------------------------------------------------------------

/// Where the handle goes against the splitter's visible part (Compose Multiplatform's `SplitterHandleAlignment`):
/// before it, over it (centered), after it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SplitterHandleAlignment {
    BEFORE,
    #[default]
    ABOVE,
    AFTER,
}

#[derive(Clone)]
struct Pane {
    min_size: Dp,
    content: Rc<dyn Fn()>,
}

/// What a split pane's block is given (Compose Multiplatform's `SplitPaneScope`): its two panes and its splitter.
#[derive(Default)]
pub struct SplitPaneScope {
    first: Option<Pane>,
    second: Option<Pane>,
    splitter: SplitterScope,
}

#[named]
impl SplitPaneScope {
    /// The first pane (at the start, or above), at least `min_size` along the split.
    ///
    /// Kotlin: `first(minSize: Dp = 0.dp, content: @Kompozable () -> Unit)`
    pub fn first(&mut self, #[default(Dp(0.0))] min_size: Dp, content: impl Fn() + 'static) {
        self.first = Some(Pane { min_size, content: Rc::new(content) });
    }

    /// The second pane (at the end, or below), at least `min_size` along the split.
    ///
    /// Kotlin: `second(minSize: Dp = 0.dp, content: @Kompozable () -> Unit)`
    pub fn second(&mut self, #[default(Dp(0.0))] min_size: Dp, content: impl Fn() + 'static) {
        self.second = Some(Pane { min_size, content: Rc::new(content) });
    }

    /// The splitter's own look: what is drawn between the panes and what is dragged.
    ///
    /// Kotlin: `splitter(block: SplitterScope.() -> Unit)`
    pub fn splitter(&mut self, block: impl FnOnce(&mut SplitterScope)) {
        block(&mut self.splitter);
    }
}

/// What a splitter's block is given (Compose Multiplatform's `SplitterScope`).
#[derive(Default)]
pub struct SplitterScope {
    visible_part: Option<Rc<dyn Fn()>>,
    handle: Option<(SplitterHandleAlignment, Rc<dyn Fn()>)>,
}

#[named]
impl SplitterScope {
    /// What is drawn between the panes, taking its room along the split.
    ///
    /// Kotlin: `visiblePart(content: @Kompozable () -> Unit)`
    pub fn visible_part(&mut self, content: impl Fn() + 'static) {
        self.visible_part = Some(Rc::new(content));
    }

    /// What is dragged, over the panes (taking no room), placed against the visible part as `alignment` says: give
    /// it `Modifier.mark_as_handle()`.
    ///
    /// Kotlin: `handle(alignment: SplitterHandleAlignment = SplitterHandleAlignment.ABOVE, content: HandleScope.() -> Unit)`
    pub fn handle(
        &mut self,
        #[default(SplitterHandleAlignment::ABOVE)] alignment: SplitterHandleAlignment,
        content: impl Fn() + 'static,
    ) {
        self.handle = Some((alignment, Rc::new(content)));
    }
}

// ---- The handle ---------------------------------------------------------------------------------------------------

/// What a handle's `mark_as_handle()` moves.
#[derive(Clone)]
struct SplitPaneHandle {
    state: SplitPaneState,
    vertical: bool,
    rtl: bool,
}

impl PartialEq for SplitPaneHandle {
    fn eq(&self, other: &Self) -> bool {
        self.state == other.state && self.vertical == other.vertical && self.rtl == other.rtl
    }
}

static LocalSplitPaneHandle: KompozitionLocal<Option<SplitPaneHandle>> = KompozitionLocal::new(|| None);

/// How far an arrow key moves the splitter (dp); with Shift, four times as far.
const KEY_STEP: Dp = Dp(16.0);

/// The modifiers of a splitter's handle (Compose Multiplatform's `HandleScope.markAsHandle`) and of its cursor
/// (its `cursorForHorizontalResize`, `cursorForVerticalResize`).
#[named(trait SplitPaneModifiers)]
impl Modifier {
    /// Makes this the splitter's handle (Compose Multiplatform's `HandleScope.markAsHandle()`): dragged along the
    /// split, it moves the splitter (right to left a horizontal one's first pane is at the right: the other way);
    /// focused, the arrow keys along the split move it (Shift: four times as far), Home and End to the ends; a
    /// slider to accessibility services (a range and its setter, as Compose's sliders: Android's SeekBar). While the state's `move_enabled` is false only the slider's place is told.
    /// In a splitter's `handle { }` only (a split pane's composition local says which).
    fn mark_as_handle(self) -> Modifier {
        let Some(handle) = LocalSplitPaneHandle.current() else {
            panic!("kompoz: markAsHandle() outside a split pane's splitter {{ handle {{ … }} }}");
        };
        let SplitPaneHandle { state, vertical, rtl } = handle;
        let enabled = state.move_enabled();
        let at = state.position_percentage();
        let settable = state.clone();
        let m = self.semantics_with(false, move |c: &mut SemanticsConfiguration| {
            c.set_progress_bar_range_info(ProgressBarRangeInfo::new(at, 0.0..=1.0, 0));
            if enabled {
                let state = settable.clone();
                c.set_progress(move |to: f32| {
                    state.set_position_percentage(to);
                    true
                });
            }
        });
        if !enabled {
            return m;
        }
        let step = LocalDensity.current().to_px(KEY_STEP);
        let (dragged, keyed) = (state.clone(), state);
        // (Where the handle is in the window, as last placed: the drag follows the pointer there. A handle moving with
        // the pointer is told no move while the pointer stays where it is on it — Compose's hit path drops a move
        // whose local positions are all unchanged along it — so the splitter goes where the pointer is from where the
        // drag began, not by each move's local change, which would lose those moves.)
        let placed: Rc<RefCell<Option<LayoutCoordinates>>> = Rc::new(RefCell::new(None));
        let seen = placed.clone();
        m.on_globally_positioned(move |c: &LayoutCoordinates| *seen.borrow_mut() = Some(c.clone()))
            .pointer_input((vertical, rtl), move |s: PointerInputScope| {
                let (state, placed) = (dragged.clone(), placed.clone());
                async move {
                    let along = move |o: Offset| {
                        if vertical {
                            o.y
                        } else if rtl {
                            -o.x
                        } else {
                            o.x
                        }
                    };
                    let window = move |placed: &RefCell<Option<LayoutCoordinates>>, local: Offset| {
                        placed.borrow().as_ref().filter(|c| c.is_attached()).map_or(local, |c| c.local_to_window(local))
                    };
                    // (The pointer's place in the window and the splitter's when the drag began.)
                    let start = Rc::new(Cell::new((0.0f32, 0.0f32)));
                    let (begin, follow) = (start.clone(), start);
                    let (began, followed) = (state.clone(), state);
                    let (p1, p2) = (placed.clone(), placed);
                    s.detect_drag_gestures(move |change, _| {
                        change.consume();
                        let (pointer, splitter) = follow.get();
                        followed.move_splitter_to(splitter + along(window(&p2, change.position)) - pointer);
                    })
                    // (from where the touch slop was passed, less how far past it the first move went: as the gesture's own
                    // amounts add up)
                    .on_drag_start_with(move |_, slop: &PointerInputChange, over: Offset| {
                        begin.set((along(window(&p1, slop.position - over)), began.splitter_position()))
                    })
                    .await;
                }
            })
            .on_key_event(move |e: &KeyEvent| {
                if e.r#type != KeyEventType::KeyDown {
                    return false;
                }
                let by = if e.is_shift_pressed() { 4.0 * step } else { step };
                let (back, on) = if vertical {
                    (Key::DirectionUp, Key::DirectionDown)
                } else if rtl {
                    (Key::DirectionRight, Key::DirectionLeft)
                } else {
                    (Key::DirectionLeft, Key::DirectionRight)
                };
                match e.key {
                    k if k == back => keyed.dispatch_raw_movement(-by),
                    k if k == on => keyed.dispatch_raw_movement(by),
                    Key::MoveHome => keyed.set_position_percentage(0.0),
                    Key::MoveEnd => keyed.set_position_percentage(1.0),
                    _ => return false,
                }
                true
            })
            .focusable()
    }

    /// The horizontal resizing cursor over it (Compose Multiplatform's `cursorForHorizontalResize`).
    fn cursor_for_horizontal_resize(self) -> Modifier {
        self.pointer_hover_icon(PointerIcon::ResizeHorizontal)
    }

    /// The vertical resizing cursor over it (Compose Multiplatform's `cursorForVerticalResize`).
    fn cursor_for_vertical_resize(self) -> Modifier {
        self.pointer_hover_icon(PointerIcon::ResizeVertical)
    }
}

// ---- The split panes ----------------------------------------------------------------------------------------------

/// Two panes side by side, the first at the start, with a splitter between them the user drags (Compose
/// Multiplatform's `HorizontalSplitPane`): `content` says what goes where (`first`, `second`, `splitter`). Without a
/// state, one of its own.
///
/// Kotlin: `HorizontalSplitPane(modifier: Modifier = Modifier, splitPaneState: SplitPaneState = rememberSplitPaneState(), content: SplitPaneScope.() -> Unit)`
#[kompozable]
pub fn HorizontalSplitPane(
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] split_pane_state: Option<SplitPaneState>,
    content: impl Fn(&mut SplitPaneScope) + 'static,
) {
    split_pane(false, modifier, split_pane_state, content);
}

/// Two panes one over the other, the first above (Compose Multiplatform's `VerticalSplitPane`).
///
/// Kotlin: `VerticalSplitPane(modifier: Modifier = Modifier, splitPaneState: SplitPaneState = rememberSplitPaneState(), content: SplitPaneScope.() -> Unit)`
#[kompozable]
pub fn VerticalSplitPane(
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] split_pane_state: Option<SplitPaneState>,
    content: impl Fn(&mut SplitPaneScope) + 'static,
) {
    split_pane(true, modifier, split_pane_state, content);
}

#[kompozable]
fn split_pane(
    vertical: bool,
    modifier: Modifier,
    given: Option<SplitPaneState>,
    content: impl Fn(&mut SplitPaneScope) + 'static,
) {
    let own = remember_saveable(|| SplitPaneState::new(0.0, true));
    let state = given.unwrap_or(own);
    let mut scope = SplitPaneScope::default();
    content(&mut scope);
    let rtl = LocalLayoutDirection.current() == LayoutDirection::Rtl;
    let handle = SplitPaneHandle { state: state.clone(), vertical, rtl };
    // The default splitter: a line, and a handle over it as wide as the pointer needs.
    let fine = media_query(|m| m.pointer_precision() == PointerPrecision::Fine);
    let line = MaterialTheme::color_scheme().outline_variant;
    let visible_part: Rc<dyn Fn()> = scope.splitter.visible_part.clone().unwrap_or_else(|| {
        Rc::new(move || {
            let m = if vertical {
                Modifier.height(Dp(1.0)).fill_max_width().background(line)
            } else {
                Modifier.width(Dp(1.0)).fill_max_height().background(line)
            };
            Box(modifier = m);
        })
    });
    let reach = Dp(if fine { 8.0 } else { 24.0 });
    let (alignment, handle_content): (SplitterHandleAlignment, Rc<dyn Fn()>) =
        scope.splitter.handle.clone().unwrap_or_else(|| {
            (
                SplitterHandleAlignment::ABOVE,
                Rc::new(move || {
                    let m = if vertical {
                        Modifier.mark_as_handle().cursor_for_vertical_resize().height(reach).fill_max_width()
                    } else {
                        Modifier.mark_as_handle().cursor_for_horizontal_resize().width(reach).fill_max_height()
                    };
                    Box(modifier = m);
                }),
            )
        });
    let first_min = scope.first.as_ref().map_or(Dp(0.0), |p| p.min_size);
    let second_min = scope.second.as_ref().map_or(Dp(0.0), |p| p.min_size);
    let first = scope.first.map(|p| p.content);
    let second = scope.second.map(|p| p.content);
    let data = state.data.clone();
    Layout(
        content = || {
            Box(
                modifier = Modifier.clip_to_bounds(),
                content = || {
                    if let Some(f) = &first {
                        f()
                    }
                },
            );
            Box(content = || visible_part());
            Box(
                modifier = Modifier.clip_to_bounds(),
                content = || {
                    if let Some(s) = &second {
                        s()
                    }
                },
            );
            KompozitionLocalProvider(&[LocalSplitPaneHandle.provides(Some(handle.clone()))], || {
                Box(content = || handle_content());
            });
        },
        modifier = modifier,
        measure_policy = measure_policy(move |s: &MeasureScope, m: &[&dyn Measurable], c: Constraints| {
            split_measure(s, m, c, &data, vertical, (first_min, second_min), alignment)
        }),
    );
}

/// The panes along the split: the first up to the splitter, the splitter's visible part (its own size), the second
/// after it; the handle over them against the visible part.
fn split_measure(
    s: &MeasureScope,
    measurables: &[&dyn Measurable],
    c: Constraints,
    data: &Data,
    vertical: bool,
    (first_min, second_min): (Dp, Dp),
    alignment: SplitterHandleAlignment,
) -> kompoz_ui::MeasureResult {
    let density: Density = s.density();
    let width = if c.has_bounded_width() { c.max_width } else { c.min_width };
    let height = if c.has_bounded_height() { c.max_height } else { c.min_height };
    let (total, across) = if vertical { (height, width) } else { (width, height) };
    let fixed = |along: i32| {
        let along = along.max(0);
        if vertical { Constraints::fixed(across, along) } else { Constraints::fixed(along, across) }
    };
    let loose = || {
        if vertical { Constraints::new(across, across, 0, total) } else { Constraints::new(0, total, across, across) }
    };
    let along = |w: i32, h: i32| if vertical { h } else { w };
    let splitter = measurables[1].measure(loose());
    let splitter_size = along(splitter.width(), splitter.height()).min(total) as f32;
    // The splitter's room: from the first pane's least to the second pane's least.
    let total_f = total as f32;
    let min_position = density.to_px(first_min).min((total_f - splitter_size).max(0.0));
    let max_position = min_position.max(total_f - density.to_px(second_min) - splitter_size);
    data.min_position.set(min_position);
    data.max_position.set(max_position);
    let position = (min_position + (max_position - min_position) * data.percentage.get()).round() as i32;
    let first = measurables[0].measure(fixed(position));
    let after = position + splitter_size as i32;
    let second = measurables[2].measure(fixed(total - after));
    let handle = measurables[3].measure(loose());
    let handle_size = along(handle.width(), handle.height());
    let handle_at = match alignment {
        SplitterHandleAlignment::BEFORE => position - handle_size,
        SplitterHandleAlignment::AFTER => after,
        SplitterHandleAlignment::ABOVE => {
            (position as f32 + splitter_size / 2.0 - handle_size as f32 / 2.0).round() as i32
        }
    };
    let at = move |along: i32| if vertical { (0, along) } else { (along, 0) };
    s.layout(width, height, move |p| {
        let (x, y) = at(0);
        p.place_relative(&first, x, y);
        let (x, y) = at(position);
        p.place_relative(&splitter, x, y);
        let (x, y) = at(after);
        p.place_relative(&second, x, y);
        let (x, y) = at(handle_at);
        p.place_relative(&handle, x, y);
    })
}

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        HorizontalSplitPane, SplitPaneModifiers, SplitPaneScope, SplitPaneState, SplitterHandleAlignment,
        SplitterScope, VerticalSplitPane, remember_split_pane_state,
    };
}

// (stage 17 K10) Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;
