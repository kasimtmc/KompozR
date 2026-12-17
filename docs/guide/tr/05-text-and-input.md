# 5. Metin ve giriş

Metin KompozR'ın kendisinindir ve saf Rust'tır: yazı tipleri `skrifa` ile okunur, HarfRust ile şekillendirilir, sistemin yazı tipleri ve yedekleri fontique ile bulunur, emoji de dahil; ↕ gibi simgeler sistemin kendi yedek yazı tiplerinden, sistemin verdiği sırayla gelir. Paragraflar Unicode'un çift yön algoritmasının tamamına ve satır kırma kurallarına uyar.

## Biçemli metin

`AnnotatedString`, bir metnin parçalarına kendi biçemlerini verir; `maxLines` ve `overflow` sığmayan metni keser.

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

Bağlantılar (`withLink`, `LinkAnnotation`), satır içi içerik, metni kendiniz çizmek için `TextMeasurer`, kendiliğinden boyutlanan metin ve `SelectionContainer` da vardır.

## Akıcı değişen metin

Sürekli değişen bir metin bir satırdan ikiye geçip geri dönebilir; o zaman altındaki her şey sıçrar. `SmoothText { … }` (KompozR'ın kendisinin; Compose'da yoktur) içindeki her metnin yeni yüksekliğine kayarak geçmesini sağlar, altındakiler de onunla birlikte yumuşakça kayar: bütün uygulama için uygulamanın içeriğinin, yalnızca bir ekran ya da tek bir metin için onların çevresine konur. `SmoothText(TextTransitionDefaults.crossfade())` ayrıca eski sözcükleri yenileri gelirken soldurur; ara sıra değişen bir metne (bir durum yazısına) uyar, her karede değişen bir metne (kaydırmayı izleyen bir sayıya) uymaz, solma onu hep yarı görünür bırakırdı.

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

- Her tasarım sisteminin `Text`'i (ve `BasicText`) için çalışır, çünkü hepsi geçişi `LocalTextTransition`'dan okur. `TextTransitionDefaults.standard()` (varsayılan) yüksekliği kaydırır; `crossfade()` soldurur da; `none()` arayüzün bir bölümünde kapatır. `TextTransition(sizeAnimationSpec = …, fadeAnimationSpec = …)` kendi ayarlarınızı verir. Varsayılanlar Material 3'ün standart hareket düzenidir: yükseklik için uzamsal bir yay (sönüm 0,9, sertlik 700), solma için etki yayı (sertlik 1600).
- Yalnızca metnin kendi değişimi kayar: metnin sığdığı yer değişince (pencere boyutlandırılınca ya da döndürülünce) hemen izler; böylece pencerenin kenarını sürüklemek doğrudan kalır. İlk yerleşimi canlandırılmaz, yalnızca kayarken kırpılır, animasyonlar kapalıyken de (sistemin azaltılmış hareket ayarı, animasyon süre ölçeği 0) metin hemen değişir.
- Yükseklik, her yerleşime konabilen `Modifier.animateContentHeight()`'tan gelir (bu da KompozR'ın kendisinin): `animateContentSize`'ın yapacağı gibi, ama yalnızca yüksekliği canlandırır.
- Animasyonlar ötekiler gibi kare saatinde çalışır; bu yüzden bir sınama onları adım adım ilerletir (12. bölüm).

## Metin alanları

Metin alanı bir değeri gösterir ve kullanıcının yazdığını geri verir. Kotlin'in `OutlinedTextField(value, onValueChange)`'i Rust'ta `StringOutlinedTextField`'dır; `OutlinedTextField` ve `TextField`, Compose'un yeni alanları gibi bir `TextFieldState` (`rememberTextFieldState()`) alır.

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

Giriş her platformun kendi giriş yönteminden geçer: Wayland'in text-input'u, X11'in XIM'i, Windows'un TSF ve IMM'si, macOS'un NSTextInputClient'ı, Android'in InputConnection'ı, webin bileşim (composition) olayları; Android'in yazılım klavyesi ve IME eylemleri, `KeyboardOptions` ve `KeyboardActions`, parolalar için `BasicSecureTextField`, giriş ve çıkış dönüşümleri.
