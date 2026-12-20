//! compose-sonner's `Toaster`: the toasts of a [`ToasterState`] stacked in a popup at the window's edge, each coming
//! in and going out animated, swiped away, its time paused where it can't be seen.

use crate::state::{Item, Phase, Toast, ToastId, ToasterData, ToasterDefaults, ToasterState};
use kompoz_animation::{
    Animatable, AnimatedVisibilityScope, AnimatedVisibilityWithState, FiniteAnimationSpec, MutableTransitionState,
    animate_float_as_state, fade_in, fade_out, slide_in_vertically, slide_out_horizontally, slide_out_vertically,
    tween,
};
use kompoz_coroutines::remember_coroutine_scope;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{
    BorderStroke, Brush, CircleShape, Color, Dp, IntOffset, IntRect, IntSize, LayoutDirection, Offset, Shape, Size,
};
use kompoz_material_icons_core::Icons;
use kompoz_material3::VectorIcon;
use kompoz_runtime::{
    KompozitionLocal, KompozitionLocalProvider, MutableState, SideEffect, key, kompozable, named_args,
    never_equal_policy, remember,
};
use kompoz_ui::input::{PointerInputChange, PointerInputScope, VelocityTracker};
use kompoz_ui::layout::{GraphicsLayerScope, Measurable, MeasureScope, TransformOrigin, measure_policy};
use kompoz_ui::semantics::{LiveRegionMode, SemanticsConfiguration};
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::window::{Popup, PopupPositionProvider, PopupProperties};
use kompoz_ui::{Alignment, Constraints, Layout, Modifier};
use std::cell::{Cell, RefCell};
use std::ops::{Add, Sub};
use std::rc::Rc;
use std::sync::Arc;

// ---- What a toast is drawn with ------------------------------------------------------------------------------------

/// The content color of the toast composed inside (compose-sonner's `LocalToastContentColor`).
pub static LocalToastContentColor: KompozitionLocal<Color> = KompozitionLocal::new(|| Color::Black);
/// The border of the toast composed inside (compose-sonner's `LocalToastBorderStroke`).
pub static LocalToastBorderStroke: KompozitionLocal<BorderStroke> =
    KompozitionLocal::new(|| BorderStroke(Dp(1.0), Color::LightGray));
/// The background of the toast composed inside (compose-sonner's `LocalToastBackground`).
pub static LocalToastBackground: KompozitionLocal<Brush> = KompozitionLocal::new(|| Brush::from(Color::White));

/// How wide a toast is (compose-sonner's `ToastWidthPolicy`): between `min` and `max`, as wide as it may be within
/// them where `fill_max_width`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ToastWidthPolicy {
    pub min: Dp,
    pub max: Dp,
    pub fill_max_width: bool,
}

impl ToastWidthPolicy {
    /// compose-sonner's constructor.
    ///
    /// Kotlin: `ToastWidthPolicy(min: Dp = 0.dp, max: Dp = 380.dp, fillMaxWidth: Boolean = true)`
    pub fn new(min: Dp, max: Dp, fill_max_width: bool) -> ToastWidthPolicy {
        ToastWidthPolicy { min, max, fill_max_width }
    }
}

/// The ways a toast is swiped away (compose-sonner's `ToastSwipeDirections`): sums of `Up`, `Down`, `Left`,
/// `Right` (`Vertical`, `Horizontal`, `All`), `ToastSwipeDirections.Down + ToastSwipeDirections.Horizontal`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ToastSwipeDirections {
    mask: u8,
}

impl ToastSwipeDirections {
    pub const None: ToastSwipeDirections = ToastSwipeDirections { mask: 0 };
    pub const Up: ToastSwipeDirections = ToastSwipeDirections { mask: 1 };
    pub const Down: ToastSwipeDirections = ToastSwipeDirections { mask: 2 };
    pub const Left: ToastSwipeDirections = ToastSwipeDirections { mask: 4 };
    pub const Right: ToastSwipeDirections = ToastSwipeDirections { mask: 8 };
    pub const Vertical: ToastSwipeDirections = ToastSwipeDirections { mask: 3 };
    pub const Horizontal: ToastSwipeDirections = ToastSwipeDirections { mask: 12 };
    pub const All: ToastSwipeDirections = ToastSwipeDirections { mask: 15 };

    /// Whether it has all of `other`'s ways (and `other` some).
    pub fn contains(&self, other: ToastSwipeDirections) -> bool {
        other.mask != 0 && self.mask & other.mask == other.mask
    }

    /// Whether it has no way.
    pub fn is_empty(&self) -> bool {
        self.mask == 0
    }
}

// (Kotlin's `+` of the ways: their union)
#[allow(clippy::suspicious_arithmetic_impl)]
impl Add for ToastSwipeDirections {
    type Output = ToastSwipeDirections;
    fn add(self, other: ToastSwipeDirections) -> ToastSwipeDirections {
        ToastSwipeDirections { mask: self.mask | other.mask }
    }
}

#[allow(clippy::suspicious_arithmetic_impl)]
impl Sub for ToastSwipeDirections {
    type Output = ToastSwipeDirections;
    fn sub(self, other: ToastSwipeDirections) -> ToastSwipeDirections {
        ToastSwipeDirections { mask: self.mask & !other.mask }
    }
}

/// When a toast's time stops running (compose-sonner's `ToastDismissPause`): never, while it isn't in front, or
/// while it isn't among those shown (the default).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ToastDismissPause {
    Never,
    OnNotFront,
    #[default]
    OnInvisible,
}

/// The × of a toast (compose-sonner's `ToastCloseButton`): at its top start corner, in its colors and border.
///
/// Kotlin: `ToastCloseButton(onClick: () -> Unit, modifier: Modifier = Modifier)`
#[kompozable]
pub fn ToastCloseButton(on_click: impl Fn() + 'static, #[default(Modifier)] modifier: Modifier) {
    let border = LocalToastBorderStroke.current();
    let background = LocalToastBackground.current();
    let tint = LocalToastContentColor.current();
    let close = LocalStrings.current().close.clone();
    Box(
        modifier = modifier
            .size(Dp(20.0))
            .offset(Dp(-8.0), Dp(-8.0))
            .clip(CircleShape)
            .background_brush(background, Arc::new(CircleShape))
            .border_stroke(border, Arc::new(CircleShape))
            .clickable(on_click)
            .padding(Dp(4.0)),
        content_alignment = Alignment::Center,
        content = move || VectorIcon(Icons::Filled::Close(), Some(close.clone()), tint = tint),
    );
}

// ---- Looks --------------------------------------------------------------------------------------------------------

/// Sonner's colors (its styles.css), light and dark: background, content, border.
fn colors_of(r#type: crate::ToastType, dark: bool) -> (Color, Color, Color) {
    use crate::ToastType::*;
    let c = |rgb: u32| Color::from_argb(0xFF00_0000 | rgb);
    if !dark {
        match r#type {
            Normal => (Color::White, c(0x171717), c(0xededed)),
            Success => (c(0xecfdf3), c(0x008a2e), c(0xd3fde5)),
            Info => (c(0xf0f8ff), c(0x0973dc), c(0xd3e0fd)),
            Warning => (c(0xfffcf0), c(0xdc7609), c(0xfdf5d3)),
            Error => (c(0xfff0f0), c(0xe60000), c(0xffe0e1)),
        }
    } else {
        match r#type {
            Normal => (Color::Black, c(0xfcfcfc), c(0x333333)),
            Success => (c(0x001f0f), c(0x59f3a6), c(0x003d1c)),
            Info => (c(0x000d1f), c(0x5896f3), c(0x00113d)),
            Warning => (c(0x1d1f00), c(0xf3cf58), c(0x3d3d00)),
            Error => (c(0x2d0607), c(0xff9ea1), c(0x4d0408)),
        }
    }
}

/// What one toast is drawn with.
#[derive(Clone)]
struct ToastLook {
    content: Color,
    border: BorderStroke,
    background: Brush,
    shape: Arc<dyn Shape>,
    padding: PaddingValues,
    width: ToastWidthPolicy,
}

/// Each toast's height by its place from the front (0: the front one), as last laid out.
type Heights = MutableState<Vec<f32>>;

fn height_at(heights: &[f32], index: usize) -> f32 {
    heights.get(index).copied().unwrap_or(0.0)
}

/// compose-sonner's ToastTransformHelper: those behind the front one smaller, and peeking out 12 dp each (expanded:
/// one under another, 16 dp overlapping).
fn scale_at(layout_index: usize, max_visible: usize) -> f32 {
    1.0 - 0.4 * (layout_index.min(max_visible) as f32 / max_visible as f32)
}

fn translation_at(
    heights: &[f32],
    bottom: bool,
    expanded: bool,
    layout_index: usize,
    max_visible: usize,
    dp: f32,
) -> f32 {
    let index = layout_index.min(max_visible);
    if index == 0 {
        return 0.0;
    }
    let factor = if bottom { -1.0 } else { 1.0 };
    if expanded {
        return index as f32 * (height_at(heights, 0) - 16.0 * dp) * factor;
    }
    let scale = 1.0 - 0.3 * (index as f32 / max_visible as f32);
    let diff = if height_at(heights, 0) > 0.0 { height_at(heights, 0) - height_at(heights, index) } else { 0.0 };
    (12.0 * dp * index as f32 + diff) * scale * factor
}

/// compose-sonner's: swiped away when far enough, sooner the faster (px, px/s at density `dp`).
fn swiped_away(
    horizontal: bool,
    offset: f32,
    velocity: f32,
    size: Size,
    allowed: ToastSwipeDirections,
    dp: f32,
) -> ToastSwipeDirections {
    let way = match (horizontal, offset) {
        (_, 0.0) => ToastSwipeDirections::None,
        (true, o) if o > 0.0 => ToastSwipeDirections::Right,
        (true, _) => ToastSwipeDirections::Left,
        (false, o) if o > 0.0 => ToastSwipeDirections::Down,
        (false, _) => ToastSwipeDirections::Up,
    };
    if way.is_empty() || !allowed.contains(way) {
        return ToastSwipeDirections::None;
    }
    let distance = offset.abs();
    let v =
        if way == ToastSwipeDirections::Right || way == ToastSwipeDirections::Down { velocity } else { -velocity } / dp;
    let gone = if horizontal {
        let w = size.width;
        w > 0.0
            && ((v > 600.0 && distance >= w * 0.15)
                || (v > 300.0 && distance >= w * 0.25)
                || (v > 100.0 && distance >= w * 0.35)
                || distance > w * 0.5)
    } else {
        let h = size.height;
        h > 0.0
            && ((v > 600.0 && distance >= h / 5.0)
                || (v > 300.0 && distance >= h / 3.0)
                || (v > 100.0 && distance >= h / 2.0)
                || distance > h * 0.8)
    };
    if gone { way } else { ToastSwipeDirections::None }
}

/// What a Toaster's toasts share: its options as given.
#[derive(Clone)]
struct Options {
    max_visible: usize,
    expanded: bool,
    swipeable: bool,
    elevation: Dp,
    dark_theme: bool,
    show_close_button: bool,
    shadow_ambient_color: Option<Color>,
    shadow_spot_color: Option<Color>,
    enter_transition_duration: i32,
    exit_transition_duration: i32,
    swipe_directions: ToastSwipeDirections,
    icon_slot: Option<Rc<dyn Fn(&Toast)>>,
    message_slot: Option<Rc<dyn Fn(&Toast)>>,
    action_slot: Option<Rc<dyn Fn(&Toast)>>,
    close_button: Option<Rc<dyn Fn(&Toast)>>,
    toast_box: Option<Rc<dyn Fn(&Toast, &dyn Fn())>>,
}

fn float_tween(millis: i32) -> Arc<dyn FiniteAnimationSpec<f32>> {
    Arc::new(named_args!(tween(duration_millis = millis)))
}

/// One toast: in as it comes, out as it is dismissed (gone from the list once out), scaled and moved by its place,
/// following a swipe.
#[kompozable]
fn ToastItem(
    d: Rc<ToasterData>,
    item: Item,
    layout_index: usize,
    o: Options,
    bottom: bool,
    heights: Heights,
    look: ToastLook,
) {
    let max_visible = o.max_visible;
    let id: ToastId = item.toast.id.clone();
    let toast = item.toast.clone();
    let shown = remember(|| {
        let s = MutableTransitionState::new(false);
        s.set_target_state(true);
        s
    });
    if item.phase == Phase::Dismissing && shown.target_state() {
        shown.set_target_state(false);
    }
    let out = !shown.target_state() && shown.is_idle();
    {
        let (d, id) = (d.clone(), id.clone());
        SideEffect(move || {
            if out {
                d.mark_dismissed(&id);
            }
        });
    }
    let dp = kompoz_ui::platform::LocalDensity.current().density;
    let exit_ms = o.exit_transition_duration;
    let scale = animate_float_as_state(
        if !o.expanded { scale_at(layout_index, max_visible) } else { 1.0 },
        animation_spec = float_tween(exit_ms),
    );
    let alpha = animate_float_as_state(
        if layout_index < max_visible { 1.0 } else { 0.0 },
        animation_spec = float_tween(exit_ms),
    );
    let shift = animate_float_as_state(
        translation_at(&heights.get(), bottom, o.expanded, layout_index, max_visible, dp),
        animation_spec = float_tween(exit_ms),
    );
    // Swiped: following the finger along the first way it moves (among those allowed).
    let drag_x = remember(|| Animatable(0.0f32));
    let drag_y = remember(|| Animatable(0.0f32));
    let size = remember(|| Rc::new(Cell::new(Size::Zero)));
    let scope = remember_coroutine_scope();
    let ways = if o.swipeable { o.swipe_directions } else { ToastSwipeDirections::None };
    let swipe = if ways.is_empty() {
        Modifier
    } else {
        let (x, y, sz, d, id, scope) =
            (drag_x.clone(), drag_y.clone(), size.clone(), d.clone(), id.clone(), scope.clone());
        Modifier.pointer_input(ways.mask, move |s: PointerInputScope| {
            let (x, y, sz, d, id, scope) = (x.clone(), y.clone(), sz.clone(), d.clone(), id.clone(), scope.clone());
            async move {
                let has_horizontal = ways.mask & ToastSwipeDirections::Horizontal.mask != 0;
                let has_vertical = ways.mask & ToastSwipeDirections::Vertical.mask != 0;
                // (-1 not yet, 0 horizontal, 1 vertical)
                let axis = Rc::new(Cell::new(-1));
                let moved = Rc::new(Cell::new(Offset::Zero));
                let tracker = Rc::new(RefCell::new(VelocityTracker::new()));
                let back = {
                    let (x, y, scope) = (x.clone(), y.clone(), scope.clone());
                    move || {
                        let (x, y) = (x.clone(), y.clone());
                        scope.launch(async move {
                            named_args!(x.animate_to(
                                0.0,
                                animation_spec = Arc::new(named_args!(tween(duration_millis = exit_ms)))
                            ))
                            .await;
                            named_args!(y.animate_to(
                                0.0,
                                animation_spec = Arc::new(named_args!(tween(duration_millis = exit_ms)))
                            ))
                            .await;
                        });
                    }
                };
                // (where the finger has taken it, kept here as it moves: the animatables follow a frame behind)
                let at = Rc::new(Cell::new(Offset::Zero));
                let (a1, m1, t1, at1) = (axis.clone(), moved.clone(), tracker.clone(), at.clone());
                let (a2, m2, t2, at2, x2, y2, scope2) =
                    (axis.clone(), moved.clone(), tracker.clone(), at.clone(), x.clone(), y.clone(), scope.clone());
                let (a3, t3, at3, back3) = (axis.clone(), tracker.clone(), at.clone(), back.clone());
                s.detect_drag_gestures(move |change: &PointerInputChange, amount: Offset| {
                    let m = m2.get() + amount;
                    m2.set(m);
                    if a2.get() < 0 {
                        a2.set(if m.x.abs() > m.y.abs() {
                            if has_horizontal { 0 } else { 1 }
                        } else if has_vertical {
                            1
                        } else {
                            0
                        });
                    }
                    t2.borrow_mut().add_position(change.uptime_millis, m);
                    let clamp = |now: f32, delta: f32, less: ToastSwipeDirections, more: ToastSwipeDirections| {
                        let lo = if ways.contains(less) { f32::NEG_INFINITY } else { 0.0 };
                        let hi = if ways.contains(more) { f32::INFINITY } else { 0.0 };
                        (now + delta).clamp(lo, hi)
                    };
                    let now = at2.get();
                    let next = if a2.get() == 0 {
                        Offset::new(
                            clamp(now.x, amount.x, ToastSwipeDirections::Left, ToastSwipeDirections::Right),
                            now.y,
                        )
                    } else {
                        Offset::new(now.x, clamp(now.y, amount.y, ToastSwipeDirections::Up, ToastSwipeDirections::Down))
                    };
                    at2.set(next);
                    let (x, y) = (x2.clone(), y2.clone());
                    scope2.launch(async move {
                        x.snap_to(next.x).await;
                        y.snap_to(next.y).await;
                    });
                })
                .on_drag_start(move |_| {
                    a1.set(-1);
                    m1.set(Offset::Zero);
                    at1.set(Offset::Zero);
                    t1.borrow_mut().reset_tracking();
                })
                .on_drag_end(move || {
                    let v = t3.borrow().calculate_velocity();
                    let horizontal = a3.get() == 0;
                    let offset = if horizontal { at3.get().x } else { at3.get().y };
                    let speed = if horizontal { v.x } else { v.y };
                    let way = swiped_away(horizontal, offset, speed, sz.get(), ways, dp);
                    if !way.is_empty() {
                        d.update(&id, |i| i.swiped_away = way.mask);
                        d.dismiss(&id);
                    } else {
                        at3.set(Offset::Zero);
                        back3();
                    }
                })
                .on_drag_cancel(back)
                .await
            }
        })
    };
    // Out the way it was swiped, else back the way it came.
    let exit_spec = || Arc::new(named_args!(tween(duration_millis = exit_ms)));
    let enter_ms = o.enter_transition_duration;
    let away = ToastSwipeDirections { mask: item.swiped_away };
    let toward = if bottom { 1 } else { -1 };
    let exit = if away == ToastSwipeDirections::Left {
        slide_out_horizontally(exit_spec(), |w: i32| -w)
    } else if away == ToastSwipeDirections::Right {
        slide_out_horizontally(exit_spec(), |w: i32| w)
    } else if away == ToastSwipeDirections::Up {
        slide_out_vertically(exit_spec(), |h: i32| -h)
    } else if away == ToastSwipeDirections::Down {
        slide_out_vertically(exit_spec(), |h: i32| h)
    } else {
        slide_out_vertically(exit_spec(), move |h: i32| h * toward)
    } + fade_out(float_tween(exit_ms), 0.0);
    let enter = slide_in_vertically(Arc::new(named_args!(tween(duration_millis = enter_ms))), move |h: i32| h * toward)
        + fade_in(float_tween(enter_ms), 0.0);
    let (x, y, sz) = (drag_x.clone(), drag_y.clone(), size.clone());
    let m = Modifier
        .on_size_changed(move |s: IntSize| sz.set(Size::new(s.width as f32, s.height as f32)))
        .graphics_layer_block(move |l: &mut GraphicsLayerScope| {
            l.alpha = alpha.value();
            l.transform_origin =
                TransformOrigin { pivot_fraction_x: 0.5, pivot_fraction_y: if bottom { 0.0 } else { 1.0 } };
            l.scale_x = scale.value();
            l.scale_y = scale.value();
            l.translation_x = x.value();
            l.translation_y = shift.value() + y.value();
        })
        .then(swipe);
    AnimatedVisibilityWithState(
        shown,
        modifier = m,
        enter = enter,
        exit = exit,
        content = move |_: &AnimatedVisibilityScope| {
            let (look, o, toast, d, id) = (look.clone(), o.clone(), toast.clone(), d.clone(), id.clone());
            KompozitionLocalProvider(
                &[
                    LocalToastBorderStroke.provides(look.border.clone()),
                    LocalToastBackground.provides(look.background.clone()),
                    LocalToastContentColor.provides(look.content),
                ],
                move || {
                    let (look, o, toast, d, id) = (look.clone(), o.clone(), toast.clone(), d.clone(), id.clone());
                    let (toast_for_box, toast_box) = (toast.clone(), o.toast_box.clone());
                    let body = move || {
                        let (look, o, toast, d, id) = (look.clone(), o.clone(), toast.clone(), d.clone(), id.clone());
                        Box(
                            modifier = Modifier.padding(Dp((o.elevation.0 * 1.5).max(10.0))),
                            content = move || {
                                let mut row = Modifier.width_in(look.width.min, look.width.max);
                                if look.width.fill_max_width {
                                    row = row.fill_max_width();
                                }
                                let shadow = if o.dark_theme { Color::Black } else { Color::Gray };
                                row = row
                                    .shadow(
                                        o.elevation,
                                        look.shape.clone(),
                                        None,
                                        o.shadow_ambient_color.unwrap_or(shadow),
                                        o.shadow_spot_color.unwrap_or(shadow),
                                    )
                                    .border_stroke(look.border.clone(), look.shape.clone())
                                    .background_brush(look.background.clone(), look.shape.clone())
                                    .padding_values(look.padding.clone())
                                    // (read out as it comes)
                                    .semantics_with(false, |c: &mut SemanticsConfiguration| {
                                        c.set_live_region(LiveRegionMode::Polite)
                                    });
                                let (o2, toast2) = (o.clone(), toast.clone());
                                Row(
                                    modifier = row,
                                    horizontal_arrangement = Arrangement::SpaceBetween,
                                    vertical_alignment = Alignment::CenterVertically,
                                    content = move || {
                                        let (o3, toast3) = (o2.clone(), toast2.clone());
                                        Row(
                                            modifier = Modifier.weight(1.0, false),
                                            vertical_alignment = Alignment::CenterVertically,
                                            content = move || {
                                                match &o3.icon_slot {
                                                    Some(slot) => slot(&toast3),
                                                    None => ToasterDefaults.icon_slot(&toast3),
                                                }
                                                match &o3.message_slot {
                                                    Some(slot) => slot(&toast3),
                                                    None => ToasterDefaults.message_slot(&toast3),
                                                }
                                            },
                                        );
                                        match &o2.action_slot {
                                            Some(slot) => slot(&toast2),
                                            None => ToasterDefaults.action_slot(&toast2),
                                        }
                                    },
                                );
                                if let Some(close) = &o.close_button {
                                    close(&toast);
                                } else if o.show_close_button {
                                    let (d, id) = (d.clone(), id.clone());
                                    ToastCloseButton(on_click = move || d.dismiss(&id));
                                }
                            },
                        );
                    };
                    match &toast_box {
                        Some(b) => b(&toast_for_box, &body),
                        None => body(),
                    }
                },
            );
        },
    );
}

/// Where the toasts' popup goes: at `alignment` of the window, moved by `offset`, whatever its anchor.
struct InWindow {
    alignment: Alignment,
    offset: IntOffset,
}

impl PopupPositionProvider for InWindow {
    fn calculate_position(
        &self,
        _anchor_bounds: IntRect,
        window_size: IntSize,
        layout_direction: LayoutDirection,
        popup_content_size: IntSize,
    ) -> IntOffset {
        let at = self.alignment.align(popup_content_size, window_size, layout_direction);
        IntOffset::new(at.x + self.offset.x, at.y + self.offset.y)
    }
}

/// The toasts of `state` (compose-sonner's `Toaster`): in a popup at `alignment` of the window (moved by `offset`),
/// over everything, letting presses elsewhere through; the newest in front, the others behind it (`expanded`: one
/// under another), up to `max_visible_toasts`. Each toast's look by its type (Sonner's colors with `rich_colors`,
/// light or `dark_theme`'s) unless `content_color`, `border`, `background`, `shape`, `content_padding` or
/// `width_policy` give one; its parts the slots' (`None`: [`ToasterDefaults`]'), its × `close_button` (`None`:
/// [`ToastCloseButton`] where `show_close_button`), `toast_box` around each. Swiped the ways `swipe_directions`
/// allows (`swipeable`); its time paused as `dismiss_pause` says.
///
/// Kotlin: `Toaster(state: ToasterState, modifier: Modifier = Modifier)`
#[kompozable]
pub fn Toaster(
    state: ToasterState,
    #[default(Modifier)] modifier: Modifier,
    #[default(3)] max_visible_toasts: i32,
    #[default(false)] expanded: bool,
    #[default(true)] swipeable: bool,
    #[default(false)] rich_colors: bool,
    #[default(false)] dark_theme: bool,
    #[default(false)] show_close_button: bool,
    #[default(None)] content_color: Option<Rc<dyn Fn(&Toast) -> Color>>,
    #[default(None)] border: Option<Rc<dyn Fn(&Toast) -> BorderStroke>>,
    #[default(None)] background: Option<Rc<dyn Fn(&Toast) -> Brush>>,
    #[default(None)] shape: Option<Rc<dyn Fn(&Toast) -> Arc<dyn Shape>>>,
    #[default(ToasterDefaults::Elevation)] elevation: Dp,
    #[default(None)] shadow_ambient_color: Option<Color>,
    #[default(None)] shadow_spot_color: Option<Color>,
    #[default(PaddingValues::Zero)] container_padding: PaddingValues,
    #[default(None)] content_padding: Option<Rc<dyn Fn(&Toast) -> PaddingValues>>,
    #[default(None)] width_policy: Option<Rc<dyn Fn(&Toast) -> ToastWidthPolicy>>,
    #[default(Alignment::BottomCenter)] alignment: Alignment,
    #[default(IntOffset::Zero)] offset: IntOffset,
    #[default(300)] enter_transition_duration: i32,
    #[default(255)] exit_transition_duration: i32,
    #[default(ToastDismissPause::OnInvisible)] dismiss_pause: ToastDismissPause,
    #[default(ToastSwipeDirections::Down)] swipe_directions: ToastSwipeDirections,
    #[default(None)] icon_slot: Option<Rc<dyn Fn(&Toast)>>,
    #[default(None)] message_slot: Option<Rc<dyn Fn(&Toast)>>,
    #[default(None)] action_slot: Option<Rc<dyn Fn(&Toast)>>,
    #[default(None)] close_button: Option<Rc<dyn Fn(&Toast)>>,
    #[default(None)] toast_box: Option<Rc<dyn Fn(&Toast, &dyn Fn())>>,
) {
    let d = state.data.clone();
    let items = d.toasts.get();
    let heights: Heights = remember(|| MutableState::new_confined(Vec::new(), never_equal_policy()));
    if items.is_empty() {
        return;
    }
    let max_visible = max_visible_toasts.max(1) as usize;
    let bottom = alignment.align(IntSize::new(0, 0), IntSize::new(0, 100), LayoutDirection::Ltr).y > 50;
    // Those composed: the newest max_visible_toasts and one more (going out of sight), not gone.
    let mut composed: Vec<usize> = Vec::new();
    for i in (0..items.len()).rev() {
        if composed.len() > max_visible {
            break;
        }
        if items[i].phase != Phase::Dismissed {
            composed.insert(0, i);
        }
    }
    // Their timers as dismiss_pause says; dismissed ones out of sight gone at once.
    let from = composed.len().saturating_sub(max_visible);
    let running: Vec<ToastId> = match dismiss_pause {
        ToastDismissPause::OnInvisible => composed[from..].iter().map(|&i| items[i].toast.id.clone()).collect(),
        ToastDismissPause::OnNotFront => composed.last().map(|&i| vec![items[i].toast.id.clone()]).unwrap_or_default(),
        ToastDismissPause::Never => Vec::new(),
    };
    let never = dismiss_pause == ToastDismissPause::Never;
    let composed_ids: Vec<ToastId> = composed.iter().map(|&i| items[i].toast.id.clone()).collect();
    let all_ids: Vec<ToastId> = items.iter().map(|i| i.toast.id.clone()).collect();
    let dismissed_unseen: Vec<ToastId> = items
        .iter()
        .filter(|i| i.phase == Phase::Dismissing && !composed_ids.contains(&i.toast.id))
        .map(|i| i.toast.id.clone())
        .collect();
    {
        let d = d.clone();
        SideEffect(move || {
            for id in &all_ids {
                if never || running.contains(id) {
                    d.resume(id);
                } else {
                    d.pause(id);
                }
            }
            for id in &dismissed_unseen {
                d.mark_dismissed(id);
            }
        });
    }
    // Each toast's look (compose-sonner's: Sonner's colors by type with rich colors).
    let look_of = move |t: &Toast| {
        let (bg, content, edge) = colors_of(if rich_colors { t.r#type } else { crate::ToastType::Normal }, dark_theme);
        ToastLook {
            content: content_color.as_ref().map_or(content, |f| f(t)),
            border: border.as_ref().map_or_else(|| BorderStroke(Dp(0.8), edge), |f| f(t)),
            background: background.as_ref().map_or_else(|| Brush::from(bg), |f| f(t)),
            shape: shape.as_ref().map_or_else(ToasterDefaults::Shape, |f| f(t)),
            padding: content_padding.as_ref().map_or_else(|| PaddingValues::all(Dp(16.0)), |f| f(t)),
            width: width_policy
                .as_ref()
                .map_or(ToastWidthPolicy { min: Dp(0.0), max: Dp(380.0), fill_max_width: true }, |f| f(t)),
        }
    };
    let options = Options {
        max_visible,
        expanded,
        swipeable,
        elevation,
        dark_theme,
        show_close_button,
        shadow_ambient_color,
        shadow_spot_color,
        enter_transition_duration,
        exit_transition_duration,
        swipe_directions,
        icon_slot,
        message_slot,
        action_slot,
        close_button,
        toast_box,
    };
    let looks: Vec<ToastLook> = composed.iter().map(|&i| look_of(&items[i].toast)).collect();
    let provider: Rc<dyn PopupPositionProvider> = Rc::new(InWindow { alignment, offset });
    let properties =
        PopupProperties { focusable: false, dismiss_on_click_outside: false, ..PopupProperties::default() };
    let shared = heights.clone();
    Popup(
        popup_position_provider = Some(provider),
        properties = properties,
        content = move || {
            let (items, composed, looks, options, d, shared) =
                (items.clone(), composed.clone(), looks.clone(), options.clone(), d.clone(), shared.clone());
            let measured = shared.clone();
            let expanded = options.expanded;
            Layout(
                modifier = modifier.clone().padding_values(container_padding.clone()),
                content = move || {
                    // The front one is the newest; one going out leaves its place to those behind it.
                    for (k, &i) in composed.iter().enumerate() {
                        let item = items[i].clone();
                        let layout_index =
                            composed[k + 1..].iter().filter(|&&j| items[j].phase != Phase::Dismissing).count();
                        let (d, options, shared, look) = (d.clone(), options.clone(), shared.clone(), looks[k].clone());
                        key(&item.toast.id.to_string(), move || {
                            ToastItem(d, item, layout_index, options, bottom, shared, look);
                        });
                    }
                },
                measure_policy =
                    measure_policy(move |scope: &MeasureScope, measurables: &[&dyn Measurable], c: Constraints| {
                        let placed: Vec<_> = measurables
                            .iter()
                            .map(|m| m.measure(Constraints::new(0, c.max_width, 0, c.max_height)))
                            .collect();
                        if placed.is_empty() {
                            return scope.layout(0, 0, |_| {});
                        }
                        let width = placed.iter().map(|p| p.width()).max().unwrap_or(0);
                        // Their heights from the front, for where those behind it go.
                        let by_place: Vec<f32> = placed.iter().rev().map(|p| p.height() as f32).collect();
                        if measured.peek() != by_place {
                            measured.set(by_place.clone());
                        }
                        let dp = scope.density().density;
                        let last = translation_at(&by_place, bottom, expanded, placed.len() - 1, max_visible, dp)
                            .abs()
                            .ceil() as i32;
                        let tallest = placed.last().map_or(0, |p| p.height()) + last;
                        let height = if c.has_bounded_height() { tallest.min(c.max_height) } else { tallest };
                        scope.layout(width, height, move |p| {
                            for placeable in &placed {
                                let y = if bottom { height - placeable.height() } else { 0 };
                                p.place(placeable, (width - placeable.width()) / 2, y);
                            }
                        })
                    }),
            );
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipe_directions_add_take_and_contain() {
        let ways = ToastSwipeDirections::Down + ToastSwipeDirections::Horizontal;
        assert!(ways.contains(ToastSwipeDirections::Left) && ways.contains(ToastSwipeDirections::Down));
        assert!(!ways.contains(ToastSwipeDirections::Up) && !ways.contains(ToastSwipeDirections::None));
        assert_eq!(ways - ToastSwipeDirections::Horizontal, ToastSwipeDirections::Down);
        assert!(ToastSwipeDirections::None.is_empty());
        // (a slow swipe down past 80% of the height, or a fast one past a fifth)
        let size = Size::new(300.0, 60.0);
        assert_eq!(swiped_away(false, 50.0, 0.0, size, ToastSwipeDirections::Down, 1.0), ToastSwipeDirections::Down);
        assert_eq!(swiped_away(false, 13.0, 700.0, size, ToastSwipeDirections::Down, 1.0), ToastSwipeDirections::Down);
        assert_eq!(swiped_away(false, 13.0, 0.0, size, ToastSwipeDirections::Down, 1.0), ToastSwipeDirections::None);
        assert_eq!(swiped_away(false, -50.0, 0.0, size, ToastSwipeDirections::Down, 1.0), ToastSwipeDirections::None);
    }
}
