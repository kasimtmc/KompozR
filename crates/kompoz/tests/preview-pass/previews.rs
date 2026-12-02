// `#[preview]` and Kotlin's `@Preview` expanded, compiled, linked and read back: each preview an entry of the
// program's previews' section with the parameters its attribute gave (Kotlin's constants worked out); a provider's
// values (`@PreviewParameter`, `#[preview_parameter]`) a preview each, composed with its value.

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

    data class User(val name: String)

    class UserProvider : PreviewParameterProvider<User> {
        override val values = listOf(User("Ada"), User("Linus"), User("Grace"))
        override fun getDisplayName(index: Int): String? = if (index == 0) "First" else null
    }

    object Names : PreviewParameterProvider<String> {
        override val values: List<String> = listOf("a", "b")
    }

    @Preview(name = "Users")
    @Kompozable
    fun UserPreview(@PreviewParameter(UserProvider::class, limit = 2) user: User, label: String = "user") {
        Text(label + " " + user.name)
    }

    @Preview
    @Kompozable
    fun NamePreview(@PreviewParameter(provider = Names::class) name: String) {
        Text(name)
    }

    @Preview
    @Kompozable
    fun LoremPreview(@PreviewParameter(LoremIpsum::class) text: String) {
        Text(text)
    }
}

/// Rust's: a provider of its own, `Default`.
#[derive(Default)]
struct SizeProvider;

impl PreviewParameterProvider<i32> for SizeProvider {
    fn values(&self) -> Vec<i32> {
        vec![1, 2, 3]
    }
}

#[preview]
#[kompozable]
fn SizePreview(#[preview_parameter(SizeProvider, limit = 2)] size: i32) {
    Text(format!("{size}"));
}

fn main() {
    let all = kompoz::preview::previews();
    let names: Vec<(&str, &str, u32)> = all.iter().map(|p| (p.function, p.name, p.index)).take(10).collect();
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
    // A provider's values (`@PreviewParameter`, `#[preview_parameter]`): a preview each, named as Android Studio
    // names them.
    let values: Vec<String> = all[10..].iter().map(|p| p.display_name()).collect();
    assert_eq!(
        values,
        [
            "UserPreview - Users (First)",
            "UserPreview - Users (user 1)",
            "NamePreview (name 0)",
            "NamePreview (name 1)",
            "LoremPreview (text 0)",
            "SizePreview (size 0)",
            "SizePreview (size 1)",
        ],
        "{values:?}"
    );
    // Each composes its function with its value (the Kotlin's other parameter its default).
    let shown = |p: kompoz::preview::Preview| {
        let rule = kompoz::test::KompozTestRule::new(kompozable_lambda!(move || p.compose()));
        rule.wait_for_idle();
        rule
    };
    shown(all[11]).on_node_with_text("user Linus").assert_exists();
    shown(all[13]).on_node_with_text("b").assert_exists();
    named_args!(shown(all[14]).on_node_with_text("Lorem ipsum", substring = true)).assert_exists();
    shown(all[16]).on_node_with_text("2").assert_exists();
    let rust = all[0];
    assert_eq!((rust.width_dp, rust.height_dp, rust.show_background, rust.ui_mode), (100, 50, true, 0x20));
    let kotlin = all[6];
    assert_eq!((kotlin.ui_mode, kotlin.device, kotlin.font_scale), (0x21, "id:pixel_5", 1.5));
    assert_eq!((kotlin.background_color, kotlin.show_background, kotlin.locale), (0xFF112233, true, "tr"));
    assert!(all[9].width_dp == 200 && all[9].qualified_name().ends_with("::Plain"));
    assert!(all[1].show_system_ui && all[1].device == kompoz::preview::Devices::PHONE);
}
