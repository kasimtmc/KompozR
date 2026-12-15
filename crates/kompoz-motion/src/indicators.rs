//! KompozR's own animated progress indicators (not Compose's: Compose has the plain, wavy and loading ones): a
//! striped bar whose stripes run along it ([`StripedLinearProgressIndicator`]), a bar of segments
//! ([`SegmentedLinearProgressIndicator`]), a bar that pulses ([`PulsingLinearProgressIndicator`]), a ring drawn with a
//! sweep gradient ([`GradientCircularProgressIndicator`]) and a row of dots ([`DotsProgressIndicator`]); each
//! determinate (a progress read as it draws, as Compose's `progress: () -> Float`) and indeterminate (its
//! `Indeterminate…` form, Kotlin's overload without `progress`), in the theme's colors by default
//! ([`MotionIndicatorDefaults`]).
//!
//! Their motion is infinite transitions': under a [`MotionDurationScale`](kompoz_ui::MotionDurationScale) of 0 (the
//! system's animations off: Android's animator duration scale 0) they stand still in their resting pose.

use kompoz_animation::{
    FastOutSlowInEasing, InfiniteRepeatableSpec, LinearEasing, RepeatMode, StartOffset, TweenSpec,
    remember_infinite_transition, tween,
};
use kompoz_foundation::Canvas;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{
    Brush, Color, CornerRadius, Dp, DrawStyle, LayoutDirection, Offset, Path, PathDirection, Rect, RoundRect, Size,
    Stroke, StrokeCap, StrokeJoin,
};
use kompoz_material3::MaterialTheme;
use kompoz_material3::ProgressIndicatorDefaults;
use kompoz_runtime::{State, kompozable, named_args};
use kompoz_ui::Modifier;
use kompoz_ui::draw::DrawScope;
use kompoz_ui::graphics_context::ClipOp;
use kompoz_ui::platform::LocalDensity;
use kompoz_ui::semantics::ProgressBarRangeInfo;
use std::f32::consts::PI;
use std::rc::Rc;
use std::sync::Arc;

// ---- Defaults -------------------------------------------------------------------------------------------------------

/// The animated indicators' defaults (KompozR's own): their colors from the theme, their sizes and timings. A value,
/// as Compose's defaults objects are: `MotionIndicatorDefaults.color()`.
pub struct MotionIndicatorDefaults;

#[allow(non_upper_case_globals, non_snake_case)]
impl MotionIndicatorDefaults {
    /// The indicators' color: the scheme's primary (as Compose's progress indicators').
    pub fn color(&self) -> Color {
        ProgressIndicatorDefaults::linear_color()
    }

    /// Their track's color: the scheme's secondary container (as Compose's linear indicator's).
    pub fn track_color(&self) -> Color {
        ProgressIndicatorDefaults::linear_track_color()
    }

    /// A striped bar's stripes: the scheme's on-primary at a third, light bands over the primary.
    pub fn stripe_color(&self) -> Color {
        named_args!(MaterialTheme::color_scheme().on_primary.copy(alpha = 0.32))
    }

    /// The bars' width unless the modifier sizes them: 240 dp (Compose's linear indicator's).
    pub const LinearWidth: Dp = Dp(240.0);

    /// A pulsing bar's height: 4 dp (Compose's linear indicator's).
    pub const LinearHeight: Dp = Dp(4.0);

    /// A striped bar's height: 8 dp, room for its stripes.
    pub const StripedHeight: Dp = Dp(8.0);

    /// A segmented bar's height: 6 dp.
    pub const SegmentedHeight: Dp = Dp(6.0);

    /// The gap between a bar's progress and its track, and between segments: 4 dp (Compose's).
    pub const GapSize: Dp = Dp(4.0);

    /// A striped bar's stripes' width (across them): 6 dp, each followed by a gap as wide.
    pub const StripeWidth: Dp = Dp(6.0);

    /// How long a stripe takes to move on by one stripe and its gap: 600 ms.
    pub const StripeDurationMillis: i32 = 600;

    /// A segmented bar's segments: 5.
    pub const SegmentCount: i32 = 5;

    /// A pulse's length, there and back: 1.6 s (a pulsing bar's, a segment's, a dot's round).
    pub const PulseDurationMillis: i32 = 1600;

    /// A gradient ring's width unless the modifier sizes it: 40 dp (Compose's circular indicator's).
    pub const CircularSize: Dp = Dp(40.0);

    /// A gradient ring's stroke: 4 dp (Compose's circular indicator's).
    pub const CircularStrokeWidth: Dp = Dp(4.0);

    /// An indeterminate gradient ring's turn: 1.2 s.
    pub const RotationDurationMillis: i32 = 1200;

    /// How many dots an indeterminate dots indicator has: 3.
    pub const DotCount: i32 = 3;

    /// How many dots a determinate dots indicator has: 5.
    pub const DeterminateDotCount: i32 = 5;

    /// A dot's diameter: 8 dp.
    pub const DotSize: Dp = Dp(8.0);

    /// The room between dots: 6 dp.
    pub const DotSpacing: Dp = Dp(6.0);
}

// ---- Shared drawing and animations ------------------------------------------------------------------------------

/// A progress as accessibility is told it: kept in 0..1, NaN as 0 (Compose's progress indicators').
fn determinate_semantics(modifier: Modifier, progress: Rc<dyn Fn() -> f32>) -> Modifier {
    modifier.semantics_with(true, move |c| {
        let current = Some(progress()).filter(|p| !p.is_nan()).unwrap_or(0.0).clamp(0.0, 1.0);
        c.set_progress_bar_range_info(ProgressBarRangeInfo::new(current, 0.0..=1.0, 0));
    })
}

/// A progress kept in 0..1 (NaN as 0).
fn coerced(p: f32) -> f32 {
    if p.is_nan() { 0.0 } else { p.clamp(0.0, 1.0) }
}

/// A linear spec repeated forever from the start: `millis` a round.
fn restarting(millis: i32) -> InfiniteRepeatableSpec<f32> {
    let animation: TweenSpec<f32> = named_args!(tween(duration_millis = millis, easing = Arc::new(LinearEasing)));
    InfiniteRepeatableSpec::new(animation, RepeatMode::Restart, StartOffset::default())
}

/// A pulse: from its peak (1) to rest (0) and back, `millis` there and back, eased. At rest where animations are off
/// (an infinite transition stops at its target).
fn pulsing(millis: i32) -> InfiniteRepeatableSpec<f32> {
    let animation: TweenSpec<f32> =
        named_args!(tween(duration_millis = (millis / 2).max(1), easing = Arc::new(FastOutSlowInEasing)));
    InfiniteRepeatableSpec::new(animation, RepeatMode::Reverse, StartOffset::default())
}

/// A pulse's state: 1 at its peak, 0 at rest.
#[track_caller]
fn remember_pulse(millis: i32) -> State<f32> {
    let transition = remember_infinite_transition();
    transition.animate_float(1.0, 0.0, pulsing(millis))
}

/// A phase going round 0..1 every `millis` (0 where animations are off: its target is 1, a whole round).
#[track_caller]
fn remember_phase(millis: i32) -> State<f32> {
    let transition = remember_infinite_transition();
    transition.animate_float(0.0, 1.0, restarting(millis.max(1)))
}

/// A bar's piece from `from` to `to` (px along it, from its start), its height the bar's, its ends rounded where the
/// cap is round (a dot where it is shorter than tall), right to left mirrored: its rounded rect.
fn bar_piece(size: Size, from: f32, to: f32, cap: StrokeCap, rtl: bool) -> Option<RoundRect> {
    let (from, to) = (from.max(0.0), to.min(size.width));
    if to <= from {
        return None;
    }
    let (left, right) = if rtl { (size.width - to, size.width - from) } else { (from, to) };
    let radius = if cap == StrokeCap::Butt { 0.0 } else { (size.height / 2.0).min((right - left) / 2.0) };
    Some(RoundRect::from_rect_radius(Rect::new(left, 0.0, right, size.height), CornerRadius::new(radius, radius)))
}

/// Fills a bar's piece with `brush`.
fn fill_piece(d: &mut DrawScope, piece: &RoundRect, brush: impl Into<Brush>) {
    let mut path = Path::new();
    path.add_round_rect(piece, PathDirection::CounterClockwise);
    d.draw_path(&path, brush);
}

/// A bar's room between its progress and its track: the gap, and the caps' room where they are round (Compose's).
fn gap_px(d: &DrawScope, gap_size: Dp, cap: StrokeCap) -> f32 {
    let size = d.size();
    let cap_room = if cap == StrokeCap::Butt || size.height > size.width { 0.0 } else { size.height };
    d.to_px(gap_size) + cap_room
}

// ---- Striped -------------------------------------------------------------------------------------------------------

/// Stripes across a bar's piece: bands `stripe` px wide leaning 45° forward, `stripe` apart, moved on by `phase` of a
/// band and its gap (forward: the way the progress goes), clipped to the piece.
fn draw_stripes(d: &mut DrawScope, piece: &RoundRect, stripe: f32, phase: f32, color: Color, rtl: bool) {
    if stripe <= 0.0 || color.alpha() <= 0.0 {
        return;
    }
    let mut clip = Path::new();
    clip.add_round_rect(piece, PathDirection::CounterClockwise);
    let (left, right, height) = (piece.left, piece.right, piece.bottom - piece.top);
    let period = stripe * 2.0;
    let shift = phase * period * if rtl { -1.0 } else { 1.0 };
    d.clip_path_with(&clip, ClipOp::Intersect, |d| {
        let mut bands = Path::new();
        // (from a period before the left, leaning over by the height, to past the right)
        let mut x = left - height - period + shift.rem_euclid(period);
        while x < right + height {
            let (top_x, bottom_x) = if rtl { (x, x + height) } else { (x + height, x) };
            bands.move_to(bottom_x, piece.bottom);
            bands.line_to(top_x, piece.top);
            bands.line_to(top_x + stripe, piece.top);
            bands.line_to(bottom_x + stripe, piece.bottom);
            bands.close();
            x += period;
        }
        d.draw_path(&bands, color);
    });
}

/// A determinate striped bar (KompozR's own): `progress()` of it in `color` (read as it draws, kept in 0..1) with
/// stripes of `stripe_color` running along it (a band and its gap each `stripe_duration_millis`), the rest of its
/// `track_color` track `gap_size` (and the caps' room) after it, its ends `stroke_cap`. 240 by 8 dp unless the
/// modifier sizes it; right to left mirrored. It tells accessibility its progress.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn StripedLinearProgressIndicator(
    progress: impl Fn() -> f32 + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(MotionIndicatorDefaults.color())] color: Color,
    #[default(MotionIndicatorDefaults.track_color())] track_color: Color,
    #[default(MotionIndicatorDefaults.stripe_color())] stripe_color: Color,
    #[default(StrokeCap::Round)] stroke_cap: StrokeCap,
    #[default(MotionIndicatorDefaults::GapSize)] gap_size: Dp,
    #[default(MotionIndicatorDefaults::StripeWidth)] stripe_width: Dp,
    #[default(MotionIndicatorDefaults::StripeDurationMillis)] stripe_duration_millis: i32,
) {
    let progress: Rc<dyn Fn() -> f32> = Rc::new(progress);
    let phase = remember_phase(stripe_duration_millis);
    let read = progress.clone();
    Canvas(
        determinate_semantics(modifier, progress)
            .size_wh(MotionIndicatorDefaults::LinearWidth, MotionIndicatorDefaults::StripedHeight),
        move |d| {
            let size = d.size();
            let rtl = d.layout_direction() == LayoutDirection::Rtl;
            let p = coerced(read());
            let end = p * size.width;
            let gap = if p > 0.0 { gap_px(d, gap_size, stroke_cap) } else { 0.0 };
            if let Some(track) = bar_piece(size, end + gap, size.width, stroke_cap, rtl) {
                fill_piece(d, &track, track_color);
            }
            if let Some(bar) = bar_piece(size, 0.0, end, stroke_cap, rtl) {
                fill_piece(d, &bar, color);
                let stripe = d.to_px(stripe_width);
                draw_stripes(d, &bar, stripe, phase.value(), stripe_color, rtl);
            }
        },
    );
}

/// An indeterminate striped bar (KompozR's own, a barber pole): the whole bar in `color`, stripes of `stripe_color`
/// running along it for ever. It tells accessibility an indeterminate progress.
///
/// Kotlin: `StripedLinearProgressIndicator(modifier: Modifier, color: Color, stripeColor: Color)`
#[kompozable]
pub fn IndeterminateStripedLinearProgressIndicator(
    #[default(Modifier)] modifier: Modifier,
    #[default(MotionIndicatorDefaults.color())] color: Color,
    #[default(MotionIndicatorDefaults.stripe_color())] stripe_color: Color,
    #[default(StrokeCap::Round)] stroke_cap: StrokeCap,
    #[default(MotionIndicatorDefaults::StripeWidth)] stripe_width: Dp,
    #[default(MotionIndicatorDefaults::StripeDurationMillis)] stripe_duration_millis: i32,
) {
    let phase = remember_phase(stripe_duration_millis);
    Canvas(
        modifier
            .progress_semantics_indeterminate()
            .size_wh(MotionIndicatorDefaults::LinearWidth, MotionIndicatorDefaults::StripedHeight),
        move |d| {
            let size = d.size();
            let rtl = d.layout_direction() == LayoutDirection::Rtl;
            if let Some(bar) = bar_piece(size, 0.0, size.width, stroke_cap, rtl) {
                fill_piece(d, &bar, color);
                let stripe = d.to_px(stripe_width);
                draw_stripes(d, &bar, stripe, phase.value(), stripe_color, rtl);
            }
        },
    );
}

// ---- Segmented -----------------------------------------------------------------------------------------------------

/// Where segment `i` of `count` is along a bar `width` px wide with `gap` px between them.
fn segment_span(i: i32, count: i32, width: f32, gap: f32) -> (f32, f32) {
    let count = count.max(1);
    let each = ((width - gap * (count - 1) as f32) / count as f32).max(0.0);
    let from = i as f32 * (each + gap);
    (from, from + each)
}

/// A determinate segmented bar (KompozR's own): `segments` pieces `gap_size` apart, those the progress has passed in
/// `color`, the one it is in filled as far as it has come (its filled part pulsing gently, every
/// `pulse_duration_millis`), the rest in `track_color`. 240 by 6 dp unless the modifier sizes it; right to left
/// mirrored. It tells accessibility its progress.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn SegmentedLinearProgressIndicator(
    progress: impl Fn() -> f32 + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(MotionIndicatorDefaults::SegmentCount)] segments: i32,
    #[default(MotionIndicatorDefaults.color())] color: Color,
    #[default(MotionIndicatorDefaults.track_color())] track_color: Color,
    #[default(StrokeCap::Round)] stroke_cap: StrokeCap,
    #[default(MotionIndicatorDefaults::GapSize)] gap_size: Dp,
    #[default(MotionIndicatorDefaults::PulseDurationMillis)] pulse_duration_millis: i32,
) {
    let progress: Rc<dyn Fn() -> f32> = Rc::new(progress);
    let pulse = remember_pulse(pulse_duration_millis);
    let read = progress.clone();
    let count = segments.max(1);
    Canvas(
        determinate_semantics(modifier, progress)
            .size_wh(MotionIndicatorDefaults::LinearWidth, MotionIndicatorDefaults::SegmentedHeight),
        move |d| {
            let size = d.size();
            let rtl = d.layout_direction() == LayoutDirection::Rtl;
            let gap = d.to_px(gap_size);
            let filled = coerced(read()) * count as f32;
            for i in 0..count {
                let (from, to) = segment_span(i, count, size.width, gap);
                let Some(whole) = bar_piece(size, from, to, stroke_cap, rtl) else { continue };
                let part = (filled - i as f32).clamp(0.0, 1.0);
                if part >= 1.0 {
                    fill_piece(d, &whole, color);
                    continue;
                }
                fill_piece(d, &whole, track_color);
                if part > 0.0 {
                    // (the part filled, within the segment's own rounded shape)
                    let mut clip = Path::new();
                    clip.add_round_rect(&whole, PathDirection::CounterClockwise);
                    let edge = from + (to - from) * part;
                    let (left, right) = if rtl { (size.width - edge, size.width - from) } else { (from, edge) };
                    let alpha = 1.0 - 0.35 * pulse.value();
                    d.clip_path_with(&clip, ClipOp::Intersect, |d| {
                        named_args!(d.draw_rect(
                            color,
                            top_left = Offset::new(left, 0.0),
                            size = Size::new(right - left, size.height),
                            alpha = alpha
                        ));
                    });
                }
            }
        },
    );
}

/// An indeterminate segmented bar (KompozR's own): `segments` pieces of `track_color`, a light of `color` going along
/// them, each lit as it passes and fading after it, a round every `pulse_duration_millis`. It tells accessibility an
/// indeterminate progress.
///
/// Kotlin: `SegmentedLinearProgressIndicator(modifier: Modifier, segments: Int)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn IndeterminateSegmentedLinearProgressIndicator(
    #[default(Modifier)] modifier: Modifier,
    #[default(MotionIndicatorDefaults::SegmentCount)] segments: i32,
    #[default(MotionIndicatorDefaults.color())] color: Color,
    #[default(MotionIndicatorDefaults.track_color())] track_color: Color,
    #[default(StrokeCap::Round)] stroke_cap: StrokeCap,
    #[default(MotionIndicatorDefaults::GapSize)] gap_size: Dp,
    #[default(MotionIndicatorDefaults::PulseDurationMillis)] pulse_duration_millis: i32,
) {
    let phase = remember_phase(pulse_duration_millis);
    let count = segments.max(1);
    Canvas(
        modifier
            .progress_semantics_indeterminate()
            .size_wh(MotionIndicatorDefaults::LinearWidth, MotionIndicatorDefaults::SegmentedHeight),
        move |d| {
            let size = d.size();
            let rtl = d.layout_direction() == LayoutDirection::Rtl;
            let gap = d.to_px(gap_size);
            // (the light at `at` segments along, past the last by one so that it fades out before it comes again)
            let at = phase.value() * (count + 1) as f32;
            for i in 0..count {
                let (from, to) = segment_span(i, count, size.width, gap);
                let Some(whole) = bar_piece(size, from, to, stroke_cap, rtl) else { continue };
                fill_piece(d, &whole, track_color);
                let behind = at - (i as f32 + 0.5);
                let lit = if behind < -0.5 { 0.0 } else { (1.0 - behind.max(0.0) / 1.5).clamp(0.0, 1.0) };
                if lit > 0.0 {
                    named_args!(d.draw_path(&rounded(&whole), color, alpha = lit));
                }
            }
        },
    );
}

/// A rounded rect's path.
fn rounded(r: &RoundRect) -> Path {
    let mut path = Path::new();
    path.add_round_rect(r, PathDirection::CounterClockwise);
    path
}

// ---- Pulsing -------------------------------------------------------------------------------------------------------

/// A determinate pulsing bar (KompozR's own): `progress()` of it in `color` (kept in 0..1), breathing — its color
/// fading a little and back, its head a dot swelling, every `pulse_duration_millis` —, the rest of its `track_color`
/// track `gap_size` (and the caps' room) after it. 240 by 4 dp unless the modifier sizes it; right to left mirrored.
/// It tells accessibility its progress.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn PulsingLinearProgressIndicator(
    progress: impl Fn() -> f32 + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(MotionIndicatorDefaults.color())] color: Color,
    #[default(MotionIndicatorDefaults.track_color())] track_color: Color,
    #[default(StrokeCap::Round)] stroke_cap: StrokeCap,
    #[default(MotionIndicatorDefaults::GapSize)] gap_size: Dp,
    #[default(MotionIndicatorDefaults::PulseDurationMillis)] pulse_duration_millis: i32,
) {
    let progress: Rc<dyn Fn() -> f32> = Rc::new(progress);
    let pulse = remember_pulse(pulse_duration_millis);
    let read = progress.clone();
    Canvas(
        determinate_semantics(modifier, progress)
            .size_wh(MotionIndicatorDefaults::LinearWidth, MotionIndicatorDefaults::LinearHeight),
        move |d| {
            let size = d.size();
            let rtl = d.layout_direction() == LayoutDirection::Rtl;
            let p = coerced(read());
            let end = p * size.width;
            let gap = if p > 0.0 { gap_px(d, gap_size, stroke_cap) } else { 0.0 };
            if let Some(track) = bar_piece(size, end + gap, size.width, stroke_cap, rtl) {
                fill_piece(d, &track, track_color);
            }
            if let Some(bar) = bar_piece(size, 0.0, end, stroke_cap, rtl) {
                let pulse = pulse.value();
                named_args!(d.draw_path(&rounded(&bar), color, alpha = 1.0 - 0.3 * pulse));
                // (its head: a dot of the bar's height, swelling half again with the pulse, inside the bar's end)
                let radius = size.height / 2.0 * (1.0 + 0.5 * pulse);
                let x = (end - size.height / 2.0).max(size.height / 2.0);
                let x = if rtl { size.width - x } else { x };
                named_args!(d.draw_circle(color, radius = radius, center = Offset::new(x, size.height / 2.0)));
            }
        },
    );
}

/// An indeterminate pulsing bar (KompozR's own): a bar of `color` over its `track_color` track, growing from its
/// middle to the whole width and shrinking back, fading as it shrinks, every `pulse_duration_millis`. It tells
/// accessibility an indeterminate progress.
///
/// Kotlin: `PulsingLinearProgressIndicator(modifier: Modifier, trackColor: Color)`
#[kompozable]
pub fn IndeterminatePulsingLinearProgressIndicator(
    #[default(Modifier)] modifier: Modifier,
    #[default(MotionIndicatorDefaults.color())] color: Color,
    #[default(MotionIndicatorDefaults.track_color())] track_color: Color,
    #[default(StrokeCap::Round)] stroke_cap: StrokeCap,
    #[default(MotionIndicatorDefaults::PulseDurationMillis)] pulse_duration_millis: i32,
) {
    let pulse = remember_pulse(pulse_duration_millis);
    Canvas(
        modifier
            .progress_semantics_indeterminate()
            .size_wh(MotionIndicatorDefaults::LinearWidth, MotionIndicatorDefaults::LinearHeight),
        move |d| {
            let size = d.size();
            if let Some(track) = bar_piece(size, 0.0, size.width, stroke_cap, false) {
                fill_piece(d, &track, track_color);
            }
            // (at rest: a fifth of the width; at the pulse's peak, all of it)
            let pulse = pulse.value();
            let half = size.width * (0.1 + 0.4 * pulse);
            let middle = size.width / 2.0;
            if let Some(bar) = bar_piece(size, middle - half, middle + half, stroke_cap, false) {
                named_args!(d.draw_path(&rounded(&bar), color, alpha = 0.55 + 0.45 * pulse));
            }
        },
    );
}

// ---- Gradient ring -------------------------------------------------------------------------------------------------

/// An arc's stroke of `width` px, its ends `cap`.
fn ring_stroke(width: f32, cap: StrokeCap) -> Stroke {
    Stroke::new(width, Stroke::DefaultMiter, cap, StrokeJoin::Miter, None)
}

/// The ring's arc from `start` degrees (clockwise from 3 o'clock) through `sweep`, painted with a sweep gradient
/// from `tail` at its start to `head` at its end; a round head's cap in `head`.
fn gradient_arc(d: &mut DrawScope, start: f32, sweep: f32, tail: Color, head: Color, stroke: &Stroke) {
    if sweep <= 0.0 {
        return;
    }
    let inset = stroke.width / 2.0;
    let size = d.size();
    let diameter = size.width.min(size.height) - stroke.width;
    let top_left = Offset::new((size.width - diameter) / 2.0, (size.height - diameter) / 2.0);
    let center = d.center();
    let fraction = (sweep / 360.0).min(1.0);
    // (the gradient's 0° turned to the arc's start: its colors along the arc, then the head's to the full turn)
    let brush = Brush::sweep_gradient_stops(&[(0.0, tail), (fraction, head), (1.0, head)], center);
    let flat = Stroke { cap: StrokeCap::Butt, ..stroke.clone() };
    d.rotate_with(start, center, |d| {
        named_args!(d.draw_arc(
            brush,
            0.0,
            sweep.min(360.0),
            false,
            top_left = top_left,
            size = Size::new(diameter, diameter),
            style = DrawStyle::Stroke(flat)
        ));
        if stroke.cap != StrokeCap::Butt && sweep < 360.0 {
            // (the head's cap, a dot where the arc ends)
            let a = sweep.to_radians();
            let r = diameter / 2.0;
            let at = Offset::new(center.x + r * a.cos(), center.y + r * a.sin());
            named_args!(d.draw_circle(head, radius = inset, center = at));
        }
    });
}

/// A determinate gradient ring (KompozR's own): from 12 o'clock clockwise, `progress()` of the ring (kept in 0..1)
/// painted from `tail_color` to `color` at its head, the rest of the ring in `track_color`; `stroke_width` thick, its
/// head `stroke_cap`. 40 dp across unless the modifier sizes it. It tells accessibility its progress.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn GradientCircularProgressIndicator(
    progress: impl Fn() -> f32 + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(MotionIndicatorDefaults.color())] color: Color,
    #[default(named_args!(color.copy(alpha = 0.15)))] tail_color: Color,
    #[default(MotionIndicatorDefaults.track_color())] track_color: Color,
    #[default(MotionIndicatorDefaults::CircularStrokeWidth)] stroke_width: Dp,
    #[default(StrokeCap::Round)] stroke_cap: StrokeCap,
) {
    let progress: Rc<dyn Fn() -> f32> = Rc::new(progress);
    let read = progress.clone();
    let stroke = ring_stroke(LocalDensity.current().to_px(stroke_width), stroke_cap);
    Canvas(determinate_semantics(modifier, progress).size(MotionIndicatorDefaults::CircularSize), move |d| {
        let size = d.size();
        let diameter = size.width.min(size.height) - stroke.width;
        let top_left = Offset::new((size.width - diameter) / 2.0, (size.height - diameter) / 2.0);
        named_args!(d.draw_arc(
            track_color,
            0.0,
            360.0,
            false,
            top_left = top_left,
            size = Size::new(diameter, diameter),
            style = DrawStyle::Stroke(Stroke { cap: StrokeCap::Butt, ..stroke.clone() })
        ));
        gradient_arc(d, 270.0, coerced(read()) * 360.0, tail_color, color, &stroke);
    });
}

/// An indeterminate gradient ring (KompozR's own, a comet): an arc of `sweep_angle` degrees fading from `color` at its
/// head to `tail_color` at its tail (`color` faded out by default), going round every `rotation_duration_millis`
/// over its `track_color` ring (transparent by default). It tells accessibility an indeterminate progress.
///
/// Kotlin: `GradientCircularProgressIndicator(modifier: Modifier, sweepAngle: Float)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn IndeterminateGradientCircularProgressIndicator(
    #[default(Modifier)] modifier: Modifier,
    #[default(MotionIndicatorDefaults.color())] color: Color,
    #[default(named_args!(color.copy(alpha = 0.0)))] tail_color: Color,
    #[default(Color::Transparent)] track_color: Color,
    #[default(MotionIndicatorDefaults::CircularStrokeWidth)] stroke_width: Dp,
    #[default(StrokeCap::Round)] stroke_cap: StrokeCap,
    #[default(300.0)] sweep_angle: f32,
    #[default(MotionIndicatorDefaults::RotationDurationMillis)] rotation_duration_millis: i32,
) {
    let phase = remember_phase(rotation_duration_millis);
    let stroke = ring_stroke(LocalDensity.current().to_px(stroke_width), stroke_cap);
    Canvas(modifier.progress_semantics_indeterminate().size(MotionIndicatorDefaults::CircularSize), move |d| {
        if track_color.alpha() > 0.0 {
            let size = d.size();
            let diameter = size.width.min(size.height) - stroke.width;
            let top_left = Offset::new((size.width - diameter) / 2.0, (size.height - diameter) / 2.0);
            named_args!(d.draw_arc(
                track_color,
                0.0,
                360.0,
                false,
                top_left = top_left,
                size = Size::new(diameter, diameter),
                style = DrawStyle::Stroke(Stroke { cap: StrokeCap::Butt, ..stroke.clone() })
            ));
        }
        let start = 270.0 + phase.value() * 360.0;
        gradient_arc(d, start, sweep_angle.clamp(0.0, 359.0), tail_color, color, &stroke);
    });
}

// ---- Dots ----------------------------------------------------------------------------------------------------------

/// Where dot `i` of `count` is: their row centered in the size, `dot` px across, `spacing` apart.
fn dot_center(size: Size, i: i32, count: i32, dot: f32, spacing: f32) -> Offset {
    let row = count as f32 * dot + (count - 1).max(0) as f32 * spacing;
    let x = (size.width - row) / 2.0 + dot / 2.0 + i as f32 * (dot + spacing);
    Offset::new(x, size.height / 2.0)
}

/// The width of a row of `count` dots.
fn dots_width(count: i32, dot: Dp, spacing: Dp) -> Dp {
    Dp(count as f32 * dot.0 + (count - 1).max(0) as f32 * spacing.0)
}

/// A determinate dots indicator (KompozR's own): `count` dots of `track_color`, each filling with `color` from its
/// middle as the progress (kept in 0..1) passes its share, the one being filled pulsing gently. As wide as its dots
/// unless the modifier sizes it; right to left mirrored. It tells accessibility its progress.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn DotsProgressIndicator(
    progress: impl Fn() -> f32 + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(MotionIndicatorDefaults::DeterminateDotCount)] count: i32,
    #[default(MotionIndicatorDefaults.color())] color: Color,
    #[default(MotionIndicatorDefaults.track_color())] track_color: Color,
    #[default(MotionIndicatorDefaults::DotSize)] dot_size: Dp,
    #[default(MotionIndicatorDefaults::DotSpacing)] spacing: Dp,
    #[default(MotionIndicatorDefaults::PulseDurationMillis)] pulse_duration_millis: i32,
) {
    let progress: Rc<dyn Fn() -> f32> = Rc::new(progress);
    let pulse = remember_pulse(pulse_duration_millis);
    let read = progress.clone();
    let count = count.max(1);
    Canvas(
        determinate_semantics(modifier, progress).size_wh(dots_width(count, dot_size, spacing), dot_size),
        move |d| {
            let size = d.size();
            let rtl = d.layout_direction() == LayoutDirection::Rtl;
            let (dot, gap) = (d.to_px(dot_size), d.to_px(spacing));
            let filled = coerced(read()) * count as f32;
            for i in 0..count {
                let k = if rtl { count - 1 - i } else { i };
                let center = dot_center(size, k, count, dot, gap);
                named_args!(d.draw_circle(track_color, radius = dot / 2.0, center = center));
                let part = (filled - i as f32).clamp(0.0, 1.0);
                if part > 0.0 {
                    let swell = if part < 1.0 { 1.0 + 0.12 * pulse.value() } else { 1.0 };
                    named_args!(d.draw_circle(color, radius = (dot / 2.0) * part * swell, center = center));
                }
            }
        },
    );
}

/// An indeterminate dots indicator (KompozR's own): `count` dots of `color` rising and swelling in turn, a wave going
/// along them every `pulse_duration_millis`, each resting smaller and fainter. It tells accessibility an
/// indeterminate progress.
///
/// Kotlin: `DotsProgressIndicator(modifier: Modifier, color: Color)`
#[kompozable]
pub fn IndeterminateDotsProgressIndicator(
    #[default(Modifier)] modifier: Modifier,
    #[default(MotionIndicatorDefaults::DotCount)] count: i32,
    #[default(MotionIndicatorDefaults.color())] color: Color,
    #[default(MotionIndicatorDefaults::DotSize)] dot_size: Dp,
    #[default(MotionIndicatorDefaults::DotSpacing)] spacing: Dp,
    #[default(MotionIndicatorDefaults::PulseDurationMillis)] pulse_duration_millis: i32,
) {
    let phase = remember_phase(pulse_duration_millis);
    let count = count.max(1);
    // (room to rise: half a dot above and below)
    let height = Dp(dot_size.0 * 2.0);
    Canvas(
        modifier.progress_semantics_indeterminate().size_wh(dots_width(count, dot_size, spacing), height),
        move |d| {
            let size = d.size();
            let (dot, gap) = (d.to_px(dot_size), d.to_px(spacing));
            let at = phase.value();
            for i in 0..count {
                // (each dot's wave a share of the round after the one before it; a bump of half the round)
                let t = (at - i as f32 / (count as f32 * 2.0)).rem_euclid(1.0);
                let bump = if t < 0.5 { (t * 2.0 * PI).sin() } else { 0.0 };
                let center = dot_center(size, i, count, dot, gap);
                let center = Offset::new(center.x, center.y - bump * dot / 2.0);
                let radius = dot / 2.0 * (0.7 + 0.3 * bump);
                named_args!(d.draw_circle(color, radius = radius, center = center, alpha = 0.45 + 0.55 * bump));
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_and_dots_are_spread_evenly() {
        // Five segments 4 px apart over 240 px: each 44.8 px, the last ending at the end.
        let (from, to) = segment_span(4, 5, 240.0, 4.0);
        assert!((to - 240.0).abs() < 1e-3 && (to - from - 44.8).abs() < 1e-3);
        assert_eq!(segment_span(0, 5, 240.0, 4.0).0, 0.0);
        // Three dots of 8 px 6 apart in 36 px: their row centered.
        let size = Size::new(36.0, 8.0);
        assert_eq!(dot_center(size, 0, 3, 8.0, 6.0), Offset::new(4.0, 4.0));
        assert_eq!(dot_center(size, 2, 3, 8.0, 6.0), Offset::new(32.0, 4.0));
        assert_eq!(dots_width(3, Dp(8.0), Dp(6.0)), Dp(36.0));
        // A piece's ends rounded by half its height, a dot where it is shorter; mirrored right to left.
        let piece = bar_piece(Size::new(100.0, 8.0), 10.0, 40.0, StrokeCap::Round, true).unwrap();
        assert_eq!((piece.left, piece.right), (60.0, 90.0));
        assert!(bar_piece(Size::new(100.0, 8.0), 50.0, 50.0, StrokeCap::Round, false).is_none());
        assert_eq!(coerced(f32::NAN), 0.0);
        assert_eq!(coerced(1.5), 1.0);
    }
}
