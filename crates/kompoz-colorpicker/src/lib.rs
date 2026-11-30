//! Color pickers, as skydoves' colorpicker-compose gives them (the color picker Compose apps use; Material has none):
//! an HSV wheel or a palette image to pick from, sliders for the hue, saturation, brightness and alpha, and a tile
//! showing the color over a checkerboard, all sharing one controller; the C++ Kompoz's port (stage 16 C2):
//!
//! ```text
//! val controller = rememberColorPickerController()
//! HsvColorPicker(modifier = Modifier.size(240.dp), controller = controller,
//!                onColorChanged = { envelope -> color = envelope.color })
//! BrightnessSlider(modifier = Modifier.fillMaxWidth().height(32.dp), controller = controller)
//! AlphaTile(modifier = Modifier.size(48.dp), controller = controller)
//! ```
//!
//! A tap picks where it lands, a drag follows the finger (`on_start`, `on_finish`), and `on_color_picking_finished`
//! has the color once it is let go; `on_color_changed` hears every change (debounced by the controller's
//! `debounce_duration`).

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

mod controller;
mod picker;
mod slider;

pub use controller::{ColorChangeSource, ColorEnvelope, ColorPickerController, remember_color_picker_controller};
pub use picker::{HsvColorPicker, ImageColorPicker, PaletteContentScale};
pub use slider::{AlphaSlider, AlphaTile, BrightnessSlider, HueSlider, SaturationSlider, SliderOrientation};

/// The color arithmetic colorpicker-compose's widgets share.
pub mod detail {
    use kompoz_graphics::Color;

    /// A color's AARRGGBB hex code, as colorpicker-compose writes it (`"ffff0000"`).
    pub fn hex_code(color: Color) -> String {
        let hex = |c: f32| format!("{:02x}", ((c * 255.0) as i32).clamp(0, 255));
        format!("{}{}{}{}", hex(color.alpha()), hex(color.red()), hex(color.green()), hex(color.blue()))
    }

    /// A color's hue (0..360), saturation and value (0..1), as colorpicker-compose computes them.
    pub fn to_hsv(color: Color) -> [f32; 3] {
        let (r, g, b) = (color.red(), color.green(), color.blue());
        let cmax = r.max(g).max(b);
        let cmin = r.min(g).min(b);
        let diff = cmax - cmin;
        let h = if diff == 0.0 {
            0.0
        } else if cmax == r {
            (60.0 * ((g - b) / diff) + 360.0) % 360.0
        } else if cmax == g {
            (60.0 * ((b - r) / diff) + 120.0) % 360.0
        } else {
            (60.0 * ((r - g) / diff) + 240.0) % 360.0
        };
        [h, if cmax == 0.0 { 0.0 } else { diff / cmax }, cmax]
    }
}

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        AlphaSlider, AlphaTile, BrightnessSlider, ColorChangeSource, ColorEnvelope, ColorPickerController,
        HsvColorPicker, HueSlider, ImageColorPicker, PaletteContentScale, SaturationSlider, SliderOrientation,
        remember_color_picker_controller,
    };
}
