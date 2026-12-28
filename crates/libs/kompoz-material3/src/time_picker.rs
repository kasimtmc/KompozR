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
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/material3/TimePicker.kt` (Copyright
//! 2023 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see
//! NOTICE).

use crate::button::{ButtonDefaults, TextButton, corner_based_shape_of};
use crate::calendar_locale::{default_locale, to_local_string_min};
use crate::color_scheme::ColorScheme;
use crate::content_color::LocalContentColor;
use crate::flags::KompozMaterial3Flags;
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

mod clock_dial;
mod defaults;
mod dial_state;
mod input;
mod layout;
mod scroll;
mod state;

use clock_dial::*;
pub use defaults::{TimeInputColors, TimeInputDefaults, TimePickerColors, TimePickerDefaults, TimePickerShapes};
use dial_state::*;
use input::*;
pub(crate) use input::{byte_offset, is_kotlin_digit, utf16_index, utf16_len};
use layout::*;
use scroll::*;
use state::*;
pub use state::{
    TimePickerLayoutType, TimePickerSelectionMode, TimePickerState, TimePickerStateExt, remember_time_picker_state,
};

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
/// Kotlin: `TimeInput(state: TimePickerState, shapes: TimePickerShapes, toggle: @Kompozable () -> Unit, modifier: Modifier = Modifier, colors: TimeInputColors = TimeInputDefaults.vibrantColors())`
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
/// Kotlin: `TimeScroll(state: TimePickerState, shapes: TimePickerShapes, toggle: @Kompozable () -> Unit, modifier: Modifier = Modifier, colors: TimePickerColors = TimePickerDefaults.vibrantColors())`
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
