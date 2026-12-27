//! The ripple node, as Compose's material3-ripple Ripple.kt and CommonRipple.kt (the common path: the desktop's
//! and the web's): ripples spreading from presses, a state layer for hovers, focuses and drags, an inset focus ring,
//! each as the node's configuration says.
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/material3/ripple/Ripple.kt`
//! (Copyright 2026 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for
//! KompozR (see NOTICE).

use crate::border::BorderLogic;
use crate::ripple_node_configuration::{
    DragConfiguration, FocusConfiguration, HoverConfiguration, PressConfiguration, RippleNodeConfiguration,
};
use kompoz_animation::{Animatable, AnimationSpec, AnimationVector1D, LinearEasing, TweenSpec};
use kompoz_foundation::interaction::{
    DragInteraction, FocusInteraction, HoverInteraction, Interaction, InteractionId, InteractionSource,
    PressInteraction,
};
use kompoz_graphics::{Brush, Density, IntSize, Size, SolidColor};
use kompoz_material_ripple::__material3_ripple::{RippleAnimation, get_ripple_end_radius};
use kompoz_runtime::named_args;
use kompoz_ui::draw::{ContentDrawScope, DrawModifierNode, DrawScope, GraphicsLayer};
use kompoz_ui::layout::LayoutAwareModifierNode;
use kompoz_ui::modifier::ObserverModifierNode;
use kompoz_ui::platform::LocalPlatform;
use kompoz_ui::{ModifierNode, NodeCx, NodeHandle, node_capabilities};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// A ripple node (Compose's material3-ripple `createRippleModifierNode`), what a design system's ripple indication
/// makes for each component (its `IndicationNodeFactory::create`, or a node of its own delegating to it):
/// `ripple_node_configuration` says how it shows `interaction_source`'s interactions; it is read when the node is
/// attached and again whenever what it read changes (not as it draws: it may read composition locals and states).
///
/// Kotlin: `createRippleModifierNode(interactionSource: InteractionSource, rippleNodeConfiguration: () -> RippleNodeConfiguration)`
pub fn create_ripple_modifier_node(
    interaction_source: InteractionSource,
    ripple_node_configuration: impl Fn() -> RippleNodeConfiguration + 'static,
) -> Box<dyn ModifierNode> {
    Box::new(RippleNode {
        interaction_source,
        shared: Rc::new(RippleShared {
            configuration: Box::new(ripple_node_configuration),
            resolved: RefCell::new(None),
            target_radius: Cell::new(0.0),
            ripple_size: Cell::new(Size::Zero),
            has_valid_size: Cell::new(false),
            pending_interactions: RefCell::new(Vec::new()),
            ripples: RefCell::new(Vec::new()),
            animated_alpha: Animatable(0.0),
            animated_focus_ring_interpolation: Animatable(0.0),
            inner_focused_border: RefCell::new(None),
            outer_focused_border: RefCell::new(None),
            handle: RefCell::new(None),
            density: Cell::new(Density::default()),
        }),
    })
}

/// A press interaction, as the node keeps it.
#[derive(Clone, Copy)]
enum PressKind {
    Press(PressInteraction::Press),
    Release(PressInteraction::Press),
    Cancel(PressInteraction::Press),
}

/// What the node and its coroutines share (Compose's RippleNode and CommonRippleNode fields).
struct RippleShared {
    configuration: Box<dyn Fn() -> RippleNodeConfiguration>,
    /// The configuration last read (Compose's `_rippleNodeConfiguration`): none before it is attached.
    resolved: RefCell<Option<RippleNodeConfiguration>>,
    /// Worked out as it is measured; a ripple added before then waits (Compose's `targetRadius`).
    target_radius: Cell<f32>,
    ripple_size: Cell<Size>,
    has_valid_size: Cell<bool>,
    /// The presses that came before it had a size (Compose's `pendingInteractions`).
    pending_interactions: RefCell<Vec<PressKind>>,
    /// The ripples by their presses, in the order they came (Compose's `ripples` map).
    ripples: RefCell<Vec<(InteractionId, Rc<RippleAnimation>)>>,
    /// The state layer's alpha (Compose's `animatedAlpha`).
    animated_alpha: Animatable<f32, AnimationVector1D>,
    /// How far the focus ring is drawn, 0 to 1 (Compose's `animatedFocusRingInterpolation`).
    animated_focus_ring_interpolation: Animatable<f32, AnimationVector1D>,
    inner_focused_border: RefCell<Option<BorderLayer>>,
    outer_focused_border: RefCell<Option<BorderLayer>>,
    handle: RefCell<Option<NodeHandle>>,
    density: Cell<Density>,
}

/// A focus ring stroke's drawing and the layer a generic outline's is drawn in (Compose's
/// BorderLogicLayerDelegate).
#[derive(Default)]
struct BorderLayer {
    logic: BorderLogic,
    layer: Option<GraphicsLayer>,
}

impl RippleShared {
    fn invalidate_draw(&self) {
        if let Some(h) = self.handle.borrow().as_ref() {
            h.invalidate_draw();
        }
    }

    fn density(&self) -> Density {
        self.handle.borrow().as_ref().map_or(self.density.get(), |h| h.density())
    }

    /// The configuration, read where none is yet (Compose's `resolveRippleNodeConfiguration`).
    fn resolve(&self) -> RippleNodeConfiguration {
        self.configuration_refreshed(false)
    }

    /// The configuration, read again (its reads observed) when `force`d or none is yet; the radius worked out and the
    /// node redrawn where it changed (Compose's `getRippleNodeConfiguration`). Read only from attaching and from
    /// the reads' changes: never while drawing, an observed scope of its own.
    fn configuration_refreshed(&self, force: bool) -> RippleNodeConfiguration {
        let current = self.resolved.borrow().clone();
        let (resolved, changed) = match current {
            Some(current) if !force => (current, false),
            current => {
                let handle = self.handle.borrow().clone();
                let resolved = match handle {
                    Some(h) => h.observe_reads(|| (self.configuration)()),
                    None => (self.configuration)(),
                };
                let changed = current.as_ref() != Some(&resolved);
                (resolved, changed)
            }
        };
        *self.resolved.borrow_mut() = Some(resolved.clone());
        if changed {
            self.update_target_radius(&resolved);
            self.invalidate_draw();
        }
        resolved
    }

    /// The radius the ripples spread to, once it has a size: the configuration's, else worked out of the size (the
    /// spec's rather than Android's RippleDrawable.RADIUS_AUTO). Whether it changed.
    fn update_target_radius(&self, configuration: &RippleNodeConfiguration) -> bool {
        if !self.has_valid_size.get() {
            return false;
        }
        let density = self.density();
        let radius = if configuration.radius.is_unspecified() {
            get_ripple_end_radius(&density, configuration.is_bounded, self.ripple_size.get())
        } else {
            density.to_px(configuration.radius)
        };
        let changed = self.target_radius.get() != radius;
        if changed {
            self.target_radius.set(radius);
        }
        changed
    }

    fn handle_press_interaction(self: &Rc<Self>, press: PressKind) {
        match press {
            PressKind::Press(p) => self.add_ripple(p),
            PressKind::Release(p) | PressKind::Cancel(p) => self.remove_ripple(p),
        }
    }

    /// The ripples before finished, a new one spreading from the press (Compose's CommonRippleNode.addRipple).
    fn add_ripple(self: &Rc<Self>, interaction: PressInteraction::Press) {
        for (_, ripple) in self.ripples.borrow().iter() {
            ripple.finish();
        }
        let bounded = self.resolve().is_bounded;
        let origin = if bounded { Some(interaction.press_position) } else { None };
        let ripple_animation = Rc::new(RippleAnimation::new(origin, self.target_radius.get(), bounded));
        let id = interaction.id();
        self.ripples.borrow_mut().push((id, ripple_animation.clone()));
        let scope = self.handle.borrow().as_ref().and_then(|h| h.coroutine_scope());
        if let Some(scope) = scope {
            let shared = Rc::downgrade(self);
            scope.launch(async move {
                // (Kotlin's `finally`: gone once it ends, or is cancelled)
                let _remove = RemoveRipple(shared, id);
                ripple_animation.animate().await;
            });
        }
        self.invalidate_draw();
    }

    fn remove_ripple(&self, interaction: PressInteraction::Press) {
        let ripple = self.ripples.borrow().iter().find(|(id, _)| *id == interaction.id()).map(|(_, r)| r.clone());
        if let Some(ripple) = ripple {
            ripple.finish();
        }
    }
}

/// Removes a ripple from its node as its coroutine ends.
struct RemoveRipple(std::rc::Weak<RippleShared>, InteractionId);

impl Drop for RemoveRipple {
    fn drop(&mut self) {
        if let Some(shared) = self.0.upgrade() {
            shared.ripples.borrow_mut().retain(|(id, _)| *id != self.1);
            shared.invalidate_draw();
        }
    }
}

/// An interaction the state layer shows, by its kind and identity.
#[derive(Clone, Copy, PartialEq, Debug)]
enum StateInteraction {
    Hover(InteractionId),
    Focus(InteractionId),
    Drag(InteractionId),
}

/// What the node's collector keeps between interactions (the locals of Compose's `onAttach` coroutine).
#[derive(Default)]
struct Collector {
    interactions: Vec<StateInteraction>,
    current_interaction: Option<StateInteraction>,
    is_focused: bool,
}

/// The ripple node (Compose's RippleNode with CommonRippleNode, the common platforms' ripples): it doesn't redraw
/// for being updated, only for its ripples, state layer and focus ring.
struct RippleNode {
    interaction_source: InteractionSource,
    shared: Rc<RippleShared>,
}

impl ModifierNode for RippleNode {
    node_capabilities!(draw, layout_aware, observer);

    fn should_auto_invalidate(&self) -> bool {
        false
    }

    fn on_attach(&mut self, cx: &NodeCx) {
        *self.shared.handle.borrow_mut() = Some(cx.handle());
        self.shared.density.set(cx.density());
        // (read now, its reads observed: an otherwise unobserved function)
        self.shared.resolve();
        let shared = self.shared.clone();
        let scope = cx.coroutine_scope();
        let launcher = scope.clone();
        let collector = RefCell::new(Collector::default());
        let flow = self.interaction_source.interactions();
        scope.launch(flow.collect(move |interaction: Arc<dyn Interaction>| {
            let i = &*interaction;
            let mut c = collector.borrow_mut();
            let was_focused = c.is_focused;
            let press = if let Some(p) = i.downcast_ref::<PressInteraction::Press>() {
                Some(PressKind::Press(*p))
            } else if let Some(r) = i.downcast_ref::<PressInteraction::Release>() {
                Some(PressKind::Release(r.press))
            } else {
                i.downcast_ref::<PressInteraction::Cancel>().map(|c| PressKind::Cancel(c.press))
            };
            if let Some(press) = press {
                if shared.has_valid_size.get() {
                    shared.handle_press_interaction(press);
                } else {
                    // (handled once it has a size)
                    shared.pending_interactions.borrow_mut().push(press);
                }
            }
            let is_focus_interaction;
            {
                let list = &mut c.interactions;
                let remove = |list: &mut Vec<StateInteraction>, gone: StateInteraction| list.retain(|i| *i != gone);
                if let Some(e) = i.downcast_ref::<HoverInteraction::Enter>() {
                    list.push(StateInteraction::Hover(e.id()));
                } else if let Some(e) = i.downcast_ref::<HoverInteraction::Exit>() {
                    remove(list, StateInteraction::Hover(e.enter.id()));
                } else if let Some(f) = i.downcast_ref::<FocusInteraction::Focus>() {
                    list.push(StateInteraction::Focus(f.id()));
                    c.is_focused = true;
                } else if let Some(u) = i.downcast_ref::<FocusInteraction::Unfocus>() {
                    remove(list, StateInteraction::Focus(u.focus.id()));
                    if !list.iter().any(|i| matches!(i, StateInteraction::Focus(_))) {
                        c.is_focused = false;
                    }
                } else if let Some(s) = i.downcast_ref::<DragInteraction::Start>() {
                    list.push(StateInteraction::Drag(s.id()));
                } else if let Some(s) = i.downcast_ref::<DragInteraction::Stop>() {
                    remove(list, StateInteraction::Drag(s.start.id()));
                } else if let Some(s) = i.downcast_ref::<DragInteraction::Cancel>() {
                    remove(list, StateInteraction::Drag(s.start.id()));
                } else {
                    return;
                }
                is_focus_interaction = i.downcast_ref::<FocusInteraction::Focus>().is_some()
                    || i.downcast_ref::<FocusInteraction::Unfocus>().is_some();
            }
            // The latest is the one shown.
            let new_interaction = c.interactions.last().copied();
            let config = shared.resolve();
            if c.current_interaction == new_interaction {
                return;
            }
            let alpha = shared.animated_alpha.clone();
            match new_interaction {
                Some(new) => {
                    let target_alpha = match new {
                        StateInteraction::Hover(_) => match config.hover_configuration {
                            HoverConfiguration::Opacity(a) => a,
                            HoverConfiguration::None => 0.0,
                        },
                        StateInteraction::Focus(_) => match config.focus_configuration {
                            FocusConfiguration::Opacity(a) => a,
                            FocusConfiguration::InsetRing(_) | FocusConfiguration::None => 0.0,
                        },
                        StateInteraction::Drag(_) => match config.drag_configuration {
                            DragConfiguration::Opacity(a) => a,
                            DragConfiguration::None => 0.0,
                        },
                    };
                    let spec = incoming_state_layer_animation_spec_for(new);
                    launcher.launch(async move {
                        named_args!(alpha.animate_to(target_alpha, animation_spec = spec)).await;
                    });
                }
                None => {
                    let spec = outgoing_state_layer_animation_spec_for(c.current_interaction);
                    launcher.launch(async move {
                        named_args!(alpha.animate_to(0.0, animation_spec = spec)).await;
                    });
                }
            }
            if is_focus_interaction {
                let ring = shared.animated_focus_ring_interpolation.clone();
                match &config.focus_configuration {
                    FocusConfiguration::InsetRing(inset_ring) => {
                        // (animated only where the focus changed)
                        if was_focused != c.is_focused {
                            let (target, spec) = if c.is_focused {
                                (1.0, inset_ring.focusing_animation_spec.clone())
                            } else {
                                (0.0, inset_ring.unfocusing_animation_spec.clone())
                            };
                            let spec: Arc<dyn AnimationSpec<f32>> = spec;
                            launcher.launch(async move {
                                named_args!(ring.animate_to(target, animation_spec = spec)).await;
                            });
                        }
                    }
                    _ => {
                        launcher.launch(async move { ring.snap_to(0.0).await });
                    }
                }
            }
            c.current_interaction = new_interaction;
        }));
    }

    fn on_detach(&mut self, _cx: &NodeCx) {
        let shared = &self.shared;
        // (the layers go with the node; Compose gives them back to its graphics context)
        *shared.inner_focused_border.borrow_mut() = None;
        *shared.outer_focused_border.borrow_mut() = None;
        *shared.resolved.borrow_mut() = None;
        shared.has_valid_size.set(false);
        shared.ripple_size.set(Size::Zero);
        shared.target_radius.set(0.0);
        shared.pending_interactions.borrow_mut().clear();
        shared.ripples.borrow_mut().clear();
        *shared.handle.borrow_mut() = None;
    }
}

impl ObserverModifierNode for RippleNode {
    fn on_observed_reads_changed(&mut self) {
        self.shared.configuration_refreshed(true);
    }
}

impl LayoutAwareModifierNode for RippleNode {
    fn on_remeasured(&mut self, size: IntSize) {
        let shared = &self.shared;
        shared.has_valid_size.set(true);
        shared.ripple_size.set(Size::new(size.width as f32, size.height as f32));
        // (the radius worked out again for the size)
        if shared.update_target_radius(&shared.resolve()) {
            shared.invalidate_draw();
        }
        // The presses that waited for a size.
        let pending: Vec<PressKind> = shared.pending_interactions.borrow_mut().drain(..).collect();
        for press in pending {
            shared.handle_press_interaction(press);
        }
    }
}

impl DrawModifierNode for RippleNode {
    fn draw(&mut self, scope: &mut ContentDrawScope) {
        scope.draw_content();
        let shared = self.shared.clone();
        let config = shared.resolve();
        // Compose's CommonRippleNode.drawRipples: at the press configuration's alpha.
        let alpha = match config.press_configuration {
            PressConfiguration::Opacity(a) => a,
            PressConfiguration::None => 0.0,
        };
        if alpha != 0.0 {
            let color = config.color.get();
            let ripples: Vec<Rc<RippleAnimation>> = shared.ripples.borrow().iter().map(|(_, r)| r.clone()).collect();
            for ripple in ripples {
                ripple.draw(scope, named_args!(color.copy(alpha = alpha)));
            }
        }
        draw_state_layers(&shared, &config, scope);
    }
}

/// The state layer (a circle of the target radius at the animated alpha, clipped to the bounds when bounded) and
/// the focus ring, as far as it has grown (Compose's `drawStateLayers`).
fn draw_state_layers(shared: &RippleShared, config: &RippleNodeConfiguration, scope: &mut DrawScope) {
    let alpha = shared.animated_alpha.value();
    if alpha > 0.0 {
        let modulated_color = named_args!(config.color.get().copy(alpha = alpha));
        let radius = shared.target_radius.get();
        let center = scope.center();
        let circle = |s: &mut DrawScope| {
            s.draw_circle_with(modulated_color, radius, center, 1.0, Default::default(), None, Default::default())
        };
        if config.is_bounded {
            let size = scope.size();
            scope.clip_rect_with(0.0, 0.0, size.width, size.height, Default::default(), circle);
        } else {
            circle(scope);
        }
    }
    let interpolation = shared.animated_focus_ring_interpolation.value();
    if interpolation > 0.0 {
        let FocusConfiguration::InsetRing(inset_ring) = &config.focus_configuration else { return };
        let outline = inset_ring.shape.create_outline(scope.size(), scope.layout_direction(), &scope.density());
        let platform = shared.handle.borrow().as_ref().and_then(|h| h.cx()).map(|c| c.current_value_of(&LocalPlatform));
        for (border, width, inset, color) in [
            (
                &shared.inner_focused_border,
                inset_ring.inner_stroke_width,
                inset_ring.inner_stroke_inset,
                &inset_ring.inner_stroke_color,
            ),
            (
                &shared.outer_focused_border,
                inset_ring.outer_stroke_width,
                inset_ring.outer_stroke_inset,
                &inset_ring.outer_stroke_color,
            ),
        ] {
            let mut border = border.borrow_mut();
            let border = border.get_or_insert_with(BorderLayer::default);
            let BorderLayer { logic, layer } = border;
            let mut provider = || layer.get_or_insert_with(|| GraphicsLayer::new(platform.clone())).clone();
            let brush: Brush = SolidColor(color.get());
            logic.draw_border(scope, width * interpolation, inset * interpolation, &brush, &mut provider, &outline);
        }
    }
}

/// How a state layer comes in (Compose's `incomingStateLayerAnimationSpecFor`).
fn incoming_state_layer_animation_spec_for(interaction: StateInteraction) -> Arc<dyn AnimationSpec<f32>> {
    match interaction {
        StateInteraction::Hover(_) => default_tween_spec(),
        StateInteraction::Focus(_) | StateInteraction::Drag(_) => Arc::new(TweenSpec::new(45, 0, LinearEasing)),
    }
}

/// How a state layer goes (Compose's `outgoingStateLayerAnimationSpecFor`).
fn outgoing_state_layer_animation_spec_for(interaction: Option<StateInteraction>) -> Arc<dyn AnimationSpec<f32>> {
    match interaction {
        Some(StateInteraction::Drag(_)) => Arc::new(TweenSpec::new(150, 0, LinearEasing)),
        _ => default_tween_spec(),
    }
}

/// Compose's `DefaultTweenSpec`.
fn default_tween_spec() -> Arc<dyn AnimationSpec<f32>> {
    Arc::new(TweenSpec::new(15, 0, LinearEasing))
}
