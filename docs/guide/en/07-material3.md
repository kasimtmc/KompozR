# 7. Material 3

`kompoz-material3` is Compose's Material 3 (material3 1.6, with its Expressive components) and its adaptive layouts (adaptive 1.4): the same components, sizes, colors, motion and behaviour. The [components list](../../components.md) has every one of them.

## A screen

`Scaffold` places a screen's bars, its floating action button and its snackbars, and gives its content the space they leave as padding.

<!-- example: kt/material3/scaffold.kt -->
```kotlin
package guide.material

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NotesScreen() {
    val snackbars = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    var notes by remember { mutableStateOf(listOf<String>()) }
    Scaffold(
        topBar = { TopAppBar(title = { Text("Notes") }) },
        snackbarHost = { SnackbarHost(snackbars) },
        floatingActionButton = {
            FloatingActionButton(onClick = {
                notes = notes + "Note ${notes.size + 1}"
                scope.launch { snackbars.showSnackbar("Note added") }
            }) {
                Icon(Icons.Filled.Add, contentDescription = "Add a note")
            }
        },
    ) { padding ->
        // The content gets the space the bars leave as padding.
        Column(modifier = Modifier.padding(padding).padding(16.dp)) {
            if (notes.isEmpty()) Text("No notes yet")
            notes.forEach { Text(it) }
        }
    }
}
```

In Rust, `Icon` takes a painter; Kotlin's `Icon(imageVector, …)` overload is `VectorIcon`. A coroutine launched from a click takes clones of what it uses (`async move`), since `launch` isn't a composable call.

<!-- example: rs/material3/scaffold.rs -->
```rust
use kompoz::Icons;
use kompoz::prelude::*;

#[kompozable]
pub fn NotesScreen() {
    let snackbars = remember(SnackbarHostState::new);
    let scope = remember_coroutine_scope();
    let notes = remember(|| mutable_state_of(Vec::<String>::new()));
    Scaffold(
        top_bar = || TopAppBar(title = || Text("Notes")),
        snackbar_host = || SnackbarHost(snackbars.clone()),
        floating_action_button = || {
            FloatingActionButton(
                on_click = || {
                    let mut list = notes.get();
                    list.push(format!("Note {}", list.len() + 1));
                    notes.set(list);
                    let snackbars = snackbars.clone();
                    scope.launch(async move {
                        snackbars.show_snackbar("Note added".to_string()).await;
                    });
                },
                // (Kotlin's Icon(ImageVector) overload: VectorIcon)
                content = || VectorIcon(Icons::Filled::Add(), Some("Add a note".to_string())),
            );
        },
        content = |padding: PaddingValues| {
            // The content gets the space the bars leave as padding.
            Column(
                modifier = Modifier.padding_values(padding).padding(16.dp()),
                content = || {
                    if notes.get().is_empty() {
                        Text("No notes yet");
                    }
                    for note in notes.get() {
                        Text(note);
                    }
                },
            );
        },
    );
}
```

## A theme

`MaterialTheme` gives its content a color scheme, a typography and shapes; components read their colors from it. Here the app's own colors follow the system's light or dark theme (each platform's own setting: the XDG portal, Windows' and macOS's appearance, Android's night mode, the browser's `prefers-color-scheme`).

<!-- example: kt/material3/theme.kt -->
```kotlin
package guide.material

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.sp

private val Light = lightColorScheme(primary = Color(0xFF00629D), secondary = Color(0xFF50606F))
private val Dark = darkColorScheme(primary = Color(0xFF9BCBFF), secondary = Color(0xFFB8C8DA))

// The app's theme: its colors (light or dark as the system is), its type.
@Composable
fun AppTheme(content: @Composable () -> Unit) {
    val base = Typography()
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) Dark else Light,
        typography = base.copy(titleLarge = base.titleLarge.copy(fontFamily = FontFamily.Serif, fontSize = 24.sp)),
        content = content,
    )
}

@Composable
fun ThemedButton() {
    AppTheme {
        // Components take their colors from the theme; read it with MaterialTheme.colorScheme.
        Column {
            Text("Welcome", style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.primary)
            Button(onClick = {}) { Text("Continue") }
        }
    }
}
```

<!-- example: rs/material3/theme.rs -->
```rust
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
    AppTheme(|| {
        // Components take their colors from the theme; read it with MaterialTheme::color_scheme().
        Column(
            content = || {
                Text(
                    "Welcome",
                    style = MaterialTheme::typography().title_large,
                    color = MaterialTheme::color_scheme().primary,
                );
                Button(on_click = || {}, content = || Text("Continue"));
            },
        );
    });
}
```

`dynamicLightColorScheme`/`dynamicDarkColorScheme` take the system's accent color where the platform has one (Android 12's wallpaper colors, the desktop's accent), and `expressiveLightColorScheme` and `MaterialExpressiveTheme` give the Expressive look. Material's icons are all there: `Icons.Filled.Add` (Rust: `Icons::Filled::Add()`), the extended set included.
