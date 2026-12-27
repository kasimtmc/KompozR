//! The time pickers' defaults and styling: [`TimePickerDefaults`], [`TimeInputDefaults`], [`TimePickerShapes`],
//! [`TimePickerColors`] and [`TimeInputColors`].
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/TimePicker.kt` (Copyright 2023 The Android Open Source
//! Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use super::*;

/// The time pickers' defaults (Compose's experimental `TimePickerDefaults`): their colors, vibrant colors and shapes,
/// and the layout for the window. A unit value: `TimePickerDefaults.colors()`.
#[derive(Clone, Copy, Debug)]
pub struct TimePickerDefaults;

#[named]
impl TimePickerDefaults {
    /// A time picker's colors (Compose's composable `colors()` and `colors(clockDialColor, …)`: one method, what
    /// isn't given — `Color::Unspecified` — the theme's): the dial and its numbers, the selector, the container, the
    /// AM/PM toggle's border, containers and contents, and the hour and minute boxes' containers and contents,
    /// selected and not.
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    pub fn colors(
        &self,
        #[default(Color::Unspecified)] clock_dial_color: Color,
        #[default(Color::Unspecified)] clock_dial_selected_content_color: Color,
        #[default(Color::Unspecified)] clock_dial_content_color: Color,
        #[default(Color::Unspecified)] selector_color: Color,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] period_selector_border_color: Color,
        #[default(Color::Unspecified)] period_selector_selected_container_color: Color,
        #[default(Color::Unspecified)] period_selector_container_color: Color,
        #[default(Color::Unspecified)] period_selector_selected_content_color: Color,
        #[default(Color::Unspecified)] period_selector_content_color: Color,
        #[default(Color::Unspecified)] time_selector_selected_container_color: Color,
        #[default(Color::Unspecified)] time_selector_container_color: Color,
        #[default(Color::Unspecified)] time_selector_selected_content_color: Color,
        #[default(Color::Unspecified)] time_selector_content_color: Color,
    ) -> TimePickerColors {
        named_args!(TimePickerDefaults::default_time_picker_colors(&MaterialTheme::color_scheme()).copy(
            clock_dial_color = clock_dial_color,
            clock_dial_selected_content_color = clock_dial_selected_content_color,
            clock_dial_content_color = clock_dial_content_color,
            selector_color = selector_color,
            container_color = container_color,
            period_selector_border_color = period_selector_border_color,
            period_selector_selected_container_color = period_selector_selected_container_color,
            period_selector_container_color = period_selector_container_color,
            period_selector_selected_content_color = period_selector_selected_content_color,
            period_selector_content_color = period_selector_content_color,
            time_selector_selected_container_color = time_selector_selected_container_color,
            time_selector_container_color = time_selector_container_color,
            time_selector_selected_content_color = time_selector_selected_content_color,
            time_selector_content_color = time_selector_content_color,
        ))
    }

    /// A vibrant time picker's colors (Compose's composable `vibrantColors()` and `vibrantColors(clockDialColor, …)`):
    /// as [`colors`](Self::colors), from the vibrant defaults — the surface containers' lowest for the dial, the
    /// toggle and the fields, the surface container for the container, the primary color for the selected field's
    /// text.
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    pub fn vibrant_colors(
        &self,
        #[default(Color::Unspecified)] clock_dial_color: Color,
        #[default(Color::Unspecified)] clock_dial_selected_content_color: Color,
        #[default(Color::Unspecified)] clock_dial_content_color: Color,
        #[default(Color::Unspecified)] selector_color: Color,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] period_selector_border_color: Color,
        #[default(Color::Unspecified)] period_selector_selected_container_color: Color,
        #[default(Color::Unspecified)] period_selector_container_color: Color,
        #[default(Color::Unspecified)] period_selector_selected_content_color: Color,
        #[default(Color::Unspecified)] period_selector_content_color: Color,
        #[default(Color::Unspecified)] time_selector_selected_container_color: Color,
        #[default(Color::Unspecified)] time_selector_container_color: Color,
        #[default(Color::Unspecified)] time_selector_selected_content_color: Color,
        #[default(Color::Unspecified)] time_selector_content_color: Color,
    ) -> TimePickerColors {
        named_args!(TimePickerDefaults::default_vibrant_time_picker_colors(&MaterialTheme::color_scheme()).copy(
            clock_dial_color = clock_dial_color,
            clock_dial_selected_content_color = clock_dial_selected_content_color,
            clock_dial_content_color = clock_dial_content_color,
            selector_color = selector_color,
            container_color = container_color,
            period_selector_border_color = period_selector_border_color,
            period_selector_selected_container_color = period_selector_selected_container_color,
            period_selector_container_color = period_selector_container_color,
            period_selector_selected_content_color = period_selector_selected_content_color,
            period_selector_content_color = period_selector_content_color,
            time_selector_selected_container_color = time_selector_selected_container_color,
            time_selector_container_color = time_selector_container_color,
            time_selector_selected_content_color = time_selector_selected_content_color,
            time_selector_content_color = time_selector_content_color,
        ))
    }

    /// The layout for the window (Compose's composable `layoutType()`; Compose for desktop's actual): side by side
    /// ([`TimePickerLayoutType::Horizontal`]) when the window is wider than tall, else one above the other.
    #[track_caller]
    pub fn layout_type(&self) -> TimePickerLayoutType {
        default_time_picker_layout_type()
    }

    /// A vibrant time picker's shapes (Compose's composable `shapes()` and `shapes(timeFieldShape, periodSelectorShape)`:
    /// one method, what isn't given the theme's): the fields' large corners, the toggle's full ones.
    #[track_caller]
    pub fn shapes(
        &self,
        #[default(None)] time_field_shape: Option<Arc<dyn Shape>>,
        #[default(None)] period_selector_shape: Option<Arc<dyn Shape>>,
    ) -> TimePickerShapes {
        named_args!(
            TimePickerDefaults::default_time_picker_shapes(&MaterialTheme::shapes())
                .copy(time_field_shape = time_field_shape, period_selector_shape = period_selector_shape,)
        )
    }
}

impl TimePickerDefaults {
    /// `scheme`'s default time picker colors (Compose's internal `ColorScheme.defaultTimePickerColors`, without its
    /// cache): the tokens'; with [`KompozMaterial3Flags::is_updated_timepicker_toggle_enabled`] (the default) the
    /// AM/PM toggle's selected half in the primary container's colors and its other half the lowest surface
    /// container's, else the tokens' and transparent.
    pub(crate) fn default_time_picker_colors(scheme: &ColorScheme) -> TimePickerColors {
        let updated_toggle = KompozMaterial3Flags::is_updated_timepicker_toggle_enabled();
        TimePickerColors::new(
            scheme.from_token(TimePickerTokens::ClockDialColor),
            scheme.from_token(TimePickerTokens::ClockDialSelectorHandleContainerColor),
            scheme.from_token(TimePickerTokens::ContainerColor),
            scheme.from_token(TimePickerTokens::PeriodSelectorOutlineColor),
            scheme.from_token(TimePickerTokens::ClockDialSelectedLabelTextColor),
            scheme.from_token(TimePickerTokens::ClockDialUnselectedLabelTextColor),
            if updated_toggle {
                scheme.from_token(ColorSchemeKeyTokens::PrimaryContainer)
            } else {
                scheme.from_token(TimePickerTokens::PeriodSelectorSelectedContainerColor)
            },
            if updated_toggle {
                scheme.from_token(ColorSchemeKeyTokens::SurfaceContainerLowest)
            } else {
                Color::Transparent
            },
            if updated_toggle {
                scheme.from_token(ColorSchemeKeyTokens::OnPrimaryContainer)
            } else {
                scheme.from_token(TimePickerTokens::PeriodSelectorSelectedLabelTextColor)
            },
            scheme.from_token(TimePickerTokens::PeriodSelectorUnselectedLabelTextColor),
            scheme.from_token(TimePickerTokens::TimeSelectorSelectedContainerColor),
            scheme.from_token(TimePickerTokens::TimeSelectorUnselectedContainerColor),
            scheme.from_token(TimePickerTokens::TimeSelectorSelectedLabelTextColor),
            scheme.from_token(TimePickerTokens::TimeSelectorUnselectedLabelTextColor),
        )
    }

    /// `scheme`'s vibrant time picker colors (Compose's internal `ColorScheme.defaultVibrantTimePickerColors`).
    pub(crate) fn default_vibrant_time_picker_colors(scheme: &ColorScheme) -> TimePickerColors {
        TimePickerColors::new(
            scheme.from_token(ColorSchemeKeyTokens::SurfaceContainerLowest),
            scheme.from_token(TimePickerTokens::ClockDialSelectorHandleContainerColor),
            scheme.from_token(ColorSchemeKeyTokens::SurfaceContainer),
            scheme.from_token(TimePickerTokens::PeriodSelectorOutlineColor),
            scheme.from_token(TimePickerTokens::ClockDialSelectedLabelTextColor),
            scheme.from_token(TimePickerTokens::ClockDialUnselectedLabelTextColor),
            scheme.from_token(ColorSchemeKeyTokens::PrimaryContainer),
            scheme.from_token(ColorSchemeKeyTokens::SurfaceContainerLowest),
            scheme.from_token(ColorSchemeKeyTokens::OnPrimaryContainer),
            scheme.from_token(TimePickerTokens::PeriodSelectorUnselectedLabelTextColor),
            scheme.from_token(ColorSchemeKeyTokens::SurfaceContainerLowest),
            scheme.from_token(ColorSchemeKeyTokens::SurfaceContainerLowest),
            scheme.from_token(ColorSchemeKeyTokens::Primary),
            scheme.from_token(ColorSchemeKeyTokens::OnSurface),
        )
    }

    /// The theme's time picker shapes (Compose's internal `Shapes.defaultTimePickerShapes`, without its cache).
    pub(crate) fn default_time_picker_shapes(shapes: &crate::Shapes) -> TimePickerShapes {
        TimePickerShapes::new(
            shapes.from_token(ShapeKeyTokens::CornerLarge),
            shapes.from_token(ShapeKeyTokens::CornerFull),
        )
    }
}

/// The time inputs' defaults (Compose's experimental `TimeInputDefaults`): their colors, vibrant colors and shapes.
/// A unit value: `TimeInputDefaults.colors()`.
#[derive(Clone, Copy, Debug)]
pub struct TimeInputDefaults;

#[named]
impl TimeInputDefaults {
    /// A time input's colors (Compose's composable `colors()` and `colors(containerColor, …)`: one method, what isn't
    /// given the theme's): the container, the AM/PM toggle's border, containers and contents, and the fields' text
    /// field colors (outlined fields: the time selector tokens' containers and texts, the outline color's border,
    /// the error container in error).
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    pub fn colors(
        &self,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] period_selector_border_color: Color,
        #[default(Color::Unspecified)] period_selector_selected_container_color: Color,
        #[default(Color::Unspecified)] period_selector_container_color: Color,
        #[default(Color::Unspecified)] period_selector_selected_content_color: Color,
        #[default(Color::Unspecified)] period_selector_content_color: Color,
        #[default(None)] time_text_field_colors: Option<TextFieldColors>,
    ) -> TimeInputColors {
        named_args!(TimeInputDefaults::default_time_input_colors(&MaterialTheme::color_scheme()).copy(
            container_color = container_color,
            period_selector_border_color = period_selector_border_color,
            period_selector_selected_container_color = period_selector_selected_container_color,
            period_selector_container_color = period_selector_container_color,
            period_selector_selected_content_color = period_selector_selected_content_color,
            period_selector_content_color = period_selector_content_color,
            time_text_field_colors = time_text_field_colors,
        ))
    }

    /// A vibrant time input's colors (Compose's composable `vibrantColors()` and `vibrantColors(containerColor, …)`):
    /// as [`colors`](Self::colors), from the vibrant defaults (the fields the lowest surface container's, their text
    /// on-surface and primary while focused, bordered in the primary color while focused).
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    pub fn vibrant_colors(
        &self,
        #[default(Color::Unspecified)] container_color: Color,
        #[default(Color::Unspecified)] period_selector_border_color: Color,
        #[default(Color::Unspecified)] period_selector_selected_container_color: Color,
        #[default(Color::Unspecified)] period_selector_container_color: Color,
        #[default(Color::Unspecified)] period_selector_selected_content_color: Color,
        #[default(Color::Unspecified)] period_selector_content_color: Color,
        #[default(None)] time_text_field_colors: Option<TextFieldColors>,
    ) -> TimeInputColors {
        named_args!(TimeInputDefaults::default_vibrant_time_input_colors(&MaterialTheme::color_scheme()).copy(
            container_color = container_color,
            period_selector_border_color = period_selector_border_color,
            period_selector_selected_container_color = period_selector_selected_container_color,
            period_selector_container_color = period_selector_container_color,
            period_selector_selected_content_color = period_selector_selected_content_color,
            period_selector_content_color = period_selector_content_color,
            time_text_field_colors = time_text_field_colors,
        ))
    }

    /// A vibrant time input's shapes (Compose's composable `shapes()` and `shapes(timeFieldShape,
    /// periodSelectorShape)`): [`TimePickerDefaults`]' [`shapes`](TimePickerDefaults::shapes).
    #[track_caller]
    pub fn shapes(
        &self,
        #[default(None)] time_field_shape: Option<Arc<dyn Shape>>,
        #[default(None)] period_selector_shape: Option<Arc<dyn Shape>>,
    ) -> TimePickerShapes {
        named_args!(
            TimePickerDefaults
                .shapes(time_field_shape = time_field_shape, period_selector_shape = period_selector_shape)
        )
    }
}

impl TimeInputDefaults {
    /// The theme's default time input colors (Compose's internal `ColorScheme.defaultTimeInputColors`, composable
    /// as it reads [`OutlinedTextFieldDefaults`]' colors; without its cache).
    #[track_caller]
    pub(crate) fn default_time_input_colors(scheme: &ColorScheme) -> TimeInputColors {
        let updated_toggle = KompozMaterial3Flags::is_updated_timepicker_toggle_enabled();
        TimeInputColors::new(
            scheme.from_token(TimePickerTokens::ContainerColor),
            scheme.from_token(TimePickerTokens::PeriodSelectorOutlineColor),
            if updated_toggle {
                scheme.from_token(ColorSchemeKeyTokens::PrimaryContainer)
            } else {
                scheme.from_token(TimePickerTokens::PeriodSelectorSelectedContainerColor)
            },
            if updated_toggle {
                scheme.from_token(ColorSchemeKeyTokens::SurfaceContainerLowest)
            } else {
                Color::Transparent
            },
            if updated_toggle {
                scheme.from_token(ColorSchemeKeyTokens::OnPrimaryContainer)
            } else {
                scheme.from_token(TimePickerTokens::PeriodSelectorSelectedLabelTextColor)
            },
            scheme.from_token(TimePickerTokens::PeriodSelectorUnselectedLabelTextColor),
            named_args!(OutlinedTextFieldDefaults.colors(
                focused_container_color = scheme.from_token(TimePickerTokens::TimeSelectorSelectedContainerColor),
                unfocused_container_color = scheme.from_token(TimePickerTokens::TimeSelectorUnselectedContainerColor),
                focused_text_color = scheme.from_token(TimePickerTokens::TimeSelectorSelectedLabelTextColor),
                unfocused_text_color = scheme.from_token(TimePickerTokens::TimeSelectorUnselectedLabelTextColor),
                focused_border_color = scheme.from_token(ColorSchemeKeyTokens::Outline),
                unfocused_border_color = scheme.from_token(ColorSchemeKeyTokens::Outline),
                error_container_color = scheme.from_token(ColorSchemeKeyTokens::ErrorContainer),
                error_border_color = scheme.from_token(ColorSchemeKeyTokens::Error),
            )),
        )
    }

    /// The theme's vibrant time input colors (Compose's internal `ColorScheme.defaultVibrantTimeInputColors`).
    #[track_caller]
    pub(crate) fn default_vibrant_time_input_colors(scheme: &ColorScheme) -> TimeInputColors {
        TimeInputColors::new(
            scheme.from_token(ColorSchemeKeyTokens::SurfaceContainer),
            scheme.from_token(TimePickerTokens::PeriodSelectorOutlineColor),
            scheme.from_token(ColorSchemeKeyTokens::PrimaryContainer),
            scheme.from_token(ColorSchemeKeyTokens::SurfaceContainerLowest),
            scheme.from_token(ColorSchemeKeyTokens::OnPrimaryContainer),
            scheme.from_token(TimePickerTokens::PeriodSelectorUnselectedLabelTextColor),
            named_args!(OutlinedTextFieldDefaults.colors(
                focused_container_color = scheme.from_token(ColorSchemeKeyTokens::SurfaceContainerLowest),
                unfocused_container_color = scheme.from_token(ColorSchemeKeyTokens::SurfaceContainerLowest),
                focused_text_color = scheme.from_token(ColorSchemeKeyTokens::Primary),
                unfocused_text_color = scheme.from_token(ColorSchemeKeyTokens::OnSurface),
                focused_border_color = scheme.from_token(ColorSchemeKeyTokens::Primary),
                unfocused_border_color = Color::Transparent,
                error_container_color = scheme.from_token(ColorSchemeKeyTokens::ErrorContainer),
                error_border_color = scheme.from_token(ColorSchemeKeyTokens::Error),
            )),
        )
    }
}

/// The shapes of a vibrant time picker's parts (Compose's experimental `TimePickerShapes`): its hour and minute
/// fields' (`time_field_shape`) and its AM/PM toggle's (`period_selector_shape`). Made by [`TimePickerDefaults`]'
/// `shapes`. Equal where both are.
#[derive(Clone, Debug, KotlinProperties)]
pub struct TimePickerShapes {
    pub time_field_shape: Arc<dyn Shape>,
    pub period_selector_shape: Arc<dyn Shape>,
}

impl TimePickerShapes {
    /// Kotlin: `TimePickerShapes(timeFieldShape: Shape, periodSelectorShape: Shape)`
    pub fn new(time_field_shape: Arc<dyn Shape>, period_selector_shape: Arc<dyn Shape>) -> TimePickerShapes {
        TimePickerShapes { time_field_shape, period_selector_shape }
    }
}

#[named]
impl TimePickerShapes {
    /// The same with the shapes given (Compose's `copy(timeFieldShape, periodSelectorShape)`: `None` keeps its own).
    pub fn copy(
        &self,
        #[default(None)] time_field_shape: Option<Arc<dyn Shape>>,
        #[default(None)] period_selector_shape: Option<Arc<dyn Shape>>,
    ) -> TimePickerShapes {
        TimePickerShapes::new(
            time_field_shape.unwrap_or_else(|| self.time_field_shape.clone()),
            period_selector_shape.unwrap_or_else(|| self.period_selector_shape.clone()),
        )
    }
}

/// Compose's `equals`: both shapes.
impl PartialEq for TimePickerShapes {
    fn eq(&self, other: &Self) -> bool {
        self.time_field_shape == other.time_field_shape && self.period_selector_shape == other.period_selector_shape
    }
}

/// The colors of a time picker's parts (Compose's experimental `TimePickerColors`): the dial
/// (`clock_dial_color`), its numbers (`clock_dial_selected_content_color` where the selector is over them,
/// `clock_dial_content_color` elsewhere), the selector, the container, the AM/PM toggle's border, containers and
/// contents, the hour and minute boxes' containers and contents, selected and not. Made by [`TimePickerDefaults`]'
/// `colors` and `vibrant_colors`. Equal as Compose's `equals`: by its colors but the dial's two content colors
/// (Compose's leaves them out). (1.6 renamed the unselected colors: `clockDialUnselectedContentColor` is
/// `clock_dial_content_color`, `…UnselectedContainerColor` `…ContainerColor`, `…UnselectedContentColor`
/// `…ContentColor`; Compose keeps the old names only hidden.)
#[derive(Clone, Copy, Debug, KotlinProperties)]
pub struct TimePickerColors {
    pub clock_dial_color: Color,
    pub selector_color: Color,
    pub container_color: Color,
    pub period_selector_border_color: Color,
    pub clock_dial_selected_content_color: Color,
    pub clock_dial_content_color: Color,
    pub period_selector_selected_container_color: Color,
    pub period_selector_container_color: Color,
    pub period_selector_selected_content_color: Color,
    pub period_selector_content_color: Color,
    pub time_selector_selected_container_color: Color,
    pub time_selector_container_color: Color,
    pub time_selector_selected_content_color: Color,
    pub time_selector_content_color: Color,
}

impl TimePickerColors {
    /// Kotlin: `TimePickerColors(clockDialColor: Color, selectorColor: Color, containerColor: Color, periodSelectorBorderColor: Color, clockDialSelectedContentColor: Color, clockDialContentColor: Color, periodSelectorSelectedContainerColor: Color, periodSelectorContainerColor: Color, periodSelectorSelectedContentColor: Color, periodSelectorContentColor: Color, timeSelectorSelectedContainerColor: Color, timeSelectorContainerColor: Color, timeSelectorSelectedContentColor: Color, timeSelectorContentColor: Color)`
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        clock_dial_color: Color,
        selector_color: Color,
        container_color: Color,
        period_selector_border_color: Color,
        clock_dial_selected_content_color: Color,
        clock_dial_content_color: Color,
        period_selector_selected_container_color: Color,
        period_selector_container_color: Color,
        period_selector_selected_content_color: Color,
        period_selector_content_color: Color,
        time_selector_selected_container_color: Color,
        time_selector_container_color: Color,
        time_selector_selected_content_color: Color,
        time_selector_content_color: Color,
    ) -> TimePickerColors {
        TimePickerColors {
            clock_dial_color,
            selector_color,
            container_color,
            period_selector_border_color,
            clock_dial_selected_content_color,
            clock_dial_content_color,
            period_selector_selected_container_color,
            period_selector_container_color,
            period_selector_selected_content_color,
            period_selector_content_color,
            time_selector_selected_container_color,
            time_selector_container_color,
            time_selector_selected_content_color,
            time_selector_content_color,
        }
    }

    /// An hour or minute box's content, `selected` or not (Compose's internal `timeSelectorContentColor`).
    pub(crate) fn time_selector_content_color_for(&self, selected: bool) -> Color {
        if selected { self.time_selector_selected_content_color } else { self.time_selector_content_color }
    }

    /// A dial number's color, under the selector or not (Compose's internal `clockDialContentColor`).
    pub(crate) fn clock_dial_content_color_for(&self, selected: bool) -> Color {
        if selected { self.clock_dial_selected_content_color } else { self.clock_dial_content_color }
    }

    /// These colors as a time input's (Compose's internal composable `TimePickerColors.toTimeInputColors`): the
    /// toggle's the same, the fields outlined text fields of the time selector's containers and contents.
    #[track_caller]
    pub(crate) fn to_time_input_colors(self) -> TimeInputColors {
        let text_field_colors = named_args!(OutlinedTextFieldDefaults.colors(
            focused_container_color = self.time_selector_selected_container_color,
            unfocused_container_color = self.time_selector_container_color,
            focused_text_color = self.time_selector_selected_content_color,
            unfocused_text_color = self.time_selector_content_color,
        ));
        TimeInputColors::new(
            self.container_color,
            self.period_selector_border_color,
            self.period_selector_selected_container_color,
            self.period_selector_container_color,
            self.period_selector_selected_content_color,
            self.period_selector_content_color,
            text_field_colors,
        )
    }
}

#[named]
impl TimePickerColors {
    /// The same colors with those given (specified ones) replaced (Compose's `copy`). As Compose's, the dial's color
    /// is by default the CONTAINER's (`clockDialColor: Color = this.containerColor`): `copy()` gives the dial the
    /// container's color.
    #[allow(clippy::too_many_arguments)]
    pub fn copy(
        &self,
        #[default(self.container_color)] clock_dial_color: Color,
        #[default(self.selector_color)] selector_color: Color,
        #[default(self.container_color)] container_color: Color,
        #[default(self.period_selector_border_color)] period_selector_border_color: Color,
        #[default(self.clock_dial_selected_content_color)] clock_dial_selected_content_color: Color,
        #[default(self.clock_dial_content_color)] clock_dial_content_color: Color,
        #[default(self.period_selector_selected_container_color)] period_selector_selected_container_color: Color,
        #[default(self.period_selector_container_color)] period_selector_container_color: Color,
        #[default(self.period_selector_selected_content_color)] period_selector_selected_content_color: Color,
        #[default(self.period_selector_content_color)] period_selector_content_color: Color,
        #[default(self.time_selector_selected_container_color)] time_selector_selected_container_color: Color,
        #[default(self.time_selector_container_color)] time_selector_container_color: Color,
        #[default(self.time_selector_selected_content_color)] time_selector_selected_content_color: Color,
        #[default(self.time_selector_content_color)] time_selector_content_color: Color,
    ) -> TimePickerColors {
        TimePickerColors::new(
            clock_dial_color.take_or_else(|| self.clock_dial_color),
            selector_color.take_or_else(|| self.selector_color),
            container_color.take_or_else(|| self.container_color),
            period_selector_border_color.take_or_else(|| self.period_selector_border_color),
            clock_dial_selected_content_color.take_or_else(|| self.clock_dial_selected_content_color),
            clock_dial_content_color.take_or_else(|| self.clock_dial_content_color),
            period_selector_selected_container_color.take_or_else(|| self.period_selector_selected_container_color),
            period_selector_container_color.take_or_else(|| self.period_selector_container_color),
            period_selector_selected_content_color.take_or_else(|| self.period_selector_selected_content_color),
            period_selector_content_color.take_or_else(|| self.period_selector_content_color),
            time_selector_selected_container_color.take_or_else(|| self.time_selector_selected_container_color),
            time_selector_container_color.take_or_else(|| self.time_selector_container_color),
            time_selector_selected_content_color.take_or_else(|| self.time_selector_selected_content_color),
            time_selector_content_color.take_or_else(|| self.time_selector_content_color),
        )
    }
}

/// Compose's `equals`: every color but `clock_dial_selected_content_color` and `clock_dial_content_color`, which
/// Compose's leaves out.
impl PartialEq for TimePickerColors {
    fn eq(&self, other: &Self) -> bool {
        self.clock_dial_color == other.clock_dial_color
            && self.selector_color == other.selector_color
            && self.container_color == other.container_color
            && self.period_selector_border_color == other.period_selector_border_color
            && self.period_selector_selected_container_color == other.period_selector_selected_container_color
            && self.period_selector_container_color == other.period_selector_container_color
            && self.period_selector_selected_content_color == other.period_selector_selected_content_color
            && self.period_selector_content_color == other.period_selector_content_color
            && self.time_selector_selected_container_color == other.time_selector_selected_container_color
            && self.time_selector_container_color == other.time_selector_container_color
            && self.time_selector_selected_content_color == other.time_selector_selected_content_color
            && self.time_selector_content_color == other.time_selector_content_color
    }
}

/// The colors of a time input's parts (Compose's experimental `TimeInputColors`, new in 1.6): the container, the
/// AM/PM toggle's border, containers and contents (selected and not), and the hour and minute fields' text field
/// colors (`time_text_field_colors`: their containers and texts, focused or not, their borders and error colors).
/// Made by [`TimeInputDefaults`]' `colors` and `vibrant_colors`. Equal where all are.
#[derive(Clone, Copy, Debug, PartialEq, KotlinProperties)]
pub struct TimeInputColors {
    pub container_color: Color,
    pub period_selector_border_color: Color,
    pub period_selector_selected_container_color: Color,
    pub period_selector_container_color: Color,
    pub period_selector_selected_content_color: Color,
    pub period_selector_content_color: Color,
    pub time_text_field_colors: TextFieldColors,
}

impl TimeInputColors {
    /// Kotlin: `TimeInputColors(containerColor: Color, periodSelectorBorderColor: Color, periodSelectorSelectedContainerColor: Color, periodSelectorContainerColor: Color, periodSelectorSelectedContentColor: Color, periodSelectorContentColor: Color, timeTextFieldColors: TextFieldColors)`
    pub fn new(
        container_color: Color,
        period_selector_border_color: Color,
        period_selector_selected_container_color: Color,
        period_selector_container_color: Color,
        period_selector_selected_content_color: Color,
        period_selector_content_color: Color,
        time_text_field_colors: TextFieldColors,
    ) -> TimeInputColors {
        TimeInputColors {
            container_color,
            period_selector_border_color,
            period_selector_selected_container_color,
            period_selector_container_color,
            period_selector_selected_content_color,
            period_selector_content_color,
            time_text_field_colors,
        }
    }

    /// The period toggle's container, `selected` or not (Compose's internal `periodSelectorContainerColor`).
    pub(crate) fn period_selector_container_color_for(&self, selected: bool) -> Color {
        if selected { self.period_selector_selected_container_color } else { self.period_selector_container_color }
    }

    /// The period toggle's content, `selected` or not (Compose's internal `periodSelectorContentColor`).
    pub(crate) fn period_selector_content_color_for(&self, selected: bool) -> Color {
        if selected { self.period_selector_selected_content_color } else { self.period_selector_content_color }
    }

    /// An hour or minute box's container, `selected` or not: the fields' container, enabled, not in error, focused
    /// as selected (Compose's internal `timeSelectorContainerColor`).
    pub(crate) fn time_selector_container_color_for(&self, selected: bool) -> Color {
        self.time_text_field_colors.container_color(true, false, selected)
    }

    /// An hour or minute box's content, `selected` or not: the fields' text (Compose's internal
    /// `timeSelectorContentColor`).
    pub(crate) fn time_selector_content_color_for(&self, selected: bool) -> Color {
        self.time_text_field_colors.text_color(true, false, selected)
    }
}

#[named]
impl TimeInputColors {
    /// The same colors with those given (specified ones; a given text field colors) replaced (Compose's `copy`).
    #[allow(clippy::too_many_arguments)]
    pub fn copy(
        &self,
        #[default(self.container_color)] container_color: Color,
        #[default(self.period_selector_border_color)] period_selector_border_color: Color,
        #[default(self.period_selector_selected_container_color)] period_selector_selected_container_color: Color,
        #[default(self.period_selector_container_color)] period_selector_container_color: Color,
        #[default(self.period_selector_selected_content_color)] period_selector_selected_content_color: Color,
        #[default(self.period_selector_content_color)] period_selector_content_color: Color,
        #[default(Some(self.time_text_field_colors))] time_text_field_colors: Option<TextFieldColors>,
    ) -> TimeInputColors {
        TimeInputColors::new(
            container_color.take_or_else(|| self.container_color),
            period_selector_border_color.take_or_else(|| self.period_selector_border_color),
            period_selector_selected_container_color.take_or_else(|| self.period_selector_selected_container_color),
            period_selector_container_color.take_or_else(|| self.period_selector_container_color),
            period_selector_selected_content_color.take_or_else(|| self.period_selector_selected_content_color),
            period_selector_content_color.take_or_else(|| self.period_selector_content_color),
            time_text_field_colors.unwrap_or(self.time_text_field_colors),
        )
    }
}
