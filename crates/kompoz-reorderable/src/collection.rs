//! The lazy layouts' reordering (Reorderable's ReorderableLazyCollection): what is dragged, where it is drawn, which
//! item it is over, the scroll near the ends, the settling once let go; `ReorderableItem` in a lazy item.

use crate::handle::{ItemRef, ItemState, LocalReorderableItem};
use kompoz_animation::{Animatable, AnimationVector1D, Spring, SpringSpec};
use kompoz_coroutines::{CoroutineScope, Job, await_frame, remember_coroutine_scope};
use kompoz_foundation::gestures::{Orientation, ScrollableState};
use kompoz_foundation::lazy::grid::{LazyGridItemInfo, LazyGridState};
use kompoz_foundation::lazy::layout::LazyKey;
use kompoz_foundation::lazy::staggeredgrid::{LazyStaggeredGridItemInfo, LazyStaggeredGridState};
use kompoz_foundation::lazy::{LazyItemScopeModifiers, LazyListItemInfo, LazyListState};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Dp, LayoutDirection, Offset, Size};
use kompoz_runtime::{
    DisposableEffect, KompozitionLocalProvider, MutableState, kompozable, mutable_confined_state_of, mutable_state_of,
    named_args, on_dispose, remember,
};
use kompoz_ui::Modifier;
use kompoz_ui::layout::GraphicsLayerScope;
use kompoz_ui::platform::{LocalDensity, LocalLayoutDirection};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// The defaults (Reorderable's `ReorderableLazyCollectionDefaults`).
pub struct ReorderableLazyCollectionDefaults;

impl ReorderableLazyCollectionDefaults {
    /// How far from an end of the list dragging scrolls it.
    pub const ScrollThreshold: Dp = Dp(48.0);
}

/// The speed the list scrolls at when the dragged item is all the way into the threshold (dp a second).
const MAX_SCROLL_SPEED: f32 = 1200.0;

/// How an item settles into its place when let go, and the others glide out of a dragged one's way.
pub(crate) fn settle_spec() -> Arc<dyn kompoz_animation::AnimationSpec<f32>> {
    Arc::new(SpringSpec::<f32>::new(Spring::DampingRatioNoBouncy, Spring::StiffnessMediumLow, None))
}

/// Animates `state` to `to` along the settling spring, from the value it has (set at once by the caller: what is
/// laid out and drawn now says where it starts, whenever the coroutine first runs).
pub(crate) async fn glide_state(state: MutableState<f32>, to: f32) {
    let animatable = Animatable(state.peek());
    let frames = state.clone();
    let block: Box<dyn for<'a> FnMut(&'a Animatable<f32, AnimationVector1D>)> =
        Box::new(move |a: &Animatable<f32, AnimationVector1D>| frames.set(a.value()));
    named_args!(animatable.animate_to(to, animation_spec = settle_spec(), block = Some(block))).await;
    state.set(to);
}

/// An item as a reorderable collection sees it: where the layout last showed it, along the collection's offsets
/// (px from where its content starts).
#[derive(Clone)]
pub(crate) struct Place {
    index: i32,
    key: LazyKey,
    offset: Offset,
    size: Size,
}

type Move = Rc<dyn Fn(&Place, &Place) -> Option<Pin<Box<dyn Future<Output = ()>>>>>;

/// What a dragged item does, shared by the lazy lists and grids it reorders.
pub(crate) struct ReorderableData {
    this: Weak<ReorderableData>,
    // The layout's, set by the state (lazy list, grid or staggered grid).
    places: RefCell<Rc<dyn Fn() -> Vec<Place>>>,
    viewport: RefCell<Rc<dyn Fn() -> (f32, f32)>>,
    scroll_by: RefCell<Rc<dyn Fn(f32) -> f32>>,
    vertical: Cell<bool>,
    reverse: Cell<bool>,
    /// A list's item moves along it only; a grid's anywhere.
    main_axis_only: Cell<bool>,
    pub(crate) rtl: Cell<bool>,
    mover: RefCell<Option<Move>>,
    /// The threshold's padding at the start and the end (px), and the threshold.
    threshold_padding: Cell<(f32, f32)>,
    threshold: Cell<f32>,
    density: Cell<f32>,
    scope: RefCell<Option<CoroutineScope>>,
    /// The key of the item dragged; how far (in the layout's offsets); where it was when the drag began.
    pub(crate) dragging: MutableState<Option<LazyKey>>,
    dragged: MutableState<Offset>,
    start: Cell<Offset>,
    /// Let go, gliding into its place: how much of the way it still has (1 → 0), from where.
    pub(crate) settling: MutableState<Option<LazyKey>>,
    settle: MutableState<f32>,
    settle_at: Cell<Offset>,
    settler: RefCell<Option<Job>>,
    /// The keys of the ReorderableItems composed, enabled.
    pub(crate) reorderable: RefCell<HashSet<LazyKey>>,
    /// A move made: none other until the layout has shown it.
    waiting: Cell<bool>,
    moving: RefCell<Option<Job>>,
    scroller: RefCell<Option<Job>>,
    /// A drag's number: what a late callback of an older one leaves alone.
    drags: Cell<u64>,
}

impl ReorderableData {
    fn new() -> Rc<ReorderableData> {
        Rc::new_cyclic(|this| ReorderableData {
            this: this.clone(),
            places: RefCell::new(Rc::new(Vec::new)),
            viewport: RefCell::new(Rc::new(|| (0.0, 0.0))),
            scroll_by: RefCell::new(Rc::new(|_| 0.0)),
            vertical: Cell::new(true),
            reverse: Cell::new(false),
            main_axis_only: Cell::new(true),
            rtl: Cell::new(false),
            mover: RefCell::new(None),
            threshold_padding: Cell::new((0.0, 0.0)),
            threshold: Cell::new(48.0),
            density: Cell::new(1.0),
            scope: RefCell::new(None),
            dragging: mutable_confined_state_of(None),
            dragged: mutable_state_of(Offset::Zero),
            start: Cell::new(Offset::Zero),
            settling: mutable_confined_state_of(None),
            settle: mutable_state_of(0.0),
            settle_at: Cell::new(Offset::Zero),
            settler: RefCell::new(None),
            reorderable: RefCell::new(HashSet::new()),
            waiting: Cell::new(false),
            moving: RefCell::new(None),
            scroller: RefCell::new(None),
            drags: Cell::new(0),
        })
    }

    fn main(&self, o: Offset) -> f32 {
        if self.vertical.get() { o.y } else { o.x }
    }

    fn main_size(&self, s: Size) -> f32 {
        if self.vertical.get() { s.height } else { s.width }
    }

    /// A move on the screen in the layout's offsets: they go from its start (up in a reversed list, leftwards right
    /// to left); a list's along it only.
    fn to_layout(&self, screen: Offset) -> Offset {
        let (mut x, mut y) = (if self.rtl.get() { -screen.x } else { screen.x }, screen.y);
        if self.reverse.get() {
            if self.vertical.get() { y = -y } else { x = -x }
        }
        if self.main_axis_only.get() {
            if self.vertical.get() { x = 0.0 } else { y = 0.0 }
        }
        Offset::new(x, y)
    }

    fn to_screen(&self, layout: Offset) -> Offset {
        let (mut x, mut y) = (layout.x, layout.y);
        if self.reverse.get() {
            if self.vertical.get() { y = -y } else { x = -x }
        }
        if self.rtl.get() {
            x = -x;
        }
        Offset::new(x, y)
    }

    fn places(&self) -> Vec<Place> {
        let places = self.places.borrow().clone();
        places()
    }

    fn place_of(&self, key: &LazyKey) -> Option<Place> {
        self.places().into_iter().find(|p| &p.key == key)
    }

    pub(crate) fn begin(&self, key: &LazyKey) {
        let Some(at) = self.place_of(key) else { return };
        self.drags.set(self.drags.get() + 1);
        if let Some(j) = self.settler.borrow_mut().take() {
            j.cancel();
        }
        self.settling.set(None);
        self.start.set(at.offset);
        self.dragged.set(Offset::Zero);
        self.dragging.set(Some(key.clone()));
    }

    pub(crate) fn drag(&self, screen_delta: Offset) {
        if self.dragging.peek().is_none() {
            return;
        }
        let d = self.to_layout(screen_delta);
        let was = self.dragged.peek();
        self.dragged.set(Offset::new(was.x + d.x, was.y + d.y));
        self.check();
    }

    pub(crate) fn end(&self) {
        let Some(key) = self.dragging.peek() else { return };
        if let Some(j) = self.scroller.borrow_mut().take() {
            j.cancel();
        }
        let moved = self.dragged.peek();
        let start = self.start.get();
        self.settle_at.set(Offset::new(start.x + moved.x, start.y + moved.y));
        self.settling.set(Some(key));
        self.dragging.set(None);
        let Some(scope) = self.scope.borrow().clone() else {
            self.settling.set(None);
            return;
        };
        let weak = self.this.clone();
        self.settle.set(1.0);
        let settle = self.settle.clone();
        let job = scope.launch(async move {
            glide_state(settle, 0.0).await;
            if let Some(d) = weak.upgrade() {
                d.settling.set(None);
            }
        });
        *self.settler.borrow_mut() = Some(job);
    }

    /// Its item left the composition while dragged (the drag's gesture went with it).
    pub(crate) fn cancel(&self, key: &LazyKey) {
        if self.dragging.peek().as_ref() == Some(key) {
            if let Some(j) = self.scroller.borrow_mut().take() {
                j.cancel();
            }
            self.dragging.set(None);
        }
        if self.settling.peek().as_ref() == Some(key) {
            if let Some(j) = self.settler.borrow_mut().take() {
                j.cancel();
            }
            self.settling.set(None);
        }
    }

    /// How far the item is drawn from where the layout put it, px on the screen (observable: read while drawing).
    pub(crate) fn translation_of(&self, key: &LazyKey) -> Offset {
        let dragged = self.dragging.get().as_ref() == Some(key);
        let settling = !dragged && self.settling.get().as_ref() == Some(key);
        if !dragged && !settling {
            return Offset::Zero;
        }
        let Some(at) = self.place_of(key) else { return Offset::Zero }; // (read where it is drawn)
        let to = if dragged {
            let (s, m) = (self.start.get(), self.dragged.get());
            Offset::new(s.x + m.x, s.y + m.y)
        } else {
            self.settle_at.get()
        };
        let k = if dragged { 1.0 } else { self.settle.get() };
        self.to_screen(Offset::new((to.x - at.offset.x) * k, (to.y - at.offset.y) * k))
    }

    /// The scroll's speed near an end (px a second, negative: backwards).
    fn auto_scroll_speed(&self, item: &Place) -> f32 {
        let threshold = self.threshold.get();
        if threshold <= 0.0 {
            return 0.0;
        }
        let (view_start, view_end) = (self.viewport.borrow().clone())();
        let moved = self.dragged.peek();
        let at = self.main(self.start.get()) + self.main(moved);
        let size = self.main_size(item.size);
        let (mut pad_start, mut pad_end) = self.threshold_padding.get();
        if self.reverse.get() {
            std::mem::swap(&mut pad_start, &mut pad_end);
        }
        let zone_start = view_start + pad_start + threshold;
        let zone_end = view_end - pad_end - threshold;
        let way = self.main(moved);
        let max = MAX_SCROLL_SPEED * self.density.get();
        if way > 0.0 && at + size > zone_end {
            max * ((at + size - zone_end) / threshold).min(1.0)
        } else if way < 0.0 && at < zone_start {
            -max * ((zone_start - at) / threshold).min(1.0)
        } else {
            0.0
        }
    }

    fn start_scroller(&self) {
        if self.scroller.borrow().as_ref().is_some_and(|j| j.is_active()) {
            return;
        }
        let Some(scope) = self.scope.borrow().clone() else { return };
        let weak = self.this.clone();
        let job = scope.launch(async move {
            let mut last = await_frame().await;
            loop {
                let now = await_frame().await;
                let Some(d) = weak.upgrade() else { return };
                let Some(key) = d.dragging.peek() else { return };
                let speed = d.place_of(&key).map_or(0.0, |item| d.auto_scroll_speed(&item));
                if speed == 0.0 {
                    return;
                }
                let scroll = d.scroll_by.borrow().clone();
                let used = scroll(speed * (now - last) as f32 / 1e9);
                last = now;
                d.check();
                if used == 0.0 {
                    return; // at the end
                }
            }
        });
        *self.scroller.borrow_mut() = Some(job);
    }

    /// Whether the dragged item is over another one to move to, and the scroll near an end.
    fn check(&self) {
        let Some(key) = self.dragging.peek() else { return };
        let all = self.places();
        let Some(cur) = all.iter().find(|p| p.key == key).cloned() else { return };
        if self.auto_scroll_speed(&cur) != 0.0 {
            self.start_scroller();
        }
        if self.waiting.get() || self.moving.borrow().as_ref().is_some_and(|j| j.is_active()) {
            return;
        }
        let Some(mover) = self.mover.borrow().clone() else { return };
        let (start, moved) = (self.start.get(), self.dragged.peek());
        let at = Offset::new(start.x + moved.x, start.y + moved.y);
        let reorderable = self.reorderable.borrow();
        let movable = |p: &Place| p.key != key && reorderable.contains(&p.key);
        let mut target: Option<&Place> = None;
        if self.main_axis_only.get() {
            // Along a list: past the middle of the next item the way it goes (the farthest one passed).
            let (lead, size) = (self.main(at), self.main_size(cur.size));
            let way = lead - self.main(cur.offset);
            for p in all.iter().filter(|p| movable(p)) {
                let middle = self.main(p.offset) + self.main_size(p.size) / 2.0;
                if way > 0.0 && p.index > cur.index && lead + size > middle && target.is_none_or(|t| p.index > t.index)
                {
                    target = Some(p);
                }
                if way < 0.0 && p.index < cur.index && lead < middle && target.is_none_or(|t| p.index < t.index) {
                    target = Some(p);
                }
            }
        } else {
            // In a grid: the item under its middle.
            let middle = Offset::new(at.x + cur.size.width / 2.0, at.y + cur.size.height / 2.0);
            for p in all.iter().filter(|p| movable(p)) {
                if middle.x >= p.offset.x
                    && middle.x < p.offset.x + p.size.width
                    && middle.y >= p.offset.y
                    && middle.y < p.offset.y + p.size.height
                {
                    target = Some(p);
                }
            }
        }
        let Some(target) = target.cloned() else { return };
        drop(reorderable);
        // One move at a time: the next is looked for once the layout has shown this one (a frame later), or once
        // the user's coroutine has done it.
        self.waiting.set(true);
        let work = mover(&cur, &target);
        let Some(scope) = self.scope.borrow().clone() else {
            self.waiting.set(false);
            return;
        };
        let (weak, drag) = (self.this.clone(), self.drags.get());
        let job = scope.launch(async move {
            if let Some(work) = work {
                work.await;
            }
            await_frame().await;
            let Some(d) = weak.upgrade() else { return };
            d.waiting.set(false);
            if d.drags.get() == drag {
                d.check();
            }
        });
        *self.moving.borrow_mut() = Some(job);
    }
}

// ---- The states ----------------------------------------------------------------------------------------------------

/// A reorderable lazy layout's state: what is being dragged (Reorderable's `ReorderableLazyCollectionState`). Made by
/// [`remember_reorderable_lazy_list_state`] and the grids' versions. Clones are the same state.
#[derive(Clone)]
pub struct ReorderableLazyCollectionState {
    pub(crate) data: Rc<ReorderableData>,
}

impl PartialEq for ReorderableLazyCollectionState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
    }
}

impl ReorderableLazyCollectionState {
    /// Whether an item is being dragged (not while it settles after it was let go). Observable.
    pub fn is_any_item_dragging(&self) -> bool {
        self.data.dragging.get().is_some()
    }
}

/// A reorderable lazy list's state (Reorderable's `ReorderableLazyListState`).
pub type ReorderableLazyListState = ReorderableLazyCollectionState;
/// A reorderable lazy grid's state (Reorderable's `ReorderableLazyGridState`).
pub type ReorderableLazyGridState = ReorderableLazyCollectionState;
/// A reorderable lazy staggered grid's state (Reorderable's `ReorderableLazyStaggeredGridState`).
pub type ReorderableLazyStaggeredGridState = ReorderableLazyCollectionState;

/// The state's data, kept across compositions, given this composition's scope, density, threshold and mover.
#[track_caller]
fn remember_data(scroll_threshold_padding: &PaddingValues, scroll_threshold: Dp, mover: Move) -> Rc<ReorderableData> {
    let data = remember(ReorderableData::new);
    *data.scope.borrow_mut() = Some(remember_coroutine_scope());
    let density = LocalDensity.current();
    let direction = LocalLayoutDirection.current();
    data.density.set(density.density);
    data.threshold.set(density.to_px(scroll_threshold));
    let (top, bottom) =
        (scroll_threshold_padding.calculate_top_padding(), scroll_threshold_padding.calculate_bottom_padding());
    let (start, end) = (
        scroll_threshold_padding.calculate_start_padding(direction),
        scroll_threshold_padding.calculate_end_padding(direction),
    );
    data.threshold_padding.set(if data.vertical.get() {
        (density.to_px(top), density.to_px(bottom))
    } else {
        (density.to_px(start), density.to_px(end))
    });
    *data.mover.borrow_mut() = Some(mover);
    data
}

fn boxed<F: Future<Output = ()> + 'static>(f: F) -> Option<Pin<Box<dyn Future<Output = ()>>>> {
    Some(Box::pin(f))
}

/// A lazy list's reorderable state (Reorderable's `rememberReorderableLazyListState`): `on_move(from, to)` is called
/// each time the dragged item passes over another reorderable item, with the two items as the list last showed
/// them — move yours there (the others glide: `animateItem`); a suspending one is awaited before the next move.
/// Dragged within `scroll_threshold` of an end (past `scroll_threshold_padding`) the list scrolls.
///
/// Kotlin: `rememberReorderableLazyListState(lazyListState: LazyListState, scrollThresholdPadding: PaddingValues = PaddingValues(0.dp), scrollThreshold: Dp = ReorderableLazyCollectionDefaults.ScrollThreshold, onMove: suspend CoroutineScope.(from: LazyListItemInfo, to: LazyListItemInfo) -> Unit): ReorderableLazyListState`
#[kompozable]
pub fn remember_reorderable_lazy_list_state<Fut: Future<Output = ()> + 'static>(
    lazy_list_state: LazyListState,
    #[default(PaddingValues::Zero)] scroll_threshold_padding: PaddingValues,
    #[default(ReorderableLazyCollectionDefaults::ScrollThreshold)] scroll_threshold: Dp,
    on_move: impl Fn(LazyListItemInfo, LazyListItemInfo) -> Fut + 'static,
) -> ReorderableLazyListState {
    let list = lazy_list_state.clone();
    let mover: Move = Rc::new(move |from: &Place, to: &Place| {
        let info = list.layout_info().visible_items_info();
        let a = info.iter().find(|i| i.key() == from.key)?.clone();
        let b = info.iter().find(|i| i.key() == to.key)?.clone();
        boxed(on_move(a, b))
    });
    let data = remember_data(&scroll_threshold_padding, scroll_threshold, mover);
    let (list, d) = (lazy_list_state.clone(), Rc::downgrade(&data));
    *data.places.borrow_mut() = Rc::new(move || {
        let info = list.layout_info();
        let Some(d) = d.upgrade() else { return Vec::new() };
        let vertical = info.orientation() == Orientation::Vertical;
        d.vertical.set(vertical);
        d.reverse.set(info.reverse_layout());
        let viewport = info.viewport_size();
        info.visible_items_info()
            .iter()
            .map(|i| Place {
                index: i.index(),
                key: i.key(),
                offset: if vertical {
                    Offset::new(0.0, i.offset() as f32)
                } else {
                    Offset::new(i.offset() as f32, 0.0)
                },
                size: if vertical {
                    Size::new(viewport.width as f32, i.size() as f32)
                } else {
                    Size::new(i.size() as f32, viewport.height as f32)
                },
            })
            .collect()
    });
    let list = lazy_list_state.clone();
    *data.viewport.borrow_mut() = Rc::new(move || {
        let info = list.layout_info();
        (info.viewport_start_offset() as f32, info.viewport_end_offset() as f32)
    });
    let (list, d) = (lazy_list_state, Rc::downgrade(&data));
    *data.scroll_by.borrow_mut() = Rc::new(move |delta| {
        let reverse = d.upgrade().is_some_and(|d| d.reverse.get());
        let sign = if reverse { -1.0 } else { 1.0 };
        list.dispatch_raw_delta(delta * sign) * sign
    });
    data.main_axis_only.set(true);
    ReorderableLazyCollectionState { data }
}

/// The places of a grid's visible items (both axes).
fn grid_places(items: impl Iterator<Item = (i32, LazyKey, Offset, Size)>) -> Vec<Place> {
    items.map(|(index, key, offset, size)| Place { index, key, offset, size }).collect()
}

/// A lazy grid's reorderable state (Reorderable's `rememberReorderableLazyGridState`): as the list's, the dragged
/// cell going anywhere (the cell under its middle is where it moves).
///
/// Kotlin: `rememberReorderableLazyGridState(lazyGridState: LazyGridState, scrollThresholdPadding: PaddingValues = PaddingValues(0.dp), scrollThreshold: Dp = ReorderableLazyCollectionDefaults.ScrollThreshold, onMove: suspend CoroutineScope.(from: LazyGridItemInfo, to: LazyGridItemInfo) -> Unit): ReorderableLazyGridState`
#[kompozable]
pub fn remember_reorderable_lazy_grid_state<Fut: Future<Output = ()> + 'static>(
    lazy_grid_state: LazyGridState,
    #[default(PaddingValues::Zero)] scroll_threshold_padding: PaddingValues,
    #[default(ReorderableLazyCollectionDefaults::ScrollThreshold)] scroll_threshold: Dp,
    on_move: impl Fn(LazyGridItemInfo, LazyGridItemInfo) -> Fut + 'static,
) -> ReorderableLazyGridState {
    let grid = lazy_grid_state.clone();
    let mover: Move = Rc::new(move |from: &Place, to: &Place| {
        let info = grid.layout_info().visible_items_info();
        let a = info.iter().find(|i| i.key() == from.key)?.clone();
        let b = info.iter().find(|i| i.key() == to.key)?.clone();
        boxed(on_move(a, b))
    });
    let data = remember_data(&scroll_threshold_padding, scroll_threshold, mover);
    let (grid, d) = (lazy_grid_state.clone(), Rc::downgrade(&data));
    *data.places.borrow_mut() = Rc::new(move || {
        let info = grid.layout_info();
        if let Some(d) = d.upgrade() {
            d.vertical.set(info.orientation() == Orientation::Vertical);
            d.reverse.set(false);
        }
        grid_places(info.visible_items_info().iter().map(|i| {
            let (o, s) = (i.offset(), i.size());
            (i.index(), i.key(), Offset::new(o.x as f32, o.y as f32), Size::new(s.width as f32, s.height as f32))
        }))
    });
    let grid = lazy_grid_state.clone();
    *data.viewport.borrow_mut() = Rc::new(move || {
        let info = grid.layout_info();
        (info.viewport_start_offset() as f32, info.viewport_end_offset() as f32)
    });
    let grid = lazy_grid_state;
    *data.scroll_by.borrow_mut() = Rc::new(move |delta| grid.dispatch_raw_delta(delta));
    data.main_axis_only.set(false);
    ReorderableLazyCollectionState { data }
}

/// A lazy staggered grid's reorderable state (Reorderable's `rememberReorderableLazyStaggeredGridState`).
///
/// Kotlin: `rememberReorderableLazyStaggeredGridState(lazyStaggeredGridState: LazyStaggeredGridState, scrollThresholdPadding: PaddingValues = PaddingValues(0.dp), scrollThreshold: Dp = ReorderableLazyCollectionDefaults.ScrollThreshold, onMove: suspend CoroutineScope.(from: LazyStaggeredGridItemInfo, to: LazyStaggeredGridItemInfo) -> Unit): ReorderableLazyStaggeredGridState`
#[kompozable]
pub fn remember_reorderable_lazy_staggered_grid_state<Fut: Future<Output = ()> + 'static>(
    lazy_staggered_grid_state: LazyStaggeredGridState,
    #[default(PaddingValues::Zero)] scroll_threshold_padding: PaddingValues,
    #[default(ReorderableLazyCollectionDefaults::ScrollThreshold)] scroll_threshold: Dp,
    on_move: impl Fn(LazyStaggeredGridItemInfo, LazyStaggeredGridItemInfo) -> Fut + 'static,
) -> ReorderableLazyStaggeredGridState {
    let grid = lazy_staggered_grid_state.clone();
    let mover: Move = Rc::new(move |from: &Place, to: &Place| {
        let info = grid.layout_info().visible_items_info();
        let a = info.iter().find(|i| i.key() == from.key)?.clone();
        let b = info.iter().find(|i| i.key() == to.key)?.clone();
        boxed(on_move(a, b))
    });
    let data = remember_data(&scroll_threshold_padding, scroll_threshold, mover);
    let (grid, d) = (lazy_staggered_grid_state.clone(), Rc::downgrade(&data));
    *data.places.borrow_mut() = Rc::new(move || {
        let info = grid.layout_info();
        if let Some(d) = d.upgrade() {
            d.vertical.set(info.orientation() == Orientation::Vertical);
            d.reverse.set(false);
        }
        grid_places(info.visible_items_info().iter().map(|i| {
            let (o, s) = (i.offset(), i.size());
            (i.index(), i.key(), Offset::new(o.x as f32, o.y as f32), Size::new(s.width as f32, s.height as f32))
        }))
    });
    let grid = lazy_staggered_grid_state.clone();
    *data.viewport.borrow_mut() = Rc::new(move || {
        let info = grid.layout_info();
        (info.viewport_start_offset() as f32, info.viewport_end_offset() as f32)
    });
    let grid = lazy_staggered_grid_state;
    *data.scroll_by.borrow_mut() = Rc::new(move |delta| grid.dispatch_raw_delta(delta));
    data.main_axis_only.set(false);
    ReorderableLazyCollectionState { data }
}

// ---- ReorderableItem ----------------------------------------------------------------------------------------------

/// An item of a reorderable lazy layout (Reorderable's `LazyItemScope.ReorderableItem`), in the lazy item of `key`:
/// its `content` (told whether it is being dragged), dragged by a handle in it (`Modifier.draggable_handle()`,
/// `long_press_draggable_handle()`), drawn over the others where the finger has it while dragged; otherwise it
/// glides to its new place as `animate_item_modifier` says (`Modifier.animateItem()` unless given). `enabled`:
/// whether it can be dragged and moved over.
///
/// Kotlin: `ReorderableItem(state: ReorderableLazyListState, key: Any, modifier: Modifier = Modifier, enabled: Boolean = true, animateItemModifier: Modifier = Modifier.animateItem(), content: @Kompozable ReorderableCollectionItemScope.(isDragging: Boolean) -> Unit)`
#[kompozable]
pub fn ReorderableItem(
    state: ReorderableLazyCollectionState,
    key: impl Into<LazyKey>,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(None)] animate_item_modifier: Option<Modifier>,
    content: impl Fn(bool) + 'static,
) {
    let key: LazyKey = key;
    let data = state.data.clone();
    data.rtl.set(LocalLayoutDirection.current() == LayoutDirection::Rtl);
    let item = remember(|| Rc::new(ItemState::default()));
    *item.collection.borrow_mut() = Some(data.clone());
    *item.key.borrow_mut() = Some(key.clone());
    item.enabled.set(enabled);
    if data.dragging.peek().as_ref() != Some(&key) {
        item.drag_handle.set(0); // (one whose gesture was cancelled)
    }
    {
        let (data, key) = (data.clone(), key.clone());
        DisposableEffect((key.clone(), enabled, Rc::as_ptr(&data) as usize), move || {
            if enabled {
                data.reorderable.borrow_mut().insert(key.clone());
            }
            on_dispose(move || {
                data.reorderable.borrow_mut().remove(&key);
                data.cancel(&key); // (the drag's gesture went with it)
            })
        });
    }
    let is_dragging = data.dragging.get().as_ref() == Some(&key);
    let settling = data.settling.get().as_ref() == Some(&key);
    let m = if is_dragging || settling {
        // Over the others, where the finger has it (drawn there: the layout keeps its place).
        let (data, key) = (data.clone(), key.clone());
        Modifier.z_index(1.0).graphics_layer_block(move |layer: &mut GraphicsLayerScope| {
            let t = data.translation_of(&key);
            layer.translation_x = t.x;
            layer.translation_y = t.y;
        })
    } else {
        animate_item_modifier.unwrap_or_else(|| Modifier.animate_item())
    };
    KompozitionLocalProvider(&[LocalReorderableItem.provides(Some(ItemRef(item)))], || {
        Box(modifier = m.then(modifier.clone()), content = || content(is_dragging));
    });
}
