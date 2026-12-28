//! A pane that animates, as Compose's adaptive-layout Pane.kt (1.4.0-alpha03):
//! [`AnimatedPane`](ThreePaneScaffoldPaneScope::AnimatedPane) (a pane's content coming in, going out and moving with
//! the scaffold's motion, a levitated pane's shape, shadow and drag-to-resize handle) and its scope
//! ([`AnimatedPaneScope`]). (1.4 removed the override API, `AnimatedPaneOverride` and `LocalAnimatedPaneOverride`, with
//! the others of material3 1.6.)
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/adaptive/layout/Pane.kt` (Copyright 2024 The Android
//! Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use super::animate_bounds_modifier::animate_bounds;
use super::drag_to_resize_state::{DragToResizeState, drag_to_resize};
use super::internal::delegable_modifier::delegable_semantics;
use super::internal::remember_utils::remember_ref;
use super::internal::strings::{Strings, get_string_of_node};
use super::pane_adapted_value::{PaneAdaptedValue, PaneScrim};
use super::pane_motion::{PaneMotion, PaneMotionDefaults, PaneScaffoldMotionDataProviderExt};
use super::pane_scaffold::{
    PaneScaffoldPaneScope, PaneScaffoldScope, PaneScaffoldTransitionScope, animated_pane,
    split_pane_and_content_modifiers,
};
use super::pane_scaffold_role::ThreePaneScaffoldRole;
use super::three_pane_scaffold_scope::ThreePaneScaffoldPaneScope;
use super::three_pane_scaffold_value::ThreePaneScaffoldValue;
use kompoz_animation::{AnimatedVisibilityScope, EnterTransition, ExitTransition, FiniteAnimationSpec};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Dp, IntOffset, IntRect, RectangleShape, Shape};
use kompoz_runtime::{kompozable, kompozable_block, named};
use kompoz_ui::focus::FocusProperties;
use kompoz_ui::{Alignment, Modifier};
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

#[named]
impl ThreePaneScaffoldPaneScope {
    /// The pane's content, animated with the scaffold (Compose's `ExtendedPaneScaffoldPaneScope.AnimatedPane`):
    /// shown while the pane isn't hidden, coming in by `enter_transition` and going out by `exit_transition` (by
    /// default the pane's motion's: sliding, expanding, fading as a modal), its bounds animated along
    /// `bounds_animation_spec` while it stays shown; focus and accessibility only while it takes interaction; clipped
    /// to `shape`. A levitated pane casts a 15 dp shadow of `shape` and brings its scrim; when it has a
    /// drag-to-resize state ([`AdaptStrategy::levitate`](crate::layout::AdaptStrategy::levitate)'s), it shows
    /// `drag_to_resize_handle` above its content, dragged and clicked to resize the pane (without a handle the
    /// whole pane drags and clicks to resize, without an indication). Of `modifier`, the preferred sizes, margins
    /// and graphics layers of properties go on the pane, the rest on its content. `content` is kept (its saveable
    /// state) while the pane is hidden. Composable.
    ///
    /// Kotlin: `AnimatedPane(modifier: Modifier = Modifier, enterTransition: EnterTransition = motionDataProvider.calculateDefaultEnterTransition(paneRole), exitTransition: ExitTransition = motionDataProvider.calculateDefaultExitTransition(paneRole), boundsAnimationSpec: FiniteAnimationSpec<IntRect> = PaneMotionDefaults.AnimationSpec, dragToResizeHandle: (@Kompozable (DragToResizeState) -> Unit)? = null, shape: Shape = RectangleShape, content: @Kompozable AnimatedPaneScope.() -> Unit)`
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    pub fn AnimatedPane(
        &self,
        #[default(Modifier)] modifier: Modifier,
        #[default(self.motion_data_provider().calculate_default_enter_transition(self.pane_role()))]
        enter_transition: EnterTransition,
        #[default(self.motion_data_provider().calculate_default_exit_transition(self.pane_role()))]
        exit_transition: ExitTransition,
        #[default(PaneMotionDefaults::AnimationSpec())] bounds_animation_spec: Arc<dyn FiniteAnimationSpec<IntRect>>,
        #[default(None)] drag_to_resize_handle: Option<Rc<dyn Fn(DragToResizeState)>>,
        #[default(Arc::new(RectangleShape))] shape: Arc<dyn Shape>,
        content: impl Fn(&AnimatedPaneScope) + 'static,
    ) {
        let args = AnimatedPaneArgs {
            scope: self.clone(),
            modifier,
            enter_transition,
            exit_transition,
            bounds_animation_spec,
            drag_to_resize_handle,
            shape,
            content: Rc::new(content),
        };
        kompozable_block!({
            AnimatedPaneImpl(args);
        })
    }
}

/// The arguments of an animated pane (what 1.2's override scope held; the override API is gone in 1.4).
#[derive(Clone)]
struct AnimatedPaneArgs {
    scope: ThreePaneScaffoldPaneScope,
    modifier: Modifier,
    enter_transition: EnterTransition,
    exit_transition: ExitTransition,
    bounds_animation_spec: Arc<dyn FiniteAnimationSpec<IntRect>>,
    drag_to_resize_handle: Option<Rc<dyn Fn(DragToResizeState)>>,
    shape: Arc<dyn Shape>,
    content: Rc<dyn Fn(&AnimatedPaneScope)>,
}

#[kompozable]
fn AnimatedPaneImpl(args: AnimatedPaneArgs) {
    let scope = args.scope.clone();
    let provider = scope.motion_data_provider();
    let scale_state = provider.predictive_back_scale_state.clone();
    let scale_conversion: Rc<dyn Fn(IntOffset) -> IntOffset> = Rc::new(move |offset| scale_state.convert(offset));
    let animating_bounds = scope.pane_motion() == PaneMotion::AnimateBounds;
    let progress_scope = scope.clone();
    let motion_progress: Rc<dyn Fn() -> f32> = Rc::new(move || progress_scope.motion_progress());
    let transition = scope.scaffold_state_transition();
    let pane_role = scope.pane_role();
    let pane_value = transition.target_state().get_ref(pane_role).clone();
    let (pane_modifier, content_modifier) = split_pane_and_content_modifiers(&args.modifier);
    let modifier = animate_bounds(
        animated_pane(Modifier),
        motion_progress,
        args.bounds_animation_spec.clone(),
        scale_conversion,
        scope.lookahead_scope(),
        animating_bounds,
    )
    .focus_requester(&scope.focus_requester(pane_role));
    let modifier = focusable_in_whole_tree(modifier, scope.is_interactable(), pane_role);
    // This is a workaround to b/375496210 - shadows cannot be faded so we have to apply shadows on
    // AnimatedVisibility instead of the content.
    let modifier = levitated_properties(modifier, &pane_value, &args.shape, args.drag_to_resize_handle.is_some())
        .then(if animating_bounds { Modifier } else { Modifier.clip_to_bounds() })
        // The pane modifiers contain: 1. size modifiers that have to be applied at this level so the scaffold can
        // read them from the parent data; 2. the graphics layer modifiers, which have to be applied last so they can
        // take effect on modifiers (like shadows) applied before them.
        .then(pane_modifier)
        .clip(PaneShape(args.shape.clone()));
    let handle_state = pane_value.levitated_drag_to_resize_state().cloned();
    let (content, holder, handle) = (args.content.clone(), scope.saveable_state_holder(), args.drag_to_resize_handle);
    transition.AnimatedVisibility(
        visible = move |value: &ThreePaneScaffoldValue| *value.get_ref(pane_role) != PaneAdaptedValue::Hidden,
        modifier = modifier,
        enter = args.enter_transition.clone(),
        exit = args.exit_transition.clone(),
        content = move |visibility: &AnimatedVisibilityScope| {
            let (content, visibility, content_modifier) =
                (content.clone(), visibility.clone(), content_modifier.clone());
            let (handle, handle_state) = (handle.clone(), handle_state.clone());
            holder.SaveableStateProvider(&pane_role.to_string(), move || {
                let (content, visibility, handle, handle_state) =
                    (content.clone(), visibility.clone(), handle.clone(), handle_state.clone());
                Column(
                    modifier = content_modifier.clone(),
                    content = move || {
                        if let (Some(state), Some(handle)) = (handle_state, handle) {
                            let dragged = state.clone();
                            Box(
                                modifier =
                                    drag_to_resize(Modifier.fill_max_width().wrap_content_height(), dragged, true),
                                content_alignment = Alignment::Center,
                                content = move || handle(state),
                            );
                        }
                        content(&AnimatedPaneScope::create(visibility));
                    },
                );
            });
        },
    );

    let scrim = remember_ref::<PaneScrim>(None);
    if let PaneAdaptedValue::Levitated { scrim: levitated, .. } = &pane_value {
        scrim.set_value(levitated.clone());
    }
    if let Some(scrim) = scrim.value() {
        // Display a scrim when the pane gets levitated
        transition.AnimatedVisibility(
            visible = move |value: &ThreePaneScaffoldValue| *value.get_ref(pane_role) != PaneAdaptedValue::Hidden,
            enter = args.enter_transition.clone(),
            exit = args.exit_transition.clone(),
            content = move |_: &AnimatedVisibilityScope| scrim(),
        );
    }
}

/// The pane's shared shape as a shape (what `Modifier.clip` takes by value), equal as the shape is.
#[derive(Debug)]
struct PaneShape(Arc<dyn Shape>);

impl PartialEq for PaneShape {
    fn eq(&self, other: &Self) -> bool {
        *self.0 == *other.0
    }
}

impl Shape for PaneShape {
    fn create_outline(
        &self,
        size: kompoz_graphics::Size,
        layout_direction: kompoz_graphics::LayoutDirection,
        density: &kompoz_graphics::Density,
    ) -> kompoz_graphics::Outline {
        self.0.create_outline(size, layout_direction, density)
    }
}

/// A levitated pane's properties (Compose's private `Modifier.levitatedProperties`, new in 1.4): its shadow of the
/// pane's shape and, when it is resizable but has no handle, the whole pane dragged and clicked to resize, without
/// an indication. Not levitated: `modifier` as it is.
fn levitated_properties(
    modifier: Modifier,
    pane_value: &PaneAdaptedValue,
    shape: &Arc<dyn Shape>,
    has_drag_handle: bool,
) -> Modifier {
    if !pane_value.is_levitated() {
        return modifier;
    }
    let modifier =
        kompoz_runtime::named_args!(modifier.shadow(AnimatedPaneDefaults::ShadowElevation, shape = shape.clone()));
    match pane_value.levitated_drag_to_resize_state() {
        Some(state) if !has_drag_handle => drag_to_resize(modifier, state.clone(), false),
        _ => modifier,
    }
}

/// The scope of an animated pane's content (Compose's sealed interface `AnimatedPaneScope`): an
/// [`AnimatedVisibilityScope`] (reached through `Deref`).
#[derive(Clone)]
pub struct AnimatedPaneScope(AnimatedVisibilityScope);

impl AnimatedPaneScope {
    /// The scope of `animated_visibility_scope` (Compose's `AnimatedPaneScope.create`).
    pub fn create(animated_visibility_scope: AnimatedVisibilityScope) -> AnimatedPaneScope {
        AnimatedPaneScope(animated_visibility_scope)
    }
}

impl Deref for AnimatedPaneScope {
    type Target = AnimatedVisibilityScope;

    fn deref(&self) -> &AnimatedVisibilityScope {
        &self.0
    }
}

/// Compose's internal `AnimatedPaneDefaults`.
struct AnimatedPaneDefaults;

impl AnimatedPaneDefaults {
    const ShadowElevation: Dp = Dp(15.0);
}

/// The pane a focus group taking the focus (and accessibility, titled by its role) only while `focusable`
/// (Compose's private `focusableInWholeTree`).
fn focusable_in_whole_tree(modifier: Modifier, focusable: bool, role: ThreePaneScaffoldRole) -> Modifier {
    // Workaround(b/342653995): Make the whole pane a focus group but cancel any focusing attempts so the whole
    // subtree won't be focusable.
    let modifier = modifier.focus_group().focus_properties(move |p: &mut FocusProperties| {
        if !focusable {
            p.can_focus = false;
            p.on_enter = Some(Rc::new(|scope| scope.cancel_focus_change()));
        }
    });
    if focusable {
        delegable_semantics(
            modifier,
            false,
            Rc::new(move |r| {
                r.set_is_traversal_group(true);
                if let Some(title) = pane_title(role) {
                    let text = get_string_of_node(r.node(), title);
                    r.set_pane_title(text);
                }
            }),
        )
    } else {
        // Workaround(b/343950986): clear all semantics under the tree so no children can get the a11y focus.
        modifier.clear_and_set_semantics(|_| {})
    }
}

/// The default title of a pane of `role` (Compose's private `PaneScaffoldRole.paneTitle`).
fn pane_title(role: ThreePaneScaffoldRole) -> Option<Strings> {
    Some(match role {
        ThreePaneScaffoldRole::Primary => Strings::defaultPaneTitlePrimary,
        ThreePaneScaffoldRole::Secondary => Strings::defaultPaneTitleSecondary,
        ThreePaneScaffoldRole::Tertiary => Strings::defaultPaneTitleTertiary,
    })
}
