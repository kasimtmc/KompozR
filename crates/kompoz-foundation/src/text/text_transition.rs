//! Smooth text transitions (KompozR's own; Compose has none): a text whose height changes — it wraps to another line
//! or back, its text or its size changes — glides to its new height instead of jumping, and what is below it moves
//! with it; optionally its old text fades out as the new one fades in. Opt-in, for the whole app, one screen or one
//! text: [`SmoothText`] gives a [`TextTransition`] to every [`BasicText`](super::BasicText) under it (and so to every
//! design system's `Text`, all made of it) through [`LocalTextTransition`].
//!
//! ```text
//! SmoothText {                                     // every text under it glides to its new height
//!     Text("Shown: $first${if (scrolling) " · scrolling" else ""}")
//!     SmoothText(TextTransitionDefaults.crossfade()) {
//!         Text(status)                             // and this one crossfades its words too
//!     }
//! }
//! ```
//!
//! Its height follows `animate_content_height` (kompoz-animation's, KompozR's own on `animate_content_size`'s
//! machinery): only a change of the text glides, a change of the room it is given (the window resized or turned)
//! is followed at once; clipped only while it glides. Its animations run on the frame clock as every animation does
//! (a test's clock steps them), and with animations off (a `MotionDurationScale` of 0: the system's reduced motion)
//! a text changes at once.

use super::auto_size::TextAutoSize;
use super::basic_text::{BasicText, BasicTextValue};
use super::inline_content::InlineContentMap;
use super::modifiers::text_annotated_string::OnTextLayout;
use kompoz_animation::{
    Animatable, AnimationSpec, AnimationVector1D, ContentSizeModifiers, FiniteAnimationSpec, Spring, VectorConverter,
    VisibilityThreshold, spring,
};
use kompoz_coroutines::{LaunchedEffect, current_effect_coroutine_context};
use kompoz_graphics::{ColorProducer, IntSize};
use kompoz_runtime::{
    KompozitionLocal, KompozitionLocalProvider, MutableState, kompozable, mutable_state_of, named, named_args, remember,
};
use kompoz_text::{TextOverflow, TextStyle};
use kompoz_ui::layout::{
    IntrinsicMeasurable, IntrinsicMeasureScope, Measurable, MeasurePolicy, MeasureResult, MeasureScope, layout_into,
};
use kompoz_ui::{Constraints, Modifier, MotionDurationScale};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// How a text changes (KompozR's own; [`TextTransitionDefaults`] has the standard ones): its height along
/// `size_animation_spec` (at once without one), its old text fading out as the new one fades in along
/// `fade_animation_spec` (no fade without one). Given to the texts under a [`SmoothText`] ([`LocalTextTransition`]).
#[derive(Clone)]
pub struct TextTransition {
    pub size_animation_spec: Option<Arc<dyn FiniteAnimationSpec<IntSize>>>,
    pub fade_animation_spec: Option<Arc<dyn FiniteAnimationSpec<f32>>>,
}

impl TextTransition {
    /// Whether it changes a text at all (a height animation or a fade).
    pub fn is_animated(&self) -> bool {
        self.size_animation_spec.is_some() || self.fade_animation_spec.is_some()
    }
}

impl PartialEq for TextTransition {
    fn eq(&self, other: &Self) -> bool {
        fn same<T: ?Sized + PartialEq>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
            match (a, b) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b) || **a == **b,
                _ => false,
            }
        }
        same(&self.size_animation_spec, &other.size_animation_spec)
            && same(&self.fade_animation_spec, &other.fade_animation_spec)
    }
}

impl std::fmt::Debug for TextTransition {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("TextTransition")
            .field("size_animation_spec", &self.size_animation_spec.is_some())
            .field("fade_animation_spec", &self.fade_animation_spec.is_some())
            .finish()
    }
}

/// A transition (by default: its height gliding as [`TextTransitionDefaults::standard`]'s, no fade).
///
/// Kotlin: `TextTransition(sizeAnimationSpec: FiniteAnimationSpec<IntSize>? = TextTransitionDefaults.sizeAnimationSpec(), fadeAnimationSpec: FiniteAnimationSpec<Float>? = null)`
#[named(type)]
pub fn TextTransition(
    #[default(Some(TextTransitionDefaults::size_animation_spec()))] size_animation_spec: Option<
        Arc<dyn FiniteAnimationSpec<IntSize>>,
    >,
    #[default(None)] fade_animation_spec: Option<Arc<dyn FiniteAnimationSpec<f32>>>,
) -> TextTransition {
    TextTransition { size_animation_spec, fade_animation_spec }
}

/// KompozR's standard text transitions and their specs (Material 3's standard motion scheme's tokens: a text's height
/// is a spatial change, its fade an effect).
pub struct TextTransitionDefaults;

impl TextTransitionDefaults {
    /// The height's spec: Material 3's standard default spatial spring (damping 0.9, stiffness 700: about 300 ms,
    /// no visible overshoot), there within a pixel.
    ///
    /// Kotlin: `sizeAnimationSpec(): FiniteAnimationSpec<IntSize>`
    pub fn size_animation_spec() -> Arc<dyn FiniteAnimationSpec<IntSize>> {
        Arc::new(named_args!(spring(
            damping_ratio = 0.9,
            stiffness = 700.0,
            visibility_threshold = Some(IntSize::VisibilityThreshold)
        )))
    }

    /// The fade's spec: Material 3's standard default effects spring (critically damped, stiffness 1600: about
    /// 150 ms), there within 1/100 of opacity.
    ///
    /// Kotlin: `fadeAnimationSpec(): FiniteAnimationSpec<Float>`
    pub fn fade_animation_spec() -> Arc<dyn FiniteAnimationSpec<f32>> {
        Arc::new(named_args!(spring(
            damping_ratio = Spring::DampingRatioNoBouncy,
            stiffness = 1600.0,
            visibility_threshold = Some(0.01f32)
        )))
    }

    /// The standard: the height glides, the text changes at once (right for a text that changes often — a count
    /// following a scroll —, which a fade would keep half shown).
    ///
    /// Kotlin: `standard(): TextTransition`
    pub fn standard() -> TextTransition {
        TextTransition { size_animation_spec: Some(Self::size_animation_spec()), fade_animation_spec: None }
    }

    /// The height glides and the old text fades out as the new one fades in: for a text that changes now and then
    /// (a status, a label), where a swap would catch the eye.
    ///
    /// Kotlin: `crossfade(): TextTransition`
    pub fn crossfade() -> TextTransition {
        TextTransition {
            size_animation_spec: Some(Self::size_animation_spec()),
            fade_animation_spec: Some(Self::fade_animation_spec()),
        }
    }

    /// None: a text changes at once (what a text is outside a [`SmoothText`]; a `SmoothText` of it turns them off
    /// for a part of the UI).
    ///
    /// Kotlin: `none(): TextTransition`
    pub fn none() -> TextTransition {
        TextTransition { size_animation_spec: None, fade_animation_spec: None }
    }
}

impl Default for TextTransition {
    fn default() -> Self {
        TextTransitionDefaults::none()
    }
}

/// The transition the texts under it change with ([`TextTransitionDefaults::none`] outside a [`SmoothText`]).
pub static LocalTextTransition: KompozitionLocal<TextTransition> =
    KompozitionLocal::new_static(TextTransitionDefaults::none);

/// Texts that change smoothly (KompozR's own; Compose has none): every text in `content` — a
/// [`BasicText`](super::BasicText) and every design system's `Text` — changes as `transition` says: by default its
/// height glides when it wraps to another line or back, or its text or size changes, and what is below it moves with
/// it. Around the app's content for the whole app, around a screen or a single text for those; a nested one's
/// transition is its content's ([`TextTransitionDefaults::none`] turns them off there). Its first layout isn't
/// animated, a change of the room a text is given (the window resized) is followed at once, and with animations off
/// (the system's reduced motion) texts change at once.
///
/// Kotlin: `SmoothText(transition: TextTransition = TextTransitionDefaults.standard(), content: @Kompozable () -> Unit)`
#[kompozable]
pub fn SmoothText(
    #[default(TextTransitionDefaults::standard())] transition: TextTransition,
    content: impl Fn() + 'static,
) {
    KompozitionLocalProvider(&[LocalTextTransition.provides(transition)], content);
}

// ---------------------------------------------------------------------------------------------------------------
// BasicText's side

/// What BasicText passes on to the texts of a crossfade.
pub(crate) struct CrossfadeArgs {
    pub(crate) style: TextStyle,
    pub(crate) on_text_layout: Option<OnTextLayout>,
    pub(crate) overflow: TextOverflow,
    pub(crate) soft_wrap: bool,
    pub(crate) max_lines: usize,
    pub(crate) min_lines: usize,
    pub(crate) inline_content: InlineContentMap,
    pub(crate) color: Option<ColorProducer>,
    pub(crate) auto_size: Option<Rc<dyn TextAutoSize>>,
}

/// `modifier` with the transition's height animation (as is without one).
pub(crate) fn with_height_animation(modifier: Modifier, transition: &TextTransition) -> Modifier {
    match &transition.size_animation_spec {
        Some(spec) => named_args!(modifier.animate_content_height(animation_spec = spec.clone())),
        None => modifier,
    }
}

/// One text of a crossfade: its text and, once older than the newest, how visible it was when it began to go.
struct Shown {
    id: u64,
    text: BasicTextValue,
    from: Cell<f32>,
}

/// A crossfade's texts (the newest last) and the one its progress fades in now.
struct Fade {
    shown: RefCell<Vec<Shown>>,
    next_id: Cell<u64>,
    /// The id of the text the progress fades in (the others fading out with it).
    running_for: Cell<u64>,
    progress: Animatable<f32, AnimationVector1D>,
}

/// The most texts a crossfade shows at once (the newest and two going): texts that change faster than the fade leave
/// their oldest out (all but gone already).
const MAX_SHOWN: usize = 3;

impl Fade {
    /// How visible `id`'s text is with `progress` at `p`.
    fn alpha(&self, id: u64, p: f32) -> f32 {
        let shown = self.shown.borrow();
        let Some(newest) = shown.last() else { return 1.0 };
        if shown.len() == 1 {
            return 1.0;
        }
        let running = self.running_for.get() == newest.id;
        if id == newest.id {
            return if running { p } else { 0.0 };
        }
        let from = shown.iter().find(|s| s.id == id).map_or(0.0, |s| s.from.get());
        if running { from * (1.0 - p) } else { from }
    }

    /// Takes `text`: a new one starts fading in (unless `at_once`), the ones shown fading out from where they are.
    fn take(&self, text: &BasicTextValue, at_once: bool) {
        if self.shown.borrow().last().is_some_and(|s| s.text == *text) {
            return;
        }
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        if at_once || self.shown.borrow().is_empty() {
            *self.shown.borrow_mut() = vec![Shown { id, text: text.clone(), from: Cell::new(1.0) }];
            self.running_for.set(id);
            return;
        }
        let p = self.progress.peek();
        let alphas: Vec<f32> = self.shown.borrow().iter().map(|s| self.alpha(s.id, p)).collect();
        let mut shown = self.shown.borrow_mut();
        for (s, a) in shown.iter().zip(alphas) {
            s.from.set(a);
        }
        shown.retain(|s| s.from.get() > 0.01);
        while shown.len() >= MAX_SHOWN {
            shown.remove(0);
        }
        shown.push(Shown { id, text: text.clone(), from: Cell::new(0.0) });
    }
}

/// A text whose changes crossfade (BasicText under a transition with a fade): its texts one over the other at the
/// top start, as big as the newest (the height animation, in `modifier`, glides to it), clipped while more than one
/// is shown; the ones going hidden from accessibility, told to no layout callback.
#[kompozable]
pub(crate) fn TextCrossfade(
    text: BasicTextValue,
    modifier: Modifier,
    spec: Arc<dyn FiniteAnimationSpec<f32>>,
    args: Rc<CrossfadeArgs>,
) {
    let fade = remember(|| {
        Rc::new(Fade {
            shown: RefCell::new(Vec::new()),
            next_id: Cell::new(0),
            running_for: Cell::new(0),
            progress: Animatable::new(1.0f32, f32::VectorConverter, Some(0.01), "textCrossfade"),
        })
    });
    // (bumped as the old texts are let go: they leave the composition)
    let settled: MutableState<u64> = remember(|| mutable_state_of(0u64));
    let _ = settled.get();
    let motion_off =
        current_effect_coroutine_context().get::<MotionDurationScale>().is_some_and(|s| s.scale_factor() == 0.0);
    fade.take(&text, motion_off);
    let newest = fade.shown.borrow().last().map_or(0, |s| s.id);
    {
        let (fade, spec, settled) = (fade.clone(), spec.clone(), settled.clone());
        LaunchedEffect(newest, async move {
            if fade.running_for.get() == newest {
                return;
            }
            fade.progress.snap_to(0.0).await;
            fade.running_for.set(newest);
            let spec: Arc<dyn AnimationSpec<f32>> = spec;
            named_args!(fade.progress.animate_to(1.0, animation_spec = spec)).await;
            fade.shown.borrow_mut().retain(|s| s.id == newest);
            settled.set(settled.peek() + 1);
        });
    }
    let shown: Vec<(u64, BasicTextValue)> = fade.shown.borrow().iter().map(|s| (s.id, s.text.clone())).collect();
    let modifier = if shown.len() > 1 { modifier.clip_to_bounds() } else { modifier };
    let policy = remember(|| Rc::new(NewestSizePolicy) as Rc<dyn MeasurePolicy>);
    layout_into(modifier, policy, false, move || {
        // (the texts' own: no transition again)
        let (fade, args, shown) = (fade.clone(), args.clone(), shown.clone());
        KompozitionLocalProvider(&[LocalTextTransition.provides(TextTransitionDefaults::none())], move || {
            for (id, text) in shown.clone() {
                let is_newest = id == newest;
                let (fade, args) = (fade.clone(), args.clone());
                kompoz_runtime::key(&id, move || {
                    let f = fade.clone();
                    let mut m = Modifier.graphics_layer_block(move |layer| {
                        layer.alpha = f.alpha(id, f.progress.value());
                    });
                    if !is_newest {
                        m = m.clear_and_set_semantics(|_| {});
                    }
                    named_args!(BasicText(
                        text,
                        modifier = m,
                        style = args.style.clone(),
                        on_text_layout = if is_newest { args.on_text_layout.clone() } else { None },
                        overflow = args.overflow,
                        soft_wrap = args.soft_wrap,
                        max_lines = args.max_lines,
                        min_lines = args.min_lines,
                        inline_content = args.inline_content.clone(),
                        color = args.color.clone(),
                        auto_size = args.auto_size.clone(),
                    ));
                });
            }
        });
    });
}

/// A crossfade's layout: its texts measured alike, one over the other at the top start, as big as the newest (the
/// last); its intrinsic sizes the newest's.
struct NewestSizePolicy;

impl MeasurePolicy for NewestSizePolicy {
    fn measure(
        &self,
        scope: &MeasureScope,
        measurables: &[&dyn Measurable],
        constraints: Constraints,
    ) -> MeasureResult {
        let placeables: Vec<_> = measurables.iter().map(|m| m.measure(constraints)).collect();
        let (width, height) =
            placeables.last().map_or((constraints.min_width, constraints.min_height), |p| (p.width(), p.height()));
        scope.layout(width, height, move |p| {
            for placeable in &placeables {
                p.place_relative(placeable, 0, 0);
            }
        })
    }

    fn min_intrinsic_width(&self, _: &IntrinsicMeasureScope, m: &[&dyn IntrinsicMeasurable], height: i32) -> i32 {
        m.last().map_or(0, |m| m.min_intrinsic_width(height))
    }
    fn min_intrinsic_height(&self, _: &IntrinsicMeasureScope, m: &[&dyn IntrinsicMeasurable], width: i32) -> i32 {
        m.last().map_or(0, |m| m.min_intrinsic_height(width))
    }
    fn max_intrinsic_width(&self, _: &IntrinsicMeasureScope, m: &[&dyn IntrinsicMeasurable], height: i32) -> i32 {
        m.last().map_or(0, |m| m.max_intrinsic_width(height))
    }
    fn max_intrinsic_height(&self, _: &IntrinsicMeasureScope, m: &[&dyn IntrinsicMeasurable], width: i32) -> i32 {
        m.last().map_or(0, |m| m.max_intrinsic_height(width))
    }
}
