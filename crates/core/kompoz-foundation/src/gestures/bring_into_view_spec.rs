//! Where a scrollable brings what asks to be seen (Compose's BringIntoViewSpec.kt and its Android actual,
//! BringIntoViewSpec.android.kt): how far it scrolls for an item at an offset of a size in a container of a size;
//! Android TV's pivot.
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's
//! `androidx/compose/foundation/gestures/BringIntoViewSpec.android.kt` (Copyright 2024 The Android Open Source Project,
//! Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use kompoz_animation::{AnimationSpec, spring};
use kompoz_runtime::KompozitionLocal;
use kompoz_ui::media_query::{LocalUiMediaScope, ViewingDistance};
use std::any::Any;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

/// How a scrollable brings something into view (Compose's BringIntoViewSpec): how far to scroll for an item
/// `offset` px from the container's start (its leading edge), `size` long, in a container `container_size` long
/// (positive: forward). By default just enough to show it, nothing if it shows or is bigger than the container.
/// Shared as `Rc<dyn BringIntoViewSpec>`; equal when their types say so.
pub trait BringIntoViewSpec: kompoz_runtime::kt::KtClassOf + Any + BringIntoViewSpecEq {
    /// The spring a scrollable animates along to bring things into view (Compose's deprecated
    /// `scrollAnimationSpec`: its customization is no longer supported; the default spring).
    fn scroll_animation_spec(&self) -> Arc<dyn AnimationSpec<f32>> {
        default_scroll_animation_spec()
    }

    /// How far to scroll (Compose's `calculateScrollDistance`).
    fn calculate_scroll_distance(&self, offset: f32, size: f32, container_size: f32) -> f32 {
        default_calculate_scroll_distance(offset, size, container_size)
    }
}

/// How specs compare (a blanket impl for every `PartialEq` one).
#[doc(hidden)]
pub trait BringIntoViewSpecEq {
    fn bring_into_view_spec_eq(&self, other: &dyn Any) -> bool;
    fn as_any(&self) -> &dyn Any;
}

impl<T: PartialEq + Any> BringIntoViewSpecEq for T {
    fn bring_into_view_spec_eq(&self, other: &dyn Any) -> bool {
        other.downcast_ref::<T>().is_some_and(|o| self == o)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl PartialEq for dyn BringIntoViewSpec {
    fn eq(&self, other: &dyn BringIntoViewSpec) -> bool {
        self.bring_into_view_spec_eq(other.as_any())
    }
}

impl fmt::Debug for dyn BringIntoViewSpec {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "BringIntoViewSpec")
    }
}

/// Whether two optional specs are the same.
pub(crate) fn same_spec(a: &Option<Rc<dyn BringIntoViewSpec>>, b: &Option<Rc<dyn BringIntoViewSpec>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => **a == **b,
        (None, None) => true,
        _ => false,
    }
}

/// The default spring (Compose's `DefaultScrollAnimationSpec`).
fn default_scroll_animation_spec() -> Arc<dyn AnimationSpec<f32>> {
    Arc::new(spring::<f32>())
}

/// Compose's `defaultCalculateScrollDistance`: nothing for an item that shows or is bigger than the container,
/// else the least scroll putting one of its edges on the container's.
pub fn default_calculate_scroll_distance(offset: f32, size: f32, container_size: f32) -> f32 {
    let trailing_edge = offset + size;
    let leading_edge = offset;
    if leading_edge >= 0.0 && trailing_edge <= container_size {
        // Visible already: no need to scroll.
        0.0
    } else if leading_edge < 0.0 && trailing_edge > container_size {
        // Visible but bigger than the container: no scroll.
        0.0
    } else if leading_edge.abs() < (trailing_edge - container_size).abs() {
        // The least scroll putting an edge on the container's.
        leading_edge
    } else {
        trailing_edge - container_size
    }
}

/// The default spec (Compose's DefaultBringIntoViewSpec).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct DefaultBringIntoViewSpec;

impl BringIntoViewSpec for DefaultBringIntoViewSpec {}

/// The spec the scrollables below bring things into view by unless given one (Compose's LocalBringIntoViewSpec, its
/// Android actual: a default computed where it is read): on a TV — the platform's media seen from far
/// ([`ViewingDistance::Far`], Android's `FEATURE_LEANBACK`, what Compose's actual reads) — the pivot
/// (`PivotBringIntoViewSpec`: what is focused kept 30 % into the container), elsewhere the default (Compose for
/// desktop's, everywhere off Android).
pub static LocalBringIntoViewSpec: KompozitionLocal<Rc<dyn BringIntoViewSpec>> = KompozitionLocal::new_computed(|s| {
    if s.current_value(&LocalUiMediaScope).viewing_distance() == ViewingDistance::Far {
        Rc::new(PivotBringIntoViewSpec)
    } else {
        Rc::new(DefaultBringIntoViewSpec)
    }
});

/// Android TV's spec (Compose's internal `PivotBringIntoViewSpec`): the item asking to be seen — the focused one, as
/// D-pad focus moves — has its leading edge kept 30 % of the way into the container (its own size times 0 before it),
/// or as far as it can be while it shows whole when it doesn't fit after that point.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct PivotBringIntoViewSpec;

impl PivotBringIntoViewSpec {
    /// Where in the container the leading edge goes, as a fraction of its size (Compose's `parentFraction`).
    const PARENT_FRACTION: f32 = 0.3;
    /// How much of the item goes before that point (Compose's `childFraction`).
    const CHILD_FRACTION: f32 = 0.0;
}

impl BringIntoViewSpec for PivotBringIntoViewSpec {
    fn calculate_scroll_distance(&self, offset: f32, size: f32, container_size: f32) -> f32 {
        let leading_edge_of_item_requesting_focus = offset;
        let trailing_edge_of_item_requesting_focus = offset + size;
        let size_of_item_requesting_focus =
            (trailing_edge_of_item_requesting_focus - leading_edge_of_item_requesting_focus).abs();
        let child_smaller_than_parent = size_of_item_requesting_focus <= container_size;
        let initial_target_for_leading_edge =
            Self::PARENT_FRACTION * container_size - (Self::CHILD_FRACTION * size_of_item_requesting_focus);
        let space_available_to_show_item = container_size - initial_target_for_leading_edge;
        let target_for_leading_edge =
            if child_smaller_than_parent && space_available_to_show_item < size_of_item_requesting_focus {
                container_size - size_of_item_requesting_focus
            } else {
                initial_target_for_leading_edge
            };
        leading_edge_of_item_requesting_focus - target_for_leading_edge
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pivot_keeps_the_item_30_percent_in() {
        let pivot = PivotBringIntoViewSpec;
        // A 100 px item at 500 in a 1000 px container: its leading edge to 300.
        assert_eq!(pivot.calculate_scroll_distance(500.0, 100.0, 1000.0), 200.0);
        // Before the pivot, scrolled back to it (even when it shows: the pivot moves it).
        assert_eq!(pivot.calculate_scroll_distance(100.0, 100.0, 1000.0), -200.0);
        assert_eq!(pivot.calculate_scroll_distance(300.0, 100.0, 1000.0), 0.0);
        // Too big to show whole after the pivot (800 of 1000): its trailing edge on the container's.
        assert_eq!(pivot.calculate_scroll_distance(600.0, 800.0, 1000.0), 400.0);
        // Bigger than the container: its leading edge on the pivot still.
        assert_eq!(pivot.calculate_scroll_distance(600.0, 1200.0, 1000.0), 300.0);
        // The default: only enough to show it.
        assert_eq!(DefaultBringIntoViewSpec.calculate_scroll_distance(500.0, 100.0, 1000.0), 0.0);
    }
}
