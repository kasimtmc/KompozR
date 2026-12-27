//! A focus ring's stroke (Compose's material3-ripple Border.kt, foundation's BorderLogic with an inset): a border
//! `inset` in from an outline's edge, `width` wide, both read as it is drawn (an animated ring redraws without being
//! worked out again), what it draws worked out again only for another brush or outline.
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/material3/internal/ripple/Border.kt`
//! (Copyright 2026 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for
//! KompozR (see NOTICE).

use kompoz_graphics::{
    BlendMode, Brush, CornerRadius, Dp, IntSize, Offset, Outline, Path, PathDirection, PathOperation, RoundRect, Size,
};
use kompoz_ui::draw::{DefaultBlendMode, DrawScope, DrawStyle, Fill, GraphicsLayer, Stroke};
use kompoz_ui::graphics_context::ClipOp;
use kompoz_ui::layout::CompositingStrategy;

/// What a border draws, worked out for an outline (Compose's cached `drawBorder` lambdas).
enum BorderDraw {
    /// A generic outline's (createDrawGenericBorder): the path stroked twice the width and inset, less the inset's
    /// stroke and what is outside the path, in an offscreen layer.
    Generic { path: Path, mask_path: Path, bounds: kompoz_graphics::Rect, bounds_size: IntSize },
    /// A rounded rect of one radius (the simple createDrawRoundRectBorder).
    SimpleRoundRect(RoundRect),
    /// A rounded rect of several radii: a ring path, made again for another width.
    RoundRect { round_rect: RoundRect, last_stroke_width: f32, ring: Option<Path> },
    /// A rect (createDrawRectBorder).
    Rect,
}

/// One border's drawing (Compose's BorderLogic), kept across draws.
#[derive(Default)]
pub(crate) struct BorderLogic {
    last_brush: Option<Brush>,
    last_outline: Option<Outline>,
    draw: Option<BorderDraw>,
}

/// Compose's CornerRadius.shrink: less `value`, not below 0.
fn shrink(c: CornerRadius, value: f32) -> CornerRadius {
    CornerRadius::new((c.x - value).max(0.0), (c.y - value).max(0.0))
}

fn stroke(width: f32) -> DrawStyle {
    Stroke::new(width, Stroke::DefaultMiter, Stroke::DefaultCap, Stroke::DefaultJoin, None).into()
}

impl BorderLogic {
    /// Draws a border `width` wide, `inset` in from `outline`'s edge, painted by `brush`; a layer from
    /// `layer_provider` for a generic outline (Compose's `drawBorder`).
    pub(crate) fn draw_border(
        &mut self,
        scope: &mut DrawScope<'_>,
        width: Dp,
        inset: Dp,
        brush: &Brush,
        layer_provider: &mut dyn FnMut() -> GraphicsLayer,
        outline: &Outline,
    ) {
        if self.last_brush.as_ref() != Some(brush) || self.last_outline.as_ref() != Some(outline) || self.draw.is_none()
        {
            self.last_brush = Some(brush.clone());
            self.last_outline = Some(outline.clone());
            self.draw = Some(match outline {
                Outline::Generic(path) => {
                    let bounds = path.get_bounds();
                    let mut bounds_path = Path::new();
                    bounds_path.add_rect(bounds, PathDirection::CounterClockwise);
                    let mut mask_path = Path::new();
                    mask_path.op(&bounds_path, path, PathOperation::Difference);
                    let bounds_size = IntSize::new(bounds.width().ceil() as i32, bounds.height().ceil() as i32);
                    BorderDraw::Generic { path: path.clone(), mask_path, bounds, bounds_size }
                }
                Outline::Rounded(rr) if rr.is_simple() => BorderDraw::SimpleRoundRect(*rr),
                Outline::Rounded(rr) => {
                    BorderDraw::RoundRect { round_rect: *rr, last_stroke_width: f32::NAN, ring: None }
                }
                Outline::Rectangle(_) => BorderDraw::Rect,
            });
        }
        let size = scope.size();
        let density = scope.density();
        // (Compose's strokeInsetPx and strokeWidthPx: whole pixels, a hairline one, no wider than half of what the
        // inset leaves)
        let stroke_inset = density.to_px(inset).ceil();
        let width_px = if width == Dp::Hairline { 1.0 } else { density.to_px(width).ceil() };
        let stroke_width = width_px.min(((size.min_dimension() - stroke_inset * 2.0) / 2.0).ceil()).max(0.0);
        // (the stroke wider than the area: the whole shape filled)
        let fill_area = stroke_inset == 0.0 && stroke_width * 2.0 > size.min_dimension();
        let half = stroke_width / 2.0;
        let top_left = Offset::new(half + stroke_inset, half + stroke_inset);
        let border_size =
            Size::new(size.width - stroke_width - stroke_inset * 2.0, size.height - stroke_width - stroke_inset * 2.0);
        let draw = self.draw.as_mut().expect("a border drawing");
        match draw {
            BorderDraw::Generic { path, mask_path, bounds, bounds_size } => {
                if fill_area {
                    scope.draw_path_with(path, brush.clone(), 1.0, Fill, None, DefaultBlendMode);
                    return;
                }
                let layer = layer_provider();
                layer.set_compositing_strategy(CompositingStrategy::Offscreen);
                let (left, top, layer_size) = (bounds.left, bounds.top, *bounds_size);
                scope.translate_with(left, top, |s| {
                    s.record_with(&layer, layer_size, |r| {
                        r.translate_with(-left, -top, |t| {
                            // A stroke twice the width and inset centred on the path draws both sides of it; the
                            // inset's own stroke cleared, then what is outside the path.
                            t.draw_path_with(
                                path,
                                brush.clone(),
                                1.0,
                                stroke((stroke_width + stroke_inset) * 2.0),
                                None,
                                DefaultBlendMode,
                            );
                            t.draw_path_with(
                                path,
                                brush.clone(),
                                1.0,
                                stroke(stroke_inset * 2.0),
                                None,
                                BlendMode::Clear,
                            );
                            let (w, h) = (t.size().width, t.size().height);
                            let center = t.center();
                            // (scaled a little to cover the background the cleared outer stroke may leave)
                            t.scale_with((w + 1.0) / w, (h + 1.0) / h, center, |c| {
                                c.draw_path_with(mask_path, brush.clone(), 1.0, Fill, None, BlendMode::Clear);
                            });
                        });
                    });
                    s.draw_layer(&layer);
                });
            }
            BorderDraw::SimpleRoundRect(rr) => {
                let corner = shrink(rr.top_left_corner_radius, stroke_inset);
                if fill_area {
                    scope.draw_round_rect_with(
                        brush.clone(),
                        Offset::Zero,
                        size,
                        corner,
                        1.0,
                        Fill,
                        None,
                        DefaultBlendMode,
                    );
                } else if corner.x < half {
                    // (a corner tighter than half the stroke: the inside of the stroke would be sharp — a filled
                    // rounded rect, its inside clipped out)
                    scope.clip_rect_with(
                        stroke_width,
                        stroke_width,
                        size.width - stroke_width,
                        size.height - stroke_width,
                        ClipOp::Difference,
                        |s| {
                            s.draw_round_rect_with(
                                brush.clone(),
                                Offset::Zero,
                                size,
                                corner,
                                1.0,
                                Fill,
                                None,
                                DefaultBlendMode,
                            )
                        },
                    );
                } else {
                    scope.draw_round_rect_with(
                        brush.clone(),
                        top_left,
                        border_size,
                        shrink(corner, half),
                        1.0,
                        stroke(stroke_width),
                        None,
                        DefaultBlendMode,
                    );
                }
            }
            BorderDraw::RoundRect { round_rect, last_stroke_width, ring } => {
                if *last_stroke_width != stroke_width || ring.is_none() {
                    *ring = Some(create_round_rect_path(round_rect, stroke_width, stroke_inset, fill_area));
                    *last_stroke_width = stroke_width;
                }
                let ring = ring.as_ref().expect("a ring");
                scope.draw_path_with(ring, brush.clone(), 1.0, Fill, None, DefaultBlendMode);
            }
            BorderDraw::Rect => {
                // (a stroke is centred on its geometry: moved in by half of it; the whole area where it fills it)
                let (at, rect_size, style) =
                    if fill_area { (Offset::Zero, size, Fill) } else { (top_left, border_size, stroke(stroke_width)) };
                scope.draw_rect_with(brush.clone(), at, rect_size, 1.0, style, None, DefaultBlendMode);
            }
        }
    }
}

/// A rounded rect inset by `inset`, less its inside past `stroke_width` more (Compose's createRoundRectPath): all
/// of it where the border fills it.
fn create_round_rect_path(rr: &RoundRect, stroke_width: f32, inset: f32, fill_area: bool) -> Path {
    let mut outer = Path::new();
    outer.add_round_rect(&inset_round_rect(inset, rr), PathDirection::CounterClockwise);
    if fill_area {
        return outer;
    }
    let mut inner = Path::new();
    inner.add_round_rect(&inset_round_rect(stroke_width + inset, rr), PathDirection::CounterClockwise);
    let mut ring = Path::new();
    ring.op(&outer, &inner, PathOperation::Difference);
    ring
}

/// Compose's createInsetRoundedRect: `rr`'s size less `width` on each side (from the origin), its radii shrunk.
fn inset_round_rect(width: f32, rr: &RoundRect) -> RoundRect {
    RoundRect {
        left: width,
        top: width,
        right: rr.width() - width,
        bottom: rr.height() - width,
        top_left_corner_radius: shrink(rr.top_left_corner_radius, width),
        top_right_corner_radius: shrink(rr.top_right_corner_radius, width),
        bottom_right_corner_radius: shrink(rr.bottom_right_corner_radius, width),
        bottom_left_corner_radius: shrink(rr.bottom_left_corner_radius, width),
    }
}
