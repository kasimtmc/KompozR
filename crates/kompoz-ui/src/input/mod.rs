//! Input, as Compose's `androidx.compose.ui.input`: pointer events dispatched to pointer input nodes along the hit
//! path, key events along the focused path, nested scroll.
//!
//! Pointers: what the host is told (a finger down, moved, up; the mouse moved, a button pressed, the wheel turned)
//! becomes Compose's [`PointerEvent`]s of [`PointerInputChange`]s, whose consumption is shared by every handler
//! that sees them. The pointer input nodes under a pointer (hit tested through the coordinators, their layers'
//! matrices and clips; a finger's minimum touch target) get each event in three passes ([`PointerEventPass`]).
//! [`Modifier::pointer_input`] runs a coroutine per node that awaits them ([`PointerInputScope`],
//! [`AwaitPointerEventScope`]); an event resumes it in place, so the next handler sees what it consumed. Hover
//! (a mouse's Enter, Move, Exit), the cursor ([`Modifier::pointer_hover_icon`]), [`Modifier::on_pointer_event`],
//! [`VelocityTracker`] and nested scrolling ([`Modifier::nested_scroll`]) are here too; the gesture detectors are
//! foundation's.
//!
//! Indirect pointers (a touchpad not over the window, a remote's swipe surface): [`IndirectPointerEvent`]s go to
//! the focused node's [`IndirectPointerInputModifierNode`]s.
//!
//! Keys: [`Key`]s and [`KeyEvent`]s, and the nodes that take them along the focused path ([`Modifier::on_key_event`],
//! [`Modifier::on_preview_key_event`], the soft keyboard interception and rotary nodes); the focus owner sends
//! them (previews down, events up), and what none takes does the host's default (Tab and arrows move the focus,
//! Escape and Back go back).

mod hit_path;
pub(crate) mod hit_test;
mod hover_icon;
mod indirect;
mod key;
mod key_input;
mod nested_scroll;
mod on_pointer_event;
mod pointer;
mod processor;
mod suspending;
mod velocity;

pub use hit_test::{DpTouchBoundsExpansion, TouchBoundsExpansion};
pub use hover_icon::{HoverIconModifierNode, PointerIconService};
pub use indirect::{
    IndirectPointerEvent, IndirectPointerEventPrimaryDirectionalMotionAxis, IndirectPointerEventType,
    IndirectPointerInputChange, IndirectPointerInputModifierNode,
};
pub use key::{Key, KeyEvent, KeyEventType, KeyModifiers};
pub(crate) use key_input::key_handlers;
pub use key_input::{
    InterceptedKeyInputNode, KeyHandler, KeyInputModifierNode, KeyInputNode, RotaryInputModifierNode, RotaryInputNode,
    RotaryScrollEvent, SoftKeyboardInterceptionModifierNode,
};
pub use nested_scroll::{
    FlingFuture, NestedScrollConnection, NestedScrollDispatcher, NestedScrollInput, NestedScrollNode,
    NestedScrollSource, current_nested_scroll_input, nested_scroll_modifier_node, with_nested_scroll_input,
};
pub use on_pointer_event::OnPointerEventNode;
pub use pointer::{
    HistoricalChange, PointerButton, PointerButtons, PointerEvent, PointerEventClassification, PointerEventPass,
    PointerEventType, PointerId, PointerInputChange, PointerKeyboardModifiers, PointerType,
};
pub use processor::ProcessResult;
pub use suspending::{
    AwaitPointerEventScope, PointerEventTimeoutCancellation, PointerInputScope, SuspendingPointerInputModifierNode,
};
pub use velocity::{VelocityTracker, VelocityTracker1D};

use crate::host::KompozHost;
use crate::modifier::NodeRc;
use crate::node::LayoutNode;
use kompoz_graphics::{IntSize, Offset};
use pointer::{PointerInputEvent, PointerInputEventData};
use processor::PointerInputEventProcessor;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A node that takes pointer events (Compose's PointerInputModifierNode): each event of the pointers that hit it
/// (positions local to it) in each pass, and a cancel when the gesture is taken away.
pub trait PointerInputModifierNode: kompoz_runtime::kt::KtClassOf {
    /// An event in a pass; `bounds` is its size (Compose's `onPointerEvent`).
    fn on_pointer_event(&mut self, event: &PointerEvent, pass: PointerEventPass, bounds: IntSize);
    /// The gesture it was part of was cancelled (Compose's `onCancelPointerInput`).
    fn on_cancel_pointer_input(&mut self);
    /// Whether it sees its children's events even outside its own bounds (Compose's
    /// `interceptOutOfBoundsChildEvents`).
    fn intercept_out_of_bounds_child_events(&self) -> bool {
        false
    }
    /// Whether the siblings under it get the events it gets (Compose's `sharePointerInputWithSiblings`).
    fn share_pointer_input_with_siblings(&self) -> bool {
        false
    }
    /// Its layout's density changed (Compose's `onDensityChange`): by default, what is under way is cancelled.
    fn on_density_change(&mut self) {
        self.on_cancel_pointer_input();
    }
    /// Its layout's view configuration changed (Compose's `onViewConfigurationChange`).
    fn on_view_configuration_change(&mut self) {
        self.on_cancel_pointer_input();
    }
    /// How far past its bounds a stylus hits it (Compose's `touchBoundsExpansion`).
    fn touch_bounds_expansion(&self) -> TouchBoundsExpansion {
        TouchBoundsExpansion::None
    }
    /// Whether its layout, and what is in it, takes no input now: hit tests pass the layout by (no taps, scrolls or
    /// hovers reach it or its children) and focus searches skip what is in it. KompozR's, not Compose's: content
    /// leaving through `AnimatedVisibility`/`AnimatedContent` takes none (C++ Kompoz's `ignoringInput`, the user's
    /// choice over Compose 1.12, which lets it take input until it is gone).
    fn blocks_input(&self) -> bool {
        false
    }
}

/// Whether a pointer input node of `node`'s chain says the layout takes no input ([`PointerInputModifierNode::
/// blocks_input`]).
pub(crate) fn layout_blocks_input(node: &LayoutNode) -> bool {
    if !node.has_kind(crate::modifier::NodeKind::PointerInput) {
        return false;
    }
    let mut blocks = false;
    node.head_to_tail(crate::modifier::NodeKind::PointerInput, &mut |c| {
        if !blocks && c.meta.attached.get() {
            let mut n = c.node.borrow_mut();
            if let Some(p) = n.as_pointer_input() {
                blocks = p.blocks_input();
            }
        }
    });
    blocks
}

/// Whether `node` or a layout it is in takes no input ([`layout_blocks_input`]).
pub(crate) fn input_blocked_at(node: &Rc<LayoutNode>) -> bool {
    let mut at = Some(node.clone());
    while let Some(n) = at {
        if layout_blocks_input(&n) {
            return true;
        }
        at = n.parent();
    }
    false
}

/// An indirect pointer node left its chain: its stream is cancelled (Compose's autoInvalidate of the kind).
pub(crate) fn on_indirect_pointer_node_removed(node: &NodeRc) {
    let mut n = node.node.borrow_mut();
    if let Some(i) = n.as_indirect_pointer_input() {
        i.on_cancel_indirect_pointer_input();
    }
}

/// Tells the pointer input nodes of a layout that its density changed (Compose's `LayoutNode.density` setter).
pub(crate) fn on_density_changed(node: &LayoutNode) {
    for_pointer_input_nodes(node, &mut |p| p.on_density_change());
}

/// Tells them its view configuration changed.
pub(crate) fn on_view_configuration_changed(node: &LayoutNode) {
    for_pointer_input_nodes(node, &mut |p| p.on_view_configuration_change());
}

fn for_pointer_input_nodes(node: &LayoutNode, f: &mut dyn FnMut(&mut dyn PointerInputModifierNode)) {
    let mut cells = Vec::new();
    node.head_to_tail(crate::modifier::NodeKind::PointerInput, &mut |c| cells.push(c.clone()));
    for cell in cells {
        call_node(|| {
            let mut n = cell.node.borrow_mut();
            if let Some(p) = n.as_pointer_input() {
                f(p);
            }
        });
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Calling nodes: what a node sets off runs once it isn't borrowed

kompoz_runtime::tls::thread_local! {
    /// What nodes being called put off until they are no longer borrowed, a list per call (innermost last).
    static DEFERRED: RefCell<Vec<Vec<Box<dyn FnOnce()>>>> = const { RefCell::new(Vec::new()) };
}

/// Runs `call`, which borrows a node to call it, then what the node put off with [`when_node_released`] (a
/// pointer input coroutine resumed by the event it was handed): user code never runs while a node is borrowed.
pub(crate) fn call_node(call: impl FnOnce()) {
    DEFERRED.with(|d| d.borrow_mut().push(Vec::new()));
    /// Drops the list if the call panics.
    struct Frame(bool);
    impl Drop for Frame {
        fn drop(&mut self) {
            if !self.0 {
                DEFERRED.with(|d| d.borrow_mut().pop());
            }
        }
    }
    let mut frame = Frame(false);
    call();
    frame.0 = true;
    let deferred = DEFERRED.with(|d| d.borrow_mut().pop()).unwrap_or_default();
    for f in deferred {
        f();
    }
}

/// Runs `f` once the node being called is no longer borrowed (now, if no node is being called): what a node's
/// pointer, key or focus callback sets off that runs user code (a click's `on_click`) or calls back into the node.
pub fn when_node_released(f: impl FnOnce() + 'static) {
    let f: Box<dyn FnOnce()> = Box::new(f);
    let rest = DEFERRED.with(|d| match d.borrow_mut().last_mut() {
        Some(list) => {
            list.push(f);
            None
        }
        None => Some(f),
    });
    if let Some(f) = rest {
        f();
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The host's input state

/// A finger (or stylus) down, as the host knows it.
#[derive(Clone, Copy, Debug)]
struct TrackedPointer {
    host_id: i64,
    id: PointerId,
    position: Offset,
    r#type: PointerType,
}

/// The mouse over the window: one hover stream, pressed or not (Compose desktop's).
#[derive(Clone, Copy, Debug)]
struct MouseState {
    host_id: i64,
    id: PointerId,
    position: Offset,
    buttons: PointerButtons,
}

/// A stylus near the window (its tip, or its eraser): one hover stream from its coming near until it goes, pressed
/// while it touches (Android's stylus: its hover events and its touches between them, which Compose keeps as one
/// active hover).
#[derive(Clone, Copy, Debug)]
struct StylusState {
    host_id: i64,
    id: PointerId,
    position: Offset,
    r#type: PointerType,
    down: bool,
    pressure: f32,
    buttons: PointerButtons,
}

/// The host's input state: the pointers down, the mouse and a stylus as the platform reported them, and Compose's
/// PointerInputEventProcessor with its hit paths.
pub struct InputState {
    pub(crate) processor: Rc<PointerInputEventProcessor>,
    touches: RefCell<Vec<TrackedPointer>>,
    mouse: RefCell<Option<MouseState>>,
    stylus: RefCell<Option<StylusState>>,
    next_id: Cell<i64>,
    keyboard_modifiers: Cell<KeyModifiers>,
    /// The host ids of the pointers whose press only dismissed a popup: what they do until they lift goes
    /// nowhere.
    swallowed: RefCell<Vec<i64>>,
    /// Each indirect pointer's last time (ms), position and press, what the next event of it was from.
    indirect: RefCell<Vec<(i64, i64, Offset, bool)>>,
    /// The key a window on top tracks, Android's way (a popup's Back or Escape, a dialog's Escape): its root.
    pub(crate) window_key: RefCell<Option<(Weak<LayoutNode>, Key)>>,
    /// The positions a pointer (by its host id) passed through since its last event, as the platform batched them
    /// (Android's historical samples), for the next event of it.
    historical: RefCell<Vec<(i64, Vec<HistoricalChange>)>>,
    /// The window (a popup's root, or the main tree's) the fingers' gesture began in, where the fingers that join
    /// it go, the desktop's way (Compose for desktop's `gestureOwner`: one scene layer has the whole gesture); none
    /// where each finger goes to the window under it (Android's split touch).
    gesture_root: RefCell<Option<Weak<LayoutNode>>>,
}

impl Default for InputState {
    fn default() -> Self {
        InputState {
            processor: Rc::new(PointerInputEventProcessor::default()),
            touches: RefCell::new(Vec::new()),
            mouse: RefCell::new(None),
            stylus: RefCell::new(None),
            next_id: Cell::new(0),
            keyboard_modifiers: Cell::new(KeyModifiers::None),
            swallowed: RefCell::new(Vec::new()),
            indirect: RefCell::new(Vec::new()),
            window_key: RefCell::new(None),
            historical: RefCell::new(Vec::new()),
            gesture_root: RefCell::new(None),
        }
    }
}

impl InputState {
    /// The pointers down (a pressed mouse and a touching stylus too), by the host's ids.
    pub fn pointers_down(&self) -> Vec<(i64, Offset)> {
        let mut out: Vec<(i64, Offset)> = self.touches.borrow().iter().map(|p| (p.host_id, p.position)).collect();
        if let Some(m) = *self.mouse.borrow()
            && m.buttons.are_any_pressed()
        {
            out.push((m.host_id, m.position));
        }
        if let Some(s) = *self.stylus.borrow()
            && s.down
        {
            out.push((s.host_id, s.position));
        }
        out
    }

    /// The stylus near the window, if one is: its host id, kind and where it is.
    pub fn stylus(&self) -> Option<(i64, PointerType, Offset)> {
        self.stylus.borrow().map(|s| (s.host_id, s.r#type, s.position))
    }

    /// Where the mouse is, while it is over the window.
    pub fn mouse_position(&self) -> Option<Offset> {
        self.mouse.borrow().map(|m| m.position)
    }

    /// The mouse buttons pressed.
    pub fn mouse_buttons(&self) -> PointerButtons {
        self.mouse.borrow().map_or(PointerButtons::None, |m| m.buttons)
    }

    pub fn keyboard_modifiers(&self) -> KeyModifiers {
        self.keyboard_modifiers.get()
    }

    /// The modifiers held, as the platform reported them.
    pub(crate) fn set_keyboard_modifiers(&self, modifiers: KeyModifiers) {
        self.keyboard_modifiers.set(modifiers);
    }

    /// Whether a pointer input node of `node`'s chain is on a hit path (tests ask).
    pub fn is_on_hit_path(&self, node: &LayoutNode) -> bool {
        node.chain_nodes().iter().any(|c| self.processor.tracker.contains(c))
    }

    fn fresh_id(&self) -> PointerId {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        PointerId(id)
    }

    fn event(&self, r#type: PointerEventType, pointers: Vec<PointerInputEventData>) -> PointerInputEvent {
        PointerInputEvent {
            pointers,
            r#type,
            buttons: PointerButtons::None,
            button: None,
            keyboard_modifiers: self.keyboard_modifiers.get().into(),
            classification: PointerEventClassification::None,
        }
    }

    /// The positions pointer `host_id` passed through before its next event (oldest first), for that event.
    pub(crate) fn set_historical(&self, host_id: i64, historical: Vec<HistoricalChange>) {
        let mut pending = self.historical.borrow_mut();
        pending.retain(|(id, _)| *id != host_id);
        if !historical.is_empty() {
            pending.push((host_id, historical));
        }
    }

    /// What pointer `host_id` passed through before this event of it (taken: the next one starts afresh).
    fn take_historical(&self, host_id: i64) -> Vec<HistoricalChange> {
        let mut pending = self.historical.borrow_mut();
        match pending.iter().position(|(id, _)| *id == host_id) {
            Some(i) => pending.swap_remove(i).1,
            None => Vec::new(),
        }
    }

    /// The fingers down as an event's pointers, `lifted` (if any) let go at its position.
    fn touch_pointers(&self, time_nanos: i64, lifted: Option<i64>) -> Vec<PointerInputEventData> {
        self.touches
            .borrow()
            .iter()
            .map(|p| PointerInputEventData {
                historical: self.take_historical(p.host_id),
                ..data(p.id, time_nanos, p.position, Some(p.host_id) != lifted, p.r#type, false)
            })
            .collect()
    }

    /// The stylus as an event's pointer: of its hover stream, pressed while it touches, with its pressure.
    fn stylus_pointer(&self, time_nanos: i64) -> Option<PointerInputEventData> {
        self.stylus.borrow().map(|s| PointerInputEventData {
            pressure: s.pressure,
            historical: self.take_historical(s.host_id),
            ..data(s.id, time_nanos, s.position, s.down, s.r#type, true)
        })
    }

    fn mouse_pointer(&self, time_nanos: i64) -> Option<PointerInputEventData> {
        self.mouse.borrow().map(|m| PointerInputEventData {
            historical: self.take_historical(m.host_id),
            ..data(m.id, time_nanos, m.position, m.buttons.are_any_pressed(), PointerType::Mouse, true)
        })
    }

    /// The mouse at `position` (now over the window if it wasn't).
    fn mouse_at(&self, host_id: Option<i64>, position: Offset) {
        let mut mouse = self.mouse.borrow_mut();
        match mouse.as_mut() {
            Some(m) => {
                m.position = position;
                if let Some(h) = host_id {
                    m.host_id = h;
                }
            }
            None => {
                *mouse = Some(MouseState {
                    host_id: host_id.unwrap_or(0),
                    id: self.fresh_id(),
                    position,
                    buttons: PointerButtons::None,
                })
            }
        }
    }
}

fn data(
    id: PointerId,
    time_nanos: i64,
    position: Offset,
    down: bool,
    r#type: PointerType,
    active_hover: bool,
) -> PointerInputEventData {
    PointerInputEventData {
        id,
        uptime: time_nanos / 1_000_000,
        position,
        down,
        pressure: if down { 1.0 } else { 0.0 },
        r#type,
        active_hover,
        historical: Vec::new(),
        scroll_delta: Offset::Zero,
        scale_factor: 1.0,
        rotation: 0.0,
        pan_offset: Offset::Zero,
    }
}

/// The roots to hit test, topmost first: the overlays (popups, dialogs) placed, then the main tree; below a
/// focusable popup or a dialog nothing (it is modal: what it doesn't take goes nowhere).
fn roots(host: &KompozHost) -> Vec<Rc<LayoutNode>> {
    let mut roots = Vec::new();
    for root in host.overlays.roots().into_iter().filter(|n| n.is_placed()).rev() {
        let modal = root.is_modal_popup_root();
        roots.push(root);
        if modal {
            return roots;
        }
    }
    roots.push(host.root().clone());
    roots
}

/// Processes an event, nothing of the host borrowed while the nodes run.
fn process(host: &KompozHost, event: PointerInputEvent, in_bounds: bool) -> ProcessResult {
    process_in(host, event, in_bounds, &roots(host))
}

/// [`process`] hit testing the new pointers in `roots` only.
fn process_in(host: &KompozHost, event: PointerInputEvent, in_bounds: bool, roots: &[Rc<LayoutNode>]) -> ProcessResult {
    if let Some(p) = event.pointers.first() {
        host.note_pointer_position((event.r#type != PointerEventType::Exit).then_some(p.position));
    }
    let processor = host.input.borrow().processor.clone();
    let result = processor.process(event, roots, in_bounds);
    // (a drag a handler started: it takes the pointer once the event is handled)
    drag_and_drop_takes_pointer(host);
    result
}

// ---- A drag and drop within the app: it has the pointer it follows ----

/// A drag within the app just started (a source's, as a gesture's handler or a coroutine asked): it takes the
/// pointer down — the first finger, else the mouse — and the gesture's handlers are cancelled (C++'s
/// `startDragAndDrop`: no click, no scroll), as a platform's drag takes the pointer from the app.
pub(crate) fn drag_and_drop_takes_pointer(host: &KompozHost) {
    if !host.drag_and_drop.is_pending() {
        return;
    }
    let (pointer_id, at) = {
        let state = host.input.borrow();
        let first_touch = state.touches.borrow().first().map(|t| (t.host_id, t.position));
        match first_touch {
            Some((id, position)) => (Some(id), position),
            None => (None, state.mouse_position().unwrap_or(Offset::Unspecified)),
        }
    };
    pointer_cancel(host);
    host.drag_and_drop.take_pointer(pointer_id, at, host.density());
    host.request_redraw();
}

/// Whether `pointer_id` (a finger's host id, else the mouse's: `None`) is the one the drag within the app follows.
fn is_drag_pointer(host: &KompozHost, pointer_id: Option<i64>) -> bool {
    host.drag_and_drop.pointer_id() == pointer_id
}

/// Whether `pointer_id` is a finger down (not the mouse).
fn is_touch(host: &KompozHost, pointer_id: i64) -> bool {
    host.input.borrow().touches.borrow().iter().any(|p| p.host_id == pointer_id)
}

/// The drag within the app's pointer moved to `position`.
fn drag_and_drop_move(host: &KompozHost, position: Offset) {
    let modifiers = host.input.borrow().keyboard_modifiers.get();
    host.drag_and_drop.move_in_app(position, modifiers, host.viewport_size(), host.density());
    host.request_redraw();
}

/// The drag within the app's pointer was let go at `position`: dropped there.
fn drag_and_drop_drop(host: &KompozHost, position: Offset) {
    let modifiers = host.input.borrow().keyboard_modifiers.get();
    host.drag_and_drop.end_in_app(Some((position, modifiers)));
    host.request_redraw();
}

// The entry points the host calls. Each returns whether the event went to a pointer input node (`scroll`: whether
// one took it).

/// A finger (or stylus; a mouse's primary button) went down at `position` (the host's px).
pub(crate) fn pointer_down(
    host: &KompozHost,
    position: Offset,
    time_nanos: i64,
    pointer_id: i64,
    pointer_type: PointerType,
) -> bool {
    if pointer_type == PointerType::Mouse {
        return mouse_button(host, position, time_nanos, PointerButton::Primary, true, Some(pointer_id));
    }
    if host.drag_and_drop.is_dragging() {
        // (a drag within the app has the pointer: another finger goes nowhere, as under a platform's drag)
        return false;
    }
    {
        // (a finger joining a press that only dismissed a popup goes nowhere too)
        let state = host.input.borrow();
        let mut swallowed = state.swallowed.borrow_mut();
        if swallowed.iter().any(|p| *p != i64::MIN) {
            if !swallowed.contains(&pointer_id) {
                swallowed.push(pointer_id);
            }
            return false;
        }
    }
    let first = host.input.borrow().touches.borrow().is_empty();
    if first && crate::window::press_outside_popup(host, position) {
        host.input.borrow().swallowed.borrow_mut().push(pointer_id);
        return true;
    }
    let gesture_root = if first {
        let root = crate::window::gesture_owner(host, position);
        *host.input.borrow().gesture_root.borrow_mut() = root.as_ref().map(Rc::downgrade);
        None
    } else {
        host.input.borrow().gesture_root.borrow().as_ref().and_then(Weak::upgrade)
    };
    // A finger hovers nothing: what the mouse hovered ends.
    let hovering = host.input.borrow().mouse.borrow().filter(|m| !m.buttons.are_any_pressed());
    if hovering.is_some() {
        pointer_exit(host);
    }
    let event = {
        let state = host.input.borrow();
        if state.touches.borrow().iter().any(|p| p.host_id == pointer_id) {
            return false;
        }
        let id = state.fresh_id();
        state.touches.borrow_mut().push(TrackedPointer { host_id: pointer_id, id, position, r#type: pointer_type });
        state.event(PointerEventType::Press, state.touch_pointers(time_nanos, None))
    };
    match gesture_root {
        // (a finger joining a gesture the desktop's way: hit in the window that has it, whatever is above)
        Some(root) if root.is_placed() => process_in(host, event, true, &[root]).dispatched_to_a_pointer_input_modifier,
        _ => process(host, event, true).dispatched_to_a_pointer_input_modifier,
    }
}

/// A pointer moved: a finger down, else the mouse (hovering, or pressed).
pub(crate) fn pointer_move(host: &KompozHost, position: Offset, time_nanos: i64, pointer_id: i64) -> bool {
    if host.input.borrow().swallowed.borrow().contains(&pointer_id) {
        return false;
    }
    if host.drag_and_drop.is_dragging() {
        // (the drag's pointer moves it; the rest go nowhere)
        let touch = is_touch(host, pointer_id);
        if is_drag_pointer(host, Some(pointer_id)) || (!touch && is_drag_pointer(host, None)) {
            if !touch {
                host.input.borrow().mouse_at(Some(pointer_id), position);
            }
            drag_and_drop_move(host, position);
            return true;
        }
        return false;
    }
    let event = {
        let state = host.input.borrow();
        let is_touch = {
            let mut touches = state.touches.borrow_mut();
            match touches.iter_mut().find(|p| p.host_id == pointer_id) {
                Some(p) => {
                    p.position = position;
                    true
                }
                None => false,
            }
        };
        if is_touch {
            state.event(PointerEventType::Move, state.touch_pointers(time_nanos, None))
        } else {
            state.mouse_at(Some(pointer_id), position);
            let mut e = state.event(PointerEventType::Move, state.mouse_pointer(time_nanos).into_iter().collect());
            e.buttons = state.mouse_buttons();
            e
        }
    };
    process(host, event, true).dispatched_to_a_pointer_input_modifier
}

/// Several fingers moved at once: one event (a platform batching its pointers, as Android's ACTION_MOVE).
pub(crate) fn pointer_moves(host: &KompozHost, moves: &[(i64, Offset)], time_nanos: i64) -> bool {
    if host.drag_and_drop.is_dragging() {
        let dragged = moves.iter().find(|(id, _)| is_drag_pointer(host, Some(*id)));
        if let Some((_, position)) = dragged {
            drag_and_drop_move(host, *position);
            return true;
        }
        return false;
    }
    let event = {
        let state = host.input.borrow();
        let mut any = false;
        for (pointer_id, position) in moves {
            if let Some(p) = state.touches.borrow_mut().iter_mut().find(|p| p.host_id == *pointer_id) {
                p.position = *position;
                any = true;
            }
        }
        if !any {
            return false;
        }
        state.event(PointerEventType::Move, state.touch_pointers(time_nanos, None))
    };
    process(host, event, true).dispatched_to_a_pointer_input_modifier
}

/// A pointer went up: a finger, else the mouse's primary button (or the first one pressed).
pub(crate) fn pointer_up(host: &KompozHost, position: Offset, time_nanos: i64, pointer_id: i64) -> bool {
    if host.drag_and_drop.is_dragging() {
        // (the drag's pointer let go: dropped; another lifted goes nowhere)
        let touch = is_touch(host, pointer_id);
        if is_drag_pointer(host, Some(pointer_id)) || (!touch && is_drag_pointer(host, None)) {
            drag_and_drop_drop(host, position);
            return true;
        }
        return false;
    }
    {
        let state = host.input.borrow();
        let mut swallowed = state.swallowed.borrow_mut();
        if let Some(i) = swallowed.iter().position(|p| *p == pointer_id) {
            swallowed.remove(i);
            return false;
        }
    }
    let event = {
        let state = host.input.borrow();
        let is_touch = {
            let mut touches = state.touches.borrow_mut();
            match touches.iter_mut().find(|p| p.host_id == pointer_id) {
                Some(p) => {
                    p.position = position;
                    true
                }
                None => false,
            }
        };
        if !is_touch {
            let buttons = state.mouse_buttons();
            drop(state);
            if !buttons.are_any_pressed() {
                return false;
            }
            let button = if buttons.is_primary_pressed() {
                PointerButton::Primary
            } else {
                PointerButton(buttons.index_of_first_pressed() as u32)
            };
            return mouse_button(host, position, time_nanos, button, false, Some(pointer_id));
        }
        let e = state.event(PointerEventType::Release, state.touch_pointers(time_nanos, Some(pointer_id)));
        state.touches.borrow_mut().retain(|p| p.host_id != pointer_id);
        e
    };
    process(host, event, true).dispatched_to_a_pointer_input_modifier
}

/// A mouse button pressed or let go at `position` (the mouse there: Compose desktop's Press and Release, the
/// pointer pressed while any button is).
pub(crate) fn mouse_button(
    host: &KompozHost,
    position: Offset,
    time_nanos: i64,
    button: PointerButton,
    pressed: bool,
    pointer_id: Option<i64>,
) -> bool {
    const MOUSE: i64 = i64::MIN;
    if host.drag_and_drop.is_dragging() {
        // (the mouse dragging: let go, it drops; the rest goes nowhere)
        let following_mouse = is_drag_pointer(host, None);
        if following_mouse {
            host.input.borrow().mouse_at(pointer_id, position);
            if !pressed {
                drag_and_drop_drop(host, position);
                return true;
            }
        }
        return false;
    }
    {
        let state = host.input.borrow();
        let mut swallowed = state.swallowed.borrow_mut();
        if swallowed.contains(&MOUSE) {
            state.mouse_at(pointer_id, position);
            let mut mouse = state.mouse.borrow_mut();
            let m = mouse.as_mut().expect("the mouse is over the window");
            m.buttons = m.buttons.with(button, pressed);
            if !m.buttons.are_any_pressed() {
                swallowed.retain(|p| *p != MOUSE);
            }
            return false;
        }
    }
    send_missing_move_for_hover(host, position, time_nanos, pointer_id);
    let first_press = pressed && !host.input.borrow().mouse_buttons().are_any_pressed();
    if first_press && crate::window::press_outside_popup(host, position) {
        let state = host.input.borrow();
        state.mouse_at(pointer_id, position);
        let mut mouse = state.mouse.borrow_mut();
        let m = mouse.as_mut().expect("the mouse is over the window");
        m.buttons = m.buttons.with(button, true);
        state.swallowed.borrow_mut().push(MOUSE);
        return true;
    }
    let event = {
        let state = host.input.borrow();
        state.mouse_at(pointer_id, position);
        let buttons = {
            let mut mouse = state.mouse.borrow_mut();
            let m = mouse.as_mut().expect("the mouse is over the window");
            m.buttons = m.buttons.with(button, pressed);
            m.buttons
        };
        let r#type = if pressed { PointerEventType::Press } else { PointerEventType::Release };
        let mut e = state.event(r#type, state.mouse_pointer(time_nanos).into_iter().collect());
        e.buttons = buttons;
        e.button = Some(button);
        e
    };
    let dispatched = process(host, event, true).dispatched_to_a_pointer_input_modifier;
    if first_press {
        clear_focus_pressed_outside(host, position);
    }
    dispatched
}

/// The mouse reported somewhere else than its last event left it, by an event that isn't a move (a press, a
/// release, a scroll): it moves there first, as Compose Multiplatform's SyntheticEventSender sends the missing move
/// (`sendMissingMoveForHover`) — what it hovers is worked out where it is, the event then hit tested and delivered
/// there, not to what it hovered before (a platform moves the mouse before it presses it; a test may not).
fn send_missing_move_for_hover(host: &KompozHost, position: Offset, time_nanos: i64, pointer_id: Option<i64>) {
    let event = {
        let state = host.input.borrow();
        // (no event of the mouse before: nothing to compare with, as for Compose's first event)
        match state.mouse_position() {
            Some(at) if at != position => {}
            _ => return,
        }
        state.mouse_at(pointer_id, position);
        let mut e = state.event(PointerEventType::Move, state.mouse_pointer(time_nanos).into_iter().collect());
        e.buttons = state.mouse_buttons();
        e
    };
    process(host, event, true);
}

/// A mouse press outside the focused node clears the focus, after the press is handled (so it can move the focus
/// elsewhere first: Compose's cursor-based AutoClearFocusBehavior).
fn clear_focus_pressed_outside(host: &KompozHost, position: Offset) {
    let focus = host.active_focus();
    let Some(focused) = focus.focused_layout_node() else { return };
    if !focused.is_attached() || !focused.is_placed() {
        return;
    }
    if !focused.coordinates().bounds_in_root().contains(position) {
        focus.clear_focus(false);
    }
}

/// The gesture under way was cancelled (the platform took it): every node on a hit path is told.
pub(crate) fn pointer_cancel(host: &KompozHost) {
    if host.drag_and_drop.is_dragging() && !host.drag_and_drop.is_pending() {
        // (the platform took the gesture: the drag is called off)
        host.drag_and_drop.end_in_app(None);
        host.request_redraw();
    }
    let processor = {
        let state = host.input.borrow();
        state.touches.borrow_mut().clear();
        state.swallowed.borrow_mut().clear();
        state.historical.borrow_mut().clear();
        if let Some(m) = state.mouse.borrow_mut().as_mut() {
            m.buttons = PointerButtons::None;
        }
        if let Some(s) = state.stylus.borrow_mut().as_mut() {
            s.down = false;
        }
        state.processor.clone()
    };
    processor.process_cancel();
}

/// The mouse left the window: what it hovered is exited.
pub(crate) fn pointer_exit(host: &KompozHost) {
    let event = {
        let state = host.input.borrow();
        let time = host.dispatcher().now();
        let Some(pointer) = state.mouse_pointer(time) else { return };
        let mut e = state.event(PointerEventType::Exit, vec![pointer]);
        e.buttons = state.mouse_buttons();
        e
    };
    process(host, event, false);
    let state = host.input.borrow();
    let mut mouse = state.mouse.borrow_mut();
    if mouse.is_some_and(|m| !m.buttons.are_any_pressed()) {
        *mouse = None;
    }
}

/// A stylus (its tip, `Stylus`, or its `Eraser`) at `position`: near the window, or touching it while `down` with
/// `pressure` (0 to 1), its barrel `buttons` held. Its first report is its hover's start (another stylus near
/// before it is gone first); a touch is its Press, a lift its Release, the rest its Moves (Enter and Exit worked
/// out from them, as for the mouse). A touch outside a popup dismisses it, and the stylus goes nowhere until it
/// lifts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stylus(
    host: &KompozHost,
    position: Offset,
    time_nanos: i64,
    pointer_id: i64,
    r#type: PointerType,
    down: bool,
    pressure: f32,
    buttons: PointerButtons,
) -> bool {
    let other = host.input.borrow().stylus.borrow().filter(|s| s.host_id != pointer_id).map(|s| s.host_id);
    if let Some(other) = other {
        stylus_exit(host, other);
    }
    let was_down = host.input.borrow().stylus.borrow().is_some_and(|s| s.down);
    let update = |state: &InputState| {
        let mut stylus = state.stylus.borrow_mut();
        let id = stylus.map_or_else(|| state.fresh_id(), |s| s.id);
        let pressure = if down { pressure.clamp(0.0, 1.0) } else { 0.0 };
        *stylus = Some(StylusState { host_id: pointer_id, id, position, r#type, down, pressure, buttons });
    };
    {
        let state = host.input.borrow();
        let mut swallowed = state.swallowed.borrow_mut();
        if let Some(i) = swallowed.iter().position(|p| *p == pointer_id) {
            update(&state);
            if !down {
                swallowed.remove(i);
            }
            return false;
        }
    }
    let first_press = down && !was_down;
    if first_press && crate::window::press_outside_popup(host, position) {
        let state = host.input.borrow();
        update(&state);
        state.swallowed.borrow_mut().push(pointer_id);
        return true;
    }
    let event = {
        let state = host.input.borrow();
        update(&state);
        let r#type = match (was_down, down) {
            (false, true) => PointerEventType::Press,
            (true, false) => PointerEventType::Release,
            _ => PointerEventType::Move,
        };
        let mut e = state.event(r#type, state.stylus_pointer(time_nanos).into_iter().collect());
        e.buttons = buttons;
        e
    };
    process(host, event, true).dispatched_to_a_pointer_input_modifier
}

/// The stylus `pointer_id` went away (out of the tablet's range, or off the window): lifted if it touched, then
/// what it hovered is exited.
pub(crate) fn stylus_exit(host: &KompozHost, pointer_id: i64) {
    let Some(s) = host.input.borrow().stylus.borrow().filter(|s| s.host_id == pointer_id) else { return };
    let time = host.dispatcher().now();
    if s.down {
        stylus(host, s.position, time, pointer_id, s.r#type, false, 0.0, s.buttons);
    }
    let event = {
        let state = host.input.borrow();
        state.swallowed.borrow_mut().retain(|p| *p != pointer_id);
        let Some(pointer) = state.stylus_pointer(time) else { return };
        let mut e = state.event(PointerEventType::Exit, vec![pointer]);
        e.buttons = s.buttons;
        e
    };
    process(host, event, false);
    host.input.borrow().stylus.borrow_mut().take();
}

/// A wheel or touchpad scrolled by `delta` notches (down and right positive: the change's `scroll_delta`) with the
/// mouse at `position`.
pub(crate) fn scroll(host: &KompozHost, position: Offset, delta: Offset) -> bool {
    send_missing_move_for_hover(host, position, host.dispatcher().now(), None);
    let event = {
        let state = host.input.borrow();
        state.mouse_at(None, position);
        let time = host.dispatcher().now();
        let mut pointer = state.mouse_pointer(time).expect("the mouse is over the window");
        pointer.scroll_delta = delta;
        let mut e = state.event(PointerEventType::Scroll, vec![pointer]);
        e.buttons = state.mouse_buttons();
        e
    };
    process(host, event, true).any_change_consumed
}

/// A trackpad's pinch with the mouse at `position` (Compose's ScaleStart, ScaleChange and ScaleEnd events): the
/// change's `scale_factor` and `rotation` (degrees clockwise) since the last; whether a node consumed it.
pub(crate) fn scale(host: &KompozHost, position: Offset, r#type: PointerEventType, factor: f32, rotation: f32) -> bool {
    send_missing_move_for_hover(host, position, host.dispatcher().now(), None);
    let event = {
        let state = host.input.borrow();
        state.mouse_at(None, position);
        let time = host.dispatcher().now();
        let mut pointer = state.mouse_pointer(time).expect("the mouse is over the window");
        pointer.scale_factor = factor;
        pointer.rotation = rotation;
        let mut e = state.event(r#type, vec![pointer]);
        e.buttons = state.mouse_buttons();
        e
    };
    process(host, event, true).any_change_consumed
}

/// A trackpad's two-finger pan with the mouse at `position` (Compose's PanStart, PanMove and PanEnd events, which
/// Android makes of a touchpad's swipe): the change's `pan_offset` (px since the last, Compose's: the scroll the
/// fingers make, the opposite of their movement); whether a node consumed it.
pub(crate) fn pan(host: &KompozHost, position: Offset, r#type: PointerEventType, offset: Offset) -> bool {
    send_missing_move_for_hover(host, position, host.dispatcher().now(), None);
    let event = {
        let state = host.input.borrow();
        state.mouse_at(None, position);
        let time = host.dispatcher().now();
        let mut pointer = state.mouse_pointer(time).expect("the mouse is over the window");
        pointer.pan_offset = offset;
        let mut e = state.event(r#type, vec![pointer]);
        e.buttons = state.mouse_buttons();
        e
    };
    process(host, event, true).any_change_consumed
}

/// A key event (Compose's AndroidComposeView `dispatchKeyEventPreIme` then `dispatchKeyEvent`), to the window that
/// takes the keys (the top focusable popup or dialog, else the host's): what it takes before its content Android's
/// way (a popup's Back and Escape), the soft keyboard interception nodes, then the key nodes along its focused path
/// (previews down, events up); one none took is the window's on Android (a dialog's Escape; nothing for a popup),
/// else Escape or Back going down goes back (the platform's back). The modifiers held are what pointer
/// events and the window info carry; a key down puts the UI in keyboard mode. Whether it was taken.
pub(crate) fn key_event(host: &KompozHost, event: KeyEvent) -> bool {
    let modifiers_changed = host.input.borrow().keyboard_modifiers.get() != event.modifiers;
    host.input.borrow().keyboard_modifiers.set(event.modifiers);
    host.window_info_keyboard_modifiers(event.modifiers);
    if host.drag_and_drop.is_dragging() {
        if event.key == Key::Escape {
            // (Escape calls the drag off: C++'s; a platform's drag does the same)
            if event.r#type == KeyEventType::KeyDown {
                host.drag_and_drop.end_in_app(None);
                host.request_redraw();
            }
            return true;
        }
        if modifiers_changed {
            // (Ctrl or Shift change the drop's action: AWT's dropActionChanged)
            host.drag_and_drop.modifiers_changed_in_app(event.modifiers);
        }
    }
    if event.r#type == KeyEventType::KeyDown {
        host.request_keyboard_mode();
    }
    if crate::window::window_takes_key_first(host, &event) {
        return true;
    }
    let focus = host.active_focus();
    if focus.dispatch_intercepted_soft_keyboard_event(&event) {
        return true;
    }
    if focus.dispatch_key_event(&event, &mut || false) {
        return true;
    }
    crate::window::window_takes_unused_key(host, &event).unwrap_or_else(|| host.back_key(&event))
}

/// A rotary scroll along the focused path; whether a node took it.
/// An indirect pointer event along the focused path (the platform's touchpad or remote; Compose's
/// `sendIndirectPointerEvent`).
pub(crate) fn indirect_pointer_event(host: &KompozHost, event: &IndirectPointerEvent) -> bool {
    let focus = host.active_focus();
    focus.dispatch_indirect_pointer_event(event)
}

/// One indirect pointer's event, made with where it was from the last one of it (as a platform's motion event
/// carries it): a press starts it where it is, a release ends it.
pub(crate) fn indirect_pointer(
    host: &KompozHost,
    r#type: IndirectPointerEventType,
    pointer_id: i64,
    position: Offset,
    pressure: f32,
    time_nanos: i64,
    axis: IndirectPointerEventPrimaryDirectionalMotionAxis,
) -> bool {
    let millis = time_nanos / 1_000_000;
    let pressed = match r#type {
        IndirectPointerEventType::Press | IndirectPointerEventType::Move => true,
        IndirectPointerEventType::Release => false,
        IndirectPointerEventType::Unknown => false,
    };
    let (previous_millis, previous_position, previous_pressed) = {
        let input = host.input.borrow();
        let mut tracked = input.indirect.borrow_mut();
        let at = tracked.iter().position(|t| t.0 == pointer_id);
        // (a press starts it afresh, where it is)
        let previous = match at {
            Some(i) if r#type != IndirectPointerEventType::Press => (tracked[i].1, tracked[i].2, tracked[i].3),
            _ => (millis, position, false),
        };
        match (at, r#type) {
            (Some(i), IndirectPointerEventType::Release) => {
                tracked.remove(i);
            }
            (Some(i), _) => tracked[i] = (pointer_id, millis, position, pressed),
            (None, IndirectPointerEventType::Release) => {}
            (None, _) => tracked.push((pointer_id, millis, position, pressed)),
        }
        previous
    };
    let change = IndirectPointerInputChange::new(
        PointerId(pointer_id),
        millis,
        position,
        pressed,
        pressure,
        previous_millis,
        previous_position,
        previous_pressed,
    );
    indirect_pointer_event(host, &IndirectPointerEvent::new(vec![change], r#type, axis))
}

/// The indirect pointers' stream cancelled (Compose's `dispatchIndirectPointerCancel`): what is tracked of them
/// forgotten.
pub(crate) fn indirect_pointer_cancel(host: &KompozHost) {
    host.input.borrow().indirect.borrow_mut().clear();
    let focus = host.active_focus();
    focus.dispatch_indirect_pointer_cancel();
}

pub(crate) fn rotary_event(host: &KompozHost, event: RotaryScrollEvent) -> bool {
    let focus = host.active_focus();
    focus.dispatch_rotary_event(&event, &mut || false)
}
