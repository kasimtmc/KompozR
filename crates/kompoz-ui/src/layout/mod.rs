//! Layout, as Compose's `androidx.compose.ui.layout`: measuring and placing, measure policies and intrinsics,
//! alignment lines, rulers and the window insets rulers, layout coordinates, lookahead (`LookaheadScope`, approach
//! layouts), graphics layers' properties, the
//! `Layout` composables and ui's layout modifiers (`layout {}`, `layout_id`, `on_size_changed`,
//! `on_globally_positioned`, `on_placed`, `z_index`, `on_layout_rect_changed`, `on_visibility_changed`,
//! `on_first_visible`, `layout_bounds`), and pinnable containers.

mod alignment_line;
mod composables;
pub(crate) mod content_needs;
mod coordinates;
mod layer;
mod lookahead;
mod measure;
mod modifiers;
mod pinnable;
mod ruler;
mod shown_area;
pub(crate) mod subcompose;
mod visibility;
mod window_insets_rulers;

pub use alignment_line::{AlignmentLine, FirstBaseline, HorizontalAlignmentLine, LastBaseline, VerticalAlignmentLine};
pub(crate) use composables::VirtualLayoutNode;
pub use composables::{
    Layout, MultiContentLayout, MultiContentMeasurePolicy, MultiMeasureLayout, layout_into, measure_policy,
};
#[doc(hidden)]
pub use content_needs::{
    ContentRole, FixedContentRole, LayoutNeeds, after_layout, asking_content_needs, content_needs_label_limit,
    content_needs_scroll_axis, content_needs_text_width, layout_needs, set_content_role, with_content_needs,
    with_unwrapped_labels,
};
pub use coordinates::LayoutCoordinates;
#[doc(hidden)]
pub use layer::LayerGeometry;
pub use layer::{
    CompositingStrategy, DefaultCameraDistance, GraphicsLayerScope, LayerBlock, LayerOutsets, TransformOrigin,
};
pub(crate) use layer::{layer_matrix, mul, rotation};
pub use lookahead::{
    ApproachIntrinsicMeasureScope, ApproachLayoutModifierNode, ApproachLayoutModifierNodeImpl, ApproachMeasureBlock,
    ApproachMeasureScope, LookaheadScope, PlacementApproachInProgress, approach_lookahead_measure,
};
pub(crate) use measure::{DefaultIntrinsicMeasurable, MinMax, Side};
pub use measure::{
    IntrinsicMeasurable, IntrinsicMeasureScope, Measurable, MeasurePolicy, MeasureResult, MeasureScope, PlaceTarget,
    Placeable, PlacementScope,
};
pub use modifiers::{
    LayoutIdKey, LayoutIdParentData, MeasureFn, OnGloballyPositionedNode, OnPlacedNode, OnSizeChangedNode, ZIndexNode,
};
pub use pinnable::{LocalPinnableContainer, PinnableContainer, PinnableContainerRef, PinnedHandle};
pub(crate) use ruler::RulerScopeState;
pub use ruler::{
    HorizontalRuler, IsRulerProvided, RectRulers, Ruler, RulerCalculation, RulerProvider, RulerScope, RulersBlock,
    VerticalRuler,
};
#[doc(hidden)]
pub use shown_area::{LocalShownArea, ShownArea, ShownAreaMoved, ShownAreaRef, keep_in_shown_area, shown_room};
pub use subcompose::{
    NoIntrinsicsMessage, PausedPrecomposition, PrecomposedSlotHandle, SlotId, SlotIdsSet, SlotKey, SubcomposeLayout,
    SubcomposeLayoutState, SubcomposeMeasureBlock, SubcomposeMeasureScope, SubcomposeSlotReusePolicy,
};
pub use visibility::{LayoutBoundsHolder, OnVisibilityChangedNode, on_visibility_changed_node};
pub(crate) use window_insets_rulers::window_insets_rulers;
pub use window_insets_rulers::{WindowInsetsAnimation, WindowInsetsRulers};

use crate::unit::Constraints;
use kompoz_graphics::{Density, IntSize};
use std::any::Any;

/// A node that measures and places what it wraps (Compose's LayoutModifierNode): `measurable` is the rest of the
/// chain and the layout itself. Its intrinsic sizes come, by default, from measuring with the wrapped content
/// answering with its own (Compose's MeasuringIntrinsics).
pub trait LayoutModifierNode: kompoz_runtime::kt::KtClassOf {
    fn measure(&mut self, scope: &MeasureScope, measurable: &dyn Measurable, constraints: Constraints)
    -> MeasureResult;

    fn min_intrinsic_width(
        &mut self,
        scope: &IntrinsicMeasureScope,
        measurable: &dyn IntrinsicMeasurable,
        height: i32,
    ) -> i32 {
        measuring_intrinsic(self, scope, measurable, MinMax::Min, Side::Width, height)
    }
    fn min_intrinsic_height(
        &mut self,
        scope: &IntrinsicMeasureScope,
        measurable: &dyn IntrinsicMeasurable,
        width: i32,
    ) -> i32 {
        measuring_intrinsic(self, scope, measurable, MinMax::Min, Side::Height, width)
    }
    fn max_intrinsic_width(
        &mut self,
        scope: &IntrinsicMeasureScope,
        measurable: &dyn IntrinsicMeasurable,
        height: i32,
    ) -> i32 {
        measuring_intrinsic(self, scope, measurable, MinMax::Max, Side::Width, height)
    }
    fn max_intrinsic_height(
        &mut self,
        scope: &IntrinsicMeasureScope,
        measurable: &dyn IntrinsicMeasurable,
        width: i32,
    ) -> i32 {
        measuring_intrinsic(self, scope, measurable, MinMax::Max, Side::Height, width)
    }
}

/// Compose's MeasuringIntrinsics: a layout modifier's intrinsic size, measured with what it wraps answering with
/// its intrinsic size.
fn measuring_intrinsic<N: LayoutModifierNode + ?Sized>(
    node: &mut N,
    scope: &IntrinsicMeasureScope,
    measurable: &dyn IntrinsicMeasurable,
    min_max: MinMax,
    side: Side,
    size: i32,
) -> i32 {
    let wrapped = DefaultIntrinsicMeasurable { measurable, min_max, side };
    let unbounded = content_needs::content_needs_unbounded();
    let constraints = match side {
        Side::Width => Constraints::new(0, unbounded, 0, size),
        Side::Height => Constraints::new(0, size, 0, unbounded),
    };
    let result = node.measure(&scope.for_intrinsics(), &wrapped, constraints);
    content_needs::content_needs_measured(match side {
        Side::Width => result.width,
        Side::Height => result.height,
    })
}

/// A node that tells the parent layout something about its child (Compose's ParentDataModifierNode): given what
/// the nodes after it said (`parent_data`), it returns what the parent gets.
pub trait ParentDataModifierNode: kompoz_runtime::kt::KtClassOf {
    fn modify_parent_data(&mut self, density: &Density, parent_data: Option<Box<dyn Any>>) -> Option<Box<dyn Any>>;
}

/// A node told about its layout's measurement and placement (Compose's LayoutAwareModifierNode).
pub trait LayoutAwareModifierNode: kompoz_runtime::kt::KtClassOf {
    /// The layout it belongs to was measured, to `size`.
    fn on_remeasured(&mut self, size: IntSize) {
        let _ = size;
    }
    /// It was placed; `coordinates` are its coordinator's.
    fn on_placed(&mut self, coordinates: &LayoutCoordinates) {
        let _ = coordinates;
    }
    /// Whether it wants `on_remeasured` (a node only placing says false, and its layout isn't measured again
    /// when it changes: Compose's OnPlacedNode).
    fn observes_remeasure(&self) -> bool {
        true
    }
}

/// A node told where its layout is after each layout pass that moved or resized it or an ancestor (Compose's
/// GlobalPositionAwareModifierNode).
pub trait GlobalPositionAwareModifierNode: kompoz_runtime::kt::KtClassOf {
    fn on_globally_positioned(&mut self, coordinates: &LayoutCoordinates);
}

/// A node told when its layout stops being placed (Compose's UnplacedAwareModifierNode).
pub trait UnplacedAwareModifierNode: kompoz_runtime::kt::KtClassOf {
    fn on_unplaced(&mut self);
}
