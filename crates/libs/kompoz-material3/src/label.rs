//! Labels, as Compose's Label.kt: a label shown above a component (a slider's value) while it is pressed, dragged
//! or hovered — its interactions, not the label's own input —, or all the time when persistent; placed as a plain
//! tooltip is.
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/material3/Label.kt` (Copyright 2023
//! The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see
//! NOTICE).

use crate::internal::basic_tooltip::{BasicTooltipBox, remember_basic_tooltip_state};
use crate::tooltip::{TooltipAnchorPosition, TooltipDefaults, TooltipScope, TooltipScopeImpl, TooltipState};
use kompoz_animation::{MutableTransitionState, MutatePriority, MutatorMutex};
use kompoz_coroutines::{LaunchedEffect, coroutine_scope};
use kompoz_foundation::gestures::LocalFuture;
use kompoz_foundation::interaction::{
    DragInteraction, HoverInteraction, Interaction, MutableInteractionSource, PressInteraction,
};
use kompoz_foundation::layout::Box;
use kompoz_runtime::{kompozable, remember};
use kompoz_ui::Modifier;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// A label of `content` (Compose's `Label`): `label` (in a [`TooltipScope`]) shown above it — below where there is
/// no room — while `interaction_source` (one of its own where none) says it is pressed, dragged or hovered; all
/// the time when `is_persistent`. The label takes no input of its own and doesn't take the focus.
#[kompozable]
pub fn Label(
    label: impl Fn(&dyn TooltipScope) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(false)] is_persistent: bool,
    content: impl Fn() + 'static,
) {
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));
    // Has the same positioning logic as PlainTooltips
    let position_provider = TooltipDefaults.remember_tooltip_position_provider(TooltipAnchorPosition::Above);
    let state: Rc<dyn TooltipState> = if is_persistent {
        remember(|| Rc::new(LabelStateImpl::new(true, true)) as Rc<dyn TooltipState>)
    } else {
        remember_basic_tooltip_state(mutator_mutex = MutatorMutex())
    };

    let anchor_bounds = remember(crate::tooltip::new_anchor_bounds);
    let (bounds, provider) = (anchor_bounds.clone(), position_provider.clone());
    let scope = remember(move || Rc::new(TooltipScopeImpl::new(move || bounds.get(), provider)));

    let content = Rc::new(content);
    let wrapped_content = move || {
        let (anchor_bounds, content) = (anchor_bounds.clone(), content.clone());
        Box(
            modifier = Modifier.on_globally_positioned(move |it| anchor_bounds.set(Some(it.clone()))),
            content = move || content(),
        );
    };

    let label = Rc::new(label);
    BasicTooltipBox(
        position_provider = position_provider,
        tooltip = move || label(&*scope),
        state = state.clone(),
        modifier = modifier,
        focusable = false,
        enable_user_input = false,
        content = wrapped_content,
    );
    HandleInteractions(!is_persistent, state, interaction_source);
}

/// One of the interactions that show the label, until the one that ends it (Kotlin's `activeInteractions` items).
#[derive(Clone, Copy, PartialEq)]
enum ActiveInteraction {
    Press(PressInteraction::Press),
    Drag(DragInteraction::Start),
    Hover(HoverInteraction::Enter),
}

impl ActiveInteraction {
    /// What `interaction` does to the active ones: `Ok` one starting, `Err` one ending, `None` neither.
    fn of(interaction: &dyn Interaction) -> Option<Result<ActiveInteraction, ActiveInteraction>> {
        use ActiveInteraction::*;
        if let Some(i) = interaction.downcast_ref::<PressInteraction::Press>() {
            Some(Ok(Press(*i)))
        } else if let Some(i) = interaction.downcast_ref::<DragInteraction::Start>() {
            Some(Ok(Drag(*i)))
        } else if let Some(i) = interaction.downcast_ref::<HoverInteraction::Enter>() {
            Some(Ok(Hover(*i)))
        } else if let Some(i) = interaction.downcast_ref::<PressInteraction::Release>() {
            Some(Err(Press(i.press)))
        } else if let Some(i) = interaction.downcast_ref::<PressInteraction::Cancel>() {
            Some(Err(Press(i.press)))
        } else if let Some(i) = interaction.downcast_ref::<DragInteraction::Stop>() {
            Some(Err(Drag(i.start)))
        } else if let Some(i) = interaction.downcast_ref::<DragInteraction::Cancel>() {
            Some(Err(Drag(i.start)))
        } else {
            interaction.downcast_ref::<HoverInteraction::Exit>().map(|i| Err(Hover(i.enter)))
        }
    }
}

/// Shows the label while `interaction_source` says the component is pressed, dragged or hovered, and dismisses it
/// once none of those is on (Compose's private `HandleInteractions`, 1.6): each start kept until its own end (a
/// release, cancel, stop or exit), the label shown — in a coroutine of its own, so the collection goes on — or
/// dismissed only as that changes. (alpha17 took each interaction over the one before: a hover's exit dismissed
/// the label of a press still held.)
#[kompozable]
fn HandleInteractions(enabled: bool, state: Rc<dyn TooltipState>, interaction_source: MutableInteractionSource) {
    if enabled {
        let interactions = interaction_source.interactions();
        LaunchedEffect(
            interaction_source,
            coroutine_scope(move |scope| async move {
                // (cells: the collector is a closure called for each interaction)
                let active_interactions: RefCell<Vec<ActiveInteraction>> = RefCell::new(Vec::new());
                let was_visible = Cell::new(false);
                interactions
                    .collect(move |interaction: Arc<dyn Interaction>| {
                        let mut active_interactions = active_interactions.borrow_mut();
                        match ActiveInteraction::of(&*interaction) {
                            Some(Ok(started)) => active_interactions.push(started),
                            Some(Err(ended)) => {
                                // (Kotlin's `remove`: the first equal one, if any)
                                if let Some(i) = active_interactions.iter().position(|a| *a == ended) {
                                    active_interactions.remove(i);
                                }
                            }
                            None => {}
                        }
                        let is_visible = !active_interactions.is_empty();
                        if is_visible != was_visible.get() {
                            was_visible.set(is_visible);
                            if is_visible {
                                let state = state.clone();
                                scope.launch(async move { state.show(MutatePriority::UserInput).await });
                            } else {
                                state.dismiss();
                            }
                        }
                    })
                    .await;
            }),
        );
    }
}

/// A persistent label's state (Compose's private `LabelStateImpl`): always visible, and persistent; showing,
/// dismissing and disposing of it do nothing.
struct LabelStateImpl {
    is_visible: bool,
    is_persistent: bool,
    transition: MutableTransitionState<bool>,
}

impl LabelStateImpl {
    /// Compose's `LabelStateImpl(isVisible = true, isPersistent = true)`.
    fn new(is_visible: bool, is_persistent: bool) -> LabelStateImpl {
        LabelStateImpl { is_visible, is_persistent, transition: MutableTransitionState::new(false) }
    }
}

impl TooltipState for LabelStateImpl {
    fn transition(&self) -> MutableTransitionState<bool> {
        self.transition.clone()
    }

    fn is_visible(&self) -> bool {
        self.is_visible
    }

    fn is_persistent(&self) -> bool {
        self.is_persistent
    }

    fn show(&self, _mutate_priority: MutatePriority) -> LocalFuture<'static, ()> {
        std::boxed::Box::pin(async {})
    }

    fn dismiss(&self) {}

    fn on_dispose(&self) {}
}
