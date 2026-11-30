//! How a field's text is shown (Compose's OutputTransformation), a [`TextFieldBuffer`] of the text changed for the
//! display alone (inserting separators, a prefix or a suffix, styles): the state keeps the text as it is, and the
//! selection maps between the two.

use super::text_field_buffer::TextFieldBuffer;
use kompoz_runtime::named;
use std::rc::Rc;

/// What changes a field's text for showing it (Compose's OutputTransformation, a `fun interface`): any
/// `Fn(&mut TextFieldBuffer)` is one (Kotlin's `OutputTransformation { … }`).
pub trait OutputTransformation: kompoz_runtime::kt::KtClassOf {
    /// Changes `buffer` (the text and selection now) to what is shown (Compose's `TextFieldBuffer.transformOutput()`).
    fn transform_output(&self, buffer: &mut TextFieldBuffer);
}

impl<F: Fn(&mut TextFieldBuffer) + 'static> OutputTransformation for F {
    fn transform_output(&self, buffer: &mut TextFieldBuffer) {
        self(buffer)
    }
}

/// An output transformation from `transform` (Kotlin's SAM constructor `OutputTransformation { … }`).
///
/// Kotlin: `OutputTransformation(transform: TextFieldBuffer.() -> Unit)`
pub fn output_transformation(transform: impl Fn(&mut TextFieldBuffer) + 'static) -> Rc<dyn OutputTransformation> {
    Rc::new(transform)
}

/// A mask's output transformation (KompozR's own, as the C++ Kompoz's: Compose has none): the field's text shown in
/// `mask`'s places — each `mask_char` in it a place for one character typed — with the mask's own characters inserted
/// between them as far as the text goes, the state's text kept as typed. The value-based fields' twin is
/// [`MaskVisualTransformation`](kompoz_text::input::MaskVisualTransformation).
///
/// Kotlin: `MaskOutputTransformation(mask: String, maskChar: Char = '#')`
#[named]
pub fn MaskOutputTransformation(
    mask: impl Into<String>,
    #[default('#')] mask_char: char,
) -> Rc<dyn OutputTransformation> {
    let mask: String = mask.into();
    let parts: Vec<(String, bool)> = mask.chars().map(|c| (c.to_string(), c == mask_char)).collect();
    Rc::new(move |buffer: &mut TextFieldBuffer| {
        let mut at = 0; // (in the buffer, as it grows)
        for (part, place) in &parts {
            if at >= buffer.length() {
                break; // (nothing typed beyond: no more of the mask)
            }
            if !place {
                buffer.insert(at, part);
                at += part.len();
            } else {
                // (over the character typed in this place)
                at += buffer.char_at(at).len_utf8();
            }
        }
    })
}
