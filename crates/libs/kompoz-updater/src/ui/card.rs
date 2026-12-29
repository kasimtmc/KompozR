//! `AppUpdateCard`: the ready-made Settings card, laid out as Konrul's —
//!
//! ```text
//! ┌──────────────────────────────────────────────────────────────┐
//! │ Raf 0.1.0                                                    │
//! │ Raf is up to date · Raf 0.2.0 is out · Downloading · 12 MB / 40 MB │
//! │ [▓▓▓▓▓▓▓░░░░░░] (downloading, verifying)                     │
//! │ Release notes (expands: the Markdown as text)                │
//! │ [Check]   [Update | Open the release page | Cancel | Restart] │
//! │ Check for updates automatically                     (switch) │
//! └──────────────────────────────────────────────────────────────┘
//! ```

use super::state::{AppUpdateCardState, remember_app_update_state};
use super::texts::{plain, status, text};
use crate::state::AppUpdateState;
use kompoz_foundation::prelude::*;
use kompoz_graphics::Dp;
use kompoz_material3::{
    Button, CardColors, CardDefaults, FilledTonalButton, IndeterminateLinearProgressIndicator, LinearProgressIndicator,
    MaterialTheme, OutlinedCard, Switch, Text, TextButton,
};
use kompoz_runtime::{kompozable, mutable_state_of, remember_keyed};
use kompoz_ui::semantics::{LiveRegionMode, Role, SemanticsConfiguration};
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Modifier};

/// The card's main button: what the state asks the user for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Update,
    OpenPage,
    Cancel,
    Restart,
}

impl Action {
    /// The button `state` shows, if any (`can_install`: whether this copy installs itself).
    fn of(state: &AppUpdateState, can_install: bool) -> Option<Action> {
        match state {
            AppUpdateState::Available(_) | AppUpdateState::Downloaded(_) if can_install => Some(Action::Update),
            AppUpdateState::Available(_) | AppUpdateState::Failed { .. } => Some(Action::OpenPage),
            AppUpdateState::Downloading { .. } | AppUpdateState::Verifying(_) => Some(Action::Cancel),
            AppUpdateState::RestartRequired { .. } => Some(Action::Restart),
            _ => None,
        }
    }
}

/// The app's updates as a Settings card: its name and version, where the update is ("Raf is up to date", "Raf 0.2.0
/// is out", the download's progress, a failure), the release's notes (`show_release_notes`, folded), "Check", the
/// button the state asks for — "Update" (the release page where this copy doesn't install itself), "Cancel" while
/// it downloads, "Restart" once the new version is in place, "Open the release page" after a failure — and the
/// automatic checks' switch. Its texts are the library's, in the UI's language (English and Turkish; English
/// otherwise). It shows nothing where the platform has no updater (the web).
///
/// Kotlin: `AppUpdateCard(modifier: Modifier = Modifier, state: AppUpdateCardState = rememberAppUpdateState(), showReleaseNotes: Boolean = true, colors: CardColors = CardDefaults.outlinedCardColors())`
#[kompozable]
pub fn AppUpdateCard(
    #[default(Modifier)] modifier: Modifier,
    #[default(remember_app_update_state())] state: AppUpdateCardState,
    #[default(true)] show_release_notes: bool,
    #[default(CardDefaults.outlined_card_colors())] colors: CardColors,
) {
    if !state.manager().is_supported() {
        return;
    }
    OutlinedCard(
        modifier = modifier,
        colors = colors,
        content = move || {
            let state = state.clone();
            Column(
                modifier = Modifier.fill_max_width().padding(Dp(16.0)),
                vertical_arrangement = Arrangement::spaced_by(Dp(8.0)),
                content = move || CardContent(state.clone(), show_release_notes),
            );
        },
    );
}

#[kompozable]
fn CardContent(card: AppUpdateCardState, show_release_notes: bool) {
    let app = card.app_name();
    let current = card.state();
    let typography = MaterialTheme::typography();
    let scheme = MaterialTheme::color_scheme();
    Text(
        super::texts::formatted(text::title(), vec![app.clone(), card.current_version()]),
        style = typography.title_medium.clone(),
    );
    if let Some(line) = status(current.clone(), app) {
        let failed = matches!(current, AppUpdateState::Failed { .. });
        Text(
            line,
            // (read out as it changes)
            modifier = Modifier.semantics(|c: &mut SemanticsConfiguration| c.set_live_region(LiveRegionMode::Polite)),
            color = if failed { scheme.error } else { scheme.on_surface_variant },
            style = typography.body_medium.clone(),
        );
    }
    match current {
        AppUpdateState::Downloading { .. } => {
            let progress = card.clone();
            LinearProgressIndicator(move || progress.fraction().unwrap_or(0.0), modifier = Modifier.fill_max_width());
        }
        AppUpdateState::Verifying(_) => IndeterminateLinearProgressIndicator(modifier = Modifier.fill_max_width()),
        _ => {}
    }
    let notes = current.info().map(|i| i.release_notes.trim().to_string()).filter(|n| !n.is_empty());
    if show_release_notes && let Some(notes) = notes {
        ReleaseNotes(notes);
    }
    let action = Action::of(&current, card.can_install());
    let busy = card.busy();
    let check = card.clone();
    let act = card.clone();
    Row(
        modifier = Modifier.fill_max_width(),
        horizontal_arrangement = Arrangement::spaced_by(Dp(8.0)),
        vertical_alignment = Alignment::CenterVertically,
        content = move || {
            let check = check.clone();
            FilledTonalButton(move || check.check(), enabled = !busy, content = || Text(plain(text::check())));
            if let Some(action) = action {
                let act = act.clone();
                Button(
                    move || match action {
                        Action::Update => act.update(),
                        Action::OpenPage => act.open_release_page(),
                        Action::Cancel => act.cancel(),
                        Action::Restart => act.restart(),
                    },
                    content = move || {
                        Text(plain(match action {
                            Action::Update => text::update(),
                            Action::OpenPage => text::open_page(),
                            Action::Cancel => text::cancel(),
                            Action::Restart => text::restart(),
                        }))
                    },
                );
            }
        },
    );
    let auto_check = card.auto_check();
    let toggle = card.clone();
    Row(
        // (the row is the switch: one control, its label its text, as Material's list item with a switch)
        modifier = Modifier
            .fill_max_width()
            .toggleable(auto_check, role = Some(Role::Switch), on_value_change = move |on| toggle.set_auto_check(on))
            .padding_hv_with(Dp(0.0), Dp(4.0)),
        vertical_alignment = Alignment::CenterVertically,
        content = move || {
            Text(plain(text::auto_check()), modifier = Modifier.weight(1.0), style = typography.body_large.clone());
            Switch(auto_check, None);
        },
    );
}

/// The release's notes, folded under their heading (the Markdown shown as text).
#[kompozable]
fn ReleaseNotes(notes: String) {
    let expanded = remember_keyed(notes.clone(), || mutable_state_of(false));
    let open = expanded.get();
    let strings = LocalStrings.current();
    let said = if open { strings.expanded.clone() } else { strings.collapsed.clone() };
    let toggle = expanded.clone();
    TextButton(
        move || toggle.set(!toggle.get()),
        modifier = Modifier.semantics(move |c: &mut SemanticsConfiguration| c.set_state_description(said.clone())),
        content = || Text(plain(text::notes())),
    );
    if open {
        Text(notes, style = MaterialTheme::typography().body_small.clone());
    }
}
