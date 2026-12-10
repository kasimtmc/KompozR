use kompoz::prelude::*;

fn light() -> ColorScheme {
    named_args!(light_color_scheme(primary = Color(0xFF00629D_i64), secondary = Color(0xFF50606F_i64)))
}

fn dark() -> ColorScheme {
    named_args!(dark_color_scheme(primary = Color(0xFF9BCBFF_i64), secondary = Color(0xFFB8C8DA_i64)))
}

// The app's theme: its colors (light or dark as the system is), its type.
#[kompozable]
pub fn AppTheme(content: impl Fn() + 'static) {
    let base = Typography::default();
    let title = TextStyle { font_family: Some(FontFamily::Serif), font_size: 24.sp(), ..base.title_large.clone() };
    MaterialTheme(
        color_scheme = if is_system_in_dark_theme() { dark() } else { light() },
        typography = Typography { title_large: title, ..base },
        content = content,
    );
}

#[kompozable]
pub fn ThemedButton() {
    AppTheme(
        content = {
            // Components take their colors from the theme; read it with MaterialTheme::color_scheme().
            Column(
                content = {
                    Text(
                        "Welcome",
                        style = MaterialTheme::typography().title_large,
                        color = MaterialTheme::color_scheme().primary,
                    );
                    Button(on_click = {}, content = { Text("Continue") });
                },
            );
        },
    );
}
