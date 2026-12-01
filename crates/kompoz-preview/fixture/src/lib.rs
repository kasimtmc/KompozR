//! kompoz-preview's tests' fixture: previews of a crate of their own, in two of its modules, and the composable they
//! show (a swatch: a colored box and a label, its colors the theme's).

#![allow(non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_preview::preview;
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
