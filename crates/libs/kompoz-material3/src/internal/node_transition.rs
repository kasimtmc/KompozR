//! Values a modifier node animates towards targets it works out from its own state (Compose's internal
//! NodeTransition.kt): what the text fields' container and indicator line nodes animate their colors and widths
//! with, without a composition — an [`Animatable`] made only once a target changes (so a node that never animates
//! keeps none), dropped as the node is detached.
//!
//! Compose's lambdas read the node's state as they run; here the node's shared state, `C`, is given to them (the
//! values live in that state, so they can't hold it themselves without a cycle).
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/material3/internal/NodeTransition.kt`
//! (Copyright 2026 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for
//! KompozR (see NOTICE).

use kompoz_animation::{
    Animatable, AnimationSpec, AnimationValue, AnimationVector, AnimationVector1D, AnimationVector4D,
    ColorVectorConverter, SnapSpec, VectorConverter,
};
use kompoz_coroutines::Job;
use kompoz_graphics::{Color, Dp};
use kompoz_runtime::named_args;
use kompoz_ui::NodeCx;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The values of a node (Compose's `NodeTransition(node)`): each animates towards its target as
/// [`update`](NodeTransition::update) finds that target changed.
pub(crate) struct NodeTransition<C> {
    values: Vec<Rc<dyn TransitionValue<C>>>,
}

/// What the transition does with each of its values, whatever their type.
trait TransitionValue<C> {
    fn update(&self, c: &C, cx: &NodeCx) -> bool;
    fn reset(&self);
}

impl<C: 'static> NodeTransition<C> {
    pub(crate) fn new() -> NodeTransition<C> {
        NodeTransition { values: Vec::new() }
    }

    /// A color animating towards `target_value` with `animation_spec` (Compose's `animateColor`), in the target's
    /// color space.
    pub(crate) fn animate_color(
        &mut self,
        animation_spec: impl Fn(&C) -> Arc<dyn AnimationSpec<Color>> + 'static,
        target_value: impl Fn(&C) -> Color + 'static,
    ) -> Rc<AnimatedValue<C, Color, AnimationVector4D>> {
        self.animate_value(
            |it: Color| Animatable((it, Color::VectorConverter(it.color_space()))),
            animation_spec,
            target_value,
        )
    }

    /// A dp animating towards `target_value` with `animation_spec` (Compose's `animateDp`).
    pub(crate) fn animate_dp(
        &mut self,
        animation_spec: impl Fn(&C) -> Arc<dyn AnimationSpec<Dp>> + 'static,
        target_value: impl Fn(&C) -> Dp + 'static,
    ) -> Rc<AnimatedValue<C, Dp, AnimationVector1D>> {
        self.animate_value(|it: Dp| Animatable((it, Dp::VectorConverter)), animation_spec, target_value)
    }

    /// A value animating towards `target_value` with `animation_spec` (Compose's `animateValue`): both read as the
    /// transition [updates](NodeTransition::update), with the node's state.
    pub(crate) fn animate_value<T: AnimationValue + PartialEq + 'static, V: AnimationVector + 'static>(
        &mut self,
        create_animatable: impl Fn(T) -> Animatable<T, V> + 'static,
        animation_spec: impl Fn(&C) -> Arc<dyn AnimationSpec<T>> + 'static,
        target_value: impl Fn(&C) -> T + 'static,
    ) -> Rc<AnimatedValue<C, T, V>> {
        let value = Rc::new(AnimatedValue {
            create_animatable: Box::new(create_animatable),
            animation_spec: Box::new(animation_spec),
            target_value: Box::new(target_value),
            animatable: RefCell::new(None),
            job: RefCell::new(None),
            target: RefCell::new(None),
        });
        self.values.push(value.clone());
        value
    }

    /// Animates the values whose target changed (Compose's `update`), the node's coroutines running them. Whether
    /// the caller must invalidate what reads them: a value made its [`Animatable`] or snapped to its target (an
    /// animatable's value is a state, its readers invalidated as it moves). Nothing while the node isn't attached.
    pub(crate) fn update(&self, c: &C, cx: Option<&NodeCx>) -> bool {
        let Some(cx) = cx.filter(|cx| cx.is_attached()) else { return false };
        let mut invalidate = false;
        // (Compose walks its linked list from the last value added)
        for value in self.values.iter().rev() {
            if value.update(c, cx) {
                invalidate = true;
            }
        }
        invalidate
    }

    /// Drops all animations (Compose's `reset`): to be called as the node is detached.
    pub(crate) fn reset(&self) {
        for value in self.values.iter().rev() {
            value.reset();
        }
    }
}

/// One value of a [`NodeTransition`] (Compose's inner class `AnimatedValue`).
pub(crate) struct AnimatedValue<C, T, V> {
    create_animatable: Box<dyn Fn(T) -> Animatable<T, V>>,
    animation_spec: Box<dyn Fn(&C) -> Arc<dyn AnimationSpec<T>>>,
    target_value: Box<dyn Fn(&C) -> T>,
    animatable: RefCell<Option<Animatable<T, V>>>,
    job: RefCell<Option<Job>>,
    /// The last target read, `None` while not read since reset.
    target: RefCell<Option<T>>,
}

impl<C, T: AnimationValue + PartialEq + 'static, V: AnimationVector + 'static> AnimatedValue<C, T, V> {
    /// The value now (Compose's `value`): the animatable's while there is one (a state read), else the last target
    /// read — or the target now, kept as the one read.
    pub(crate) fn value(&self, c: &C) -> T {
        if let Some(animatable) = self.animatable.borrow().as_ref() {
            return animatable.value();
        }
        if let Some(target) = self.target.borrow().as_ref() {
            return target.clone();
        }
        let target = (self.target_value)(c);
        *self.target.borrow_mut() = Some(target.clone());
        target
    }
}

impl<C, T: AnimationValue + PartialEq + 'static, V: AnimationVector + 'static> TransitionValue<C>
    for AnimatedValue<C, T, V>
{
    fn update(&self, c: &C, cx: &NodeCx) -> bool {
        let Some(old_target) = self.target.borrow().clone() else { return false };
        let new_target = (self.target_value)(c);
        if old_target == new_target {
            return false;
        }
        *self.target.borrow_mut() = Some(new_target.clone());
        let spec = (self.animation_spec)(c);
        if spec.as_any().downcast_ref::<SnapSpec<T>>().is_some_and(|it| it.delay == 0) {
            // An Animatable would only snap once its coroutine runs, after this frame: drop it, so that the value is
            // the new target right away.
            if let Some(job) = self.job.borrow_mut().take() {
                job.cancel();
            }
            *self.animatable.borrow_mut() = None;
            return true;
        }
        let existing = self.animatable.borrow().clone();
        let anim = existing.clone().unwrap_or_else(|| {
            let anim = (self.create_animatable)(old_target);
            *self.animatable.borrow_mut() = Some(anim.clone());
            anim
        });
        let job = cx.coroutine_scope().launch(async move {
            named_args!(anim.animate_to(new_target, animation_spec = spec)).await;
        });
        *self.job.borrow_mut() = Some(job);
        existing.is_none()
    }

    fn reset(&self) {
        *self.animatable.borrow_mut() = None;
        *self.job.borrow_mut() = None;
        *self.target.borrow_mut() = None;
    }
}
