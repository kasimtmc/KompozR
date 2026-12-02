//! A pane's margins, as Compose's adaptive-layout PaneMargins.kt (1.4.0-alpha03, published there since 1.4):
//! [`PaneMargins`] — where a scaffold may put a pane's edges, kept inside fixed margins and insets given as
//! [`RectRulers`] — which [`PaneScaffoldScope::pane_margins`](crate::layout::PaneScaffoldScope::pane_margins) gives
//! a pane through its parent data.

use kompoz_foundation::layout::PaddingValues;
use kompoz_graphics::{Density, LayoutDirection};
use kompoz_ui::layout::{PlacementScope, RectRulers};
use std::fmt;
use std::rc::Rc;

/// Where a pane's edges may go (Compose's sealed interface `PaneMargins`): each edge from where the scaffold
/// measured it and where the scaffold's edge is, while placing. [`PaneMargins::Unspecified`] leaves them where they
/// were measured (a pane may touch the scaffold's edges); the others are made by
/// [`PaneScaffoldScope::pane_margins`](crate::layout::PaneScaffoldScope::pane_margins). Kotlin's sealed interface
/// with one private implementation is a struct here (none can be made but these two kinds); equal by identity, as
/// Kotlin's classes without `equals`.
#[derive(Clone)]
pub struct PaneMargins(Option<Rc<PaneMarginsImpl>>);

impl PaneMargins {
    /// No margins (Compose's companion's `PaneMargins.Unspecified`): the pane's position isn't affected, its edges
    /// may touch the scaffold's.
    pub const Unspecified: PaneMargins = PaneMargins(None);

    /// Margins of fixed margins and insets (Compose's internal `PaneMarginsImpl`'s constructor).
    pub(crate) fn of(
        fixed_margins: PaddingValues,
        insets: Vec<RectRulers>,
        density: &Density,
        layout_direction: LayoutDirection,
    ) -> PaneMargins {
        PaneMargins(Some(Rc::new(PaneMarginsImpl::new(fixed_margins, insets, density, layout_direction))))
    }

    /// The pane's left edge (Compose's `Placeable.PlacementScope.getPaneLeft`).
    pub fn get_pane_left(&self, p: &PlacementScope, measured_left: i32) -> i32 {
        self.0.as_ref().map_or(measured_left, |m| m.get_pane_left(p, measured_left))
    }

    /// The pane's top edge (Compose's `getPaneTop`).
    pub fn get_pane_top(&self, p: &PlacementScope, measured_top: i32) -> i32 {
        self.0.as_ref().map_or(measured_top, |m| m.get_pane_top(p, measured_top))
    }

    /// The pane's right edge, the parent's right edge being `parent_right` (Compose's `getPaneRight`).
    pub fn get_pane_right(&self, p: &PlacementScope, measured_right: i32, parent_right: i32) -> i32 {
        self.0.as_ref().map_or(measured_right, |m| m.get_pane_right(p, measured_right, parent_right))
    }

    /// The pane's bottom edge, the parent's bottom edge being `parent_bottom` (Compose's `getPaneBottom`).
    pub fn get_pane_bottom(&self, p: &PlacementScope, measured_bottom: i32, parent_bottom: i32) -> i32 {
        self.0.as_ref().map_or(measured_bottom, |m| m.get_pane_bottom(p, measured_bottom, parent_bottom))
    }
}

impl PartialEq for PaneMargins {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl fmt::Debug for PaneMargins {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.0 {
            None => f.write_str("PaneMargins.Unspecified"),
            Some(m) => write!(f, "PaneMarginsImpl@{:p}", Rc::as_ptr(m)),
        }
    }
}

/// Fixed margins and insets' rulers (Compose's internal class `PaneMarginsImpl`): each edge kept inside both (the
/// fixed margins rounded to px in the density, left and right by the layout direction).
pub(crate) struct PaneMarginsImpl {
    fixed_margin_left: i32,
    fixed_margin_top: i32,
    fixed_margin_right: i32,
    fixed_margin_bottom: i32,
    rulers: Vec<RectRulers>,
}

impl PaneMarginsImpl {
    pub(crate) fn new(
        fixed_margins: PaddingValues,
        insets: Vec<RectRulers>,
        density: &Density,
        layout_direction: LayoutDirection,
    ) -> PaneMarginsImpl {
        PaneMarginsImpl {
            fixed_margin_left: density.round_to_px(fixed_margins.calculate_left_padding(layout_direction)),
            fixed_margin_top: density.round_to_px(fixed_margins.calculate_top_padding()),
            fixed_margin_right: density.round_to_px(fixed_margins.calculate_right_padding(layout_direction)),
            fixed_margin_bottom: density.round_to_px(fixed_margins.calculate_bottom_padding()),
            rulers: insets,
        }
    }

    fn get_pane_left(&self, p: &PlacementScope, measured_left: i32) -> i32 {
        let insets = self.rulers.iter().map(|r| round_to_int(r.left.current(p, 0.0))).max().unwrap_or(0);
        measured_left.max(self.fixed_margin_left).max(insets)
    }

    fn get_pane_top(&self, p: &PlacementScope, measured_top: i32) -> i32 {
        let insets = self.rulers.iter().map(|r| round_to_int(r.top.current(p, 0.0))).max().unwrap_or(0);
        measured_top.max(self.fixed_margin_top).max(insets)
    }

    fn get_pane_right(&self, p: &PlacementScope, measured_right: i32, parent_right: i32) -> i32 {
        let insets =
            self.rulers.iter().map(|r| round_to_int(r.right.current(p, f32::MAX))).min().unwrap_or(parent_right);
        measured_right.min(parent_right - self.fixed_margin_right).min(insets)
    }

    fn get_pane_bottom(&self, p: &PlacementScope, measured_bottom: i32, parent_bottom: i32) -> i32 {
        let insets =
            self.rulers.iter().map(|r| round_to_int(r.bottom.current(p, f32::MAX))).min().unwrap_or(parent_bottom);
        measured_bottom.min(parent_bottom - self.fixed_margin_bottom).min(insets)
    }
}

/// Kotlin's `Float.roundToInt()`: half up (a ruler's `Float.MAX_VALUE` default saturates to `Int.MAX_VALUE`, as
/// Kotlin's).
fn round_to_int(value: f32) -> i32 {
    (value + 0.5).floor() as i32
}
