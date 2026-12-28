//! (stage 20) Other apps' text actions in a text's context menu (Compose's Android `addProcessedTextContextMenuItems`
//! and ProcessTextApi23Impl): the actions the platform offers on a selection
//! ([`PlatformContextMenu::process_text_actions`]: Android's `ACTION_PROCESS_TEXT` activities — Translate, a
//! dictionary's, …), each an item after the text's own, between separators, keyed
//! [`TextContextMenuKey::ProcessText`] to filter them by; while smart selection is on
//! ([`KompozFoundationFlags::is_smart_selection_enabled`], Compose's flag), something is selected, and the text isn't
//! a password's (as Android's text views offer them). Chosen, the action runs on the selected text and the menu
//! closes; an editable text's action may give back a text, which takes the selection's place (as Android's text
//! views take it: Compose's drops it).

use super::modifier::add_platform_text_context_menu_components;
use super::{TextContextMenuKey, TextContextMenuSession};
use crate::flags::KompozFoundationFlags;
use kompoz_runtime::named_args;
use kompoz_ui::Modifier;
use std::rc::Rc;

/// The selection the actions run on: its text, whether it can be replaced, and what replaces it.
pub(crate) struct ProcessTextTarget {
    pub selected_text: String,
    pub editable: bool,
    /// Puts the text an action gave back in place of the selection (an editable text's).
    pub replace: Rc<dyn Fn(String)>,
}

/// Adds the platform's text actions on what `target` gives (none: nothing to run them on) to the menus inside.
pub(crate) fn add_process_text_components(
    modifier: Modifier,
    target: impl Fn() -> Option<ProcessTextTarget> + 'static,
) -> Modifier {
    let target: Rc<dyn Fn() -> Option<ProcessTextTarget>> =
        Rc::new(move || target().filter(|t| !t.selected_text.is_empty()));
    add_platform_text_context_menu_components(modifier, move |scope, menu| {
        if !KompozFoundationFlags::is_smart_selection_enabled() || target().is_none() {
            return;
        }
        let actions = menu.process_text_actions();
        if actions.is_empty() {
            return;
        }
        scope.separator();
        for (index, action) in actions.into_iter().enumerate() {
            let (target, label, menu) = (target.clone(), action.label.clone(), menu.clone());
            // (on the selection as it is when chosen)
            let on_click = move |session: &dyn TextContextMenuSession| {
                if let Some(target) = target() {
                    let replace = target.replace.clone();
                    menu.process_text(&action, &target.selected_text, target.editable, move |text| replace(text));
                }
                session.close();
            };
            named_args!(scope.item(
                key = TextContextMenuKey::ProcessText(index as u32),
                label = label,
                on_click = on_click,
            ));
        }
        scope.separator();
    })
}
