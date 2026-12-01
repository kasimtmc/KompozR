//! What a preview shows: its function's content under the configuration its `#[preview]` gives.

use crate::{PreviewEntry, Wallpapers};
use kompoz_foundation::prelude::*;
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_graphics::{Color, Density, Dp, IntSize, LayoutDirection};
use kompoz_runtime::kt::AndroidLocaleList;
use kompoz_runtime::{KompozitionLocalProvider, kompozable};
use kompoz_ui::configuration::{Configuration, LocalConfiguration};
use kompoz_ui::platform::{
    LocalDensity, LocalDynamicTonalPalette, LocalLayoutDirection, LocalSystemTheme, SystemTheme,
};
use kompoz_ui::strings::{LocalStrings, Strings, is_rtl_language};
use kompoz_ui::{Alignment, Modifier};
use std::rc::Rc;

/// A preview as a composable's argument: its entry, compared by which one it is.
#[derive(Clone, Copy, Debug)]
pub struct PreviewSize(pub &'static PreviewEntry);

impl PartialEq for PreviewSize {
    fn eq(&self, other: &PreviewSize) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

/// A locale as `@Preview` takes it — a BCP 47 tag (`"tr-TR"`, `"sr-Latn"`), or Android's resource qualifier
/// (`"fr-rCA"`, `"b+sr+Latn"`) — as a BCP 47 tag.
pub fn locale_tag(locale: &str) -> String {
    let locale = locale.trim();
    if let Some(parts) = locale.strip_prefix("b+") {
        return parts.replace('+', "-");
    }
    locale
        .split(['-', '_'])
        .map(|p| p.strip_prefix('r').filter(|r| r.len() == 2).unwrap_or(p))
        .collect::<Vec<_>>()
        .join("-")
}

/// The seed color of Compose's example wallpaper (`Wallpapers`): the color it is dominated by.
fn wallpaper_seed(wallpaper: i32) -> Option<Color> {
    let argb = match wallpaper {
        Wallpapers::RED_DOMINATED_EXAMPLE => 0xffd32f2f_u32,
        Wallpapers::GREEN_DOMINATED_EXAMPLE => 0xff388e3c,
        Wallpapers::BLUE_DOMINATED_EXAMPLE => 0xff1976d2,
        Wallpapers::YELLOW_DOMINATED_EXAMPLE => 0xfffbc02d,
        _ => return None,
    };
    Some(Color::from_argb(argb))
}

/// Shows `preview` as an IDE does (its configuration applied over the window's: the module's docs), at the top left;
/// `on_size` is told the size it takes (px), which a PNG of it is cut to.
#[kompozable]
pub fn PreviewContent(preview: PreviewSize, on_size: Option<Rc<dyn Fn(IntSize)>>) {
    let entry = preview.0;
    let configuration = LocalConfiguration.current();
    let mut values = configuration.values();
    let density = LocalDensity.current();
    let font_scale = if entry.font_scale > 0.0 { entry.font_scale } else { density.font_scale };
    values.font_scale = font_scale;
    if entry.ui_mode != 0 {
        values.ui_mode = entry.ui_mode;
    }
    let theme = match entry.ui_mode & Configuration::UI_MODE_NIGHT_MASK {
        Configuration::UI_MODE_NIGHT_YES => SystemTheme::Dark,
        Configuration::UI_MODE_NIGHT_NO => SystemTheme::Light,
        _ => LocalSystemTheme.current(),
    };
    let device = entry.device();
    if entry.show_system_ui || !entry.device.trim().is_empty() {
        values.screen_width_dp = device.width_dp as i32;
        values.screen_height_dp = device.height_dp as i32;
        values.smallest_screen_width_dp = device.width_dp.min(device.height_dp) as i32;
    }
    let mut provided =
        vec![LocalDensity.provides(Density { density: density.density, font_scale }), LocalSystemTheme.provides(theme)];
    if !entry.locale.trim().is_empty() {
        let tag = locale_tag(entry.locale);
        values.locales = AndroidLocaleList::for_language_tags(&tag);
        provided.push(LocalStrings.provides(Strings::for_language(&tag)));
        let direction = if is_rtl_language(&tag) { LayoutDirection::Rtl } else { LayoutDirection::Ltr };
        provided.push(LocalLayoutDirection.provides(direction));
    }
    if let Some(seed) = wallpaper_seed(entry.wallpaper) {
        provided.push(LocalDynamicTonalPalette.provides(Some(DynamicTonalPalette::from_seed(seed))));
    }
    provided.push(LocalConfiguration.provides(Configuration::of_values(values)));

    // Its size: the one it asks, the device's whole screen with the system's UI, else its content's (wrapped, up to
    // the window: the device's screen).
    let mut modifier = Modifier;
    if entry.show_system_ui {
        modifier = modifier.size_wh(Dp(device.width_dp), Dp(device.height_dp));
    }
    if entry.width_dp > 0 {
        modifier = modifier.width(Dp(entry.width_dp as f32));
    }
    if entry.height_dp > 0 {
        modifier = modifier.height(Dp(entry.height_dp as f32));
    }
    if entry.show_background {
        let argb = entry.background_color as u32;
        let color = if entry.background_color == 0 { Color::White } else { Color::from_argb(argb) };
        modifier = modifier.background(color);
    }
    if let Some(on_size) = on_size {
        modifier = modifier.on_size_changed(move |size| on_size(size));
    }
    let content = entry.content;
    KompozitionLocalProvider(&provided, move || {
        Box(
            modifier = Modifier.fill_max_size(),
            content_alignment = Alignment::TopStart,
            content = move || {
                Box(modifier = modifier, content = move || content());
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::locale_tag;

    #[test]
    fn locales_as_android_writes_them() {
        assert_eq!(locale_tag("fr-rCA"), "fr-CA");
        assert_eq!(locale_tag("b+sr+Latn"), "sr-Latn");
        assert_eq!(locale_tag("tr"), "tr");
        assert_eq!(locale_tag("en-US"), "en-US");
    }
}
