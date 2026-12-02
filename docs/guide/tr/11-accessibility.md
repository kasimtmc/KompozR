# 11. Erişilebilirlik

Ekran okuyucular ve öbür yardımcı teknolojiler *anlam ağacını* okur: her öğenin ne olduğunu, ne söylediğini, ne tuttuğunu ve ne yaptığını. KompozR bu ağacı her platformun kendi erişilebilirlik arayüzüne verir: Linux'ta AT-SPI (Orca), Windows'ta UI Automation (Ekran Okuyucu, NVDA), macOS'ta NSAccessibility (VoiceOver), Android'in erişilebilirlik düğümleri (TalkBack) ve web sayfasının DOM'unda ARIA. Material'ın ve foundation'ın bileşenleri kendilerini tanıtır; kendi arayüzünüz ne olduğunu `Modifier.semantics` ile, rolünü ve durumunu veren `clickable`, `toggleable` ve `selectable` ile söyler.

<!-- example: kt/accessibility/settings.kt -->
```kotlin
package guide.accessibility

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material.icons.core.Icons
import plyg.kompozr.material.icons.core.Refresh
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier
import plyg.kompozr.ui.Role
import plyg.kompozr.ui.heading
import plyg.kompozr.ui.semantics

@Kompozable
fun WifiSettings() {
    var wifi by remember { mutableStateOf(true) }
    Column {
        // A heading: screen readers can jump from one to the next.
        Text("Network", modifier = Modifier.semantics { heading() })
        // One node for the whole row: its label, its state (on/off) and its action, as a switch.
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .toggleable(value = wifi, role = Role.Switch, onValueChange = { wifi = it })
                .padding(16.dp),
        ) {
            Text("Wi-Fi", modifier = Modifier.weight(1f))
            Switch(checked = wifi, onCheckedChange = null)
        }
        // An icon says what it does with its content description.
        IconButton(onClick = {}) { Icon(Icons.Filled.Refresh, contentDescription = "Scan again") }
    }
}
```

<!-- example: rs/accessibility/settings.rs -->
```rust
use kompoz::Icons;
use kompoz::prelude::*;
use kompoz::ui::semantics::Role;

#[kompozable]
pub fn WifiSettings() {
    let wifi = remember(|| mutable_state_of(true));
    Column(
        content = || {
            // A heading: screen readers can jump from one to the next.
            Text("Network", modifier = Modifier.semantics(|c| c.heading()));
            // One node for the whole row: its label, its state (on/off) and its action, as a switch.
            Row(
                modifier = Modifier
                    .fill_max_width()
                    .toggleable(wifi.get(), role = Some(Role::Switch), on_value_change = |on| wifi.set(on))
                    .padding(16.dp()),
                content = || {
                    Text("Wi-Fi", modifier = Modifier.weight(1.0));
                    Switch(wifi.get(), None);
                },
            );
            // An icon says what it does with its content description.
            IconButton(
                on_click = || {},
                content = || VectorIcon(Icons::Filled::Refresh(), Some("Scan again".to_string())),
            );
        },
    );
}
```

Bir arayüzü erişilebilir yapan şeyler:

- Anlamı olan her resim ve simge için bir **içerik açıklaması** (süs olanlar için `contentDescription = null`).
- **Kullanıcının üzerinde işlem yaptığı her şey için tek düğüm**: bir etiket ve anahtardan oluşan satır, iki düğüm değil, yukarıdaki gibi tek bir aç-kapa satırıdır; `Modifier.semantics(mergeDescendants = true)` bir grubun metinlerini birleştirir.
- **Roller ve durumlar**: `role = Role.Switch`, `Role.Checkbox`, `Role.Tab`…; durum düz açık/kapalı değilse `stateDescription`.
- **Başlıklar** (`heading()`), **dolaşma sırası** (`isTraversalGroup`, `traversalIndex`), kendiliğinden değişen metin için **canlı bölgeler** (`liveRegion`), **özel eylemler** (`customActions`).
- **Metin boyutu**: `sp` cinsinden metin sistemin yazı ölçeğini (her platformun kendi ayarını) izler; metin tutan yükseklikleri sabitlemeyin.
- En az 48 dp'lik dokunma alanları: Material'ın bileşenleri buna uyar (`minimumInteractiveComponentSize`).

Anlam ağacı sınamaların düğümleri bulduğu yerdir de (12. bölüm): düğmenizi metniyle ya da açıklamasıyla bulan bir sınama, bir ekran okuyucunun da onu bulabildiğini doğrular.
