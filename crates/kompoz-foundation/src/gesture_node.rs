//! Gesture coordination, as Compose's GestureNode.kt: a node handling a high level gesture (a click, a drag, a
//! scroll) delegates to a [`GestureNode`] carrying its [`GestureConnection`], so the gestures above and below it can
//! ask how far along it is (a click inside a scroll container waits to show its press while the scroll is deciding).

use kompoz_ui::modifier::TraversableNode;
use kompoz_ui::{ModifierNode, NodeCx, node_capabilities};
use std::any::Any;
use std::rc::Rc;

/// How far a high level gesture is (Compose's GestureState): enabled and idle, waiting for what decides it (a touch
/// slop), or under way.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GestureState {
    Idle,
    Waiting,
    Recognized,
}

/// What a gesture handler tells the others (Compose's GestureConnection): its state, set as its recognition starts
/// (in the Initial or Main pass) and reset as it ends (in the Final pass).
pub trait GestureConnection {
    fn gesture_state(&self) -> GestureState;

    /// It as a drag's connection, if it is one (Compose's `is DraggableGestureConnection`).
    fn as_draggable(&self) -> Option<&dyn DraggableGestureConnection> {
        None
    }
}

/// A drag's gesture connection (Compose's DraggableGestureConnection): the axis it drags along (none: any way), so
/// a drag below it can tell whether the gesture is the parent's.
pub trait DraggableGestureConnection: GestureConnection {
    fn orientation(&self) -> Option<crate::gestures::Orientation>;

    /// KompozR's: a drag below it waits for `slop` of `pointer`'s moves (a scrollable a mouse drags, past a finger's
    /// slop where a mouse's is far smaller) and can take the way they went so far: told in the move's Main pass,
    /// before this one sees it. A drag that would start sooner waits until it has moved as far along its own axis,
    /// as both would with a finger's slop (the one below, seeing the event first, then gets it where it goes its
    /// way). Nothing, by default.
    fn descendant_awaits_slop(&self, pointer: kompoz_ui::input::PointerId, slop: f32) {
        let _ = (pointer, slop);
    }
}

/// Calls `block` with the drag connections above `cx`'s node, nearest first, until it says false (Compose's
/// `traverseParentDraggableGestures`).
pub fn traverse_parent_draggable_gestures(cx: &NodeCx, block: &mut dyn FnMut(&dyn DraggableGestureConnection) -> bool) {
    traverse_ancestor_gestures(cx, &mut |c| match c.as_draggable() {
        Some(d) => block(d),
        None => true,
    });
}

/// What gesture nodes are found by (Compose's GestureNode.TraverseKey).
const GestureNodeTraverseKey: &str = "androidx.compose.foundation.GestureNode";

/// A node carrying a gesture handler's [`GestureConnection`] (Compose's GestureNode, made by `gestureNode(…)`): the
/// handler delegates to it while it is enabled, and takes it back when it is disabled.
pub struct GestureNode {
    connection: Rc<dyn GestureConnection>,
}

impl GestureNode {
    /// A node for `connection` (Compose's `gestureNode`).
    pub fn new(connection: Rc<dyn GestureConnection>) -> GestureNode {
        GestureNode { connection }
    }
}

impl ModifierNode for GestureNode {
    node_capabilities!(traversable);
}

impl TraversableNode for GestureNode {
    fn traverse_key(&self) -> &dyn Any {
        &GestureNodeTraverseKey
    }
}

/// Calls `block` with the gesture connections above `cx`'s node, nearest first, until it says false (Compose's
/// `traverseAncestorGestures`).
pub fn traverse_ancestor_gestures(cx: &NodeCx, block: &mut dyn FnMut(&dyn GestureConnection) -> bool) {
    cx.traverse_ancestors(&GestureNodeTraverseKey, &mut |node| {
        let connection = node.with(|g: &mut GestureNode| g.connection.clone());
        match connection {
            Some(c) => block(&*c),
            None => true,
        }
    });
}

/// Calls `block` with the nearest gesture connections below `cx`'s node, until it says false (Compose's
/// `traverseChildrenGestures`).
pub fn traverse_children_gestures(cx: &NodeCx, block: &mut dyn FnMut(&dyn GestureConnection) -> bool) {
    cx.traverse_children(&GestureNodeTraverseKey, &mut |node| {
        let connection = node.with(|g: &mut GestureNode| g.connection.clone());
        match connection {
            Some(c) => block(&*c),
            None => true,
        }
    });
}

/// Whether a gesture above `cx`'s node is waiting to be decided (Compose's `hasWaitingParent`).
pub fn has_waiting_parent(cx: &NodeCx) -> bool {
    let mut waiting = false;
    traverse_ancestor_gestures(cx, &mut |connection| {
        waiting = connection.gesture_state() == GestureState::Waiting;
        !waiting
    });
    waiting
}
