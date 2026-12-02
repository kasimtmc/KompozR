# 12. Sınama

`kompoz::test` (`kompoz` paketinin `test` özelliğinin arkasındaki `kompoz-test` paketi) Compose'un `androidx.compose.ui.test`'idir: arayüzünüzü ekransız oluşturan, anlam ağacında düğümleri bulan, onlar üzerinde işlem yapan ve onları denetleyen bir kural. Ne pencere ne GPU gerekir; sınamalar `cargo test`'in çalıştığı her yerde çalışır.

```toml
[dev-dependencies]
kompoz = { git = "https://github.com/kasimtmc/KompozR", tag = "v0.1.0", features = ["test"] }
```

(Uygulamanın `[dependencies]`'indekiyle aynı kaynak: KompozR'ın deposu, sürümünün etiketinde, ya da bir kopyaya giden yol.)

Sınanan arayüz iki yazımdan biriyle yazılabilir; sınamanın kendisi Rust'tır ve bir Kotlin oluşturulabilirini Rust olanı çağırır gibi çağırır:

<!-- example: kt/testing/likes.kt -->
```kotlin
package guide.testing

import androidx.compose.material3.*
import androidx.compose.runtime.*

// The UI under test, in Kotlin's syntax; its test is written in Rust (kompoz::test), calling it as a Rust function.
@Composable
fun Likes() {
    var likes by remember { mutableStateOf(0) }
    Button(onClick = { likes++ }) { Text("Likes: $likes") }
}
```

<!-- example: rs/testing/likes.rs -->
```rust
use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

#[kompozable]
pub fn Likes() {
    let likes = remember(|| mutable_state_of(0));
    Button(on_click = || likes.set(likes.get() + 1), content = || Text(format!("Likes: {}", likes.get())));
}

// A headless test: compose, find nodes by what they show, act on them, check what changed. `content` is the
// composable under test: this file's Likes, or the Kotlin one.
pub fn likes_are_counted(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Likes: 0").assert_exists();
    rule.on_node_with_text("Likes: 0").perform_click();
    rule.on_node_with_text("Likes: 1").assert_exists();
    // (what was drawn, without a GPU: the texts, colors and shapes of the frame)
    assert!(rule.draw().texts.contains(&"Likes: 1".to_string()));
}
```

Kuralın verdikleri:

- **Bulucular**: `on_node_with_text`, `on_node_with_tag` (`Modifier.testTag`), `on_node_with_content_description`, eşleyicilerle `on_node(matcher)` (`has_text`, `is_toggleable`, `is_heading`, `has_click_action`…), `on_all_nodes_…`.
- **Eylemler**: `perform_click`, `perform_text_input`, `perform_scroll_to`, `perform_touch_input`, `perform_mouse_input`, `perform_key_input`, anlam eylemleri.
- **Doğrulamalar**: `assert_exists`, `assert_is_displayed`, `assert_text_equals`, `assert_is_on`/`assert_is_off`, `assert_is_enabled`, sınırlar (`get_unclipped_bounds_in_root`).
- **Saat**: her bulucu arayüz boşa çıkana dek bekler, bu sırada kare saati kendiliğinden ilerler. Bir animasyonu yarı yolda denetlemek için bunu kapatın (`main_clock().set_auto_advance(false)`) ve saati elle ilerletin (`main_clock().advance_time_by(150)`).
- **Çizilenler**: `rule.draw()` kareyi GPU'suz kaydeder: metinleri, renkleri, şekilleri, resimleri.
- **Platform**: `rule.host()` sistemin koyu temasını, yazı ölçeğini, dilini, panoyu, dosya pencerelerini ve sınamanızın verdiği öbür platform geri çağrılarını ayarlar.

Oluşturma tek iş parçacığında çalışır; bu yüzden bir sınama dosyası sınamalarını art arda çalıştırır: `Cargo.toml`'da ona `harness = false` verin ve onları çağıran bir `main` yazın (önce `set_ui_thread()`), bu rehberin örneklerinin yaptığı gibi (`docs/guide/examples/src/lib.rs`).

Bütün programlar için `KOMPOZ_HEADLESS=1` bir uygulamayı ekransız çalıştırır, `KOMPOZ_SCRIPT` onu yönetir (`wait 30; click 70 70; shot after.png; quit`): görüntüler gerçek çiziciyle çizilir (sürekli tümleştirmede lavapipe) ve onaylanmış resimlerle karşılaştırılır.
