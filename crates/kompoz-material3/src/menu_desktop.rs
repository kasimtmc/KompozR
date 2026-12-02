//! The menus' platform parts, as Compose's actuals (AndroidMenu.android.kt; Compose for desktop's SkikoMenu.skiko.kt
//! and Menu.skiko.kt for the keys): the dropdown menu ([`DropdownMenu`]) and the popup of the Expressive menu
//! ([`DropdownMenuPopupImpl`], 1.6's internal actual behind [`DropdownMenuPopup`](crate::DropdownMenuPopup)) —
//! focusable popups by their anchor, the arrow keys moving the focus between their items (as Compose for desktop's,
//! which has a keyboard to move it by, where Android's leaves that to the focus system) —, and the standard item
//! ([`DropdownMenuItem`]).
//!
//! Compose for desktop's deprecated hidden overloads (`DropdownMenu(…, focusable, …)` and the ones without a scroll
//! state) can't be called from Kotlin and aren't ported.

use crate::internal::menu_position::DropdownMenuPositionProvider;
use crate::menu::{
    DropdownMenuContent, DropdownMenuItemContent, DropdownMenuPopupPositionProvider, MenuAnchorPosition,
    MenuItemColors, MenuVerticalMargin,
};
use crate::menu_defaults::MenuDefaults;
use kompoz_animation::MutableTransitionState;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{BorderStroke, Color, Dp, DpOffset, Shape};
use kompoz_runtime::{MutableState, kompozable, mutable_confined_state_of, remember, remember_keyed};
use kompoz_ui::Modifier;
use kompoz_ui::focus::{FocusDirection, FocusManager};
use kompoz_ui::input::{Key, KeyEvent, KeyEventType, KeyHandler};
use kompoz_ui::layout::TransformOrigin;
use kompoz_ui::platform::{InputMode, InputModeManager, LocalDensity, LocalFocusManager, LocalInputModeManager};
use kompoz_ui::window::{Popup, PopupPositionProvider, PopupProperties};
use std::rc::Rc;
use std::sync::Arc;

/// What the popup's key handler reads: the popup's focus manager and input mode manager, set as its content is
/// composed (Compose for desktop's two `var … by mutableStateOf(null)`; confined states: the managers aren't
/// `Send`).
#[derive(Clone)]
struct PopupManagers {
    focus_manager: MutableState<Option<FocusManager>>,
    input_mode_manager: MutableState<Option<InputModeManager>>,
}

impl PopupManagers {
    fn new() -> PopupManagers {
        PopupManagers {
            focus_manager: mutable_confined_state_of(None),
            input_mode_manager: mutable_confined_state_of(None),
        }
    }

    /// The managers as the popup's content was last composed with (Compose's reads as keys come).
    fn handle_key_event(&self, event: &KeyEvent) -> bool {
        let (focus_manager, input_mode_manager) = (self.focus_manager.get(), self.input_mode_manager.get());
        handle_dropdown_on_key_event(event, focus_manager.as_ref(), input_mode_manager.as_ref())
    }

    /// Set as the popup's content is composed.
    fn set_current(&self) {
        self.focus_manager.set(Some(LocalFocusManager.current()));
        self.input_mode_manager.set(Some(LocalInputModeManager.current()));
    }
}

/// A dropdown menu (Compose's `DropdownMenu`, its actual): while `expanded` (and while it scales and fades out
/// after), a focusable popup — `properties`' — under its anchor (the layout it is composed in; `offset` from there,
/// mirrored right to left), else above it, else against the window's edges, 48 dp from the window's top and bottom
/// ([`MenuAnchorPosition::Below`]'s candidates, no margin across); on it, a surface of `shape` and `container_color` with its elevations and `border`,
/// scaling and fading in from where it meets its anchor, `content` (typically [`DropdownMenuItem`]s) in a column
/// as wide as its widest item, scrolled by `scroll_state`. `on_dismiss_request` runs on a press outside and on
/// back. Down and Up move the focus to the next and previous item.
///
/// Kotlin: `DropdownMenu(expanded: Boolean, onDismissRequest: () -> Unit, modifier: Modifier = Modifier, offset: DpOffset = DpOffset(0.dp, 0.dp), scrollState: ScrollState = rememberScrollState(), properties: PopupProperties = DefaultMenuProperties, shape: Shape = MenuDefaults.shape, containerColor: Color = MenuDefaults.containerColor, tonalElevation: Dp = MenuDefaults.TonalElevation, shadowElevation: Dp = MenuDefaults.ShadowElevation, border: BorderStroke? = null, content: @Composable ColumnScope.() -> Unit)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn DropdownMenu(
    expanded: bool,
    on_dismiss_request: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(DpOffset::new(Dp(0.0), Dp(0.0)))] offset: DpOffset,
    #[default(remember_scroll_state())] scroll_state: ScrollState,
    #[default(MenuDefaults::DefaultMenuProperties)] properties: PopupProperties,
    #[default(MenuDefaults::shape())] shape: Arc<dyn Shape>,
    #[default(MenuDefaults::container_color())] container_color: Color,
    #[default(MenuDefaults::TonalElevation)] tonal_elevation: Dp,
    #[default(MenuDefaults::ShadowElevation)] shadow_elevation: Dp,
    #[default(None)] border: Option<BorderStroke>,
    content: impl Fn() + 'static,
) {
    let expanded_state = remember(|| MutableTransitionState::new(false));
    expanded_state.set_target_state(expanded);

    if expanded_state.current_state() || expanded_state.target_state() {
        let density = LocalDensity.current();
        let popup_position_provider = remember_keyed((offset, density), move || {
            Rc::new(DropdownMenuPositionProvider::new(
                offset,
                density,
                MenuAnchorPosition::Below,
                density.round_to_px(MenuVerticalMargin),
                0,
                Rc::new(|_, _| {}),
            ))
        });
        let provider = popup_position_provider.clone();
        let transform_origin: Rc<dyn Fn() -> TransformOrigin> = Rc::new(move || provider.transform_origin());

        let managers = remember(PopupManagers::new);
        let keys = managers.clone();
        let content = Rc::new(content);
        Popup(
            on_dismiss_request = on_dismiss_request,
            popup_position_provider = Some(popup_position_provider as Rc<dyn PopupPositionProvider>),
            properties = properties,
            on_key_event = Some(Rc::new(move |event: &KeyEvent| keys.handle_key_event(event)) as KeyHandler),
            content = move || {
                managers.set_current();

                let content = content.clone();
                DropdownMenuContent(
                    modifier.clone(),
                    expanded_state.clone(),
                    transform_origin.clone(),
                    scroll_state.clone(),
                    shape.clone(),
                    container_color,
                    tonal_elevation,
                    shadow_elevation,
                    border.clone(),
                    move || content(),
                );
            },
        );
    }
}

/// The popup of an Expressive menu (Compose's internal `DropdownMenuPopupImpl`, 1.6's actual): `content` in a
/// popup of `properties` placed by `popup_position_provider`; `on_dismiss_request` runs on a press outside and on
/// back. Down and Up move the focus to the next and previous item (Compose for desktop's menus' keys, which
/// Android's actual, a bare `Popup`, leaves to the focus system).
#[kompozable]
pub(crate) fn DropdownMenuPopupImpl(
    on_dismiss_request: Rc<dyn Fn()>,
    popup_position_provider: Rc<dyn DropdownMenuPopupPositionProvider>,
    properties: PopupProperties,
    content: impl Fn() + 'static,
) {
    let managers = remember(PopupManagers::new);
    let keys = managers.clone();
    Popup(
        on_dismiss_request = move || on_dismiss_request(),
        popup_position_provider = Some(popup_position_provider as Rc<dyn PopupPositionProvider>),
        properties = properties,
        on_key_event = Some(Rc::new(move |event: &KeyEvent| keys.handle_key_event(event)) as KeyHandler),
        content = move || {
            managers.set_current();
            content();
        },
    );
}

/// A standard menu item (Compose's `DropdownMenuItem(text, onClick, …)`, Compose for desktop's actual: the row
/// one): `text` between the icons (a trailing [`Text`](crate::Text) can show a keyboard shortcut), in `colors` for
/// its enabled state, padded by `content_padding`, as wide as the menu and at least 48 dp tall. `on_click` runs on a
/// click unless not `enabled`; its interactions go to `interaction_source` (one of its own where none).
///
/// Kotlin: `DropdownMenuItem(text: @Composable () -> Unit, onClick: () -> Unit, modifier: Modifier = Modifier, leadingIcon: @Composable (() -> Unit)? = null, trailingIcon: @Composable (() -> Unit)? = null, enabled: Boolean = true, colors: MenuItemColors = MenuDefaults.itemColors(), contentPadding: PaddingValues = MenuDefaults.DropdownMenuItemContentPadding, interactionSource: MutableInteractionSource? = null)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn DropdownMenuItem(
    text: impl Fn() + 'static,
    on_click: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] leading_icon: Option<Rc<dyn Fn()>>,
    #[default(None)] trailing_icon: Option<Rc<dyn Fn()>>,
    #[default(true)] enabled: bool,
    #[default(MenuDefaults.item_colors())] colors: MenuItemColors,
    #[default(MenuDefaults::DropdownMenuItemContentPadding())] content_padding: PaddingValues,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
) {
    DropdownMenuItemContent(
        Rc::new(text),
        Rc::new(on_click),
        modifier,
        leading_icon,
        trailing_icon,
        enabled,
        colors,
        content_padding,
        interaction_source,
    );
}

/// A menu's keys (Compose for desktop's internal `handleDropdownOnKeyEvent`): Down and Up going down move the focus
/// to the next and previous item, the input mode turned to the keyboard's; taken. Others aren't.
pub(crate) fn handle_dropdown_on_key_event(
    key_event: &KeyEvent,
    focus_manager: Option<&FocusManager>,
    input_mode_manager: Option<&InputModeManager>,
) -> bool {
    if key_event.r#type == KeyEventType::KeyDown {
        match key_event.key {
            Key::DirectionDown => {
                if let Some(input_mode_manager) = input_mode_manager {
                    input_mode_manager.request_input_mode(InputMode::Keyboard);
                }
                if let Some(focus_manager) = focus_manager {
                    focus_manager.move_focus(FocusDirection::Next);
                }
                true
            }
            Key::DirectionUp => {
                if let Some(input_mode_manager) = input_mode_manager {
                    input_mode_manager.request_input_mode(InputMode::Keyboard);
                }
                if let Some(focus_manager) = focus_manager {
                    focus_manager.move_focus(FocusDirection::Previous);
                }
                true
            }
            _ => false,
        }
    } else {
        false
    }
}
