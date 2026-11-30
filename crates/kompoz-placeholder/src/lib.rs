//! Placeholders while content loads (skeletons), as eygraber's compose-placeholder gives them (Accompanist's
//! placeholder carried on, its Material 3 module's defaults) — Compose has none since Accompanist's was retired; the
//! C++ Kompoz's port (stage 16 C1):
//!
//! ```text
//! Text(name, modifier = Modifier.placeholder(visible = loading, highlight = PlaceholderHighlight.shimmer()))
//! ```
//!
//! [`PlaceholderModifiers::placeholder`]: while `visible` the node is drawn as its shape in one color, its content
//! faded out (the two cross-fading as it shows and goes), a [`PlaceholderHighlight`] moving over it — a fade (a color
//! fading in and out over it) or a shimmer (a glow growing from its top start corner). [`PlaceholderDefaults`] gives
//! Material 3's colors and animations.

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

use kompoz_animation::{
    Animatable, AnimationVector1D, FiniteAnimationSpec, InfiniteRepeatableSpec, RepeatMode, infinite_repeatable,
    spring, tween,
};
use kompoz_coroutines::Job;
use kompoz_graphics::{Brush, Color, Offset, Rect, Shape, Size, TileMode};
use kompoz_material3::{MaterialTheme, content_color_for};
use kompoz_runtime::{named, named_args};
use kompoz_ui::draw::{ContentDrawScope, DrawModifierNode};
use kompoz_ui::graphics_context::{CornerRadii, LayerTransform};
use kompoz_ui::{Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

/// `color` at `alpha` (Kotlin's `color.copy(alpha = …)`).
fn with_alpha(color: Color, alpha: f32) -> Color {
    named_args!(color.copy(alpha = alpha))
}

// ---- PlaceholderHighlight ------------------------------------------------------------------------------------------

#[derive(Clone)]
enum HighlightKind {
    /// The companion: no highlight of its own.
    Companion,
    Fade(Color),
    Shimmer(Color, f32),
    /// One of the app's own: its brush and alpha for a progress.
    Custom(Rc<dyn Fn(f32, Size) -> Brush>, Rc<dyn Fn(f32) -> f32>),
}

/// What moves over a placeholder (compose-placeholder's `PlaceholderHighlight` interface): a brush for the progress
/// of its animation (0 to 1, run by [`animation_spec`](Self::animation_spec), repeated forever) and the placeholder's
/// size, drawn at an alpha for that progress. The value of the same name is the interface's companion, on which
/// [`fade`](Self::fade) and [`shimmer`](Self::shimmer) are called (`PlaceholderHighlight.shimmer()`); one of the app's
/// own is [`PlaceholderHighlight::new`]. Equal when the same fade or shimmer (their color, spec and peak); the app's
/// own only to a clone of it.
#[derive(Clone)]
pub struct PlaceholderHighlight {
    animation_spec: Option<InfiniteRepeatableSpec<f32>>,
    kind: HighlightKind,
}

/// The companion (Kotlin's `PlaceholderHighlight.Companion`), on which [`fade`](PlaceholderHighlight::fade) and
/// [`shimmer`](PlaceholderHighlight::shimmer) are called.
pub const PlaceholderHighlight: PlaceholderHighlight =
    PlaceholderHighlight { animation_spec: None, kind: HighlightKind::Companion };

#[named]
impl PlaceholderHighlight {
    /// One of the app's own (Kotlin's `object : PlaceholderHighlight { … }`): `brush` for a progress and the
    /// placeholder's size, drawn at `alpha` of the progress, the progress run by `animation_spec`.
    pub fn new(
        animation_spec: Option<InfiniteRepeatableSpec<f32>>,
        brush: impl Fn(f32, Size) -> Brush + 'static,
        alpha: impl Fn(f32) -> f32 + 'static,
    ) -> PlaceholderHighlight {
        PlaceholderHighlight { animation_spec, kind: HighlightKind::Custom(Rc::new(brush), Rc::new(alpha)) }
    }

    /// A color fading in and out over the whole placeholder (compose-placeholder's `PlaceholderHighlight.fade`):
    /// `highlight_color` at the progress as its alpha.
    ///
    /// Kotlin: `PlaceholderHighlight.fade(highlightColor: Color = PlaceholderDefaults.fadeHighlightColor, animationSpec: InfiniteRepeatableSpec<Float> = PlaceholderDefaults.fadeAnimationSpec)`
    pub fn fade(
        &self,
        #[default(PlaceholderDefaults.fade_highlight_color_with(None, 0.3))] highlight_color: Color,
        #[default(PlaceholderDefaults::fade_animation_spec())] animation_spec: InfiniteRepeatableSpec<f32>,
    ) -> PlaceholderHighlight {
        PlaceholderHighlight { animation_spec: Some(animation_spec), kind: HighlightKind::Fade(highlight_color) }
    }

    /// A glow growing from the top start corner across the placeholder, as wide as twice its longer side at the end,
    /// brightest `progress_for_max_alpha` of its way (compose-placeholder's `PlaceholderHighlight.shimmer`).
    ///
    /// Kotlin: `PlaceholderHighlight.shimmer(highlightColor: Color = PlaceholderDefaults.shimmerHighlightColor, animationSpec: InfiniteRepeatableSpec<Float> = PlaceholderDefaults.shimmerAnimationSpec, progressForMaxAlpha: Float = 0.6f)`
    pub fn shimmer(
        &self,
        #[default(PlaceholderDefaults.shimmer_highlight_color_with(None, 0.75))] highlight_color: Color,
        #[default(PlaceholderDefaults::shimmer_animation_spec())] animation_spec: InfiniteRepeatableSpec<f32>,
        #[default(0.6)] progress_for_max_alpha: f32,
    ) -> PlaceholderHighlight {
        PlaceholderHighlight {
            animation_spec: Some(animation_spec),
            kind: HighlightKind::Shimmer(highlight_color, progress_for_max_alpha),
        }
    }

    /// What runs its progress (Compose's `animationSpec`): none, none moves.
    pub fn animation_spec(&self) -> Option<InfiniteRepeatableSpec<f32>> {
        self.animation_spec.clone()
    }

    /// What it draws at `progress` over a placeholder of `size` (compose-placeholder's `brush`).
    pub fn brush(&self, progress: f32, size: Size) -> Brush {
        match &self.kind {
            HighlightKind::Companion => Brush::from(Color::Transparent),
            HighlightKind::Fade(color) => Brush::from(*color),
            HighlightKind::Shimmer(color, _) => {
                let radius = (size.width.max(size.height) * progress * 2.0).max(0.01);
                let colors = [with_alpha(*color, 0.0), *color, with_alpha(*color, 0.0)];
                Brush::radial_gradient(&colors, Offset::Zero, radius, TileMode::Clamp)
            }
            HighlightKind::Custom(brush, _) => brush(progress, size),
        }
    }

    /// Its alpha at `progress` (compose-placeholder's `alpha`): a fade's the progress; a shimmer's rising to 1 at its
    /// peak, falling after it.
    pub fn alpha(&self, progress: f32) -> f32 {
        match &self.kind {
            HighlightKind::Companion => 0.0,
            HighlightKind::Fade(_) => progress,
            HighlightKind::Shimmer(_, peak) => {
                let peak = peak.clamp(0.001, 0.999);
                if progress <= peak { progress / peak } else { 1.0 - (progress - peak) / (1.0 - peak) }
            }
            HighlightKind::Custom(_, alpha) => alpha(progress),
        }
    }
}

impl PartialEq for PlaceholderHighlight {
    fn eq(&self, other: &Self) -> bool {
        let kinds = match (&self.kind, &other.kind) {
            (HighlightKind::Companion, HighlightKind::Companion) => true,
            (HighlightKind::Fade(a), HighlightKind::Fade(b)) => a == b,
            (HighlightKind::Shimmer(a, p), HighlightKind::Shimmer(b, q)) => a == b && p == q,
            (HighlightKind::Custom(a, x), HighlightKind::Custom(b, y)) => Rc::ptr_eq(a, b) && Rc::ptr_eq(x, y),
            _ => false,
        };
        kinds && self.animation_spec == other.animation_spec
    }
}

impl fmt::Debug for PlaceholderHighlight {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            HighlightKind::Companion => f.write_str("PlaceholderHighlight"),
            HighlightKind::Fade(c) => write!(f, "Fade(highlightColor={c:?})"),
            HighlightKind::Shimmer(c, p) => write!(f, "Shimmer(highlightColor={c:?}, progressForMaxAlpha={p})"),
            HighlightKind::Custom(..) => f.write_str("PlaceholderHighlight(custom)"),
        }
    }
}

// ---- PlaceholderDefaults -------------------------------------------------------------------------------------------

/// Material 3's placeholder defaults (compose-placeholder-material3's `PlaceholderDefaults`): what reads the theme is
/// a method of the value (`PlaceholderDefaults.color()`), the animations associated functions.
#[derive(Clone, Copy, Debug)]
pub struct PlaceholderDefaults;

#[named]
impl PlaceholderDefaults {
    /// A fade's: 600 ms after 200, back and forth (`infiniteRepeatable(tween(600, delay 200), Reverse)`).
    pub fn fade_animation_spec() -> InfiniteRepeatableSpec<f32> {
        named_args!(infinite_repeatable(tween(600, 200), repeat_mode = RepeatMode::Reverse))
    }

    /// A shimmer's: 1700 ms after 200, over and over (`infiniteRepeatable(tween(1700, delay 200), Restart)`).
    pub fn shimmer_animation_spec() -> InfiniteRepeatableSpec<f32> {
        named_args!(infinite_repeatable(tween(1700, 200), repeat_mode = RepeatMode::Restart))
    }

    /// The placeholder's color: `content_color` at `content_alpha` over `background_color` (the theme's surface and
    /// what goes on it, at 10%).
    ///
    /// Kotlin: `PlaceholderDefaults.color(backgroundColor: Color = MaterialTheme.colorScheme.surface, contentColor: Color = contentColorFor(backgroundColor), contentAlpha: Float = 0.1f)`
    pub fn color(
        &self,
        #[default(None)] background_color: Option<Color>,
        #[default(None)] content_color: Option<Color>,
        #[default(0.1)] content_alpha: f32,
    ) -> Color {
        let background = background_color.unwrap_or_else(|| MaterialTheme::color_scheme().surface);
        let content = content_color.unwrap_or_else(|| content_color_for(background));
        with_alpha(content, content_alpha).composite_over(background)
    }

    /// A fade's highlight: `background_color` (the theme's surface) at `alpha`.
    ///
    /// Kotlin: `PlaceholderDefaults.fadeHighlightColor(backgroundColor: Color = MaterialTheme.colorScheme.surface, alpha: Float = 0.3f)`
    pub fn fade_highlight_color(
        &self,
        #[default(None)] background_color: Option<Color>,
        #[default(0.3)] alpha: f32,
    ) -> Color {
        self.fade_highlight_color_with(background_color, alpha)
    }

    /// [`fade_highlight_color`](Self::fade_highlight_color) with all its parameters, for plain code.
    pub fn fade_highlight_color_with(&self, background_color: Option<Color>, alpha: f32) -> Color {
        with_alpha(background_color.unwrap_or_else(|| MaterialTheme::color_scheme().surface), alpha)
    }

    /// [`shimmer_highlight_color`](Self::shimmer_highlight_color) with all its parameters, for plain code.
    pub fn shimmer_highlight_color_with(&self, background_color: Option<Color>, alpha: f32) -> Color {
        with_alpha(background_color.unwrap_or_else(|| MaterialTheme::color_scheme().inverse_surface), alpha)
    }

    /// A shimmer's highlight: `background_color` (the theme's inverse surface) at `alpha`.
    ///
    /// Kotlin: `PlaceholderDefaults.shimmerHighlightColor(backgroundColor: Color = MaterialTheme.colorScheme.inverseSurface, alpha: Float = 0.75f)`
    pub fn shimmer_highlight_color(
        &self,
        #[default(None)] background_color: Option<Color>,
        #[default(0.75)] alpha: f32,
    ) -> Color {
        self.shimmer_highlight_color_with(background_color, alpha)
    }
}

// ---- Modifier.placeholder ------------------------------------------------------------------------------------------

/// compose-placeholder's `Modifier.placeholder`.
#[named(trait PlaceholderModifiers)]
impl Modifier {
    /// While `visible`, the node drawn as `shape` (`None`: the theme's small shape) filled with `color` (unspecified:
    /// [`PlaceholderDefaults`]`.color()`), `highlight` moving over it, its content faded out — the placeholder and the
    /// content cross-fading along `placeholder_fade_animation_spec` and `content_fade_animation_spec` as it shows and
    /// goes (compose-placeholder-material3's `Modifier.placeholder`). It takes the content's room as it is laid out.
    ///
    /// Kotlin: `placeholder(visible: Boolean, color: Color = Color.Unspecified, shape: Shape? = null, highlight: PlaceholderHighlight? = null)`
    fn placeholder(
        self,
        visible: bool,
        #[default(Color::Unspecified)] color: Color,
        #[default(None)] shape: Option<Arc<dyn Shape>>,
        #[default(None)] highlight: Option<PlaceholderHighlight>,
        #[default(Arc::new(spring::<f32>()))] placeholder_fade_animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
        #[default(Arc::new(spring::<f32>()))] content_fade_animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
    ) -> Modifier {
        self.then_element(PlaceholderElement {
            visible,
            color,
            shape,
            highlight,
            placeholder_fade_animation_spec,
            content_fade_animation_spec,
        })
    }
}

struct PlaceholderElement {
    visible: bool,
    color: Color,
    shape: Option<Arc<dyn Shape>>,
    highlight: Option<PlaceholderHighlight>,
    placeholder_fade_animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
    content_fade_animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
}

impl PartialEq for PlaceholderElement {
    fn eq(&self, other: &Self) -> bool {
        let shapes = match (&self.shape, &other.shape) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.shape_eq(b.shape_as_any()),
            (None, None) => true,
            _ => false,
        };
        self.visible == other.visible
            && self.color == other.color
            && shapes
            && self.highlight == other.highlight
            && Arc::ptr_eq(&self.placeholder_fade_animation_spec, &other.placeholder_fade_animation_spec)
            && Arc::ptr_eq(&self.content_fade_animation_spec, &other.content_fade_animation_spec)
    }
}

impl ModifierNodeElement for PlaceholderElement {
    type Node = PlaceholderNode;
    fn create(&self) -> PlaceholderNode {
        let shown = if self.visible { 1.0 } else { 0.0 };
        PlaceholderNode {
            visible: self.visible,
            color: self.color,
            shape: self.shape.clone(),
            highlight: self.highlight.clone(),
            placeholder_fade: self.placeholder_fade_animation_spec.clone(),
            content_fade: self.content_fade_animation_spec.clone(),
            placeholder_alpha: Animatable(shown),
            content_alpha: Animatable(1.0 - shown),
            progress: Animatable(0.0f32),
            progress_job: None,
            handle: None,
        }
    }
    fn update(&self, node: &mut PlaceholderNode) {
        let shown = self.visible != node.visible;
        let highlighted = self.highlight != node.highlight;
        node.visible = self.visible;
        node.color = self.color;
        node.shape = self.shape.clone();
        node.highlight = self.highlight.clone();
        node.placeholder_fade = self.placeholder_fade_animation_spec.clone();
        node.content_fade = self.content_fade_animation_spec.clone();
        if shown {
            node.fade();
        }
        if shown || highlighted {
            node.run_highlight();
        }
        if let Some(h) = &node.handle {
            h.invalidate_draw();
        }
    }
    fn name(&self) -> &'static str {
        "placeholder"
    }
}

/// The node of `placeholder`: the placeholder's and the content's alphas and the highlight's progress animated in
/// its coroutines, read as it draws.
pub struct PlaceholderNode {
    visible: bool,
    color: Color,
    shape: Option<Arc<dyn Shape>>,
    highlight: Option<PlaceholderHighlight>,
    placeholder_fade: Arc<dyn FiniteAnimationSpec<f32>>,
    content_fade: Arc<dyn FiniteAnimationSpec<f32>>,
    placeholder_alpha: Animatable<f32, AnimationVector1D>,
    content_alpha: Animatable<f32, AnimationVector1D>,
    progress: Animatable<f32, AnimationVector1D>,
    progress_job: Option<Job>,
    handle: Option<NodeHandle>,
}

impl PlaceholderNode {
    /// The placeholder and the content cross-fading to what `visible` says.
    fn fade(&self) {
        let Some(scope) = self.handle.as_ref().and_then(|h| h.coroutine_scope()) else { return };
        let (target, placeholder, spec) =
            (if self.visible { 1.0 } else { 0.0 }, self.placeholder_alpha.clone(), self.placeholder_fade.clone());
        scope.launch(async move {
            named_args!(placeholder.animate_to(target, animation_spec = spec)).await;
        });
        let (content, spec) = (self.content_alpha.clone(), self.content_fade.clone());
        scope.launch(async move {
            named_args!(content.animate_to(1.0 - target, animation_spec = spec)).await;
        });
    }

    /// The highlight's progress, run from the start while the placeholder shows (or is going).
    fn run_highlight(&mut self) {
        if let Some(job) = self.progress_job.take() {
            job.cancel();
        }
        let Some(scope) = self.handle.as_ref().and_then(|h| h.coroutine_scope()) else { return };
        let Some(spec) = self.highlight.as_ref().and_then(|h| h.animation_spec()) else { return };
        if !self.visible && self.placeholder_alpha.value() < 0.01 {
            return;
        }
        let progress = self.progress.clone();
        self.progress_job = Some(scope.launch(async move {
            progress.snap_to(0.0).await;
            named_args!(progress.animate_to(1.0, animation_spec = Arc::new(spec))).await;
        }));
    }
}

/// Fades by `alpha` what `draw` draws (nothing below 1%, as it is above 99%), in a layer over `bounds`.
fn faded(scope: &mut ContentDrawScope, alpha: f32, draw: impl FnOnce(&mut ContentDrawScope)) {
    if alpha < 0.01 {
        return;
    }
    if alpha >= 0.99 {
        return draw(scope);
    }
    let bounds = Rect::from_offset_size(scope.origin(), scope.size());
    scope.context().push_layer(bounds, CornerRadii::Zero, alpha, LayerTransform::Identity);
    draw(scope);
    scope.context().pop_layer();
}

impl ModifierNode for PlaceholderNode {
    node_capabilities!(draw);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
        self.run_highlight();
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.progress_job = None;
    }
}

impl DrawModifierNode for PlaceholderNode {
    fn draw(&mut self, scope: &mut ContentDrawScope) {
        let content_alpha = self.content_alpha.value();
        let placeholder_alpha = self.placeholder_alpha.value();
        faded(scope, content_alpha, |s| s.draw_content());
        let Some(handle) = self.handle.clone() else { return };
        let theme = handle.current_value_of(MaterialTheme::LocalMaterialTheme());
        let color = if self.color.is_specified() {
            self.color
        } else {
            let surface = theme.color_scheme.surface;
            with_alpha(theme.color_scheme.content_color_for(surface), 0.1).composite_over(surface)
        };
        let shape: Arc<dyn Shape> = self.shape.clone().unwrap_or_else(|| Arc::new(theme.shapes.small.clone()));
        let highlight = self.highlight.clone();
        let progress = self.progress.value();
        faded(scope, placeholder_alpha, move |s| {
            let size = s.size();
            let outline = shape.create_outline(size, s.layout_direction(), &s.density());
            s.draw_outline(&outline, color);
            if let Some(h) = &highlight {
                named_args!(s.draw_outline(&outline, h.brush(progress, size), alpha = h.alpha(progress)));
            }
        });
    }
}

/// What an app writes with.
pub mod prelude {
    pub use crate::{PlaceholderDefaults, PlaceholderHighlight, PlaceholderModifiers};
}
