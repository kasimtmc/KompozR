//! A one-time code typed in boxes, a character each (a verification code, a PIN): [`OtpField`]. Compose has none —
//! it is the C++ Kompoz's own (stage 16 C1), written as Compose's text fields are:
//!
//! ```text
//! var code by remember { mutableStateOf("") }
//! OtpField(value = code, onValueChange = { code = it }, length = 6, onComplete = { verify(it) })
//! ```
//!
//! One text field under the boxes: typing fills the next box, Backspace empties the last, a code pasted fills them all
//! at once (only the characters the keyboard type takes: digits for `Number`, `NumberPassword` and `Phone`, else
//! letters and digits; the rest dropped). The box the next character goes in is outlined in the scheme's primary
//! (error: `is_error`), the caret blinking in it. `on_complete` is told the code as the last box is filled;
//! `obscure_text` shows dots for the characters typed (a PIN). Accessibility services read the field, not the boxes.

#![allow(clippy::too_many_arguments)]

use crate::material_theme::MaterialTheme;
use crate::text::Text;
use kompoz_animation::{
    LinearEasing, RepeatMode, StartOffset, infinite_repeatable, remember_infinite_transition, tween,
};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, CornerSize, Dp, RoundedCornerShape, Shape, SolidColor};
use kompoz_runtime::{KompozitionLocalProvider, kompozable, named_args, remember, remember_updated_state};
use kompoz_text::{TextAlign, TextStyle};
use kompoz_ui::platform::{ImeAction, KeyboardType};
use kompoz_ui::semantics::SemanticsConfiguration;
use kompoz_ui::{Alignment, Modifier};
use std::rc::Rc;
use std::sync::Arc;

/// What the boxes take of `text`: the characters the keyboard's type allows (digits; or letters and digits), as many
/// as there are boxes.
fn code_of(text: &str, digits_only: bool, length: usize) -> String {
    text.chars()
        .filter(|&c| {
            let digit = c.is_ascii_digit();
            // (Latin letters, and the letters of the scripts after Latin-1's symbols, as the C++ Kompoz takes them)
            let letter =
                c.is_ascii_alphabetic() || (('\u{C0}'..'\u{2000}').contains(&c) && c != '\u{D7}' && c != '\u{F7}');
            digit || (!digits_only && letter)
        })
        .take(length)
        .collect()
}

/// `color` at `alpha` (Kotlin's `color.copy(alpha = …)`).
fn with_alpha(color: Color, alpha: f32) -> Color {
    named_args!(color.copy(alpha = alpha))
}

/// A one-time code typed in `length` boxes (KompozR's own, the C++ Kompoz's: see the [module](self)): `value` its
/// characters so far, each edit given to `on_value_change`, the whole code to `on_complete` as the last box is filled.
/// The characters in `text_style` (`None`: the theme's headline small, centered, in on-surface); 48 by 56 dp boxes 8
/// dp apart, as wide as its boxes unless `modifier` says otherwise.
///
/// Kotlin: `OtpField(value: String, onValueChange: (String) -> Unit, modifier: Modifier = Modifier)`
#[kompozable]
pub fn OtpField(
    value: impl Into<String>,
    on_value_change: impl Fn(String) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(6)] length: i32,
    #[default(true)] enabled: bool,
    #[default(false)] is_error: bool,
    #[default(false)] obscure_text: bool,
    #[default(KeyboardType::Number)] keyboard_type: KeyboardType,
    #[default(None)] on_complete: Option<Rc<dyn Fn(String)>>,
    #[default(None)] text_style: Option<TextStyle>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
) {
    let value: String = value;
    let cs = MaterialTheme::color_scheme();
    let length = length.max(1) as usize;
    let digits_only =
        matches!(keyboard_type, KeyboardType::Number | KeyboardType::NumberPassword | KeyboardType::Phone);
    let code = code_of(&value, digits_only, length);
    let characters: Vec<String> = code.chars().map(String::from).collect();
    let own = remember(MutableInteractionSource::new);
    let source = interaction_source.unwrap_or(own);
    let focused = source.collect_is_focused_as_state().value();
    let on_value_change: Rc<dyn Fn(String)> = Rc::new(on_value_change);
    let latest = remember_updated_state!((on_value_change, on_complete, code.clone()));
    // The caret in the box the next character goes in: on half a second, off half a second.
    let blink = remember_infinite_transition().animate_float(
        0.0,
        2.0,
        infinite_repeatable(tween(1000, 0, Arc::new(LinearEasing)), RepeatMode::Restart, StartOffset::default()),
    );

    let style = text_style.unwrap_or_else(|| {
        let color = if enabled { cs.on_surface } else { with_alpha(cs.on_surface, 0.38) };
        MaterialTheme::typography().headline_small.merge(&TextStyle { color, ..TextStyle::Default })
    });
    let style = TextStyle { text_align: TextAlign::Center, ..style };
    let shape: Arc<dyn Shape> = Arc::new(RoundedCornerShape(CornerSize::dp(Dp(8.0))));
    // The boxes over the field (the field itself unseen under them: its text, caret and selection clear): it takes the
    // typing, the taps and accessibility services' reading; the boxes are hidden from them.
    let decoration_box: DecorationBox = Rc::new(move |inner_text_field: &dyn Fn()| {
        let (characters, style, shape) = (characters.clone(), style.clone(), shape.clone());
        Box(content = || {
            Box(modifier = Modifier.match_parent_size(), content = || inner_text_field());
            Row(
                modifier =
                    Modifier.clear_and_set_semantics(|c: &mut SemanticsConfiguration| c.hide_from_accessibility()),
                horizontal_arrangement = Arrangement::spaced_by(Dp(8.0)),
                content = || {
                    // (the box the next character goes in; full, the last)
                    let next = characters.len().min(length - 1);
                    for i in 0..length {
                        let current = focused && i == next;
                        let border = if !enabled {
                            with_alpha(cs.on_surface, 0.12)
                        } else if is_error {
                            cs.error
                        } else if current {
                            cs.primary
                        } else {
                            cs.outline
                        };
                        let width = if current || (is_error && enabled) { 2.0 } else { 1.0 };
                        let (shown, style) = (characters.get(i).cloned(), style.clone());
                        Box(
                            modifier = Modifier.size_wh(Dp(48.0), Dp(56.0)).border(Dp(width), border, shape.clone()),
                            content_alignment = Alignment::Center,
                            content = move || {
                                if let Some(c) = &shown {
                                    Text(
                                        if obscure_text { "\u{2022}".to_string() } else { c.clone() },
                                        style = style.clone(),
                                    );
                                } else if current {
                                    let blink = blink.clone();
                                    let caret = if is_error { cs.error } else { cs.primary };
                                    Box(modifier = Modifier
                                        .size_wh(Dp(2.0), Dp(24.0))
                                        .graphics_layer_block(move |l| {
                                            l.set_alpha(if blink.value() < 1.0 { 1.0 } else { 0.0 })
                                        })
                                        .background(caret));
                                }
                            },
                        );
                    }
                },
            );
        });
    });
    // Each edit (what the boxes take of it) told; on_complete too as the last box is filled.
    let changed = move |next: String| {
        let (change, complete, before) = latest.value();
        let next = code_of(&next, digits_only, length);
        if next == before {
            return;
        }
        let filled = next.chars().count() == length && before.chars().count() != length;
        change(next.clone());
        if filled && let Some(complete) = complete {
            complete(next);
        }
    };
    let clear = Color::Transparent;
    let selection = TextSelectionColors::new(clear, clear);
    // As wide as its boxes (a BasicTextField is 280 dp by default), unless the modifier says otherwise.
    let width = Dp(48.0 * length as f32 + 8.0 * (length as f32 - 1.0));
    KompozitionLocalProvider(&[LocalTextSelectionColors.provides(selection)], move || {
        BasicTextFieldString(
            code.clone(),
            changed.clone(),
            modifier = modifier.clone().width(width),
            enabled = enabled,
            text_style = TextStyle { color: clear, ..TextStyle::Default },
            keyboard_options = KeyboardOptions {
                keyboard_type,
                ime_action: ImeAction::Done,
                auto_correct_enabled: Some(false),
                ..KeyboardOptions::Default
            },
            single_line = true,
            interaction_source = Some(source.clone()),
            cursor_brush = SolidColor(clear),
            decoration_box = Some(decoration_box.clone()),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::code_of;

    #[test]
    fn the_boxes_take_what_the_keyboard_type_allows() {
        assert_eq!(code_of("98-76-54", true, 4), "9876");
        assert_eq!(code_of("1a2", true, 4), "12");
        assert_eq!(code_of("a1-ş2", false, 6), "a1ş2");
        assert_eq!(code_of("12345", true, 4), "1234");
    }
}
