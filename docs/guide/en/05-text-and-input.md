# 5. Text and input

Text is KompozR's own and pure Rust: fonts are read with `skrifa`, shaped with HarfRust, the system's fonts and fallbacks found with fontique, emoji included; symbols such as ↕ come from the system's own fallback fonts, in the order the system gives them. Paragraphs follow the full Unicode bidirectional algorithm and line breaking.

## Styled text

An `AnnotatedString` gives parts of one text their own styles; `maxLines` and `overflow` cut a text that doesn't fit.

<!-- example: kt/text_input/styled.kt -->
```kotlin
package guide.text

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.text.FontWeight
import plyg.kompozr.text.SpanStyle
import plyg.kompozr.text.TextOverflow
import plyg.kompozr.text.buildAnnotatedString
import plyg.kompozr.text.withStyle
import plyg.kompozr.ui.Modifier

@Kompozable
fun Headline(author: String, title: String) {
    Column(modifier = Modifier.width(200.dp)) {
        // One text, several styles: the spans of an AnnotatedString.
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(author) }
                append(" wrote")
            },
        )
        // Cut to one line, an ellipsis at the end.
        Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleLarge)
    }
}
```

<!-- example: rs/text_input/styled.rs -->
```rust
use kompoz::prelude::*;

#[kompozable]
pub fn Headline(author: String, title: String) {
    Column(
        modifier = Modifier.width(200.dp()),
        content = {
            // One text, several styles: the spans of an AnnotatedString.
            Text(build_annotated_string(|b| {
                let bold = SpanStyle { font_weight: Some(FontWeight::Bold), ..SpanStyle::Default };
                b.with_style(bold, |b| b.append(&author));
                b.append(" wrote");
            }));
            // Cut to one line, an ellipsis at the end.
            Text(
                title.clone(),
                max_lines = 1,
                overflow = TextOverflow::Ellipsis,
                style = MaterialTheme::typography().title_large,
            );
        },
    );
}
```

Links (`withLink`, `LinkAnnotation`), inline content, `TextMeasurer` for drawing text yourself, auto-sized text and `SelectionContainer` are there too.

## Text that changes smoothly

A text that keeps changing can wrap to another line and back, and then everything below it jumps. `SmoothText { … }` (KompozR's own; Compose has none) makes every text inside it glide to its new height instead, and what is below it moves with it: around the app's content for the whole app, around a screen or a single text for just those. `SmoothText(TextTransitionDefaults.crossfade())` also fades the old words out as the new ones come in; it suits a text that changes now and then (a status), not one that changes every frame (a count following a scroll), which a fade would keep half shown.

<!-- example: kt/text_input/smooth.kt -->
```kotlin
package guide.text

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier

@Kompozable
fun SyncStatus(sent: Int, total: Int, slow: Boolean) {
    // Every text in SmoothText glides to its new height when it wraps to more lines or back; what is below it
    // moves with it instead of jumping.
    SmoothText {
        Column(modifier = Modifier.width(200.dp)) {
            Text("Sent $sent of $total${if (slow) " · the connection is slow, this may take a while" else ""}")
            // This one crossfades its words too: for a text that changes now and then.
            SmoothText(TextTransitionDefaults.crossfade()) {
                Text(if (sent == total) "Done" else "Syncing")
            }
        }
    }
}
```

<!-- example: rs/text_input/smooth.rs -->
```rust
use kompoz::prelude::*;

#[kompozable]
pub fn SyncStatus(sent: i32, total: i32, slow: bool) {
    // Every text in SmoothText glides to its new height when it wraps to more lines or back; what is below it
    // moves with it instead of jumping.
    SmoothText(
        content = {
            Column(
                modifier = Modifier.width(200.dp()),
                content = {
                    let note = if slow { " · the connection is slow, this may take a while" } else { "" };
                    Text(format!("Sent {sent} of {total}{note}"));
                    // This one crossfades its words too: for a text that changes now and then.
                    SmoothText(
                        transition = TextTransitionDefaults::crossfade(),
                        content = {
                            Text(if sent == total { "Done" } else { "Syncing" });
                        },
                    );
                },
            );
        },
    );
}
```

- It works for every design system's `Text` (and `BasicText`), since they read the transition from `LocalTextTransition`. `TextTransitionDefaults.standard()` (the default) glides the height; `crossfade()` fades too; `none()` turns it off in a part of the UI. `TextTransition(sizeAnimationSpec = …, fadeAnimationSpec = …)` sets your own specs. The defaults are Material 3's standard motion: a spatial spring for the height (damping 0.9, stiffness 700), an effects spring for the fade (stiffness 1600).
- Only a change of the text glides: when the room the text has changes (the window resized or turned), it follows at once, so dragging a window's edge stays direct. Its first layout isn't animated, it is clipped only while it glides, and with animations off (the system's reduced motion, the animator duration scale at 0) a text changes at once.
- The height comes from `Modifier.animateContentHeight()` (also KompozR's own), which you can put on any layout: only its height animates, as `animateContentSize` would.
- The animations run on the frame clock, as all others do, so a test steps them (part 12).

## Text fields

A text field shows a value and gives back what the user types. Kotlin's `OutlinedTextField(value, onValueChange)` is `StringOutlinedTextField` in Rust; `OutlinedTextField` and `TextField` take a `TextFieldState` (`rememberTextFieldState()`), as Compose's newer fields do.

<!-- example: kt/text_input/field.kt -->
```kotlin
package guide.text

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*

@Kompozable
fun NameField() {
    var name by remember { mutableStateOf("") }
    Column {
        // The field shows `name`; what the user types comes back through onValueChange.
        OutlinedTextField(
            value = name,
            onValueChange = { name = it.take(20) },
            label = { Text("Name") },
            singleLine = true,
        )
        Text("${name.length} / 20")
        if (name.isNotBlank()) Text("Hello, $name")
    }
}
```

<!-- example: rs/text_input/field.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

#[kompozable]
pub fn NameField() {
    let mut name = remember(mutable_state_of(String::new()));
    Column(
        content = {
            // The field shows `name`; what the user types comes back through on_value_change, as `it`. (Kotlin's
            // OutlinedTextField(value, onValueChange) is StringOutlinedTextField: OutlinedTextField takes a
            // TextFieldState.)
            StringOutlinedTextField(
                name,
                { name = it.chars().take(20).collect() },
                label = Some(Rc::new(kompozable_lambda!(|| Text("Name")))),
                single_line = true,
            );
            Text(format!("{} / 20", name.chars().count()));
            if !name.trim().is_empty() {
                Text(format!("Hello, {name}"));
            }
        },
    );
}
```

Input goes through each platform's own input method: Wayland's text-input, X11's XIM, Windows' TSF and IMM, macOS's NSTextInputClient, Android's InputConnection, the web's composition events; Android's software keyboard and its IME actions, `KeyboardOptions` and `KeyboardActions`, `BasicSecureTextField` for passwords, input transformations and output transformations.
