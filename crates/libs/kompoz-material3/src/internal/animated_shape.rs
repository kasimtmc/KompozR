//! A shape that morphs from one corner-based shape to another, as Compose's internal AnimatedShape.kt (1.6): a
//! component's shape (a button's, a toggle button's, a menu item's) going to another along a spec, as one progress
//! from the shape it starts from to its target ([`lerp_corner_based_shape`], Compose's `Interpolatable.lerp`);
//! turned back to where it came from, the progress runs back from where it is, its velocity kept; its optical center
//! ([`ShapeWithHorizontalCenterOptically`]) moving with the shape, each corner within half the height.
//!
//! 1.6 replaced alpha17's four corner `Animatable`s (made as the shape first read them) by this one progress: the
//! shape no longer needs its size and density stored in its state, and a morph between shapes of one family is
//! exact at both ends.
//!
//! KompozR's shapes are `Send + Sync` (they are held in states and theme values), its `Animatable`s are the UI
//! thread's. So what the shape reads — the shapes it morphs between, the progress as a shared state of the
//! `Animatable`'s value, the last morph made — is shared with it ([`MorphShared`]), and the `Animatable` stays with
//! the state on the UI thread.
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/material3/internal/AnimatedShape.kt`
//! (Copyright 2024 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for
//! KompozR (see NOTICE).

use crate::horizontal_center_optically::{CenterOpticallyCoefficient, ShapeWithHorizontalCenterOptically};
use kompoz_animation::{Animatable, AnimationSpec, AnimationVector1D, FiniteAnimationSpec};
use kompoz_coroutines::LaunchedEffect;
use kompoz_graphics::{
    CornerBasedShape, CornerSize, Density, LayoutDirection, Outline, RoundedCornerShape, Shape, Size, lerp_corner_size,
};
use kompoz_runtime::{SharedState, kompozable, named_args, remember_keyed};
use std::fmt;
use std::future::Future;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// `fraction` of the way from `start` to `stop` (Compose's `Interpolatable.lerp(start, stop, fraction) as
/// CornerBasedShape`): shapes of one family corner by corner; of different families (a cut corner shape and a
/// rounded one) none can be made, so it switches half way, as `Interpolatable.lerp` does.
pub(crate) fn lerp_corner_based_shape(
    start: &CornerBasedShape,
    stop: &CornerBasedShape,
    fraction: f32,
) -> CornerBasedShape {
    if std::mem::discriminant(start) != std::mem::discriminant(stop) {
        return if fraction < 0.5 { start.clone() } else { stop.clone() };
    }
    let l = |a: &CornerSize, b: &CornerSize| lerp_corner_size(a, b, fraction);
    named_args!(start.copy(
        top_start = l(start.top_start(), stop.top_start()),
        top_end = l(start.top_end(), stop.top_end()),
        bottom_end = l(start.bottom_end(), stop.bottom_end()),
        bottom_start = l(start.bottom_start(), stop.bottom_start()),
    ))
}

/// What the shapes it morphs between are now (Compose's `startShape` and `targetShape`).
#[derive(Clone)]
struct Shapes {
    start: CornerBasedShape,
    target: CornerBasedShape,
}

/// What the morphed shape reads of its state (`Send + Sync`): the shapes, the progress (the state's `Animatable`
/// value, a read that subscribes the outline and the placement reading it), and the last morph made with the
/// progress it was made at (Compose's `cachedProgress` and `cachedMorphedShape`).
struct MorphShared {
    shapes: Mutex<Shapes>,
    progress: SharedState<f32>,
    cache: Mutex<Option<(f32, CornerBasedShape)>>,
}

impl MorphShared {
    fn shapes(&self) -> Shapes {
        self.shapes.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_shapes(&self, start: CornerBasedShape, target: CornerBasedShape) {
        *self.shapes.lock().unwrap_or_else(|e| e.into_inner()) = Shapes { start, target };
        // (Compose's `cachedMorphedShape = null`)
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// The shape at the progress now (Compose's `getMorphedShape()`): the one made last if the progress hasn't
    /// moved since — the layout and the draw of one frame read it each —, else a new one, kept.
    fn morphed_shape(&self) -> CornerBasedShape {
        let current_progress = self.progress.get();
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((progress, shape)) = &*cache
            && *progress == current_progress
        {
            return shape.clone();
        }
        let Shapes { start, target } = self.shapes();
        let morphed = lerp_corner_based_shape(&start, &target, current_progress);
        *cache = Some((current_progress, morphed.clone()));
        morphed
    }
}

/// The state of a shape morphing between corner-based shapes (Compose's internal `AnimatedShapeState`): from
/// `initial_shape`, along `spec`; at rest its progress is 1 (at its target).
pub(crate) struct AnimatedShapeState {
    pub(crate) spec: Arc<dyn FiniteAnimationSpec<f32>>,
    shared: Arc<MorphShared>,
    /// Compose's `progress`, from the start shape (0) to the target (1).
    progress: Animatable<f32, AnimationVector1D>,
}

impl AnimatedShapeState {
    pub(crate) fn new(initial_shape: CornerBasedShape, spec: Arc<dyn FiniteAnimationSpec<f32>>) -> AnimatedShapeState {
        let progress = kompoz_animation::Animatable(1.0);
        AnimatedShapeState {
            spec,
            shared: Arc::new(MorphShared {
                shapes: Mutex::new(Shapes { start: initial_shape.clone(), target: initial_shape }),
                progress: progress.as_shared_state(),
                cache: Mutex::new(None),
            }),
            progress,
        }
    }

    /// The shape it morphs from (Compose's `startShape`).
    pub(crate) fn start_shape(&self) -> CornerBasedShape {
        self.shared.shapes().start
    }

    /// The shape it morphs to (Compose's `targetShape`).
    pub(crate) fn target_shape(&self) -> CornerBasedShape {
        self.shared.shapes().target
    }

    /// The shape at its progress now (Compose's `getMorphedShape()`).
    pub(crate) fn morphed_shape(&self) -> CornerBasedShape {
        self.shared.morphed_shape()
    }

    /// Morphs to `new_target` (Compose's suspending `animateToShape`): nothing if it is the target already; back to
    /// the shape it came from, the progress turned around (1 - itself) and run on with its velocity reversed, so
    /// the motion carries on smoothly; to another shape, from the shape seen now (the start or the target at either
    /// end — no shape of shapes made there, which toggling would nest deeper each time —, else the morph there),
    /// the progress from 0.
    pub(crate) fn animate_to_shape(&self, new_target: CornerBasedShape) -> impl Future<Output = ()> + 'static {
        let (shared, progress) = (self.shared.clone(), self.progress.clone());
        let spec: Arc<dyn AnimationSpec<f32>> = self.spec.clone();
        async move {
            let Shapes { start, target } = shared.shapes();
            if target == new_target {
                return;
            }
            if new_target == start {
                shared.set_shapes(target, new_target);
                let (p, v) = (progress.peek(), progress.velocity());
                progress.snap_to(1.0 - p).await;
                named_args!(progress.animate_to(1.0, animation_spec = spec, initial_velocity = -v)).await;
            } else {
                let current_progress = progress.peek();
                let start = if current_progress == 1.0 {
                    target
                } else if current_progress == 0.0 {
                    start
                } else {
                    lerp_corner_based_shape(&start, &target, current_progress)
                };
                shared.set_shapes(start, new_target);
                progress.snap_to(0.0).await;
                named_args!(progress.animate_to(1.0, animation_spec = spec)).await;
            }
        }
    }
}

/// A key comparing a state by its instance (Compose's `remember(state)`).
struct InstanceKey<T>(Rc<T>);

impl<T> PartialEq for InstanceKey<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// A spec compared as Compose's specs are (`remember(animationSpec)`): by what it is.
struct SpecKey(Arc<dyn FiniteAnimationSpec<f32>>);

impl PartialEq for SpecKey {
    fn eq(&self, other: &Self) -> bool {
        *self.0 == *other.0
    }
}

/// The morphing shape of a state (Compose's private `object : ShapeWithHorizontalCenterOptically` of
/// `rememberAnimatedShape(state)`): the outline of its state's morphed shape; equal only to itself.
pub(crate) struct AnimatedShape {
    shared: Arc<MorphShared>,
}

impl PartialEq for AnimatedShape {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }
}

impl fmt::Debug for AnimatedShape {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "AnimatedShape({:p})", Arc::as_ptr(&self.shared))
    }
}

impl ShapeWithHorizontalCenterOptically for AnimatedShape {
    /// 0.11 of the start corners' average less the end corners', each corner of the morphed shape in `size` kept
    /// within half its height (Compose's `offset(size, density)`).
    fn offset(&self, size: Size, density: &Density) -> f32 {
        let range = |v: f32| v.clamp(0.0, (size.height / 2.0).max(0.0));
        let morphed = self.shared.morphed_shape();
        let ts = range(morphed.top_start().to_px(size, density));
        let te = range(morphed.top_end().to_px(size, density));
        let bs = range(morphed.bottom_start().to_px(size, density));
        let be = range(morphed.bottom_end().to_px(size, density));
        CenterOpticallyCoefficient * (((ts + bs) / 2.0) - ((te + be) / 2.0))
    }
}

impl Shape for AnimatedShape {
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline {
        self.shared.morphed_shape().create_outline(size, layout_direction, density)
    }
}

/// The shape of `state` (Compose's internal `rememberAnimatedShape(state)`), remembered while the state stays the
/// same.
#[kompozable]
pub(crate) fn remember_animated_shape_of_state(state: Rc<AnimatedShapeState>) -> Arc<dyn Shape> {
    let shared = state.shared.clone();
    remember_keyed(InstanceKey(state), move || Arc::new(AnimatedShape { shared }) as Arc<dyn Shape>)
}

/// A shape morphing to `current_shape` along `animation_spec` (Compose's internal `rememberAnimatedShape(
/// currentShape: CornerBasedShape, animationSpec)`): from the first shape given (a new spec starts again from the
/// shape then), to each new one as it is given. Shapes of one family morph corner by corner; of different families
/// it switches half way. (alpha17's `RoundedCornerShape` overload is gone in 1.6: a rounded shape is taken as the
/// corner-based shape it is.)
#[kompozable]
pub(crate) fn remember_animated_shape<S: Into<CornerBasedShape>>(
    current_shape: S,
    animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
) -> Arc<dyn Shape> {
    let current_shape: CornerBasedShape = current_shape.into();
    let state = remember_keyed(SpecKey(animation_spec.clone()), || {
        Rc::new(AnimatedShapeState::new(current_shape.clone(), animation_spec))
    });

    LaunchedEffect((current_shape.clone(), InstanceKey(state.clone())), state.animate_to_shape(current_shape));

    remember_animated_shape_of_state(state)
}

/// `shape` as a [`CornerBasedShape`] if it is one (Kotlin's `shape is CornerBasedShape` and the cast after it): a
/// rounded or cut corner shape (absolute or not), or a [`CornerBasedShape`] itself — what the components morph
/// with [`remember_animated_shape`] (their shapes' `isCornerBasedShape`).
pub(crate) fn as_corner_based_shape(shape: &Arc<dyn Shape>) -> Option<CornerBasedShape> {
    let any = shape.shape_as_any();
    if let Some(s) = any.downcast_ref::<CornerBasedShape>() {
        return Some(s.clone());
    }
    if let Some(s) = any.downcast_ref::<RoundedCornerShape>() {
        return Some(s.clone().into());
    }
    if let Some(s) = any.downcast_ref::<kompoz_graphics::CutCornerShape>() {
        return Some(s.clone().into());
    }
    if let Some(s) = any.downcast_ref::<kompoz_graphics::AbsoluteRoundedCornerShape>() {
        return Some(s.clone().into());
    }
    any.downcast_ref::<kompoz_graphics::AbsoluteCutCornerShape>().map(|s| s.clone().into())
}
