//! `Modifier.smooth_reflow`: a layout that glides to its new place when a reflow moves it — a row wrapping, a pane
//! appearing at a size class — and follows the window at once otherwise, so a drag of the window's edge stays
//! direct while a breakpoint's change of layout is animated.

use crate::policy::SmoothScalingPolicy;
use crate::scaling::{LocalSmoothScaling, SmoothScalingInfo};
use kompoz_animation::{Animatable, AnimationSpec, AnimationVector2D, Spring, VectorConverter, VisibilityThreshold};
use kompoz_coroutines::{CoroutineScope, CoroutineStart};
use kompoz_graphics::{IntSize, Offset};
use kompoz_runtime::{named, named_args};
use kompoz_ui::layout::{
    ApproachLayoutModifierNode, ApproachMeasureScope, LayoutCoordinates, LayoutModifierNode, Measurable, MeasureResult,
    MeasureScope, PlacementScope, approach_lookahead_measure,
};
use kompoz_ui::{Constraints, Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// Whether a move of a layout from `before` to `after` (px, in the scope) is a jump of a reflow rather than the
/// window's own change carrying it: further, on either axis, than the container changed by (`container_before` →
/// `container_after`) and `threshold` px more. A layout pinned to the far edge or centred moves with the container
/// by at most its change; one that moves more was laid out somewhere else.
///
/// Kotlin: `isReflowJump(before: Offset, after: Offset, containerBefore: IntSize, containerAfter: IntSize, threshold: Float): Boolean`
pub fn is_reflow_jump(
    before: Offset,
    after: Offset,
    container_before: IntSize,
    container_after: IntSize,
    threshold: f32,
) -> bool {
    let (dx, dy) = ((after.x - before.x).abs(), (after.y - before.y).abs());
    let cw = (container_after.width - container_before.width).abs() as f32;
    let ch = (container_after.height - container_before.height).abs() as f32;
    dx > cw + threshold || dy > ch + threshold
}

/// The modifiers of a smoothly scaling UI's reflows (KompozR's own).
#[named(trait ReflowModifiers)]
impl Modifier {
    /// Glides the layout to its new place when a reflow moves it (KompozR's own; Compose's `animateBounds`, made for
    /// a window that changes size): under a [`SmoothScaling`](crate::SmoothScaling) whose policy's `reflow` is on, a
    /// move further than the window's own change by the policy's `jump_threshold` (a row wrapping, a column becoming
    /// a row at a size class) is animated with a spring that doesn't bounce, from where the layout is shown; a move
    /// the window's change explains (a drag of its edge) is followed at once, as is any change of size (a layout is
    /// never shown at a size it wasn't laid out for), and scrolling isn't animated. Elsewhere, or not `enabled`, it
    /// does nothing.
    ///
    /// Kotlin: `smoothReflow(enabled: Boolean = true)`
    fn smooth_reflow(self, #[default(true)] enabled: bool) -> Modifier {
        self.then_element(SmoothReflowElement { enabled })
    }
}

#[derive(PartialEq)]
struct SmoothReflowElement {
    enabled: bool,
}

impl ModifierNodeElement for SmoothReflowElement {
    type Node = SmoothReflowNode;
    fn create(&self) -> SmoothReflowNode {
        SmoothReflowNode { enabled: self.enabled, info: None, handle: None, motion: Rc::new(Motion::default()) }
    }
    fn update(&self, node: &mut SmoothReflowNode) {
        node.enabled = self.enabled;
    }
    fn name(&self) -> &'static str {
        "smoothReflow"
    }
}

/// How long after the container changed a move counts as caused by it, ns: a reflow comes a frame or two after the
/// window's change that causes it (the composition reading the size, then the layout).
const CHANGE_WINDOW_NANOS: i64 = 50_000_000;

/// A container's sizes as they changed, each with the frame time it was first seen at.
#[derive(Default)]
pub(crate) struct ContainerHistory(RefCell<std::collections::VecDeque<(i64, IntSize)>>);

impl ContainerHistory {
    /// Takes the container's size at frame time `now`; the sizes it had over the last [`CHANGE_WINDOW_NANOS`] (and
    /// just before), the one now with them: what a move is told from the window's change by.
    pub(crate) fn record(&self, now: i64, size: IntSize) -> Vec<IntSize> {
        let mut history = self.0.borrow_mut();
        if history.back().is_none_or(|(_, s)| *s != size) {
            history.push_back((now, size));
        }
        // (the last size seen before the window is where it starts)
        while history.len() > 1 && history[1].0 < now - CHANGE_WINDOW_NANOS {
            history.pop_front();
        }
        history.iter().map(|(_, s)| *s).collect()
    }

    pub(crate) fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

/// Where a layout is going in the scope and where it is shown on its way.
#[derive(Default)]
pub(crate) struct Motion {
    /// Its last lookahead position in the scope (px).
    target: Cell<Option<Offset>>,
    /// The container's sizes as they changed, with the frame times they were seen at.
    containers: ContainerHistory,
    animatable: RefCell<Option<Animatable<Offset, AnimationVector2D>>>,
}

impl Motion {
    pub(crate) fn running(&self) -> bool {
        self.animatable.borrow().as_ref().is_some_and(|a| a.is_running())
    }

    /// Takes the new target (`container` the size of what it is in then): a jump starts (or turns) the animation
    /// from where it is shown; a running animation follows a target that moves with the window; otherwise it is
    /// there at once.
    pub(crate) fn retarget(
        &self,
        policy: &SmoothScalingPolicy,
        scope: &CoroutineScope,
        target: Offset,
        container: IntSize,
        density: f32,
    ) {
        let now = scope.dispatcher().now();
        let from = self.containers.record(now, container);
        let Some(before) = self.target.replace(Some(target)) else { return };
        if before == target {
            return;
        }
        let threshold = policy.jump_threshold.0 * density;
        let jump = policy.reflow && from.iter().all(|f| is_reflow_jump(before, target, *f, container, threshold));
        let running = self.running();
        if !jump && !running {
            return;
        }
        let animatable = self
            .animatable
            .borrow_mut()
            .get_or_insert_with(|| Animatable::new(before, Offset::VectorConverter, None, "smoothReflow"))
            .clone();
        if !running {
            // (from where it was shown: the place before, on the way from nowhere)
            let start = animatable.clone();
            named_args!(scope.launch(start = CoroutineStart::UNDISPATCHED, async move {
                start.snap_to(before).await;
            }));
        }
        let spec: Arc<dyn AnimationSpec<Offset>> = Arc::new(named_args!(kompoz_animation::spring(
            damping_ratio = Spring::DampingRatioNoBouncy,
            stiffness = Spring::StiffnessMediumLow,
            visibility_threshold = Some(Offset::VisibilityThreshold)
        )));
        let running = animatable.clone();
        named_args!(scope.launch(start = CoroutineStart::UNDISPATCHED, async move {
            named_args!(running.animate_to(target, animation_spec = spec)).await;
        }));
    }

    /// Where it is shown now, if it isn't where it is going.
    pub(crate) fn shown(&self) -> Option<Offset> {
        let animatable = self.animatable.borrow();
        animatable.as_ref().filter(|a| a.is_running()).map(|a| a.value())
    }
}

struct SmoothReflowNode {
    enabled: bool,
    info: Option<SmoothScalingInfo>,
    handle: Option<NodeHandle>,
    motion: Rc<Motion>,
}

impl ModifierNode for SmoothReflowNode {
    node_capabilities!(layout, approach_layout);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.info = cx.current_value_of(&LocalSmoothScaling);
        self.handle = Some(cx.handle());
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.motion.target.set(None);
        self.motion.containers.clear();
    }
}

impl LayoutModifierNode for SmoothReflowNode {
    fn measure(
        &mut self,
        scope: &MeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        approach_lookahead_measure(scope, measurable, constraints)
    }
}

/// The coordinates of `info`'s lookahead scope if `coordinates` are in it (a popup's, a nested scope's, aren't).
fn scope_coordinates_over(
    info: &SmoothScalingInfo,
    placement: &PlacementScope,
    coordinates: &LayoutCoordinates,
) -> Option<LayoutCoordinates> {
    let scope = info.lookahead_scope()?;
    let scope_coordinates = scope.lookahead_scope_coordinates(placement);
    let mut current = coordinates.parent_coordinates();
    while let Some(c) = current {
        if c == scope_coordinates {
            return Some(scope_coordinates);
        }
        current = c.parent_coordinates();
    }
    None
}

impl ApproachLayoutModifierNode for SmoothReflowNode {
    fn is_measurement_approach_in_progress(&mut self, _lookahead_size: IntSize) -> bool {
        // (its size is the lookahead's at once)
        false
    }

    fn is_placement_approach_in_progress(
        &mut self,
        scope: &PlacementScope,
        _lookahead_coordinates: &LayoutCoordinates,
    ) -> bool {
        let (Some(info), Some(handle)) = (self.info.as_ref(), self.handle.as_ref()) else { return false };
        if !self.enabled {
            return false;
        }
        let Some(coordinates) = scope.coordinates() else { return false };
        let Some(scope_coordinates) = scope_coordinates_over(info, scope, &coordinates) else { return false };
        let Some(lookahead) = info.lookahead_scope() else { return false };
        // (scrolling left out: a scroll isn't a reflow)
        let target = lookahead.local_lookahead_position_of(&scope_coordinates, &coordinates, Offset::Zero, false);
        let Some(coroutine_scope) = handle.coroutine_scope() else { return false };
        let policy = info.policy();
        self.motion.retarget(&policy, &coroutine_scope, target, info.container_size(), handle.density().density);
        self.motion.running()
    }

    fn approach_measure(
        &mut self,
        scope: &ApproachMeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        let placeable = measurable.measure(constraints);
        let (info, motion) = (self.info.clone(), self.motion.clone());
        scope.layout(placeable.width(), placeable.height(), move |p: &PlacementScope| {
            let shown = motion.shown();
            let offset = match (shown, info.as_ref(), p.coordinates()) {
                (Some(shown), Some(info), Some(coordinates)) => match scope_coordinates_over(info, p, &coordinates) {
                    Some(scope_coordinates) => {
                        let at = scope_coordinates.local_position_of_with(&coordinates, Offset::Zero, false);
                        shown - at
                    }
                    None => Offset::Zero,
                },
                _ => Offset::Zero,
            };
            p.place(&placeable, offset.x.round() as i32, offset.y.round() as i32);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_s_change_counts_for_a_while() {
        let h = ContainerHistory::default();
        let (a, b, c) = (IntSize::new(600, 600), IntSize::new(300, 600), IntSize::new(290, 600));
        assert_eq!(h.record(0, a), vec![a]);
        assert_eq!(h.record(1_000_000_000, b), vec![a, b], "the size before the change counts");
        assert_eq!(h.record(1_016_000_000, b), vec![a, b], "a frame after");
        assert_eq!(h.record(1_060_000_000, b), vec![b], "the change long gone");
        assert_eq!(h.record(1_070_000_000, c), vec![b, c]);
        h.clear();
        assert_eq!(h.record(2_000_000_000, c), vec![c]);
    }

    #[test]
    fn the_window_s_own_change_is_not_a_jump() {
        let (a, b) = (IntSize::new(800, 600), IntSize::new(780, 600));
        // (pinned to the right: moves with the window)
        assert!(!is_reflow_jump(Offset::new(700.0, 10.0), Offset::new(680.0, 10.0), a, b, 8.0));
        // (centred: half of it)
        assert!(!is_reflow_jump(Offset::new(400.0, 10.0), Offset::new(390.0, 10.0), a, b, 8.0));
        // (a little more, within the threshold: rounding, a fluid spacing)
        assert!(!is_reflow_jump(Offset::new(700.0, 10.0), Offset::new(674.0, 10.0), a, b, 8.0));
        // (wrapped to the next line)
        assert!(is_reflow_jump(Offset::new(700.0, 10.0), Offset::new(0.0, 60.0), a, b, 8.0));
        // (the window unchanged: any move past the threshold)
        assert!(is_reflow_jump(Offset::new(0.0, 0.0), Offset::new(9.0, 0.0), a, a, 8.0));
        assert!(!is_reflow_jump(Offset::new(0.0, 0.0), Offset::new(8.0, 0.0), a, a, 8.0));
    }
}
