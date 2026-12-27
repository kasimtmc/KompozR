//! Which interactions of a source are active, for a modifier node (Compose's internal InteractionTracker.kt): the
//! node collects its source in its own coroutine and is told as focus, press, hover or drag starts or ends —
//! what the text fields' container and indicator line nodes follow the focus with, without a composition.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/internal/InteractionTracker.kt` (Copyright 2026 The
//! Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use kompoz_coroutines::Job;
use kompoz_foundation::interaction::InteractionId;
use kompoz_foundation::prelude::*;
use kompoz_ui::NodeCx;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// The interactions a node tracks of its source (Compose's abstract class `InteractionTracker`; its abstract
/// `onChanged` the callback given to [`new`](InteractionTracker::new)).
pub(crate) struct InteractionTracker {
    kinds: i32,
    on_changed: Box<dyn Fn()>,
    interaction_source: RefCell<Option<InteractionSource>>,
    job: RefCell<Option<Job>>,
    /// The active interactions that started, by their identity and kind.
    active_interactions: RefCell<Vec<(InteractionId, i32)>>,
    active_kinds: Cell<i32>,
}

impl InteractionTracker {
    pub(crate) const Focus: i32 = 1;
    pub(crate) const Press: i32 = 1 << 1;
    pub(crate) const Hover: i32 = 1 << 2;
    pub(crate) const Drag: i32 = 1 << 3;

    /// A tracker of the interactions of `kinds` (a mask of [`Focus`](Self::Focus), [`Press`](Self::Press)…),
    /// `on_changed` called as one of [`is_focused`](Self::is_focused), [`is_pressed`](Self::is_pressed),
    /// [`is_hovered`](Self::is_hovered) or [`is_dragged`](Self::is_dragged) changes.
    pub(crate) fn new(kinds: i32, on_changed: impl Fn() + 'static) -> Rc<InteractionTracker> {
        Rc::new(InteractionTracker {
            kinds,
            on_changed: Box::new(on_changed),
            interaction_source: RefCell::new(None),
            job: RefCell::new(None),
            active_interactions: RefCell::new(Vec::new()),
            active_kinds: Cell::new(0),
        })
    }

    pub(crate) fn is_focused(&self) -> bool {
        (self.active_kinds.get() & Self::Focus) != 0
    }

    pub(crate) fn is_pressed(&self) -> bool {
        (self.active_kinds.get() & Self::Press) != 0
    }

    pub(crate) fn is_hovered(&self) -> bool {
        (self.active_kinds.get() & Self::Hover) != 0
    }

    pub(crate) fn is_dragged(&self) -> bool {
        (self.active_kinds.get() & Self::Drag) != 0
    }

    /// Starts tracking `interaction_source`, unless it's already being tracked (Compose's `track`): collected in
    /// the coroutines of the node of `cx` while it is attached (not at all before).
    pub(crate) fn track(self: &Rc<Self>, interaction_source: &InteractionSource, cx: Option<&NodeCx>) {
        let tracking = self.interaction_source.borrow().as_ref() == Some(interaction_source);
        if tracking && self.job.borrow().as_ref().is_some_and(Job::is_active) {
            return;
        }
        *self.interaction_source.borrow_mut() = Some(interaction_source.clone());
        if let Some(job) = self.job.borrow_mut().take() {
            job.cancel();
        }
        if let Some(cx) = cx.filter(|cx| cx.is_attached()) {
            // (weak: the job the tracker keeps mustn't keep the tracker)
            let tracker: Weak<InteractionTracker> = Rc::downgrade(self);
            let interactions = interaction_source.interactions();
            let job = cx.coroutine_scope().launch(async move {
                interactions
                    .collect(move |interaction: Arc<dyn Interaction>| {
                        if let Some(tracker) = tracker.upgrade() {
                            tracker.on_interaction(&*interaction);
                        }
                    })
                    .await;
            });
            *self.job.borrow_mut() = Some(job);
        }
        // Interactions don't replay, so nothing is active until new ones are collected.
        self.active_interactions.borrow_mut().clear();
        if self.active_kinds.get() != 0 {
            self.active_kinds.set(0);
            (self.on_changed)();
        }
    }

    fn on_interaction(&self, interaction: &dyn Interaction) {
        let ended = if let Some(it) = interaction.downcast_ref::<FocusInteraction::Unfocus>() {
            Some(it.focus.id())
        } else if let Some(it) = interaction.downcast_ref::<PressInteraction::Release>() {
            Some(it.press.id())
        } else if let Some(it) = interaction.downcast_ref::<PressInteraction::Cancel>() {
            Some(it.press.id())
        } else if let Some(it) = interaction.downcast_ref::<HoverInteraction::Exit>() {
            Some(it.enter.id())
        } else if let Some(it) = interaction.downcast_ref::<DragInteraction::Stop>() {
            Some(it.start.id())
        } else {
            interaction.downcast_ref::<DragInteraction::Cancel>().map(|it| it.start.id())
        };
        match ended {
            // (Kotlin's `remove`: the first one equal)
            Some(id) => {
                let mut active = self.active_interactions.borrow_mut();
                if let Some(index) = active.iter().position(|(it, _)| *it == id) {
                    active.remove(index);
                }
            }
            None => {
                let Some((id, kind)) = kind_of(interaction) else { return };
                if (kind & self.kinds) == 0 {
                    return;
                }
                self.active_interactions.borrow_mut().push((id, kind));
            }
        }
        let new_kinds = self.active_interactions.borrow().iter().fold(0, |kinds, (_, kind)| kinds | kind);
        if new_kinds != self.active_kinds.get() {
            self.active_kinds.set(new_kinds);
            (self.on_changed)();
        }
    }
}

/// The identity and kind of an interaction that starts one (Compose's private `kindOf`; none for the others).
fn kind_of(interaction: &dyn Interaction) -> Option<(InteractionId, i32)> {
    if let Some(it) = interaction.downcast_ref::<FocusInteraction::Focus>() {
        Some((it.id(), InteractionTracker::Focus))
    } else if let Some(it) = interaction.downcast_ref::<PressInteraction::Press>() {
        Some((it.id(), InteractionTracker::Press))
    } else if let Some(it) = interaction.downcast_ref::<HoverInteraction::Enter>() {
        Some((it.id(), InteractionTracker::Hover))
    } else {
        interaction.downcast_ref::<DragInteraction::Start>().map(|it| (it.id(), InteractionTracker::Drag))
    }
}
