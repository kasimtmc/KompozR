//! Material's time pickers, as Compose's TimePicker.kt (material3 1.6.0-alpha01) with Compose for desktop's
//! TimePicker.skiko.kt: the clock dial picker ([`TimePicker`]: the hour and the minute above or beside a dial whose
//! numbers are tapped or dragged round, AM and PM beside them on a 12-hour clock), the text input ([`TimeInput`]:
//! two fields the time is typed in), the scroll input ([`TimeScroll`]: two wheels of numbers scrolled to the time),
//! the state an app hoists to set and read the time ([`TimePickerState`], [`remember_time_picker_state`]), their
//! colors ([`TimePickerColors`], [`TimeInputColors`], [`TimePickerDefaults`], [`TimeInputDefaults`]), their shapes
//! ([`TimePickerShapes`]: given one, a picker takes Material's vibrant (expressive) look — larger fields, the
//! toggle beside them as two toggle buttons — as [`ShapedTimePicker`], [`ShapedTimeInput`] and the scroll input
//! do), the layouts ([`TimePickerLayoutType`]) and which of the hour and the minute is being picked
//! ([`TimePickerSelectionMode`]).
//!
//! Compose's interface `TimePickerState` is a trait here, its states shared as `Rc<dyn TimePickerState>`; its
//! extension properties (`isPm`, `isHourInputValid`, …) are [`TimePickerStateExt`]'s. Compose's value classes are
//! newtypes with associated constants. Compose caches the scheme's default colors in the scheme
//! (`defaultTimePickerColorsCached`); KompozR's [`ColorScheme`] has no caches (see `color_scheme.rs`): they are made
//! where they are asked for. Compose's overloads taking `shapes` (and a `toggle`) are functions of their own:
//! [`ShapedTimePicker`], [`ShapedTimeInput`], [`ToggleTimeInput`], [`TimeScroll`], [`ToggleTimeScroll`] (in Kotlin's
//! syntax all `TimePicker(…)`, `TimeInput(…)`, `TimeScroll(…)`).

use crate::button::{ButtonDefaults, TextButton, corner_based_shape_of};
use crate::calendar_locale::{default_locale, to_local_string_min};
use crate::color_scheme::ColorScheme;
use crate::content_color::LocalContentColor;
use crate::flags::ComposeMaterial3Flags;
use crate::interactive_component_size::{InteractiveComponentSizeModifiers, LocalMinimumInteractiveComponentSize};
use crate::internal::accessibility_service_state_provider::remember_accessibility_service_state;
use crate::internal::strings::{Strings, format_string, get_string, get_string_formatted};
use crate::material_theme::MaterialTheme;
use crate::ripples::ripple;
use crate::scroll_field::{ScrollFieldDefaults, ScrollFieldImpl, remember_scroll_field_state};
use crate::shapes;
use crate::surface::SelectableSurface;
use crate::text::{LocalTextStyle, Text};
use crate::text_field_defaults::{OutlinedTextFieldDefaults, TextFieldColors};
use crate::time_format::is_24_hour_format;
use crate::toggle_button::{ToggleButton, ToggleButtonDefaults, ToggleButtonShapes};
use crate::tokens::{
    ColorSchemeKeyTokens, MotionSchemeKeyTokens, ShapeKeyTokens, TimeInputTokens, TimePickerTokens, TypographyKeyTokens,
};
use kompoz_animation::{
    Animatable, AnimationSpec, AnimationVector1D, Crossfade, MutatePriority, MutatorMutex, SnapSpec,
};
use kompoz_coroutines::{LaunchedEffect, delay_ms, remember_coroutine_scope};
use kompoz_foundation::interaction::{MutableInteractionSource, PressInteraction};
use kompoz_foundation::prelude::*;
use kompoz_foundation::text::input::{
    InputTransformation, KeyboardActionHandler, TextFieldBuffer, TextFieldLineLimits, TextFieldState, TransformInput,
    remember_text_field_state,
};
use kompoz_foundation::text::{BasicTextField, KeyboardOptions, TextAutoSize, TextFieldDecorator};
use kompoz_graphics::{
    BlendMode, BorderStroke, Brush, CircleShape, Color, CornerBasedShape, CornerSize, Dp, DpOffset, IntOffset, IntSize,
    LayoutDirection, Offset, Rect, RoundedCornerShape, Shape, TileMode,
};
use kompoz_graphics::{TextUnit, TextUnitType};
use kompoz_runtime::{
    KompozitionLocalProvider, KotlinProperties, MutableState, RememberObserver, SavedValue, Saver, derived_state_of,
    kompozable, mutable_state_of, named, named_args, remember, remember_keyed, remember_observer_keyed,
    remember_saveable_with,
};
use kompoz_text::input::VisualTransformation;
use kompoz_text::style::line_height_style::{Alignment as LineHeightAlignment, Trim};
use kompoz_text::{FontWeight, LineHeightStyle, TextAlign, TextRange};
use kompoz_ui::focus::{FocusDirection, FocusManager, FocusRequester};
use kompoz_ui::input::{Key, KeyEvent, KeyEventType};
use kompoz_ui::input::{PointerInputScope, SuspendingPointerInputModifierNode};
use kompoz_ui::layout::{
    Layout, LayoutAwareModifierNode, LayoutModifierNode, Measurable, MeasureResult, MeasureScope, measure_policy,
};
use kompoz_ui::modifier::DelegatedNode;
use kompoz_ui::platform::{
    HapticFeedback, HapticFeedbackType, ImeAction, InputMode, KeyboardType, LocalDensity, LocalFocusManager,
    LocalHapticFeedback, LocalInputModeManager, LocalLayoutDirection, LocalWindowInfo,
};
use kompoz_ui::semantics::{LiveRegionMode, Role};
use kompoz_ui::{
    Alignment, Constraints, Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities,
};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;

// ---------------------------------------------------------------------------------------------------------------
// TimePicker, TimeInput, TimeScroll

/// A Material time picker (Compose's experimental `TimePicker`): the time `state` holds, its hour and minute in two
/// boxes (the one being picked selected; a tap on the other picks it), on a 12-hour clock AM and PM beside them, and
/// a clock dial whose numbers are tapped or dragged round to pick the hour, then (unless an accessibility service is
/// on or the keyboard is in use) the minute. `layout_type` puts the display above the dial
/// ([`TimePickerLayoutType::Vertical`]) or beside it ([`TimePickerLayoutType::Horizontal`]; by default as the window
/// is wider than tall); `colors` color its parts.
///
/// Kotlin: `TimePicker(state: TimePickerState, modifier: Modifier = Modifier, colors: TimePickerColors = TimePickerDefaults.colors(), layoutType: TimePickerLayoutType = TimePickerDefaults.layoutType())`
#[kompozable]
pub fn TimePicker(
    state: Rc<dyn TimePickerState>,
    #[default(Modifier)] modifier: Modifier,
    #[default(TimePickerDefaults.colors())] colors: TimePickerColors,
    #[default(TimePickerDefaults.layout_type())] layout_type: TimePickerLayoutType,
) {
    TimePickerImpl(state, modifier, colors, layout_type, None);
}

/// A vibrant (expressive) time picker (Compose's experimental `TimePicker(state, shapes, …)`): as [`TimePicker`],
/// its hour and minute fields larger and in `shapes`' time field shape (the selected one outlined in the primary
/// color), the AM/PM toggle two toggle buttons, by default in [`TimePickerDefaults`]' vibrant colors.
///
/// Kotlin: `TimePicker(state: TimePickerState, shapes: TimePickerShapes, modifier: Modifier = Modifier, colors: TimePickerColors = TimePickerDefaults.vibrantColors(), layoutType: TimePickerLayoutType = TimePickerDefaults.layoutType())`
#[kompozable]
pub fn ShapedTimePicker(
    state: Rc<dyn TimePickerState>,
    shapes: TimePickerShapes,
    #[default(Modifier)] modifier: Modifier,
    #[default(TimePickerDefaults.vibrant_colors())] colors: TimePickerColors,
    #[default(TimePickerDefaults.layout_type())] layout_type: TimePickerLayoutType,
) {
    TimePickerImpl(state, modifier, colors, layout_type, Some(shapes));
}

/// A Material time input (Compose's experimental `TimeInput`): the time `state` holds in two text fields, the hour
/// and the minute, typed in (each field says what it takes, or what is wrong with what was typed), on a 12-hour clock
/// AM and PM beside them; `colors` color its parts, the fields by their text field colors.
///
/// Kotlin: `TimeInput(state: TimePickerState, modifier: Modifier = Modifier, colors: TimeInputColors = TimeInputDefaults.colors())`
#[kompozable]
pub fn TimeInput(
    state: Rc<dyn TimePickerState>,
    #[default(Modifier)] modifier: Modifier,
    #[default(TimeInputDefaults.colors())] colors: TimeInputColors,
) {
    TimeInputImpl(modifier, colors, state, None, None);
}

/// A vibrant (expressive) time input (Compose's experimental `TimeInput(state, shapes, …)`): as [`TimeInput`], its
/// fields larger and in `shapes`' time field shape, what they take said only when it is wrong, the AM/PM toggle two
/// toggle buttons, by default in [`TimeInputDefaults`]' vibrant colors.
///
/// Kotlin: `TimeInput(state: TimePickerState, shapes: TimePickerShapes, modifier: Modifier = Modifier, colors: TimeInputColors = TimeInputDefaults.vibrantColors())`
#[kompozable]
pub fn ShapedTimeInput(
    state: Rc<dyn TimePickerState>,
    shapes: TimePickerShapes,
    #[default(Modifier)] modifier: Modifier,
    #[default(TimeInputDefaults.vibrant_colors())] colors: TimeInputColors,
) {
    TimeInputImpl(modifier, colors, state, Some(shapes), None);
}

/// A vibrant time input with a side column (Compose's experimental `TimeInput(state, shapes, toggle, …)`): as
/// [`ShapedTimeInput`], its fields taller, beside them a column of the AM and PM toggle buttons (on a 12-hour clock)
/// above `toggle` (a display mode toggle, say).
///
/// Kotlin: `TimeInput(state: TimePickerState, shapes: TimePickerShapes, toggle: @Composable () -> Unit, modifier: Modifier = Modifier, colors: TimeInputColors = TimeInputDefaults.vibrantColors())`
#[kompozable]
pub fn ToggleTimeInput(
    state: Rc<dyn TimePickerState>,
    shapes: TimePickerShapes,
    toggle: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(TimeInputDefaults.vibrant_colors())] colors: TimeInputColors,
) {
    TimeInputImpl(modifier, colors, state, Some(shapes), Some(Rc::new(toggle)));
}

/// A Material scroll time input (Compose's experimental `TimeScroll(state, shapes, …)`): the time `state` holds in
/// two wheels ([`ScrollField`](crate::ScrollField)s), the hours (1..=12, or 0..=23 on a 24-hour clock) and the
/// minutes, scrolled (or tapped, or stepped with the arrow keys) to the time, a colon between them, on a 12-hour
/// clock the AM/PM toggle beside them; `colors` color its parts, by default [`TimePickerDefaults`]' vibrant ones.
///
/// Kotlin: `TimeScroll(state: TimePickerState, shapes: TimePickerShapes, modifier: Modifier = Modifier, colors: TimePickerColors = TimePickerDefaults.vibrantColors())`
#[kompozable]
pub fn TimeScroll(
    state: Rc<dyn TimePickerState>,
    shapes: TimePickerShapes,
    #[default(Modifier)] modifier: Modifier,
    #[default(TimePickerDefaults.vibrant_colors())] colors: TimePickerColors,
) {
    TimeScrollImpl(modifier, colors, state, Some(shapes), None);
}

/// A scroll time input with a side column (Compose's experimental `TimeScroll(state, shapes, toggle, …)`): as
/// [`TimeScroll`], its wheels taller, beside them a column of the AM and PM toggle buttons (on a 12-hour clock)
/// above `toggle`.
///
/// Kotlin: `TimeScroll(state: TimePickerState, shapes: TimePickerShapes, toggle: @Composable () -> Unit, modifier: Modifier = Modifier, colors: TimePickerColors = TimePickerDefaults.vibrantColors())`
#[kompozable]
pub fn ToggleTimeScroll(
    state: Rc<dyn TimePickerState>,
    shapes: TimePickerShapes,
    toggle: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(TimePickerDefaults.vibrant_colors())] colors: TimePickerColors,
) {
    TimeScrollImpl(modifier, colors, state, Some(shapes), Some(Rc::new(toggle)));
}

/// The dial picker (Compose's internal `TimePickerImpl`): `shapes` given, the vibrant one. The hour and the minute
/// set apart from the dial (not by it) turn it, each on its own.
#[kompozable]
pub(crate) fn TimePickerImpl(
    state: Rc<dyn TimePickerState>,
    modifier: Modifier,
    colors: TimePickerColors,
    layout_type: TimePickerLayoutType,
    shapes: Option<TimePickerShapes>,
) {
    let a11y_services_enabled = remember_accessibility_service_state().value();
    let is_keyboard_mode = LocalInputModeManager.current().input_mode() == InputMode::Keyboard;
    let auto_switch = !a11y_services_enabled && !is_keyboard_mode;

    let user_override: UserOverride = remember(|| Rc::new(Cell::new(None)));

    let analog_state = {
        let (state, user_override) = (state.clone(), user_override.clone());
        remember_observer_keyed(state.clone(), move || AnalogTimePickerState::new(state, user_override))
    };

    {
        let (analog_state, state, user_override) = (analog_state.clone(), state.clone(), user_override.clone());
        LaunchedEffect(state.hour(), async move {
            if user_override.get() == Some(true) {
                analog_state.set_hour(state.hour());
            }
            user_override.set(Some(true));
        });
    }
    {
        let (analog_state, state) = (analog_state.clone(), state.clone());
        LaunchedEffect(state.minute(), async move {
            if user_override.get() == Some(true) {
                analog_state.set_minute(state.minute());
            }
            user_override.set(Some(true));
        });
    }

    if layout_type == TimePickerLayoutType::Vertical {
        VerticalTimePicker(analog_state, modifier, colors, auto_switch, shapes);
    } else {
        HorizontalTimePicker(analog_state, modifier, colors, auto_switch, shapes);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// TimePickerDefaults, TimeInputDefaults, TimePickerShapes, TimePickerColors, TimeInputColors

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
    /// cache): the tokens'; with [`ComposeMaterial3Flags::is_updated_timepicker_toggle_enabled`] (the default) the
    /// AM/PM toggle's selected half in the primary container's colors and its other half the lowest surface
    /// container's, else the tokens' and transparent.
    pub(crate) fn default_time_picker_colors(scheme: &ColorScheme) -> TimePickerColors {
        let updated_toggle = ComposeMaterial3Flags::is_updated_timepicker_toggle_enabled();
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
        let updated_toggle = ComposeMaterial3Flags::is_updated_timepicker_toggle_enabled();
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

// ---------------------------------------------------------------------------------------------------------------
// The state

/// The time picker state, `initial_hour`:`initial_minute` at first on a 24-hour clock or not (by default as the
/// platform's locale writes times), saved and restored (Compose's experimental `rememberTimePickerState`). Panics
/// (Compose's `require`) unless the hour is 0..=23 and the minute 0..=59.
///
/// Kotlin: `rememberTimePickerState(initialHour: Int = 0, initialMinute: Int = 0, is24Hour: Boolean = is24HourFormat): TimePickerState`
#[kompozable]
pub fn remember_time_picker_state(
    #[default(0)] initial_hour: i32,
    #[default(0)] initial_minute: i32,
    #[default(is_24_hour_format())] is_24_hour: bool,
) -> Rc<dyn TimePickerState> {
    let saver = TimePickerStateImpl::Saver();
    remember_saveable_with(&saver, move || {
        Rc::new(TimePickerStateImpl::new(initial_hour, initial_minute, is_24_hour, TimePickerSelectionMode::Hour))
    }) as Rc<dyn TimePickerState>
}

/// How a time picker is laid out (Compose's experimental value class `TimePickerLayoutType`): the hour and minute
/// beside the dial ([`Horizontal`](Self::Horizontal)) or above it ([`Vertical`](Self::Vertical)).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimePickerLayoutType(i32);

impl TimePickerLayoutType {
    /// The display beside the dial.
    pub const Horizontal: TimePickerLayoutType = TimePickerLayoutType(0);
    /// The display above the dial.
    pub const Vertical: TimePickerLayoutType = TimePickerLayoutType(1);
}

/// Compose's toString: the layout's name.
impl fmt::Display for TimePickerLayoutType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match *self {
            TimePickerLayoutType::Horizontal => "Horizontal",
            TimePickerLayoutType::Vertical => "Vertical",
            _ => "Unknown",
        })
    }
}

impl fmt::Debug for TimePickerLayoutType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// The largest hour (Compose's `MaxHourValue`).
const MaxHourValue: i32 = 23;
/// The largest minute (Compose's `MaxMinuteValue`).
const MaxMinuteValue: i32 = 59;
/// The vibrant pickers' sizes (Compose's private `VibrantTimeFieldWidth`, …): a field 100 dp wide (132 dp for a
/// 24-hour clock's display above the dial), 120 dp tall; the colon's box 16 dp; the toggle 56 by 120 dp beside the
/// fields (40 dp tall under them); with a side column the fields 136 dp tall, the wheels' items 60 dp, the column
/// 140 dp; the toggle 8 dp from the fields (16 dp from the display), the display 52 dp from the dial beside it and
/// 12 dp above it.
const VibrantTimeFieldWidth: Dp = Dp(100.0);
const VibrantTimeFieldWidthPortrait: Dp = Dp(132.0);
const VibrantTimeFieldHeight: Dp = Dp(120.0);
const VibrantSeparatorWidth: Dp = Dp(16.0);
const VibrantPeriodToggleWidth: Dp = Dp(56.0);
const VibrantPeriodToggleHeight: Dp = Dp(120.0);
const UncontainedTimeFieldHeight: Dp = Dp(136.0);
const UncontainedScrollFieldItemHeight: Dp = Dp(60.0);
const UncontainedToggleHeight: Dp = Dp(140.0);
const VibrantPeriodToggleHorizontalHeight: Dp = Dp(40.0);
const VibrantPeriodTogglePadding: Dp = Dp(8.0);
const VibrantPeriodToggleLargePadding: Dp = Dp(16.0);
const VibrantHorizontalTimePickerGap: Dp = Dp(52.0);
const VibrantVerticalTimePickerGap: Dp = Dp(12.0);

/// The state of a [`TimePicker`] or [`TimeInput`] (Compose's experimental interface `TimePickerState`): the time
/// picked (`hour` 0..=23, `minute` 0..=59), what is typed for them (`hour_input`, `minute_input`: what a time input's
/// fields hold, which may be out of range), whether it is a 24-hour clock, and which of the two is being picked.
/// [`remember_time_picker_state`] and [`TimePickerState()`](fn@TimePickerState) make the default one; shared as
/// `Rc<dyn TimePickerState>`, equal by identity.
pub trait TimePickerState: kompoz_runtime::kt::KtClassOf {
    /// The minute picked, 0..=59 (Compose's `minute`).
    fn minute(&self) -> i32;
    /// Sets the minute (Compose's `minute =`).
    fn set_minute(&self, value: i32);

    /// The hour picked, 0..=23 (Compose's `hour`).
    fn hour(&self) -> i32;
    /// Sets the hour (Compose's `hour =`).
    fn set_hour(&self, value: i32);

    /// The hour typed (Compose's `hourInput`): by default the hour.
    fn hour_input(&self) -> i32 {
        self.hour()
    }
    /// Sets the hour typed (Compose's `hourInput =`): by default the hour, if it is one of the clock's half of the
    /// day (0..=23 on a 24-hour clock; else 12..=23 in the afternoon, 0..=11 before).
    fn set_hour_input(&self, value: i32) {
        if is_valid_hour(self, value) {
            self.set_hour(value);
        }
    }

    /// The minute typed (Compose's `minuteInput`): by default the minute.
    fn minute_input(&self) -> i32 {
        self.minute()
    }
    /// Sets the minute typed (Compose's `minuteInput =`): by default the minute, if it is one (0..=59).
    fn set_minute_input(&self, value: i32) {
        if (0..=MaxMinuteValue).contains(&value) {
            self.set_minute(value);
        }
    }

    /// Whether it is a 24-hour clock (Compose's `is24hour`).
    fn is24hour(&self) -> bool;
    /// Sets whether it is a 24-hour clock (Compose's `is24hour =`).
    fn set_is24hour(&self, value: bool);

    /// Which of the hour and the minute is being picked (Compose's `selection`).
    fn selection(&self) -> TimePickerSelectionMode;
    /// Picks the hour or the minute (Compose's `selection =`).
    fn set_selection(&self, value: TimePickerSelectionMode);
}

impl PartialEq for dyn TimePickerState {
    /// The same state (Kotlin's `==` of an interface's instances without `equals`: their identity).
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self, other)
    }
}

/// Compose's extension properties of `TimePickerState`: [`is_pm`](Self::is_pm), [`is_hour_input_valid`]
/// (Self::is_hour_input_valid), [`is_minute_input_valid`](Self::is_minute_input_valid), [`is_input_valid`]
/// (Self::is_input_valid).
pub trait TimePickerStateExt: TimePickerState {
    /// Whether the hour is past noon, 12..=23 (Compose's `isPm`).
    fn is_pm(&self) -> bool {
        self.hour() >= 12
    }

    /// Whether the hour typed is an hour of the clock's half of the day (Compose's `isHourInputValid`; 1.6 holds a
    /// 12-hour clock's to its half: 12..=23 in the afternoon, 0..=11 before).
    fn is_hour_input_valid(&self) -> bool {
        is_valid_hour(self, self.hour_input())
    }

    /// Whether the minute typed is a minute, 0..=59 (Compose's `isMinuteInputValid`).
    fn is_minute_input_valid(&self) -> bool {
        (0..=MaxMinuteValue).contains(&self.minute_input())
    }

    /// Whether both are (Compose's `isInputValid`).
    fn is_input_valid(&self) -> bool {
        self.is_minute_input_valid() && self.is_hour_input_valid()
    }
}

impl<S: TimePickerState + ?Sized> TimePickerStateExt for S {}

/// Whether `hour` is an hour of `state`'s clock (Compose's private `TimePickerState.isValidHour`): 0..=23 on a
/// 24-hour clock, else the half of the day the hour is in — 12..=23 in the afternoon, 0..=11 before.
fn is_valid_hour<S: TimePickerState + ?Sized>(state: &S, hour: i32) -> bool {
    if state.is24hour() {
        (0..=MaxHourValue).contains(&hour)
    } else if state.is_pm() {
        (12..=MaxHourValue).contains(&hour)
    } else {
        (0..=11).contains(&hour)
    }
}

/// A time picker state, `initial_hour`:`initial_minute` on a 24-hour clock or not, picking the hour at first, not
/// remembered (Compose's experimental factory `TimePickerState(initialHour, initialMinute, is24Hour)`, which 1.6
/// keeps hidden for binary compatibility: its `initialSelection` overload's default). Panics (Compose's `require`)
/// unless the hour is 0..=23 and the minute 0..=59.
///
/// Kotlin: `TimePickerState(initialHour: Int, initialMinute: Int, is24Hour: Boolean): TimePickerState`
pub fn TimePickerState(initial_hour: i32, initial_minute: i32, is_24_hour: bool) -> Rc<dyn TimePickerState> {
    TimePickerStateWithSelection(initial_hour, initial_minute, is_24_hour, TimePickerSelectionMode::Hour)
}

/// A time picker state, `initial_hour`:`initial_minute` on a 24-hour clock or not, picking `initial_selection`
/// at first, not remembered (Compose's experimental factory `TimePickerState(initialHour, initialMinute, is24Hour,
/// initialSelection)`, new in 1.6). Panics (Compose's `require`) unless the hour is 0..=23 and the minute 0..=59.
///
/// Kotlin: `TimePickerState(initialHour: Int, initialMinute: Int, is24Hour: Boolean, initialSelection: TimePickerSelectionMode): TimePickerState`
pub fn TimePickerStateWithSelection(
    initial_hour: i32,
    initial_minute: i32,
    is_24_hour: bool,
    initial_selection: TimePickerSelectionMode,
) -> Rc<dyn TimePickerState> {
    Rc::new(TimePickerStateImpl::new(initial_hour, initial_minute, is_24_hour, initial_selection))
}

/// Which of the hour and the minute a time picker is picking (Compose's experimental value class
/// `TimePickerSelectionMode`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimePickerSelectionMode(i32);

impl TimePickerSelectionMode {
    /// The hour.
    pub const Hour: TimePickerSelectionMode = TimePickerSelectionMode(0);
    /// The minute.
    pub const Minute: TimePickerSelectionMode = TimePickerSelectionMode(1);

    /// Its value (Compose's `value`): 0 for the hour, 1 for the minute.
    pub fn value(&self) -> i32 {
        self.0
    }
}

/// Compose's toString: the mode's name.
impl fmt::Display for TimePickerSelectionMode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match *self {
            TimePickerSelectionMode::Hour => "Hour",
            TimePickerSelectionMode::Minute => "Minute",
            _ => "",
        })
    }
}

impl fmt::Debug for TimePickerSelectionMode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// The default state (Compose's private `TimePickerStateImpl`): snapshot states of the hour and minute and of what is
/// typed for them (setting the time sets those too), of the selection; whether it is a 24-hour clock is a plain
/// value (Compose's `var`).
struct TimePickerStateImpl {
    is24hour: Cell<bool>,
    selection: MutableState<TimePickerSelectionMode>,
    hour_state: MutableState<i32>,
    minute_state: MutableState<i32>,
    hour_input_state: MutableState<i32>,
    minute_input_state: MutableState<i32>,
}

impl TimePickerStateImpl {
    fn new(
        initial_hour: i32,
        initial_minute: i32,
        is_24_hour: bool,
        initial_selection: TimePickerSelectionMode,
    ) -> TimePickerStateImpl {
        assert!((0..=MaxHourValue).contains(&initial_hour), "initialHour should in [0..23] range");
        assert!((0..=MaxMinuteValue).contains(&initial_minute), "initialMinute should be in [0..59] range");
        TimePickerStateImpl {
            is24hour: Cell::new(is_24_hour),
            selection: mutable_state_of(initial_selection),
            hour_state: mutable_state_of(initial_hour),
            minute_state: mutable_state_of(initial_minute),
            hour_input_state: mutable_state_of(initial_hour),
            minute_input_state: mutable_state_of(initial_minute),
        }
    }

    /// Saves the hour, the minute, whether it is a 24-hour clock and (since 1.6) the selection's value (Compose's
    /// companion's `Saver()`); what was saved without the selection restores picking the hour.
    fn Saver() -> Saver<Rc<TimePickerStateImpl>> {
        Saver::new(
            |it: &Rc<TimePickerStateImpl>| {
                SavedValue::list([
                    SavedValue::Int(it.hour() as i64),
                    SavedValue::Int(it.minute() as i64),
                    SavedValue::Bool(it.is24hour()),
                    SavedValue::Int(it.selection().value() as i64),
                ])
            },
            |value| {
                let SavedValue::List(values) = value else { return None };
                let int = |v: &SavedValue| match v {
                    SavedValue::Int(i) => i32::try_from(*i).ok(),
                    _ => None,
                };
                let (hour, minute) = (int(values.first()?)?, int(values.get(1)?)?);
                let SavedValue::Bool(is_24_hour) = values.get(2)? else { return None };
                let initial_selection = if values.get(3).and_then(int) == Some(TimePickerSelectionMode::Minute.value())
                {
                    TimePickerSelectionMode::Minute
                } else {
                    TimePickerSelectionMode::Hour
                };
                Some(Rc::new(TimePickerStateImpl::new(hour, minute, *is_24_hour, initial_selection)))
            },
        )
    }
}

impl TimePickerState for TimePickerStateImpl {
    fn minute(&self) -> i32 {
        self.minute_state.get()
    }
    fn set_minute(&self, value: i32) {
        self.minute_state.set(value);
        self.minute_input_state.set(value);
    }

    fn hour(&self) -> i32 {
        self.hour_state.get()
    }
    fn set_hour(&self, value: i32) {
        self.hour_state.set(value);
        self.hour_input_state.set(value);
    }

    fn hour_input(&self) -> i32 {
        self.hour_input_state.get()
    }
    fn set_hour_input(&self, value: i32) {
        // (Compose's `super.hourInput = value`: the interface's setter)
        if is_valid_hour(self, value) {
            self.set_hour(value);
        }
        self.hour_input_state.set(value);
    }

    fn minute_input(&self) -> i32 {
        self.minute_input_state.get()
    }
    fn set_minute_input(&self, value: i32) {
        // (Compose's `super.minuteInput = value`: the interface's setter)
        if (0..=MaxMinuteValue).contains(&value) {
            self.set_minute(value);
        }
        self.minute_input_state.set(value);
    }

    fn is24hour(&self) -> bool {
        self.is24hour.get()
    }
    fn set_is24hour(&self, value: bool) {
        self.is24hour.set(value);
    }

    fn selection(&self) -> TimePickerSelectionMode {
        self.selection.get()
    }
    fn set_selection(&self, value: TimePickerSelectionMode) {
        self.selection.set(value);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The dial's state

/// Compose's `Ref<Boolean>` of whether the time was changed by the user (the picker's own changes set it false).
type UserOverride = Rc<Cell<Option<bool>>>;

/// The state of the dial (Compose's internal `AnalogTimePickerState`): `state` itself (Kotlin's `TimePickerState by
/// state`) but for the time, whose setting turns the dial too (what is typed sets the time); the dial's diameter;
/// whether the dial's numbers take the focus (`is_dial_focusable`: once the hour or minute box was activated from
/// the keyboard) and the focus requesters of the selected number, the hour and minute boxes and the AM/PM toggle,
/// which the keyboard moves the focus between; the hour's and the minute's angles and the selector's animated angle
/// (radians, 0 at 3 o'clock, clockwise).
pub(crate) struct AnalogTimePickerState {
    pub(crate) state: Rc<dyn TimePickerState>,
    pub(crate) user_override: UserOverride,
    current_diameter: MutableState<Dp>,
    is_dial_focusable: MutableState<bool>,
    pub(crate) dial_focus_requester: FocusRequester,
    pub(crate) hour_node_focus_requester: FocusRequester,
    pub(crate) minute_node_focus_requester: FocusRequester,
    pub(crate) am_pm_node_focus_requester: FocusRequester,
    hour_angle: Cell<f32>,
    minute_angle: Cell<f32>,
    /// (Compose's `private var anim by mutableStateOf(Animatable(hourAngle))`: replaced as the time is set; an
    /// animatable isn't a snapshot value here, so a snapshot counter of its replacements is what readers observe)
    anim: RefCell<Animatable<f32, AnimationVector1D>>,
    anim_generation: MutableState<u64>,
    mutex: MutatorMutex,
}

impl AnalogTimePickerState {
    pub(crate) fn new(state: Rc<dyn TimePickerState>, user_override: UserOverride) -> AnalogTimePickerState {
        let hour_angle = RadiansPerHour * (state.hour() % 12) as f32 - FullCircle / 4.0;
        let minute_angle = RadiansPerMinute * state.minute() as f32 - FullCircle / 4.0;
        AnalogTimePickerState {
            state,
            user_override,
            current_diameter: mutable_state_of(Dp(0.0)),
            hour_angle: Cell::new(hour_angle),
            minute_angle: Cell::new(minute_angle),
            is_dial_focusable: mutable_state_of(false),
            dial_focus_requester: FocusRequester::new(),
            hour_node_focus_requester: FocusRequester::new(),
            minute_node_focus_requester: FocusRequester::new(),
            am_pm_node_focus_requester: FocusRequester::new(),
            anim: RefCell::new(Animatable(hour_angle)),
            anim_generation: mutable_state_of(0),
            mutex: MutatorMutex::new(),
        }
    }

    /// Whether the dial's numbers take the focus (Compose's `isDialFocusable`).
    pub(crate) fn is_dial_focusable(&self) -> bool {
        self.is_dial_focusable.get()
    }

    pub(crate) fn set_is_dial_focusable(&self, value: bool) {
        self.is_dial_focusable.set(value);
    }

    /// Replaces the selector's animatable by one at `angle` (Compose's `anim = Animatable(angle)`).
    fn replace_anim(&self, angle: f32) {
        *self.anim.borrow_mut() = Animatable(angle);
        self.anim_generation.set(self.anim_generation.peek().wrapping_add(1));
    }

    /// The dial's diameter as last measured (Compose's `currentDiameter`).
    pub(crate) fn current_diameter(&self) -> Dp {
        self.current_diameter.get()
    }

    pub(crate) fn set_current_diameter(&self, value: Dp) {
        self.current_diameter.set(value);
    }

    /// The selector's angle (Compose's `currentAngle`).
    pub(crate) fn current_angle(&self) -> f32 {
        self.anim().value()
    }

    fn anim(&self) -> Animatable<f32, AnimationVector1D> {
        // (reading Compose's `anim` state)
        self.anim_generation.get();
        self.anim.borrow().clone()
    }

    /// Turns the selector to the picked hour or minute along `animation_spec`, if it isn't there (Compose's
    /// `animateToCurrent`).
    pub(crate) async fn animate_to_current(self: Rc<Self>, animation_spec: Arc<dyn AnimationSpec<f32>>) {
        if !self.is_updated() {
            return;
        }
        let end = if self.selection() == TimePickerSelectionMode::Hour {
            self.end_value_for_animation(self.hour_angle.get())
        } else {
            self.end_value_for_animation(self.minute_angle.get())
        };
        let anim = self.anim();
        let mutation = async move {
            named_args!(anim.animate_to(end, animation_spec = animation_spec)).await;
        };
        named_args!(self.mutex.mutate(MutatePriority::PreventUserInput, mutation)).await;
    }

    /// Whether the selector isn't headed for what is picked (Compose's private `isUpdated`).
    fn is_updated(&self) -> bool {
        let target = normalize(self.anim().target_value());
        if self.selection() == TimePickerSelectionMode::Hour && target == normalize(self.hour_angle.get()) {
            return false;
        }
        if self.selection() == TimePickerSelectionMode::Minute && target == normalize(self.minute_angle.get()) {
            return false;
        }
        true
    }

    /// The numbers on the dial (Compose's `clockFaceValues`): the minutes in fives or the hours.
    pub(crate) fn clock_face_values(&self) -> &'static [i32] {
        if self.selection() == TimePickerSelectionMode::Minute { &Minutes } else { &Hours }
    }

    /// The angle to animate to for `new`, the shorter way round from where the selector is (Compose's private
    /// `endValueForAnimation`).
    fn end_value_for_animation(&self, new: f32) -> f32 {
        let value = self.anim().value();
        // The angular difference, between -π and π.
        let mut diff = value - new;
        while diff > HalfCircle {
            diff -= FullCircle;
        }
        while diff <= -HalfCircle {
            diff += FullCircle;
        }
        value - diff
    }

    /// Takes the selector to what is picked along `animation_spec` as a gesture ends (Compose's `onGestureEnd`).
    pub(crate) async fn on_gesture_end(self: Rc<Self>, animation_spec: Arc<dyn AnimationSpec<f32>>) {
        let end = self.end_value_for_animation(if self.selection() == TimePickerSelectionMode::Hour {
            self.hour_angle.get()
        } else {
            self.minute_angle.get()
        });
        let anim = self.anim();
        let mutation = async move {
            named_args!(anim.animate_to(end, animation_spec = animation_spec)).await;
        };
        named_args!(self.mutex.mutate(MutatePriority::PreventUserInput, mutation)).await;
    }

    /// Picks the hour or the minute at `angle` (radians from 12 o'clock, clockwise) and turns the selector there, at
    /// once or (`animate`) along `animation_spec` (Compose's `rotateTo`); the user's doing.
    pub(crate) async fn rotate_to(
        self: Rc<Self>,
        angle: f32,
        animation_spec: Arc<dyn AnimationSpec<f32>>,
        animate: bool,
    ) {
        self.user_override.set(Some(false));
        let this = self.clone();
        let mutation = async move {
            if this.selection() == TimePickerSelectionMode::Hour {
                this.hour_angle.set((to_hour(angle) % 12) as f32 * RadiansPerHour);
                this.state.set_hour_input(to_hour(this.hour_angle.get()) % 12 + if this.is_pm() { 12 } else { 0 });
            } else {
                this.minute_angle.set(to_minute(angle) as f32 * RadiansPerMinute);
                this.state.set_minute_input(to_minute(this.minute_angle.get()));
            }

            let anim = this.anim();
            if !animate {
                anim.snap_to(offset_angle(angle)).await;
            } else {
                let end_angle = this.end_value_for_animation(offset_angle(angle));
                named_args!(anim.animate_to(end_angle, animation_spec = animation_spec)).await;
            }
        };
        named_args!(self.mutex.mutate(MutatePriority::UserInput, mutation)).await;
    }
}

/// `TimePickerState by state`, but for the time: setting it sets its angle, and the selector there at once if it is
/// being picked; what is typed is the state's, and setting it sets the time (Compose 1.6's overrides: the hour and
/// the minute themselves turn the dial, whoever sets them).
impl TimePickerState for AnalogTimePickerState {
    fn minute(&self) -> i32 {
        self.state.minute()
    }
    fn set_minute(&self, value: i32) {
        self.minute_angle.set(RadiansPerMinute * value as f32 - FullCircle / 4.0);
        self.state.set_minute(value);
        if self.selection() == TimePickerSelectionMode::Minute {
            self.replace_anim(self.minute_angle.get());
        }
    }

    fn minute_input(&self) -> i32 {
        self.state.minute_input()
    }
    fn set_minute_input(&self, value: i32) {
        self.set_minute(value);
    }

    fn hour(&self) -> i32 {
        self.state.hour()
    }
    fn set_hour(&self, value: i32) {
        self.hour_angle.set(RadiansPerHour * (value % 12) as f32 - FullCircle / 4.0);
        self.state.set_hour(value);
        if self.selection() == TimePickerSelectionMode::Hour {
            self.replace_anim(self.hour_angle.get());
        }
    }

    fn hour_input(&self) -> i32 {
        self.state.hour_input()
    }
    fn set_hour_input(&self, value: i32) {
        self.set_hour(value);
    }

    fn is24hour(&self) -> bool {
        self.state.is24hour()
    }
    fn set_is24hour(&self, value: bool) {
        self.state.set_is24hour(value);
    }
    fn selection(&self) -> TimePickerSelectionMode {
        self.state.selection()
    }
    fn set_selection(&self, value: TimePickerSelectionMode) {
        self.state.set_selection(value);
    }
}

/// As it enters the composition, the angles of the state's time and the selector at the one being picked.
impl RememberObserver for AnalogTimePickerState {
    fn on_remembered(&self) {
        self.hour_angle.set(RadiansPerHour * (self.state.hour() % 12) as f32 - FullCircle / 4.0);
        self.minute_angle.set(RadiansPerMinute * self.state.minute() as f32 - FullCircle / 4.0);
        self.replace_anim(if self.state.selection() == TimePickerSelectionMode::Hour {
            self.hour_angle.get()
        } else {
            self.minute_angle.get()
        });
    }
}

/// `angle` in 0..2π (Compose's private `Float.normalize`, in doubles as Kotlin's `% (2 * PI)` is).
fn normalize(angle: f32) -> f32 {
    let mut normalized_angle = angle as f64 % (2.0 * std::f64::consts::PI);
    if normalized_angle < 0.0 {
        normalized_angle += 2.0 * std::f64::consts::PI;
    }
    normalized_angle as f32
}

/// The hour (0..=11) an angle from 3 o'clock points at (Compose's private `Float.toHour`).
fn to_hour(angle: f32) -> i32 {
    let hour_offset: f32 = RadiansPerHour / 2.0;
    let total_offset = hour_offset as f64 + QuarterCircle;
    ((angle as f64 + total_offset) / RadiansPerHour as f64) as i32 % 12
}

/// The minute (0..=59) an angle from 3 o'clock points at (Compose's private `Float.toMinute`).
fn to_minute(angle: f32) -> i32 {
    let minute_offset: f32 = RadiansPerMinute / 2.0;
    let total_offset = minute_offset as f64 + QuarterCircle;
    ((angle as f64 + total_offset) / RadiansPerMinute as f64) as i32 % 60
}

/// An angle from 12 o'clock as one from 3 o'clock, in 0..2π (Compose's private `offsetAngle`).
fn offset_angle(angle: f32) -> f32 {
    let ret = angle + QuarterCircle as f32;
    if ret < 0.0 { ret + FullCircle } else { ret }
}

/// The hour shown (Compose's internal `TimePickerState.hourForDisplay`): 0..=23 on a 24-hour clock, else 1..=12.
pub(crate) fn hour_for_display(state: &dyn TimePickerState) -> i32 {
    if state.is24hour() {
        state.hour() % 24
    } else if state.hour() % 12 == 0 {
        12
    } else if state.is_pm() {
        state.hour() - 12
    } else {
        state.hour()
    }
}

/// On a 24-hour clock's hours, the ring at (`x`, `y`) picks the hour's half of the day: the inner ring (nearer
/// `center` than `max_dist`) the afternoon's (Compose's private `TimePickerState.moveSelector`).
fn move_selector(state: &dyn TimePickerState, x: f32, y: f32, max_dist: f32, center: IntOffset) {
    if state.selection() == TimePickerSelectionMode::Hour && state.is24hour() {
        let current_dist = dist(x, y, center.x, center.y);
        if state.is_pm() {
            state.set_hour(state.hour() - if current_dist >= max_dist { 12 } else { 0 });
        } else {
            state.set_hour(state.hour() + if current_dist < max_dist { 12 } else { 0 });
        }
    }
}

/// A tap on the dial at (`x`, `y`) (Compose's private `AnalogTimePickerState.onTap`): picks the nearest hour or
/// five minutes, turns the selector there along `animation_spec`, and with `auto_switch_to_minute` moves on to the
/// minutes (from the hours a tenth of a second later).
async fn on_tap(
    state: Rc<AnalogTimePickerState>,
    x: f32,
    y: f32,
    max_dist: f32,
    auto_switch_to_minute: bool,
    center: IntOffset,
    animation_spec: Arc<dyn AnimationSpec<f32>>,
) {
    let mut angle = atan(y - center.y as f32, x - center.x as f32);
    if state.selection() == TimePickerSelectionMode::Minute {
        angle = (angle / RadiansPerMinute / 5.0).round_ties_even() * 5.0 * RadiansPerMinute;
    } else {
        angle = (angle / RadiansPerHour).round_ties_even() * RadiansPerHour;
    }

    move_selector(&*state, x, y, max_dist, center);
    state.clone().rotate_to(angle, animation_spec, true).await;

    if state.selection() == TimePickerSelectionMode::Hour && auto_switch_to_minute {
        delay_ms(100).await;
    }

    if auto_switch_to_minute {
        state.set_selection(TimePickerSelectionMode::Minute);
    }
}

/// Where the selector's middle is on the dial (Compose's internal `AnalogTimePickerState.selectorPos`): on the
/// outer ring, or the inner one for a 24-hour clock's afternoon hours.
pub(crate) fn selector_pos(state: &AnalogTimePickerState) -> DpOffset {
    let current_diameter = state.current_diameter();
    let scale: f32 = current_diameter / TimePickerTokens::ClockDialContainerSize;
    let handle_radius_dp = (TimePickerTokens::ClockDialSelectorHandleContainerSize / 2.0) * scale;
    let ring = if state.is24hour() && state.is_pm() && state.selection() == TimePickerSelectionMode::Hour {
        current_diameter * InnerCircleToSizeRatio
    } else {
        current_diameter * OuterCircleToSizeRatio
    };
    let selector_length = (ring - handle_radius_dp).coerce_at_least(Dp(0.0));

    let length = selector_length + handle_radius_dp;
    let current_angle = state.current_angle();
    let offset_x = length * cosf(current_angle) + current_diameter / 2.0;
    let offset_y = length * sinf(current_angle) + current_diameter / 2.0;

    DpOffset::new(offset_x, offset_y)
}

// ---------------------------------------------------------------------------------------------------------------
// The layouts

/// Compose's private `TimePickerShapes?.orVibrant(default, vibrant)`: `vibrant` for a vibrant picker (one given
/// shapes), else `default`.
fn or_vibrant<T>(shapes: &Option<TimePickerShapes>, default: T, vibrant: T) -> T {
    if shapes.is_none() { default } else { vibrant }
}

/// The display above the dial (Compose's internal `VerticalTimePicker`), a traversal group; a vibrant one 12 dp above
/// the dial with no margin under it.
#[kompozable]
pub(crate) fn VerticalTimePicker(
    state: Rc<AnalogTimePickerState>,
    modifier: Modifier,
    colors: TimePickerColors,
    auto_switch_to_minute: bool,
    shapes: Option<TimePickerShapes>,
) {
    Column(
        modifier = modifier.semantics(|s| s.set_is_traversal_group(true)),
        horizontal_alignment = Alignment::CenterHorizontally,
        content = move || {
            VerticalClockDisplay(state.clone(), colors, shapes.clone());
            Spacer(Modifier.height(or_vibrant(&shapes, ClockDisplayBottomMargin, VibrantVerticalTimePickerGap)));
            ClockFace(
                Modifier.size(TimePickerTokens::ClockDialContainerSize),
                state.clone(),
                colors,
                auto_switch_to_minute,
            );
            Spacer(Modifier.height(or_vibrant(&shapes, ClockFaceBottomMargin, Dp(0.0))));
        },
    );
}

/// The display beside the dial (Compose's internal `HorizontalTimePicker`), a traversal group; the dial as large as
/// the height lets it be ([`ClockFaceSizeModifier`]), a vibrant one its full size 52 dp from the display.
#[kompozable]
pub(crate) fn HorizontalTimePicker(
    state: Rc<AnalogTimePickerState>,
    modifier: Modifier,
    colors: TimePickerColors,
    auto_switch_to_minute: bool,
    shapes: Option<TimePickerShapes>,
) {
    Row(
        modifier = modifier.semantics(|s| s.set_is_traversal_group(true)),
        vertical_alignment = Alignment::CenterVertically,
        content = move || {
            HorizontalClockDisplay(state.clone(), colors, shapes.clone());
            Spacer(Modifier.width(or_vibrant(&shapes, ClockDisplayBottomMargin, VibrantHorizontalTimePickerGap)));
            ClockFace(
                if shapes.is_some() {
                    Modifier.size(TimePickerTokens::ClockDialContainerSize)
                } else {
                    Modifier.then_element(ClockFaceSizeModifier)
                },
                state.clone(),
                colors,
                auto_switch_to_minute,
            );
        },
    );
}

/// Whether a key typed into the hour field moves on to the minute (Compose's private `shouldSwitchFocusToMinute`): a
/// digit typed with the caret after a full field of an hour of the clock (1..=12, or 0..=23 on a 24-hour clock).
fn should_switch_focus_to_minute(
    event: &KeyEvent,
    hour_state: &TextFieldState,
    time_picker_state: &dyn TimePickerState,
) -> bool {
    // Zero == 48, Nine == 57
    let is_digit = (48..=57).contains(&event.utf16_code_point);
    let text = hour_state.text();
    let is_cursor_at_end = utf16_index(&text, hour_state.selection().start) == 2 && utf16_len(&text) == 2;
    let is_valid_hour = kotlin_to_int_or_null(&text).is_some_and(|it| {
        (time_picker_state.is24hour() && (0..=23).contains(&it))
            || (!time_picker_state.is24hour() && (1..=12).contains(&it))
    });

    is_digit && is_cursor_at_end && is_valid_hour
}

/// The time input (Compose's private `TimeInputImpl`): the hour and minute fields left to right whatever the layout
/// direction, a colon between them; beside them a side column of the AM/PM toggle and `toggle` where there is one,
/// else on a 12-hour clock the AM/PM toggle. What the fields hold is remembered (saved) apart from the state, filtered
/// by [`TimeInputTransformation`]s, and set again from the state when its time changes not by typing (the caret
/// before it). `shapes` given, the vibrant one: larger fields (taller with a side column), the display large style.
#[kompozable]
fn TimeInputImpl(
    modifier: Modifier,
    colors: TimeInputColors,
    time_picker_state: Rc<dyn TimePickerState>,
    shapes: Option<TimePickerShapes>,
    toggle: Option<Rc<dyn Fn()>>,
) {
    let locale = default_locale();
    let hour_text_value: Rc<dyn Fn() -> String> = {
        let (state, locale) = (time_picker_state.clone(), locale.clone());
        Rc::new(move || {
            let hour = if state.is_hour_input_valid() { hour_for_display(&*state) } else { state.hour_input() };
            to_local_string_min(hour, 2, &locale)
        })
    };
    let minute_text_value: Rc<dyn Fn() -> String> = {
        let state = time_picker_state.clone();
        Rc::new(move || {
            let minute = if state.is_minute_input_valid() { state.minute() } else { state.minute_input() };
            to_local_string_min(minute, 2, &locale)
        })
    };

    let hour_state = remember_text_field_state(hour_text_value(), TextRange::Zero);
    let minute_state = remember_text_field_state(minute_text_value(), TextRange::Zero);

    let hour_user_override: UserOverride = remember(|| Rc::new(Cell::new(None)));
    let minute_user_override: UserOverride = remember(|| Rc::new(Cell::new(None)));

    // This is for manual overrides of the hour field
    {
        let (user_override, field) = (hour_user_override.clone(), hour_state.clone());
        LaunchedEffect(time_picker_state.hour(), async move {
            if user_override.get() == Some(true) {
                let text = hour_text_value();
                if field.text() != text {
                    field.edit(|b| {
                        let length = b.length();
                        b.replace(0, length, &text);
                        b.place_cursor_before_char_at(0);
                    });
                }
            }
            user_override.set(Some(true));
        });
    }
    // This is for manual overrides of the minute field
    {
        let (user_override, field) = (minute_user_override.clone(), minute_state.clone());
        LaunchedEffect(time_picker_state.minute(), async move {
            if user_override.get() == Some(true) {
                let text = minute_text_value();
                if field.text() != text {
                    field.edit(|b| {
                        let length = b.length();
                        b.replace(0, length, &text);
                        b.place_cursor_before_char_at(0);
                    });
                }
            }
            user_override.set(Some(true));
        });
    }

    let has_side_control_column = toggle.is_some();
    let field_height = if has_side_control_column { UncontainedTimeFieldHeight } else { VibrantTimeFieldHeight };

    Row(
        modifier = modifier.semantics(|s| s.set_is_traversal_group(true)),
        vertical_alignment = Alignment::Top,
        content = move || {
            let text_style = named_args!(
                or_vibrant(
                    &shapes,
                    TimeInputTokens::TimeFieldLabelTextFont.value(),
                    TypographyKeyTokens::DisplayLarge.value(),
                )
                .copy(text_align = TextAlign::Center, color = colors.time_selector_content_color_for(true))
            );

            let a11y_services_enabled = remember_accessibility_service_state().value();
            let error_handler = remember_time_input_error_handler(a11y_services_enabled);

            let transformation_key = |user_override: &UserOverride| {
                (
                    Rc::as_ptr(&time_picker_state) as *const () as usize,
                    Rc::as_ptr(user_override) as usize,
                    a11y_services_enabled,
                    Rc::as_ptr(&error_handler) as *const () as usize,
                )
            };
            let hour_input_transformation = {
                let (state, user_override, errors) =
                    (time_picker_state.clone(), hour_user_override.clone(), error_handler.clone());
                remember_keyed(transformation_key(&hour_user_override), move || {
                    InputTransformation::of(TimeInputTransformation {
                        time_picker_selection: TimePickerSelectionMode::Hour,
                        time_picker_state: state,
                        user_override,
                        a11y_services_enabled,
                        error_handler: errors,
                    })
                })
            };
            let minute_input_transformation = {
                let (state, user_override, errors) =
                    (time_picker_state.clone(), minute_user_override.clone(), error_handler.clone());
                remember_keyed(transformation_key(&minute_user_override), move || {
                    InputTransformation::of(TimeInputTransformation {
                        time_picker_selection: TimePickerSelectionMode::Minute,
                        time_picker_state: state,
                        user_override,
                        a11y_services_enabled,
                        error_handler: errors,
                    })
                })
            };

            {
                let (state, shapes, hour_state, minute_state) =
                    (time_picker_state.clone(), shapes.clone(), hour_state.clone(), minute_state.clone());
                KompozitionLocalProvider(
                    &[
                        LocalTextStyle.provides(text_style),
                        // Always display the time input text field from left to right.
                        LocalLayoutDirection.provides(LayoutDirection::Ltr),
                    ],
                    move || {
                        let (state, shapes, hour_state, minute_state) =
                            (state.clone(), shapes.clone(), hour_state.clone(), minute_state.clone());
                        let (hour_input_transformation, minute_input_transformation) =
                            (hour_input_transformation.clone(), minute_input_transformation.clone());
                        Row(content = move || {
                            let (switch_state, switch_field) = (state.clone(), hour_state.clone());
                            let next_state = state.clone();
                            TimePickerTextField(
                                Modifier.on_key_event(move |event: &KeyEvent| {
                                    let switch_focus =
                                        should_switch_focus_to_minute(event, &switch_field, &*switch_state);

                                    if switch_focus && switch_state.is_hour_input_valid() {
                                        switch_state.set_selection(TimePickerSelectionMode::Minute);
                                    }

                                    false
                                }),
                                hour_state.clone(),
                                state.clone(),
                                TimePickerSelectionMode::Hour,
                                KeyboardOptions(ime_action = ImeAction::Next, keyboard_type = KeyboardType::Number),
                                Some(Rc::new(move |_: &dyn Fn()| {
                                    if next_state.is_hour_input_valid() {
                                        next_state.set_selection(TimePickerSelectionMode::Minute);
                                    }
                                })),
                                Some(hour_input_transformation.clone()),
                                colors,
                                shapes.clone(),
                                field_height,
                            );
                            DisplaySeparator(Modifier.size_wh(
                                or_vibrant(&shapes, DisplaySeparatorWidth, VibrantSeparatorWidth),
                                or_vibrant(&shapes, TimeInputTokens::PeriodSelectorContainerHeight, field_height),
                            ));
                            TimePickerTextField(
                                Modifier,
                                minute_state.clone(),
                                state.clone(),
                                TimePickerSelectionMode::Minute,
                                KeyboardOptions(ime_action = ImeAction::Done, keyboard_type = KeyboardType::Number),
                                None,
                                Some(minute_input_transformation.clone()),
                                colors,
                                shapes.clone(),
                                field_height,
                            );
                        });
                    },
                );
            }

            let start_padding = if ComposeMaterial3Flags::is_updated_timepicker_toggle_enabled() {
                PeriodTogglePaddingSmall
            } else {
                PeriodTogglePaddingOld
            };

            if let Some(toggle) = &toggle {
                SideControlColumn(
                    Modifier
                        .padding_sides(start = or_vibrant(&shapes, start_padding, PeriodTogglePaddingSmall))
                        .height(UncontainedToggleHeight),
                    time_picker_state.clone(),
                    None,
                    colors,
                    shapes.clone(),
                    Some(toggle.clone()),
                );
            } else if !time_picker_state.is24hour() {
                let (state, shapes) = (time_picker_state.clone(), shapes.clone());
                Box(
                    modifier =
                        Modifier.padding_sides(start = or_vibrant(&shapes, start_padding, VibrantPeriodTogglePadding)),
                    content = move || {
                        VerticalPeriodToggle(
                            Modifier.size_wh(
                                or_vibrant(
                                    &shapes,
                                    TimeInputTokens::PeriodSelectorContainerWidth,
                                    VibrantPeriodToggleWidth,
                                ),
                                or_vibrant(
                                    &shapes,
                                    TimeInputTokens::PeriodSelectorContainerHeight,
                                    VibrantPeriodToggleHeight,
                                ),
                            ),
                            state.clone(),
                            None,
                            colors,
                            shapes.clone(),
                        );
                    },
                );
            }
        },
    );
}

/// The scroll input (Compose's private `TimeScrollImpl`): two [`ScrollFieldImpl`]s 100 dp wide left to right
/// whatever the layout direction, the hours (1..=12 in a 12-hour clock's order, or 0..=23) and the minutes, a colon
/// between them; beside them a side column of the AM/PM toggle and `toggle` where there is one (taller wheels of
/// taller items), else on a 12-hour clock the AM/PM toggle. Each wheel's settled option sets the state's hour (in the
/// half of the day it is in) or minute, and the state's time set elsewhere scrolls them there (the minutes' unless
/// they are scrolling).
#[kompozable]
fn TimeScrollImpl(
    modifier: Modifier,
    colors: TimePickerColors,
    state: Rc<dyn TimePickerState>,
    shapes: Option<TimePickerShapes>,
    toggle: Option<Rc<dyn Fn()>>,
) {
    // A 12-hour clock's wheel holds 1..=12: option 0 is one o'clock, 11 twelve.
    let hour_index = |state: &dyn TimePickerState| {
        if state.is24hour() {
            state.hour()
        } else {
            match state.hour() % 12 {
                0 => 11,
                it => it - 1,
            }
        }
    };
    let hour_state = remember_scroll_field_state(if state.is24hour() { 24 } else { 12 }, index = hour_index(&*state));
    let minute_state = remember_scroll_field_state(60, index = state.minute());

    {
        let (state, field) = (state.clone(), hour_state.clone());
        LaunchedEffect(hour_state.selected_option(), async move {
            let selected_option = field.selected_option();
            let new_hour = if state.is24hour() {
                selected_option
            } else {
                let base = (selected_option + 1) % 12;
                let am_pm_offset = if state.is_pm() { 12 } else { 0 };

                base + am_pm_offset
            };
            state.set_hour(new_hour);
        });
    }

    {
        let (state, field) = (state.clone(), minute_state.clone());
        LaunchedEffect(minute_state.selected_option(), async move { state.set_minute(field.selected_option()) });
    }

    {
        let (state, field) = (state.clone(), hour_state.clone());
        LaunchedEffect(state.hour(), async move {
            let target_index = hour_index(&*state);
            field.scroll_to_option(target_index).await;
        });
    }

    {
        let (state, field) = (state.clone(), minute_state.clone());
        LaunchedEffect(state.minute(), async move {
            if field.selected_option() != state.minute() && !field.is_scroll_in_progress() {
                field.scroll_to_option(state.minute()).await;
            }
        });
    }

    let has_side_control_column = toggle.is_some();
    let field_height = if has_side_control_column { UncontainedTimeFieldHeight } else { VibrantTimeFieldHeight };

    // The side column's wheels are taller: their items too, the selected one centered.
    let item_height =
        if has_side_control_column { UncontainedScrollFieldItemHeight } else { ScrollFieldDefaults::ItemHeight };

    Row(
        modifier = modifier.semantics(|s| s.set_is_traversal_group(true)),
        vertical_alignment = Alignment::Top,
        content = move || {
            let text_style = named_args!(
                or_vibrant(
                    &shapes,
                    TimeInputTokens::TimeFieldLabelTextFont.value(),
                    TypographyKeyTokens::DisplayLarge.value(),
                )
                .copy(text_align = TextAlign::Center, color = colors.time_selector_content_color_for(true))
            );

            let a11y_services_enabled = remember_accessibility_service_state().value();
            // (Compose remembers the error handler here too, unused: kept for the same slots)
            remember_time_input_error_handler(a11y_services_enabled);
            let hour_selection_description = get_string(Strings::TimePickerHourSelection);
            let minute_selection_description = get_string(Strings::TimePickerMinuteSelection);
            let hour_suffix = get_string(if state.is24hour() {
                Strings::TimePicker24HourSuffix
            } else {
                Strings::TimePickerHourSuffix
            });
            let minute_suffix = get_string(Strings::TimePickerMinuteSuffix);

            {
                let (state, shapes, hour_state, minute_state) =
                    (state.clone(), shapes.clone(), hour_state.clone(), minute_state.clone());
                KompozitionLocalProvider(
                    &[
                        LocalTextStyle.provides(text_style),
                        // Always display the time input text field from left to right.
                        LocalLayoutDirection.provides(LayoutDirection::Ltr),
                    ],
                    move || {
                        let is_24_hour = state.is24hour();
                        let hour_suffix = hour_suffix.clone();
                        ScrollFieldImpl(
                            hour_state.clone(),
                            Some(hour_selection_description.clone()),
                            Modifier.size_wh(Dp(100.0), field_height),
                            true,
                            ScrollFieldDefaults.colors(),
                            Rc::new(move |index: i32| {
                                format_string(&hour_suffix, &[&if is_24_hour { index } else { index + 1 }])
                            }),
                            item_height,
                            None,
                            Some(Rc::new(move |index: i32, selected: bool, enabled: bool| {
                                ScrollFieldDefaults.Item(
                                    if is_24_hour { index } else { index + 1 },
                                    selected,
                                    enabled = enabled,
                                );
                            })),
                        );

                        DisplaySeparator(Modifier.size_wh(
                            or_vibrant(&shapes, DisplaySeparatorWidth, VibrantSeparatorWidth),
                            or_vibrant(&shapes, TimeInputTokens::PeriodSelectorContainerHeight, field_height),
                        ));

                        let minute_suffix = minute_suffix.clone();
                        ScrollFieldImpl(
                            minute_state.clone(),
                            Some(minute_selection_description.clone()),
                            Modifier.size_wh(Dp(100.0), field_height),
                            true,
                            ScrollFieldDefaults.colors(),
                            Rc::new(move |index: i32| format_string(&minute_suffix, &[&index])),
                            item_height,
                            None,
                            None,
                        );
                    },
                );
            }

            let start_padding = if ComposeMaterial3Flags::is_updated_timepicker_toggle_enabled() {
                PeriodTogglePaddingSmall
            } else {
                PeriodTogglePaddingOld
            };

            if let Some(toggle) = &toggle {
                SideControlColumn(
                    Modifier
                        .padding_sides(start = or_vibrant(&shapes, start_padding, PeriodTogglePaddingSmall))
                        .height(UncontainedToggleHeight),
                    state.clone(),
                    None,
                    colors.to_time_input_colors(),
                    shapes.clone(),
                    Some(toggle.clone()),
                );
            } else if !state.is24hour() {
                let (state, shapes) = (state.clone(), shapes.clone());
                let colors = colors.to_time_input_colors();
                Box(
                    modifier =
                        Modifier.padding_sides(start = or_vibrant(&shapes, start_padding, VibrantPeriodTogglePadding)),
                    content = move || {
                        VerticalPeriodToggle(
                            Modifier.size_wh(
                                or_vibrant(
                                    &shapes,
                                    TimeInputTokens::PeriodSelectorContainerWidth,
                                    VibrantPeriodToggleWidth,
                                ),
                                or_vibrant(
                                    &shapes,
                                    TimeInputTokens::PeriodSelectorContainerHeight,
                                    VibrantPeriodToggleHeight,
                                ),
                            ),
                            state.clone(),
                            None,
                            colors,
                            shapes.clone(),
                        );
                    },
                );
            }
        },
    );
}

/// The display beside the dial (Compose's private `HorizontalClockDisplay`): the hour and minute, on a 12-hour clock
/// the AM/PM toggle 16 dp under them (40 dp tall in a vibrant picker).
#[kompozable]
fn HorizontalClockDisplay(
    state: Rc<AnalogTimePickerState>,
    colors: TimePickerColors,
    shapes: Option<TimePickerShapes>,
) {
    Column(
        vertical_arrangement = Arrangement::Center,
        content = move || {
            ClockDisplayNumbers(state.clone(), colors, shapes.clone());
            if !state.is24hour() {
                let (state, shapes) = (state.clone(), shapes.clone());
                Box(
                    modifier = Modifier.padding_sides(top = VibrantPeriodToggleLargePadding),
                    content = move || {
                        HorizontalPeriodToggle(
                            Modifier.size_wh(
                                TimePickerTokens::PeriodSelectorHorizontalContainerWidth,
                                or_vibrant(
                                    &shapes,
                                    TimePickerTokens::PeriodSelectorHorizontalContainerHeight,
                                    VibrantPeriodToggleHorizontalHeight,
                                ),
                            ),
                            state.clone(),
                            Some(state.clone()),
                            colors.to_time_input_colors(),
                            shapes.clone(),
                        );
                    },
                );
            }
        },
    );
}

/// The display above the dial (Compose's private `VerticalClockDisplay`): the hour and minute, on a 12-hour clock the
/// AM/PM toggle beside them (4 dp off with the updated toggle, 12 dp without; 16 dp in a vibrant picker).
#[kompozable]
fn VerticalClockDisplay(state: Rc<AnalogTimePickerState>, colors: TimePickerColors, shapes: Option<TimePickerShapes>) {
    let start_padding = if ComposeMaterial3Flags::is_updated_timepicker_toggle_enabled() {
        PeriodTogglePaddingSmall
    } else {
        PeriodTogglePaddingOld
    };

    Row(
        horizontal_arrangement = Arrangement::Center,
        content = move || {
            ClockDisplayNumbers(state.clone(), colors, shapes.clone());
            if !state.is24hour() {
                let (state, shapes) = (state.clone(), shapes.clone());
                Box(
                    modifier = Modifier
                        .padding_sides(start = or_vibrant(&shapes, start_padding, VibrantPeriodToggleLargePadding)),
                    content = move || {
                        VerticalPeriodToggle(
                            Modifier.size_wh(
                                or_vibrant(
                                    &shapes,
                                    TimePickerTokens::PeriodSelectorVerticalContainerWidth,
                                    VibrantPeriodToggleWidth,
                                ),
                                or_vibrant(
                                    &shapes,
                                    TimePickerTokens::PeriodSelectorVerticalContainerHeight,
                                    VibrantPeriodToggleHeight,
                                ),
                            ),
                            state.clone(),
                            Some(state.clone()),
                            colors.to_time_input_colors(),
                            shapes.clone(),
                        );
                    },
                );
            }
        },
    );
}

/// The hour and minute boxes, a colon between them, left to right whatever the layout direction (Compose's private
/// `ClockDisplayNumbers`): the vibrant ones 100 dp wide (132 dp on a 24-hour clock's display above the dial). Their
/// focus requesters are the dial state's (the keyboard moves the focus to them); a box taking the focus makes the
/// dial's numbers unfocusable, activating one makes them focusable again (the minute box's down then the dial).
#[kompozable]
fn ClockDisplayNumbers(state: Rc<AnalogTimePickerState>, colors: TimePickerColors, shapes: Option<TimePickerShapes>) {
    let is_portrait = default_time_picker_layout_type() == TimePickerLayoutType::Vertical;

    let vibrant_selector_width =
        if is_portrait && state.is24hour() { VibrantTimeFieldWidthPortrait } else { VibrantTimeFieldWidth };

    let on_activate: Rc<dyn Fn()> = {
        let state = state.clone();
        Rc::new(move || state.set_is_dial_focusable(true))
    };

    KompozitionLocalProvider(
        &[
            LocalTextStyle.provides(TimePickerTokens::TimeSelectorLabelTextFont.value()),
            // Always display the TimeSelectors from left to right.
            LocalLayoutDirection.provides(LayoutDirection::Ltr),
        ],
        move || {
            let (state, shapes, on_activate) = (state.clone(), shapes.clone(), on_activate.clone());
            Row(content = move || {
                let input_colors = colors.to_time_input_colors();
                let size = Modifier.size_wh(
                    or_vibrant(&shapes, TimePickerTokens::TimeSelectorContainerWidth, vibrant_selector_width),
                    or_vibrant(&shapes, TimePickerTokens::TimeSelectorContainerHeight, VibrantTimeFieldHeight),
                );
                let hour_focus = state.clone();
                TimeSelector(
                    size.clone()
                        .on_focus_changed(move |focus_state| {
                            if focus_state.is_focused() {
                                hour_focus.set_is_dial_focusable(false);
                            }
                        })
                        .focus_requester(&state.hour_node_focus_requester),
                    hour_for_display(&*state),
                    state.clone(),
                    TimePickerSelectionMode::Hour,
                    input_colors,
                    true,
                    shapes.clone(),
                    on_activate.clone(),
                );
                DisplaySeparator(Modifier.size_wh(
                    or_vibrant(&shapes, DisplaySeparatorWidth, VibrantSeparatorWidth),
                    or_vibrant(
                        &shapes,
                        TimePickerTokens::PeriodSelectorVerticalContainerHeight,
                        VibrantTimeFieldHeight,
                    ),
                ));
                let (minute_focus, minute_down) = (state.clone(), state.clone());
                TimeSelector(
                    size.on_focus_changed(move |focus_state| {
                        if focus_state.is_focused() {
                            minute_focus.set_is_dial_focusable(false);
                        }
                    })
                    .focus_properties(move |p| {
                        if minute_down.is_dial_focusable() {
                            p.down = minute_down.dial_focus_requester.clone();
                        }
                    })
                    .focus_requester(&state.minute_node_focus_requester),
                    state.minute(),
                    state.clone(),
                    TimePickerSelectionMode::Minute,
                    input_colors,
                    true,
                    shapes.clone(),
                    on_activate.clone(),
                );
            });
        },
    );
}

/// Whether a period toggle's child is the line between its halves (Compose's `layoutId == "Spacer"`).
fn is_spacer(measurable: &dyn Measurable) -> bool {
    measurable.layout_id().is_some_and(|id| id.is(&"Spacer"))
}

/// Whether the AM/PM toggle is the updated one, two toggle buttons (Compose's `useUpdatedToggle`): with the flag on,
/// or in a vibrant picker.
fn use_updated_toggle(shapes: &Option<TimePickerShapes>) -> bool {
    ComposeMaterial3Flags::is_updated_timepicker_toggle_enabled() || or_vibrant(shapes, false, true)
}

/// AM beside PM (Compose's private `HorizontalPeriodToggle`): the updated toggle's halves `gap` apart (4 dp, 16 dp in
/// a vibrant picker), each at most half the width; the old one's each half the width, the line between them over
/// their edge.
#[kompozable]
fn HorizontalPeriodToggle(
    modifier: Modifier,
    state: Rc<dyn TimePickerState>,
    analog: Option<Rc<AnalogTimePickerState>>,
    colors: TimeInputColors,
    shapes: Option<TimePickerShapes>,
) {
    let updated = use_updated_toggle(&shapes);
    let vibrant = shapes.is_some();
    let measure_policy =
        measure_policy(move |scope: &MeasureScope, measurables: &[&dyn Measurable], constraints: Constraints| {
            if updated {
                let gap = if vibrant {
                    scope.round_to_px(VibrantSeparatorWidth)
                } else {
                    scope.round_to_px(PeriodTogglePaddingSmall)
                };
                let items: Vec<_> = measurables
                    .iter()
                    .map(|item| {
                        item.measure(named_args!(constraints.copy(
                            min_width = 0,
                            min_height = 0,
                            max_width = ((constraints.max_width - gap) / 2).max(0),
                        )))
                    })
                    .collect();
                scope.layout(constraints.max_width, constraints.max_height, move |p| {
                    p.place(&items[0], 0, 0);
                    p.place(&items[1], items[0].width() + gap, 0);
                })
            } else {
                let spacer = measurables.iter().copied().find(|m| is_spacer(*m)).expect("the period toggle's spacer");
                let spacer_placeable =
                    spacer.measure(named_args!(constraints.copy(
                        min_width = 0,
                        max_width = scope.round_to_px(TimePickerTokens::PeriodSelectorOutlineWidth)
                    )));

                let items: Vec<_> = measurables
                    .iter()
                    .copied()
                    .filter(|m| !is_spacer(*m))
                    .map(|item| {
                        item.measure(named_args!(
                            constraints.copy(min_width = 0, max_width = constraints.max_width / 2)
                        ))
                    })
                    .collect();

                scope.layout(constraints.max_width, constraints.max_height, move |p| {
                    p.place(&items[0], 0, 0);
                    p.place(&items[1], items[0].width(), 0);
                    p.place(&spacer_placeable, items[0].width() - spacer_placeable.width() / 2, 0);
                })
            }
        });

    let shape = period_toggle_shape(&shapes);
    PeriodToggleImpl(
        modifier,
        state,
        analog,
        colors,
        Rc::new(measure_policy),
        Arc::new(shapes::start(&shape, CornerSize::dp(Dp(0.0)))),
        Arc::new(shapes::end(&shape, CornerSize::dp(Dp(0.0)))),
        shapes,
        None,
    );
}

/// AM above PM (Compose's private `VerticalPeriodToggle`): the updated toggle's halves `gap` apart (4 dp, 8 dp in a
/// vibrant picker), each at most half the height; the old one's each half the height, the line between them over
/// their edge.
#[kompozable]
fn VerticalPeriodToggle(
    modifier: Modifier,
    state: Rc<dyn TimePickerState>,
    analog: Option<Rc<AnalogTimePickerState>>,
    colors: TimeInputColors,
    shapes: Option<TimePickerShapes>,
) {
    let updated = use_updated_toggle(&shapes);
    let vibrant = shapes.is_some();
    let measure_policy =
        measure_policy(move |scope: &MeasureScope, measurables: &[&dyn Measurable], constraints: Constraints| {
            if updated {
                let gap = if vibrant {
                    scope.round_to_px(VibrantPeriodTogglePadding)
                } else {
                    scope.round_to_px(PeriodTogglePaddingSmall)
                };
                let items: Vec<_> = measurables
                    .iter()
                    .map(|item| {
                        item.measure(named_args!(constraints.copy(
                            min_width = 0,
                            min_height = 0,
                            max_height = ((constraints.max_height - gap) / 2).max(0),
                        )))
                    })
                    .collect();
                scope.layout(constraints.max_width, constraints.max_height, move |p| {
                    p.place(&items[0], 0, 0);
                    p.place(&items[1], 0, items[0].height() + gap);
                })
            } else {
                let spacer = measurables.iter().copied().find(|m| is_spacer(*m)).expect("the period toggle's spacer");
                let spacer_placeable = spacer.measure(named_args!(constraints.copy(
                    min_height = 0,
                    max_height = scope.round_to_px(TimePickerTokens::PeriodSelectorOutlineWidth)
                )));

                let items: Vec<_> = measurables
                    .iter()
                    .copied()
                    .filter(|m| !is_spacer(*m))
                    .map(|item| {
                        item.measure(named_args!(
                            constraints.copy(min_height = 0, max_height = constraints.max_height / 2)
                        ))
                    })
                    .collect();

                scope.layout(constraints.max_width, constraints.max_height, move |p| {
                    p.place(&items[0], 0, 0);
                    p.place(&items[1], 0, items[0].height());
                    p.place(&spacer_placeable, 0, items[0].height() - spacer_placeable.height() / 2);
                })
            }
        });

    let shape = period_toggle_shape(&shapes);
    PeriodToggleImpl(
        modifier,
        state,
        analog,
        colors,
        Rc::new(measure_policy),
        Arc::new(shapes::top(&shape, CornerSize::dp(Dp(0.0)))),
        Arc::new(shapes::bottom(&shape, CornerSize::dp(Dp(0.0)))),
        shapes,
        None,
    );
}

/// The toggle's shape (Compose's `shapes.orVibrant(PeriodSelectorContainerShape.value, ShapeKeyTokens.CornerFull.value)
/// as CornerBasedShape`): the theme's small corners, full ones in a vibrant picker.
#[track_caller]
fn period_toggle_shape(shapes: &Option<TimePickerShapes>) -> CornerBasedShape {
    let shape =
        or_vibrant(shapes, TimePickerTokens::PeriodSelectorContainerShape.value(), ShapeKeyTokens::CornerFull.value());
    corner_based_shape_of(&*shape).expect("the period selector's shape is a CornerBasedShape")
}

/// The side column (Compose's private `SideControlColumn`): as wide as its widest item (at least 48 dp), each item 48
/// dp tall — AM 4 dp above the top, PM 48 dp under it, `toggle` 56 dp under that (minus the toggle button's 12 dp
/// inset) where all three are; `toggle` alone (a 24-hour clock's) 84 dp down; else the items centered one under the
/// other.
#[kompozable]
fn SideControlColumn(
    modifier: Modifier,
    state: Rc<dyn TimePickerState>,
    analog: Option<Rc<AnalogTimePickerState>>,
    colors: TimeInputColors,
    shapes: Option<TimePickerShapes>,
    toggle: Option<Rc<dyn Fn()>>,
) {
    let measure_policy =
        measure_policy(|scope: &MeasureScope, measurables: &[&dyn Measurable], constraints: Constraints| {
            let tap_target_size = scope.round_to_px(MinimumInteractiveSize);
            let item_constraints = named_args!(Constraints(
                min_height = tap_target_size,
                max_height = tap_target_size,
                max_width = constraints.max_width,
            ));
            let items: Vec<_> = measurables.iter().map(|it| it.measure(item_constraints)).collect();
            let max_item_width = items.iter().map(|it| it.width()).max().unwrap_or(0);
            let column_width = max_item_width.max(tap_target_size).clamp(constraints.min_width, constraints.max_width);
            let max_height = constraints.max_height;
            // The buttons' 40 dp are drawn in the middle of their 48 dp: AM's top at the column's, PM's 8 dp under it,
            // the toggle's (a 24 dp icon in its 48 dp) 16 dp under PM.
            let mut visual_y = Dp(0.0);
            let am_y = scope.round_to_px(visual_y - Dp(4.0));
            visual_y = visual_y + Dp(40.0) + Dp(8.0);
            let pm_y = scope.round_to_px(visual_y - Dp(4.0));
            visual_y = visual_y + Dp(40.0) + Dp(16.0);
            let toggle_y = scope.round_to_px(visual_y - Dp(12.0));
            // The toggle alone (a 24-hour clock) where it is with AM and PM.
            let lone_toggle_y = scope.round_to_px(Dp(84.0));
            scope.layout(column_width, max_height, move |p| {
                if items.len() == 3 {
                    p.place(&items[0], (column_width - items[0].width()) / 2, am_y);
                    p.place(&items[1], (column_width - items[1].width()) / 2, pm_y);
                    p.place(&items[2], (column_width - items[2].width()) / 2, toggle_y);
                } else if items.len() == 1 {
                    p.place(&items[0], (column_width - items[0].width()) / 2, lone_toggle_y);
                } else {
                    let total_height = items.len() as i32 * tap_target_size;
                    let mut y = (max_height - total_height) / 2;
                    for it in &items {
                        p.place(it, (column_width - it.width()) / 2, y);
                        y += tap_target_size;
                    }
                }
            })
        });

    PeriodToggleImpl(
        modifier,
        state,
        analog,
        colors,
        Rc::new(measure_policy),
        Arc::new(CircleShape),
        Arc::new(CircleShape),
        shapes,
        toggle,
    );
}

/// What lays a period toggle out (Compose's `MeasurePolicy` parameter of `PeriodToggleImpl`).
type PeriodToggleMeasurePolicy = Rc<dyn Fn(&MeasureScope, &[&dyn Measurable], Constraints) -> MeasureResult>;

/// The AM/PM toggle (Compose's private `PeriodToggleImpl`): a selectable group, a traversal group described "Select
/// AM or PM", laid out by `measure_policy`; a click on the other period takes the hour to its half of the day (unless
/// the hour typed is wrong). The updated one (see [`use_updated_toggle`]): on a 12-hour clock its periods as toggle
/// buttons (the side column's 40 dp ones with `toggle`), the selected one bold, then `toggle`. The old one: outlined,
/// AM (in `start_shape`) and PM (in `end_shape`) text buttons, a line between them. Its taking the focus makes the
/// dial's numbers unfocusable; the focus requester is the dial state's.
#[kompozable]
#[allow(clippy::too_many_arguments)]
fn PeriodToggleImpl(
    modifier: Modifier,
    state: Rc<dyn TimePickerState>,
    analog: Option<Rc<AnalogTimePickerState>>,
    colors: TimeInputColors,
    measure_policy: PeriodToggleMeasurePolicy,
    start_shape: Arc<dyn Shape>,
    end_shape: Arc<dyn Shape>,
    shapes: Option<TimePickerShapes>,
    toggle: Option<Rc<dyn Fn()>>,
) {
    let style = TimePickerTokens::PeriodSelectorLabelTextFont.value();
    let line_height = TextUnit::new(style.line_height.value() / style.font_size.value(), TextUnitType::Em);
    let auto_size = remember_keyed(style.font_size, move || {
        <dyn TextAutoSize>::step_based(PeriodToggleMinFontSize, style.font_size, TextUnit::new(0.25, TextUnitType::Sp))
    });
    let content_description = get_string(Strings::TimePickerPeriodToggle);
    let use_updated_toggle = use_updated_toggle(&shapes);
    let has_side_control_column = toggle.is_some();

    let focus_analog = analog.clone();
    let mut toggle_modifier = modifier
        .on_focus_changed(move |focus_state| {
            if focus_state.is_focused()
                && let Some(analog) = &focus_analog
            {
                analog.set_is_dial_focusable(false);
            }
        })
        .semantics(move |s| {
            s.set_is_traversal_group(true);
            s.set_content_description(content_description.clone());
        })
        .selectable_group();
    if !use_updated_toggle {
        let border_stroke =
            BorderStroke(TimePickerTokens::PeriodSelectorOutlineWidth, colors.period_selector_border_color);
        let shape: Arc<dyn Shape> = Arc::new(period_selector_container_shape());
        toggle_modifier = toggle_modifier.border_stroke(border_stroke, shape);
    }
    if let Some(analog) = &analog {
        toggle_modifier = toggle_modifier.focus_requester(&analog.am_pm_node_focus_requester);
    }

    let style_for = move |checked: bool| {
        if use_updated_toggle && checked {
            named_args!(style.copy(font_weight = Some(FontWeight::Bold)))
        } else {
            style.clone()
        }
    };
    let to_am = {
        let state = state.clone();
        Rc::new(move || {
            if state.is_pm() && state.is_hour_input_valid() {
                state.set_hour(state.hour() - 12);
            }
        }) as Rc<dyn Fn()>
    };
    let to_pm = {
        let state = state.clone();
        Rc::new(move || {
            if !state.is_pm() && state.is_hour_input_valid() {
                state.set_hour(state.hour() + 12);
            }
        }) as Rc<dyn Fn()>
    };

    Layout(
        modifier = toggle_modifier,
        measure_policy = move |scope: &MeasureScope, measurables: &[&dyn Measurable], constraints: Constraints| {
            measure_policy(scope, measurables, constraints)
        },
        content = move || {
            let am_text = get_string(Strings::TimePickerAM);
            let pm_text = get_string(Strings::TimePickerPM);
            let (am_style, pm_style) = (style_for(!state.is_pm()), style_for(state.is_pm()));
            if use_updated_toggle {
                if !state.is24hour() {
                    if has_side_control_column {
                        SideControlItem(!state.is_pm(), to_am.clone(), colors, move || {
                            Text(am_text.clone(), style = am_style.clone(), max_lines = 1);
                        });
                        SideControlItem(state.is_pm(), to_pm.clone(), colors, move || {
                            Text(pm_text.clone(), style = pm_style.clone(), max_lines = 1);
                        });
                    } else {
                        let auto_size_am = auto_size.clone();
                        ToggleItem(
                            !state.is_pm(),
                            to_am.clone(),
                            colors,
                            Arc::new(CircleShape),
                            shapes.clone(),
                            move || {
                                Text(
                                    am_text.clone(),
                                    style = am_style.clone(),
                                    line_height = line_height,
                                    max_lines = 1,
                                    auto_size = Some(auto_size_am.clone()),
                                );
                            },
                        );
                        let auto_size_pm = auto_size.clone();
                        ToggleItem(
                            state.is_pm(),
                            to_pm.clone(),
                            colors,
                            Arc::new(CircleShape),
                            shapes.clone(),
                            move || {
                                Text(
                                    pm_text.clone(),
                                    style = pm_style.clone(),
                                    line_height = line_height,
                                    max_lines = 1,
                                    auto_size = Some(auto_size_pm.clone()),
                                );
                            },
                        );
                    }
                }
                if let Some(toggle) = &toggle {
                    toggle();
                }
            } else {
                let auto_size_am = auto_size.clone();
                ToggleItem(!state.is_pm(), to_am.clone(), colors, start_shape.clone(), shapes.clone(), move || {
                    Text(
                        am_text.clone(),
                        style = am_style.clone(),
                        line_height = line_height,
                        max_lines = 1,
                        auto_size = Some(auto_size_am.clone()),
                    );
                });
                Spacer(
                    Modifier
                        .layout_id("Spacer")
                        .z_index(SeparatorZIndex)
                        .fill_max_size()
                        .background(colors.period_selector_border_color),
                );
                let auto_size_pm = auto_size.clone();
                ToggleItem(state.is_pm(), to_pm.clone(), colors, end_shape.clone(), shapes.clone(), move || {
                    Text(
                        pm_text.clone(),
                        style = pm_style.clone(),
                        line_height = line_height,
                        max_lines = 1,
                        auto_size = Some(auto_size_pm.clone()),
                    );
                });
            }
        },
    );
}

/// The old toggle's shape (Compose's `PeriodSelectorContainerShape.value as CornerBasedShape`): the theme's small
/// corners.
#[track_caller]
fn period_selector_container_shape() -> CornerBasedShape {
    corner_based_shape_of(&*TimePickerTokens::PeriodSelectorContainerShape.value())
        .expect("the period selector's shape is a CornerBasedShape")
}

/// The toggle buttons' shapes (the updated toggle's): round at rest, 12 dp corners pressed and checked.
fn period_toggle_button_shapes() -> ToggleButtonShapes {
    ToggleButtonShapes::new(
        Arc::new(CircleShape),
        Arc::new(RoundedCornerShape(Dp(12.0))),
        Arc::new(RoundedCornerShape(Dp(12.0))),
    )
}

/// A period of the side column (Compose's private `SideControlItem`): a 40 dp tall toggle button (at least 40 dp
/// wide, 4 dp in at its sides) in the period's colors, the unchecked one drawn over the checked one, selected to
/// accessibility as `checked`, in the middle of a 48 dp box (the minimum interactive size 48 dp inside).
#[kompozable]
fn SideControlItem(checked: bool, on_click: Rc<dyn Fn()>, colors: TimeInputColors, content: impl Fn() + 'static) {
    let toggle_button_colors = named_args!(ToggleButtonDefaults.colors(
        container_color = colors.period_selector_container_color,
        content_color = colors.period_selector_content_color,
        checked_container_color = colors.period_selector_selected_container_color,
        checked_content_color = colors.period_selector_selected_content_color,
    ));
    let content: Rc<dyn Fn()> = Rc::new(content);
    KompozitionLocalProvider(&[LocalMinimumInteractiveComponentSize.provides(MinimumInteractiveSize)], move || {
        let (on_click, content) = (on_click.clone(), content.clone());
        Box(
            modifier = Modifier.default_min_size(MinimumInteractiveSize, MinimumInteractiveSize),
            content_alignment = Alignment::Center,
            content = move || {
                let (on_click, content) = (on_click.clone(), content.clone());
                ToggleButton(
                    checked,
                    move |_| on_click(),
                    modifier = Modifier
                        .z_index(if checked { 0.0 } else { 1.0 })
                        .height(Dp(40.0))
                        .default_min_size(Dp(40.0), Dp::Unspecified)
                        .semantics(move |s| s.set_selected(checked)),
                    shapes = period_toggle_button_shapes(),
                    colors = toggle_button_colors,
                    content_padding = PaddingValues::hv(Dp(4.0), Dp(0.0)),
                    content = move || content(),
                );
            },
        );
    });
}

/// A half of the period toggle (Compose's private `ToggleItem`), filling it, the unchecked one drawn over the checked
/// one, selected to accessibility as `checked`: the updated toggle's a toggle button in the period's colors, the old
/// one's a text button in `shape` in the period's colors as `checked` or not; 4 dp in at its sides.
#[kompozable]
fn ToggleItem(
    checked: bool,
    on_click: Rc<dyn Fn()>,
    colors: TimeInputColors,
    shape: Arc<dyn Shape>,
    shapes: Option<TimePickerShapes>,
    content: impl Fn() + 'static,
) {
    if use_updated_toggle(&shapes) {
        let toggle_button_colors = named_args!(ToggleButtonDefaults.colors(
            container_color = colors.period_selector_container_color,
            content_color = colors.period_selector_content_color,
            checked_container_color = colors.period_selector_selected_container_color,
            checked_content_color = colors.period_selector_selected_content_color,
        ));
        ToggleButton(
            checked,
            move |_| on_click(),
            modifier = Modifier
                .z_index(if checked { 0.0 } else { 1.0 })
                .fill_max_size()
                .semantics(move |s| s.set_selected(checked)),
            shapes = period_toggle_button_shapes(),
            colors = toggle_button_colors,
            content_padding = PaddingValues::hv(PeriodTogglePaddingSmall, Dp(0.0)),
            content = content,
        );
    } else {
        let content_color = colors.period_selector_content_color_for(checked);
        let container_color = colors.period_selector_container_color_for(checked);

        TextButton(
            modifier = Modifier
                .z_index(if checked { 0.0 } else { 1.0 })
                .fill_max_size()
                .semantics(move |s| s.set_selected(checked)),
            content_padding = PaddingValues::hv(PeriodTogglePaddingSmall, Dp(0.0)),
            shape = shape,
            on_click = move || on_click(),
            content = content,
            colors =
                ButtonDefaults.text_button_colors(content_color = content_color, container_color = container_color),
        );
    }
}

/// The colon between the hour and the minute (Compose's private `DisplaySeparator`): centered in its box, 4 dp up,
/// no semantics.
#[kompozable]
fn DisplaySeparator(modifier: Modifier) {
    let style = named_args!(LocalTextStyle.current().copy(
        text_align = TextAlign::Center,
        line_height_style = Some(named_args!(LineHeightStyle(LineHeightAlignment::Center, Trim::Both))),
    ));

    Box(
        modifier = modifier.clear_and_set_semantics(|_| {}),
        content_alignment = Alignment::Center,
        content = move || {
            Text(
                ":",
                color = TimeInputTokens::TimeFieldSeparatorColor.value(),
                style = style.clone(),
                modifier = Modifier.offset(Dp(0.0), Dp(-4.0)),
            );
        },
    );
}

/// The hour's or the minute's box (Compose's private `TimeSelector`): a selectable surface, a radio button to
/// accessibility described "Select hour" or "Select minutes", showing `value` in two digits (described as a time:
/// "9 o'clock", "30 minutes"); selected while `selection` is being picked, a click picks it and calls
/// `on_selector_activated`. Not `is_valid`: in the error colors. In `shapes`' time field shape (else the tokens'),
/// a vibrant one outlined 2 dp in the primary (error) color while selected.
#[kompozable]
#[allow(clippy::too_many_arguments)]
fn TimeSelector(
    modifier: Modifier,
    value: i32,
    time_picker_state: Rc<dyn TimePickerState>,
    selection: TimePickerSelectionMode,
    colors: TimeInputColors,
    is_valid: bool,
    shapes: Option<TimePickerShapes>,
    on_selector_activated: Rc<dyn Fn()>,
) {
    // (Compose's `LaunchedEffect(isValid) { if (!isValid) {} }`, which does nothing)
    LaunchedEffect(is_valid, async move {});

    let selected = time_picker_state.selection() == selection;
    let selector_content_description = get_string(if selection == TimePickerSelectionMode::Hour {
        Strings::TimePickerHourSelection
    } else {
        Strings::TimePickerMinuteSelection
    });

    let container_color = if is_valid {
        colors.time_selector_container_color_for(selected)
    } else {
        MaterialTheme::color_scheme().error_container
    };
    let content_color = if is_valid {
        colors.time_selector_content_color_for(selected)
    } else {
        MaterialTheme::color_scheme().on_error_container
    };
    let border = if or_vibrant(&shapes, false, true) && selected {
        Some(BorderStroke(
            Dp(2.0),
            if is_valid { MaterialTheme::color_scheme().primary } else { MaterialTheme::color_scheme().error },
        ))
    } else {
        None
    };
    let shape = match &shapes {
        Some(shapes) => shapes.time_field_shape.clone(),
        None => TimePickerTokens::TimeSelectorContainerShape.value(),
    };

    let click_state = time_picker_state.clone();
    SelectableSurface(
        selected,
        move || {
            if selection != click_state.selection() {
                click_state.set_selection(selection);
            }
            on_selector_activated();
        },
        modifier = modifier.semantics(
            merge_descendants = true,
            properties = move |s| {
                s.set_role(Role::RadioButton);
                s.set_content_description(selector_content_description.clone());
            },
        ),
        shape = shape,
        color = container_color,
        border = border,
        content = move || {
            let value_content_description = number_content_description(selection, time_picker_state.is24hour(), value);
            let text = to_local_string_min(value, 2, &default_locale());

            Box(
                content_alignment = Alignment::Center,
                content = move || {
                    Text(
                        text.clone(),
                        modifier =
                            Modifier.semantics(move |s| s.set_content_description(value_content_description.clone())),
                        color = content_color,
                    );
                },
            );
        },
    );
}

// ---------------------------------------------------------------------------------------------------------------
// The dial

/// The dial's gestures (Compose's internal data class `ClockDialModifier`): equal as its parts are (the state and
/// the spec by identity: KompozR's specs are shared objects).
#[derive(Clone)]
pub(crate) struct ClockDialModifier {
    state: Rc<AnalogTimePickerState>,
    auto_switch_to_minute: bool,
    selection: TimePickerSelectionMode,
    animation_spec: Arc<dyn AnimationSpec<f32>>,
}

impl PartialEq for ClockDialModifier {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.state, &other.state)
            && self.auto_switch_to_minute == other.auto_switch_to_minute
            && self.selection == other.selection
            && Arc::ptr_eq(&self.animation_spec, &other.animation_spec)
    }
}

impl ModifierNodeElement for ClockDialModifier {
    type Node = ClockDialNode;

    fn create(&self) -> ClockDialNode {
        ClockDialNode::new(self.state.clone(), self.auto_switch_to_minute, self.selection, self.animation_spec.clone())
    }

    fn update(&self, node: &mut ClockDialNode) {
        node.update_node(self.state.clone(), self.auto_switch_to_minute, self.selection, self.animation_spec.clone());
    }

    fn name(&self) -> &'static str {
        // (Compose shows nothing in the inspector)
        "ClockDialModifier"
    }
}

/// What the dial node's gesture coroutines share with it.
struct ClockDialShared {
    state: RefCell<Rc<AnalogTimePickerState>>,
    auto_switch_to_minute: Cell<bool>,
    animation_spec: RefCell<Arc<dyn AnimationSpec<f32>>>,
    offset_x: Cell<f32>,
    offset_y: Cell<f32>,
    center: MutableState<IntOffset>,
    handle: RefCell<Option<NodeHandle>>,
}

impl ClockDialShared {
    fn state(&self) -> Rc<AnalogTimePickerState> {
        self.state.borrow().clone()
    }

    fn animation_spec(&self) -> Arc<dyn AnimationSpec<f32>> {
        self.animation_spec.borrow().clone()
    }

    fn handle(&self) -> Option<NodeHandle> {
        self.handle.borrow().clone()
    }

    /// The distance from the middle within which a 24-hour clock's hour is the inner ring's, for the dial's size
    /// (Compose's private `maxDist`).
    fn max_dist(&self) -> f32 {
        let Some(handle) = self.handle() else { return 0.0 };
        let density = handle.require_density();
        density.to_px(MaxDistance) * density.round_to_px(self.state().current_diameter()) as f32
            / density.round_to_px(TimePickerTokens::ClockDialContainerSize) as f32
    }

    /// Clears the focus (Compose's `currentValueOf(LocalFocusManager).clearFocus()`).
    fn clear_focus(&self) {
        if let Some(handle) = self.handle() {
            handle.current_value_of(&LocalFocusManager).clear_focus(false);
        }
    }

    /// Runs `future` in the node's coroutine scope (Compose's `coroutineScope.launch`).
    fn launch(&self, future: impl Future<Output = ()> + 'static) {
        if let Some(scope) = self.handle().and_then(|h| h.coroutine_scope()) {
            scope.launch(future);
        }
    }
}

/// The dial's node (Compose's internal `ClockDialNode`): taps pick the nearest number, drags turn the selector with
/// the finger (and pick the 24-hour clock's ring under it), both delegated to pointer input nodes of their own; it
/// tells the state the dial's diameter, and turns the selector to the new selection's value when it changes.
/// (Compose's node is a pointer input node itself, forwarding its events to the two; KompozR's delegated nodes take
/// their events themselves: the same two detectors get the same events.)
pub(crate) struct ClockDialNode {
    shared: Rc<ClockDialShared>,
    selection: TimePickerSelectionMode,
    pointer_input_tap_node: Option<DelegatedNode<SuspendingPointerInputModifierNode>>,
    pointer_input_drag_node: Option<DelegatedNode<SuspendingPointerInputModifierNode>>,
}

impl ClockDialNode {
    fn new(
        state: Rc<AnalogTimePickerState>,
        auto_switch_to_minute: bool,
        selection: TimePickerSelectionMode,
        animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> ClockDialNode {
        ClockDialNode {
            shared: Rc::new(ClockDialShared {
                state: RefCell::new(state),
                auto_switch_to_minute: Cell::new(auto_switch_to_minute),
                animation_spec: RefCell::new(animation_spec),
                offset_x: Cell::new(0.0),
                offset_y: Cell::new(0.0),
                center: mutable_state_of(IntOffset::Zero),
                handle: RefCell::new(None),
            }),
            selection,
            pointer_input_tap_node: None,
            pointer_input_drag_node: None,
        }
    }

    /// The tap detector (Compose's `pointerInputTapNode`).
    fn tap_node(shared: Rc<ClockDialShared>) -> SuspendingPointerInputModifierNode {
        SuspendingPointerInputModifierNode::new(move |scope: PointerInputScope| {
            let (press, tap) = (shared.clone(), shared.clone());
            async move {
                scope
                    .detect_tap_gestures()
                    .on_press(move |_, offset: Offset| {
                        press.clear_focus();
                        press.offset_x.set(offset.x);
                        press.offset_y.set(offset.y);
                        async {}
                    })
                    .on_tap(move |offset: Offset| {
                        tap.clear_focus();
                        let shared = tap.clone();
                        tap.launch(async move {
                            let state = shared.state();
                            on_tap(
                                state,
                                offset.x,
                                offset.y,
                                shared.max_dist(),
                                shared.auto_switch_to_minute.get(),
                                shared.center.get(),
                                shared.animation_spec(),
                            )
                            .await;
                        });
                    })
                    .await
            }
        })
    }

    /// The drag detector (Compose's `pointerInputDragNode`).
    fn drag_node(shared: Rc<ClockDialShared>) -> SuspendingPointerInputModifierNode {
        SuspendingPointerInputModifierNode::new(move |scope: PointerInputScope| {
            let (drag, end) = (shared.clone(), shared.clone());
            async move {
                scope
                    .detect_drag_gestures(move |_, drag_amount: Offset| {
                        let shared = drag.clone();
                        drag.launch(async move {
                            shared.offset_x.set(shared.offset_x.get() + drag_amount.x);
                            shared.offset_y.set(shared.offset_y.get() + drag_amount.y);
                            let (offset_x, offset_y, center) =
                                (shared.offset_x.get(), shared.offset_y.get(), shared.center.get());
                            let state = shared.state();
                            state
                                .clone()
                                .rotate_to(
                                    atan(offset_y - center.y as f32, offset_x - center.x as f32),
                                    shared.animation_spec(),
                                    false,
                                )
                                .await;
                            move_selector(&*state, offset_x, offset_y, shared.max_dist(), center);
                        });
                    })
                    .on_drag_end(move || {
                        let shared = end.clone();
                        end.launch(async move {
                            let state = shared.state();
                            if shared.auto_switch_to_minute.get() {
                                state.set_selection(TimePickerSelectionMode::Minute);
                            }
                            state.on_gesture_end(shared.animation_spec()).await;
                        });
                    })
                    .await
            }
        })
    }

    /// Compose's `updateNode`: the new parts; a new selection turns the selector to its value.
    fn update_node(
        &mut self,
        state: Rc<AnalogTimePickerState>,
        auto_switch_to_minute: bool,
        selection: TimePickerSelectionMode,
        animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) {
        *self.shared.state.borrow_mut() = state.clone();
        self.shared.auto_switch_to_minute.set(auto_switch_to_minute);
        *self.shared.animation_spec.borrow_mut() = animation_spec.clone();
        if self.selection != selection {
            self.selection = selection;
            self.shared.launch(state.animate_to_current(animation_spec));
        }
    }
}

impl ModifierNode for ClockDialNode {
    node_capabilities!(layout_aware);

    fn on_attach(&mut self, cx: &NodeCx) {
        *self.shared.handle.borrow_mut() = Some(cx.handle());
        // (Compose delegates as it is made; a node has its context once attached)
        if self.pointer_input_tap_node.is_none() {
            self.pointer_input_tap_node = Some(cx.delegate(ClockDialNode::tap_node(self.shared.clone())));
            self.pointer_input_drag_node = Some(cx.delegate(ClockDialNode::drag_node(self.shared.clone())));
        }
    }
}

impl LayoutAwareModifierNode for ClockDialNode {
    fn on_remeasured(&mut self, size: IntSize) {
        self.shared.center.set(size.center());
        if let Some(handle) = self.shared.handle() {
            let diameter = handle.require_density().to_dp(size.width as f32);
            self.shared.state().set_current_diameter(diameter);
        }
    }
}

/// The dial (Compose's internal `ClockFace`): a circle in the dial's color with the selector drawn over it, the
/// hours (on a 24-hour clock 1..=12 outside, 13..=23 and 00 inside) or the minutes in fives round it, crossfading
/// between the two; taps and drags on it pick (see [`ClockDialNode`]). A focus group: the keyboard's focus goes round
/// its numbers (the first's previous the last, the last's next the first; on a 24-hour clock's hours through the
/// inner ring too).
#[kompozable]
pub(crate) fn ClockFace(
    modifier: Modifier,
    state: Rc<AnalogTimePickerState>,
    colors: TimePickerColors,
    auto_switch_to_minute: bool,
) {
    let focus_manager = LocalFocusManager.current();

    let first_outer_req = remember(FocusRequester::new);
    let last_outer_req = remember(FocusRequester::new);
    let first_inner_req = remember(FocusRequester::new);
    let last_inner_req = remember(FocusRequester::new);

    // TODO Load the motionScheme tokens from the component tokens file
    let dial = ClockDialModifier {
        state: state.clone(),
        auto_switch_to_minute,
        selection: state.selection(),
        animation_spec: MotionSchemeKeyTokens::DefaultSpatial.value::<f32>(),
    };
    Crossfade(
        state.clock_face_values(),
        modifier = modifier
            .background(colors.clock_dial_color, Arc::new(CircleShape))
            .then_element(dial)
            .draw_selector(state.clone(), colors)
            .focus_group(),
        animation_spec = MotionSchemeKeyTokens::DefaultEffects.value::<f32>(),
        content = move |screen: &'static [i32]| {
            let is_active_screen = std::ptr::eq(screen, state.clock_face_values());
            let is_minute = state.selection() == TimePickerSelectionMode::Minute;
            let is_24_hour = state.is24hour() && state.selection() == TimePickerSelectionMode::Hour;
            let (state, focus_manager) = (state.clone(), focus_manager.clone());
            let (first_outer_req, last_outer_req, first_inner_req, last_inner_req) =
                (first_outer_req.clone(), last_outer_req.clone(), first_inner_req.clone(), last_inner_req.clone());
            CircularLayout(
                Modifier.size(TimePickerTokens::ClockDialContainerSize).semantics(|s| s.selectable_group()),
                OuterCircleToSizeRatio,
                move || {
                    let (state, focus_manager) = (state.clone(), focus_manager.clone());
                    let (first_outer_req, last_outer_req, first_inner_req, last_inner_req) = (
                        first_outer_req.clone(),
                        last_outer_req.clone(),
                        first_inner_req.clone(),
                        last_inner_req.clone(),
                    );
                    KompozitionLocalProvider(
                        &[LocalContentColor.provides(colors.clock_dial_content_color_for(false))],
                        move || {
                            let last_index = screen.len() - 1;
                            for (index, value) in screen.iter().enumerate() {
                                let outer_value = if !state.is24hour() || is_minute { *value } else { *value % 12 };

                                let mut number = Modifier.semantics(move |s| s.set_traversal_index(index as f32 + 1.0));
                                if index == 0 {
                                    number = number.focus_requester(&first_outer_req);
                                }
                                if index == last_index {
                                    number = number.focus_requester(&last_outer_req);
                                }
                                let (focus_state, first_outer, last_outer, first_inner, last_inner) = (
                                    state.clone(),
                                    first_outer_req.clone(),
                                    last_outer_req.clone(),
                                    first_inner_req.clone(),
                                    last_inner_req.clone(),
                                );
                                number = number.focus_properties(move |p| {
                                    // The focus goes round: on a 24-hour clock's hours from the outer ring to the
                                    // inner one and back.
                                    let inner = focus_state.is24hour() && !is_minute;
                                    if index == 0 {
                                        p.previous = if inner { last_inner.clone() } else { last_outer.clone() };
                                    }
                                    if index == last_index {
                                        p.next = if inner { first_inner.clone() } else { first_outer.clone() };
                                    }
                                });
                                ClockText(
                                    number,
                                    state.clone(),
                                    outer_value,
                                    auto_switch_to_minute,
                                    focus_manager.clone(),
                                    is_active_screen,
                                );
                            }

                            if is_24_hour {
                                let (state, focus_manager) = (state.clone(), focus_manager.clone());
                                let (first_outer_req, last_outer_req, first_inner_req, last_inner_req) = (
                                    first_outer_req.clone(),
                                    last_outer_req.clone(),
                                    first_inner_req.clone(),
                                    last_inner_req.clone(),
                                );
                                CircularLayout(
                                    Modifier
                                        .layout_id(LayoutId::InnerCircle)
                                        .size(TimePickerTokens::ClockDialContainerSize)
                                        .background(Color::Transparent, Arc::new(CircleShape)),
                                    InnerCircleToSizeRatio,
                                    move || {
                                        let last_index = ExtraHours.len() - 1;
                                        for (index, inner_value) in ExtraHours.iter().enumerate() {
                                            let flat_index = index + 12;
                                            let is_first = index == 0;
                                            let is_last = index == last_index;

                                            let mut number = Modifier
                                                .semantics(move |s| s.set_traversal_index(flat_index as f32 + 1.0));
                                            if is_first {
                                                number = number.focus_requester(&first_inner_req);
                                            }
                                            if is_last {
                                                number = number.focus_requester(&last_inner_req);
                                            }
                                            let (last_outer, first_outer) =
                                                (last_outer_req.clone(), first_outer_req.clone());
                                            number = number.focus_properties(move |p| {
                                                if is_first {
                                                    p.previous = last_outer.clone();
                                                }
                                                if is_last {
                                                    p.next = first_outer.clone();
                                                }
                                            });
                                            ClockText(
                                                number,
                                                state.clone(),
                                                *inner_value,
                                                auto_switch_to_minute,
                                                focus_manager.clone(),
                                                is_active_screen,
                                            );
                                        }
                                    },
                                );
                            }
                        },
                    );
                },
            );
        },
    );
}
/// The dial's selector drawing (Compose's private `Modifier.drawSelector`).
trait DrawSelectorModifier {
    /// Draws the selector over the dial (Compose's private `Modifier.drawSelector`): the circle under it cleared, the
    /// numbers drawn, the selector's circle XOR-ed over them, its line from the middle and the middle's dot, then
    /// what the selector covers of the number in the selected content color under it all.
    fn draw_selector(self, state: Rc<AnalogTimePickerState>, colors: TimePickerColors) -> Modifier;
}

impl DrawSelectorModifier for Modifier {
    fn draw_selector(self, state: Rc<AnalogTimePickerState>, colors: TimePickerColors) -> Modifier {
        self.draw_with_content(move |scope| {
            let selector_pos = selector_pos(&state);
            let selector_offset_px = Offset::new(scope.to_px(selector_pos.x), scope.to_px(selector_pos.y));

            let selector_radius = scope.to_px(TimePickerTokens::ClockDialSelectorHandleContainerSize) / 2.0
                * scope.round_to_px(state.current_diameter()) as f32
                / scope.round_to_px(TimePickerTokens::ClockDialContainerSize) as f32;
            let selector_color = colors.selector_color;

            // clear out the selector section
            named_args!(scope.draw_circle(
                Color::Black,
                radius = selector_radius,
                center = selector_offset_px,
                blend_mode = BlendMode::Clear
            ));

            // draw the text composables
            scope.draw_content();

            // draw the selector and clear out the numbers overlapping
            named_args!(scope.draw_circle(
                selector_color,
                radius = selector_radius,
                center = selector_offset_px,
                blend_mode = BlendMode::Xor
            ));

            let stroke_width = scope.to_px(TimePickerTokens::ClockDialSelectorTrackContainerWidth);
            let current_angle = state.current_angle();
            let line_length = selector_offset_px
                - Offset::new(selector_radius * cosf(current_angle), selector_radius * sinf(current_angle));

            // draw the selector line
            let center = scope.center();
            named_args!(scope.draw_line(
                selector_color,
                center,
                line_length,
                stroke_width = stroke_width,
                blend_mode = BlendMode::SrcOver
            ));

            // draw the selector small dot
            let dot_radius = scope.to_px(TimePickerTokens::ClockDialSelectorCenterContainerSize) / 2.0;
            named_args!(scope.draw_circle(selector_color, radius = dot_radius, center = center));

            // draw the portion of the number that was overlapping
            named_args!(scope.draw_circle(
                colors.clock_dial_content_color_for(true),
                radius = selector_radius,
                center = selector_offset_px,
                blend_mode = BlendMode::DstOver
            ));
        })
    }
}

/// A number on the dial (Compose's private `ClockText`): 48 dp, described as a time ("9 o'clock", "13 hours", "30
/// minutes"), selected while the selector's middle is over it; a click (accessibility's: moving on to the minutes
/// as a tap would) or Enter or Space when focused (staying on the hours) picks it as a tap on the dial there would,
/// at once. It takes the focus out of touch mode on the shown screen while the dial's numbers do
/// ([`AnalogTimePickerState::is_dial_focusable`]); the selected number is the dial's focus requester's and takes the
/// focus when the dial's numbers become focusable. The arrow keys move the focus on (down, right) or back (up,
/// left); Tab leaves the dial — to the minute box from the hours, from the minutes to the AM/PM toggle (on a
/// 24-hour clock past the minute box), Shift+Tab back to the box being picked.
#[kompozable]
fn ClockText(
    modifier: Modifier,
    state: Rc<AnalogTimePickerState>,
    value: i32,
    auto_switch_to_minute: bool,
    focus_manager: FocusManager,
    is_active_screen: bool,
) {
    let input_mode_manager = LocalInputModeManager.current();
    let style = TimePickerTokens::ClockDialLabelTextFont.value();
    let density = LocalDensity.current();
    let max_dist = density.to_px(MaxDistance);
    let center: MutableState<Offset> = remember(|| mutable_state_of(Offset::Zero));
    let parent_center: MutableState<IntOffset> = remember(|| mutable_state_of(IntOffset::Zero));
    let bounds_in_parent: MutableState<Rect> = remember(|| mutable_state_of(Rect::Zero));
    let interaction_source = remember(MutableInteractionSource::new);
    let scope = remember_coroutine_scope();
    let content_description = number_content_description(state.selection(), state.is24hour(), value);

    let text = to_local_string_min(value, 1, &default_locale());
    let is_the_selected_value =
        remember_keyed((state.selection(), state.hour(), state.minute(), state.is24hour(), value), || {
            if state.selection() == TimePickerSelectionMode::Hour {
                if state.is24hour() { value == state.hour() } else { value == hour_for_display(&*state) }
            } else {
                // (Kotlin's `round`: halves to even)
                let closest_minute = ((state.minute() as f32 / 5.0).round_ties_even() * 5.0) as i32 % 60;
                value == closest_minute
            }
        });
    let selected = {
        let (state, bounds_in_parent) = (state.clone(), bounds_in_parent.clone());
        remember_keyed(StateKey(state.clone()), move || {
            derived_state_of(move || {
                let selector_pos = selector_pos(&state);
                let offset = Offset::new(density.to_px(selector_pos.x), density.to_px(selector_pos.y));
                bounds_in_parent.get().contains(offset)
            })
        })
    };

    let on_clock_text_click: Rc<dyn Fn(bool)> = {
        let (state, center, parent_center, scope) =
            (state.clone(), center.clone(), parent_center.clone(), scope.clone());
        Rc::new(move |auto_switch: bool| {
            let (state, center, parent_center) = (state.clone(), center.get(), parent_center.get());
            scope.launch(async move {
                on_tap(
                    state,
                    center.x,
                    center.y,
                    max_dist,
                    auto_switch,
                    parent_center,
                    Arc::new(SnapSpec::<f32>::new(0)),
                )
                .await;
            });
        })
    };

    if is_the_selected_value && is_active_screen {
        let state = state.clone();
        LaunchedEffect(state.is_dial_focusable(), async move {
            if state.is_dial_focusable() {
                state.dial_focus_requester.request_focus();
            }
        });
    }

    let mut number = modifier;
    if is_the_selected_value {
        number = number.focus_requester(&state.dial_focus_requester);
    }
    let positioned = (parent_center.clone(), bounds_in_parent.clone(), center.clone());
    let keys = (interaction_source.clone(), scope.clone(), center.clone(), on_clock_text_click.clone(), state.clone());
    let can_focus_state = state.clone();
    let click = on_clock_text_click;
    // TODO Load the motionScheme tokens from the component tokens file
    Box(
        content_alignment = Alignment::Center,
        modifier = number
            .on_globally_positioned(move |it| {
                let (parent_center, bounds_in_parent, center) = &positioned;
                parent_center.set(it.parent_coordinates().map_or(IntOffset::Zero, |p| p.size().center()));
                bounds_in_parent.set(it.bounds_in_parent());
                center.set(bounds_in_parent.get().center());
            })
            .minimum_interactive_component_size()
            .size(MinimumInteractiveSize)
            .on_key_event(move |it: &KeyEvent| {
                let (interaction_source, scope, center, on_clock_text_click, state) = &keys;
                if it.r#type == KeyEventType::KeyDown {
                    // The arrow keys navigation should follow the same flow as tabbing navigation.
                    // Down/Right moves focus forward and Up/Left moves focus backwards.
                    if matches!(
                        it.key,
                        Key::DirectionDown | Key::NumPadDirectionDown | Key::DirectionRight | Key::NumPadDirectionRight
                    ) {
                        focus_manager.move_focus(FocusDirection::Next);
                        return true;
                    } else if matches!(
                        it.key,
                        Key::DirectionUp | Key::NumPadDirectionUp | Key::DirectionLeft | Key::NumPadDirectionLeft
                    ) {
                        focus_manager.move_focus(FocusDirection::Previous);
                        return true;
                    }

                    // Tab leaves the dial: Shift+Tab back to the box being picked, Tab on to the next part.
                    if it.key == Key::Tab {
                        if it.is_shift_pressed() {
                            state.set_is_dial_focusable(false);
                            if state.selection() == TimePickerSelectionMode::Hour {
                                state.hour_node_focus_requester.request_focus();
                            } else {
                                state.minute_node_focus_requester.request_focus();
                            }
                        } else if state.selection() == TimePickerSelectionMode::Hour {
                            state.minute_node_focus_requester.request_focus();
                        } else if state.is24hour() {
                            // No AM/PM toggle: past the minute box.
                            state.minute_node_focus_requester.request_focus();
                            focus_manager.move_focus(FocusDirection::Next);
                        } else {
                            state.am_pm_node_focus_requester.request_focus();
                        }
                        return true;
                    }
                }
                if is_click(it) {
                    on_clock_text_click(false);
                    // Make sure indication is cleared.
                    let (source, center) = (interaction_source.clone(), center.get());
                    scope.launch(async move {
                        source.emit(PressInteraction::Release::new(PressInteraction::Press::new(center))).await
                    });
                    return true;
                }
                false
            })
            .focus_properties(move |p| {
                p.can_focus = is_active_screen
                    && can_focus_state.is_dial_focusable()
                    && input_mode_manager.input_mode() != InputMode::Touch;
            })
            .indication(interaction_source.clone(), Some(ripple(radius = MinimumInteractiveSize / 2.0)))
            .focusable(true, Some(interaction_source.clone()))
            .semantics(
                merge_descendants = true,
                properties = move |s| {
                    let click = click.clone();
                    s.on_click(None, move || {
                        click(auto_switch_to_minute);
                        true
                    });
                    s.set_selected(selected.value());
                },
            ),
        content = move || {
            Text(
                text.clone(),
                modifier =
                    Modifier.clear_and_set_semantics(move |s| s.set_content_description(content_description.clone())),
                style = style.clone(),
            );
        },
    );
}
/// An analog state as a key: by identity (Compose's `remember(state)` of a class without `equals`).
#[derive(Clone)]
struct StateKey(Rc<AnalogTimePickerState>);

impl PartialEq for StateKey {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The time input's parts

/// What a time input's field takes (Compose's private `TimeInputTransformation`, 1.6's input transformation in
/// place of the value callback): an emptied field sets the hour to 0 (12 in a 12-hour clock's afternoon) or the
/// minute to 0; what isn't all digits is refused; a digit typed into a full field (the caret collapsed) replaces the
/// digit after the caret (at its start the second, at its end the first; in its middle the two around it), keeping
/// two; more than two digits, or a number over 99, is refused as an error (`error_handler`). The number is what is
/// typed for the hour (as a 12-hour clock's half of the day says) or the minute; the time picker's own change is
/// told by `user_override` (false) where it sets another valid time. A whole hour typed (two digits, or on a 12-hour
/// clock a digit from 2) moves on to the minute unless an accessibility service is on or the hour is wrong.
struct TimeInputTransformation {
    time_picker_selection: TimePickerSelectionMode,
    time_picker_state: Rc<dyn TimePickerState>,
    user_override: UserOverride,
    a11y_services_enabled: bool,
    error_handler: Rc<dyn TimeInputErrorHandler>,
}

impl TransformInput for TimeInputTransformation {
    fn transform_input(&self, buffer: &mut TextFieldBuffer) {
        let state = &*self.time_picker_state;
        let text = buffer.as_char_sequence().to_string();
        // (Kotlin's lengths and indices: UTF-16 units)
        let length = utf16_len(&text);
        if length == 0 {
            if self.time_picker_selection == TimePickerSelectionMode::Hour {
                let target = if state.is_pm() && !state.is24hour() { 12 } else { 0 };
                if state.hour() != target {
                    self.user_override.set(Some(false));
                }
                state.set_hour_input(target);
            } else {
                if state.minute() != 0 {
                    self.user_override.set(Some(false));
                }
                state.set_minute_input(0);
            }
            return;
        }

        if !text.chars().all(is_kotlin_digit) {
            buffer.revert_all_changes();
            return;
        }

        let original_text = buffer.original_text().to_string();
        let original_selection = buffer.original_selection();
        let original_selection_length = utf16_index(&original_text, original_selection.max())
            - utf16_index(&original_text, original_selection.min());
        let has_inserted_text =
            length as i64 - (utf16_len(&original_text) as i64 - original_selection_length as i64) > 0;
        let is_replacing_two_digits = original_selection.collapsed() && utf16_len(&original_text) == 2 && length == 3;
        if is_replacing_two_digits {
            let selection_start = utf16_index(&text, buffer.selection().start);
            // (the deletions by UTF-16 index: the buffer's are bytes)
            let at = |index: usize| byte_offset(&text, index);
            if selection_start == 1 {
                buffer.delete(at(1), at(3));
            } else if selection_start == 3 {
                buffer.delete(at(0), at(2));
            } else if selection_start == 2 {
                buffer.delete(at(2), at(3));
                buffer.delete(at(0), at(1));
            }
        }
        let text = buffer.as_char_sequence().to_string();
        if utf16_len(&text) > 2 {
            buffer.revert_all_changes();
            self.error_handler.on_error();
            return;
        }

        let new_value = match kotlin_to_int_or_null(&text) {
            Some(value) if value <= MaxValueForTextField => value,
            _ => {
                buffer.revert_all_changes();
                self.error_handler.on_error();
                return;
            }
        };

        if self.time_picker_selection == TimePickerSelectionMode::Hour {
            let target = if state.is24hour() {
                new_value
            } else if new_value == 12 {
                if state.is_pm() { 12 } else { 0 }
            } else if state.is_pm() {
                new_value + 12
            } else {
                new_value
            };
            if is_valid_hour(state, target) && state.hour() != target {
                self.user_override.set(Some(false));
            }
            state.set_hour_input(target);
            let is_typed_two_digits = utf16_len(&text) == 2;
            let is_typing_new_digit = has_inserted_text;
            let is_12_hour_auto_advance_digit = !state.is24hour() && (2..=9).contains(&new_value);

            let should_auto_advance = (is_typed_two_digits || (is_typing_new_digit && is_12_hour_auto_advance_digit))
                && !self.a11y_services_enabled
                && state.is_hour_input_valid();

            if should_auto_advance {
                state.set_selection(TimePickerSelectionMode::Minute);
            }
        } else {
            if (0..=MaxMinuteValue).contains(&new_value) && state.minute() != new_value {
                self.user_override.set(Some(false));
            }
            state.set_minute_input(new_value);
        }
    }
}

/// Whether `c` is a decimal digit of any script (Kotlin's `Char.isDigit()`: Unicode's `Nd`).
pub(crate) fn is_kotlin_digit(c: char) -> bool {
    kotlin_digit_value(c).is_some()
}

/// The value of a decimal digit of any script (Java's `Character.digit(c, 10)`): Unicode's `Nd` digits come in runs
/// of ten from their zero, so its offset in its run.
fn kotlin_digit_value(c: char) -> Option<u32> {
    use icu_properties::CodePointMapData;
    use icu_properties::props::GeneralCategory;
    let categories = CodePointMapData::<GeneralCategory>::new();
    if categories.get(c) != GeneralCategory::DecimalNumber {
        return None;
    }
    let mut start = c as u32;
    while start > 0 && char::from_u32(start - 1).is_some_and(|p| categories.get(p) == GeneralCategory::DecimalNumber) {
        start -= 1;
    }
    Some((c as u32 - start) % 10)
}

/// Kotlin's `String.toIntOrNull()` of a field's text: its decimal digits (any script's) as a number, `None` for no
/// digits, another character or a number past an `i32`.
fn kotlin_to_int_or_null(text: &str) -> Option<i32> {
    if text.is_empty() {
        return None;
    }
    text.chars().try_fold(0_i32, |value, c| value.checked_mul(10)?.checked_add(kotlin_digit_value(c)? as i32))
}

/// `text`'s length in UTF-16 units (Kotlin's `String.length`).
pub(crate) fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// A byte offset into `text` as an index in UTF-16 units (Kotlin's string indices).
pub(crate) fn utf16_index(text: &str, byte_offset: usize) -> usize {
    text.get(..byte_offset.min(text.len())).map_or(0, utf16_len)
}

/// The byte offset of a UTF-16 index into `text` (its end past it).
pub(crate) fn byte_offset(text: &str, utf16_index: usize) -> usize {
    let mut units = 0;
    for (offset, c) in text.char_indices() {
        if units >= utf16_index {
            return offset;
        }
        units += c.len_utf16();
    }
    text.len()
}

/// What a field takes, or what is wrong with what was typed (Compose's private `SupportingText`): "Hour" or
/// "Minute" (no semantics), or the error ("Hour must be 1–12", "Hour must be 0–23", "Minute must be 0–59") in the
/// error color, said politely as it shows; two lines.
#[kompozable]
fn SupportingText(
    modifier: Modifier,
    selection: TimePickerSelectionMode,
    time_picker_state: Rc<dyn TimePickerState>,
    is_valid: bool,
) {
    let res_id = if is_valid && selection == TimePickerSelectionMode::Hour {
        Strings::TimePickerHour
    } else if is_valid {
        Strings::TimePickerMinute
    } else if selection == TimePickerSelectionMode::Hour && time_picker_state.is24hour() {
        Strings::TimePicker24HourError
    } else if selection == TimePickerSelectionMode::Hour {
        Strings::TimePickerHourError
    } else {
        Strings::TimePickerMinuteError
    };

    let text = get_string(res_id);

    let color = if !is_valid {
        MaterialTheme::color_scheme().error
    } else {
        TimeInputTokens::TimeFieldSupportingTextColor.value()
    };

    let modifier = modifier.padding_sides(top = SupportLabelTop);
    Text(
        text,
        modifier = if is_valid {
            modifier.clear_and_set_semantics(|_| {})
        } else {
            modifier.semantics(|s| s.set_live_region(LiveRegionMode::Polite))
        },
        color = color,
        min_lines = 2,
        style = TimeInputTokens::TimeFieldSupportingTextFont.value(),
    );
}

/// A time input's field (Compose's private `TimePickerTextField`): while `selection` isn't being picked, its value's
/// box ([`TimeSelector`]: a click picks it); while it is, an outlined text field of `text_field_state` filtered by
/// `input_transformation`, of two digits, taking the focus, described "for hour" or "for minutes", in the error
/// colors while what is typed is wrong (its cursor the primary color's, a vibrant one's the selected text's); under
/// it what it takes ([`SupportingText`]; a vibrant field's only when it is wrong). A vibrant field is 100 dp by
/// `vibrant_height` in `shapes`' time field shape. The text field stays composed (measured as nothing) while the box
/// shows, which keeps its focus handling right.
#[kompozable]
#[allow(clippy::too_many_arguments)]
fn TimePickerTextField(
    modifier: Modifier,
    text_field_state: TextFieldState,
    time_picker_state: Rc<dyn TimePickerState>,
    selection: TimePickerSelectionMode,
    keyboard_options: KeyboardOptions,
    on_keyboard_action: Option<Rc<dyn KeyboardActionHandler>>,
    input_transformation: Option<InputTransformation>,
    colors: TimeInputColors,
    shapes: Option<TimePickerShapes>,
    vibrant_height: Dp,
) {
    let focus_requester = remember(FocusRequester::new);
    let text_field_colors = colors.time_text_field_colors;
    let selected = selection == time_picker_state.selection();
    let is_valid = if selection == TimePickerSelectionMode::Hour {
        time_picker_state.is_hour_input_valid()
    } else {
        time_picker_state.is_minute_input_valid()
    };
    let text_color =
        if is_valid { colors.time_selector_content_color_for(selected) } else { MaterialTheme::color_scheme().error };

    let size = or_vibrant(
        &shapes,
        Modifier.size_wh(TimeInputTokens::TimeFieldContainerWidth, TimeInputTokens::TimeFieldContainerHeight),
        Modifier.size_wh(VibrantTimeFieldWidth, vibrant_height),
    );

    {
        let (state, focus_requester) = (time_picker_state.clone(), focus_requester.clone());
        Column(
            modifier = modifier.width_intrinsic(IntrinsicSize::Min),
            content = move || {
                if !selected {
                    let selector_value = if selection == TimePickerSelectionMode::Hour {
                        if state.is_hour_input_valid() { hour_for_display(&*state) } else { state.hour_input() }
                    } else {
                        state.minute_input()
                    };
                    TimeSelector(
                        size.clone(),
                        selector_value,
                        state.clone(),
                        selection,
                        colors,
                        is_valid,
                        shapes.clone(),
                        Rc::new(|| {}),
                    );
                }

                let content_description = get_string(if selection == TimePickerSelectionMode::Minute {
                    Strings::TimePickerMinuteTextField
                } else {
                    Strings::TimePickerHourTextField
                });
                let interaction_source = remember(MutableInteractionSource::new);

                let cursor_color = or_vibrant(
                    &shapes,
                    MaterialTheme::color_scheme().primary,
                    colors.time_selector_content_color_for(true),
                );
                let text_style = named_args!(LocalTextStyle.current().copy(color = text_color));
                let field_shape = match &shapes {
                    Some(shapes) => shapes.time_field_shape.clone(),
                    None => TimeInputTokens::TimeFieldContainerShape.value(),
                };
                let (field_state, focus_requester, size) =
                    (text_field_state.clone(), focus_requester.clone(), size.clone());
                let (keyboard_options, on_keyboard_action, input_transformation) =
                    (keyboard_options.clone(), on_keyboard_action.clone(), input_transformation.clone());
                Box(
                    modifier = Modifier.visible(selected),
                    content = move || {
                        let source = interaction_source.as_interaction_source();
                        let decorator_state = field_state.clone();
                        let field_shape = field_shape.clone();
                        let decorator: Rc<dyn TextFieldDecorator> = Rc::new(move |inner_text_field: &dyn Fn()| {
                            let (container_source, container_shape) = (source.clone(), field_shape.clone());
                            let container: Rc<dyn Fn()> = Rc::new(move || {
                                named_args!(OutlinedTextFieldDefaults.Container(
                                    true,
                                    !is_valid,
                                    container_source.clone(),
                                    colors = text_field_colors,
                                    shape = container_shape.clone(),
                                    focused_border_thickness = Dp(2.0),
                                    unfocused_border_thickness = Dp(1.0),
                                ));
                            });
                            named_args!(OutlinedTextFieldDefaults.DecorationBox(
                                &decorator_state.text(),
                                inner_text_field,
                                true,
                                true,
                                VisualTransformation::None,
                                source.clone(),
                                is_error = !is_valid,
                                colors = text_field_colors,
                                content_padding = PaddingValues::all(Dp(0.0)),
                                container = Some(container),
                            ));
                        });
                        let description = content_description.clone();
                        BasicTextField(
                            field_state.clone(),
                            input_transformation = input_transformation.clone(),
                            modifier =
                                Modifier.focus_requester(&focus_requester).then(size.clone()).semantics(move |s| {
                                    s.set_content_description(description.clone());
                                    s.set_max_text_length(2);
                                }),
                            interaction_source = Some(interaction_source.clone()),
                            keyboard_options = keyboard_options.clone(),
                            on_keyboard_action = on_keyboard_action.clone(),
                            line_limits = TextFieldLineLimits::SingleLine,
                            text_style = text_style.clone(),
                            enabled = true,
                            cursor_brush = Brush::vertical_gradient_stops(
                                &[
                                    (0.00, Color::Transparent),
                                    (0.10, Color::Transparent),
                                    (0.10, cursor_color),
                                    (0.90, cursor_color),
                                    (0.90, Color::Transparent),
                                    (1.00, Color::Transparent),
                                ],
                                0.0,
                                f32::INFINITY,
                                TileMode::Clamp,
                            ),
                            decorator = Some(decorator),
                        );
                    },
                );

                if shapes.is_none() || !is_valid {
                    SupportingText(Modifier.fill_max_width(), selection, state.clone(), is_valid);
                }
            },
        );
    }

    let effect_state = time_picker_state.clone();
    LaunchedEffect(time_picker_state.selection(), async move {
        if effect_state.selection() == selection {
            focus_requester.request_focus();
        }
    });
}
/// Children evenly round a circle of radius the layout's height times `radius_to_size_ratio`, the first at 12
/// o'clock (Compose's private `CircularLayout`); the inner circle's layout in the middle.
#[kompozable]
fn CircularLayout(modifier: Modifier, radius_to_size_ratio: f32, content: impl Fn() + 'static) {
    Layout(
        modifier = modifier,
        content = content,
        measure_policy = measure_policy(move |scope, measurables, constraints| {
            let radius_px = constraints.max_height as f32 * radius_to_size_ratio;
            let item_constraints = named_args!(constraints.copy(min_width = 0, min_height = 0));
            let is = |m: &dyn Measurable, id: LayoutId| m.layout_id().is_some_and(|i| i.is(&id));
            let placeables: Vec<_> = measurables
                .iter()
                .copied()
                .filter(|m| !is(*m, LayoutId::Selector) && !is(*m, LayoutId::InnerCircle))
                .map(|measurable| measurable.measure(item_constraints))
                .collect();
            let selector_measurable = measurables.iter().copied().find(|m| is(*m, LayoutId::Selector));
            let inner_measurable = measurables.iter().copied().find(|m| is(*m, LayoutId::InnerCircle));
            let theta = FullCircle / placeables.len() as f32;
            let selector_placeable = selector_measurable.map(|m| m.measure(item_constraints));
            let inner_circle_placeable = inner_measurable.map(|m| m.measure(item_constraints));

            scope.layout(constraints.min_width, constraints.min_height, move |p| {
                if let Some(selector_placeable) = &selector_placeable {
                    p.place(selector_placeable, 0, 0);
                }

                for (i, it) in placeables.iter().enumerate() {
                    let center_offset_x = constraints.max_width / 2 - it.width() / 2;
                    let center_offset_y = constraints.max_height / 2 - it.height() / 2;
                    // (Kotlin's `theta * i - QuarterCircle`: a Double, as QuarterCircle is)
                    let angle = (theta * i as f32) as f64 - QuarterCircle;
                    let offset_x = radius_px as f64 * angle.cos() + center_offset_x as f64;
                    let offset_y = radius_px as f64 * angle.sin() + center_offset_y as f64;
                    p.place(it, round_to_int(offset_x), round_to_int(offset_y));
                }

                if let Some(inner_circle_placeable) = &inner_circle_placeable {
                    p.place(
                        inner_circle_placeable,
                        (constraints.min_width - inner_circle_placeable.width()) / 2,
                        (constraints.min_height - inner_circle_placeable.height()) / 2,
                    );
                }
            })
        }),
    );
}

/// Kotlin's `Double.roundToInt()` (Java's `Math.round`: halves up).
fn round_to_int(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}

/// A dial number's description (Compose's internal `numberContentDescription`): "30 minutes", "13 hours" on a
/// 24-hour clock, "9 o'clock" on a 12-hour one, in the platform's language.
#[track_caller]
pub(crate) fn number_content_description(selection: TimePickerSelectionMode, is_24_hour: bool, number: i32) -> String {
    let id = if selection == TimePickerSelectionMode::Minute {
        Strings::TimePickerMinuteSuffix
    } else if is_24_hour {
        Strings::TimePicker24HourSuffix
    } else {
        Strings::TimePickerHourSuffix
    };

    get_string_formatted(id, &[&number])
}

/// The distance between (`x1`, `y1`) and (`x2`, `y2`) (Compose's private `dist`).
fn dist(x1: f32, y1: f32, x2: i32, y2: i32) -> f32 {
    let x = x2 as f32 - x1;
    let y = y2 as f32 - y1;
    (x as f64).hypot(y as f64) as f32
}

/// The angle of (`x`, `y`) from 12 o'clock, clockwise, in 0..2π (Compose's private `atan`).
fn atan(y: f32, x: f32) -> f32 {
    let ret = atan2f(y, x) - QuarterCircle as f32;
    if ret < 0.0 { ret + FullCircle } else { ret }
}

/// Kotlin's `atan2(Float, Float)` (the JVM's, in doubles).
fn atan2f(y: f32, x: f32) -> f32 {
    (y as f64).atan2(x as f64) as f32
}

/// Kotlin's `cos(Float)` (the JVM's, in doubles).
fn cosf(x: f32) -> f32 {
    (x as f64).cos() as f32
}

/// Kotlin's `sin(Float)` (the JVM's, in doubles).
fn sinf(x: f32) -> f32 {
    (x as f64).sin() as f32
}

/// The dial's layout ids (Compose's private enum `LayoutId`).
#[derive(Clone, Copy, PartialEq, Debug)]
enum LayoutId {
    Selector,
    InnerCircle,
}

/// Whether a key event is a click: Enter's or Space's release (Compose's private `KeyEvent.isClick`).
fn is_click(event: &KeyEvent) -> bool {
    event.r#type == KeyEventType::KeyUp && is_enter(event)
}

/// Whether a key event is Enter's or Space's (Compose's private `KeyEvent.isEnter`).
fn is_enter(event: &KeyEvent) -> bool {
    matches!(event.key, Key::DirectionCenter | Key::Enter | Key::NumPadEnter | Key::Spacebar)
}

/// The layout for the window (Compose's internal `defaultTimePickerLayoutType`; Compose for desktop's actual): side
/// by side when the window ([`LocalWindowInfo`]'s container) is wider than tall.
#[track_caller]
pub(crate) fn default_time_picker_layout_type() -> TimePickerLayoutType {
    let container_size = LocalWindowInfo.current().container_size();
    if container_size.height < container_size.width {
        TimePickerLayoutType::Horizontal
    } else {
        TimePickerLayoutType::Vertical
    }
}

/// A full turn (Compose's `FullCircle`).
const FullCircle: f32 = (std::f64::consts::PI * 2.0) as f32;
/// Half a turn (Compose's `HalfCircle`).
const HalfCircle: f32 = FullCircle / 2.0;
/// A quarter turn, a Double as Compose's (`QuarterCircle = PI / 2`).
const QuarterCircle: f64 = std::f64::consts::PI / 2.0;
/// A minute's angle (Compose's `RadiansPerMinute`).
const RadiansPerMinute: f32 = FullCircle / 60.0;
/// An hour's angle (Compose's `RadiansPerHour`).
const RadiansPerHour: f32 = FullCircle / 12.0;
/// The z index of the period toggle's line (Compose's `SeparatorZIndex`).
const SeparatorZIndex: f32 = 2.0;
/// The largest number a field takes (Compose's `MaxValueForTextField`).
const MaxValueForTextField: i32 = 99;

/// The outer ring's radius for the dial's size (Compose's `OuterCircleToSizeRatio`: 101 dp of 256).
const OuterCircleToSizeRatio: f32 = 101.0 / TimePickerTokens::ClockDialContainerSize.0;
/// The inner ring's radius for the dial's size (Compose's `InnerCircleToSizeRatio`: 69 dp of 256).
const InnerCircleToSizeRatio: f32 = 69.0 / TimePickerTokens::ClockDialContainerSize.0;
const ClockDisplayBottomMargin: Dp = Dp(36.0);
const ClockFaceBottomMargin: Dp = Dp(24.0);
const DisplaySeparatorWidth: Dp = Dp(24.0);

const SupportLabelTop: Dp = Dp(7.0);
const MaxDistance: Dp = Dp(74.0);
const MinimumInteractiveSize: Dp = Dp(48.0);
/// The minutes on the dial (Compose's `Minutes`).
const Minutes: [i32; 12] = [0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55];
/// The hours on the dial (Compose's `Hours`).
const Hours: [i32; 12] = [12, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
/// The 24-hour clock's inner hours (Compose's `ExtraHours`: each of `Hours` % 12 + 12).
const ExtraHours: [i32; 12] = [12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23];
/// The toggle's distance from the fields without the updated toggle (Compose's `PeriodTogglePaddingOld`) and with
/// it (`PeriodTogglePaddingSmall`, also the toggle's halves' gap and inset). (Compose's `PeriodTogglePaddingLarge`
/// is used nowhere.)
const PeriodTogglePaddingOld: Dp = Dp(12.0);
const PeriodTogglePaddingSmall: Dp = Dp(4.0);
/// The smallest the toggle's AM and PM shrink to fit (Compose's `PeriodToggleMinFontSize`).
const PeriodToggleMinFontSize: TextUnit = TextUnit::new(6.0, TextUnitType::Sp);

/// The heights at which the side-by-side dial is its full size or its middle one (Compose's `TimePickerMaxHeight`,
/// `TimePickerMidHeight`), the middle size (`ClockDialMidContainerSize`) and the smallest (`ClockDialMinContainerSize`,
/// which the dialog reads).
const TimePickerMaxHeight: Dp = Dp(384.0);
const TimePickerMidHeight: Dp = Dp(330.0);
const ClockDialMidContainerSize: Dp = Dp(238.0);
pub(crate) const ClockDialMinContainerSize: Dp = Dp(200.0);

/// The text field's visibility (Compose's private `Modifier.visible`).
trait VisibleModifierExt {
    /// Measured but laid out as nothing unless `visible` (Compose's private `Modifier.visible`): it stays composed,
    /// which keeps the focus handling right.
    fn visible(self, visible: bool) -> Modifier;
}

impl VisibleModifierExt for Modifier {
    fn visible(self, visible: bool) -> Modifier {
        self.then_element(VisibleModifier { visible })
    }
}

/// Compose's private `VisibleModifier`: equal by its visibility.
#[derive(Clone, PartialEq)]
struct VisibleModifier {
    visible: bool,
}

impl ModifierNodeElement for VisibleModifier {
    type Node = VisibleModifier;
    fn create(&self) -> VisibleModifier {
        self.clone()
    }
    fn update(&self, node: &mut VisibleModifier) {
        node.visible = self.visible;
    }
    fn name(&self) -> &'static str {
        "visible"
    }
}

impl ModifierNode for VisibleModifier {
    node_capabilities!(layout);
}

impl LayoutModifierNode for VisibleModifier {
    fn measure(
        &mut self,
        scope: &MeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        let placeable = measurable.measure(constraints);

        if !self.visible {
            return scope.layout(0, 0, |_| {});
        }
        scope.layout(placeable.width(), placeable.height(), move |p| p.place(&placeable, 0, 0))
    }
}

/// The side-by-side dial's size for the height there is (Compose's internal `ClockFaceSizeModifier`): its full size
/// from 384 dp, its middle one from 330 dp, else its smallest. (Compose's, a class without `equals`, is another
/// modifier each composition, its node updated with nothing to update; this one is equal to itself: the same layout.)
#[derive(Clone, PartialEq)]
pub(crate) struct ClockFaceSizeModifier;

impl ModifierNodeElement for ClockFaceSizeModifier {
    type Node = ClockFaceSizeModifier;
    fn create(&self) -> ClockFaceSizeModifier {
        ClockFaceSizeModifier
    }
    fn update(&self, _: &mut ClockFaceSizeModifier) {}
    fn name(&self) -> &'static str {
        "ClockFaceSizeModifier"
    }
}

impl ModifierNode for ClockFaceSizeModifier {
    node_capabilities!(layout);
}

impl LayoutModifierNode for ClockFaceSizeModifier {
    fn measure(
        &mut self,
        scope: &MeasureScope,
        measurable: &dyn Measurable,
        constraints: Constraints,
    ) -> MeasureResult {
        let max = scope.to_dp(constraints.max_height as f32);
        let size = scope.round_to_px(if max >= TimePickerMaxHeight {
            TimePickerTokens::ClockDialContainerSize
        } else if max >= TimePickerMidHeight {
            ClockDialMidContainerSize
        } else {
            ClockDialMinContainerSize
        });

        let placeable = measurable.measure(Constraints::fixed(size, size));
        scope.layout(placeable.width(), placeable.height(), move |p| p.place(&placeable, 0, 0))
    }
}

/// What a time input does when what is typed is wrong (Compose's internal interface `TimeInputErrorHandler`).
pub(crate) trait TimeInputErrorHandler {
    fn on_error(&self);
}

/// The time input's error handler (Compose's internal `rememberTimeInputErrorHandler`; Compose for desktop's actual):
/// a reject haptic feedback, whether touch exploration is on or not.
#[kompozable]
pub(crate) fn remember_time_input_error_handler(is_touch_exploration_enabled: bool) -> Rc<dyn TimeInputErrorHandler> {
    // (Compose for desktop's actual doesn't read it)
    let _ = is_touch_exploration_enabled;
    let haptics = LocalHapticFeedback.current();
    remember_keyed(haptics.clone(), move || {
        Rc::new(TimeInputErrorHandlerImpl { haptics }) as Rc<dyn TimeInputErrorHandler>
    })
}

/// Compose for desktop's private `TimeInputErrorHandlerImpl`: a reject haptic feedback.
struct TimeInputErrorHandlerImpl {
    haptics: HapticFeedback,
}

impl TimeInputErrorHandler for TimeInputErrorHandlerImpl {
    fn on_error(&self) {
        self.haptics.perform_haptic_feedback(HapticFeedbackType::Reject);
    }
}
