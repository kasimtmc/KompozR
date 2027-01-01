# 7. Material 3

`kompoz-material3` is Compose's Material 3 (material3 1.6, with its Expressive components) and `kompoz-material3-adaptive` its adaptive layouts (adaptive 1.4): the same components, sizes, colors, motion and behaviour. Material 3 comes with the `material3` feature of `kompoz`, the adaptive layouts and their navigation suite with `material3-adaptive`. The [components list](../../components.md) has every one of them.

## A screen

`Scaffold` places a screen's bars, its floating action button and its snackbars, and gives its content the space they leave as padding.

<!-- example: kr/material3/scaffold.kr -->
```kotlin
package guide.material

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material.icons.core.Add
import dev.kompozr.material.icons.core.Icons
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

@Kompozable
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

`TopAppBar` is experimental in Compose, which asks for `@OptIn(ExperimentalMaterial3Api::class)`; KompozR has no opt-in annotations, so it is used as it is (a ported `@OptIn` is accepted and ignored: [The Kotlin syntax](14-kotlin-syntax.md)).

<!-- example: rs/material3/scaffold.rs -->
```rust
use kompoz::Icons;
use kompoz::prelude::*;

#[kompozable]
pub fn NotesScreen() {
    let snackbars = remember(SnackbarHostState::new);
    let scope = remember_coroutine_scope();
    let mut notes = remember(mutable_state_of(Vec::<String>::new()));
    Scaffold(
        top_bar = { TopAppBar(title = { Text("Notes") }) },
        snackbar_host = { SnackbarHost(snackbars.clone()) },
        floating_action_button = {
            FloatingActionButton(
                on_click = {
                    let mut list = notes;
                    list.push(format!("Note {}", list.len() + 1));
                    notes = list;
                    scope.launch({
                        snackbars.show_snackbar("Note added".to_string()).await;
                    });
                },
                // (Kotlin's Icon(ImageVector) overload: VectorIcon)
                content = { VectorIcon(Icons::Filled::Add(), Some("Add a note".to_string())) },
            );
        },
        content = |padding: PaddingValues| {
            // The content gets the space the bars leave as padding.
            Column(
                modifier = Modifier.padding_values(padding).padding(16.dp()),
                content = {
                    if notes.is_empty() {
                        Text("No notes yet");
                    }
                    for note in notes {
                        Text(note);
                    }
                },
            );
        },
    );
}
```

## A theme

`MaterialTheme` gives its content a color scheme, a typography and shapes; components read their colors from it. Here the app's own colors follow the system's light or dark theme (each platform's own setting: the XDG portal, Windows' and macOS's appearance, Android's night mode, the browser's `prefers-color-scheme`); an app with a theme setting of its own gives its choice with `setDefaultNightMode`, and `isSystemInDarkTheme()` answers it (part 10).

<!-- example: kr/material3/theme.kr -->
```kotlin
package guide.material

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.sp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.text.FontFamily
import dev.kompozr.ui.isSystemInDarkTheme

private val Light = lightColorScheme(primary = Color(0xFF00629D), secondary = Color(0xFF50606F))
private val Dark = darkColorScheme(primary = Color(0xFF9BCBFF), secondary = Color(0xFFB8C8DA))

// The app's theme: its colors (light or dark as the system is), its type.
@Kompozable
fun AppTheme(content: @Kompozable () -> Unit) {
    val base = Typography()
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) Dark else Light,
        typography = base.copy(titleLarge = base.titleLarge.copy(fontFamily = FontFamily.Serif, fontSize = 24.sp)),
        content = content,
    )
}

@Kompozable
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
```

`dynamicLightColorScheme`/`dynamicDarkColorScheme` take the system's accent color where the platform has one (Android 12's wallpaper colors, the desktop's accent); `wallpaperLightColorScheme`/`wallpaperDarkColorScheme` are made the same way of the wallpaper's own colors where the platform reads them (Android, Linux, Windows) and the app has the `kompoz-wallpaper-color-scheme` library (the `wallpaper-color-scheme` feature). Where the wallpaper's colors aren't there (no library, no wallpaper read, its picture missing or unreadable), the wallpaper schemes are the accent's (`dynamicLightColorScheme`/`dynamicDarkColorScheme`), and `isWallpaperColorAvailable()` is false; where the platform gives no accent either, each is Material's baseline scheme. `expressiveLightColorScheme` and `MaterialExpressiveTheme` give the Expressive look. Material's icons are all there: `Icons.Filled.Add` (Rust: `Icons::Filled::Add()`), the core set with the `icons` feature, every icon of a theme, the extended set's included, with `icons-filled`, `icons-outlined`, `icons-rounded`, `icons-sharp` or `icons-twotone`.

## KompozR's own motion components

`kompoz-motion` (the `motion` feature) adds animated components that are KompozR's own, not Compose's. Kotlin imports them from their own package, `dev.kompozr.motion`; in Rust they are in the prelude. They are drawn in the theme's colors. Where the system's animations are off (Android's animator duration scale of 0), each one stands still in its resting pose.

- Progress indicators: `StripedLinearProgressIndicator`, `SegmentedLinearProgressIndicator`, `PulsingLinearProgressIndicator`, `GradientCircularProgressIndicator` and `DotsProgressIndicator`. Each is determinate with `progress = { … }` and indeterminate without it (Rust: `Indeterminate…`). Their defaults are in `MotionIndicatorDefaults`.
- Slider thumbs for the `thumb` slot: `SunThumb` (a disc with rays: their count, length and width; `SunRayMotion` turns them, pulses them, or both), `HaloThumb` and `MorphThumb` (a Material shape that morphs while it is held). Each grows while it is pressed or dragged.
- Marks on a track without steps: `SliderDefaults.MarkedTrack(state, SliderMarks.evenly(3))`, or marks at fractions (`SliderMarks.at(…)`) or at values (`SliderMarks.values(…)`). The value still moves freely. Compose's own `SliderDefaults.Track` is unchanged.

<!-- example: kr/material3/motion.kr -->
```kotlin
package guide.material

import dev.kompozr.motion.*
import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

// An upload: KompozR's own striped bar while it is under way, a sun for the slider's thumb, and marks at its
// quarters without holding the value to them.
@Kompozable
fun UploadScreen(sent: Float) {
    val volume = rememberSliderState(value = 40f, trackRange = 0f..100f)
    val source = remember { MutableInteractionSource() }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text("Uploading")
        StripedLinearProgressIndicator(progress = { sent }, modifier = Modifier.fillMaxWidth())
        DotsProgressIndicator()
        Slider(
            state = volume,
            onValueChange = { volume.value = it },
            interactionSource = source,
            thumb = { SunThumb(source, rayCount = 10, rayMotion = SunRayMotion.Rotate) },
            track = { SliderDefaults.MarkedTrack(it, SliderMarks.evenly(3)) },
        )
    }
}
```

In Rust, the indeterminate dots are `IndeterminateDotsProgressIndicator()`, and the slider's slots take `Some(Rc::new(…))`.

<!-- example: rs/material3/motion.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

// An upload: KompozR's own striped bar while it is under way, a sun for the slider's thumb, and marks at its
// quarters without holding the value to them.
#[kompozable]
pub fn UploadScreen(sent: f32) {
    let volume = remember_slider_state(40.0, 0, 0.0..=100.0);
    let source = remember(MutableInteractionSource::new);
    Column(
        vertical_arrangement = Arrangement::spaced_by(12.dp()),
        content = {
            Text("Uploading");
            StripedLinearProgressIndicator(move || sent, modifier = Modifier.fill_max_width());
            IndeterminateDotsProgressIndicator();
            let thumb_source = source.clone();
            StateSlider(
                volume.clone(),
                {
                    let volume = volume.clone();
                    move |v| volume.set_value(v)
                },
                interaction_source = Some(source.clone()),
                thumb = Some(Rc::new(move |_| {
                    SunThumb(thumb_source.clone(), ray_count = 10, ray_motion = SunRayMotion::Rotate)
                })),
                track = Some(Rc::new(|s| SliderDefaults.MarkedTrack(s, SliderMarks.evenly(3)))),
            );
        },
    );
}
```
