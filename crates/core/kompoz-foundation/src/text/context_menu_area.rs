//! The desktop's text context menus (Compose for desktop's ContextMenu.desktop.kt): a selection container's and a
//! text field's own [`ContextMenuArea`](crate::context_menu::ContextMenuArea) — cut, copy, paste and select all,
//! labelled in the UI's language ([`LocalStrings`]), shown by [`LocalTextContextMenu`] (by default with the disabled
//! items greyed; [`TextContextMenu::HideDisabledMenuItems`] leaves them out). A right click opens it where it was
//! clicked (on macOS selecting the word there first, unless it is in the selection).
//!
//! With Compose 1.12's new text context menu on
//! ([`KompozFoundationFlags::is_new_context_menu_enabled`](crate::flags::KompozFoundationFlags::is_new_context_menu_enabled)),
//! the areas give way to its providers ([`crate::text::context_menu`]).

use super::input::internal::selection::TextFieldSelectionState;
use super::key_mapping::DesktopPlatform;
use super::selection::SelectionManager;
use super::selection::text_field_selection_manager::TextFieldSelectionManager;
use crate::context_menu::{
    ContextMenuItem, ContextMenuModifiers, ContextMenuState, ContextMenuStatus, context_menu_area_with_modifier,
};
use crate::flags::KompozFoundationFlags;
use crate::text::context_menu::modifier::{
    ComputeContentBounds, OnPreShowContextMenu, ToolbarCallback, add_text_context_menu_components_with_localization,
    show_text_context_menu_on_secondary_click, text_context_menu_toolbar_handler, translate_root_to_destination,
};
use crate::text::context_menu::process_text::{ProcessTextTarget, add_process_text_components};
use crate::text::context_menu::provider::provide_default_platform_text_context_menu_providers;
use crate::text::context_menu::{TextContextMenuKey, TextContextMenuSession};
use kompoz_graphics::{Offset, Rect};
use kompoz_runtime::{KompozitionLocal, kompozable, kompozable_block, named_args, remember, remember_keyed};
use kompoz_text::AnnotatedString;
use kompoz_ui::Modifier;
use kompoz_ui::layout::LayoutCoordinates;
use kompoz_ui::strings::LocalStrings;
use std::rc::Rc;

/// An action of a text context menu (Compose for desktop's `TextContextMenu.Action`): whether it can be done now,
/// and doing it.
#[derive(Clone)]
pub struct TextContextMenuAction {
    pub enabled: bool,
    pub execute: Rc<dyn Fn()>,
}

impl TextContextMenuAction {
    /// An action done by `execute`, offered enabled or not.
    ///
    /// Kotlin: `TextContextMenuAction(enabled: Boolean, execute: () -> Unit)`
    pub fn new(enabled: bool, execute: impl Fn() + 'static) -> TextContextMenuAction {
        TextContextMenuAction { enabled, execute: Rc::new(execute) }
    }
}

/// What a text context menu acts on (Compose for desktop's `TextContextMenu.TextManager`): the selected text, the
/// four actions (none: not offered — a selection container can't cut, say), and the macOS right click's word
/// selection.
pub trait TextManager: kompoz_runtime::kt::KtClassOf {
    /// The selected text (Compose's `selectedText`).
    fn selected_text(&self) -> AnnotatedString;
    /// Cutting the selected text to the clipboard (Compose's `cut`).
    fn cut(&self) -> Option<TextContextMenuAction>;
    /// Copying it (Compose's `copy`).
    fn copy(&self) -> Option<TextContextMenuAction>;
    /// Pasting the clipboard's text (Compose's `paste`).
    fn paste(&self) -> Option<TextContextMenuAction>;
    /// Selecting all (Compose's `selectAll`).
    fn select_all(&self) -> Option<TextContextMenuAction>;
    /// Selects the word at `offset` unless the selection already holds that position (Compose's
    /// `selectWordAtPositionIfNotAlreadySelected`).
    fn select_word_at_position_if_not_already_selected(&self, offset: Offset);
}

/// How texts' context menus show (Compose for desktop's `interface TextContextMenu`): an area over the content,
/// opening the menu of `text_manager`'s actions (usually through [`TextContextMenuArea`]).
pub trait TextContextMenu: kompoz_runtime::kt::KtClassOf {
    /// The area (Compose's composable `Area`).
    fn area(&self, text_manager: Rc<dyn TextManager>, state: ContextMenuState, content: Rc<dyn Fn()>);
}

impl dyn TextContextMenu {
    /// The default (Compose's `TextContextMenu.Default`): the disabled items shown, greyed.
    pub const Default: BasicTextContextMenu = BasicTextContextMenu { show_disabled_items: true };
    /// One leaving out the items that can't be chosen (Compose's `TextContextMenu.HideDisabledMenuItems`).
    pub const HideDisabledMenuItems: BasicTextContextMenu = BasicTextContextMenu { show_disabled_items: false };
}

/// The text context menu of texts (Compose for desktop's `LocalTextContextMenu`): the default one unless provided.
pub static LocalTextContextMenu: KompozitionLocal<Rc<dyn TextContextMenu>> =
    KompozitionLocal::new_static(|| Rc::new(<dyn TextContextMenu>::Default));

/// Compose for desktop's BasicTextContextMenu: cut, copy, paste and select all (those the text manager offers),
/// the disabled ones shown unless `show_disabled_items` is false.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BasicTextContextMenu {
    pub show_disabled_items: bool,
}

impl TextContextMenu for BasicTextContextMenu {
    #[track_caller]
    fn area(&self, text_manager: Rc<dyn TextManager>, state: ContextMenuState, content: Rc<dyn Fn()>) {
        let show_disabled_items = self.show_disabled_items;
        kompozable_block!({
            let strings = LocalStrings.current();
            let manager = text_manager.clone();
            let items = move || {
                [
                    (strings.cut.clone(), manager.cut()),
                    (strings.copy.clone(), manager.copy()),
                    (strings.paste.clone(), manager.paste()),
                    (strings.select_all.clone(), manager.select_all()),
                ]
                .into_iter()
                .filter_map(|(label, action)| {
                    let action = action?;
                    if !show_disabled_items && !action.enabled {
                        return None;
                    }
                    let execute = action.execute.clone();
                    Some(ContextMenuItem::with_enabled(label, action.enabled, move || execute()))
                })
                .collect::<Vec<_>>()
            };
            TextContextMenuArea(text_manager, items, state, content);
        })
    }
}

/// The context menu area of a text (Compose for desktop's `TextContextMenuArea`): `items` with those around, opened
/// by a right click (on macOS the word clicked selected first).
#[kompozable]
pub fn TextContextMenuArea(
    text_manager: Rc<dyn TextManager>,
    items: impl Fn() -> Vec<ContextMenuItem> + 'static,
    state: ContextMenuState,
    content: Rc<dyn Fn()>,
) {
    let (manager, open) = (text_manager.clone(), state.clone());
    let key = (Rc::as_ptr(&text_manager) as *const () as usize, state.clone());
    let detector = Modifier.context_menu_open_detector_with(key, true, move |pointer_position| {
        if DesktopPlatform::current() == DesktopPlatform::MacOS {
            manager.select_word_at_position_if_not_already_selected(pointer_position);
        }
        open.set_status(ContextMenuStatus::Open(Rect::from_center(pointer_position, 0.0)));
    });
    context_menu_area_with_modifier(Rc::new(items), state, detector, content);
}

/// `menu`'s area (its trait method, called outside the composable call rewriting).
#[track_caller]
fn show_area(
    menu: &dyn TextContextMenu,
    text_manager: Rc<dyn TextManager>,
    state: ContextMenuState,
    content: Rc<dyn Fn()>,
) {
    menu.area(text_manager, state, content);
}

// ---- The text managers ----

/// A value-based field's (Compose desktop's `TextFieldSelectionManager.textManager`): each action asks the field
/// for the focus back once done.
struct LegacyFieldTextManager(Rc<TextFieldSelectionManager>);

impl TextManager for LegacyFieldTextManager {
    fn selected_text(&self) -> AnnotatedString {
        let value = self.0.value();
        let selection = value.selection();
        AnnotatedString::new(value.text()[selection.min()..selection.max()].to_string())
    }
    fn cut(&self) -> Option<TextContextMenuAction> {
        let m = self.0.clone();
        Some(TextContextMenuAction::new(self.0.is_cut_allowed(), move || {
            m.cut();
            m.request_focus();
        }))
    }
    fn copy(&self) -> Option<TextContextMenuAction> {
        let m = self.0.clone();
        Some(TextContextMenuAction::new(self.0.is_copy_allowed(), move || {
            m.copy(false);
            m.request_focus();
        }))
    }
    fn paste(&self) -> Option<TextContextMenuAction> {
        // (Compose desktop's `editable && clipboard?.nativeClipboardHasText()`)
        self.0.update_clipboard_entry();
        let m = self.0.clone();
        Some(TextContextMenuAction::new(self.0.can_show_paste_menu_item(), move || {
            m.paste();
            m.request_focus();
        }))
    }
    fn select_all(&self) -> Option<TextContextMenuAction> {
        let m = self.0.clone();
        Some(TextContextMenuAction::new(self.0.can_show_select_all_menu_item(), move || {
            m.select_all();
            m.request_focus();
        }))
    }
    fn select_word_at_position_if_not_already_selected(&self, offset: Offset) {
        self.0.select_word_at_position_if_not_already_selected(offset);
    }
}

/// A state-based text field's (Compose desktop's `TextFieldSelectionState.textManager`): its clipboard calls are
/// KompozR's synchronous ones (Compose launches them undispatched).
struct FieldTextManager(Rc<TextFieldSelectionState>);

impl TextManager for FieldTextManager {
    fn selected_text(&self) -> AnnotatedString {
        AnnotatedString::new(self.0.text_field_state().visual_text().get_selected_text().to_string())
    }
    fn cut(&self) -> Option<TextContextMenuAction> {
        let s = self.0.clone();
        Some(TextContextMenuAction::new(self.0.can_show_cut_menu_item(), move || s.cut()))
    }
    fn copy(&self) -> Option<TextContextMenuAction> {
        let s = self.0.clone();
        Some(TextContextMenuAction::new(self.0.can_show_copy_menu_item(), move || s.copy(true)))
    }
    fn paste(&self) -> Option<TextContextMenuAction> {
        self.0.update_clipboard_entry();
        let s = self.0.clone();
        Some(TextContextMenuAction::new(self.0.can_show_paste_menu_item(), move || s.paste(false)))
    }
    fn select_all(&self) -> Option<TextContextMenuAction> {
        let s = self.0.clone();
        Some(TextContextMenuAction::new(self.0.can_show_select_all_menu_item(), move || s.select_all()))
    }
    fn select_word_at_position_if_not_already_selected(&self, offset: Offset) {
        self.0.select_word_at_position_if_not_already_selected(offset);
    }
}

/// A selection container's (Compose desktop's `SelectionManager.textManager`): copy only.
struct SelectionTextManager(Rc<SelectionManager>);

impl TextManager for SelectionTextManager {
    fn selected_text(&self) -> AnnotatedString {
        self.0.get_selected_text().unwrap_or_else(|| AnnotatedString::new(String::new()))
    }
    fn cut(&self) -> Option<TextContextMenuAction> {
        None
    }
    fn copy(&self) -> Option<TextContextMenuAction> {
        let m = self.0.clone();
        Some(TextContextMenuAction::new(self.0.is_non_empty_selection(), move || m.copy()))
    }
    fn paste(&self) -> Option<TextContextMenuAction> {
        None
    }
    fn select_all(&self) -> Option<TextContextMenuAction> {
        None
    }
    fn select_word_at_position_if_not_already_selected(&self, offset: Offset) {
        self.0.select_word_at_position_if_not_already_selected(offset);
    }
}

/// A value-based field's context menu area (Compose desktop's `ContextMenuArea(manager: TextFieldSelectionManager)`).
#[track_caller]
pub(crate) fn legacy_text_field_context_menu_area(manager: &Rc<TextFieldSelectionManager>, content: Rc<dyn Fn()>) {
    let manager = manager.clone();
    kompozable_block!({
        if KompozFoundationFlags::is_new_context_menu_enabled() {
            provide_default_platform_text_context_menu_providers(manager.context_menu_area_modifier(), content);
        } else {
            let state = remember(ContextMenuState::new);
            let key = Rc::as_ptr(&manager) as usize;
            let text_manager =
                remember_keyed(key, || Rc::new(LegacyFieldTextManager(manager.clone())) as Rc<dyn TextManager>);
            show_area(&*LocalTextContextMenu.current(), text_manager, state, content);
        }
    })
}

/// A state-based text field's context menu area (Compose desktop's `ContextMenuArea(selectionState, enabled)`):
/// none when not `enabled`.
#[track_caller]
pub(crate) fn text_field_context_menu_area(
    selection_state: &Rc<TextFieldSelectionState>,
    enabled: bool,
    content: Rc<dyn Fn()>,
) {
    let selection_state = selection_state.clone();
    kompozable_block!({
        if KompozFoundationFlags::is_new_context_menu_enabled() {
            let modifier = if enabled { basic_text_field_secondary_click(&selection_state) } else { Modifier };
            provide_default_platform_text_context_menu_providers(modifier, content);
        } else if !enabled {
            content();
        } else {
            let state = remember(ContextMenuState::new);
            let key = Rc::as_ptr(&selection_state) as usize;
            let text_manager =
                remember_keyed(key, || Rc::new(FieldTextManager(selection_state.clone())) as Rc<dyn TextManager>);
            show_area(&*LocalTextContextMenu.current(), text_manager, state, content);
        }
    })
}

/// A selection container's context menu area (Compose desktop's `ContextMenuArea(manager)`): the new text context
/// menu's providers when it is on.
#[track_caller]
pub(crate) fn selection_context_menu_area(manager: &Rc<SelectionManager>, content: Rc<dyn Fn()>) {
    let manager = manager.clone();
    kompozable_block!({
        if KompozFoundationFlags::is_new_context_menu_enabled() {
            provide_default_platform_text_context_menu_providers(manager.context_menu_area_modifier(), content);
        } else {
            let state = remember(ContextMenuState::new);
            let key = Rc::as_ptr(&manager) as usize;
            let text_manager =
                remember_keyed(key, || Rc::new(SelectionTextManager(manager.clone())) as Rc<dyn TextManager>);
            show_area(&*LocalTextContextMenu.current(), text_manager, state, content);
        }
    })
}

// ---- The new text context menu's items and toolbars of the text fields ----

/// The new text context menu's items of a field (Compose's desktop `addBasicTextFieldTextContextMenuComponents`):
/// cut, copy, paste and select all between separators, each closing the menu.
fn add_text_field_items(
    modifier: Modifier,
    can: impl Fn() -> [bool; 4] + 'static,
    run: impl Fn(TextContextMenuKey) + 'static,
) -> Modifier {
    let run = Rc::new(run);
    add_text_context_menu_components_with_localization(modifier, move |scope, strings| {
        let enabled = can();
        scope.separator();
        let items = [
            (TextContextMenuKey::Cut, &strings.cut),
            (TextContextMenuKey::Copy, &strings.copy),
            (TextContextMenuKey::Paste, &strings.paste),
            (TextContextMenuKey::SelectAll, &strings.select_all),
        ];
        for ((key, label), enabled) in items.into_iter().zip(enabled) {
            let (run, item_key) = (run.clone(), key.clone());
            named_args!(scope.item(
                key = key,
                label = label.clone(),
                enabled = enabled,
                on_click = move |session: &dyn TextContextMenuSession| {
                    run(item_key.clone());
                    session.close();
                },
            ));
        }
        scope.separator();
    })
}

/// A state-based field's items of the new text context menu (none while it is off).
pub(crate) fn add_basic_text_field_text_context_menu_components(
    modifier: Modifier,
    state: &Rc<TextFieldSelectionState>,
) -> Modifier {
    if !KompozFoundationFlags::is_new_context_menu_enabled() {
        return modifier;
    }
    let selected = Rc::downgrade(state);
    let modifier = add_process_text_components(modifier, move || {
        let s = selected.upgrade()?;
        // (a selection, not a password's: what copy takes)
        let selected_text = s.copy_with_result(false)?.text().to_string();
        let replacing = Rc::downgrade(&s);
        let replace = Rc::new(move |text: String| {
            if let Some(s) = replacing.upgrade() {
                s.on_paste_event(&AnnotatedString::new(text), false);
            }
        });
        Some(ProcessTextTarget { selected_text, editable: s.is_paste_allowed(), replace })
    });
    let (can, run) = (Rc::downgrade(state), Rc::downgrade(state));
    add_text_field_items(
        modifier,
        move || {
            can.upgrade().map_or([false; 4], |s| {
                [
                    s.can_show_cut_menu_item(),
                    s.can_show_copy_menu_item(),
                    s.can_show_paste_menu_item(),
                    s.can_show_select_all_menu_item(),
                ]
            })
        },
        move |key| {
            let Some(s) = run.upgrade() else { return };
            match key {
                TextContextMenuKey::Cut => s.cut(),
                TextContextMenuKey::Copy => s.copy(false),
                TextContextMenuKey::Paste => s.paste(false),
                _ => s.select_all(),
            }
        },
    )
}

/// A value-based field's items of the new text context menu (none while it is off; Compose's
/// TextFieldSelectionManager version).
pub(crate) fn add_legacy_text_field_text_context_menu_components(
    modifier: Modifier,
    manager: &Rc<TextFieldSelectionManager>,
) -> Modifier {
    if !KompozFoundationFlags::is_new_context_menu_enabled() {
        return modifier;
    }
    let selected = Rc::downgrade(manager);
    let modifier = add_process_text_components(modifier, move || {
        let m = selected.upgrade()?;
        // (a selection, not a password's: what copy takes)
        let selected_text = m.copy_with_result(false)?.text().to_string();
        let replacing = Rc::downgrade(&m);
        let replace = Rc::new(move |text: String| {
            if let Some(m) = replacing.upgrade() {
                m.paste_text(&AnnotatedString::new(text));
            }
        });
        Some(ProcessTextTarget { selected_text, editable: m.is_paste_allowed(), replace })
    });
    let (can, run) = (manager.clone(), manager.clone());
    add_text_field_items(
        modifier,
        move || {
            [
                can.is_cut_allowed(),
                can.is_copy_allowed(),
                can.can_show_paste_menu_item(),
                can.can_show_select_all_menu_item(),
            ]
        },
        move |key| match key {
            TextContextMenuKey::Cut => run.cut(),
            TextContextMenuKey::Copy => run.copy(false),
            TextContextMenuKey::Paste => run.paste(),
            _ => run.select_all(),
        },
    )
}

/// A state-based field's toolbar handler of the new text context menu (Compose's TextFieldCoreModifierNode's
/// delegated TextContextMenuToolbarHandlerNode): before it shows, the clipboard read and smart selection told; over
/// the visible content's bounds. None while the menu is off.
pub(crate) fn basic_text_field_toolbar_handler(modifier: Modifier, state: &Rc<TextFieldSelectionState>) -> Modifier {
    if !KompozFoundationFlags::is_new_context_menu_enabled() {
        return modifier;
    }
    let (shown, hidden, bounds) = (Rc::downgrade(state), Rc::downgrade(state), Rc::downgrade(state));
    let on_show: ToolbarCallback = Rc::new(move || {
        if let Some(s) = shown.upgrade() {
            s.update_clipboard_entry();
            if let Some(behaviors) = s.platform_selection_behaviors() {
                let visual = s.text_field_state().visual_text();
                behaviors.on_show_selection_toolbar(visual.text(), visual.selection());
            }
            s.set_text_toolbar_shown(true);
        }
        Box::pin(async {})
    });
    let on_hide: ToolbarCallback = Rc::new(move || {
        if let Some(s) = hidden.upgrade() {
            s.set_text_toolbar_shown(false);
        }
        Box::pin(async {})
    });
    let compute: ComputeContentBounds = Rc::new(move |destination: &LayoutCoordinates| {
        let s = bounds.upgrade()?;
        let root_bounds = s.derived_visible_content_bounds().unwrap_or(Rect::Zero);
        let local = s.text_layout_state().text_layout_node_coordinates()?;
        Some(translate_root_to_destination(root_bounds, &local, destination))
    });
    text_context_menu_toolbar_handler(
        modifier,
        state.toolbar_requester().clone(),
        Some(on_show),
        Some(on_hide),
        compute,
    )
}

/// A state-based field's right click with the new text context menu (Compose's `showTextContextMenuOnSecondaryClick`
/// of its ContextMenuArea): the clipboard read and smart selection told first.
fn basic_text_field_secondary_click(state: &Rc<TextFieldSelectionState>) -> Modifier {
    let state = Rc::downgrade(state);
    let on_pre_show: OnPreShowContextMenu = Rc::new(move |click: Offset| {
        if let Some(s) = state.upgrade() {
            s.update_clipboard_entry();
            if let Some(behaviors) = s.platform_selection_behaviors() {
                let visual = s.text_field_state().visual_text();
                behaviors.on_show_context_menu(visual.text(), visual.selection(), Some(click));
            }
        }
        Box::pin(async {})
    });
    show_text_context_menu_on_secondary_click(Modifier, Some(on_pre_show))
}
