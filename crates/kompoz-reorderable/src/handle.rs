//! The handles (Reorderable's `ReorderableCollectionItemScope.draggableHandle` and `longPressDraggableHandle`): what
//! starts, follows and ends an item's drag, in a `ReorderableItem`'s content.

use crate::collection::ReorderableData;
use crate::linear::LinearData;
use kompoz_foundation::gestures::PointerInputScopeGestures as _;
use kompoz_foundation::interaction::{DragInteraction, MutableInteractionSource};
use kompoz_foundation::lazy::layout::LazyKey;
use kompoz_graphics::Offset;
use kompoz_runtime::{KompozitionLocal, named};
use kompoz_ui::Modifier;
use kompoz_ui::input::PointerInputScope;
use kompoz_ui::layout::LayoutCoordinates;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How a handle starts its drag (Reorderable's `DragGestureDetector`): pressed and moved past the touch slop, or
/// held still for the long press timeout first.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum DragGestureDetector {
    #[default]
    Press,
    LongPress,
}

/// A `ReorderableItem`'s, for the handles in its content.
#[derive(Default)]
pub(crate) struct ItemState {
    /// A lazy layout's; none for a ReorderableColumn's.
    pub(crate) collection: RefCell<Option<Rc<ReorderableData>>>,
    /// A ReorderableColumn's or Row's.
    pub(crate) linear: RefCell<Option<Rc<LinearData>>>,
    /// A lazy layout's item's key.
    pub(crate) key: RefCell<Option<LazyKey>>,
    /// A ReorderableColumn's item's index (which child it is, from its last layout).
    pub(crate) index: Cell<i32>,
    pub(crate) enabled: Cell<bool>,
    /// The handle's callbacks, as last composed.
    pub(crate) on_drag_started: RefCell<Option<Rc<dyn Fn(Offset)>>>,
    pub(crate) on_drag_stopped: RefCell<Option<Rc<dyn Fn()>>>,
    /// The handle dragging it (of two, the one that started first); 0: none.
    pub(crate) drag_handle: Cell<usize>,
}

/// The item a handle is in.
#[derive(Clone)]
pub(crate) struct ItemRef(pub(crate) Rc<ItemState>);

impl PartialEq for ItemRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

pub(crate) static LocalReorderableItem: KompozitionLocal<Option<ItemRef>> = KompozitionLocal::new(|| None);

/// A handle's number (what says which handle drags an item).
static NEXT_HANDLE: AtomicUsize = AtomicUsize::new(1);

impl ItemState {
    fn begin(&self, at: Offset) {
        if let Some(c) = self.collection.borrow().clone()
            && let Some(key) = self.key.borrow().clone()
        {
            c.begin(&key);
        }
        if let Some(l) = self.linear.borrow().clone() {
            l.begin(self.index.get());
        }
        let started = self.on_drag_started.borrow().clone();
        if let Some(f) = started {
            f(at);
        }
    }

    fn drag(&self, by: Offset) {
        if let Some(c) = self.collection.borrow().clone() {
            c.drag(by);
        }
        if let Some(l) = self.linear.borrow().clone() {
            l.drag(if l.vertical.get() { by.y } else { by.x });
        }
    }

    fn end(&self) {
        if let Some(c) = self.collection.borrow().clone() {
            c.end();
        }
        if let Some(l) = self.linear.borrow().clone() {
            l.end();
        }
        let stopped = self.on_drag_stopped.borrow().clone();
        if let Some(f) = stopped {
            f();
        }
    }
}

/// The handles' gesture: a drag (after a long press, with `LongPress`) of the item this is in, followed in the
/// window (the item moves under the pointer: its own moves wouldn't say how far the pointer went).
fn reorderable_handle(
    modifier: Modifier,
    enabled: bool,
    interaction_source: Option<MutableInteractionSource>,
    on_drag_started: Rc<dyn Fn(Offset)>,
    on_drag_stopped: Rc<dyn Fn()>,
    detector: DragGestureDetector,
) -> Modifier {
    let Some(ItemRef(item)) = LocalReorderableItem.current() else {
        panic!("kompoz: draggableHandle() outside a ReorderableItem's content (ReorderableItem(state, key) {{ … }})");
    };
    *item.on_drag_started.borrow_mut() = Some(on_drag_started);
    *item.on_drag_stopped.borrow_mut() = Some(on_drag_stopped);
    if !enabled {
        return modifier;
    }
    let placed: Rc<RefCell<Option<LayoutCoordinates>>> = Rc::new(RefCell::new(None));
    let seen = placed.clone();
    let key = ItemRef(item.clone());
    modifier.on_globally_positioned(move |c: &LayoutCoordinates| *seen.borrow_mut() = Some(c.clone())).pointer_input(
        (key, detector),
        move |s: PointerInputScope| {
            let (item, placed, source) = (item.clone(), placed.clone(), interaction_source.clone());
            async move {
                let me = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
                let started: Rc<RefCell<Option<DragInteraction::Start>>> = Rc::new(RefCell::new(None));
                let last = Rc::new(Cell::new(Offset::Zero));
                // (the drag's first move: what it went past the touch slop, the gesture's own amount)
                let fresh = Rc::new(Cell::new(false));
                let window = move |placed: &RefCell<Option<LayoutCoordinates>>, local: Offset| {
                    placed.borrow().as_ref().filter(|c| c.is_attached()).map_or(local, |c| c.local_to_window(local))
                };
                let stop = {
                    let (item, source, started) = (item.clone(), source.clone(), started.clone());
                    Rc::new(move |cancelled: bool| {
                        if item.drag_handle.get() != me {
                            return;
                        }
                        item.drag_handle.set(0);
                        if let (Some(source), Some(start)) = (&source, started.borrow_mut().take()) {
                            if cancelled {
                                source.try_emit(DragInteraction::Cancel::new(start));
                            } else {
                                source.try_emit(DragInteraction::Stop::new(start));
                            }
                        }
                        item.end();
                    })
                };
                let on_start = {
                    let (item, source, started, last, placed, fresh) =
                        (item.clone(), source.clone(), started.clone(), last.clone(), placed.clone(), fresh.clone());
                    move |at: Offset| {
                        if !item.enabled.get() || item.drag_handle.get() != 0 {
                            return;
                        }
                        item.drag_handle.set(me);
                        last.set(window(&placed, at));
                        fresh.set(true);
                        if let Some(source) = &source {
                            let start = DragInteraction::Start::new();
                            *started.borrow_mut() = Some(start);
                            source.try_emit(start);
                        }
                        item.begin(at);
                    }
                };
                let on_drag = {
                    let item = item.clone();
                    move |change: &kompoz_ui::input::PointerInputChange, amount: Offset| {
                        if item.drag_handle.get() != me {
                            return;
                        }
                        change.consume();
                        let now = window(&placed, change.position);
                        let by = if fresh.replace(false) { amount } else { now - last.get() };
                        last.set(now);
                        item.drag(by);
                    }
                };
                let (end, cancel) = (stop.clone(), stop);
                match detector {
                    DragGestureDetector::Press => {
                        s.detect_drag_gestures(on_drag)
                            .on_drag_start(on_start)
                            .on_drag_end(move || end(false))
                            .on_drag_cancel(move || cancel(true))
                            .await
                    }
                    DragGestureDetector::LongPress => {
                        s.detect_drag_gestures_after_long_press(on_drag)
                            .on_drag_start(on_start)
                            .on_drag_end(move || end(false))
                            .on_drag_cancel(move || cancel(true))
                            .await
                    }
                }
            }
        },
    )
}

/// The modifiers of a reorderable item's content (Reorderable's `ReorderableCollectionItemScope`'s): its handles.
#[named(trait ReorderableHandleModifiers)]
impl Modifier {
    /// Makes this the item's handle (Reorderable's `Modifier.draggableHandle()`): pressed and moved there (after a
    /// long press with `DragGestureDetector::LongPress`), the item is dragged; `on_drag_started` told where the
    /// drag began, `on_drag_stopped` when it ends; its drag's interactions to `interaction_source`. The whole item,
    /// if it is put there. In a `ReorderableItem`'s content only.
    fn draggable_handle(
        self,
        #[default(true)] enabled: bool,
        #[default(None)] interaction_source: Option<MutableInteractionSource>,
        #[default(|_: Offset| {})] on_drag_started: impl Fn(Offset) + 'static,
        #[default(|| {})] on_drag_stopped: impl Fn() + 'static,
        #[default(DragGestureDetector::Press)] drag_gesture_detector: DragGestureDetector,
    ) -> Modifier {
        reorderable_handle(
            self,
            enabled,
            interaction_source,
            Rc::new(on_drag_started),
            Rc::new(on_drag_stopped),
            drag_gesture_detector,
        )
    }

    /// The handle dragged after a long press (Reorderable's `Modifier.longPressDraggableHandle()`): the list still
    /// scrolls under a finger (the whole item, as a launcher's icons).
    fn long_press_draggable_handle(
        self,
        #[default(true)] enabled: bool,
        #[default(None)] interaction_source: Option<MutableInteractionSource>,
        #[default(|_: Offset| {})] on_drag_started: impl Fn(Offset) + 'static,
        #[default(|| {})] on_drag_stopped: impl Fn() + 'static,
    ) -> Modifier {
        reorderable_handle(
            self,
            enabled,
            interaction_source,
            Rc::new(on_drag_started),
            Rc::new(on_drag_stopped),
            DragGestureDetector::LongPress,
        )
    }
}
