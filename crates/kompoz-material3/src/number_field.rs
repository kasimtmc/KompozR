//! A text field for a number with buttons that step it (a spinner): Material's [`TextField`] and
//! [`OutlinedTextField`] with − and + at its end ([`NumberField`], [`OutlinedNumberField`]). Compose has none — it is
//! the C++ Kompoz's own (stage 16 C1), written as Compose's fields are, its value an `Int`, a `Long`, a `Float` or a
//! `Double` ([`NumberFieldValue`]):
//!
//! ```text
//! var quantity by remember { mutableStateOf(1) }
//! NumberField(value = quantity, onValueChange = { quantity = it }, valueRange = 1..99, label = { Text("Adet") })
//!
//! var weight by remember { mutableStateOf(2.5) }
//! OutlinedNumberField(value = weight, onValueChange = { weight = it }, valueRange = 0.0..20.0, step = 0.5,
//!                     suffix = { Text("kg") }, label = { Text("Ağırlık") })
//! ```
//!
//! The text is typed freely — digits, the language's decimal separator ([`Strings`]' `decimal_separator`: the other
//! one typed becomes it), a minus first where the range goes below 0; anything else typed or pasted is dropped — and
//! becomes the value as the field loses the focus or Enter is pressed: read, kept in the range and rounded to
//! `decimals` places (a whole number type's to whole numbers). The buttons, Up and Down step it by `step` at once
//! (held, a button repeats: one step after 400 ms, then one every 60 ms; Page Up and Page Down step ten times as far),
//! each step a new value. `decimals` unset: as many as `step` has. While the field isn't being edited, the text
//! follows the value. Accessibility services see its range and value (a finite range) and can set it.
//!
//! [`Strings`]: kompoz_ui::strings::Strings

#![allow(clippy::too_many_arguments)]

use crate::icon::VectorIcon;
use crate::icon_button::IconButton;
use crate::internal::icons::Icons;
use crate::outlined_text_field::OutlinedTextField;
use crate::text::LocalTextStyle;
use crate::text_field::TextField;
use crate::text_field_defaults::{
    OutlinedTextFieldDefaults, TextFieldColors, TextFieldDefaults, TextFieldLabel, TextFieldSlot,
};
use kompoz_coroutines::{LaunchedEffect, delay};
use kompoz_foundation::prelude::*;
use kompoz_graphics::Shape;
use kompoz_runtime::{SideEffect, kompozable, remember, remember_updated_state};
use kompoz_text::TextStyle;
use kompoz_ui::input::{Key, KeyEventType};
use kompoz_ui::platform::{ImeAction, KeyboardType};
use kompoz_ui::semantics::{ProgressBarRangeInfo, SemanticsConfiguration};
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Modifier};
use std::cell::{Cell, RefCell};
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// A number a [`NumberField`] edits (Kotlin's `Int`, `Long`, `Float`, `Double`): kept as a `f64` while edited, a
/// whole number type's rounded to whole numbers (its text without a separator).
pub trait NumberFieldValue: Copy + PartialEq + 'static {
    /// A whole number type (no separator, values rounded).
    const WHOLE: bool;
    fn to_f64(self) -> f64;
    /// `v` (already rounded and in range) as this type.
    fn from_f64(v: f64) -> Self;
    /// Every value of the type (a number field's range unless one is given): a float's infinite one.
    fn unbounded() -> RangeInclusive<Self>;
}

macro_rules! number_field_values {
    ($($t:ty: $whole:expr, $lo:expr, $hi:expr);*) => {$(
        impl NumberFieldValue for $t {
            const WHOLE: bool = $whole;
            fn to_f64(self) -> f64 {
                self as f64
            }
            fn from_f64(v: f64) -> Self {
                if $whole { v.round() as $t } else { v as $t }
            }
            fn unbounded() -> RangeInclusive<Self> {
                $lo..=$hi
            }
        }
    )*};
}
number_field_values!(
    i32: true, i32::MIN, i32::MAX;
    i64: true, i64::MIN, i64::MAX;
    f32: false, f32::NEG_INFINITY, f32::INFINITY;
    f64: false, f64::NEG_INFINITY, f64::INFINITY
);

/// As many places as `step` has (0.25: 2), up to 6.
fn places_of(step: f64) -> i32 {
    (0..=6)
        .find(|&places| {
            let scaled = step * 10f64.powi(places);
            (scaled - scaled.round()).abs() < 1e-6 * scaled.abs().max(1.0)
        })
        .unwrap_or(6)
}

fn round_to(v: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (v * scale).round() / scale
}

/// How a field's number is read, shown and kept: its places, the language's separator, its range.
#[derive(Clone, PartialEq, Debug)]
struct Format {
    places: i32,
    separator: String,
    from: f64,
    to: f64,
}

impl Format {
    fn fit(&self, v: f64) -> f64 {
        round_to(v.clamp(self.from, self.to), self.places)
    }

    fn show(&self, v: f64) -> String {
        let mut v = round_to(v, self.places);
        if v == 0.0 {
            v = 0.0; // (no "-0")
        }
        let text = format!("{v:.*}", self.places.max(0) as usize);
        if self.places > 0 { text.replacen('.', &self.separator, 1) } else { text }
    }

    /// The text as a number (either separator), none if it isn't one ("", "-", ",").
    fn read(&self, text: &str) -> Option<f64> {
        let text = text.replace(self.separator.as_str(), ".").replace(',', ".");
        // (a number as typed: an optional minus, digits, one point; Rust's parser would take "inf" and "1e5" too)
        let digits = text.strip_prefix('-').unwrap_or(&text);
        let valid = !digits.is_empty()
            && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
            && digits.matches('.').count() <= 1
            && digits.chars().any(|c| c.is_ascii_digit());
        if valid { text.parse().ok() } else { None }
    }

    /// What typing (or pasting) leaves: its digits, its first separator (none for whole numbers), a minus first where
    /// the range goes below 0; the rest dropped ("1 234,5" pasted: 1234,5). The other separator typed becomes this
    /// one.
    fn allowed(&self, proposed: &str) -> String {
        let other = if self.separator == "." { "," } else { "." };
        let proposed = proposed.replace(other, &self.separator);
        let mut kept = String::new();
        let mut separator_seen = false;
        let mut rest = proposed.as_str();
        while let Some(c) = rest.chars().next() {
            if c.is_ascii_digit() || (c == '-' && kept.is_empty() && self.from < 0.0) {
                kept.push(c);
            } else if self.places > 0 && !separator_seen && rest.starts_with(self.separator.as_str()) {
                separator_seen = true;
                kept.push_str(&self.separator);
                rest = &rest[self.separator.len()..];
                continue;
            }
            rest = &rest[c.len_utf8()..];
        }
        kept
    }
}

/// A − or + button: a click steps once; held, it steps on (after 400 ms, then every 60 ms), faster than clicks could.
#[kompozable]
fn StepButton(icon: kompoz_graphics::ImageVector, description: String, enabled: bool, step: Rc<dyn Fn()>) {
    let source = remember(MutableInteractionSource::new);
    let latest = remember_updated_state!(step);
    // (this press stepped on its own: its click doesn't)
    let repeated = remember(|| Rc::new(Cell::new(false)));
    let pressed = source.collect_is_pressed_as_state().value();
    let (held, repeat) = (latest.clone(), repeated.clone());
    LaunchedEffect(pressed && enabled, async move {
        if !pressed || !enabled {
            return;
        }
        repeat.set(false);
        delay(Duration::from_millis(400)).await;
        loop {
            repeat.set(true);
            (held.value())();
            delay(Duration::from_millis(60)).await;
        }
    });
    IconButton(
        move || {
            if !repeated.replace(false) {
                (latest.value())();
            }
        },
        enabled = enabled,
        interaction_source = Some(source.clone()),
        content = move || VectorIcon(icon.clone(), Some(description.clone())),
    );
}

/// A number field's own state across compositions: the field's text, whether it was being edited, what KompozR last
/// put there.
#[derive(Clone)]
struct NumberFieldState {
    field: TextFieldState,
    focused: Rc<Cell<bool>>,
    shown: Rc<RefCell<String>>,
}

/// The latest value, change and format, read by the callbacks the field keeps.
type Latest = (f64, Option<Rc<dyn Fn(f64)>>, Format);

#[kompozable]
fn NumberFieldImpl(
    outlined: bool,
    value: f64,
    whole: bool,
    on_value_change: Option<Rc<dyn Fn(f64)>>,
    modifier: Modifier,
    value_range: Option<(f64, f64)>,
    step: Option<f64>,
    decimals: Option<i32>,
    field: FieldOptions,
) {
    let strings = LocalStrings.current();
    let step = step.filter(|s| *s > 0.0).unwrap_or(1.0);
    let (from, to) = value_range.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
    let format = Format {
        places: if whole { 0 } else { decimals.filter(|d| *d >= 0).unwrap_or_else(|| places_of(step)) },
        separator: strings.decimal_separator.clone(),
        from: from.min(to),
        to: from.max(to),
    };
    let initial = format.show(value);
    let state = remember(|| NumberFieldState {
        field: TextFieldState::new(&initial),
        focused: Rc::new(Cell::new(false)),
        shown: Rc::new(RefCell::new(initial.clone())),
    });
    let latest = remember_updated_state!((value, on_value_change.clone(), format.clone()) as Latest);
    let text = state.field.clone();

    // A new value: shown as it is.
    let show: Rc<dyn Fn(&str)> = {
        let (text, shown) = (text.clone(), state.shown.clone());
        Rc::new(move |t: &str| {
            *shown.borrow_mut() = t.to_string();
            if text.text() != t {
                text.set_text_and_place_cursor_at_end(t);
            }
        })
    };
    // A value set: kept in the range, shown, and told if it changed.
    let set: Rc<dyn Fn(f64)> = {
        let (latest, show) = (latest.clone(), show.clone());
        Rc::new(move |v: f64| {
            let (current, change, f) = latest.value();
            let v = f.fit(v);
            show(&f.show(v));
            if let Some(change) = change
                && v != current
            {
                change(v);
            }
        })
    };
    // The text the user typed (not what KompozR last showed): the value it reads as, else the value back.
    let commit: Rc<dyn Fn()> = {
        let (latest, text, set, show, shown) =
            (latest.clone(), text.clone(), set.clone(), show.clone(), state.shown.clone());
        Rc::new(move || {
            let (current, _, f) = latest.value();
            if text.text() == *shown.borrow() {
                // (untouched: a value set meanwhile stays)
                return show(&f.show(f.fit(current)));
            }
            set(f.read(&text.text()).unwrap_or(current));
        })
    };
    let step_by: Rc<dyn Fn(f64)> = {
        let (latest, text, set) = (latest.clone(), text.clone(), set.clone());
        Rc::new(move |steps: f64| {
            let (current, _, f) = latest.value();
            let base = f.read(&text.text()).unwrap_or(current);
            set(base + steps * step);
        })
    };

    // The field itself focused (not its buttons): being edited. Left, what was typed becomes the value; not being
    // edited, the text follows the value.
    let own = remember(MutableInteractionSource::new);
    let source = field.interaction_source.clone().unwrap_or(own);
    let editing = source.collect_is_focused_as_state().value();
    {
        let (focused, format, commit, show) = (state.focused.clone(), format.clone(), commit.clone(), show.clone());
        SideEffect(move || {
            let was = focused.replace(editing);
            if was && !editing {
                return commit();
            }
            if !editing {
                show(&format.show(format.fit(value)));
            }
        });
    }

    let editable = field.enabled && !field.read_only;
    let fitted = format.fit(value);
    let trailing: TextFieldSlot = {
        let (can_decrease, can_increase) = (editable && fitted > format.from, editable && fitted < format.to);
        let (step_by, decrease, increase) = (step_by.clone(), strings.decrease.clone(), strings.increase.clone());
        Rc::new(move || {
            let (step_by, decrease, increase) = (step_by.clone(), decrease.clone(), increase.clone());
            Row(
                vertical_alignment = Alignment::CenterVertically,
                content = move || {
                    let (down, up) = (step_by.clone(), step_by.clone());
                    StepButton(Icons::Filled::Remove(), decrease.clone(), can_decrease, Rc::new(move || down(-1.0)));
                    StepButton(Icons::Filled::Add(), increase.clone(), can_increase, Rc::new(move || up(1.0)));
                },
            );
        })
    };
    let keys = step_by.clone();
    // Up and Down step it, Page Up and Page Down ten times as far (in the field or on its buttons).
    let mut m = modifier.on_preview_key_event(move |e| {
        if !editable || e.r#type != KeyEventType::KeyDown {
            return false;
        }
        let steps = match e.key {
            Key::DirectionUp => 1.0,
            Key::DirectionDown => -1.0,
            Key::PageUp => 10.0,
            Key::PageDown => -10.0,
            _ => return false,
        };
        keys(steps);
        true
    });
    // Its range and value to accessibility services, which can set it (within a finite range).
    if format.from.is_finite() && format.to.is_finite() {
        let (from, to, set) = (format.from as f32, format.to as f32, set.clone());
        m = m.semantics_with(false, move |c: &mut SemanticsConfiguration| {
            c.set_progress_bar_range_info(ProgressBarRangeInfo::new(fitted as f32, from..=to, 0));
            if editable {
                let set = set.clone();
                c.set_progress(move |to: f32| {
                    set(to as f64);
                    true
                });
            }
        });
    }
    let keyboard_options = KeyboardOptions {
        keyboard_type: if format.places > 0 { KeyboardType::Decimal } else { KeyboardType::Number },
        ime_action: ImeAction::Done,
        ..field.keyboard_options.clone()
    };
    let submit = commit.clone();
    let on_keyboard_action: Rc<dyn KeyboardActionHandler> = Rc::new(move |_: &dyn Fn()| submit());
    let allowed = format.clone();
    let input = InputTransformation.by_value(move |_current, proposed| allowed.allowed(&proposed));
    let FieldOptions {
        enabled,
        read_only,
        text_style,
        label,
        placeholder,
        leading_icon,
        prefix,
        suffix,
        supporting_text,
        is_error,
        shape,
        colors,
        ..
    } = field;
    if outlined {
        OutlinedTextField(
            text,
            modifier = m,
            enabled = enabled,
            read_only = read_only,
            text_style = text_style,
            label = label,
            placeholder = placeholder,
            leading_icon = leading_icon,
            trailing_icon = Some(trailing),
            prefix = prefix,
            suffix = suffix,
            supporting_text = supporting_text,
            is_error = is_error,
            input_transformation = Some(input),
            keyboard_options = keyboard_options,
            on_keyboard_action = Some(on_keyboard_action),
            line_limits = TextFieldLineLimits::SingleLine,
            shape = shape.unwrap_or_else(OutlinedTextFieldDefaults::shape),
            colors = colors.unwrap_or_else(|| OutlinedTextFieldDefaults.colors()),
            interaction_source = Some(source),
        );
    } else {
        TextField(
            text,
            modifier = m,
            enabled = enabled,
            read_only = read_only,
            text_style = text_style,
            label = label,
            placeholder = placeholder,
            leading_icon = leading_icon,
            trailing_icon = Some(trailing),
            prefix = prefix,
            suffix = suffix,
            supporting_text = supporting_text,
            is_error = is_error,
            input_transformation = Some(input),
            keyboard_options = keyboard_options,
            on_keyboard_action = Some(on_keyboard_action),
            line_limits = TextFieldLineLimits::SingleLine,
            shape = shape.unwrap_or_else(TextFieldDefaults::shape),
            colors = colors.unwrap_or_else(|| TextFieldDefaults.colors()),
            interaction_source = Some(source),
        );
    }
}

/// The field's own parameters a number field passes on (its text, keyboard type, line limits and trailing icon are
/// the number field's).
#[derive(Clone)]
struct FieldOptions {
    enabled: bool,
    read_only: bool,
    text_style: TextStyle,
    label: Option<TextFieldLabel>,
    placeholder: Option<TextFieldSlot>,
    leading_icon: Option<TextFieldSlot>,
    prefix: Option<TextFieldSlot>,
    suffix: Option<TextFieldSlot>,
    supporting_text: Option<TextFieldSlot>,
    is_error: bool,
    keyboard_options: KeyboardOptions,
    shape: Option<Arc<dyn Shape>>,
    colors: Option<TextFieldColors>,
    interaction_source: Option<MutableInteractionSource>,
}

/// `value` and its change in `f64`s, as the field keeps them.
fn as_f64<T: NumberFieldValue>(
    value: T,
    on_value_change: impl Fn(T) + 'static,
    value_range: RangeInclusive<T>,
    step: Option<T>,
) -> (f64, Rc<dyn Fn(f64)>, Option<(f64, f64)>, Option<f64>) {
    (
        value.to_f64(),
        Rc::new(move |v: f64| on_value_change(T::from_f64(v))),
        Some((value_range.start().to_f64(), value_range.end().to_f64())),
        step.map(T::to_f64),
    )
}

/// A filled text field for a number with − and + at its end (KompozR's own, the C++ Kompoz's: see the
/// [module](self)): `value` in `value_range` (by default every value of its type), stepped by `step` (1 where `None`), shown with
/// `decimals` places (`None`: as many as `step` has; whole numbers for an `Int`'s or a `Long`'s), each new value given
/// to `on_value_change`. The other parameters as [`TextField`]'s (`shape` and `colors` `None`: its defaults).
///
/// Kotlin: `NumberField(value: T, onValueChange: (T) -> Unit, modifier: Modifier = Modifier)`
#[kompozable]
pub fn NumberField<T: NumberFieldValue>(
    value: T,
    on_value_change: impl Fn(T) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(NumberFieldValue::unbounded())] value_range: RangeInclusive<T>,
    #[default(None)] step: Option<T>,
    #[default(None)] decimals: Option<i32>,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(LocalTextStyle.current())] text_style: TextStyle,
    #[default(None)] label: Option<TextFieldLabel>,
    #[default(None)] placeholder: Option<TextFieldSlot>,
    #[default(None)] leading_icon: Option<TextFieldSlot>,
    #[default(None)] prefix: Option<TextFieldSlot>,
    #[default(None)] suffix: Option<TextFieldSlot>,
    #[default(None)] supporting_text: Option<TextFieldSlot>,
    #[default(false)] is_error: bool,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(None)] shape: Option<Arc<dyn Shape>>,
    #[default(None)] colors: Option<TextFieldColors>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
) {
    let (value, change, range, step) = as_f64(value, on_value_change, value_range, step);
    let field = FieldOptions {
        enabled,
        read_only,
        text_style,
        label,
        placeholder,
        leading_icon,
        prefix,
        suffix,
        supporting_text,
        is_error,
        keyboard_options,
        shape,
        colors,
        interaction_source,
    };
    NumberFieldImpl(false, value, T::WHOLE, Some(change), modifier, range, step, decimals, field);
}

/// An outlined text field for a number with − and + at its end: [`NumberField`] in [`OutlinedTextField`]'s look.
///
/// Kotlin: `OutlinedNumberField(value: T, onValueChange: (T) -> Unit, modifier: Modifier = Modifier)`
#[kompozable]
pub fn OutlinedNumberField<T: NumberFieldValue>(
    value: T,
    on_value_change: impl Fn(T) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(NumberFieldValue::unbounded())] value_range: RangeInclusive<T>,
    #[default(None)] step: Option<T>,
    #[default(None)] decimals: Option<i32>,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(LocalTextStyle.current())] text_style: TextStyle,
    #[default(None)] label: Option<TextFieldLabel>,
    #[default(None)] placeholder: Option<TextFieldSlot>,
    #[default(None)] leading_icon: Option<TextFieldSlot>,
    #[default(None)] prefix: Option<TextFieldSlot>,
    #[default(None)] suffix: Option<TextFieldSlot>,
    #[default(None)] supporting_text: Option<TextFieldSlot>,
    #[default(false)] is_error: bool,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(None)] shape: Option<Arc<dyn Shape>>,
    #[default(None)] colors: Option<TextFieldColors>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
) {
    let (value, change, range, step) = as_f64(value, on_value_change, value_range, step);
    let field = FieldOptions {
        enabled,
        read_only,
        text_style,
        label,
        placeholder,
        leading_icon,
        prefix,
        suffix,
        supporting_text,
        is_error,
        keyboard_options,
        shape,
        colors,
        interaction_source,
    };
    NumberFieldImpl(true, value, T::WHOLE, Some(change), modifier, range, step, decimals, field);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(places: i32, separator: &str, from: f64) -> Format {
        Format { places, separator: separator.to_string(), from, to: f64::INFINITY }
    }

    #[test]
    fn numbers_are_read_shown_and_typed_in_the_languages_form() {
        assert_eq!(places_of(1.0), 0);
        assert_eq!(places_of(0.25), 2);
        assert_eq!(places_of(0.5), 1);
        let tr = format(1, ",", 0.0);
        assert_eq!(tr.show(2.5), "2,5");
        assert_eq!(tr.show(-0.01), "0,0");
        assert_eq!(tr.read("3,26"), Some(3.26));
        assert_eq!(tr.read("3.26"), Some(3.26));
        assert_eq!(tr.read(""), None);
        assert_eq!(tr.read(","), None);
        assert_eq!(tr.read("inf"), None);
        assert_eq!(tr.allowed("1 234.5"), "1234,5");
        assert_eq!(tr.allowed("-5"), "5"); // (the range doesn't go below 0)
        let int = format(0, ".", -10.0);
        assert_eq!(int.allowed("-1a,2"), "-12");
        assert_eq!(int.read("-"), None);
        assert_eq!(int.read("-12"), Some(-12.0));
    }
}
