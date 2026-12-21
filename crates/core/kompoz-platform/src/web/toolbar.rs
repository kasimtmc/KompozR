//! (stage 20) The text toolbar on the web: what a touch selection shows over the selected text (Compose's
//! TextToolbar; Android's floating ActionMode, iOS's edit menu). A page can't open the browser's own menu over a
//! canvas, so the page draws one (web.js's, in the platform's look: Android's floating toolbar, Apple's edit menu)
//! with the items the app offers, its texts the framework's ([`Strings`]) in the page's language; an item tapped goes
//! back to the app as Android's do (KompozTextToolbar's bits): copy and cut inside the page's own copy or cut event
//! (the clipboard written as Ctrl+C writes it, a page served over plain http too), paste once the browser read the
//! clipboard (the Clipboard API, asked within the tap: its permission prompt or its paste button).
//!
//! The web's clipboard can't be read without asking, so whether it holds text isn't known when the toolbar shows:
//! a field taking the typing is offered Paste whatever the app knows of it (as the browser's own fields are), and
//! what the paste brings goes to the field as typed text where the app hadn't offered it itself.

use kompoz_ui::platform::TextToolbarActions;
use kompoz_ui::strings::Strings;
use std::rc::Rc;

/// The items as the page has them (KompozTextToolbar's `ITEM_*`).
pub const COPY: u32 = 1;
pub const PASTE: u32 = 2;
pub const CUT: u32 = 4;
pub const SELECT_ALL: u32 = 8;

/// The items shown for `actions`: those the app offers (not autofill: the web has no autofill service), and Paste in
/// a field taking the typing (`field`).
pub fn items(actions: &TextToolbarActions, field: bool) -> u32 {
    [
        (actions.on_copy_requested.is_some(), COPY),
        (actions.on_paste_requested.is_some() || field, PASTE),
        (actions.on_cut_requested.is_some(), CUT),
        (actions.on_select_all_requested.is_some(), SELECT_ALL),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .fold(0, |bits, (_, bit)| bits | bit)
}

/// The items' texts as the page takes them: copy, paste, cut, select all, between tabs.
pub fn labels(strings: &Strings) -> String {
    [&strings.copy, &strings.paste, &strings.cut, &strings.select_all].map(|s| s.replace(['\t', '\n'], " ")).join("\t")
}

/// The app's action for `item`, if it offers it.
pub fn action(actions: &TextToolbarActions, item: u32) -> Option<Rc<dyn Fn()>> {
    match item {
        COPY => actions.on_copy_requested.clone(),
        PASTE => actions.on_paste_requested.clone(),
        CUT => actions.on_cut_requested.clone(),
        SELECT_ALL => actions.on_select_all_requested.clone(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn some() -> Option<Rc<dyn Fn()>> {
        Some(Rc::new(|| {}))
    }

    #[test]
    fn the_items_are_the_apps_and_paste_in_a_field() {
        let selection = TextToolbarActions {
            on_copy_requested: some(),
            on_select_all_requested: some(),
            on_autofill_requested: some(),
            ..Default::default()
        };
        // (a selection outside a field: copy and select all; autofill never)
        assert_eq!(items(&selection, false), COPY | SELECT_ALL);
        // (a field's: paste offered though the app doesn't know the clipboard holds text)
        let field = TextToolbarActions { on_cut_requested: some(), ..selection.clone() };
        assert_eq!(items(&field, true), COPY | PASTE | CUT | SELECT_ALL);
        assert_eq!(items(&TextToolbarActions::default(), false), 0);
    }

    #[test]
    fn an_item_is_the_apps_action() {
        let copied = Rc::new(Cell::new(0));
        let c = copied.clone();
        let actions =
            TextToolbarActions { on_copy_requested: Some(Rc::new(move || c.set(c.get() + 1))), ..Default::default() };
        action(&actions, COPY).unwrap()();
        assert_eq!(copied.get(), 1);
        assert!(action(&actions, PASTE).is_none());
        assert!(action(&actions, 16).is_none());
    }

    #[test]
    fn the_texts_are_the_frameworks_in_the_language() {
        assert_eq!(labels(&Strings::for_language("tr-TR")), "Kopyala\tYapıştır\tKes\tTümünü seç");
        assert_eq!(labels(&Strings::for_language("en")), "Copy\tPaste\tCut\tSelect all");
    }
}
