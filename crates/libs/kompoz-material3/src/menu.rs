//! Material's menus, as Compose's Menu.kt (its common code; the platform's parts are in `menu_desktop.rs`): the
//! Expressive menu's popup ([`DropdownMenuPopup`]), placed by a [`DropdownMenuPopupPositionProvider`] — by default
//! one of a [`MenuAnchorPosition`]'s ([`MenuDefaults::remember_dropdown_menu_popup_position_provider`]) —, its
//! groups ([`DropdownMenuGroup`]) and items — one taking a shape ([`ShapedDropdownMenuItem`]), one checked like a
//! checkbox ([`CheckableDropdownMenuItem`]), one selected like a radio button ([`SelectableDropdownMenuItem`]), each
//! with a supporting text and trailing content if given —, the colors of items ([`MenuItemColors`],
//! [`SelectableMenuItemColors`]) and the shapes of items and groups ([`MenuItemShapes`], [`MenuGroupShapes`]), and
//! what the menus share: the menu's animated surface, the items' content, where the menu scales from.
//!
//! Compose's `DropdownMenuItem` overloads by their first parameters are composables of their own here (as
//! [`ClickableSurface`](crate::ClickableSurface) and its siblings are): `DropdownMenuItem(text, onClick, …)` is
//! [`DropdownMenuItem`](crate::DropdownMenuItem), `DropdownMenuItem(onClick, text, shape, …)`
//! [`ShapedDropdownMenuItem`]; 1.6's own `CheckableDropdownMenuItem` and `SelectableDropdownMenuItem` have the
//! names they had here. The overloads Compose keeps hidden for binary compatibility (the `DropdownMenuItem(checked,
//! …)`/`(selected, …)` ones 1.6 renamed, the `…Legacy` ones taking `MenuItemColors`) can't be called from Kotlin
//! and aren't ported.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/Menu.kt` (Copyright 2022 The Android Open Source
//! Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use crate::content_color::LocalContentColor;
use crate::internal::animated_shape::remember_animated_shape;
use crate::material_theme::MaterialTheme;
use crate::menu_defaults::MenuDefaults;
use crate::menu_desktop::DropdownMenuPopupImpl;
use crate::ripples::ripple;
use crate::surface::{SelectableSurface, Surface};
use crate::text::ProvideTextStyle;
use crate::tokens::{ListTokens, MotionSchemeKeyTokens, SegmentedMenuTokens};
use kompoz_animation::{
    AnimatedVisibility, AnimatedVisibilityScope, FiniteAnimationSpec, MutableTransitionState, animate_color_as_state,
    expand_horizontally, fade_in, fade_out, shrink_horizontally, update_transition_of_state,
};
use kompoz_foundation::layout::HorizontalArrangement;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{
    AbsoluteCutCornerShape, AbsoluteRoundedCornerShape, BorderStroke, Color, CornerBasedShape, CutCornerShape, Dp,
    IntRect, IntSize, LayoutDirection, RoundedCornerShape, Shape,
};
use kompoz_runtime::{
    KompozitionLocalProvider, KotlinProperties, key, kompozable, mutable_state_of, named, named_args, remember,
};
use kompoz_ui::layout::{GraphicsLayerScope, TransformOrigin};
use kompoz_ui::platform::LocalInspectionMode;
use kompoz_ui::semantics::Role;
use kompoz_ui::window::{PopupPositionProvider, PopupProperties};
use kompoz_ui::{Alignment, Modifier};
use std::collections::hash_map::DefaultHasher;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

/// The popup of an Expressive menu, for a menu of one's own (Compose's `DropdownMenuPopup`): while `expanded` (and
/// while it scales and fades out after), a popup of `properties` placed by `popup_position_provider` (by default
/// under its anchor, else above it, else against the window's edges, 8 dp from its sides and 48 from its top and
/// bottom); in it, scaling from 0.8 and fading in about where the provider says it meets its anchor (along the
/// theme's fast spatial and fast effects specs), `content` — typically [`DropdownMenuGroup`]s — in a column as wide
/// as its widest child, with `modifier`, on no surface of its own. `on_dismiss_request` runs on a press outside and
/// on back.
///
/// Kotlin: `DropdownMenuPopup(expanded: Boolean, onDismissRequest: () -> Unit, modifier: Modifier = Modifier, popupPositionProvider: DropdownMenuPopupPositionProvider = MenuDefaults.rememberDropdownMenuPopupPositionProvider(MenuAnchorPosition.Below), properties: PopupProperties = MenuDefaults.DefaultMenuProperties, content: @Kompozable ColumnScope.() -> Unit)`
#[kompozable]
pub fn DropdownMenuPopup(
    expanded: bool,
    on_dismiss_request: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(MenuDefaults.remember_dropdown_menu_popup_position_provider(MenuAnchorPosition::Below))]
    popup_position_provider: Rc<dyn DropdownMenuPopupPositionProvider>,
    #[default(MenuDefaults::DefaultMenuProperties)] properties: PopupProperties,
    content: impl Fn() + 'static,
) {
    let expanded_state = remember(|| MutableTransitionState::new(false));
    expanded_state.set_target_state(expanded);

    if expanded_state.current_state() || expanded_state.target_state() {
        let provider = popup_position_provider.clone();
        let transform_origin: Rc<dyn Fn() -> TransformOrigin> = Rc::new(move || provider.transform_origin());
        let content = Rc::new(content);
        DropdownMenuPopupImpl(Rc::new(on_dismiss_request), popup_position_provider, properties, move || {
            let content = content.clone();
            DropdownMenuPopupContent(
                modifier.clone(),
                expanded_state.clone(),
                transform_origin.clone(),
                Rc::new(move || content()),
            );
        });
    }
}

/// A group of a [`DropdownMenuPopup`]'s items set apart (Compose's `DropdownMenuGroup`): `content` in a column
/// padded by `content_padding` on a surface of `container_color` in its `shapes`' shape — morphing to their inactive
/// shape once the group has been hovered and isn't any more, along the theme's fast spatial spec —, with its tonal
/// and shadow elevation and border. `modifier` is the column's; its hovers go to `interaction_source` (one of its
/// own where none).
///
/// Kotlin: `DropdownMenuGroup(shapes: MenuGroupShapes, modifier: Modifier = Modifier, containerColor: Color = MenuDefaults.groupStandardContainerColor, tonalElevation: Dp = MenuDefaults.TonalElevation, shadowElevation: Dp = MenuDefaults.ShadowElevation, border: BorderStroke? = null, contentPadding: PaddingValues = MenuDefaults.DropdownMenuGroupContentPadding, interactionSource: MutableInteractionSource? = null, content: @Kompozable ColumnScope.() -> Unit)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn DropdownMenuGroup(
    shapes: MenuGroupShapes,
    #[default(Modifier)] modifier: Modifier,
    #[default(MenuDefaults::group_standard_container_color())] container_color: Color,
    #[default(MenuDefaults::TonalElevation)] tonal_elevation: Dp,
    #[default(MenuDefaults::ShadowElevation)] shadow_elevation: Dp,
    #[default(None)] border: Option<BorderStroke>,
    #[default(MenuDefaults::DropdownMenuGroupContentPadding())] content_padding: PaddingValues,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    content: impl Fn() + 'static,
) {
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));
    let hovered = interaction_source.as_interaction_source().collect_is_hovered_as_state().get();
    let has_been_hovered = remember(|| mutable_state_of(false));
    if hovered {
        has_been_hovered.set(true);
    }

    let morph_spec = MotionSchemeKeyTokens::FastSpatial.value::<f32>();
    let group_shape = group_shape_by_interaction(shapes, has_been_hovered.get(), hovered, morph_spec);

    Surface(
        modifier = Modifier.hoverable(interaction_source),
        shape = group_shape,
        color = container_color,
        tonal_elevation = tonal_elevation,
        shadow_elevation = shadow_elevation,
        border = border,
        content = move || {
            Column(modifier = modifier.padding_values(content_padding), content = content);
        },
    );
}

/// A menu item of a shape of its own (Compose's `DropdownMenuItem(onClick, text, shape, …)`): `text` (and
/// `supporting_text` under it) between the leading icon and the trailing content, placed by
/// `horizontal_arrangement` (by default the icon at the start, the text after it, the trailing content at the end),
/// in `colors` for its enabled state, a button to accessibility; `shape` is [`MenuDefaults::leading_item_shape`]'s,
/// [`MenuDefaults::middle_item_shape`]'s or [`MenuDefaults::trailing_item_shape`]'s by where it is. `on_click` runs
/// on a click unless not `enabled`; its interactions go to `interaction_source` (one of its own where none).
///
/// Kotlin: `DropdownMenuItem(onClick: () -> Unit, text: @Kompozable () -> Unit, shape: Shape, modifier: Modifier = Modifier, leadingIcon: @Kompozable (() -> Unit)? = null, trailingContent: @Kompozable (() -> Unit)? = null, supportingText: @Kompozable (() -> Unit)? = null, enabled: Boolean = true, colors: MenuItemColors = MenuDefaults.itemColors(), horizontalArrangement: Arrangement.Horizontal = MenuDefaults.DropdownMenuItemHorizontalArrangement, contentPadding: PaddingValues = MenuDefaults.DropdownMenuSelectableItemContentPadding, interactionSource: MutableInteractionSource? = null)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn ShapedDropdownMenuItem(
    on_click: impl Fn() + 'static,
    text: impl Fn() + 'static,
    shape: Arc<dyn Shape>,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] leading_icon: Option<Rc<dyn Fn()>>,
    #[default(None)] trailing_content: Option<Rc<dyn Fn()>>,
    #[default(None)] supporting_text: Option<Rc<dyn Fn()>>,
    #[default(true)] enabled: bool,
    #[default(MenuDefaults.item_colors())] colors: MenuItemColors,
    #[default(MenuDefaults::DropdownMenuItemHorizontalArrangement())] horizontal_arrangement: HorizontalArrangement,
    #[default(MenuDefaults::DropdownMenuSelectableItemContentPadding())] content_padding: PaddingValues,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
) {
    let shapes = named_args!(MenuDefaults.item_shapes(shape = Some(shape)));
    SelectableDropdownMenuItemContent(
        false,
        Rc::new(on_click),
        Rc::new(text),
        modifier.semantics(|c| c.set_role(Role::Button)),
        supporting_text,
        leading_icon,
        None,
        trailing_content,
        enabled,
        ItemColors {
            container_color: colors.container_color_of(enabled),
            leading_icon_color: colors.leading_icon_color_of(enabled),
            text_color: colors.text_color_of(enabled),
            trailing_content_color: colors.trailing_icon_color_of(enabled),
        },
        shapes,
        horizontal_arrangement,
        content_padding,
        interaction_source,
    );
}

/// A menu item that is checked or not, as a checkbox or switch in a menu (Compose's `CheckableDropdownMenuItem`,
/// 1.6's name of `DropdownMenuItem(checked, onCheckedChange, …)`): a click calls `on_checked_change` with the other
/// state; checked, it takes its `shapes`' selected shape (morphing there along the theme's fast spatial spec),
/// `colors`' selected colors (its container's fading there) and `checked_leading_icon` (coming in across where it
/// has no `leading_icon`); a checkbox to accessibility. Otherwise as [`ShapedDropdownMenuItem`].
///
/// Kotlin: `CheckableDropdownMenuItem(checked: Boolean, onCheckedChange: (Boolean) -> Unit, text: @Kompozable () -> Unit, shapes: MenuItemShapes, modifier: Modifier = Modifier, leadingIcon: @Kompozable (() -> Unit)? = null, checkedLeadingIcon: @Kompozable (() -> Unit)? = null, trailingContent: @Kompozable (() -> Unit)? = null, supportingText: @Kompozable (() -> Unit)? = null, enabled: Boolean = true, colors: SelectableMenuItemColors = MenuDefaults.selectableItemColors(), horizontalArrangement: Arrangement.Horizontal = MenuDefaults.DropdownMenuItemHorizontalArrangement, contentPadding: PaddingValues = MenuDefaults.DropdownMenuSelectableItemContentPadding, interactionSource: MutableInteractionSource? = null)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn CheckableDropdownMenuItem(
    checked: bool,
    on_checked_change: impl Fn(bool) + 'static,
    text: impl Fn() + 'static,
    shapes: MenuItemShapes,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] leading_icon: Option<Rc<dyn Fn()>>,
    #[default(None)] checked_leading_icon: Option<Rc<dyn Fn()>>,
    #[default(None)] trailing_content: Option<Rc<dyn Fn()>>,
    #[default(None)] supporting_text: Option<Rc<dyn Fn()>>,
    #[default(true)] enabled: bool,
    #[default(MenuDefaults.selectable_item_colors())] colors: SelectableMenuItemColors,
    #[default(MenuDefaults::DropdownMenuItemHorizontalArrangement())] horizontal_arrangement: HorizontalArrangement,
    #[default(MenuDefaults::DropdownMenuSelectableItemContentPadding())] content_padding: PaddingValues,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
) {
    SelectableDropdownMenuItemContent(
        checked,
        Rc::new(move || on_checked_change(!checked)),
        Rc::new(text),
        modifier.semantics(|c| c.set_role(Role::Checkbox)),
        supporting_text,
        leading_icon,
        checked_leading_icon,
        trailing_content,
        enabled,
        ItemColors::selectable(&colors, enabled, checked),
        shapes,
        horizontal_arrangement,
        content_padding,
        interaction_source,
    );
}

/// A menu item that is selected or not, as a radio button in a menu (Compose's `SelectableDropdownMenuItem`, 1.6's
/// name of `DropdownMenuItem(selected, onClick, …)`): `on_click` runs on a click; selected, it takes its `shapes`'
/// selected shape, `colors`' selected colors and `selected_leading_icon`; a radio button to accessibility.
/// Otherwise as [`CheckableDropdownMenuItem`].
///
/// Kotlin: `SelectableDropdownMenuItem(selected: Boolean, onClick: () -> Unit, text: @Kompozable () -> Unit, shapes: MenuItemShapes, modifier: Modifier = Modifier, leadingIcon: @Kompozable (() -> Unit)? = null, selectedLeadingIcon: @Kompozable (() -> Unit)? = null, trailingContent: @Kompozable (() -> Unit)? = null, supportingText: @Kompozable (() -> Unit)? = null, enabled: Boolean = true, colors: SelectableMenuItemColors = MenuDefaults.selectableItemColors(), horizontalArrangement: Arrangement.Horizontal = MenuDefaults.DropdownMenuItemHorizontalArrangement, contentPadding: PaddingValues = MenuDefaults.DropdownMenuSelectableItemContentPadding, interactionSource: MutableInteractionSource? = null)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn SelectableDropdownMenuItem(
    selected: bool,
    on_click: impl Fn() + 'static,
    text: impl Fn() + 'static,
    shapes: MenuItemShapes,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] leading_icon: Option<Rc<dyn Fn()>>,
    #[default(None)] selected_leading_icon: Option<Rc<dyn Fn()>>,
    #[default(None)] trailing_content: Option<Rc<dyn Fn()>>,
    #[default(None)] supporting_text: Option<Rc<dyn Fn()>>,
    #[default(true)] enabled: bool,
    #[default(MenuDefaults.selectable_item_colors())] colors: SelectableMenuItemColors,
    #[default(MenuDefaults::DropdownMenuItemHorizontalArrangement())] horizontal_arrangement: HorizontalArrangement,
    #[default(MenuDefaults::DropdownMenuSelectableItemContentPadding())] content_padding: PaddingValues,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
) {
    SelectableDropdownMenuItemContent(
        selected,
        Rc::new(on_click),
        Rc::new(text),
        modifier.semantics(|c| c.set_role(Role::RadioButton)),
        supporting_text,
        leading_icon,
        selected_leading_icon,
        trailing_content,
        enabled,
        ItemColors::selectable(&colors, enabled, selected),
        shapes,
        horizontal_arrangement,
        content_padding,
        interaction_source,
    );
}

// ---- Colors and shapes ----------------------------------------------------------------------------------------

/// A standard menu item's text, icon and container colors, enabled and not (Compose's `MenuItemColors`; 1.6 left
/// the selected colors to [`SelectableMenuItemColors`], keeping deprecated getters of them that give the unselected
/// ones). Make them with [`MenuDefaults`]' `item_colors` and `item_vibrant_colors`,
/// [`MenuItemColors()`](fn@MenuItemColors) or [`copy`](MenuItemColors::copy).
#[derive(Clone, Copy, PartialEq, Debug, KotlinProperties)]
pub struct MenuItemColors {
    /// The text color when enabled.
    pub text_color: Color,
    /// The leading icon color when enabled.
    pub leading_icon_color: Color,
    /// The trailing icon (content) color when enabled.
    pub trailing_icon_color: Color,
    /// The text color when not enabled.
    pub disabled_text_color: Color,
    /// The leading icon color when not enabled.
    pub disabled_leading_icon_color: Color,
    /// The trailing icon (content) color when not enabled.
    pub disabled_trailing_icon_color: Color,
    /// The container color when enabled (transparent unless given).
    pub container_color: Color,
    /// The container color when not enabled (transparent unless given).
    pub disabled_container_color: Color,
}

/// Colors of an item (Compose's `MenuItemColors(…)` constructors: the six text and icon colors, the two container
/// colors transparent unless given). The four selected colors are those of Compose's two deprecated constructors
/// ("MenuItemColors no longer supports selected colors. Use SelectableMenuItemColors instead."): taken and
/// ignored, as there.
///
/// Kotlin: `MenuItemColors(textColor: Color, leadingIconColor: Color, trailingIconColor: Color, disabledTextColor: Color, disabledLeadingIconColor: Color, disabledTrailingIconColor: Color, containerColor: Color = Color.Transparent, disabledContainerColor: Color = Color.Transparent, selectedTextColor: Color = Color.Unspecified, selectedContainerColor: Color = Color.Unspecified, selectedLeadingIconColor: Color = Color.Unspecified, selectedTrailingIconColor: Color = Color.Unspecified)`
#[named(type)]
#[allow(clippy::too_many_arguments)]
pub fn MenuItemColors(
    text_color: Color,
    leading_icon_color: Color,
    trailing_icon_color: Color,
    disabled_text_color: Color,
    disabled_leading_icon_color: Color,
    disabled_trailing_icon_color: Color,
    #[default(Color::Transparent)] container_color: Color,
    #[default(Color::Transparent)] disabled_container_color: Color,
    #[default(Color::Unspecified)] selected_text_color: Color,
    #[default(Color::Unspecified)] selected_container_color: Color,
    #[default(Color::Unspecified)] selected_leading_icon_color: Color,
    #[default(Color::Unspecified)] selected_trailing_icon_color: Color,
) -> MenuItemColors {
    // (Compose's deprecated constructors drop them: a standard item is never selected)
    let _ = (selected_text_color, selected_container_color, selected_leading_icon_color, selected_trailing_icon_color);
    MenuItemColors {
        text_color,
        leading_icon_color,
        trailing_icon_color,
        disabled_text_color,
        disabled_leading_icon_color,
        disabled_trailing_icon_color,
        container_color,
        disabled_container_color,
    }
}

/// Kotlin's `Color.takeOrElse`.
fn take_or_else(color: Color, other: Color) -> Color {
    if color.is_specified() { color } else { other }
}

#[named]
impl MenuItemColors {
    /// The same with what is given replaced, an unspecified color keeping its own (Compose's `copy`, the one named
    /// `copyNew` in the JVM; the four selected colors are its deprecated `copySelectable`'s, ignored as there).
    ///
    /// Kotlin: `copy(textColor: Color = this.textColor, containerColor: Color = this.containerColor, leadingIconColor: Color = this.leadingIconColor, trailingIconColor: Color = this.trailingIconColor, disabledTextColor: Color = this.disabledTextColor, disabledContainerColor: Color = this.disabledContainerColor, disabledLeadingIconColor: Color = this.disabledLeadingIconColor, disabledTrailingIconColor: Color = this.disabledTrailingIconColor, selectedTextColor: Color = Color.Unspecified, selectedContainerColor: Color = Color.Unspecified, selectedLeadingIconColor: Color = Color.Unspecified, selectedTrailingIconColor: Color = Color.Unspecified)`
    #[allow(clippy::too_many_arguments)]
    pub fn copy(
        &self,
        #[default(Color::Unspecified)] text_color: Color,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] leading_icon_color: Color,
        #[default(Color::Unspecified)] trailing_icon_color: Color,
        #[default(Color::Unspecified)] disabled_text_color: Color,
        #[default(Color::Unspecified)] disabled_container_color: Color,
        #[default(Color::Unspecified)] disabled_leading_icon_color: Color,
        #[default(Color::Unspecified)] disabled_trailing_icon_color: Color,
        #[default(Color::Unspecified)] selected_text_color: Color,
        #[default(Color::Unspecified)] selected_container_color: Color,
        #[default(Color::Unspecified)] selected_leading_icon_color: Color,
        #[default(Color::Unspecified)] selected_trailing_icon_color: Color,
    ) -> MenuItemColors {
        let _ =
            (selected_text_color, selected_container_color, selected_leading_icon_color, selected_trailing_icon_color);
        MenuItemColors {
            text_color: take_or_else(text_color, self.text_color),
            leading_icon_color: take_or_else(leading_icon_color, self.leading_icon_color),
            trailing_icon_color: take_or_else(trailing_icon_color, self.trailing_icon_color),
            disabled_text_color: take_or_else(disabled_text_color, self.disabled_text_color),
            disabled_leading_icon_color: take_or_else(disabled_leading_icon_color, self.disabled_leading_icon_color),
            disabled_trailing_icon_color: take_or_else(disabled_trailing_icon_color, self.disabled_trailing_icon_color),
            container_color: take_or_else(container_color, self.container_color),
            disabled_container_color: take_or_else(disabled_container_color, self.disabled_container_color),
        }
    }
}

impl MenuItemColors {
    /// Compose's deprecated `selectedContainerColor`: the container color.
    #[deprecated(note = "Use SelectableMenuItemColors instead.")]
    pub fn selected_container_color(&self) -> Color {
        self.container_color
    }

    /// Compose's deprecated `selectedTextColor`: the text color.
    #[deprecated(note = "Use SelectableMenuItemColors instead.")]
    pub fn selected_text_color(&self) -> Color {
        self.text_color
    }

    /// Compose's deprecated `selectedLeadingIconColor`: the leading icon color.
    #[deprecated(note = "Use SelectableMenuItemColors instead.")]
    pub fn selected_leading_icon_color(&self) -> Color {
        self.leading_icon_color
    }

    /// Compose's deprecated `selectedTrailingIconColor`: the trailing icon color.
    #[deprecated(note = "Use SelectableMenuItemColors instead.")]
    pub fn selected_trailing_icon_color(&self) -> Color {
        self.trailing_icon_color
    }

    /// Compose's deprecated `selectedTrailingContentColor`: the trailing icon color.
    #[deprecated(note = "Use SelectableMenuItemColors instead.")]
    pub fn selected_trailing_content_color(&self) -> Color {
        self.trailing_icon_color
    }

    /// The text color for an item `enabled` or not (Compose's internal `textColor(enabled)`).
    pub(crate) fn text_color_of(&self, enabled: bool) -> Color {
        if enabled { self.text_color } else { self.disabled_text_color }
    }

    /// The leading icon color (Compose's internal `leadingIconColor(enabled)`).
    pub(crate) fn leading_icon_color_of(&self, enabled: bool) -> Color {
        if enabled { self.leading_icon_color } else { self.disabled_leading_icon_color }
    }

    /// The trailing icon color (Compose's internal `trailingIconColor(enabled)`).
    pub(crate) fn trailing_icon_color_of(&self, enabled: bool) -> Color {
        if enabled { self.trailing_icon_color } else { self.disabled_trailing_icon_color }
    }

    /// The container color (Compose's internal `containerColor(enabled)`).
    pub(crate) fn container_color_of(&self, enabled: bool) -> Color {
        if enabled { self.container_color } else { self.disabled_container_color }
    }
}

/// A checkable or selectable menu item's text, icon, trailing content and container colors in its states
/// (Compose's `SelectableMenuItemColors`, new in 1.6): enabled, disabled, and enabled and selected. Make them with
/// [`MenuDefaults`]' `selectable_item_colors` and `selectable_item_vibrant_colors`,
/// [`SelectableMenuItemColors()`](fn@SelectableMenuItemColors) or [`copy`](SelectableMenuItemColors::copy).
#[derive(Clone, Copy, PartialEq, Debug, KotlinProperties)]
pub struct SelectableMenuItemColors {
    /// The text color when enabled and unselected.
    pub text_color: Color,
    /// The container color when enabled and unselected.
    pub container_color: Color,
    /// The leading icon color when enabled and unselected.
    pub leading_icon_color: Color,
    /// The trailing content color when enabled and unselected.
    pub trailing_content_color: Color,
    /// The text color when not enabled.
    pub disabled_text_color: Color,
    /// The container color when not enabled.
    pub disabled_container_color: Color,
    /// The leading icon color when not enabled.
    pub disabled_leading_icon_color: Color,
    /// The trailing content color when not enabled.
    pub disabled_trailing_content_color: Color,
    /// The text color when enabled and selected.
    pub selected_text_color: Color,
    /// The container color when enabled and selected.
    pub selected_container_color: Color,
    /// The leading icon color when enabled and selected.
    pub selected_leading_icon_color: Color,
    /// The trailing content color when enabled and selected.
    pub selected_trailing_content_color: Color,
}

/// Colors of a checkable or selectable item (Compose's `SelectableMenuItemColors(…)` constructor).
///
/// Kotlin: `SelectableMenuItemColors(textColor: Color, containerColor: Color, leadingIconColor: Color, trailingContentColor: Color, disabledTextColor: Color, disabledContainerColor: Color, disabledLeadingIconColor: Color, disabledTrailingContentColor: Color, selectedTextColor: Color, selectedContainerColor: Color, selectedLeadingIconColor: Color, selectedTrailingContentColor: Color)`
#[named(type)]
#[allow(clippy::too_many_arguments)]
pub fn SelectableMenuItemColors(
    text_color: Color,
    container_color: Color,
    leading_icon_color: Color,
    trailing_content_color: Color,
    disabled_text_color: Color,
    disabled_container_color: Color,
    disabled_leading_icon_color: Color,
    disabled_trailing_content_color: Color,
    selected_text_color: Color,
    selected_container_color: Color,
    selected_leading_icon_color: Color,
    selected_trailing_content_color: Color,
) -> SelectableMenuItemColors {
    SelectableMenuItemColors {
        text_color,
        container_color,
        leading_icon_color,
        trailing_content_color,
        disabled_text_color,
        disabled_container_color,
        disabled_leading_icon_color,
        disabled_trailing_content_color,
        selected_text_color,
        selected_container_color,
        selected_leading_icon_color,
        selected_trailing_content_color,
    }
}

#[named]
impl SelectableMenuItemColors {
    /// The same with what is given replaced, an unspecified color keeping its own (Compose's `copy`).
    ///
    /// Kotlin: `copy(textColor: Color = this.textColor, containerColor: Color = this.containerColor, leadingIconColor: Color = this.leadingIconColor, trailingContentColor: Color = this.trailingContentColor, disabledTextColor: Color = this.disabledTextColor, disabledContainerColor: Color = this.disabledContainerColor, disabledLeadingIconColor: Color = this.disabledLeadingIconColor, disabledTrailingContentColor: Color = this.disabledTrailingContentColor, selectedTextColor: Color = this.selectedTextColor, selectedContainerColor: Color = this.selectedContainerColor, selectedLeadingIconColor: Color = this.selectedLeadingIconColor, selectedTrailingContentColor: Color = this.selectedTrailingContentColor)`
    #[allow(clippy::too_many_arguments)]
    pub fn copy(
        &self,
        #[default(Color::Unspecified)] text_color: Color,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] leading_icon_color: Color,
        #[default(Color::Unspecified)] trailing_content_color: Color,
        #[default(Color::Unspecified)] disabled_text_color: Color,
        #[default(Color::Unspecified)] disabled_container_color: Color,
        #[default(Color::Unspecified)] disabled_leading_icon_color: Color,
        #[default(Color::Unspecified)] disabled_trailing_content_color: Color,
        #[default(Color::Unspecified)] selected_text_color: Color,
        #[default(Color::Unspecified)] selected_container_color: Color,
        #[default(Color::Unspecified)] selected_leading_icon_color: Color,
        #[default(Color::Unspecified)] selected_trailing_content_color: Color,
    ) -> SelectableMenuItemColors {
        SelectableMenuItemColors {
            text_color: take_or_else(text_color, self.text_color),
            container_color: take_or_else(container_color, self.container_color),
            leading_icon_color: take_or_else(leading_icon_color, self.leading_icon_color),
            trailing_content_color: take_or_else(trailing_content_color, self.trailing_content_color),
            disabled_text_color: take_or_else(disabled_text_color, self.disabled_text_color),
            disabled_container_color: take_or_else(disabled_container_color, self.disabled_container_color),
            disabled_leading_icon_color: take_or_else(disabled_leading_icon_color, self.disabled_leading_icon_color),
            disabled_trailing_content_color: take_or_else(
                disabled_trailing_content_color,
                self.disabled_trailing_content_color,
            ),
            selected_text_color: take_or_else(selected_text_color, self.selected_text_color),
            selected_container_color: take_or_else(selected_container_color, self.selected_container_color),
            selected_leading_icon_color: take_or_else(selected_leading_icon_color, self.selected_leading_icon_color),
            selected_trailing_content_color: take_or_else(
                selected_trailing_content_color,
                self.selected_trailing_content_color,
            ),
        }
    }
}

impl SelectableMenuItemColors {
    /// The text color for an item `enabled` and `selected` or not (Compose's internal `textColor`).
    pub(crate) fn text_color_of(&self, enabled: bool, selected: bool) -> Color {
        if enabled {
            if selected { self.selected_text_color } else { self.text_color }
        } else {
            self.disabled_text_color
        }
    }

    /// The leading icon color (Compose's internal `leadingIconColor`).
    pub(crate) fn leading_icon_color_of(&self, enabled: bool, selected: bool) -> Color {
        if enabled {
            if selected { self.selected_leading_icon_color } else { self.leading_icon_color }
        } else {
            self.disabled_leading_icon_color
        }
    }

    /// The trailing content color (Compose's internal `trailingContentColor`).
    pub(crate) fn trailing_content_color_of(&self, enabled: bool, selected: bool) -> Color {
        if enabled {
            if selected { self.selected_trailing_content_color } else { self.trailing_content_color }
        } else {
            self.disabled_trailing_content_color
        }
    }

    /// The container color (Compose's internal `containerColor`).
    pub(crate) fn container_color_of(&self, enabled: bool, selected: bool) -> Color {
        if enabled {
            if selected { self.selected_container_color } else { self.container_color }
        } else {
            self.disabled_container_color
        }
    }
}

/// The four colors an item's content is drawn in, resolved from its colors for its state (the parameters of
/// Compose's private `DropdownMenuItemContent`, which its two internal overloads — of `MenuItemColors` and of
/// `SelectableMenuItemColors` — call).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct ItemColors {
    pub(crate) container_color: Color,
    pub(crate) leading_icon_color: Color,
    pub(crate) text_color: Color,
    pub(crate) trailing_content_color: Color,
}

impl ItemColors {
    /// A checkable or selectable item's (Compose's `DropdownMenuItemContent(…, colors: SelectableMenuItemColors,
    /// …)`).
    fn selectable(colors: &SelectableMenuItemColors, enabled: bool, selected: bool) -> ItemColors {
        ItemColors {
            container_color: colors.container_color_of(enabled, selected),
            leading_icon_color: colors.leading_icon_color_of(enabled, selected),
            text_color: colors.text_color_of(enabled, selected),
            trailing_content_color: colors.trailing_content_color_of(enabled, selected),
        }
    }
}

// ---- Where a menu goes ----------------------------------------------------------------------------------------

/// What a [`MenuAnchorPosition`]'s candidates are worked out from (Compose's interface `MenuPositionScope`, made by
/// its internal `MenuPositionScopeImpl`): the anchor's bounds and the window's size, the menu's size and the layout
/// direction.
#[derive(Clone, Copy, PartialEq, Debug, KotlinProperties)]
pub struct MenuPositionScope {
    pub anchor_bounds: IntRect,
    pub window_size: IntSize,
    pub menu_size: IntSize,
    pub layout_direction: LayoutDirection,
}

/// A function working out a menu's candidate positions one way (Kotlin's `MenuPositionScope.() -> IntList`).
pub type MenuPositionCandidates = Rc<dyn Fn(&MenuPositionScope) -> Vec<i32>>;

/// Where a menu goes about its anchor (Compose's class `MenuAnchorPosition`): its candidate x's and y's, which a
/// [`DropdownMenuPopupPositionProvider`] of [`MenuDefaults::remember_dropdown_menu_popup_position_provider`] tries in
/// turn, the first keeping the menu within the window's margins taken, else the last kept within them. Equal when
/// it is the same one (a class of Kotlin's without `equals`: each of the six built-in ones is one object).
#[derive(Clone)]
pub struct MenuAnchorPosition(AnchorKind);

#[derive(Clone)]
enum AnchorKind {
    Above,
    Below,
    Left,
    Right,
    Start,
    End,
    Custom { x_candidates: MenuPositionCandidates, y_candidates: MenuPositionCandidates },
}

impl MenuAnchorPosition {
    /// Above the anchor, starting at its start (else ending at its end, else against the window's side nearer it),
    /// else below it, else its middle at the anchor's top, else against the window's top or bottom nearer the anchor
    /// (Compose's `Above`).
    pub const Above: MenuAnchorPosition = MenuAnchorPosition(AnchorKind::Above);

    /// Below the anchor, else above it, else its middle at its top, else against the window: across as
    /// [`Above`](Self::Above) (Compose's `Below`, the default).
    pub const Below: MenuAnchorPosition = MenuAnchorPosition(AnchorKind::Below);

    /// To the left of the anchor — before it left to right, after it right to left —, else on its other side, else
    /// against the window's side nearer it; down, its top at the anchor's top, else its bottom at the anchor's
    /// bottom, else against the window's top or bottom (Compose's `Left`).
    pub const Left: MenuAnchorPosition = MenuAnchorPosition(AnchorKind::Left);

    /// To the right of the anchor (after it left to right, before it right to left), else on its other side; down as
    /// [`Left`](Self::Left) (Compose's `Right`).
    pub const Right: MenuAnchorPosition = MenuAnchorPosition(AnchorKind::Right);

    /// Before the anchor (Compose's `Start`: as [`Left`](Self::Left), whose candidates are relative to the layout
    /// direction already).
    pub const Start: MenuAnchorPosition = MenuAnchorPosition(AnchorKind::Start);

    /// After the anchor (Compose's `End`: as [`Right`](Self::Right)).
    pub const End: MenuAnchorPosition = MenuAnchorPosition(AnchorKind::End);

    /// A position of one's own (Compose's `MenuAnchorPosition.Custom(xCandidates, yCandidates)`): the menu's
    /// candidate x's and y's in the window, worked out from a [`MenuPositionScope`].
    ///
    /// Kotlin: `MenuAnchorPosition.Custom(xCandidates: MenuPositionScope.() -> IntList, yCandidates: MenuPositionScope.() -> IntList): MenuAnchorPosition`
    pub fn Custom(
        x_candidates: impl Fn(&MenuPositionScope) -> Vec<i32> + 'static,
        y_candidates: impl Fn(&MenuPositionScope) -> Vec<i32> + 'static,
    ) -> MenuAnchorPosition {
        MenuAnchorPosition(AnchorKind::Custom {
            x_candidates: Rc::new(x_candidates),
            y_candidates: Rc::new(y_candidates),
        })
    }

    /// The candidate x's (Compose's internal `xCandidates`).
    pub(crate) fn x_candidates(&self, scope: &MenuPositionScope) -> Vec<i32> {
        use crate::internal::menu_position::MenuPosition as P;
        let window_side = || {
            if scope.anchor_bounds.center().x < scope.window_size.width / 2 {
                P::left_to_window_left()
            } else {
                P::right_to_window_right()
            }
        };
        let candidates = match &self.0 {
            AnchorKind::Above | AnchorKind::Below => {
                vec![P::start_to_anchor_start(), P::end_to_anchor_end(), window_side()]
            }
            AnchorKind::Left | AnchorKind::Start => {
                vec![P::end_to_anchor_start(), P::start_to_anchor_end(), window_side()]
            }
            AnchorKind::Right | AnchorKind::End => {
                vec![P::start_to_anchor_end(), P::end_to_anchor_start(), window_side()]
            }
            AnchorKind::Custom { x_candidates, .. } => return x_candidates(scope),
        };
        P::x_values_from_candidates(
            &candidates,
            scope.anchor_bounds,
            scope.window_size,
            scope.menu_size.width,
            scope.layout_direction,
        )
    }

    /// The candidate y's (Compose's internal `yCandidates`).
    pub(crate) fn y_candidates(&self, scope: &MenuPositionScope) -> Vec<i32> {
        use crate::internal::menu_position::MenuPosition as P;
        let window_edge = || {
            if scope.anchor_bounds.center().y < scope.window_size.height / 2 {
                P::top_to_window_top()
            } else {
                P::bottom_to_window_bottom()
            }
        };
        let candidates = match &self.0 {
            AnchorKind::Above => {
                vec![P::bottom_to_anchor_top(), P::top_to_anchor_bottom(), P::center_to_anchor_top(), window_edge()]
            }
            AnchorKind::Below => {
                vec![P::top_to_anchor_bottom(), P::bottom_to_anchor_top(), P::center_to_anchor_top(), window_edge()]
            }
            AnchorKind::Left | AnchorKind::Right | AnchorKind::Start | AnchorKind::End => {
                vec![P::top_to_anchor_top(), P::bottom_to_anchor_bottom(), window_edge()]
            }
            AnchorKind::Custom { y_candidates, .. } => return y_candidates(scope),
        };
        P::y_values_from_candidates(&candidates, scope.anchor_bounds, scope.window_size, scope.menu_size.height)
    }
}

/// Kotlin's identity: the same built-in position, or the same custom one.
impl PartialEq for MenuAnchorPosition {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (AnchorKind::Above, AnchorKind::Above)
            | (AnchorKind::Below, AnchorKind::Below)
            | (AnchorKind::Left, AnchorKind::Left)
            | (AnchorKind::Right, AnchorKind::Right)
            | (AnchorKind::Start, AnchorKind::Start)
            | (AnchorKind::End, AnchorKind::End) => true,
            (AnchorKind::Custom { x_candidates: x1, .. }, AnchorKind::Custom { x_candidates: x2, .. }) => {
                Rc::ptr_eq(x1, x2)
            }
            _ => false,
        }
    }
}

impl fmt::Debug for MenuAnchorPosition {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self.0 {
            AnchorKind::Above => "MenuAnchorPosition.Above",
            AnchorKind::Below => "MenuAnchorPosition.Below",
            AnchorKind::Left => "MenuAnchorPosition.Left",
            AnchorKind::Right => "MenuAnchorPosition.Right",
            AnchorKind::Start => "MenuAnchorPosition.Start",
            AnchorKind::End => "MenuAnchorPosition.End",
            AnchorKind::Custom { .. } => "MenuAnchorPosition.Custom",
        })
    }
}

/// A position provider of a menu that knows where the menu scales from (Compose's interface
/// `DropdownMenuPopupPositionProvider`): the transform origin of the position it last worked out, read as a state.
pub trait DropdownMenuPopupPositionProvider: PopupPositionProvider {
    /// Where the menu scales from, as fractions of its size (Compose's `transformOrigin`).
    fn transform_origin(&self) -> TransformOrigin;
}

/// The shapes of a checkable or selectable item (Compose's `MenuItemShapes`): `shape` unselected,
/// `selected_shape` selected. Equal as their shapes are.
#[derive(Clone, Debug, KotlinProperties)]
pub struct MenuItemShapes {
    pub shape: Arc<dyn Shape>,
    pub selected_shape: Arc<dyn Shape>,
}

/// Shapes of an item (Compose's `MenuItemShapes(shape, selectedShape)`).
///
/// Kotlin: `MenuItemShapes(shape: Shape, selectedShape: Shape)`
pub fn MenuItemShapes(shape: Arc<dyn Shape>, selected_shape: Arc<dyn Shape>) -> MenuItemShapes {
    MenuItemShapes { shape, selected_shape }
}

impl PartialEq for MenuItemShapes {
    fn eq(&self, other: &Self) -> bool {
        *self.shape == *other.shape && *self.selected_shape == *other.selected_shape
    }
}

#[named]
impl MenuItemShapes {
    /// The same with what is given replaced, `None` keeping its own (Compose's `copy`).
    ///
    /// Kotlin: `copy(shape: Shape? = this.shape, selectedShape: Shape? = this.selectedShape)`
    pub fn copy(
        &self,
        #[default(None)] shape: Option<Arc<dyn Shape>>,
        #[default(None)] selected_shape: Option<Arc<dyn Shape>>,
    ) -> MenuItemShapes {
        MenuItemShapes {
            shape: shape.unwrap_or_else(|| self.shape.clone()),
            selected_shape: selected_shape.unwrap_or_else(|| self.selected_shape.clone()),
        }
    }
}

/// The shapes of a [`DropdownMenuGroup`] (Compose's `MenuGroupShapes`): `shape` by default, `inactive_shape` once
/// it has been hovered and isn't any more. Equal as their shapes are.
#[derive(Clone, Debug, KotlinProperties)]
pub struct MenuGroupShapes {
    pub shape: Arc<dyn Shape>,
    pub inactive_shape: Arc<dyn Shape>,
}

/// Shapes of a group (Compose's `MenuGroupShapes(shape, inactiveShape)`).
///
/// Kotlin: `MenuGroupShapes(shape: Shape, inactiveShape: Shape)`
pub fn MenuGroupShapes(shape: Arc<dyn Shape>, inactive_shape: Arc<dyn Shape>) -> MenuGroupShapes {
    MenuGroupShapes { shape, inactive_shape }
}

impl PartialEq for MenuGroupShapes {
    fn eq(&self, other: &Self) -> bool {
        *self.shape == *other.shape && *self.inactive_shape == *other.inactive_shape
    }
}

#[named]
impl MenuGroupShapes {
    /// The same with what is given replaced, `None` keeping its own (Compose's `copy`).
    ///
    /// Kotlin: `copy(shape: Shape? = this.shape, inactiveShape: Shape? = this.inactiveShape)`
    pub fn copy(
        &self,
        #[default(None)] shape: Option<Arc<dyn Shape>>,
        #[default(None)] inactive_shape: Option<Arc<dyn Shape>>,
    ) -> MenuGroupShapes {
        MenuGroupShapes {
            shape: shape.unwrap_or_else(|| self.shape.clone()),
            inactive_shape: inactive_shape.unwrap_or_else(|| self.inactive_shape.clone()),
        }
    }
}

/// `shape` as a rounded corner shape where it is one (Kotlin's `shape is RoundedCornerShape`: a theme's shape is
/// KompozR's [`CornerBasedShape`] enum, its rounded variant one too).
pub(crate) fn as_rounded_corner_shape(shape: &dyn Shape) -> Option<RoundedCornerShape> {
    let any = shape.shape_as_any();
    if let Some(rounded) = any.downcast_ref::<RoundedCornerShape>() {
        return Some(rounded.clone());
    }
    match any.downcast_ref::<CornerBasedShape>() {
        Some(CornerBasedShape::Rounded(rounded)) => Some(rounded.clone()),
        _ => None,
    }
}

/// `shape` as a corner based shape where it is one (Kotlin's `shape is CornerBasedShape`: any of the four corner
/// shapes, or KompozR's enum of them).
pub(crate) fn as_corner_based_shape(shape: &dyn Shape) -> Option<CornerBasedShape> {
    let any = shape.shape_as_any();
    if let Some(shape) = any.downcast_ref::<CornerBasedShape>() {
        return Some(shape.clone());
    }
    if let Some(shape) = any.downcast_ref::<RoundedCornerShape>() {
        return Some(shape.clone().into());
    }
    if let Some(shape) = any.downcast_ref::<CutCornerShape>() {
        return Some(shape.clone().into());
    }
    if let Some(shape) = any.downcast_ref::<AbsoluteRoundedCornerShape>() {
        return Some(shape.clone().into());
    }
    any.downcast_ref::<AbsoluteCutCornerShape>().map(|shape| shape.clone().into())
}

impl MenuItemShapes {
    /// Whether both are rounded corner shapes (Compose's internal `hasRoundedCornerShapes`).
    pub(crate) fn has_rounded_corner_shapes(&self) -> bool {
        as_rounded_corner_shape(&*self.shape).is_some() && as_rounded_corner_shape(&*self.selected_shape).is_some()
    }

    /// Whether both are corner based shapes (Compose's internal `hasCornerBasedShapes`).
    pub(crate) fn has_corner_based_shapes(&self) -> bool {
        as_corner_based_shape(&*self.shape).is_some() && as_corner_based_shape(&*self.selected_shape).is_some()
    }
}

impl MenuGroupShapes {
    /// Whether both are rounded corner shapes (Compose's internal `hasRoundedCornerShapes`).
    pub(crate) fn has_rounded_corner_shapes(&self) -> bool {
        as_rounded_corner_shape(&*self.shape).is_some() && as_rounded_corner_shape(&*self.inactive_shape).is_some()
    }

    /// Whether both are corner based shapes (Compose's internal `hasCornerBasedShapes`).
    pub(crate) fn has_corner_based_shapes(&self) -> bool {
        as_corner_based_shape(&*self.shape).is_some() && as_corner_based_shape(&*self.inactive_shape).is_some()
    }
}

// ---- The menu's content ---------------------------------------------------------------------------------------

/// A menu's surface (Compose's internal `DropdownMenuContent`): scaled from 0.8 and faded in as `expanded_state`
/// goes to expanded (and back as it goes the other way) along the theme's fast spatial and fast effects specs,
/// about `transform_origin`'s origin (read as the layer is drawn: the position provider's state; at their targets
/// in inspection mode); `content` in a column padded 8 dp above and below, as wide as its widest item, scrolled by
/// `scroll_state`, with `modifier`.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub(crate) fn DropdownMenuContent(
    modifier: Modifier,
    expanded_state: MutableTransitionState<bool>,
    transform_origin: Rc<dyn Fn() -> TransformOrigin>,
    scroll_state: ScrollState,
    shape: Arc<dyn Shape>,
    container_color: Color,
    tonal_elevation: Dp,
    shadow_elevation: Dp,
    border: Option<BorderStroke>,
    content: impl Fn() + 'static,
) {
    // Menu open/close animation.
    let transition = update_transition_of_state(expanded_state.clone(), Some("DropDownMenu".to_string()));
    let scale_animation_spec = MotionSchemeKeyTokens::FastSpatial.value::<f32>();
    let alpha_animation_spec = MotionSchemeKeyTokens::FastEffects.value::<f32>();
    let scale = transition.animate_float(
        move |_| scale_animation_spec.clone(),
        "FloatAnimation".to_string(),
        |expanded: &bool| if *expanded { ExpandedScaleTarget } else { ClosedScaleTarget },
    );
    let alpha = transition.animate_float(
        move |_| alpha_animation_spec.clone(),
        "FloatAnimation".to_string(),
        |expanded: &bool| if *expanded { ExpandedAlphaTarget } else { ClosedAlphaTarget },
    );

    let is_inspecting = LocalInspectionMode.current();
    let layer = menu_graphics_layer(is_inspecting, expanded_state, scale, alpha, transform_origin);
    Surface(
        modifier = Modifier.graphics_layer_block(layer),
        shape = shape,
        color = container_color,
        tonal_elevation = tonal_elevation,
        shadow_elevation = shadow_elevation,
        border = border,
        content = move || {
            Column(
                modifier = modifier
                    .padding_hv(vertical = DropdownMenuVerticalPadding)
                    .width_intrinsic(IntrinsicSize::Max)
                    .vertical_scroll(&scroll_state),
                content = content,
            );
        },
    );
}

/// The content of a [`DropdownMenuPopup`] (Compose's internal `DropdownMenuPopupContent`): `content` in a column
/// as wide as its widest child, with `modifier`, scaling and fading as [`DropdownMenuContent`]'s surface does, on
/// no surface.
#[kompozable]
pub(crate) fn DropdownMenuPopupContent(
    modifier: Modifier,
    expanded_state: MutableTransitionState<bool>,
    transform_origin: Rc<dyn Fn() -> TransformOrigin>,
    content: Rc<dyn Fn()>,
) {
    let transition = update_transition_of_state(expanded_state.clone(), Some("DropDownMenu".to_string()));
    let scale_animation_spec = MotionSchemeKeyTokens::FastSpatial.value::<f32>();
    let alpha_animation_spec = MotionSchemeKeyTokens::FastEffects.value::<f32>();
    let scale = transition.animate_float(
        move |_| scale_animation_spec.clone(),
        "FloatAnimation".to_string(),
        |expanded: &bool| if *expanded { ExpandedScaleTarget } else { ClosedScaleTarget },
    );
    let alpha = transition.animate_float(
        move |_| alpha_animation_spec.clone(),
        "FloatAnimation".to_string(),
        |expanded: &bool| if *expanded { ExpandedAlphaTarget } else { ClosedAlphaTarget },
    );
    let is_inspecting = LocalInspectionMode.current();
    let layer = menu_graphics_layer(is_inspecting, expanded_state, scale, alpha, transform_origin);
    Column(
        modifier = modifier.width_intrinsic(IntrinsicSize::Max).graphics_layer_block(layer),
        content = move || content(),
    );
}

/// The graphics layer block of a menu's open and close animation (Compose's `graphicsLayer { … }` of
/// `DropdownMenuContent` and `DropdownMenuPopupContent`): the scale and alpha (their targets while inspecting), the
/// transform origin.
pub(crate) fn menu_graphics_layer(
    is_inspecting: bool,
    expanded_state: MutableTransitionState<bool>,
    scale: kompoz_runtime::State<f32>,
    alpha: kompoz_runtime::State<f32>,
    transform_origin: Rc<dyn Fn() -> TransformOrigin>,
) -> impl Fn(&mut GraphicsLayerScope) + 'static {
    move |l: &mut GraphicsLayerScope| {
        let target = || expanded_state.target_state();
        l.scale_x = if !is_inspecting {
            scale.get()
        } else if target() {
            ExpandedScaleTarget
        } else {
            ClosedScaleTarget
        };
        l.scale_y = if !is_inspecting {
            scale.get()
        } else if target() {
            ExpandedScaleTarget
        } else {
            ClosedScaleTarget
        };
        l.alpha = if !is_inspecting {
            alpha.get()
        } else if target() {
            ExpandedAlphaTarget
        } else {
            ClosedAlphaTarget
        };
        l.transform_origin = transform_origin();
    }
}

/// The content of a checkable, selectable or shaped item (Compose's private `DropdownMenuItemContent(selected, …,
/// containerColor, leadingIconColor, textColor, trailingContentColor, …)`): a selectable surface as wide as the
/// menu, inset 4 dp across (2 dp down too with a supporting text), in its shape for `selected` (morphing between
/// `shapes`' two) and `colors`' container color (fading to it); in it, in the label large style, a row — at least
/// 112 dp wide (at most 280) and 44 dp tall, padded by `content_padding`, its children centered down — of the leading
/// icon (the selected one while selected; coming in across and fading in where there is no unselected one), the text
/// (and supporting text) taking no more than what is left, and the trailing content, each in its color, placed by
/// `horizontal_arrangement` (the default one, Compose's `MenuArrangement`, made again for the parts the item has).
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub(crate) fn SelectableDropdownMenuItemContent(
    selected: bool,
    on_click: Rc<dyn Fn()>,
    text: Rc<dyn Fn()>,
    modifier: Modifier,
    supporting_text: Option<Rc<dyn Fn()>>,
    leading_icon: Option<Rc<dyn Fn()>>,
    selected_leading_icon: Option<Rc<dyn Fn()>>,
    trailing_content: Option<Rc<dyn Fn()>>,
    enabled: bool,
    colors: ItemColors,
    shapes: MenuItemShapes,
    horizontal_arrangement: HorizontalArrangement,
    content_padding: PaddingValues,
    interaction_source: Option<MutableInteractionSource>,
) {
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));

    let expand_and_shrink_spec = MotionSchemeKeyTokens::FastSpatial.value::<IntSize>();
    let fade_in_and_out_spec = MotionSchemeKeyTokens::FastEffects.value::<f32>();
    let morph_spec = MotionSchemeKeyTokens::FastSpatial.value::<f32>();
    let color_animation_spec = MotionSchemeKeyTokens::FastEffects.value::<Color>();

    let animated_container_color =
        animate_color_as_state(colors.container_color, animation_spec = color_animation_spec);
    let item_shape = item_shape_by_interaction(shapes, selected, morph_spec);

    let has_leading_icon = leading_icon.is_some() || selected_leading_icon.is_some();
    let has_trailing_content = trailing_content.is_some();
    let horizontal_arrangement = if is_menu_arrangement(&horizontal_arrangement) {
        MenuDefaults::item_horizontal_arrangement(has_leading_icon, has_trailing_content)
    } else {
        horizontal_arrangement
    };

    let padding = if supporting_text.is_some() {
        DropdownMenuSelectableItemWithSupportTexPadding()
    } else {
        DropdownMenuSelectableItemPadding()
    };
    let label_large = MaterialTheme::typography().label_large;
    SelectableSurface(
        selected,
        move || on_click(),
        modifier = modifier.fill_max_width().padding_values(padding),
        enabled = enabled,
        shape = item_shape,
        color = animated_container_color.get(),
        interaction_source = Some(interaction_source),
        content = move || {
            let (text, supporting_text) = (text.clone(), supporting_text.clone());
            let (leading_icon, selected_leading_icon, trailing_content) =
                (leading_icon.clone(), selected_leading_icon.clone(), trailing_content.clone());
            let (expand_and_shrink_spec, fade_in_and_out_spec) =
                (expand_and_shrink_spec.clone(), fade_in_and_out_spec.clone());
            let (horizontal_arrangement, content_padding) = (horizontal_arrangement.clone(), content_padding.clone());
            ProvideTextStyle(label_large.clone(), move || {
                let modifier = named_args!(Modifier.size_in(
                    min_width = DropdownMenuItemDefaultMinWidth,
                    max_width = DropdownMenuItemDefaultMaxWidth,
                    min_height = SegmentedMenuTokens::Item,
                ))
                .padding_values(content_padding.clone());
                let (text, supporting_text) = (text.clone(), supporting_text.clone());
                let (leading_icon, selected_leading_icon, trailing_content) =
                    (leading_icon.clone(), selected_leading_icon.clone(), trailing_content.clone());
                let (expand_and_shrink_spec, fade_in_and_out_spec) =
                    (expand_and_shrink_spec.clone(), fade_in_and_out_spec.clone());
                Row(
                    modifier = modifier,
                    horizontal_arrangement = horizontal_arrangement.clone(),
                    vertical_alignment = Alignment::CenterVertically,
                    content = move || {
                        if has_leading_icon {
                            let (leading_icon, selected_leading_icon) =
                                (leading_icon.clone(), selected_leading_icon.clone());
                            let (expand_and_shrink_spec, fade_in_and_out_spec) =
                                (expand_and_shrink_spec.clone(), fade_in_and_out_spec.clone());
                            KompozitionLocalProvider(
                                &[LocalContentColor.provides(colors.leading_icon_color)],
                                move || {
                                    let (leading_icon, selected_leading_icon) =
                                        (leading_icon.clone(), selected_leading_icon.clone());
                                    let (expand_and_shrink_spec, fade_in_and_out_spec) =
                                        (expand_and_shrink_spec.clone(), fade_in_and_out_spec.clone());
                                    Box(
                                        content_alignment = Alignment::Center,
                                        content = move || {
                                            LeadingIcon(
                                                selected,
                                                leading_icon.clone(),
                                                selected_leading_icon.clone(),
                                                expand_and_shrink_spec.clone(),
                                                fade_in_and_out_spec.clone(),
                                            );
                                        },
                                    );
                                },
                            );
                        }

                        let (text, supporting_text) = (text.clone(), supporting_text.clone());
                        KompozitionLocalProvider(&[LocalContentColor.provides(colors.text_color)], move || {
                            let (text, supporting_text) = (text.clone(), supporting_text.clone());
                            Box(
                                // (its share of what the icons leave, no more: the arrangement puts the trailing
                                // content at the end)
                                modifier = Modifier.weight_with(1.0, false),
                                content_alignment = Alignment::CenterStart,
                                content = move || {
                                    if let Some(supporting_text) = &supporting_text {
                                        LabelWithSupportingText(supporting_text.clone(), Modifier, text.clone());
                                    } else {
                                        text();
                                    }
                                },
                            );
                        });

                        if let Some(trailing_content) = trailing_content.clone() {
                            KompozitionLocalProvider(
                                &[LocalContentColor.provides(colors.trailing_content_color)],
                                move || {
                                    let trailing_content = trailing_content.clone();
                                    Box(
                                        modifier = Modifier
                                            .default_min_size(min_width = SegmentedMenuTokens::ItemTrailingIconSize),
                                        content_alignment = Alignment::Center,
                                        content = move || trailing_content(),
                                    );
                                },
                            );
                        }
                    },
                );
            });
        },
    );
}

/// The leading icon of a selectable item's content (the body of Compose's leading icon Box in
/// `DropdownMenuItemContent`): with a selected icon only, it comes in across and fades in as the item is selected
/// (and goes as it isn't); with both, the one for `selected`; else the unselected one.
#[kompozable]
fn LeadingIcon(
    selected: bool,
    leading_icon: Option<Rc<dyn Fn()>>,
    selected_leading_icon: Option<Rc<dyn Fn()>>,
    expand_and_shrink_spec: Arc<dyn FiniteAnimationSpec<IntSize>>,
    fade_in_and_out_spec: Arc<dyn FiniteAnimationSpec<f32>>,
) {
    match (selected_leading_icon, leading_icon) {
        (Some(selected_leading_icon), None) => {
            AnimatedVisibility(
                selected,
                // Defines the animation when the icon enters the composition.
                // It expands horizontally and fades in.
                enter = expand_horizontally(animation_spec = expand_and_shrink_spec.clone())
                    + fade_in(animation_spec = fade_in_and_out_spec.clone()),
                // Defines the animation when the icon exits the composition.
                // It shrinks horizontally and fades out.
                exit = shrink_horizontally(animation_spec = expand_and_shrink_spec)
                    + fade_out(animation_spec = fade_in_and_out_spec),
                content = move |_: &AnimatedVisibilityScope| {
                    let icon = selected_leading_icon.clone();
                    WrappedLeadingIcon(move || icon());
                },
            );
        }
        (Some(selected_leading_icon), Some(_)) if selected => {
            WrappedLeadingIcon(move || selected_leading_icon());
        }
        (Some(_), Some(leading_icon)) => {
            WrappedLeadingIcon(move || leading_icon());
        }
        (None, leading_icon) => {
            let leading_icon = leading_icon.expect("a leading icon (hasLeadingIcon)");
            WrappedLeadingIcon(move || leading_icon());
        }
    }
}

/// The content of a standard item (Compose's internal `DropdownMenuItemContent(text, onClick, …)`, the Row one): a
/// row as wide as the menu, at least 112 dp wide (at most 280: what its intrinsic width takes) and 48 dp tall,
/// clicked (unless not `enabled`) with a bounded ripple, its interactions going to `interaction_source`; in it, in
/// the label large style and `content_padding`, the leading icon (at least 24 dp wide), the text taking the rest
/// (12 dp from the icons) and the trailing icon (at least 24 dp wide), each in its color of `colors`.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub(crate) fn DropdownMenuItemContent(
    text: Rc<dyn Fn()>,
    on_click: Rc<dyn Fn()>,
    modifier: Modifier,
    leading_icon: Option<Rc<dyn Fn()>>,
    trailing_icon: Option<Rc<dyn Fn()>>,
    enabled: bool,
    colors: MenuItemColors,
    content_padding: PaddingValues,
    interaction_source: Option<MutableInteractionSource>,
) {
    let label_large = MaterialTheme::typography().label_large;
    Row(
        modifier = modifier
            .clickable_indication_with(
                interaction_source,
                Some(ripple(true, Dp::Unspecified, Color::Unspecified)),
                enabled,
                None,
                None,
                move || on_click(),
            )
            .fill_max_width()
            // Preferred min and max width used during the intrinsic measurement.
            .size_in(
                min_width = DropdownMenuItemDefaultMinWidth,
                max_width = DropdownMenuItemDefaultMaxWidth,
                min_height = MenuListItemContainerHeight,
            )
            .padding_values(content_padding),
        vertical_alignment = Alignment::CenterVertically,
        content = move || {
            let (text, leading_icon, trailing_icon) = (text.clone(), leading_icon.clone(), trailing_icon.clone());
            ProvideTextStyle(label_large.clone(), move || {
                let has_leading_icon = leading_icon.is_some();
                let has_trailing_icon = trailing_icon.is_some();
                if let Some(leading_icon) = leading_icon.clone() {
                    KompozitionLocalProvider(
                        &[LocalContentColor.provides(colors.leading_icon_color_of(enabled))],
                        move || {
                            let leading_icon = leading_icon.clone();
                            Box(
                                modifier = Modifier.default_min_size(min_width = ListTokens::ItemLeadingIconSize),
                                content = move || leading_icon(),
                            );
                        },
                    );
                }
                let text = text.clone();
                KompozitionLocalProvider(&[LocalContentColor.provides(colors.text_color_of(enabled))], move || {
                    let text = text.clone();
                    Box(
                        modifier = Modifier.weight(1.0).padding_sides(
                            start = if has_leading_icon { DropdownMenuItemHorizontalPadding } else { Dp(0.0) },
                            end = if has_trailing_icon { DropdownMenuItemHorizontalPadding } else { Dp(0.0) },
                        ),
                        content = move || text(),
                    );
                });
                if let Some(trailing_icon) = trailing_icon.clone() {
                    KompozitionLocalProvider(
                        &[LocalContentColor.provides(colors.trailing_icon_color_of(enabled))],
                        move || {
                            let trailing_icon = trailing_icon.clone();
                            Box(
                                modifier = Modifier.default_min_size(min_width = ListTokens::ItemTrailingIconSize),
                                content = move || trailing_icon(),
                            );
                        },
                    );
                }
            });
        },
    );
}

/// Where a menu scales from, as fractions of its size (Compose's internal `calculateTransformOrigin`): across, its
/// left edge where it is to the right of its anchor, its right edge where it is to the left, else the middle of
/// where the two overlap; down the same.
pub(crate) fn calculate_transform_origin(anchor_bounds: IntRect, menu_bounds: IntRect) -> TransformOrigin {
    let pivot_x = if menu_bounds.left >= anchor_bounds.right {
        0.0
    } else if menu_bounds.right <= anchor_bounds.left {
        1.0
    } else if menu_bounds.width() == 0 {
        0.0
    } else {
        let intersection_center =
            (anchor_bounds.left.max(menu_bounds.left) + anchor_bounds.right.min(menu_bounds.right)) / 2;
        (intersection_center - menu_bounds.left) as f32 / menu_bounds.width() as f32
    };
    let pivot_y = if menu_bounds.top >= anchor_bounds.bottom {
        0.0
    } else if menu_bounds.bottom <= anchor_bounds.top {
        1.0
    } else if menu_bounds.height() == 0 {
        0.0
    } else {
        let intersection_center =
            (anchor_bounds.top.max(menu_bounds.top) + anchor_bounds.bottom.min(menu_bounds.bottom)) / 2;
        (intersection_center - menu_bounds.top) as f32 / menu_bounds.height() as f32
    };
    TransformOrigin::new(pivot_x, pivot_y)
}

/// A label over its supporting text (Compose's private `LabelWithSupportingText`): `content` in the label large
/// style, `supporting_text` under it in the body medium one.
#[kompozable]
fn LabelWithSupportingText(supporting_text: Rc<dyn Fn()>, modifier: Modifier, content: Rc<dyn Fn()>) {
    let typography = MaterialTheme::typography();
    Column(
        modifier = modifier,
        content = move || {
            let (content, supporting_text) = (content.clone(), supporting_text.clone());
            ProvideTextStyle(typography.label_large.clone(), move || content());
            ProvideTextStyle(typography.body_medium.clone(), move || supporting_text());
        },
    );
}

/// What keys a morphing shape's group: the shapes it morphs between, by their printed form (Compose keys it by the
/// shapes, `key(shape, selectedShape)`; KompozR's shapes aren't `Hash`, equal ones print the same).
pub(crate) fn shapes_key(kind: &str, shapes: &[&Arc<dyn Shape>]) -> u64 {
    let mut hasher = DefaultHasher::new();
    kind.hash(&mut hasher);
    for shape in shapes {
        // (a theme's shape, KompozR's enum, as the shape it holds: equal to it, as in Kotlin)
        match as_corner_based_shape(&***shape) {
            Some(CornerBasedShape::Rounded(s)) => format!("{s:?}"),
            Some(CornerBasedShape::Cut(s)) => format!("{s:?}"),
            Some(CornerBasedShape::AbsoluteRounded(s)) => format!("{s:?}"),
            Some(CornerBasedShape::AbsoluteCut(s)) => format!("{s:?}"),
            None => format!("{shape:?}"),
        }
        .hash(&mut hasher);
    }
    hasher.finish()
}

/// An item's shape for `selected` (Compose's private `shapeByInteraction(shapes: MenuItemShapes, …)`): morphing to it
/// along `animation_spec` where both shapes are rounded (or corner based) ones, else as it is.
#[kompozable]
fn item_shape_by_interaction(
    shapes: MenuItemShapes,
    selected: bool,
    animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
) -> Arc<dyn Shape> {
    let shape = if selected { shapes.selected_shape.clone() } else { shapes.shape.clone() };

    if shapes.has_rounded_corner_shapes() {
        let current = as_rounded_corner_shape(&*shape).expect("a rounded corner shape");
        key(&shapes_key("rounded", &[&shapes.shape, &shapes.selected_shape]), move || {
            remember_animated_shape(current, animation_spec)
        })
    } else if shapes.has_corner_based_shapes() {
        let current = as_corner_based_shape(&*shape).expect("a corner based shape");
        key(&shapes_key("corner based", &[&shapes.shape, &shapes.selected_shape]), move || {
            remember_animated_shape(current, animation_spec)
        })
    } else {
        shape
    }
}

/// A group's shape (Compose's private `shapeByInteraction(shapes: MenuGroupShapes, …)`): its inactive shape once it
/// has been hovered and isn't, else its shape; morphing as [`item_shape_by_interaction`].
#[kompozable]
fn group_shape_by_interaction(
    shapes: MenuGroupShapes,
    has_been_hovered: bool,
    hovered: bool,
    animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
) -> Arc<dyn Shape> {
    let shape = if has_been_hovered && !hovered { shapes.inactive_shape.clone() } else { shapes.shape.clone() };

    if shapes.has_rounded_corner_shapes() {
        let current = as_rounded_corner_shape(&*shape).expect("a rounded corner shape");
        key(&shapes_key("rounded", &[&shapes.shape, &shapes.inactive_shape]), move || {
            remember_animated_shape(current, animation_spec)
        })
    } else if shapes.has_corner_based_shapes() {
        let current = as_corner_based_shape(&*shape).expect("a corner based shape");
        key(&shapes_key("corner based", &[&shapes.shape, &shapes.inactive_shape]), move || {
            remember_animated_shape(current, animation_spec)
        })
    } else {
        shape
    }
}

/// A leading icon's box (Compose's private `WrappedLeadingIcon`): at least the icon's 20 dp wide (its gap to the
/// text is the item's arrangement's since 1.6).
#[kompozable]
fn WrappedLeadingIcon(content: impl Fn() + 'static) {
    Box(modifier = Modifier.default_min_size(min_width = SegmentedMenuTokens::ItemLeadingIconSize), content = content);
}

/// An item's arrangement (Compose's internal class `MenuArrangement`): the first child (the leading icon, or the
/// text without one) at the start, the second after it `leading_spacing` on (or, without a leading icon but with a
/// trailing one, at the end), the third at the end; mirrored right to left. Its `spacing`, what intrinsic sizes
/// count, is the mean of its two.
pub(crate) fn menu_arrangement(
    leading_spacing: Dp,
    trailing_spacing: Dp,
    has_leading_icon: bool,
    has_trailing_icon: bool,
) -> HorizontalArrangement {
    let spacing = Dp((leading_spacing.0 + trailing_spacing.0) / 2.0);
    HorizontalArrangement::horizontal(spacing, move |density, total_size, sizes, layout_direction, out_positions| {
        if sizes.is_empty() {
            return;
        }
        let spacing1_px = density.round_to_px(leading_spacing);
        for (index, &size) in sizes.iter().enumerate() {
            let current_x = match index {
                0 => 0,
                1 if has_leading_icon => sizes[0] + spacing1_px,
                1 if has_trailing_icon => total_size - size,
                2 => total_size - size,
                _ => 0,
            };
            out_positions[index] =
                if layout_direction == LayoutDirection::Ltr { current_x } else { total_size - current_x - size };
        }
    })
}

kompoz_runtime::tls::thread_local! {
    /// The menu arrangements made, by their spacing's bits and two flags: Compose makes a new `MenuArrangement`
    /// each time, compared by its class (`is MenuArrangement`); KompozR's custom arrangements are equal only to
    /// themselves, so each is made once — a Row keeps its measure policy while its arrangement stays the same — and
    /// "is a menu arrangement" is "is one of these".
    static MENU_ARRANGEMENTS: std::cell::RefCell<Vec<((u32, bool, bool), HorizontalArrangement)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The menu arrangement of `spacing` both ways (Compose's `MenuArrangement(spacing, hasLeadingIcon,
/// hasTrailingIcon)`), made once.
pub(crate) fn cached_menu_arrangement(
    spacing: Dp,
    has_leading_icon: bool,
    has_trailing_icon: bool,
) -> HorizontalArrangement {
    let key = (spacing.0.to_bits(), has_leading_icon, has_trailing_icon);
    MENU_ARRANGEMENTS.with(|all| {
        if let Some((_, arrangement)) = all.borrow().iter().find(|(k, _)| *k == key) {
            return arrangement.clone();
        }
        let arrangement = menu_arrangement(spacing, spacing, has_leading_icon, has_trailing_icon);
        all.borrow_mut().push((key, arrangement.clone()));
        arrangement
    })
}

/// Kotlin's `horizontalArrangement is MenuArrangement`.
pub(crate) fn is_menu_arrangement(arrangement: &HorizontalArrangement) -> bool {
    MENU_ARRANGEMENTS.with(|all| all.borrow().iter().any(|(_, a)| a == arrangement))
}

// Size defaults.
/// The space a menu keeps from the top and bottom of the window (Compose's internal `MenuVerticalMargin`).
pub(crate) const MenuVerticalMargin: Dp = Dp(48.0);
/// The space a menu keeps from the sides of the window (Compose's internal `MenuHorizontalMargin`).
pub(crate) const MenuHorizontalMargin: Dp = Dp(8.0);
const MenuListItemContainerHeight: Dp = Dp(48.0);
pub(crate) const DropdownMenuItemHorizontalPadding: Dp = Dp(12.0);
pub(crate) const DropdownMenuGroupVerticalPadding: Dp = Dp(2.0);

fn DropdownMenuSelectableItemPadding() -> PaddingValues {
    PaddingValues::hv(Dp(4.0), Dp(0.0))
}
fn DropdownMenuSelectableItemWithSupportTexPadding() -> PaddingValues {
    PaddingValues::hv(Dp(4.0), Dp(2.0))
}

pub(crate) const DropdownMenuVerticalPadding: Dp = Dp(8.0);
pub(crate) const DropdownMenuItemDefaultMinWidth: Dp = Dp(112.0);
pub(crate) const DropdownMenuItemDefaultMaxWidth: Dp = Dp(280.0);

pub(crate) const DropdownMenuGroupDefaultMinHeight: Dp = Dp(32.0);

// Menu open/close animation.
pub(crate) const ExpandedScaleTarget: f32 = 1.0;
pub(crate) const ClosedScaleTarget: f32 = 0.8;
pub(crate) const ExpandedAlphaTarget: f32 = 1.0;
pub(crate) const ClosedAlphaTarget: f32 = 0.0;

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_graphics::{Density, RectangleShape};

    #[test]
    fn menus_scale_from_where_they_meet_their_anchor() {
        let anchor = IntRect::new(100, 100, 200, 140);
        // Below and to the right: its top left corner.
        let origin = calculate_transform_origin(anchor, IntRect::new(200, 140, 300, 240));
        assert_eq!(origin, TransformOrigin::new(0.0, 0.0));
        // Above and to the left: its bottom right corner.
        assert_eq!(calculate_transform_origin(anchor, IntRect::new(0, 0, 100, 100)), TransformOrigin::new(1.0, 1.0));
        // Overlapping across: the middle of the overlap (100 to 200 with 100 to 212: 150, 50 of 112 in).
        let origin = calculate_transform_origin(anchor, IntRect::new(100, 140, 212, 300));
        assert!((origin.pivot_fraction_x - 50.0 / 112.0).abs() < 1e-6 && origin.pivot_fraction_y == 0.0);
        // Overlapping down too (a menu over its anchor): the middle of that overlap.
        let origin = calculate_transform_origin(anchor, IntRect::new(150, 120, 250, 220));
        assert_eq!(origin, TransformOrigin::new(25.0 / 100.0, 10.0 / 100.0));
        // Empty bounds overlapping: the start.
        let origin = calculate_transform_origin(anchor, IntRect::new(150, 120, 150, 120));
        assert_eq!(origin, TransformOrigin::new(0.0, 0.0));
    }

    #[test]
    fn shapes_are_rounded_or_corner_based_as_kotlins_subclasses() {
        let rounded = RoundedCornerShape::new(Dp(8.0), Dp(8.0), Dp(8.0), Dp(8.0));
        assert_eq!(as_rounded_corner_shape(&rounded), Some(rounded.clone()));
        let themed: CornerBasedShape = rounded.clone().into();
        assert_eq!(as_rounded_corner_shape(&themed), Some(rounded.clone()));
        let cut = CutCornerShape::new(Dp(4.0), Dp(4.0), Dp(4.0), Dp(4.0));
        assert_eq!(as_rounded_corner_shape(&cut), None);
        assert_eq!(as_corner_based_shape(&cut), Some(cut.clone().into()));
        assert_eq!(as_corner_based_shape(&themed), Some(themed.clone()));
        assert_eq!(as_corner_based_shape(&RectangleShape), None);
        let shapes = MenuItemShapes(Arc::new(rounded.clone()), Arc::new(themed));
        assert!(shapes.has_rounded_corner_shapes() && shapes.has_corner_based_shapes());
        let shapes = MenuItemShapes(Arc::new(rounded), Arc::new(cut.clone()));
        assert!(!shapes.has_rounded_corner_shapes() && shapes.has_corner_based_shapes());
        let groups = MenuGroupShapes(Arc::new(RectangleShape), Arc::new(cut));
        assert!(!groups.has_rounded_corner_shapes() && !groups.has_corner_based_shapes());
    }

    #[test]
    fn item_colors_by_enabled_and_selected() {
        let c = |v: u32| Color::from_argb(0xFF000000 | v);
        let colors =
            SelectableMenuItemColors(c(1), c(7), c(2), c(3), c(4), c(8), c(5), c(6), c(9), c(12), c(10), c(11));
        let all = |enabled, selected| {
            let i = ItemColors::selectable(&colors, enabled, selected);
            [i.text_color, i.leading_icon_color, i.trailing_content_color, i.container_color]
        };
        assert_eq!(all(true, false), [c(1), c(2), c(3), c(7)]);
        assert_eq!(all(true, true), [c(9), c(10), c(11), c(12)]);
        assert_eq!(all(false, true), [c(4), c(5), c(6), c(8)]);
        assert_eq!(all(false, false), [c(4), c(5), c(6), c(8)]);
        // A standard item's colors know no selection; its deprecated selected getters are the unselected ones.
        let standard = MenuItemColors(c(1), c(2), c(3), c(4), c(5), c(6));
        assert_eq!(standard.container_color, Color::Transparent);
        assert_eq!([standard.text_color_of(false), standard.container_color_of(true)], [c(4), Color::Transparent]);
        #[allow(deprecated)]
        let selected = [standard.selected_text_color(), standard.selected_trailing_content_color()];
        assert_eq!(selected, [c(1), c(3)]);
    }

    #[test]
    fn a_menu_arrangement_puts_the_trailing_content_at_the_end() {
        let density = Density { density: 1.0, font_scale: 1.0 };
        let mut out = [0; 3];
        let all = cached_menu_arrangement(Dp(8.0), true, true);
        all.arrange(&density, 200, &[20, 50, 24], LayoutDirection::Ltr, &mut out);
        assert_eq!(out, [0, 28, 176]);
        all.arrange(&density, 200, &[20, 50, 24], LayoutDirection::Rtl, &mut out);
        assert_eq!(out, [180, 122, 0]);
        // No leading icon: the text at the start, the trailing content at the end.
        let mut out = [0; 2];
        cached_menu_arrangement(Dp(8.0), false, true).arrange(&density, 200, &[50, 24], LayoutDirection::Ltr, &mut out);
        assert_eq!(out, [0, 176]);
        assert_eq!(all.spacing(), Dp(8.0));
        // Made once, and known as a menu arrangement; another arrangement isn't one.
        assert!(cached_menu_arrangement(Dp(8.0), true, true) == all && is_menu_arrangement(&all));
        assert!(!is_menu_arrangement(&HorizontalArrangement::spaced_by(Dp(8.0))));
        let mean = menu_arrangement(Dp(8.0), Dp(12.0), true, true);
        assert_eq!(mean.spacing(), Dp(10.0));
    }
}
