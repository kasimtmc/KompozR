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
        content = move || {
            // One text, several styles: the spans of an AnnotatedString.
            let author = author.clone();
            Text(build_annotated_string(move |b| {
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
    let name = remember(|| mutable_state_of(String::new()));
    Column(
        content = move || {
            // The field shows `name`; what the user types comes back through on_value_change. (Kotlin's
            // OutlinedTextField(value, onValueChange) is StringOutlinedTextField: OutlinedTextField takes a
            // TextFieldState.)
            let set = name.clone();
            StringOutlinedTextField(
                name.get(),
                move |typed: String| set.set(typed.chars().take(20).collect()),
                label = Some(Rc::new(kompozable_lambda!(|| Text("Name")))),
                single_line = true,
            );
            Text(format!("{} / 20", name.get().chars().count()));
            if !name.get().trim().is_empty() {
                Text(format!("Hello, {}", name.get()));
            }
        },
    );
}
```

Input goes through each platform's own input method: Wayland's text-input, X11's XIM, Windows' TSF and IMM, macOS's NSTextInputClient, Android's InputConnection, the web's composition events; Android's software keyboard and its IME actions, `KeyboardOptions` and `KeyboardActions`, `BasicSecureTextField` for passwords, input transformations and output transformations.
