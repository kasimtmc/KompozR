//! Material Expressive's toggle buttons, as Compose's ToggleButton.kt (material3 1.6): the [`ToggleButton`]
//! (filled: the surface container unchecked, primary checked), the [`ElevatedToggleButton`], the
//! [`FilledTonalToggleButton`] and the [`OutlinedToggleButton`] — a toggleable surface, a checkbox to accessibility,
//! of a size ([`ToggleButtonSize`]: extra small to extra large) giving its least height, its icon's size and
//! spacing, its label's style, its padding and its shapes; an icon before its label where given; its colors
//! following `checked` ([`ToggleButtonColors`]), its shadow its interactions ([`ToggleButtonElevation`]), its border
//! easing in and out, and its shape morphing between [`ToggleButtonShapes`]' as it is pressed and checked (corner by
//! corner where all three are corner based, along the theme's fast spatial spec). Each kind has its defaults object
//! ([`ToggleButtonDefaults`], [`ElevatedToggleButtonDefaults`], [`FilledTonalToggleButtonDefaults`],
//! [`OutlinedToggleButtonDefaults`]). 1.6 renamed the tonal one (`TonalToggleButton` to `FilledTonalToggleButton`)
//! and the colors functions (`toggleButtonColors()` and the others to each defaults object's `colors()`), removed
//! the public `shapes(…)`, `roundShape`, `squareShape` and the per-size shape values, and made `ContentPadding`
//! private.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/ToggleButton.kt` (Copyright 2024 The Android Open
//! Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use crate::button::{ButtonDefaults, ButtonElevation, corner_based_shape_of, rounded_corner_shape_of};
use crate::color_scheme::ColorScheme;
use crate::internal::animated_shape::remember_animated_shape;
use crate::internal::provide_content_color_text_style::ProvideContentColorTextStyle;
use crate::material_theme::MaterialTheme;
use crate::precision_pointer::should_use_precision_pointer_component_sizing_state;
use crate::shapes::Shapes;
use crate::surface::ToggleableSurface;
use crate::tokens::{
    ButtonLargeTokens, ButtonMediumTokens, ButtonSmallTokens, ButtonXLargeTokens, ButtonXSmallTokens,
    ElevatedButtonTokens, FilledButtonTokens, FilledTonalButtonTokens, MotionSchemeKeyTokens, OutlinedButtonTokens,
    TonalButtonTokens,
};
use kompoz_animation::{FiniteAnimationSpec, animate_color_as_state, animate_dp_as_state};
use kompoz_foundation::interaction::InteractionSource;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{BorderStroke, Color, Dp, Shape, SolidColor};
use kompoz_runtime::{KotlinProperties, State, key, kompozable, named, named_args, remember, remember_keyed};
use kompoz_ui::semantics::Role;
use kompoz_ui::{Alignment, Modifier};
use std::cell::RefCell;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

// ---- The toggle buttons ----------------------------------------------------------------------------------------

/// A toggle button (Compose's `ToggleButton`): a button switching between its unchecked and checked colors as
/// `checked` says, `on_checked_change` called with the other state when clicked. `button_size` gives its least
/// height and, for that height, its icon's size and spacing ([`ButtonDefaults::icon_size_for`],
/// [`ButtonDefaults::icon_spacing_for`]) and its label's style ([`ButtonDefaults::text_style_for`]); `icon`, where
/// given, sits before `content` in a box of that size (its min constraints passed on), the spacing after it. Its
/// shape morphs between `shapes`' — the pressed one while pressed, the checked one while checked, else its shape —
/// corner by corner along the theme's fast spatial spec where all three are corner based (rounded ones as rounded),
/// else switching between them. The content sits in a row, centered both ways, padded by `content_padding`, in
/// `colors`' content color; the surface casts `elevation`'s shadow (none without one) under `border`, whose width
/// eases along the fast spatial spec and whose color along the default effects (a solid one; another brush is
/// kept), gone at no width; it is a checkbox to accessibility. Where not `enabled` it takes no input and shows
/// `colors`' disabled ones.
///
/// Kotlin: `ToggleButton(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn ToggleButton(
    checked: bool,
    on_checked_change: impl Fn(bool) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(ToggleButtonDefaults::size)] button_size: ToggleButtonSize,
    #[default(true)] enabled: bool,
    #[default(None)] icon: Option<Rc<dyn Fn()>>,
    #[default(ToggleButtonDefaults.shapes_for_size(*button_size))] shapes: ToggleButtonShapes,
    #[default(ToggleButtonDefaults.colors())] colors: ToggleButtonColors,
    #[default(Some(ToggleButtonDefaults.elevation()))] elevation: Option<ToggleButtonElevation>,
    #[default(None)] border: Option<BorderStroke>,
    #[default(named_args!(ToggleButtonDefaults.content_padding_for_size(*button_size, has_start_icon = icon.is_some())))]
    content_padding: PaddingValues,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    content: impl Fn() + 'static,
) {
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));
    // TODO Load the motionScheme tokens from the component tokens file
    let default_animation_spec = MotionSchemeKeyTokens::FastSpatial.value::<f32>();
    let pressed = interaction_source.collect_is_pressed_as_state().value();
    let container_color = colors.container_color_for(enabled, checked);
    let content_color = colors.content_color_for(enabled, checked);
    let shadow_elevation = match elevation {
        Some(elevation) => elevation.shadow_elevation(enabled, &interaction_source.as_interaction_source()).value(),
        None => Dp(0.0),
    };
    let button_shape = shape_by_interaction(shapes, pressed, checked, default_animation_spec);
    let animated_border = animate_border_stroke_as_state(border);
    let icon_size = ButtonDefaults.icon_size_for(button_size.height());
    let icon_spacing = ButtonDefaults.icon_spacing_for(button_size.height());
    let text_style = ButtonDefaults.text_style_for(button_size.height());

    let content = Rc::new(content);
    ToggleableSurface(
        checked,
        on_checked_change,
        modifier = modifier.semantics(|s| s.set_role(Role::Checkbox)),
        enabled = enabled,
        shape = button_shape,
        color = container_color,
        content_color = Some(content_color),
        shadow_elevation = shadow_elevation,
        border = animated_border,
        interaction_source = Some(interaction_source),
        content = move || {
            let (content, content_padding, icon) = (content.clone(), content_padding.clone(), icon.clone());
            ProvideContentColorTextStyle(content_color, text_style.clone(), move || {
                let (content, icon) = (content.clone(), icon.clone());
                Row(
                    modifier = Modifier
                        .default_min_size_with(Dp::Unspecified, button_size.height())
                        .padding_values(content_padding.clone()),
                    horizontal_arrangement = Arrangement::Center,
                    vertical_alignment = Alignment::CenterVertically,
                    content = move || {
                        if let Some(icon) = icon.clone() {
                            Box(
                                modifier = Modifier.size(icon_size),
                                content_alignment = Alignment::Center,
                                propagate_min_constraints = true,
                                content = move || icon(),
                            );
                            Spacer(Modifier.width(icon_spacing));
                        }
                        content();
                    },
                );
            });
        },
    );
}

/// An elevated toggle button (Compose's `ElevatedToggleButton`, high emphasis: only where it must stand apart from a
/// patterned container): a [`ToggleButton`] of [`ElevatedToggleButtonDefaults::colors`] (the surface container low
/// unchecked) casting [`ElevatedToggleButtonDefaults::elevation`]'s shadow.
///
/// Kotlin: `ElevatedToggleButton(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn ElevatedToggleButton(
    checked: bool,
    on_checked_change: impl Fn(bool) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(ElevatedToggleButtonDefaults::size)] button_size: ToggleButtonSize,
    #[default(true)] enabled: bool,
    #[default(None)] icon: Option<Rc<dyn Fn()>>,
    #[default(ElevatedToggleButtonDefaults.shapes_for_size(*button_size))] shapes: ToggleButtonShapes,
    #[default(ElevatedToggleButtonDefaults.colors())] colors: ToggleButtonColors,
    #[default(Some(ElevatedToggleButtonDefaults.elevation()))] elevation: Option<ToggleButtonElevation>,
    #[default(None)] border: Option<BorderStroke>,
    #[default(named_args!(ElevatedToggleButtonDefaults.content_padding_for_size(*button_size, has_start_icon = icon.is_some())))]
    content_padding: PaddingValues,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    content: impl Fn() + 'static,
) {
    ToggleButton(
        checked,
        on_checked_change,
        modifier = modifier,
        button_size = button_size,
        enabled = enabled,
        icon = icon,
        shapes = shapes,
        colors = colors,
        elevation = elevation,
        border = border,
        content_padding = content_padding,
        interaction_source = interaction_source,
        content = content,
    );
}

/// A filled tonal toggle button (Compose's `FilledTonalToggleButton`, 1.6's name of the tonal one; between the filled
/// and the outlined in emphasis): a [`ToggleButton`] of [`FilledTonalToggleButtonDefaults::colors`] (the secondary
/// container unchecked, secondary checked) with [`FilledTonalToggleButtonDefaults::elevation`].
///
/// Kotlin: `FilledTonalToggleButton(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn FilledTonalToggleButton(
    checked: bool,
    on_checked_change: impl Fn(bool) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(FilledTonalToggleButtonDefaults::size)] button_size: ToggleButtonSize,
    #[default(true)] enabled: bool,
    #[default(None)] icon: Option<Rc<dyn Fn()>>,
    #[default(FilledTonalToggleButtonDefaults.shapes_for_size(*button_size))] shapes: ToggleButtonShapes,
    #[default(FilledTonalToggleButtonDefaults.colors())] colors: ToggleButtonColors,
    #[default(Some(FilledTonalToggleButtonDefaults.elevation()))] elevation: Option<ToggleButtonElevation>,
    #[default(None)] border: Option<BorderStroke>,
    #[default(named_args!(FilledTonalToggleButtonDefaults.content_padding_for_size(*button_size, has_start_icon = icon.is_some())))]
    content_padding: PaddingValues,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    content: impl Fn() + 'static,
) {
    ToggleButton(
        checked,
        on_checked_change,
        modifier = modifier,
        button_size = button_size,
        enabled = enabled,
        icon = icon,
        shapes = shapes,
        colors = colors,
        elevation = elevation,
        border = border,
        content_padding = content_padding,
        interaction_source = interaction_source,
        content = content,
    );
}

/// An outlined toggle button (Compose's `OutlinedToggleButton`, medium emphasis): a [`ToggleButton`] of
/// [`OutlinedToggleButtonDefaults::colors`] (transparent unchecked, the inverse surface checked), without a shadow,
/// outlined while unchecked ([`OutlinedToggleButtonDefaults::border`]: the outline eases out as it is checked).
///
/// Kotlin: `OutlinedToggleButton(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn OutlinedToggleButton(
    checked: bool,
    on_checked_change: impl Fn(bool) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(OutlinedToggleButtonDefaults::size)] button_size: ToggleButtonSize,
    #[default(true)] enabled: bool,
    #[default(None)] icon: Option<Rc<dyn Fn()>>,
    #[default(OutlinedToggleButtonDefaults.shapes_for_size(*button_size))] shapes: ToggleButtonShapes,
    #[default(OutlinedToggleButtonDefaults.colors())] colors: ToggleButtonColors,
    #[default(None)] elevation: Option<ToggleButtonElevation>,
    #[default(OutlinedToggleButtonDefaults.border(*enabled, *checked))] border: Option<BorderStroke>,
    #[default(named_args!(OutlinedToggleButtonDefaults.content_padding_for_size(*button_size, has_start_icon = icon.is_some())))]
    content_padding: PaddingValues,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    content: impl Fn() + 'static,
) {
    ToggleButton(
        checked,
        on_checked_change,
        modifier = modifier,
        button_size = button_size,
        enabled = enabled,
        icon = icon,
        shapes = shapes,
        colors = colors,
        elevation = elevation,
        border = border,
        content_padding = content_padding,
        interaction_source = interaction_source,
        content = content,
    );
}

// ---- ToggleButtonSize ------------------------------------------------------------------------------------------

/// A toggle button's size (Compose's value class `ToggleButtonSize`, made only by its constants): its least height,
/// from which the icon's size and spacing, the label's style, the padding and the shapes follow.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ToggleButtonSize {
    height: Dp,
}

impl ToggleButtonSize {
    /// The extra small size, 32 dp (Compose's `ToggleButtonSize.ExtraSmall`).
    pub const ExtraSmall: ToggleButtonSize = ToggleButtonSize { height: ButtonDefaults::ExtraSmallContainerHeight };
    /// The small size, 40 dp, the default (Compose's `ToggleButtonSize.Small`).
    pub const Small: ToggleButtonSize = ToggleButtonSize { height: ButtonSmallTokens::ContainerHeight };
    /// The medium size, 56 dp (Compose's `ToggleButtonSize.Medium`).
    pub const Medium: ToggleButtonSize = ToggleButtonSize { height: ButtonDefaults::MediumContainerHeight };
    /// The large size, 96 dp (Compose's `ToggleButtonSize.Large`).
    pub const Large: ToggleButtonSize = ToggleButtonSize { height: ButtonDefaults::LargeContainerHeight };
    /// The extra large size, 136 dp (Compose's `ToggleButtonSize.ExtraLarge`).
    pub const ExtraLarge: ToggleButtonSize = ToggleButtonSize { height: ButtonDefaults::ExtraLargeContainerHeight };

    /// The least height of a toggle button of this size (Compose's `height`).
    ///
    /// Kotlin: `height: Dp`
    pub fn height(&self) -> Dp {
        self.height
    }
}

// ---- ToggleButtonDefaults --------------------------------------------------------------------------------------

/// The toggle buttons' defaults (Compose's `ToggleButtonDefaults`): the size, heights, icon size and spacing, the
/// padding of each size ([`ToggleButtonDefaults::content_padding_for`]), the elevation, the shapes (each size's:
/// [`ToggleButtonDefaults::shapes_for`]) and the colors. Plain values are associated consts; what Compose reads in
/// composition or computes from arguments are methods of the value (`ToggleButtonDefaults.colors()`).
#[derive(Clone, Copy, Debug)]
pub struct ToggleButtonDefaults;

/// Whether components take their precision pointer sizes (Compose's `shouldUsePrecisionPointerComponentSizing.value`).
fn precision_pointer() -> bool {
    should_use_precision_pointer_component_sizing_state().value()
}

impl ToggleButtonDefaults {
    /// A toggle button's default size, the small one (Compose's `size`).
    pub const size: ToggleButtonSize = ToggleButtonSize::Small;

    /// A toggle button's least height, the small button's 40 dp (Compose's `MinHeight`).
    pub const MinHeight: Dp = ButtonSmallTokens::ContainerHeight;

    const ToggleButtonStartPadding: Dp = ButtonSmallTokens::LeadingSpace;
    const ToggleButtonEndPadding: Dp = ButtonSmallTokens::TrailingSpace;

    /// The space between a toggle button's icon and its text, 8 dp (Compose's `IconSpacing`).
    pub const IconSpacing: Dp = ButtonSmallTokens::IconLabelSpace;

    /// The size of a toggle button's icon, 20 dp (Compose's `IconSize`).
    pub const IconSize: Dp = ButtonSmallTokens::IconSize;

    /// [`content_padding_for`](Self::content_padding_for)'s body, for the other kinds' defaults too.
    fn content_padding(button_height: Dp, has_start_icon: bool, has_end_icon: bool) -> PaddingValues {
        let small_height = Self::MinHeight;
        let medium_height = ButtonDefaults::MediumContainerHeight;
        let large_height = ButtonDefaults::LargeContainerHeight;
        let x_large_height = ButtonDefaults::ExtraLargeContainerHeight;
        if button_height < small_height {
            Self::ExtraSmallContentPadding()
        } else if button_height < medium_height {
            Self::get_small_content_padding(has_start_icon, has_end_icon)
        } else if button_height < large_height {
            Self::get_medium_content_padding(has_start_icon, has_end_icon)
        } else if button_height < x_large_height {
            Self::get_large_content_padding(has_start_icon, has_end_icon)
        } else {
            Self::ExtraLargeContentPadding()
        }
    }

    // (Compose's private paddings; ContentPadding, made private in 1.6, isn't read by anything in Compose)
    fn ExtraSmallContentPadding() -> PaddingValues {
        PaddingValues::new(Dp(12.0), Dp(6.0), Dp(12.0), Dp(6.0))
    }
    fn get_medium_content_padding(has_leading_icon: bool, has_trailing_icon: bool) -> PaddingValues {
        PaddingValues::new(
            if has_leading_icon { Self::IconMediumLeadingPadding } else { Self::MediumLeadingPadding },
            Self::MediumVerticalPadding,
            if has_trailing_icon { Self::IconMediumTrailingPadding } else { Self::MediumTrailingPadding },
            Self::MediumVerticalPadding,
        )
    }
    fn get_large_content_padding(has_leading_icon: bool, has_trailing_icon: bool) -> PaddingValues {
        PaddingValues::new(
            if has_leading_icon { Self::IconLargeLeadingPadding } else { Self::LargeLeadingPadding },
            Self::LargeVerticalPadding,
            if has_trailing_icon { Self::IconLargeTrailingPadding } else { Self::LargeTrailingPadding },
            Self::LargeVerticalPadding,
        )
    }
    fn ExtraLargeContentPadding() -> PaddingValues {
        PaddingValues::new(ButtonXLargeTokens::LeadingSpace, Dp(48.0), ButtonXLargeTokens::TrailingSpace, Dp(48.0))
    }
    fn get_small_content_padding(has_start_icon: bool, has_end_icon: bool) -> PaddingValues {
        PaddingValues::new(
            if has_start_icon { Self::icon_small_horizontal_padding() } else { Self::ToggleButtonStartPadding },
            Self::small_vertical_padding(),
            if has_end_icon { Self::icon_small_horizontal_padding() } else { Self::ToggleButtonEndPadding },
            Self::small_vertical_padding(),
        )
    }
    fn small_vertical_padding() -> Dp {
        if precision_pointer() { Dp(8.0) } else { Dp(10.0) }
    }
    fn icon_small_horizontal_padding() -> Dp {
        if precision_pointer() { Dp(12.0) } else { Self::ToggleButtonStartPadding }
    }
    const MediumLeadingPadding: Dp = ButtonMediumTokens::LeadingSpace;
    const MediumTrailingPadding: Dp = ButtonMediumTokens::TrailingSpace;
    const MediumVerticalPadding: Dp = Dp(16.0);
    const IconMediumLeadingPadding: Dp = ButtonMediumTokens::LeadingSpace;
    const IconMediumTrailingPadding: Dp = ButtonMediumTokens::TrailingSpace;
    const LargeVerticalPadding: Dp = Dp(32.0);
    const LargeLeadingPadding: Dp = ButtonLargeTokens::LeadingSpace;
    const LargeTrailingPadding: Dp = ButtonLargeTokens::TrailingSpace;
    const IconLargeLeadingPadding: Dp = ButtonLargeTokens::LeadingSpace;
    const IconLargeTrailingPadding: Dp = ButtonLargeTokens::TrailingSpace;

    /// A toggle button's shape at rest, round ends (Compose's `shape`).
    pub fn shape() -> Arc<dyn Shape> {
        ButtonSmallTokens::ContainerShapeRound.value()
    }

    /// A pressed toggle button's shape, the theme's small corners (Compose's `pressedShape`, the small button's
    /// pressed shape since 1.6).
    pub fn pressed_shape() -> Arc<dyn Shape> {
        ButtonSmallTokens::PressedContainerShape.value()
    }

    /// A checked toggle button's shape, the theme's medium corners (Compose's `checkedShape`).
    pub fn checked_shape() -> Arc<dyn Shape> {
        ButtonSmallTokens::SelectedContainerShapeSquare.value()
    }

    // (Compose's internal per-size shapes)
    fn extra_small_pressed_shape() -> Arc<dyn Shape> {
        ButtonXSmallTokens::PressedContainerShape.value()
    }
    fn medium_pressed_shape() -> Arc<dyn Shape> {
        ButtonMediumTokens::PressedContainerShape.value()
    }
    fn large_pressed_shape() -> Arc<dyn Shape> {
        ButtonLargeTokens::PressedContainerShape.value()
    }
    fn extra_large_pressed_shape() -> Arc<dyn Shape> {
        ButtonXLargeTokens::PressedContainerShape.value()
    }
    fn extra_small_checked_shape() -> Arc<dyn Shape> {
        ButtonXSmallTokens::ContainerShapeSquare.value()
    }
    fn medium_checked_shape() -> Arc<dyn Shape> {
        ButtonMediumTokens::ContainerShapeSquare.value()
    }
    fn large_checked_shape() -> Arc<dyn Shape> {
        ButtonLargeTokens::ContainerShapeSquare.value()
    }
    fn extra_large_checked_shape() -> Arc<dyn Shape> {
        ButtonXLargeTokens::ContainerShapeSquare.value()
    }

    /// A theme's default toggle button shapes: round, the small button's pressed shape pressed, the medium corners
    /// checked (Compose's internal `Shapes.defaultToggleButtonShapes`; its per-instance cache isn't kept, as the color
    /// schemes' aren't).
    pub(crate) fn default_toggle_button_shapes(shapes: &Shapes) -> ToggleButtonShapes {
        ToggleButtonShapes::new(
            shapes.from_token(ButtonSmallTokens::ContainerShapeRound),
            shapes.from_token(ButtonSmallTokens::PressedContainerShape),
            shapes.from_token(ButtonSmallTokens::SelectedContainerShapeSquare),
        )
    }

    /// A toggle button's colors in `scheme` (Compose's internal `ColorScheme.defaultToggleButtonColors`): the
    /// surface container under the surface variant's text unchecked, primary under its text checked; disabled, the
    /// surface's text at 10% under it at 38%.
    pub(crate) fn default_toggle_button_colors(scheme: &ColorScheme) -> ToggleButtonColors {
        ToggleButtonColors::new(
            scheme.from_token(FilledButtonTokens::UnselectedContainerColor),
            scheme.from_token(FilledButtonTokens::UnselectedPressedLabelTextColor),
            named_args!(
                scheme
                    .from_token(FilledButtonTokens::DisabledContainerColor)
                    .copy(alpha = FilledButtonTokens::DisabledContainerOpacity)
            ),
            named_args!(
                scheme
                    .from_token(FilledButtonTokens::DisabledLabelTextColor)
                    .copy(alpha = FilledButtonTokens::DisabledLabelTextOpacity)
            ),
            scheme.from_token(FilledButtonTokens::SelectedContainerColor),
            scheme.from_token(FilledButtonTokens::SelectedPressedLabelTextColor),
        )
    }
}

#[named]
impl ToggleButtonDefaults {
    /// The padding of a toggle button `button_height` tall (Compose's `contentPaddingFor(buttonHeight, hasStartIcon,
    /// hasEndIcon)`): the extra small, small, medium, large or extra large one by the size it is at least, the small
    /// to large ones other at an end with an icon (the small one only with the precision pointer sizing).
    ///
    /// Kotlin: `contentPaddingFor(buttonHeight: Dp, hasStartIcon: Boolean = false, hasEndIcon: Boolean = false): PaddingValues`
    pub fn content_padding_for(
        &self,
        button_height: Dp,
        #[default(false)] has_start_icon: bool,
        #[default(false)] has_end_icon: bool,
    ) -> PaddingValues {
        Self::content_padding(button_height, has_start_icon, has_end_icon)
    }

    /// The padding of a toggle button of `button_size` (Compose's `contentPaddingFor(buttonSize, hasStartIcon,
    /// hasEndIcon)`): [`content_padding_for`](Self::content_padding_for) of its height.
    ///
    /// Kotlin: `contentPaddingFor(buttonSize: ToggleButtonSize, hasStartIcon: Boolean = false, hasEndIcon: Boolean = false): PaddingValues`
    pub fn content_padding_for_size(
        &self,
        button_size: ToggleButtonSize,
        #[default(false)] has_start_icon: bool,
        #[default(false)] has_end_icon: bool,
    ) -> PaddingValues {
        Self::content_padding(button_size.height(), has_start_icon, has_end_icon)
    }

    /// A toggle button's elevation (Compose's `elevation`): the filled button's, flat, 1 dp hovered.
    pub fn elevation(
        &self,
        #[default(FilledButtonTokens::ContainerElevation)] default_elevation: Dp,
        #[default(FilledButtonTokens::PressedContainerElevation)] pressed_elevation: Dp,
        #[default(FilledButtonTokens::FocusedContainerElevation)] focused_elevation: Dp,
        #[default(FilledButtonTokens::HoveredContainerElevation)] hovered_elevation: Dp,
        #[default(FilledButtonTokens::DisabledContainerElevation)] disabled_elevation: Dp,
    ) -> ToggleButtonElevation {
        ToggleButtonElevation::new(
            default_elevation,
            pressed_elevation,
            focused_elevation,
            hovered_elevation,
            disabled_elevation,
        )
    }

    /// A toggle button's colors, each given one other than unspecified in place of the theme's (Compose's `colors()`
    /// and `colors(containerColor, contentColor, disabledContainerColor, disabledContentColor,
    /// checkedContainerColor, checkedContentColor)`, 1.6's names of `toggleButtonColors`).
    pub fn colors(
        &self,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] content_color: Color,
        #[default(Color::Unspecified)] disabled_container_color: Color,
        #[default(Color::Unspecified)] disabled_content_color: Color,
        #[default(Color::Unspecified)] checked_container_color: Color,
        #[default(Color::Unspecified)] checked_content_color: Color,
    ) -> ToggleButtonColors {
        named_args!(Self::default_toggle_button_colors(&MaterialTheme::color_scheme()).copy(
            container_color = container_color,
            content_color = content_color,
            disabled_container_color = disabled_container_color,
            disabled_content_color = disabled_content_color,
            checked_container_color = checked_container_color,
            checked_content_color = checked_content_color,
        ))
    }

    /// The shapes of a toggle button `button_height` tall (Compose's `shapesFor(buttonHeight)`): round, pressed and
    /// checked in the corners of the nearest of the extra small to extra large sizes (the small size's the theme's
    /// default ones).
    ///
    /// Kotlin: `shapesFor(buttonHeight: Dp): ToggleButtonShapes`
    pub fn shapes_for(&self, button_height: Dp) -> ToggleButtonShapes {
        let x_small_height = ButtonDefaults::ExtraSmallContainerHeight;
        let small_height = ButtonDefaults::MinHeight();
        let medium_height = ButtonDefaults::MediumContainerHeight;
        let large_height = ButtonDefaults::LargeContainerHeight;
        let x_large_height = ButtonDefaults::ExtraLargeContainerHeight;
        let defaults = Self::default_toggle_button_shapes(&MaterialTheme::shapes());
        if button_height <= (x_small_height + small_height) / 2.0 {
            named_args!(defaults.copy(
                shape = Some(Self::shape()),
                pressed_shape = Some(Self::extra_small_pressed_shape()),
                checked_shape = Some(Self::extra_small_checked_shape()),
            ))
        } else if button_height <= (small_height + medium_height) / 2.0 {
            defaults
        } else if button_height <= (medium_height + large_height) / 2.0 {
            named_args!(defaults.copy(
                shape = Some(Self::shape()),
                pressed_shape = Some(Self::medium_pressed_shape()),
                checked_shape = Some(Self::medium_checked_shape()),
            ))
        } else if button_height <= (large_height + x_large_height) / 2.0 {
            named_args!(defaults.copy(
                shape = Some(Self::shape()),
                pressed_shape = Some(Self::large_pressed_shape()),
                checked_shape = Some(Self::large_checked_shape()),
            ))
        } else {
            named_args!(defaults.copy(
                shape = Some(Self::shape()),
                pressed_shape = Some(Self::extra_large_pressed_shape()),
                checked_shape = Some(Self::extra_large_checked_shape()),
            ))
        }
    }

    /// The shapes of a toggle button of `button_size` (Compose's `shapesFor(buttonSize)`): [`Self::shapes_for`] of
    /// its height.
    ///
    /// Kotlin: `shapesFor(buttonSize: ToggleButtonSize): ToggleButtonShapes`
    pub fn shapes_for_size(&self, button_size: ToggleButtonSize) -> ToggleButtonShapes {
        self.shapes_for(button_size.height())
    }
}

// ---- ElevatedToggleButtonDefaults -------------------------------------------------------------------------

/// The elevated toggle buttons' defaults (Compose's `ElevatedToggleButtonDefaults`, new in 1.6): the toggle buttons' size, heights, icon
/// size and spacing, paddings and shapes ([`ToggleButtonDefaults`]'), and its own colors, elevation.
#[derive(Clone, Copy, Debug)]
pub struct ElevatedToggleButtonDefaults;

impl ElevatedToggleButtonDefaults {
    /// An elevated toggle button's default size, the small one (Compose's `size`).
    pub const size: ToggleButtonSize = ToggleButtonDefaults::size;

    /// An elevated toggle button's least height, 40 dp (Compose's `MinHeight`).
    pub const MinHeight: Dp = ToggleButtonDefaults::MinHeight;

    /// The space between an elevated toggle button's icon and its text, 8 dp (Compose's `IconSpacing`).
    pub const IconSpacing: Dp = ToggleButtonDefaults::IconSpacing;

    /// The size of an elevated toggle button's icon, 20 dp (Compose's `IconSize`).
    pub const IconSize: Dp = ToggleButtonDefaults::IconSize;

    /// An elevated toggle button's shape at rest (Compose's `shape`): [`ToggleButtonDefaults::shape`].
    pub fn shape() -> Arc<dyn Shape> {
        ToggleButtonDefaults::shape()
    }

    /// A pressed elevated toggle button's shape (Compose's `pressedShape`): [`ToggleButtonDefaults::pressed_shape`].
    pub fn pressed_shape() -> Arc<dyn Shape> {
        ToggleButtonDefaults::pressed_shape()
    }

    /// A checked elevated toggle button's shape (Compose's `checkedShape`): [`ToggleButtonDefaults::checked_shape`].
    pub fn checked_shape() -> Arc<dyn Shape> {
        ToggleButtonDefaults::checked_shape()
    }

    /// An elevated toggle button's colors in `scheme` (Compose's internal `ColorScheme.defaultElevatedToggleButtonColors`):
    /// the surface container low under primary text unchecked, primary checked.
    pub(crate) fn default_elevated_toggle_button_colors(scheme: &ColorScheme) -> ToggleButtonColors {
        ToggleButtonColors::new(
            scheme.from_token(ElevatedButtonTokens::UnselectedContainerColor),
            scheme.from_token(ElevatedButtonTokens::UnselectedPressedLabelTextColor),
            named_args!(
                scheme
                    .from_token(ElevatedButtonTokens::DisabledContainerColor)
                    .copy(alpha = ElevatedButtonTokens::DisabledContainerOpacity)
            ),
            named_args!(
                scheme
                    .from_token(ElevatedButtonTokens::DisabledLabelTextColor)
                    .copy(alpha = ElevatedButtonTokens::DisabledLabelTextOpacity)
            ),
            scheme.from_token(ElevatedButtonTokens::SelectedContainerColor),
            scheme.from_token(ElevatedButtonTokens::SelectedPressedLabelTextColor),
        )
    }
}

#[named]
impl ElevatedToggleButtonDefaults {
    /// The padding of an elevated toggle button `button_height` tall (Compose's `contentPaddingFor(buttonHeight,
    /// hasStartIcon, hasEndIcon)`): [`ToggleButtonDefaults::content_padding_for`]'s.
    ///
    /// Kotlin: `contentPaddingFor(buttonHeight: Dp, hasStartIcon: Boolean = false, hasEndIcon: Boolean = false): PaddingValues`
    pub fn content_padding_for(
        &self,
        button_height: Dp,
        #[default(false)] has_start_icon: bool,
        #[default(false)] has_end_icon: bool,
    ) -> PaddingValues {
        ToggleButtonDefaults::content_padding(button_height, has_start_icon, has_end_icon)
    }

    /// The padding of an elevated toggle button of `button_size` (Compose's `contentPaddingFor(buttonSize,
    /// hasStartIcon, hasEndIcon)`): [`ToggleButtonDefaults::content_padding_for_size`]'s.
    ///
    /// Kotlin: `contentPaddingFor(buttonSize: ToggleButtonSize, hasStartIcon: Boolean = false, hasEndIcon: Boolean = false): PaddingValues`
    pub fn content_padding_for_size(
        &self,
        button_size: ToggleButtonSize,
        #[default(false)] has_start_icon: bool,
        #[default(false)] has_end_icon: bool,
    ) -> PaddingValues {
        ToggleButtonDefaults::content_padding(button_size.height(), has_start_icon, has_end_icon)
    }

    /// The shapes of an elevated toggle button `button_height` tall (Compose's `shapesFor(buttonHeight)`):
    /// [`ToggleButtonDefaults::shapes_for`]'.
    ///
    /// Kotlin: `shapesFor(buttonHeight: Dp): ToggleButtonShapes`
    pub fn shapes_for(&self, button_height: Dp) -> ToggleButtonShapes {
        ToggleButtonDefaults.shapes_for(button_height)
    }

    /// The shapes of an elevated toggle button of `button_size` (Compose's `shapesFor(buttonSize)`):
    /// [`ToggleButtonDefaults::shapes_for_size`]'.
    ///
    /// Kotlin: `shapesFor(buttonSize: ToggleButtonSize): ToggleButtonShapes`
    pub fn shapes_for_size(&self, button_size: ToggleButtonSize) -> ToggleButtonShapes {
        ToggleButtonDefaults.shapes_for_size(button_size)
    }

    /// An elevated toggle button's colors, each given one other than unspecified in place of the theme's (Compose's
    /// `colors()` and `colors(containerColor, contentColor, disabledContainerColor, disabledContentColor,
    /// checkedContainerColor, checkedContentColor)`, 1.6's names of `elevatedToggleButtonColors`).
    pub fn colors(
        &self,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] content_color: Color,
        #[default(Color::Unspecified)] disabled_container_color: Color,
        #[default(Color::Unspecified)] disabled_content_color: Color,
        #[default(Color::Unspecified)] checked_container_color: Color,
        #[default(Color::Unspecified)] checked_content_color: Color,
    ) -> ToggleButtonColors {
        named_args!(Self::default_elevated_toggle_button_colors(&MaterialTheme::color_scheme()).copy(
            container_color = container_color,
            content_color = content_color,
            disabled_container_color = disabled_container_color,
            disabled_content_color = disabled_content_color,
            checked_container_color = checked_container_color,
            checked_content_color = checked_content_color,
        ))
    }

    /// An elevated toggle button's elevation (Compose's `elevation`): the elevated button's, 1 dp, 3 hovered, none disabled.
    pub fn elevation(
        &self,
        #[default(ElevatedButtonTokens::ContainerElevation)] default_elevation: Dp,
        #[default(ElevatedButtonTokens::PressedContainerElevation)] pressed_elevation: Dp,
        #[default(ElevatedButtonTokens::FocusedContainerElevation)] focused_elevation: Dp,
        #[default(ElevatedButtonTokens::HoveredContainerElevation)] hovered_elevation: Dp,
        #[default(ElevatedButtonTokens::DisabledContainerElevation)] disabled_elevation: Dp,
    ) -> ToggleButtonElevation {
        ToggleButtonElevation::new(
            default_elevation,
            pressed_elevation,
            focused_elevation,
            hovered_elevation,
            disabled_elevation,
        )
    }
}

// ---- FilledTonalToggleButtonDefaults ----------------------------------------------------------------------

/// The filled tonal toggle buttons' defaults (Compose's `FilledTonalToggleButtonDefaults`, new in 1.6): the toggle buttons' size, heights, icon
/// size and spacing, paddings and shapes ([`ToggleButtonDefaults`]'), and its own colors, elevation.
#[derive(Clone, Copy, Debug)]
pub struct FilledTonalToggleButtonDefaults;

impl FilledTonalToggleButtonDefaults {
    /// A filled tonal toggle button's default size, the small one (Compose's `size`).
    pub const size: ToggleButtonSize = ToggleButtonDefaults::size;

    /// A filled tonal toggle button's least height, 40 dp (Compose's `MinHeight`).
    pub const MinHeight: Dp = ToggleButtonDefaults::MinHeight;

    /// The space between a filled tonal toggle button's icon and its text, 8 dp (Compose's `IconSpacing`).
    pub const IconSpacing: Dp = ToggleButtonDefaults::IconSpacing;

    /// The size of a filled tonal toggle button's icon, 20 dp (Compose's `IconSize`).
    pub const IconSize: Dp = ToggleButtonDefaults::IconSize;

    /// A filled tonal toggle button's shape at rest (Compose's `shape`): [`ToggleButtonDefaults::shape`].
    pub fn shape() -> Arc<dyn Shape> {
        ToggleButtonDefaults::shape()
    }

    /// A pressed filled tonal toggle button's shape (Compose's `pressedShape`): [`ToggleButtonDefaults::pressed_shape`].
    pub fn pressed_shape() -> Arc<dyn Shape> {
        ToggleButtonDefaults::pressed_shape()
    }

    /// A checked filled tonal toggle button's shape (Compose's `checkedShape`): [`ToggleButtonDefaults::checked_shape`].
    pub fn checked_shape() -> Arc<dyn Shape> {
        ToggleButtonDefaults::checked_shape()
    }

    /// A filled tonal toggle button's colors in `scheme` (Compose's internal `ColorScheme.defaultFilledTonalToggleButtonColors`):
    /// the secondary container unchecked, secondary checked.
    pub(crate) fn default_filled_tonal_toggle_button_colors(scheme: &ColorScheme) -> ToggleButtonColors {
        ToggleButtonColors::new(
            scheme.from_token(TonalButtonTokens::UnselectedContainerColor),
            scheme.from_token(TonalButtonTokens::UnselectedLabelTextColor),
            named_args!(
                scheme
                    .from_token(TonalButtonTokens::DisabledContainerColor)
                    .copy(alpha = TonalButtonTokens::DisabledContainerOpacity)
            ),
            named_args!(
                scheme
                    .from_token(TonalButtonTokens::DisabledLabelTextColor)
                    .copy(alpha = TonalButtonTokens::DisabledLabelTextOpacity)
            ),
            scheme.from_token(TonalButtonTokens::SelectedContainerColor),
            scheme.from_token(TonalButtonTokens::SelectedLabelTextColor),
        )
    }
}

#[named]
impl FilledTonalToggleButtonDefaults {
    /// The padding of a filled tonal toggle button `button_height` tall (Compose's `contentPaddingFor(buttonHeight,
    /// hasStartIcon, hasEndIcon)`): [`ToggleButtonDefaults::content_padding_for`]'s.
    ///
    /// Kotlin: `contentPaddingFor(buttonHeight: Dp, hasStartIcon: Boolean = false, hasEndIcon: Boolean = false): PaddingValues`
    pub fn content_padding_for(
        &self,
        button_height: Dp,
        #[default(false)] has_start_icon: bool,
        #[default(false)] has_end_icon: bool,
    ) -> PaddingValues {
        ToggleButtonDefaults::content_padding(button_height, has_start_icon, has_end_icon)
    }

    /// The padding of a filled tonal toggle button of `button_size` (Compose's `contentPaddingFor(buttonSize,
    /// hasStartIcon, hasEndIcon)`): [`ToggleButtonDefaults::content_padding_for_size`]'s.
    ///
    /// Kotlin: `contentPaddingFor(buttonSize: ToggleButtonSize, hasStartIcon: Boolean = false, hasEndIcon: Boolean = false): PaddingValues`
    pub fn content_padding_for_size(
        &self,
        button_size: ToggleButtonSize,
        #[default(false)] has_start_icon: bool,
        #[default(false)] has_end_icon: bool,
    ) -> PaddingValues {
        ToggleButtonDefaults::content_padding(button_size.height(), has_start_icon, has_end_icon)
    }

    /// The shapes of a filled tonal toggle button `button_height` tall (Compose's `shapesFor(buttonHeight)`):
    /// [`ToggleButtonDefaults::shapes_for`]'.
    ///
    /// Kotlin: `shapesFor(buttonHeight: Dp): ToggleButtonShapes`
    pub fn shapes_for(&self, button_height: Dp) -> ToggleButtonShapes {
        ToggleButtonDefaults.shapes_for(button_height)
    }

    /// The shapes of a filled tonal toggle button of `button_size` (Compose's `shapesFor(buttonSize)`):
    /// [`ToggleButtonDefaults::shapes_for_size`]'.
    ///
    /// Kotlin: `shapesFor(buttonSize: ToggleButtonSize): ToggleButtonShapes`
    pub fn shapes_for_size(&self, button_size: ToggleButtonSize) -> ToggleButtonShapes {
        ToggleButtonDefaults.shapes_for_size(button_size)
    }

    /// A filled tonal toggle button's colors, each given one other than unspecified in place of the theme's (Compose's
    /// `colors()` and `colors(containerColor, contentColor, disabledContainerColor, disabledContentColor,
    /// checkedContainerColor, checkedContentColor)`, 1.6's names of `tonalToggleButtonColors`).
    pub fn colors(
        &self,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] content_color: Color,
        #[default(Color::Unspecified)] disabled_container_color: Color,
        #[default(Color::Unspecified)] disabled_content_color: Color,
        #[default(Color::Unspecified)] checked_container_color: Color,
        #[default(Color::Unspecified)] checked_content_color: Color,
    ) -> ToggleButtonColors {
        named_args!(Self::default_filled_tonal_toggle_button_colors(&MaterialTheme::color_scheme()).copy(
            container_color = container_color,
            content_color = content_color,
            disabled_container_color = disabled_container_color,
            disabled_content_color = disabled_content_color,
            checked_container_color = checked_container_color,
            checked_content_color = checked_content_color,
        ))
    }

    /// A filled tonal toggle button's elevation (Compose's `elevation`): the filled tonal button's, flat, 1 dp hovered.
    pub fn elevation(
        &self,
        #[default(FilledTonalButtonTokens::ContainerElevation)] default_elevation: Dp,
        #[default(FilledTonalButtonTokens::PressedContainerElevation)] pressed_elevation: Dp,
        #[default(FilledTonalButtonTokens::FocusContainerElevation)] focused_elevation: Dp,
        #[default(FilledTonalButtonTokens::HoverContainerElevation)] hovered_elevation: Dp,
        #[default(Dp(0.0))] disabled_elevation: Dp,
    ) -> ToggleButtonElevation {
        ToggleButtonElevation::new(
            default_elevation,
            pressed_elevation,
            focused_elevation,
            hovered_elevation,
            disabled_elevation,
        )
    }
}

// ---- OutlinedToggleButtonDefaults -------------------------------------------------------------------------

/// The outlined toggle buttons' defaults (Compose's `OutlinedToggleButtonDefaults`, new in 1.6): the toggle buttons' size, heights, icon
/// size and spacing, paddings and shapes ([`ToggleButtonDefaults`]'), and its own colors and border.
#[derive(Clone, Copy, Debug)]
pub struct OutlinedToggleButtonDefaults;

impl OutlinedToggleButtonDefaults {
    /// An outlined toggle button's default size, the small one (Compose's `size`).
    pub const size: ToggleButtonSize = ToggleButtonDefaults::size;

    /// An outlined toggle button's least height, 40 dp (Compose's `MinHeight`).
    pub const MinHeight: Dp = ToggleButtonDefaults::MinHeight;

    /// The space between an outlined toggle button's icon and its text, 8 dp (Compose's `IconSpacing`).
    pub const IconSpacing: Dp = ToggleButtonDefaults::IconSpacing;

    /// The size of an outlined toggle button's icon, 20 dp (Compose's `IconSize`).
    pub const IconSize: Dp = ToggleButtonDefaults::IconSize;

    /// An outlined toggle button's shape at rest (Compose's `shape`): [`ToggleButtonDefaults::shape`].
    pub fn shape() -> Arc<dyn Shape> {
        ToggleButtonDefaults::shape()
    }

    /// A pressed outlined toggle button's shape (Compose's `pressedShape`): [`ToggleButtonDefaults::pressed_shape`].
    pub fn pressed_shape() -> Arc<dyn Shape> {
        ToggleButtonDefaults::pressed_shape()
    }

    /// A checked outlined toggle button's shape (Compose's `checkedShape`): [`ToggleButtonDefaults::checked_shape`].
    pub fn checked_shape() -> Arc<dyn Shape> {
        ToggleButtonDefaults::checked_shape()
    }

    /// An outlined toggle button's colors in `scheme` (Compose's internal `ColorScheme.defaultOutlinedToggleButtonColors`):
    /// transparent unchecked, the inverse surface checked.
    pub(crate) fn default_outlined_toggle_button_colors(scheme: &ColorScheme) -> ToggleButtonColors {
        ToggleButtonColors::new(
            Color::Transparent,
            scheme.from_token(OutlinedButtonTokens::UnselectedLabelTextColor),
            named_args!(
                scheme
                    .from_token(OutlinedButtonTokens::DisabledOutlineColor)
                    .copy(alpha = OutlinedButtonTokens::DisabledContainerOpacity)
            ),
            named_args!(
                scheme
                    .from_token(OutlinedButtonTokens::DisabledLabelTextColor)
                    .copy(alpha = OutlinedButtonTokens::DisabledLabelTextOpacity)
            ),
            scheme.from_token(OutlinedButtonTokens::SelectedContainerColor),
            scheme.from_token(OutlinedButtonTokens::SelectedLabelTextColor),
        )
    }
}

#[named]
impl OutlinedToggleButtonDefaults {
    /// The padding of an outlined toggle button `button_height` tall (Compose's `contentPaddingFor(buttonHeight,
    /// hasStartIcon, hasEndIcon)`): [`ToggleButtonDefaults::content_padding_for`]'s.
    ///
    /// Kotlin: `contentPaddingFor(buttonHeight: Dp, hasStartIcon: Boolean = false, hasEndIcon: Boolean = false): PaddingValues`
    pub fn content_padding_for(
        &self,
        button_height: Dp,
        #[default(false)] has_start_icon: bool,
        #[default(false)] has_end_icon: bool,
    ) -> PaddingValues {
        ToggleButtonDefaults::content_padding(button_height, has_start_icon, has_end_icon)
    }

    /// The padding of an outlined toggle button of `button_size` (Compose's `contentPaddingFor(buttonSize,
    /// hasStartIcon, hasEndIcon)`): [`ToggleButtonDefaults::content_padding_for_size`]'s.
    ///
    /// Kotlin: `contentPaddingFor(buttonSize: ToggleButtonSize, hasStartIcon: Boolean = false, hasEndIcon: Boolean = false): PaddingValues`
    pub fn content_padding_for_size(
        &self,
        button_size: ToggleButtonSize,
        #[default(false)] has_start_icon: bool,
        #[default(false)] has_end_icon: bool,
    ) -> PaddingValues {
        ToggleButtonDefaults::content_padding(button_size.height(), has_start_icon, has_end_icon)
    }

    /// The shapes of an outlined toggle button `button_height` tall (Compose's `shapesFor(buttonHeight)`):
    /// [`ToggleButtonDefaults::shapes_for`]'.
    ///
    /// Kotlin: `shapesFor(buttonHeight: Dp): ToggleButtonShapes`
    pub fn shapes_for(&self, button_height: Dp) -> ToggleButtonShapes {
        ToggleButtonDefaults.shapes_for(button_height)
    }

    /// The shapes of an outlined toggle button of `button_size` (Compose's `shapesFor(buttonSize)`):
    /// [`ToggleButtonDefaults::shapes_for_size`]'.
    ///
    /// Kotlin: `shapesFor(buttonSize: ToggleButtonSize): ToggleButtonShapes`
    pub fn shapes_for_size(&self, button_size: ToggleButtonSize) -> ToggleButtonShapes {
        ToggleButtonDefaults.shapes_for_size(button_size)
    }

    /// An outlined toggle button's colors, each given one other than unspecified in place of the theme's (Compose's
    /// `colors()` and `colors(containerColor, contentColor, disabledContainerColor, disabledContentColor,
    /// checkedContainerColor, checkedContentColor)`, 1.6's names of `outlinedToggleButtonColors`).
    pub fn colors(
        &self,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] content_color: Color,
        #[default(Color::Unspecified)] disabled_container_color: Color,
        #[default(Color::Unspecified)] disabled_content_color: Color,
        #[default(Color::Unspecified)] checked_container_color: Color,
        #[default(Color::Unspecified)] checked_content_color: Color,
    ) -> ToggleButtonColors {
        named_args!(Self::default_outlined_toggle_button_colors(&MaterialTheme::color_scheme()).copy(
            container_color = container_color,
            content_color = content_color,
            disabled_container_color = disabled_container_color,
            disabled_content_color = disabled_content_color,
            checked_container_color = checked_container_color,
            checked_content_color = checked_content_color,
        ))
    }

    /// An outlined toggle button's border (Compose's `border(enabled, checked)`): none while checked, else
    /// [`ButtonDefaults::outlined_button_border`] (`enabled` or not).
    pub fn border(&self, enabled: bool, checked: bool) -> Option<BorderStroke> {
        if checked { None } else { Some(named_args!(ButtonDefaults.outlined_button_border(enabled = enabled))) }
    }
}

// ---- ToggleButtonElevation -------------------------------------------------------------------------------------

/// A toggle button's elevation in its states (Compose's `ToggleButtonElevation`, new in 1.6, of the buttons'
/// animation): its shadow animates between them as it is pressed, hovered or focused, and snaps to the disabled one.
/// Made by the defaults objects' `elevation` functions; equal by its elevations.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ToggleButtonElevation {
    // (the same five elevations and animation as a button's: Compose's class repeats ButtonElevation's body, kept
    // once here)
    elevation: ButtonElevation,
}

impl ToggleButtonElevation {
    /// Compose's internal constructor.
    pub(crate) fn new(
        default_elevation: Dp,
        pressed_elevation: Dp,
        focused_elevation: Dp,
        hovered_elevation: Dp,
        disabled_elevation: Dp,
    ) -> ToggleButtonElevation {
        ToggleButtonElevation {
            elevation: ButtonElevation::new(
                default_elevation,
                pressed_elevation,
                focused_elevation,
                hovered_elevation,
                disabled_elevation,
            ),
        }
    }

    /// The shadow's elevation as state (Compose's internal composable `shadowElevation`): the disabled one where
    /// not `enabled`, else that of the last of `interaction_source`'s interactions going on (a press, a hover, a
    /// focus), or the default one, animated to as Material's elevations animate.
    #[track_caller]
    pub(crate) fn shadow_elevation(&self, enabled: bool, interaction_source: &InteractionSource) -> State<Dp> {
        self.elevation.shadow_elevation(enabled, interaction_source)
    }
}

// ---- ToggleButtonColors ----------------------------------------------------------------------------------------

/// A toggle button's colors (Compose's `ToggleButtonColors`): its container's and its content's, unchecked,
/// disabled and checked. Equal by its colors.
#[derive(Clone, Copy, PartialEq, Debug, KotlinProperties)]
pub struct ToggleButtonColors {
    /// The container's color, unchecked.
    pub container_color: Color,
    /// The content's color, unchecked.
    pub content_color: Color,
    /// The container's color, disabled.
    pub disabled_container_color: Color,
    /// The content's color, disabled.
    pub disabled_content_color: Color,
    /// The container's color, checked.
    pub checked_container_color: Color,
    /// The content's color, checked.
    pub checked_content_color: Color,
}

impl ToggleButtonColors {
    /// Kotlin: `ToggleButtonColors(containerColor: Color, contentColor: Color, disabledContainerColor: Color, disabledContentColor: Color, checkedContainerColor: Color, checkedContentColor: Color)`
    pub fn new(
        container_color: Color,
        content_color: Color,
        disabled_container_color: Color,
        disabled_content_color: Color,
        checked_container_color: Color,
        checked_content_color: Color,
    ) -> ToggleButtonColors {
        ToggleButtonColors {
            container_color,
            content_color,
            disabled_container_color,
            disabled_content_color,
            checked_container_color,
            checked_content_color,
        }
    }

    /// The container's color (Compose's internal `containerColor(enabled, checked)`): the checked one where
    /// enabled and checked, the unchecked one where enabled, else the disabled one.
    pub(crate) fn container_color_for(&self, enabled: bool, checked: bool) -> Color {
        if enabled && checked {
            self.checked_container_color
        } else if enabled {
            self.container_color
        } else {
            self.disabled_container_color
        }
    }

    /// The content's color (Compose's internal `contentColor(enabled, checked)`), as
    /// [`Self::container_color_for`] picks.
    pub(crate) fn content_color_for(&self, enabled: bool, checked: bool) -> Color {
        if enabled && checked {
            self.checked_content_color
        } else if enabled {
            self.content_color
        } else {
            self.disabled_content_color
        }
    }
}

#[named]
impl ToggleButtonColors {
    /// The same with the colors given (Compose's `copy`): an unspecified one keeps its own.
    pub fn copy(
        &self,
        #[default(self.container_color)] container_color: Color,
        #[default(self.content_color)] content_color: Color,
        #[default(self.disabled_container_color)] disabled_container_color: Color,
        #[default(self.disabled_content_color)] disabled_content_color: Color,
        #[default(self.checked_container_color)] checked_container_color: Color,
        #[default(self.checked_content_color)] checked_content_color: Color,
    ) -> ToggleButtonColors {
        ToggleButtonColors::new(
            container_color.take_or_else(|| self.container_color),
            content_color.take_or_else(|| self.content_color),
            disabled_container_color.take_or_else(|| self.disabled_container_color),
            disabled_content_color.take_or_else(|| self.disabled_content_color),
            checked_container_color.take_or_else(|| self.checked_container_color),
            checked_content_color.take_or_else(|| self.checked_content_color),
        )
    }
}

// ---- ToggleButtonShapes ----------------------------------------------------------------------------------------

/// The shapes a toggle button morphs between (Compose's Expressive `ToggleButtonShapes`): its `shape` at rest,
/// its `pressed_shape` while pressed and its `checked_shape` while checked. Equal where all three are.
#[derive(Clone, Debug, KotlinProperties)]
pub struct ToggleButtonShapes {
    /// The shape at rest, unchecked.
    pub shape: Arc<dyn Shape>,
    /// The shape while pressed.
    pub pressed_shape: Arc<dyn Shape>,
    /// The shape while checked.
    pub checked_shape: Arc<dyn Shape>,
}

impl ToggleButtonShapes {
    /// Kotlin: `ToggleButtonShapes(shape: Shape, pressedShape: Shape, checkedShape: Shape)`
    pub fn new(
        shape: Arc<dyn Shape>,
        pressed_shape: Arc<dyn Shape>,
        checked_shape: Arc<dyn Shape>,
    ) -> ToggleButtonShapes {
        ToggleButtonShapes { shape, pressed_shape, checked_shape }
    }

    /// Whether all three are rounded corner shapes (Compose's internal `ToggleButtonShapes.hasRoundedCornerShapes`;
    /// ButtonGroup and SplitButton ask it too).
    pub(crate) fn has_rounded_corner_shapes(&self) -> bool {
        rounded_corner_shape_of(&*self.shape).is_some()
            && rounded_corner_shape_of(&*self.pressed_shape).is_some()
            && rounded_corner_shape_of(&*self.checked_shape).is_some()
    }

    /// Whether all three are corner based shapes (Compose's internal `ToggleButtonShapes.hasCornerBasedShapes`).
    pub(crate) fn has_corner_based_shapes(&self) -> bool {
        corner_based_shape_of(&*self.shape).is_some()
            && corner_based_shape_of(&*self.pressed_shape).is_some()
            && corner_based_shape_of(&*self.checked_shape).is_some()
    }
}

#[named]
impl ToggleButtonShapes {
    /// The same with the shapes given (Compose's `copy(shape, pressedShape, checkedShape)`: `None` keeps its own).
    pub fn copy(
        &self,
        #[default(None)] shape: Option<Arc<dyn Shape>>,
        #[default(None)] pressed_shape: Option<Arc<dyn Shape>>,
        #[default(None)] checked_shape: Option<Arc<dyn Shape>>,
    ) -> ToggleButtonShapes {
        ToggleButtonShapes::new(
            shape.unwrap_or_else(|| self.shape.clone()),
            pressed_shape.unwrap_or_else(|| self.pressed_shape.clone()),
            checked_shape.unwrap_or_else(|| self.checked_shape.clone()),
        )
    }
}

impl PartialEq for ToggleButtonShapes {
    fn eq(&self, other: &Self) -> bool {
        *self.shape == *other.shape
            && *self.pressed_shape == *other.pressed_shape
            && *self.checked_shape == *other.checked_shape
    }
}

/// Compose's `hashCode`: the shapes', each as its `Debug` says (shapes of the same corners alike).
impl Hash for ToggleButtonShapes {
    fn hash<H: Hasher>(&self, state: &mut H) {
        struct Writer<'h, H: Hasher>(&'h mut H);
        impl<H: Hasher> fmt::Write for Writer<'_, H> {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                self.0.write(s.as_bytes());
                Ok(())
            }
        }
        for shape in [&self.shape, &self.pressed_shape, &self.checked_shape] {
            let _ = fmt::write(&mut Writer(state), format_args!("{shape:?}"));
        }
    }
}

// ---- Shape morphing --------------------------------------------------------------------------------------------

/// The shape of a toggle button now (Compose's private `shapeByInteraction(shapes, pressed, checked,
/// animationSpec)`): the pressed one while `pressed`, else the checked one while `checked`, else its shape —
/// morphing corner by corner along `animation_spec` where all three are corner based (rounded ones as rounded), a
/// state of its own for each `shapes` (Compose's `key(shapes)`); else switched.
#[kompozable]
fn shape_by_interaction(
    shapes: ToggleButtonShapes,
    pressed: bool,
    checked: bool,
    animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
) -> Arc<dyn Shape> {
    let shape = if pressed {
        shapes.pressed_shape.clone()
    } else if checked {
        shapes.checked_shape.clone()
    } else {
        shapes.shape.clone()
    };
    // (Compose's `key(shapes)` compares the shapes by `equals`: an identity of each run of equal shapes here)
    let seen = remember(|| Rc::new(RefCell::new((shapes.clone(), 0u64))));
    let generation = {
        let mut seen = seen.borrow_mut();
        if seen.0 != shapes {
            *seen = (shapes.clone(), seen.1 + 1);
        }
        seen.1
    };
    if shapes.has_rounded_corner_shapes() {
        let rounded = rounded_corner_shape_of(&*shape).expect("a rounded corner shape");
        key(&generation, || remember_animated_shape(rounded, animation_spec))
    } else if shapes.has_corner_based_shapes() {
        let corner_based = corner_based_shape_of(&*shape).expect("a corner based shape");
        key(&generation, || remember_animated_shape(corner_based, animation_spec))
    } else {
        shape
    }
}

/// The border eased (Compose's private `animateBorderStrokeAsState`): its width along the theme's fast spatial spec
/// (none: 0), its color along the default effects (a solid brush's color; transparent for none); none while the
/// width is at most 0; a solid or no brush in the eased color, another brush kept.
#[kompozable]
fn animate_border_stroke_as_state(border: Option<BorderStroke>) -> Option<BorderStroke> {
    let target_width = border.as_ref().map_or(Dp(0.0), |b| b.width);
    let animated_width =
        animate_dp_as_state(target_width, animation_spec = MotionSchemeKeyTokens::FastSpatial.value::<Dp>()).value();
    let target_color = border.as_ref().and_then(|b| b.brush.solid_color()).unwrap_or(Color::Transparent);
    let animated_color =
        animate_color_as_state(target_color, animation_spec = MotionSchemeKeyTokens::DefaultEffects.value::<Color>())
            .value();
    if animated_width <= Dp(0.0) {
        return None;
    }
    let brush = border.map(|b| b.brush);
    let key = (animated_width, animated_color, brush.clone());
    Some(remember_keyed(key, move || match brush {
        Some(brush) if brush.solid_color().is_none() => BorderStroke(animated_width, brush),
        _ => BorderStroke(animated_width, SolidColor(animated_color)),
    }))
}
