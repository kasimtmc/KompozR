//! `Modifier.animate_content_size`, as Compose's `AnimationModifier.kt`: a layout that animates its own size to its
//! content's as the content's changes, clipped to it; in a lookahead scope, to its content's lookahead size, its
//! content measured at the lookahead constraints all along. And KompozR's own `Modifier.animate_content_height`, on
//! the same machinery: only the height glides, and only when the content changes (a change of the room it is given
//! is followed at once), clipped only while it glides.
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/animation/AnimationModifier.kt`
//! (Copyright 2020 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for
//! KompozR (see NOTICE).

use crate::{Animatable, AnimationEndReason, AnimationSpec, AnimationVector2D, FiniteAnimationSpec, Spring};
use crate::{VectorConverter, VisibilityThreshold, spring};
use kompoz_coroutines::{CoroutineStart, LocalEffectCoroutineContext};
use kompoz_graphics::IntSize;
use kompoz_runtime::{named, named_args};
use kompoz_ui::draw::{ContentDrawScope, DrawModifierNode};
use kompoz_ui::graphics_context::ClipOp;
use kompoz_ui::layout::{IntrinsicMeasurable, IntrinsicMeasureScope, LayoutModifierNode, Measurable, MeasureResult};
use kompoz_ui::layout::{MeasureScope, PlacementScope};
use kompoz_ui::node_capabilities;
use kompoz_ui::{Alignment, Constraints, Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle};
use kompoz_ui::{MotionDurationScale, VerticalAlignment};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// What `animate_content_size` tells when an animation of its size ends (Compose's `finishedListener`): the size it
/// started from (where it was when interrupted, if it was) and the one it reached.
pub type SizeAnimationFinishedListener = Rc<dyn Fn(IntSize, IntSize)>;

/// The spec `animate_content_size` animates by unless given one (Compose's default): a spring, medium-low stiff,
/// there within a pixel.
fn default_size_spec() -> Arc<dyn FiniteAnimationSpec<IntSize>> {
    Arc::new(named_args!(spring(
        stiffness = Spring::StiffnessMediumLow,
        visibility_threshold = Some(IntSize::VisibilityThreshold)
    )))
}

/// The modifiers animating a layout's size (Compose's `Modifier.animateContentSize` overloads).
#[named(trait ContentSizeModifiers)]
impl Modifier {
    /// Animates its own size to its content's whenever the content's changes (the modifier after it, or the
    /// layout's own content at the end of the chain), so its parent sees the size change gradually (Compose's
    /// `animateContentSize(animationSpec, alignment, finishedListener)`): along `animation_spec`, the content placed
    /// by `alignment` in the size along the way and clipped to it; `finished_listener` told the start and the end
    /// sizes of each animation that ends (not of one interrupted: the next starts from where it was). Its first
    /// size isn't animated. In a [`LookaheadScope`](kompoz_ui::LookaheadScope), it animates to its content's
    /// lookahead size, the content measured with the lookahead constraints throughout.
    ///
    /// Kotlin: `animateContentSize(animationSpec: FiniteAnimationSpec<IntSize> = spring(stiffness = Spring.StiffnessMediumLow, visibilityThreshold = IntSize.VisibilityThreshold), alignment: Alignment = Alignment.TopStart, finishedListener: ((initialValue: IntSize, targetValue: IntSize) -> Unit)? = null)`
    fn animate_content_size(
        self,
        #[default(default_size_spec())] animation_spec: Arc<dyn FiniteAnimationSpec<IntSize>>,
        #[default(Alignment::TopStart)] alignment: Alignment,
        #[default(None)] finished_listener: Option<SizeAnimationFinishedListener>,
    ) -> Modifier {
        self.clip_to_bounds().then_element(SizeAnimationModifierElement {
            animation_spec,
            alignment,
            finished_listener,
            height_only: None,
        })
    }

    /// The same at the top start (Compose's `animateContentSize(animationSpec, finishedListener)`, the overload
    /// without an alignment).
    ///
    /// Kotlin: `animateContentSize(animationSpec: FiniteAnimationSpec<IntSize> = spring(stiffness = Spring.StiffnessMediumLow, visibilityThreshold = IntSize.VisibilityThreshold), finishedListener: ((initialValue: IntSize, targetValue: IntSize) -> Unit)? = null)`
    fn animate_content_size_top_start(
        self,
        #[default(default_size_spec())] animation_spec: Arc<dyn FiniteAnimationSpec<IntSize>>,
        #[default(None)] finished_listener: Option<SizeAnimationFinishedListener>,
    ) -> Modifier {
        self.clip_to_bounds().then_element(SizeAnimationModifierElement {
            animation_spec,
            alignment: Alignment::TopStart,
            finished_listener,
            height_only: None,
        })
    }

    /// Animates its own height to its content's when the content's changes (KompozR's own, on
    /// `animate_content_size`'s machinery): a text that wraps to another line, a size or a text that changes, glide
    /// to their new height along `animation_spec` (its width ignored), and what is below moves with it; its width
    /// follows the content at once. Only a change of the content glides: a change of the room it is given (its
    /// constraints' widths: the window resized or turned, a pane opening) is followed at once, so a drag of the
    /// window's edge stays direct (smooth scaling's rule). The content is placed by `alignment` in the height along
    /// the way and clipped to it only while it glides (at rest it draws as without it: a glyph above its line isn't
    /// cut). Its first height isn't animated; with animations off (a [`MotionDurationScale`] of 0: the system's
    /// reduced motion, a test's), it follows at once. In a [`LookaheadScope`](kompoz_ui::LookaheadScope), it
    /// animates to its content's lookahead height. What foundation's `TextTransition` gives each text.
    ///
    /// Kotlin: `animateContentHeight(animationSpec: FiniteAnimationSpec<IntSize> = spring(stiffness = Spring.StiffnessMediumLow, visibilityThreshold = IntSize.VisibilityThreshold), alignment: Alignment.Vertical = Alignment.Top)`
    fn animate_content_height(
        self,
        #[default(default_size_spec())] animation_spec: Arc<dyn FiniteAnimationSpec<IntSize>>,
        #[default(Alignment::Top)] alignment: VerticalAlignment,
    ) -> Modifier {
        self.then_element(ContentHeightElement(SizeAnimationModifierElement {
            animation_spec,
            alignment: Alignment::TopStart,
            finished_listener: None,
            height_only: Some(alignment),
        }))
    }
}

/// `animate_content_size`'s element (Compose's SizeAnimationModifierElement): equal with an equal spec and alignment
/// and the same listener. `animate_content_height`'s too, its vertical alignment in `height_only`.
struct SizeAnimationModifierElement {
    animation_spec: Arc<dyn FiniteAnimationSpec<IntSize>>,
    alignment: Alignment,
    finished_listener: Option<SizeAnimationFinishedListener>,
    height_only: Option<VerticalAlignment>,
}

impl PartialEq for SizeAnimationModifierElement {
    fn eq(&self, other: &Self) -> bool {
        *self.animation_spec == *other.animation_spec
            && self.alignment == other.alignment
            && self.height_only == other.height_only
            && match (&self.finished_listener, &other.finished_listener) {
                (None, None) => true,
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                _ => false,
            }
    }
}

impl ModifierNodeElement for SizeAnimationModifierElement {
    type Node = SizeAnimationModifierNode;
    fn create(&self) -> SizeAnimationModifierNode {
        SizeAnimationModifierNode {
            animation_spec: self.animation_spec.clone(),
            alignment: self.alignment.clone(),
            listener: Rc::new(RefCell::new(self.finished_listener.clone())),
            lookahead_size: None,
            lookahead_constraints: None,
            anim_data: None,
            handle: None,
            height_only: self.height_only.clone(),
            room: None,
            clipping: false,
            shown: (0, 0),
            clipped: false,
            effect_context: None,
        }
    }
    fn update(&self, node: &mut SizeAnimationModifierNode) {
        node.animation_spec = self.animation_spec.clone();
        *node.listener.borrow_mut() = self.finished_listener.clone();
        node.alignment = self.alignment.clone();
        node.height_only = self.height_only.clone();
    }
    fn name(&self) -> &'static str {
        "animateContentSize"
    }
}

/// `animate_content_height`'s element: the same with a node that also draws (its clip while it glides), so
/// `animate_content_size`'s node stays a layout alone, as Compose's.
#[derive(PartialEq)]
struct ContentHeightElement(SizeAnimationModifierElement);

impl ModifierNodeElement for ContentHeightElement {
    type Node = ContentHeightNode;
    fn create(&self) -> ContentHeightNode {
        ContentHeightNode(self.0.create())
    }
    fn update(&self, node: &mut ContentHeightNode) {
        self.0.update(&mut node.0);
    }
    fn name(&self) -> &'static str {
        "animateContentHeight"
    }
}

/// The size animation (Compose's AnimData): its Animatable and the size the running animation started from.
struct AnimData {
    anim: Animatable<IntSize, AnimationVector2D>,
    start_size: Rc<Cell<IntSize>>,
}

/// `animate_content_size`'s node (Compose's SizeAnimationModifierNode): measures what it wraps and animates the size
/// it reports to that size (its lookahead size in a lookahead scope).
struct SizeAnimationModifierNode {
    animation_spec: Arc<dyn FiniteAnimationSpec<IntSize>>,
    alignment: Alignment,
    /// The listener (the node's latest: an animation ending tells the one there is then).
    listener: Rc<RefCell<Option<SizeAnimationFinishedListener>>>,
    /// What it measured to in the lookahead pass (Compose's `lookaheadSize`, InvalidSize as none).
    lookahead_size: Option<IntSize>,
    /// The constraints of the lookahead pass (Compose's `lookaheadConstraints`, with `lookaheadConstraintsAvailable`).
    lookahead_constraints: Option<Constraints>,
    /// The animation, made with the first size (Compose's `animData`, a state its measure reads: here its measure
    /// reads the Animatable's value, and a reset node is measured again anyway).
    anim_data: Option<AnimData>,
    handle: Option<NodeHandle>,
    /// `animate_content_height`'s: its vertical alignment (only its height animated, at once on a change of room,
    /// clipped only while animating).
    height_only: Option<VerticalAlignment>,
    /// The widths of the constraints its content was last measured with (`animate_content_height`'s room).
    room: Option<(i32, i32)>,
    /// Whether it draws its content clipped (`animate_content_height`'s, while its height isn't its content's).
    clipping: bool,
    /// Its height shown and its content's offset down in it (`animate_content_height`'s clip).
    shown: (i32, i32),
    /// Whether it was drawn clipped (its drawing invalidated when `clipping` changes).
    clipped: bool,
    /// The effects' context where it is composed (a part of the UI may turn animations off in its own).
    effect_context: Option<kompoz_coroutines::CoroutineContext>,
}

impl ModifierNode for SizeAnimationModifierNode {
    node_capabilities!(layout);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
        if self.height_only.is_some() {
            self.effect_context = Some(cx.current_value_of(&LocalEffectCoroutineContext));
        }
        // (attached again, it may be in a tree without a lookahead scope)
        self.lookahead_size = None;
        self.lookahead_constraints = None;
    }

    fn on_reset(&mut self) {
        // (reset: the node may be reused, its animation is stale)
        self.anim_data = None;
        self.room = None;
        self.clipping = false;
    }
}

impl SizeAnimationModifierNode {
    /// The constraints the content is measured with outside the lookahead pass: the lookahead's when there was one
    /// (Compose's `targetConstraints`), so it isn't measured again all along the animation.
    fn target_constraints(&self, default: Constraints) -> Constraints {
        self.lookahead_constraints.unwrap_or(default)
    }

    /// Its size now, on its way to `target_size` (Compose's `animateTo`): the first one as it is; a new target (or one
    /// it was stopped short of) animated to from where it is.
    fn animate_to(&mut self, target_size: IntSize) -> IntSize {
        self.animate_or_snap_to(target_size, false)
    }

    /// As [`animate_to`](Self::animate_to), or there at once (`snap`: the animation, if one runs, stopped there).
    fn animate_or_snap_to(&mut self, target_size: IntSize, snap: bool) -> IntSize {
        let Some(data) = &self.anim_data else {
            let anim = Animatable::new(target_size, IntSize::VectorConverter, Some(IntSize::new(1, 1)), "Animatable");
            let value = anim.value();
            self.anim_data = Some(AnimData { anim, start_size: Rc::new(Cell::new(target_size)) });
            return value;
        };
        let anim = &data.anim;
        if snap {
            if anim.peek() != target_size || anim.is_running() {
                data.start_size.set(target_size);
                if let Some(scope) = self.handle.as_ref().and_then(|h| h.coroutine_scope()) {
                    let anim = anim.clone();
                    kompoz_runtime::named_args!(scope.launch(start = CoroutineStart::UNDISPATCHED, async move {
                        anim.snap_to(target_size).await;
                    }));
                }
            }
            return target_size;
        }
        let was_interrupted = target_size != anim.value() && !anim.is_running();
        if target_size != anim.target_value() || was_interrupted {
            data.start_size.set(anim.value());
            if let Some(scope) = self.handle.as_ref().and_then(|h| h.coroutine_scope()) {
                let (anim, start, listener) = (anim.clone(), data.start_size.clone(), self.listener.clone());
                let spec: Arc<dyn AnimationSpec<IntSize>> = self.animation_spec.clone();
                scope.launch(async move {
                    let result = named_args!(anim.animate_to(target_size, animation_spec = spec)).await;
                    if result.end_reason == AnimationEndReason::Finished {
                        let listener = listener.borrow().clone();
                        if let Some(l) = listener {
                            l(start.get(), result.end_state.value());
                        }
                    }
                });
            }
        }
        data.anim.value()
    }

    /// Whether animations end at once where it is (a [`MotionDurationScale`] of 0 in the effects' context where it
    /// is composed, or in its coroutines': its window's).
    fn motion_off(&self) -> bool {
        let scale = self.effect_context.as_ref().and_then(|c| c.get::<MotionDurationScale>()).or_else(|| {
            let scope = self.handle.as_ref().and_then(|h| h.coroutine_scope());
            scope.and_then(|s| s.coroutine_context().get::<MotionDurationScale>())
        });
        scale.is_some_and(|s| s.scale_factor() == 0.0)
    }

    /// `animate_content_height`'s size: its content's width, its height on its way to the content's (at once when
    /// the room it is measured in changed, or animations are off).
    fn height_toward(&mut self, target: IntSize, content_constraints: Constraints) -> IntSize {
        let room = (content_constraints.min_width, content_constraints.max_width);
        let room_changed = self.room.replace(room).is_some_and(|before| before != room);
        let snap = room_changed || self.motion_off();
        let height = self.animate_or_snap_to(IntSize::new(0, target.height), snap).height;
        self.clipping = height != target.height;
        IntSize::new(target.width, height)
    }
}

impl LayoutModifierNode for SizeAnimationModifierNode {
    fn measure(
        &mut self,
        scope: &MeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        let looking_ahead = scope.is_looking_ahead();
        let placeable = if looking_ahead {
            self.lookahead_constraints = Some(constraints);
            measurable.measure(constraints)
        } else {
            // (measured with the lookahead constraints when there are some: not again all along the animation)
            measurable.measure(self.target_constraints(constraints))
        };
        let measured_size = IntSize::new(placeable.width(), placeable.height());
        let size = if looking_ahead {
            self.lookahead_size = Some(measured_size);
            measured_size
        } else {
            let target = self.lookahead_size.unwrap_or(measured_size);
            let animated = if self.height_only.is_some() {
                self.height_toward(target, self.target_constraints(constraints))
            } else {
                self.animate_to(target)
            };
            // (within the constraints: its parent doesn't center it)
            constraints.constrain_size(animated)
        };
        let alignment = self.alignment.clone();
        let vertical = self.height_only.clone();
        if let Some(v) = &vertical {
            let shown = (size.height, v.align(measured_size.height, size.height));
            // (how it clips is its drawing's: drawn again when that changes, a kept recording not reused)
            if std::mem::replace(&mut self.shown, shown) != shown || self.clipping != self.clipped {
                self.clipped = self.clipping;
                if let Some(h) = &self.handle {
                    h.invalidate_draw();
                }
            }
        }
        let layout_direction = scope.layout_direction();
        scope.layout(size.width, size.height, move |p: &PlacementScope| match &vertical {
            Some(vertical) => p.place_relative(&placeable, 0, vertical.align(measured_size.height, size.height)),
            None => {
                let offset = alignment.align(measured_size, size, layout_direction);
                p.place(&placeable, offset.x, offset.y);
            }
        })
    }

    // (Compose's LayoutModifierNodeWithPassThroughIntrinsics: what it wraps answers)
    fn min_intrinsic_width(&mut self, _: &IntrinsicMeasureScope, m: &dyn IntrinsicMeasurable, height: i32) -> i32 {
        m.min_intrinsic_width(height)
    }
    fn min_intrinsic_height(&mut self, _: &IntrinsicMeasureScope, m: &dyn IntrinsicMeasurable, width: i32) -> i32 {
        m.min_intrinsic_height(width)
    }
    fn max_intrinsic_width(&mut self, _: &IntrinsicMeasureScope, m: &dyn IntrinsicMeasurable, height: i32) -> i32 {
        m.max_intrinsic_width(height)
    }
    fn max_intrinsic_height(&mut self, _: &IntrinsicMeasureScope, m: &dyn IntrinsicMeasurable, width: i32) -> i32 {
        m.max_intrinsic_height(width)
    }
}

/// `animate_content_height`'s node: `animate_content_size`'s, drawing its content clipped while it glides.
struct ContentHeightNode(SizeAnimationModifierNode);

impl ModifierNode for ContentHeightNode {
    node_capabilities!(layout, draw);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.0.on_attach(cx);
    }

    fn on_reset(&mut self) {
        self.0.on_reset();
    }
}

impl LayoutModifierNode for ContentHeightNode {
    fn measure(
        &mut self,
        scope: &MeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        self.0.measure(scope, measurable, constraints)
    }
    fn min_intrinsic_width(&mut self, s: &IntrinsicMeasureScope, m: &dyn IntrinsicMeasurable, height: i32) -> i32 {
        self.0.min_intrinsic_width(s, m, height)
    }
    fn min_intrinsic_height(&mut self, s: &IntrinsicMeasureScope, m: &dyn IntrinsicMeasurable, width: i32) -> i32 {
        self.0.min_intrinsic_height(s, m, width)
    }
    fn max_intrinsic_width(&mut self, s: &IntrinsicMeasureScope, m: &dyn IntrinsicMeasurable, height: i32) -> i32 {
        self.0.max_intrinsic_width(s, m, height)
    }
    fn max_intrinsic_height(&mut self, s: &IntrinsicMeasureScope, m: &dyn IntrinsicMeasurable, width: i32) -> i32 {
        self.0.max_intrinsic_height(s, m, width)
    }
}

impl DrawModifierNode for ContentHeightNode {
    fn draw(&mut self, scope: &mut ContentDrawScope) {
        let this = &self.0;
        if this.clipping {
            let size = scope.size();
            let (height, offset) = (this.shown.0 as f32, this.shown.1 as f32);
            // (in its own space, or in its content's — where a layout node's drawing is drawn with what it wraps)
            let top = if size.height == height { 0.0 } else { -offset };
            scope.clip_rect_with(0.0, top, size.width, top + height, ClipOp::Intersect, |c| c.draw_content());
        } else {
            scope.draw_content();
        }
    }
}
