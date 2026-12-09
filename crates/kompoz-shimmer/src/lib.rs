//! The shimmer over a skeleton while content loads, as valentinilk's compose-shimmer gives it — Compose has none; the
//! C++ Kompoz's port (stage 16 C1):
//!
//! ```text
//! Column(modifier = Modifier.shimmer()) { Box(Modifier.size(48.dp).background(Color.LightGray)); … }
//!
//! val shimmer = rememberShimmer(shimmerBounds = ShimmerBounds.Window)
//! Row(modifier = Modifier.shimmer(shimmer)) { … }
//! ```
//!
//! [`ShimmerModifiers::shimmer`]: the content (a skeleton's grey boxes) masked by a bright band sweeping across it,
//! rotated by its theme's [`rotation`](ShimmerTheme::rotation) — each node its own sweep, or every node of one
//! [`remember_shimmer`] in step over the bounds it says ([`ShimmerBounds`]: the node's, the window's, or the app's
//! own). [`ShimmerTheme`] says how it looks and moves ([`LocalShimmerTheme`]: [`default_shimmer_theme`] by default).

#![allow(non_snake_case, non_upper_case_globals)]

use kompoz_animation::{
    Animatable, AnimationVector1D, Easing, InfiniteRepeatableSpec, KeyframesSpec, LinearEasing, RepeatMode,
    infinite_repeatable, keyframes, remember_infinite_transition,
};
use kompoz_coroutines::Job;
use kompoz_graphics::{BlendMode, Brush, Color, Dp, Offset, Rect, TileMode};
use kompoz_runtime::{KompozitionLocal, State, kompozable, named, named_args, remember};
use kompoz_ui::draw::{ContentDrawScope, DrawModifierNode};
use kompoz_ui::graphics_context::{CornerRadii, LayerTransform};
use kompoz_ui::layout::{GlobalPositionAwareModifierNode, LayoutCoordinates};
use kompoz_ui::platform::LocalWindowInfo;
use kompoz_ui::{Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities};
use std::cell::{Cell, RefCell};
use std::f32::consts::PI;
use std::rc::Rc;
use std::sync::Arc;

/// `color` at `alpha` (Kotlin's `color.copy(alpha = …)`).
fn with_alpha(color: Color, alpha: f32) -> Color {
    named_args!(color.copy(alpha = alpha))
}

/// A shimmer's sweep (compose-shimmer's `shimmerSpec`): 0 to 1 in `duration_millis` along `easing`, then 1 for
/// `delay_millis`.
///
/// Kotlin: `shimmerSpec(durationMillis: Int = 300, delayMillis: Int = 0, easing: Easing = LinearEasing)`
#[named]
pub fn shimmer_spec(
    #[default(300)] duration_millis: i32,
    #[default(0)] delay_millis: i32,
    #[default(Arc::new(LinearEasing))] easing: Arc<dyn Easing>,
) -> KeyframesSpec<f32> {
    shimmer_keyframes(duration_millis, delay_millis, easing)
}

fn shimmer_keyframes(duration_millis: i32, delay_millis: i32, easing: Arc<dyn Easing>) -> KeyframesSpec<f32> {
    keyframes(move |k| {
        k.duration_millis = duration_millis + delay_millis.max(0);
        k.at(0.0, 0).using(easing.clone());
        k.at(1.0, duration_millis);
        if delay_millis > 0 {
            k.at(1.0, duration_millis + delay_millis);
        }
    })
}

/// How a shimmer looks and moves (compose-shimmer's `ShimmerTheme`): the sweep's animation, how the band is blended
/// into the content (`DstIn`: the content as opaque as the band), its rotation (degrees, 0 and up), its colors and
/// their stops (`None`: spread evenly), its width. Equal by its looks and the sweep's spec.
#[derive(Clone, PartialEq)]
pub struct ShimmerTheme {
    pub animation_spec: InfiniteRepeatableSpec<f32>,
    pub blend_mode: BlendMode,
    pub rotation: f32,
    pub shader_colors: Vec<Color>,
    pub shader_color_stops: Option<Vec<f32>>,
    pub shimmer_width: Dp,
}

/// compose-shimmer's `defaultShimmerTheme`: 800 ms linear and 1.5 s still, repeated; `DstIn`; 15°; white at 25%,
/// 100%, 25% (stops 0, 0.5, 1); 400 dp wide.
///
/// Kotlin: `defaultShimmerTheme`
pub fn default_shimmer_theme() -> ShimmerTheme {
    ShimmerTheme {
        animation_spec: named_args!(infinite_repeatable(
            shimmer_keyframes(800, 1500, Arc::new(LinearEasing)),
            repeat_mode = RepeatMode::Restart,
        )),
        blend_mode: BlendMode::DstIn,
        rotation: 15.0,
        shader_colors: vec![with_alpha(Color::White, 0.25), Color::White, with_alpha(Color::White, 0.25)],
        shader_color_stops: Some(vec![0.0, 0.5, 1.0]),
        shimmer_width: Dp(400.0),
    }
}

/// The shimmer theme of what is composed inside (compose-shimmer's `LocalShimmerTheme`).
pub static LocalShimmerTheme: KompozitionLocal<ShimmerTheme> = KompozitionLocal::new(default_shimmer_theme);

/// Where a shimmer's band sweeps (compose-shimmer's `ShimmerBounds`): each node over its own bounds (`View`), the
/// window (`Window`: every node of the shimmer in step), or a rect the app gives
/// ([`Shimmer::update_bounds`]; `Custom`: nothing drawn until it does).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShimmerBounds {
    View,
    Window,
    Custom,
}

struct ShimmerData {
    theme: RefCell<ShimmerTheme>,
    bounds: Cell<ShimmerBounds>,
    /// Custom's, once set (`Some(None)`: the node's own, as View's).
    custom: RefCell<Option<Option<Rect>>>,
    progress: RefCell<Option<State<f32>>>,
}

/// A shimmer's sweep and bounds (compose-shimmer's `Shimmer`): `Modifier.shimmer(it)` on every node it sweeps over.
/// Equal only to itself (a clone of it).
#[derive(Clone)]
pub struct Shimmer {
    data: Rc<ShimmerData>,
}

impl PartialEq for Shimmer {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
    }
}

impl Shimmer {
    /// [`ShimmerBounds::Custom`]'s bounds, in the window (px); `None`: each node's own (compose-shimmer's
    /// `updateBounds`).
    pub fn update_bounds(&self, bounds: Option<Rect>) {
        *self.data.custom.borrow_mut() = Some(bounds);
    }

    fn progress(&self) -> f32 {
        self.data.progress.borrow().as_ref().map_or(0.0, |p| p.value())
    }
}

/// A shimmer of `shimmer_bounds` and `theme` (compose-shimmer's `rememberShimmer`): its sweep runs while it is
/// composed, the same for every node it is on.
///
/// Kotlin: `rememberShimmer(shimmerBounds: ShimmerBounds, theme: ShimmerTheme = LocalShimmerTheme.current): Shimmer`
#[kompozable]
pub fn remember_shimmer(
    shimmer_bounds: ShimmerBounds,
    #[default(LocalShimmerTheme.current())] theme: ShimmerTheme,
) -> Shimmer {
    let initial = theme.clone();
    let shimmer = remember(move || Shimmer {
        data: Rc::new(ShimmerData {
            theme: RefCell::new(initial),
            bounds: Cell::new(shimmer_bounds),
            custom: RefCell::new(None),
            progress: RefCell::new(None),
        }),
    });
    let progress = remember_infinite_transition().animate_float(0.0, 1.0, theme.animation_spec.clone());
    *shimmer.data.theme.borrow_mut() = theme;
    shimmer.data.bounds.set(shimmer_bounds);
    *shimmer.data.progress.borrow_mut() = Some(progress);
    shimmer
}

/// compose-shimmer's `Modifier.shimmer`.
#[named(trait ShimmerModifiers)]
impl Modifier {
    /// The content masked by the band of `custom_shimmer` sweeping across it (`None`: a shimmer of its own, over its
    /// own bounds, in [`LocalShimmerTheme`]'s theme) — drawn in a layer, the band blended into it by the theme's
    /// blend mode.
    ///
    /// Kotlin: `shimmer(customShimmer: Shimmer? = null)`
    fn shimmer(self, #[default(None)] custom_shimmer: Option<Shimmer>) -> Modifier {
        self.then_element(ShimmerElement { shimmer: custom_shimmer })
    }
}

#[derive(PartialEq)]
struct ShimmerElement {
    shimmer: Option<Shimmer>,
}

impl ModifierNodeElement for ShimmerElement {
    type Node = ShimmerNode;
    fn create(&self) -> ShimmerNode {
        ShimmerNode { shimmer: self.shimmer.clone(), own: Animatable(0.0f32), job: None, handle: None, bounds: None }
    }
    fn update(&self, node: &mut ShimmerNode) {
        let had_own = node.shimmer.is_none();
        node.shimmer = self.shimmer.clone();
        if had_own != node.shimmer.is_none() {
            node.run_own();
        }
        if let Some(h) = &node.handle {
            h.invalidate_draw();
        }
    }
    fn name(&self) -> &'static str {
        "shimmer"
    }
}

/// The node of `shimmer`: a given shimmer's sweep read as it draws, or a sweep of its own run in its coroutine.
pub struct ShimmerNode {
    shimmer: Option<Shimmer>,
    own: Animatable<f32, AnimationVector1D>,
    job: Option<Job>,
    handle: Option<NodeHandle>,
    /// Where it was in the window when last told.
    bounds: Option<Rect>,
}

impl ShimmerNode {
    /// Its own sweep (no shimmer given), run forever in the theme's spec.
    fn run_own(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel();
        }
        if self.shimmer.is_some() {
            return;
        }
        let Some(handle) = &self.handle else { return };
        let Some(scope) = handle.coroutine_scope() else { return };
        let spec = handle.current_value_of(&LocalShimmerTheme).animation_spec;
        let own = self.own.clone();
        self.job = Some(scope.launch(async move {
            named_args!(own.animate_to(1.0, animation_spec = Arc::new(spec))).await;
        }));
    }
}

impl ModifierNode for ShimmerNode {
    node_capabilities!(draw, global_position_aware);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
        self.run_own();
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.job = None;
    }
}

impl GlobalPositionAwareModifierNode for ShimmerNode {
    /// Moved in the window: the sweep crosses it elsewhere, drawn again (compose-shimmer's `updateBounds`).
    fn on_globally_positioned(&mut self, coordinates: &LayoutCoordinates) {
        let bounds = coordinates.bounds_in_window();
        if self.bounds.replace(bounds) != Some(bounds)
            && let Some(h) = &self.handle
        {
            h.invalidate_draw();
        }
    }
}

impl DrawModifierNode for ShimmerNode {
    fn draw(&mut self, scope: &mut ContentDrawScope) {
        let Some(handle) = self.handle.clone() else { return scope.draw_content() };
        let (theme, kind, custom, progress) = match &self.shimmer {
            Some(s) => (s.data.theme.borrow().clone(), s.data.bounds.get(), *s.data.custom.borrow(), s.progress()),
            None => (handle.current_value_of(&LocalShimmerTheme), ShimmerBounds::View, None, self.own.value()),
        };
        // Where it sweeps, in the window: the node, the window, or the app's rect (Custom: none yet, nothing drawn,
        // its content neither).
        let size = scope.size();
        let view = handle.coordinates().map_or(Rect::from_offset_size(Offset::Zero, size), |c| c.bounds_in_window());
        let area = match kind {
            ShimmerBounds::View => view,
            ShimmerBounds::Window => {
                let w = handle.current_value_of(&LocalWindowInfo).container_size();
                Rect::new(0.0, 0.0, w.width as f32, w.height as f32)
            }
            ShimmerBounds::Custom => match custom {
                None => return,
                Some(Some(r)) if r.width() <= 0.0 || r.height() <= 0.0 => return,
                Some(Some(r)) => r,
                Some(None) => view,
            },
        };
        if area.width() <= 0.0 || area.height() <= 0.0 {
            return scope.draw_content();
        }
        // The band's way: across the area along its rotated axis, from wholly before it to wholly after it
        // (compose-shimmer's translationDistance).
        let width = theme.shimmer_width.0 * scope.density().density;
        let rotation = theme.rotation.max(0.0) % 180.0;
        let rotation = 90.0 - (rotation - 90.0).abs(); // (0..90..0)
        let radians = rotation * PI / 180.0;
        let (half_w, half_h) = (area.width() / 2.0, area.height() / 2.0);
        let to_corner = (half_w * half_w + half_h * half_h).sqrt();
        let beta = (half_w / to_corner).acos();
        let distance = (beta - radians).cos() * to_corner * 2.0 + width;
        let along = -distance / 2.0 + distance * progress;
        let theta = theme.rotation * PI / 180.0;
        let axis = Offset::new(theta.cos(), theta.sin());
        // The area's center where this node is drawn (its own coordinates).
        let pivot = Offset::new(area.left + half_w - view.left, area.top + half_h - view.top);
        let at = |t: f32| Offset::new(pivot.x + axis.x * t, pivot.y + axis.y * t);
        let (start, end) = (at(along - width / 2.0), at(along + width / 2.0));
        let brush = match &theme.shader_color_stops {
            Some(stops) if stops.len() == theme.shader_colors.len() => {
                let pairs: Vec<(f32, Color)> = stops.iter().copied().zip(theme.shader_colors.iter().copied()).collect();
                Brush::linear_gradient_stops(&pairs, start, end, TileMode::Clamp)
            }
            _ => Brush::linear_gradient(&theme.shader_colors, start, end, TileMode::Clamp),
        };
        // The content in a layer, the band blended into it.
        let bounds = Rect::from_offset_size(scope.origin(), size);
        scope.context().push_layer(bounds, CornerRadii::Zero, 1.0, LayerTransform::Identity);
        scope.draw_content();
        named_args!(scope.draw_rect(brush, blend_mode = theme.blend_mode));
        scope.context().pop_layer();
    }
}

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        LocalShimmerTheme, Shimmer, ShimmerBounds, ShimmerModifiers, ShimmerTheme, default_shimmer_theme,
        remember_shimmer, shimmer_spec,
    };
}

// (stage 17 K10) Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;
