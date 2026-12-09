//! Fading edges (Vico's `FadingEdges`): the content fades out where more of it is scrolled out of view.

use crate::cartesian::context::CartesianDrawingContext;
use kompoz_animation::{Easing, FastOutSlowInEasing};
use kompoz_graphics::{BlendMode, Brush, Color, Dp, Rect, TileMode};
use kompoz_runtime::{kompozable, named, remember_keyed};
use kompoz_ui::draw::Paint;
use std::fmt;
use std::sync::Arc;

/// The width of an edge by default (Vico's `FADING_EDGE_WIDTH_DP`).
const EdgeWidth: Dp = Dp(32.0);
/// How far the content is scrolled from an end before its edge there shows fully (Vico's
/// `FADING_EDGE_VISIBILITY_THRESHOLD_DP`).
const VisibilityThreshold: Dp = Dp(16.0);

/// The layers' content faded out at its start and end where more of it is there, the edges `start_width` and
/// `end_width` wide; each shows as the content is scrolled from that end up to `visibility_threshold`, along
/// `visibility_easing` (Vico's `FadingEdges`). Only where the chart scrolls.
#[derive(Clone)]
pub struct FadingEdges {
    pub start_width: Dp,
    pub end_width: Dp,
    pub visibility_threshold: Dp,
    pub visibility_easing: Arc<dyn Easing>,
}

impl PartialEq for FadingEdges {
    fn eq(&self, o: &Self) -> bool {
        let (a, b) = (&self.visibility_easing, &o.visibility_easing);
        // (an easing of no state is one easing: FastOutSlowInEasing made again)
        let same_easing = Arc::ptr_eq(a, b)
            || a.equals(b.as_any())
            || (a.as_any().type_id() == b.as_any().type_id() && size_of_val(a.as_any()) == 0);
        self.start_width == o.start_width
            && self.end_width == o.end_width
            && self.visibility_threshold == o.visibility_threshold
            && same_easing
    }
}

impl fmt::Debug for FadingEdges {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FadingEdges({:?}, {:?}, {:?})", self.start_width, self.end_width, self.visibility_threshold)
    }
}

/// Fading edges `start_width` and `end_width` wide. Panics for a negative width, as Vico throws.
///
/// Kotlin: `FadingEdges(startWidth: Dp = 32.dp, endWidth: Dp = 32.dp, visibilityThreshold: Dp = 16.dp, visibilityEasing: Easing = FastOutSlowInEasing)`
#[named(type)]
pub fn FadingEdges(
    #[default(EdgeWidth)] start_width: Dp,
    #[default(EdgeWidth)] end_width: Dp,
    #[default(VisibilityThreshold)] visibility_threshold: Dp,
    #[default(Arc::new(FastOutSlowInEasing))] visibility_easing: Arc<dyn Easing>,
) -> FadingEdges {
    new_fading_edges(start_width, end_width, visibility_threshold, visibility_easing)
}

#[track_caller]
fn new_fading_edges(
    start_width: Dp,
    end_width: Dp,
    visibility_threshold: Dp,
    visibility_easing: Arc<dyn Easing>,
) -> FadingEdges {
    assert!(start_width.0 >= 0.0, "kompoz: FadingEdges: `startWidth` must be nonnegative");
    assert!(end_width.0 >= 0.0, "kompoz: FadingEdges: `endWidth` must be nonnegative");
    FadingEdges { start_width, end_width, visibility_threshold, visibility_easing }
}

/// Fading edges `width` wide at both ends (Vico's other `FadingEdges`).
///
/// Kotlin: `FadingEdges(width: Dp = 32.dp, visibilityThreshold: Dp = 16.dp, visibilityEasing: Easing = FastOutSlowInEasing)`
#[named]
pub fn fading_edges_of_width(
    #[default(EdgeWidth)] width: Dp,
    #[default(VisibilityThreshold)] visibility_threshold: Dp,
    #[default(Arc::new(FastOutSlowInEasing))] visibility_easing: Arc<dyn Easing>,
) -> FadingEdges {
    new_fading_edges(width, width, visibility_threshold, visibility_easing)
}

impl FadingEdges {
    /// Fades the layers' content out at its edges (in the layer the chart saved for it).
    pub(crate) fn draw(&self, context: &mut CartesianDrawingContext<'_, '_>) {
        if !context.scroll_enabled {
            return;
        }
        let (layer, threshold) = (context.layer_bounds, context.px(self.visibility_threshold));
        // (from the start and from the end, the content scrolled: right to left, the values are negative)
        let from_start = context.sign() * context.scroll;
        let to_end = context.sign() * (context.get_max_scroll_distance() - context.scroll);
        let ltr = context.is_ltr();
        let alpha = |scrolled: f32| {
            let fraction = if threshold <= 0.0 { 1.0 } else { (scrolled / threshold).min(1.0) };
            self.visibility_easing.transform(fraction)
        };
        let (start, end) = (context.px(self.start_width), context.px(self.end_width));
        if start > 0.0 && from_start > 0.0 {
            let (left, right) = if ltr { (layer.left, layer.left + start) } else { (layer.right - start, layer.right) };
            draw_edge(context, Rect { left, right, ..layer }, ltr, alpha(from_start));
        }
        if end > 0.0 && to_end > 0.0 {
            let (left, right) = if ltr { (layer.right - end, layer.right) } else { (layer.left, layer.left + end) };
            draw_edge(context, Rect { left, right, ..layer }, !ltr, alpha(to_end));
        }
    }
}

/// An edge in `rect`, opaque (by `alpha`) at its left where `faded_left`, else at its right.
fn draw_edge(context: &mut CartesianDrawingContext<'_, '_>, rect: Rect, faded_left: bool, alpha: f32) {
    let faded = kompoz_runtime::named_args!(Color::Black.copy(alpha = alpha));
    let colors = if faded_left { [faded, Color::Transparent] } else { [Color::Transparent, faded] };
    let brush = Brush::horizontal_gradient(&colors, rect.left, rect.right, TileMode::Clamp);
    let shader = brush.create_shader(context.canvas_size);
    let paint = Paint { shader: Some(shader), blend_mode: BlendMode::DstOut, ..Paint::default() };
    context.scope.canvas().draw_rect(rect, &paint);
}

/// Fading edges remembered for their values (Vico's `rememberFadingEdges`).
#[kompozable]
pub fn remember_fading_edges(
    #[default(EdgeWidth)] start_width: Dp,
    #[default(EdgeWidth)] end_width: Dp,
    #[default(VisibilityThreshold)] visibility_threshold: Dp,
    #[default(Arc::new(FastOutSlowInEasing))] visibility_easing: Arc<dyn Easing>,
) -> FadingEdges {
    let made = new_fading_edges(start_width, end_width, visibility_threshold, visibility_easing);
    remember_keyed(made.clone(), move || made)
}

/// Fading edges `width` wide at both ends, remembered (Vico's other `rememberFadingEdges`).
///
/// Kotlin: `rememberFadingEdges(width: Dp = 32.dp, visibilityThreshold: Dp = 16.dp, visibilityEasing: Easing = FastOutSlowInEasing)`
#[kompozable]
pub fn remember_fading_edges_of_width(
    #[default(EdgeWidth)] width: Dp,
    #[default(VisibilityThreshold)] visibility_threshold: Dp,
    #[default(Arc::new(FastOutSlowInEasing))] visibility_easing: Arc<dyn Easing>,
) -> FadingEdges {
    let made = new_fading_edges(width, width, visibility_threshold, visibility_easing);
    remember_keyed(made.clone(), move || made)
}
