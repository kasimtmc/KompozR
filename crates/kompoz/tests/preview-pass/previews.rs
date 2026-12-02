// `#[preview]` and Kotlin's `@Preview` expanded, compiled, linked and read back: each preview an entry of the
// program's previews' section with the parameters its attribute gave (Kotlin's constants worked out).

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::ui::configuration::Configuration;

#[preview(name = "Rust", width_dp = 100, height_dp = 50, show_background = true, ui_mode = Configuration::UI_MODE_NIGHT_YES)]
#[kompozable]
fn RustPreview() {
    Text("Rust");
}

#[kompozable]
#[preview_screen_sizes]
fn Sizes() {}

kompoz! {
    @Preview(
        name = "Kotlin",
        uiMode = Configuration.UI_MODE_NIGHT_YES or Configuration.UI_MODE_TYPE_NORMAL,
        device = Devices.PIXEL_5,
        fontScale = 1.5f,
        backgroundColor = 0xFF112233,
        showBackground = true,
        locale = "tr",
    )
    @PreviewLightDark
    @Kompozable
    fun KotlinPreview(label: String = "Kotlin") {
        Text(label)
    }

    @Preview(widthDp = 200)
    @Kompozable
    fun Plain() {}
}

fn main() {
    let all = kompoz::preview::previews();
    let names: Vec<(&str, &str, u32)> = all.iter().map(|p| (p.function, p.name, p.index)).collect();
    assert_eq!(
        names,
        [
            ("RustPreview", "Rust", 0),
            ("Sizes", "Phone", 0),
            ("Sizes", "Phone - Landscape", 1),
            ("Sizes", "Unfolded Foldable", 2),
            ("Sizes", "Tablet", 3),
            ("Sizes", "Desktop", 4),
            ("KotlinPreview", "Kotlin", 0),
            ("KotlinPreview", "Light", 1),
            ("KotlinPreview", "Dark", 2),
            ("Plain", "", 0),
        ],
        "{names:?}"
    );
    let rust = all[0];
    assert_eq!((rust.width_dp, rust.height_dp, rust.show_background, rust.ui_mode), (100, 50, true, 0x20));
    let kotlin = all[6];
    assert_eq!((kotlin.ui_mode, kotlin.device, kotlin.font_scale), (0x21, "id:pixel_5", 1.5));
    assert_eq!((kotlin.background_color, kotlin.show_background, kotlin.locale), (0xFF112233, true, "tr"));
    assert!(all[9].width_dp == 200 && all[9].qualified_name().ends_with("::Plain"));
    assert!(all[1].show_system_ui && all[1].device == kompoz::preview::Devices::PHONE);
}
