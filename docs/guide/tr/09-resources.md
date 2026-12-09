# 9. Kaynaklar

`kompoz-resources`, Compose Multiplatform'un kaynaklarıdır: `Cargo.toml`'unuzun yanında bir `kompozResources/` klasörü (Compose Multiplatform'un `composeResources/`'u, KompozR'ın adıyla: onsuz bir `composeResources/` klasörü, yeni adı söyleyen bir derleme hatasıdır; içi Compose Multiplatform'unkiyle aynıdır); içinde `values/` (dizgiler, çoğullar, dizgi dizileri), `drawable/` (PNG, JPEG, WebP, BMP, bir GIF'in ilk karesi, Android'in vektör çizimleri, SVG), `font/` ve `files/`; diller, bölgeler, koyu tema ve yoğunluklar için niteleyiciler (`values-tr`, `drawable-dark`, `drawable-xxhdpi`). Paketin kökündeki (`lib.rs` ya da `main.rs`) tek bir satır, Compose Multiplatform'un Gradle eklentisinin yaptığı gibi, onlardan `Res`'i yapar:

```rust
kompoz_resources!();
```

Böylece `Res.string.welcome`, `Res.plurals.messages`, `Res.drawable.logo` (Rust: `Res::string::welcome()`) derleyicinin bildiği adlar olur: olmayan bir kaynak derleme hatasıdır. Dosyalar programın içine gömülür, yani her platformda vardır; değişen bir dosya programı yeniden derletir (eklenen ya da silinen bir dosyanın da derletmesi için `println!("cargo:rerun-if-changed=kompozResources");` yazan bir derleme betiği).

Örneğin dizgileri:

<!-- example: kompozResources/values/strings.xml -->
```xml
<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="app_name">Mailbox</string>
    <string name="welcome">Welcome, %1$s!</string>
    <plurals name="messages">
        <item quantity="one">%1$d new message</item>
        <item quantity="other">%1$d new messages</item>
    </plurals>
</resources>
```

<!-- example: kompozResources/values-tr/strings.xml -->
```xml
<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="app_name">Posta Kutusu</string>
    <string name="welcome">Hoş geldin, %1$s!</string>
    <plurals name="messages">
        <item quantity="one">%1$d yeni ileti</item>
        <item quantity="other">%1$d yeni ileti</item>
    </plurals>
</resources>
```

<!-- example: kt/resources/greeting.kt -->
```kotlin
package guide.resources

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.resources.painterResource
import plyg.kompozr.resources.pluralStringResource
import plyg.kompozr.resources.stringResource
import plyg.kompozr.runtime.*

// Res is made from kompozResources/ by kompoz_resources! in the crate's root.
@Kompozable
fun Inbox(name: String, unread: Int) {
    Column {
        Image(painterResource(Res.drawable.logo), contentDescription = stringResource(Res.string.app_name))
        // Strings in the UI's language, with their arguments; plurals by the language's rules.
        Text(stringResource(Res.string.welcome, name))
        Text(pluralStringResource(Res.plurals.messages, unread, unread))
    }
}
```

<!-- example: rs/resources/greeting.rs -->
```rust
use crate::Res;
use kompoz::prelude::*;

// Res is made from kompozResources/ by kompoz_resources! in the crate's root.
#[kompozable]
pub fn Inbox(name: String, unread: i32) {
    Column(
        content = move || {
            Image(painter_resource(Res::drawable::logo()), Some(string_resource(Res::string::app_name())));
            // Strings in the UI's language, with their arguments; plurals by the language's rules.
            Text(string_resource_formatted(Res::string::welcome(), &[&name]));
            Text(plural_string_resource_formatted(Res::plurals::messages(), unread, &[&unread]));
        },
    );
}
```

Dizgiler arayüzün dilini izler (sistemin dilini ya da uygulama kendisininkini koyduysa `LocalStrings`'inkini); biçimleme bağımsız değişkenleri Android'deki gibidir (`%1$s`, `%1$d`), çoğullar her dilin kurallarına göre seçilir. Android için yazılmış kod için Android'in biçimi, `R.string.welcome` ve `stringResource(id = …)`, de çalışır. `Res.getUri("files/…")` bir dosyanın adresini verir: `AsyncImage` (Coil 3'ünki, `kompoz-coil`'de) ya da bir WebView için.
