# 5. Metin ve giriş

Metin KompozR'ın kendisinindir ve saf Rust'tır: yazı tipleri `skrifa` ile okunur, HarfRust ile şekillendirilir, sistemin yazı tipleri ve yedekleri fontique ile bulunur, emoji de dahil; ↕ gibi simgeler sistemin kendi yedek yazı tiplerinden, sistemin verdiği sırayla gelir. Paragraflar Unicode'un çift yön algoritmasının tamamına ve satır kırma kurallarına uyar.

## Biçemli metin

`AnnotatedString`, bir metnin parçalarına kendi biçemlerini verir; `maxLines` ve `overflow` sığmayan metni keser.

<!-- example: kr/text_input/styled.kr -->
```kotlin
package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.text.FontWeight
import dev.kompozr.text.SpanStyle
import dev.kompozr.text.TextOverflow
import dev.kompozr.text.buildAnnotatedString
import dev.kompozr.text.withStyle
import dev.kompozr.ui.Modifier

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

Madde imli listeler bir AnnotatedString'in paragraflarıdır (`withBulletList`, `withBulletListItem`, bir `Bullet`'ın biçimi, boyutu ve fırçası) ve Android'in çizdiği gibi çizilir. `Hyphens.Auto`, sözcükleri metnin yerel ayarının Knuth–Liang örüntüleriyle, Android'in Minikin'i gibi hecelerinden böler (bkz. [Heceleme örüntüleri](#heceleme-örüntüleri)).

## Heceleme örüntüleri

`Hyphens.Auto` (`LineBreak.Paragraph` ya da `Heading` ile), satıra sığmayan bir sözcüğü metnin yerel ayarının Knuth–Liang örüntülerinin verdiği noktalardan, Android'in Minikin'i gibi ve Android'in dil tablosuyla böler: her dilin bir noktadan önce ve sonra bıraktığı en az harf (İngilizcede iki ve üç), takma adları (`en` İngiliz İngilizcesi, `de` 1996 yazımı, `no` Bokmål gibi, bir yazının dilleri o yazının ana dili gibi hecelenir); bir yerel ayar en ayrıntılı etiketinden aşağı doğru aranır. Örüntülerin nereden geldiği, ilk bulunan geçerlidir:

1. **Uygulamanın verdikleri**: `HyphenatorMap::system().add("tr", hyphenator)`; minikin `.hyb` dosyasından (`from_hyb`), TeX örüntülerinden (`from_tex`) ya da bir libhyphen sözlüğünden (`from_libhyphen`) okunan bir `PatternHyphenator`; `add_alias("la", "la-x-classic")` bir dili başka bir dil gibi heceletir.
2. **`hyphenation-patterns` kütüphanesi** (kompoz-hyphenation-patterns paketi), uygulamada varsa: programın içinde taşınan, her yerde aynı olan 71 dilin örüntüleri — Android'in dilleri Android'in kendi dosyalarından (AOSP'nin `external/hyphenation-patterns`'ı), TeX'in hyph-utf8'indeki diğer diller de lisansları izin veriyorsa: Türkçe, Rusça, İsveççe, Esperanto, İzlandaca, Kazakça, Sırp-Hırvatça (iki yazıda Sırpça ve Boşnakça), Yukarı Sorbca, Oksitanca, Romanşça, Eski ve politonik Yunanca, Pinyin ve dahası. Her dil, etiketiyle adlanan bir özelliktir (`en-us`, `de-1996`, `tr`, …): şemsiyenin `hyphenation-patterns` özelliği hepsini getirir; yalnızca bazılarını taşımak için paketi kendiniz `default-features = false` ve o dillerle ekleyin ve `main.rs`'te bir kez `kompoz::text::link_hyphenation_patterns!(kompoz_hyphenation_patterns);` ile bağlayın. Hepsi birlikte 1,6 MB'tır; dillerin çoğu birkaç kilobayttır (Türkçe 1,1 KB, Fransızca 8 KB, Amerikan İngilizcesi 58 KB, Almanca 118 KB).
3. **Platformunkiler**: Android'in kendi örüntüleri (`/system/usr/hyphen-data`); Linux'ta ve BSD'lerde kurulu dillerin heceleme sözlükleri (libhyphen'inkiler, `hyphen-*` paketleri); macOS ve iOS'ta CoreFoundation'ın hecelemesi. Windows'ta ve webde hiç yoktur: oralarda yalnızca ilk ikisi heceler.

Hiçbiri olmayan bir yerel ayarda sözcükler yalnızca tirelerinden ve yumuşak tirelerinden sonra bölünür.

```toml
[dependencies]
kompoz = { version = "0.6", features = ["material3"] }
# Yalnızca Türkçe ve Amerikan İngilizcesi (şemsiyenin `hyphenation-patterns` özelliği her dili getirirdi)
kompoz-hyphenation-patterns = { version = "0.6", default-features = false, features = ["tr", "en-us"] }
```

**Lisanslar.** Kütüphane yalnızca lisansı KompozR'ınkiyle uyumlu örüntüleri taşır: MIT, BSD, LaTeX Project Public License, Unicode veri lisansı, FSF'nin her şeye izin veren lisansı, Unlicense ve yazarlarının izin veren kendi koşulları. Macarca, Ermenice ve Letonca dışarıda bırakıldı (yalnızca GPL, LGPL ya da MPL), Rumence (lisans belirtilmemiş) ve hyph-utf8'in Fince örüntüleri de (yalnızca dağıtım izni; MIT lisanslı "okul" Fincesi, `fi-x-school`, vardır); Android'in Rusçası (LGPL) ve İsveççesi (MPL) yerine hyph-utf8'inkiler kullanıldı. Katalanca, Android'in hecelediği gibi kuralla hecelenir. Her dilin bildirimi paketin `THIRD-PARTY-NOTICES.txt` dosyasındadır: örüntüleri dağıtan bir uygulama bu dosyayı diğer bildirimleriyle birlikte dağıtır. `cargo xtask hyphen-patterns` veriyi örüntülerin kaynaklarından, AOSP'nin Android'inkini yaptığı gibi üretir (`--check` yeniden üretip karşılaştırır).

## Akıcı değişen metin

Sürekli değişen bir metin bir satırdan ikiye geçip geri dönebilir; o zaman altındaki her şey sıçrar. `SmoothText { … }` (KompozR'ın kendisinin; Compose'da yoktur) içindeki her metnin yeni yüksekliğine kayarak geçmesini sağlar, altındakiler de onunla birlikte yumuşakça kayar: bütün uygulama için uygulamanın içeriğinin, yalnızca bir ekran ya da tek bir metin için onların çevresine konur. `SmoothText(TextTransitionDefaults.crossfade())` ayrıca eski sözcükleri yenileri gelirken soldurur; ara sıra değişen bir metne (bir durum yazısına) uyar, her karede değişen bir metne (kaydırmayı izleyen bir sayıya) uymaz, solma onu hep yarı görünür bırakırdı.

<!-- example: kr/text_input/smooth.kr -->
```kotlin
package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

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

Metin alanı kullanıcının yazdığını bir `TextFieldState`'te (`rememberTextFieldState()`) tutar; metni `state.text` olarak okunur. Bir `InputTransformation` gelenleri süzer (`InputTransformation.maxLength(20)`, metni daha uzun yapacak bir düzenlemeyi reddeder), `lineLimits` kaç satırı olduğunu söyler. Değer tabanlı `OutlinedTextField(value, onValueChange)` (Rust'ta `StringOutlinedTextField`), Compose'un Material 3 1.6'sında olduğu gibi kullanımdan kaldırılmıştır: aşağıdaki gibi durum tabanlı alanları kullanın.

<!-- example: kr/text_input/field.kr -->
```kotlin
package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

@Kompozable
fun NameField() {
    val name = rememberTextFieldState()
    Column {
        // The field keeps what the user types in `name`; an edit that would make it longer than 20 is refused.
        OutlinedTextField(
            state = name,
            label = { Text("Name") },
            inputTransformation = InputTransformation.maxLength(20),
            lineLimits = TextFieldLineLimits.SingleLine,
        )
        Text("${name.text.length} / 20")
        if (name.text.isNotBlank()) Text("Hello, ${name.text}")
    }
}
```

<!-- example: rs/text_input/field.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

#[kompozable]
pub fn NameField() {
    let name = remember_text_field_state();
    Column(
        content = {
            // The field keeps what the user types in `name`; an edit that would make it longer than 20 is refused.
            OutlinedTextField(
                name.clone(),
                label = Some(Rc::new(|_: &dyn TextFieldLabelScope| Text("Name"))),
                input_transformation = Some(InputTransformation.max_length(20)),
                line_limits = TextFieldLineLimits::SingleLine,
            );
            let text = name.text();
            Text(format!("{} / 20", text.chars().count()));
            if !text.trim().is_empty() {
                Text(format!("Hello, {text}"));
            }
        },
    );
}
```

Giriş her platformun kendi giriş yönteminden geçer: Wayland'in text-input'u, X11'in XIM'i, Windows'un TSF ve IMM'si, macOS'un NSTextInputClient'ı, Android'in InputConnection'ı, webin bileşim (composition) olayları; Android'in yazılım klavyesi ve IME eylemleri, `KeyboardOptions` ve `KeyboardActions`, parolalar için `BasicSecureTextField`, giriş ve çıkış dönüşümleri.

Bir metin alanında ya da `SelectionContainer`'da sağ tıklama, onun metin bağlam menüsünü açar (kes, kopyala, yapıştır, tümünü seç). `KompozFoundationFlags::set_is_new_context_menu_enabled(true)` ile bu, Compose 1.12'nin yeni metin bağlam menüsüdür: uygulama kendi öğelerini `Modifier.appendTextContextMenuComponents { item(...) }` ile ekler, öğeleri `Modifier.filterTextContextMenuComponents` ile çıkarır, `LocalTextContextMenuDropdownProvider` ya da `LocalTextContextMenuToolbarProvider` vererek menüyü kendisi gösterebilir. Bir URL'ye, e-posta adresine ya da telefon numarasına çift tıklamak ya da uzun basmak onu bütünüyle seçer (akıllı seçim, `KompozFoundationFlags::is_smart_selection_enabled`). Android'de bir dokunarak seçim menünün her öğesini, uygulamanın kendi öğelerini de, yüzen araç çubuğunda gösterir; akıllı seçim açıkken metnin kendi öğelerinden sonra başka uygulamaların metin eylemleri (Çevir, bir sözlüğünki) gelir (10. bölüm).

## Yazılan metin nasıl gelir

Metin bir uygulamaya iki yoldan ulaşır; hangisi olduğu, yazanın ne olduğuna bağlıdır.

- **Tuş olayları**: basılıp bırakılan bir donanım tuşu. Odaklı öğenin `Modifier.onKeyEvent`'i (ve çocuklarından önce `onPreviewKeyEvent`'i) bir `KeyEvent` alır: `key`'i, `type`'ı (`KeyDown`, `KeyUp`), değiştirici tuşlar (`isCtrlPressed`, `isShiftPressed`…) ve `utf16CodePoint`, tuşun o anki klavye düzeni ve Shift ile yazdığı karakter. Adına karşın Unicode karakterinin tamamıdır; tuş bir şey yazmıyorsa 0'dır: oklar, Shift, F tuşları, ölü bir tuş (vurgusu sonraki tuşu bekler).
- **Metin girişi oturumu**: bir giriş yönteminin ürettiği (bileşik vurgular, Çince, Japonca ve Korece giriş, dikte, telefonun yazılım klavyesi, sistemin seçicisinden yapıştırılan bir emoji). Hiçbir zaman tuş olayı olarak gelmez: düzenleme komutları olarak, açık olan tek oturuma gelir: işlenen metin ve hâlâ bileşmekte olan metin (imlecin altında gösterilir, henüz kesin değildir), imlecin çevresinden silmeler, bir seçim. Bir metin alanı odaklıyken bir oturum açar; bu metni başka hiçbir şey almaz.

Yani metin için istediğiniz bir metin alanıdır. Alanı olmayan bir görünüm, bir oyun ya da terminal benzeri bir görünüm, neye ihtiyacı olduğuna göre seçer:

- Yalnızca tuşlar (bir oyunun WASD'si, kısayollar, bir terminalin Ctrl+C'si ve okları, donanım klavyesiyle düz yazı): odaklanabilir yapın, odağı isteyin, `onKeyEvent`'i okuyun. Tuş olayları yalnızca odaklı öğeye gider, bu yüzden `focusRequester` + `focusable()` + `requestFocus()` gerekir; pencerenin kendi `onPreviewKeyEvent`'i (masaüstünün `Window`'u ve `singleWindowApplication`) her tuşu odaklı öğeden önce görür, `onKeyEvent`'i ise odaklı yolun almadığı her tuşu.

<!-- example: kr/text_input/keys.kr -->
```kotlin
package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A game's or a terminal's keys, no text field: the focused element gets each key event, with the character the
// key types (0 for none: arrows, Shift, a dead key).
@Kompozable
fun KeyPad() {
    var typed by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    Box(
        modifier = Modifier
            .size(240.dp, 80.dp)
            .focusRequester(focus)
            .onKeyEvent { e ->
                when {
                    e.type != KeyEventType.KeyDown -> false
                    e.key == Key.Backspace -> {
                        typed = typed.dropLast(1)
                        true
                    }
                    e.utf16CodePoint > 0 && !e.isCtrlPressed -> {
                        typed += e.utf16CodePoint.toChar()
                        true
                    }
                    else -> false
                }
            }
            .focusable(),
    ) {
        Text("Typed: $typed")
    }
    // Key events go to the focused element: this one asks for the focus.
    LaunchedEffect(Unit) { focus.requestFocus() }
}
```

<!-- example: rs/text_input/keys.rs -->
```rust
use kompoz::prelude::*;

// A game's or a terminal's keys, no text field: the focused element gets each key event, with the character the
// key types (0 for none: arrows, Shift, a dead key).
#[kompozable]
pub fn KeyPad() {
    let typed = remember(mutable_state_of(String::new()));
    let focus = remember(FocusRequester::new());
    let on_key = {
        let typed = typed.clone();
        move |e: &KeyEvent| {
            if e.r#type != KeyEventType::KeyDown {
                return false;
            }
            if e.key == Key::Backspace {
                typed.update(|t| {
                    t.pop();
                });
                return true;
            }
            match char::from_u32(e.utf16_code_point as u32) {
                Some(c) if e.utf16_code_point > 0 && !e.is_ctrl_pressed() => {
                    typed.update(|t| t.push(c));
                    true
                }
                _ => false,
            }
        }
    };
    Box(
        modifier = Modifier.size_wh(240.dp(), 80.dp()).focus_requester(&focus).on_key_event(on_key).focusable(),
        content = { Text(format!("Typed: {}", typed.get())) },
    );
    // Key events go to the focused element: this one asks for the focus.
    LaunchedEffect((), {
        focus.request_focus();
    });
}
```

- Yazılan her metin (bir giriş yönteminin, bir telefonun yazılım klavyesinin): kendiniz bir metin girişi oturumu açın, `LocalTextInputService.current.startInput(…)` ile. Açıkken giriş yöntemi etkindir, yazılım klavyesi istenir (`ImeOptions`'ın klavye türü ve eylemi hangisi olduğunu söyler) ve her düzenleme geri çağırmanıza gelir; görünüm ayrılınca onu `dispose()` edin (bir `DisposableEffect`). Bir `EditProcessor` komutları bir alanın uyguladığı gibi uygular; Rust'ta onları kendiniz de eşleyebilirsiniz (`EditCommand::CommitText { text, .. }`, `SetComposingText`, `Backspace`…). `notifyFocusedRect`, aday penceresi için giriş yöntemine imlecinizin nerede olduğunu söyler. Bir anda yalnızca bir oturum açıktır: sonradan odaklanan bir metin alanı onu devralır ve sizinki biter.

<!-- example: kr/text_input/console.kr -->
```kotlin
package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.text.EditProcessor
import dev.kompozr.ui.*

// Typed text with the input method (accents, Chinese, Japanese, the phone's keyboard) and no text field: a text
// input session of its own. The input method sends edit commands (text committed, text still being composed,
// a backspace…); an EditProcessor applies them as a text field would.
@Kompozable
fun Console() {
    var line by remember { mutableStateOf("") }
    val input = LocalTextInputService.current
    DisposableEffect(Unit) {
        val processor = EditProcessor()
        val session = input.startInput(
            TextEditState(),
            ImeOptions(),
            { commands -> line = processor.apply(commands).text },
            { action -> },
        )
        onDispose { session.dispose() }
    }
    Text("> $line")
}
```

<!-- example: rs/text_input/console.rs -->
```rust
use kompoz::prelude::*;
use std::cell::RefCell;

// Typed text with the input method (accents, Chinese, Japanese, the phone's keyboard) and no text field: a text
// input session of its own. The input method sends edit commands (text committed, text still being composed,
// a backspace…); an EditProcessor applies them as a text field would.
#[kompozable]
pub fn Console() {
    let line = remember(mutable_state_of(String::new()));
    let input = LocalTextInputService.current();
    let shown = line.clone();
    DisposableEffect((), move || {
        let processor = RefCell::new(EditProcessor::new());
        let shown = shown.clone();
        let session = input.start_input(
            TextEditState::default(),
            ImeOptions::default(),
            move |commands: &[EditCommand]| shown.set(processor.borrow_mut().apply(commands).text().to_string()),
            |_: ImeAction| {},
        );
        on_dispose(move || session.dispose())
    });
    Text(format!("> {}", line.get()));
}
```

Bir terminal genellikle ikisini de ister: Enter, oklar, Ctrl ve işlev tuşları için tuş olaylarını, metnin kendisi için oturumu. Bir oturum açıkken, yazan bir tuş iki yoldan da gelir, bir tuş olayı olarak ve oturumun metni olarak: karakterleri oturumdan, diğer tuşları `onKeyEvent`'ten alın.

Platformlara göre:

- Giriş yöntemi her yerde yalnızca bir oturum açıkken etkindir: oturum yokken yazmak, bileşim olmadan yalnızca tuş olayları verir.
- Windows: karakterler `WM_CHAR`'dan, giriş yöntemleri TSF üzerinden (`KOMPOZ_WIN_IME=imm32` onun yerine IMM32'yi kullanır). macOS: `NSTextInputClient`. Linux: Wayland'in text-input-v3'ü, X11'in XIM'i.
- Android: bir donanım klavyesinin tuşları karakterleriyle birlikte tuş olaylarıdır; yazılım klavyesi tuş göndermez: oturumun `InputConnection`'ı üzerinden düzenler (işlemeler, bileşimler, imlecin çevresinden silmeler), bu yüzden yalnızca tuş olaylarını okuyan bir görünüm ondan neredeyse hiçbir şey almaz.
- Web: bir şey bileşmiyorken tarayıcının tuşları; giriş yöntemleri gizli bir metin alanına yazar ve oturum onun bileşim olaylarını alır; bir bileşim sırasında basılan tuşlar iletilmez.
