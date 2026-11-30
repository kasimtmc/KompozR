//! Reorderable's `ReorderableColumn` and `ReorderableRow`: a short list that isn't lazy, laid out as a Column or a
//! Row, its order changing on the screen while an item is dragged and given to `on_settle` once it is let go.

use crate::collection::glide_state;
use crate::handle::{ItemRef, ItemState, LocalReorderableItem};
use kompoz_coroutines::{CoroutineScope, Job, remember_coroutine_scope};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Density, LayoutDirection};
use kompoz_runtime::{
    DisposableEffect, KompozitionLocal, KompozitionLocalProvider, MutableState, kompozable, mutable_state_of,
    on_dispose, remember,
};
use kompoz_ui::alignment::{HorizontalAlignment, VerticalAlignment};
use kompoz_ui::layout::{Measurable, MeasureScope, measure_policy};
use kompoz_ui::platform::LocalLayoutDirection;
use kompoz_ui::{Alignment, Constraints, Layout, MeasureResult, Modifier};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::rc::{Rc, Weak};

type Arranger = Rc<dyn Fn(&Density, i32, &[i32], &mut [i32])>;

/// An item's glide to the place it is shown at (the others' when one is dragged past them).
struct Glide {
    shown: f32,
    from: f32,
    to: f32,
    progress: MutableState<f32>,
}

/// A ReorderableColumn's or ReorderableRow's state, while one of its items is dragged.
pub(crate) struct LinearData {
    this: Weak<LinearData>,
    pub(crate) vertical: Cell<bool>,
    rtl: Cell<bool>,
    on_settle: RefCell<Rc<dyn Fn(i32, i32)>>,
    on_move: RefCell<Rc<dyn Fn()>>,
    scope: RefCell<Option<CoroutineScope>>,
    /// The child dragged; how far along the layout's axis (towards its end); where it is shown among the others.
    dragging: MutableState<i32>,
    dragged: MutableState<f32>,
    target: MutableState<i32>,
    start: Cell<f32>,
    /// Let go: gliding to its place shown (how much of the way it still has: 1 → 0).
    settling: MutableState<i32>,
    settle: MutableState<f32>,
    settle_from: Cell<f32>,
    /// Settled: the order shown goes back to the list's (now changed) at the next composition.
    reset: Cell<bool>,
    generation: MutableState<i32>,
    settler: RefCell<Option<Job>>,
    /// From the last layout: the children's sizes along the axis, the room they were arranged in, how.
    sizes: RefCell<Vec<i32>>,
    total: Cell<i32>,
    /// How the children are arranged, its space between two children (what the content's length counts).
    arranger: RefCell<Option<(Arranger, Density)>>,
    spacing: Cell<f32>,
    glides: RefCell<HashMap<usize, Glide>>,
}

impl LinearData {
    fn new() -> Rc<LinearData> {
        Rc::new_cyclic(|this| LinearData {
            this: this.clone(),
            vertical: Cell::new(true),
            rtl: Cell::new(false),
            on_settle: RefCell::new(Rc::new(|_, _| {})),
            on_move: RefCell::new(Rc::new(|| {})),
            scope: RefCell::new(None),
            dragging: mutable_state_of(-1),
            dragged: mutable_state_of(0.0),
            target: mutable_state_of(-1),
            start: Cell::new(0.0),
            settling: mutable_state_of(-1),
            settle: mutable_state_of(0.0),
            settle_from: Cell::new(0.0),
            reset: Cell::new(false),
            generation: mutable_state_of(0),
            settler: RefCell::new(None),
            sizes: RefCell::new(Vec::new()),
            total: Cell::new(0),
            arranger: RefCell::new(None),
            spacing: Cell::new(0.0),
            glides: RefCell::new(HashMap::new()),
        })
    }

    /// Where each child goes along the axis with `from` shown at `to`.
    fn positions(&self, sizes: &[i32], total: i32, from: i32, to: i32) -> Vec<i32> {
        let n = sizes.len();
        let mut order: Vec<usize> = (0..n).collect();
        if from >= 0 && (from as usize) < n && to >= 0 && (to as usize) < n {
            let moved = order.remove(from as usize);
            order.insert(to as usize, moved);
        }
        let shown: Vec<i32> = order.iter().map(|&i| sizes[i]).collect();
        let mut at = vec![0; n];
        if let Some((arrange, density)) = self.arranger.borrow().as_ref() {
            arrange(density, total, &shown, &mut at);
        }
        let mut out = vec![0; n];
        for (k, &i) in order.iter().enumerate() {
            out[i] = at[k];
        }
        out
    }

    /// A move on the screen along the layout (right to left a Row's go the other way).
    fn to_layout(&self, screen: f32) -> f32 {
        if !self.vertical.get() && self.rtl.get() { -screen } else { screen }
    }

    pub(crate) fn begin(&self, index: i32) {
        let sizes = self.sizes.borrow().clone();
        if index < 0 || index as usize >= sizes.len() || self.settling.peek() >= 0 {
            return;
        }
        self.start.set(self.positions(&sizes, self.total.get(), -1, -1)[index as usize] as f32);
        self.dragged.set(0.0);
        self.target.set(index);
        self.dragging.set(index);
    }

    pub(crate) fn drag(&self, screen_delta: f32) {
        let d = self.dragging.peek();
        if d < 0 {
            return;
        }
        let sizes = self.sizes.borrow().clone();
        let total = self.total.get();
        let du = d as usize;
        let at = (self.start.get() + self.dragged.peek() + self.to_layout(screen_delta))
            .clamp(0.0, (total - sizes[du]).max(0) as f32);
        self.dragged.set(at - self.start.get());
        // Past the middle of the next one the way it goes: shown there instead.
        let n = sizes.len() as i32;
        let mut t = self.target.peek();
        loop {
            let pos = self.positions(&sizes, total, d, t);
            let mine = pos[du] as f32;
            let neighbour = |after: bool| {
                (0..n as usize)
                    .filter(|&i| i != du && if after { pos[i] as f32 > mine } else { (pos[i] as f32) < mine })
                    .min_by_key(|&i| if after { pos[i] } else { -pos[i] })
            };
            if at > mine
                && let Some(next) = neighbour(true)
                && at + sizes[du] as f32 > pos[next] as f32 + sizes[next] as f32 / 2.0
            {
                t += 1;
                continue;
            }
            if at < mine
                && let Some(next) = neighbour(false)
                && at < pos[next] as f32 + sizes[next] as f32 / 2.0
            {
                t -= 1;
                continue;
            }
            break;
        }
        if t != self.target.peek() {
            self.target.set(t);
            let on_move = self.on_move.borrow().clone();
            on_move();
        }
    }

    pub(crate) fn end(&self) {
        let d = self.dragging.peek();
        if d < 0 {
            return;
        }
        self.settle_from.set(self.start.get() + self.dragged.peek());
        self.settling.set(d);
        self.dragging.set(-1);
        let weak = self.this.clone();
        let finish = move || {
            let Some(s) = weak.upgrade() else { return };
            let (from, to) = (s.settling.peek(), s.target.peek());
            s.reset.set(true);
            s.generation.set(s.generation.peek() + 1); // (composed again, with the list as on_settle left it)
            if from >= 0 && to >= 0 && from != to {
                let on_settle = s.on_settle.borrow().clone();
                on_settle(from, to);
            }
        };
        let Some(scope) = self.scope.borrow().clone() else {
            finish();
            return;
        };
        self.settle.set(1.0);
        let settle = self.settle.clone();
        let job = scope.launch(async move {
            glide_state(settle, 0.0).await;
            finish();
        });
        *self.settler.borrow_mut() = Some(job);
    }

    fn cancel(&self, index: i32) {
        if self.dragging.peek() == index {
            self.dragging.set(-1);
            self.target.set(-1);
        }
    }
}

#[derive(Clone)]
struct LinearRef(Rc<LinearData>);

impl PartialEq for LinearRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

static LocalReorderableLinear: KompozitionLocal<Option<LinearRef>> = KompozitionLocal::new(|| None);

/// Marks a ReorderableColumn's item, so that its layout tells the item which child it is.
#[derive(Clone)]
struct ItemMarker(Rc<ItemState>);

impl PartialEq for ItemMarker {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for ItemMarker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ReorderableItem({})", self.0.index.get())
    }
}

/// An item of a ReorderableColumn or ReorderableRow (Reorderable's `ReorderableScope.ReorderableItem`): its
/// `content` (told whether it is being dragged), dragged by a handle in it; `enabled`: whether it can be. In their
/// content only, in a key of the element's (`key(city) { ReorderableItem { … } }`: its state goes with it when the
/// list changes).
///
/// Kotlin: `ReorderableItem(modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable ReorderableCollectionItemScope.(isDragging: Boolean) -> Unit)`
#[kompozable]
pub fn ReorderableLinearItem(
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    content: impl Fn(bool) + 'static,
) {
    let Some(LinearRef(linear)) = LocalReorderableLinear.current() else {
        panic!("kompoz: ReorderableItem {{ … }} outside a ReorderableColumn's or ReorderableRow's content");
    };
    let item = remember(|| Rc::new(ItemState { index: Cell::new(-1), ..ItemState::default() }));
    *item.linear.borrow_mut() = Some(linear.clone());
    item.enabled.set(enabled);
    if item.index.get() < 0 || linear.dragging.peek() != item.index.get() {
        item.drag_handle.set(0); // (one whose gesture was cancelled)
    }
    {
        let (linear, item) = (linear.clone(), item.clone());
        DisposableEffect(Rc::as_ptr(&linear) as usize, move || on_dispose(move || linear.cancel(item.index.get())));
    }
    // (read first: its index is only known after its first layout, and the drag starting must compose it again)
    let dragging = linear.dragging.get();
    let is_dragging = item.index.get() >= 0 && dragging == item.index.get();
    let marker = ItemMarker(item.clone());
    KompozitionLocalProvider(&[LocalReorderableItem.provides(Some(ItemRef(item)))], || {
        Box(modifier = Modifier.layout_id(marker.clone()).then(modifier.clone()), content = || content(is_dragging));
    });
}

/// The children along the axis where the drag shows them, the dragged one where the finger has it (over the
/// others), the others gliding to their places.
fn linear_measure(
    s: &MeasureScope,
    measurables: &[&dyn Measurable],
    c: Constraints,
    data: &LinearData,
    vertical: bool,
    cross_align: &dyn Fn(i32, i32) -> i32,
) -> MeasureResult {
    let cross_max = if vertical { c.max_width } else { c.max_height };
    let loose = if vertical {
        Constraints::new(0, cross_max, 0, Constraints::Infinity)
    } else {
        Constraints::new(0, Constraints::Infinity, 0, cross_max)
    };
    let mut placeables = Vec::with_capacity(measurables.len());
    for (i, m) in measurables.iter().enumerate() {
        if let Some(id) = m.layout_id()
            && let Some(marker) = id.as_any().downcast_ref::<ItemMarker>()
        {
            marker.0.index.set(i as i32);
        }
        placeables.push(m.measure(loose));
    }
    let mains: Vec<i32> = placeables.iter().map(|p| if vertical { p.height() } else { p.width() }).collect();
    let crosses: Vec<i32> = placeables.iter().map(|p| if vertical { p.width() } else { p.height() }).collect();
    let n = placeables.len();
    // (the content's length, as a Column's own measure gives it: the children and the arrangement's spacing)
    let spacing = if n > 1 { (data.spacing.get() * (n - 1) as f32).round() as i32 } else { 0 };
    let content = mains.iter().sum::<i32>() + spacing;
    let cross = crosses.iter().copied().max().unwrap_or(0);
    let size = c.constrain_size(if vertical {
        kompoz_graphics::IntSize::new(cross, content)
    } else {
        kompoz_graphics::IntSize::new(content, cross)
    });
    let (main_size, cross_size) = if vertical { (size.height, size.width) } else { (size.width, size.height) };
    *data.sizes.borrow_mut() = mains.clone();
    data.total.set(main_size);
    let (d, settling, t) = (data.dragging.get(), data.settling.get(), data.target.get());
    let shown = if d >= 0 { d } else { settling };
    let pos = data.positions(&mains, main_size, shown, if shown >= 0 { t } else { -1 });
    let mut places = Vec::with_capacity(n);
    let mut glides = data.glides.borrow_mut();
    glides.retain(|&i, _| i < n);
    for i in 0..n {
        let mut main = pos[i] as f32;
        let mut z = 0.0;
        if i as i32 == d {
            main = data.start.get() + data.dragged.get();
            z = 1.0;
        } else if i as i32 == settling {
            main = pos[i] as f32 + (data.settle_from.get() - pos[i] as f32) * data.settle.get();
            z = 1.0;
        }
        let glide = glides.entry(i).or_insert_with(|| Glide {
            shown: main,
            from: main,
            to: f32::NAN,
            progress: mutable_state_of(1.0),
        });
        if i as i32 == d || i as i32 == settling || glide.to.is_nan() {
            glide.shown = main;
            glide.from = main;
            glide.to = pos[i] as f32;
        } else {
            if glide.to != pos[i] as f32 {
                glide.from = glide.shown;
                glide.to = pos[i] as f32;
                // (its progress back to 0 now: a measure again before the glide's first frame lays it out the same)
                glide.progress.set(0.0);
                let progress = glide.progress.clone();
                if let Some(scope) = data.scope.borrow().as_ref() {
                    scope.launch(glide_state(progress, 1.0));
                }
                main = glide.from;
            } else {
                let k = glide.progress.get();
                main = glide.from + (glide.to - glide.from) * k;
            }
            glide.shown = main;
        }
        let across = cross_align(crosses[i], cross_size);
        places.push((main.round() as i32, across, z));
    }
    drop(glides);
    s.layout(size.width, size.height, move |p| {
        for (placeable, (main, across, z)) in placeables.iter().zip(&places) {
            let (x, y) = if vertical { (*across, *main) } else { (*main, *across) };
            p.place_relative_at(placeable, kompoz_graphics::IntOffset::new(x, y), *z);
        }
    })
}

#[allow(clippy::too_many_arguments)]
#[kompozable]
fn reorderable_linear<T: 'static>(
    vertical: bool,
    list: Rc<Vec<T>>,
    on_settle: Rc<dyn Fn(i32, i32)>,
    modifier: Modifier,
    on_move: Rc<dyn Fn()>,
    arranger: Arranger,
    spacing: kompoz_graphics::Dp,
    cross_align: Rc<dyn Fn(i32, i32, LayoutDirection) -> i32>,
    content: Rc<dyn Fn(i32, &T, bool)>,
) {
    let data = remember(LinearData::new);
    *data.scope.borrow_mut() = Some(remember_coroutine_scope());
    data.vertical.set(vertical);
    let direction = LocalLayoutDirection.current();
    data.rtl.set(direction == LayoutDirection::Rtl);
    *data.on_settle.borrow_mut() = on_settle;
    *data.on_move.borrow_mut() = on_move;
    let density = kompoz_ui::platform::LocalDensity.current();
    data.spacing.set(density.to_px(spacing));
    *data.arranger.borrow_mut() = Some((arranger, density));
    data.generation.get(); // (composed again once an item has settled)
    if data.reset.get() {
        // The list is as on_settle left it: shown as it is.
        data.reset.set(false);
        data.settling.set(-1);
        data.target.set(-1);
        data.glides.borrow_mut().clear();
    }
    let dragging = data.dragging.get();
    let measured = data.clone();
    KompozitionLocalProvider(&[LocalReorderableLinear.provides(Some(LinearRef(data.clone())))], || {
        Layout(
            content = || {
                for (i, element) in list.iter().enumerate() {
                    content(i as i32, element, i as i32 == dragging);
                }
            },
            modifier = modifier.clone(),
            measure_policy = measure_policy(move |s: &MeasureScope, ms: &[&dyn Measurable], c: Constraints| {
                let align = cross_align.clone();
                linear_measure(s, ms, c, &measured, vertical, &move |size, space| align(size, space, direction))
            }),
        );
    });
}

/// A Column whose items the user reorders by dragging (Reorderable's `ReorderableColumn`): `content` is called for
/// each element of `list` (its index, the element, whether it is being dragged) and puts one `ReorderableItem` there,
/// in a key of the element's. While an item is dragged the others move out of its way on the screen (`on_move` at
/// each such step: a haptic tick); the list changes when it is let go, in `on_settle(from_index, to_index)`.
///
/// Kotlin: `ReorderableColumn(list: List<T>, onSettle: (fromIndex: Int, toIndex: Int) -> Unit, modifier: Modifier = Modifier, onMove: () -> Unit = {}, verticalArrangement: Arrangement.Vertical = Arrangement.Top, horizontalAlignment: Alignment.Horizontal = Alignment.Start, content: @Composable ReorderableScope.(index: Int, item: T, isDragging: Boolean) -> Unit)`
#[allow(clippy::too_many_arguments)]
#[kompozable]
pub fn ReorderableColumn<T: Clone + 'static>(
    list: Vec<T>,
    on_settle: impl Fn(i32, i32) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(|| {})] on_move: impl Fn() + 'static,
    #[default(Arrangement::Top)] vertical_arrangement: VerticalArrangement,
    #[default(Alignment::Start)] horizontal_alignment: HorizontalAlignment,
    content: impl Fn(i32, &T, bool) + 'static,
) {
    let arrangement = vertical_arrangement.clone();
    let arranger: Arranger = Rc::new(move |density: &Density, total: i32, sizes: &[i32], out: &mut [i32]| {
        arrangement.arrange(density, total, sizes, out)
    });
    let align = horizontal_alignment.clone();
    let spacing = vertical_arrangement.spacing();
    reorderable_linear(
        true,
        Rc::new(list),
        Rc::new(on_settle),
        modifier,
        Rc::new(on_move),
        arranger,
        spacing,
        Rc::new(move |size, space, direction| align.align(size, space, direction)),
        Rc::new(content),
    );
}

/// A Row whose items the user reorders by dragging (Reorderable's `ReorderableRow`): as [`ReorderableColumn`],
/// along the row (right to left, from the right).
///
/// Kotlin: `ReorderableRow(list: List<T>, onSettle: (fromIndex: Int, toIndex: Int) -> Unit, modifier: Modifier = Modifier, onMove: () -> Unit = {}, horizontalArrangement: Arrangement.Horizontal = Arrangement.Start, verticalAlignment: Alignment.Vertical = Alignment.Top, content: @Composable ReorderableScope.(index: Int, item: T, isDragging: Boolean) -> Unit)`
#[allow(clippy::too_many_arguments)]
#[kompozable]
pub fn ReorderableRow<T: Clone + 'static>(
    list: Vec<T>,
    on_settle: impl Fn(i32, i32) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(|| {})] on_move: impl Fn() + 'static,
    #[default(Arrangement::Start)] horizontal_arrangement: HorizontalArrangement,
    #[default(Alignment::Top)] vertical_alignment: VerticalAlignment,
    content: impl Fn(i32, &T, bool) + 'static,
) {
    let arrangement = horizontal_arrangement.clone();
    // (arranged left to right: placed relative, a right-to-left row is mirrored)
    let arranger: Arranger = Rc::new(move |density: &Density, total: i32, sizes: &[i32], out: &mut [i32]| {
        arrangement.arrange(density, total, sizes, LayoutDirection::Ltr, out)
    });
    let align = vertical_alignment.clone();
    let spacing = horizontal_arrangement.spacing();
    reorderable_linear(
        false,
        Rc::new(list),
        Rc::new(on_settle),
        modifier,
        Rc::new(on_move),
        arranger,
        spacing,
        Rc::new(move |size, space, _| align.align(size, space)),
        Rc::new(content),
    );
}
