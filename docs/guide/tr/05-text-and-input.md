# 5. Metin ve giriş

Metin KompozR'ın kendisinindir ve saf Rust'tır: yazı tipleri `skrifa` ile okunur, HarfRust ile şekillendirilir, sistemin yazı tipleri ve yedekleri fontique ile bulunur, emoji de dahil. Paragraflar Unicode'un çift yön algoritmasının tamamına ve satır kırma kurallarına uyar.

## Biçemli metin

`AnnotatedString`, bir metnin parçalarına kendi biçemlerini verir; `maxLines` ve `overflow` sığmayan metni keser.

<!-- example: kt/text_input/styled.kt -->
```kotlin
package guide.text

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp

@Composable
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

Bağlantılar (`withLink`, `LinkAnnotation`), satır içi içerik, metni kendiniz çizmek için `TextMeasurer`, kendiliğinden boyutlanan metin ve `SelectionContainer` da vardır.

## Metin alanları

Metin alanı bir değeri gösterir ve kullanıcının yazdığını geri verir. Kotlin'in `OutlinedTextField(value, onValueChange)`'i Rust'ta `StringOutlinedTextField`'dır; `OutlinedTextField` ve `TextField`, Compose'un yeni alanları gibi bir `TextFieldState` (`rememberTextFieldState()`) alır.

<!-- example: kt/text_input/field.kt -->
```kotlin
package guide.text

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*

@Composable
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

Giriş her platformun kendi giriş yönteminden geçer: Wayland'in text-input'u, X11'in XIM'i, Windows'un TSF ve IMM'si, macOS'un NSTextInputClient'ı, Android'in InputConnection'ı, webin bileşim (composition) olayları; Android'in yazılım klavyesi ve IME eylemleri, `KeyboardOptions` ve `KeyboardActions`, parolalar için `BasicSecureTextField`, giriş ve çıkış dönüşümleri.
