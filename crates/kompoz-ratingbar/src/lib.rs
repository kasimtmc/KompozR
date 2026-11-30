//! A row of stars to rate with, or to show a rating, as a914-gowtham's compose-ratingbar gives it (the rating bar
//! Compose apps use; Compose has none); the C++ Kompoz's port (stage 16 C2):
//!
//! ```text
//! var rating by remember { mutableStateOf(3.5f) }
//! RatingBar(value = rating, stepSize = StepSize.HALF, style = RatingBarStyle.Fill(),
//!           onValueChange = { rating = it }, onRatingChanged = { save(it) })
//! ```
//!
//! A press sets the rating at once and a drag across the stars changes it (`on_value_change`); when the finger is
//! let go, `on_rating_changed` has the rating it ended on. An indicator (`is_indicator`) only shows one, a fraction
//! of a star filled. Accessibility services see it as a slider does (Compose's Slider has no role: its progress range, 0 to
//! `num_of_stars` by its steps, and a set-progress action), and set it so (the C++ Kompoz's, not the original's:
//! there it is read out only).

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, Dp, DrawStyle, LayoutDirection, Path, Size, Stroke};
use kompoz_runtime::{kompozable, named, named_args, remember_updated_state};
use kompoz_ui::Modifier;
use kompoz_ui::draw::{DrawScope, Painter};
use kompoz_ui::input::{PointerEventType, PointerInputScope};
use kompoz_ui::platform::{LocalDensity, LocalLayoutDirection};
use kompoz_ui::semantics::ProgressBarRangeInfo;
use std::f64::consts::PI;
use std::rc::Rc;

// ---- StepSize ------------------------------------------------------------------------------------------------------

/// How far one step of the rating goes (compose-ratingbar's `StepSize`): a whole star (`ONE`) or half of one
/// (`HALF`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StepSize {
    halves: u8,
}

impl StepSize {
    /// A whole star a step.
    pub const ONE: StepSize = StepSize { halves: 2 };
    /// Half a star a step.
    pub const HALF: StepSize = StepSize { halves: 1 };

    /// A step's share of a star: 1 or 0.5.
    pub fn step(&self) -> f32 {
        self.halves as f32 / 2.0
    }
}

impl Default for StepSize {
    fn default() -> StepSize {
        StepSize::ONE
    }
}

// ---- RatingBarStyle ------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum StyleKind {
    Fill { in_active_color: Color },
    Stroke { width: f32, stroke_color: Color },
}

/// How the stars look (compose-ratingbar's sealed `RatingBarStyle`): [`Fill`](Self::Fill)'s, the inactive part of
/// each star filled in a fainter color; [`Stroke`](Self::Stroke)'s, outlined ([`Default`](RatingBarStyle::Default):
/// its defaults). The width is in px of the star's canvas (Kotlin's `Float`), as the original's. The value of the
/// same name is the class's companion (the default style), on which `Fill` and `Stroke` are called:
/// `RatingBarStyle.Stroke(width = 2f)`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RatingBarStyle {
    active_color: Color,
    kind: StyleKind,
}

const AMBER: Color = Color::from_argb(0xFFFF_CA00);
const AMBER_40: Color = Color::from_argb(0x66FF_CA00);
const GRAY: Color = Color::from_argb(0xFF88_8888);

/// The companion (Kotlin's `RatingBarStyle` itself, as in `RatingBarStyle.Fill()`): the default style.
pub const RatingBarStyle: RatingBarStyle = RatingBarStyle::Default;

impl RatingBarStyle {
    /// compose-ratingbar's `RatingBarStyle.Default`: [`Stroke`](Self::Stroke)'s defaults.
    pub const Default: RatingBarStyle =
        RatingBarStyle { active_color: AMBER, kind: StyleKind::Stroke { width: 1.0, stroke_color: GRAY } };
}

#[named]
impl RatingBarStyle {
    /// The stars filled, the part past the rating in `in_active_color` (compose-ratingbar's `RatingBarStyle.Fill`).
    ///
    /// Kotlin: `RatingBarStyle.Fill(activeColor: Color = Color(0xFFFFCA00), inActiveColor: Color = Color(0x66FFCA00))`
    pub fn Fill(
        &self,
        #[default(AMBER)] active_color: Color,
        #[default(AMBER_40)] in_active_color: Color,
    ) -> RatingBarStyle {
        RatingBarStyle { active_color, kind: StyleKind::Fill { in_active_color } }
    }

    /// The stars outlined `width` wide in `stroke_color`, the rating filled in `active_color` (compose-ratingbar's
    /// `RatingBarStyle.Stroke`).
    ///
    /// Kotlin: `RatingBarStyle.Stroke(width: Float = 1f, activeColor: Color = Color(0xFFFFCA00), strokeColor: Color = Color(0xFF888888))`
    pub fn Stroke(
        &self,
        #[default(1.0)] width: f32,
        #[default(AMBER)] active_color: Color,
        #[default(GRAY)] stroke_color: Color,
    ) -> RatingBarStyle {
        RatingBarStyle { active_color, kind: StyleKind::Stroke { width, stroke_color } }
    }

    /// The rating's color (compose-ratingbar's `activeColor`).
    pub fn active_color(&self) -> Color {
        self.active_color
    }

    /// A fill style's color past the rating (`inActiveColor`; none for a stroke style).
    pub fn in_active_color(&self) -> Option<Color> {
        match self.kind {
            StyleKind::Fill { in_active_color } => Some(in_active_color),
            StyleKind::Stroke { .. } => None,
        }
    }

    /// A stroke style's outline color (`strokeColor`; none for a fill style).
    pub fn stroke_color(&self) -> Option<Color> {
        match self.kind {
            StyleKind::Stroke { stroke_color, .. } => Some(stroke_color),
            StyleKind::Fill { .. } => None,
        }
    }

    /// A stroke style's outline width (`width`; none for a fill style).
    pub fn width(&self) -> Option<f32> {
        match self.kind {
            StyleKind::Stroke { width, .. } => Some(width),
            StyleKind::Fill { .. } => None,
        }
    }
}

impl Default for RatingBarStyle {
    fn default() -> RatingBarStyle {
        RatingBarStyle::Default
    }
}

// ---- What a press gives --------------------------------------------------------------------------------------------

/// The rating a press or a drag at `x` (from the start) gives (compose-ratingbar's `RatingBarUtils.calculateStars`):
/// 0 before the first star, else the star it is over (or, by halves, the half). One unit for all of them (dp or px).
pub fn calculate_stars(x: f32, space_between: f32, num_of_stars: i32, step_size: StepSize, star_size: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let slot = star_size + 2.0 * space_between; // (a star and the space on its two sides)
    for i in 1..=num_of_stars {
        if x < i as f32 * slot {
            if step_size == StepSize::ONE {
                return i as f32;
            }
            return if x - (i - 1) as f32 * slot <= star_size / 2.0 { i as f32 - 0.5 } else { i as f32 };
        }
    }
    0.0
}

/// A star of five spikes in `size` (compose-ratingbar's `Path.addStar`): its outer points on half the smaller side,
/// its inner ones on a fifth of it, the first at the top center.
fn star_path(size: Size) -> Path {
    const SPIKES: i32 = 5;
    let side = size.width.min(size.height) as f64;
    let (outer, inner) = (side * 0.5, side * 0.2);
    let (cx, cy) = (size.width as f64 / 2.0, size.height as f64 / 2.0);
    let section = 2.0 * PI / SPIKES as f64;
    let mut angle = PI / 2.0;
    let mut path = Path::new();
    path.move_to(cx as f32, 0.0);
    for _ in 1..=SPIKES {
        angle += section / 2.0;
        path.line_to((cx + angle.cos() * inner) as f32, (cy - angle.sin() * inner) as f32);
        angle += section / 2.0;
        path.line_to((cx + angle.cos() * outer) as f32, (cy - angle.sin() * outer) as f32);
    }
    path.close();
    path
}

/// What a star is drawn with.
#[derive(Clone)]
struct Look {
    style: RatingBarStyle,
    painter_empty: Option<Rc<dyn Painter>>,
    painter_filled: Option<Rc<dyn Painter>>,
}

/// One star, `fraction` of it filled from its start side (compose-ratingbar's `RatingStar`, its filled part clipped
/// as its `FractionalRectangleShape`).
fn draw_star(d: &mut DrawScope, fraction: f32, look: &Look, rtl: bool) {
    let size = d.size();
    let split = size.width * if rtl { 1.0 - fraction } else { fraction };
    let (filled, empty) = if rtl { ((split, size.width), (0.0, split)) } else { ((0.0, split), (split, size.width)) };
    let path = star_path(size);
    let icon = Size::new(size.height, size.height);
    if filled.1 > filled.0 {
        named_args!(d.clip_rect(
            left = filled.0,
            right = filled.1,
            block = |c| {
                if let Some(p) = &look.painter_filled {
                    p.draw(c, icon, 1.0, None);
                    return;
                }
                let active = look.style.active_color;
                named_args!(c.draw_path(&path, active));
                let width = look.style.width().unwrap_or(1.0);
                named_args!(c.draw_path(&path, active, style = DrawStyle::Stroke(Stroke(width = width)))); // (its border)
            }
        ));
    }
    if empty.1 > empty.0 {
        named_args!(d.clip_rect(
            left = empty.0,
            right = empty.1,
            block = |c| {
                if let Some(p) = &look.painter_empty {
                    p.draw(c, icon, 1.0, None);
                    return;
                }
                match look.style.kind {
                    StyleKind::Fill { in_active_color } => named_args!(c.draw_path(&path, in_active_color)),
                    StyleKind::Stroke { width, stroke_color } => {
                        named_args!(c.draw_path(&path, stroke_color, style = DrawStyle::Stroke(Stroke(width = width))))
                    }
                }
            }
        ));
    }
}

/// A rating as it is read out: "3", "3.5".
fn rating_text(value: f32) -> String {
    let tenths = (value * 10.0).round() as i64;
    if tenths % 10 == 0 { format!("{}", tenths / 10) } else { format!("{}.{}", tenths / 10, (tenths % 10).abs()) }
}

/// What the gesture reads as last composed.
#[derive(Clone)]
struct Latest {
    num_of_stars: i32,
    size: f32,
    space_between: f32,
    step_size: StepSize,
    rtl: bool,
    on_value_change: Rc<dyn Fn(f32)>,
    on_rating_changed: Rc<dyn Fn(f32)>,
}

// ---- RatingBar -----------------------------------------------------------------------------------------------------

/// A row of `num_of_stars` stars `size` big, `space_between` on each inner side, showing `value` (a fraction of a
/// star filled) (compose-ratingbar's `RatingBar`). Unless it is an indicator (or hides its inactive stars), a press
/// sets the rating by `step_size` at once and a horizontal drag past the slop changes it, each told to
/// `on_value_change`; let go, `on_rating_changed` has the press's or the drag's. Right to left the first star is at
/// the right. `painter_empty` and `painter_filled` (both, or neither) are drawn in place of the stars.
///
/// Kotlin: `RatingBar(value: Float, modifier: Modifier = Modifier, numOfStars: Int = 5, size: Dp = 32.dp, spaceBetween: Dp = 6.dp, isIndicator: Boolean = false, stepSize: StepSize = StepSize.ONE, hideInactiveStars: Boolean = false, style: RatingBarStyle = RatingBarStyle.Default, painterEmpty: Painter? = null, painterFilled: Painter? = null, onValueChange: (Float) -> Unit, onRatingChanged: (Float) -> Unit)`
#[kompozable]
pub fn RatingBar(
    value: f32,
    #[default(Modifier)] modifier: Modifier,
    #[default(5)] num_of_stars: i32,
    #[default(Dp(32.0))] size: Dp,
    #[default(Dp(6.0))] space_between: Dp,
    #[default(false)] is_indicator: bool,
    #[default(StepSize::ONE)] step_size: StepSize,
    #[default(false)] hide_inactive_stars: bool,
    #[default(RatingBarStyle::Default)] style: RatingBarStyle,
    #[default(None)] painter_empty: Option<Rc<dyn Painter>>,
    #[default(None)] painter_filled: Option<Rc<dyn Painter>>,
    on_value_change: impl Fn(f32) + 'static,
    on_rating_changed: impl Fn(f32) + 'static,
) {
    let rtl = LocalLayoutDirection.current() == LayoutDirection::Rtl;
    let density = LocalDensity.current().density;
    let interactive = !is_indicator && !hide_inactive_stars;
    let n = num_of_stars.max(0);
    let latest = remember_updated_state!(Latest {
        num_of_stars: n,
        size: size.0 * density,
        space_between: space_between.0 * density,
        step_size,
        rtl,
        on_value_change: Rc::new(on_value_change),
        on_rating_changed: Rc::new(on_rating_changed),
    });

    // To accessibility services a slider of 0 to the stars, by its steps (the C++ Kompoz's; an indicator only reads
    // out its rating).
    let description = format!("{} / {}", rating_text(value), n);
    let semantics_latest = latest.clone();
    let mut m = modifier.semantics(move |c| {
        c.set_state_description(description.clone());
        if interactive {
            let steps = n * if step_size == StepSize::HALF { 2 } else { 1 } - 1;
            c.set_progress_bar_range_info(ProgressBarRangeInfo {
                current: value,
                range: 0.0..=n as f32,
                steps: steps.max(0),
            });
            let latest = semantics_latest.clone();
            named_args!(c.set_progress(
                action = move |v: f32| {
                    let l = latest.get();
                    let step = l.step_size.step();
                    let rating = ((v / step).round() * step).clamp(0.0, n as f32);
                    (l.on_value_change)(rating);
                    (l.on_rating_changed)(rating);
                    true
                }
            ));
        }
    });
    if interactive {
        // A press sets the rating, a drag across the stars changes it; letting go reports where it ended
        // (compose-ratingbar's two detectors, as one: a drag past the slop isn't a tap).
        let latest = latest.clone();
        m = m.pointer_input((), move |scope: PointerInputScope| {
            let latest = latest.clone();
            async move {
                let slop = scope.view_configuration().touch_slop;
                scope
                    .await_each_gesture(move |s| {
                        let latest = latest.clone();
                        async move {
                            let stars_at = |x: f32, width: f32| {
                                let l = latest.get();
                                let mut x = x.clamp(-1.0, width);
                                if l.rtl {
                                    x = width - x; // (mirrored: the first star is at the right)
                                }
                                calculate_stars(x, l.space_between, l.num_of_stars, l.step_size, l.size)
                            };
                            let down = s.await_pointer_event().await;
                            if down.r#type != PointerEventType::Press {
                                return;
                            }
                            let width = s.size().width as f32;
                            let pressed = stars_at(down.changes[0].position.x, width);
                            (latest.get().on_value_change)(pressed);
                            let (mut dragged, mut travelled) = (pressed, 0.0f32);
                            let (mut dragging, mut released) = (false, false);
                            loop {
                                let e = s.await_pointer_event().await;
                                let Some(change) = e.changes.first() else { break };
                                match e.r#type {
                                    PointerEventType::Move => {
                                        if !dragging {
                                            if change.is_consumed() {
                                                break; // (taken by something else)
                                            }
                                            travelled += change.position_change().x;
                                            if travelled.abs() <= slop {
                                                continue;
                                            }
                                            dragging = true;
                                        }
                                        change.consume();
                                        dragged = stars_at(change.position.x, width);
                                        (latest.get().on_value_change)(dragged);
                                    }
                                    PointerEventType::Release => {
                                        released = !change.is_consumed() || dragging;
                                        break;
                                    }
                                    PointerEventType::Press => {}
                                    _ if !change.pressed => break, // (cancelled)
                                    _ => {}
                                }
                            }
                            if released {
                                (latest.get().on_rating_changed)(if dragging { dragged } else { pressed });
                            }
                        }
                    })
                    .await
            }
        });
    }
    let look = Look { style, painter_empty, painter_filled };
    Row(
        modifier = m,
        content = || {
            // Each star's share of the rating, the whole ones first (compose-ratingbar's `ComposeStars`).
            let mut remaining = value;
            for i in 1..=n {
                let fraction = if remaining == 0.0 {
                    0.0
                } else if remaining >= 1.0 {
                    remaining -= 1.0;
                    1.0
                } else {
                    let f = remaining;
                    remaining = 0.0;
                    f
                };
                if hide_inactive_stars && fraction == 0.0 {
                    break;
                }
                let fraction = fraction.clamp(0.0, 1.0);
                let look = look.clone();
                Canvas(
                    Modifier
                        .padding_sides(
                            start = if i > 1 { space_between } else { Dp(0.0) },
                            end = if i < n { space_between } else { Dp(0.0) },
                        )
                        .size(size)
                        .test_tag("RatingStar"),
                    move |d: &mut DrawScope| draw_star(d, fraction, &look, rtl),
                );
            }
        },
    );
}

/// What an app writes with.
pub mod prelude {
    pub use crate::{RatingBar, RatingBarStyle, StepSize};
}
