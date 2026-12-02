//! kompoz-preview's tests' fixture: previews of a crate of their own, in two of its modules, and the composable they
//! show (a swatch: a colored box and a label, its colors the theme's); and the previews of a provider's values.

#![allow(non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_preview::{PreviewParameterProvider, preview};
use kompoz_runtime::*;
use kompoz_text::TextStyle;
use kompoz_ui::Modifier;
use kompoz_ui::platform::is_system_in_dark_theme;
use kompoz_ui::strings::LocalStrings;

/// A box of the theme's color (dark or light) and what the library's texts' locale is.
#[kompozable]
pub fn Swatch(#[default("swatch".to_string())] label: String) {
    let dark = is_system_in_dark_theme();
    let color = if dark { Color::from_argb(0xff1e3a8a) } else { Color::from_argb(0xfffbbf24) };
    let locale = LocalStrings.current().locale.clone();
    Column(
        modifier = Modifier.padding(8.dp()),
        content = move || {
            Box(modifier = Modifier.size_wh(48.dp(), 24.dp()).background(color));
            BasicText(
                format!("{label} {locale}"),
                style = TextStyle { font_size: 12.sp(), color: Color::from_argb(0xff202020), ..TextStyle::Default },
            );
        },
    );
}

/// Two previews of one function: a fixed size on a background, and a dark one.
#[preview(name = "Fixed", width_dp = 120, height_dp = 80, show_background = true)]
#[preview(name = "Dark", ui_mode = 0x21, show_background = true, background_color = 0xff000000)]
#[kompozable]
pub fn SwatchPreview() {
    Swatch();
}

pub mod more {
    use super::*;

    /// A preview in another module, after `#[kompozable]`, its content's own size, in Turkish.
    #[kompozable]
    #[preview(locale = "tr-rTR", group = "locales")]
    pub fn TurkishSwatch() {
        Swatch(label = "örnek".to_string());
    }
}

/// The swatch's labels, given by a provider (Compose's `PreviewParameterProvider`) that names the second.
#[derive(Default)]
pub struct LabelProvider;

impl PreviewParameterProvider<String> for LabelProvider {
    fn values(&self) -> Vec<String> {
        vec!["one".to_string(), "two".to_string(), "three".to_string()]
    }

    fn get_display_name(&self, index: i32) -> Option<String> {
        (index == 1).then(|| "Second".to_string())
    }
}

/// A preview of each of the provider's values but the last (`limit`).
#[preview(name = "Labels")]
#[kompozable]
pub fn LabelledSwatch(#[preview_parameter(LabelProvider, limit = 2)] label: String) {
    Swatch(label = label);
}
