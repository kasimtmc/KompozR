use kompoz::prelude::*;

// The app's own theme setting (the system's, light, dark) as its night mode: `is_system_in_dark_theme()` answers
// it, and what the platform draws for the app — its context menus and text toolbar, the window's frame, the system
// bars' icons, its menus — is light or dark with the app, whatever the system's theme is.
#[kompozable]
pub fn ThemeSetting() {
    let mut choice = remember(mutable_state_of(NightMode::FollowSystem));
    LaunchedEffect(choice, {
        set_default_night_mode(choice);
    });
    let dark = is_system_in_dark_theme();
    MaterialTheme(
        color_scheme = if dark { dark_color_scheme() } else { light_color_scheme() },
        content = {
            Column(
                content = {
                    Text(if dark { "The app is dark" } else { "The app is light" });
                    Row(content = {
                        TextButton(on_click = { choice = NightMode::FollowSystem }, content = { Text("System") });
                        TextButton(on_click = { choice = NightMode::No }, content = { Text("Light") });
                        TextButton(on_click = { choice = NightMode::Yes }, content = { Text("Dark") });
                    });
                },
            );
        },
    );
}
