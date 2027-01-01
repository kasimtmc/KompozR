# 9. Kaynaklar

`kompoz-resources` (`resources` özelliği), Compose Multiplatform'un kaynaklarıdır: `Cargo.toml`'unuzun yanında bir `kompozResources/` klasörü (Compose Multiplatform'un `composeResources/`'u, KompozR'ın adıyla: onsuz bir `composeResources/` klasörü, yeni adı söyleyen bir derleme hatasıdır; içi Compose Multiplatform'unkiyle aynıdır); içinde `values/` (dizgiler, çoğullar, dizgi dizileri), `drawable/` (PNG, JPEG, WebP, BMP, bir GIF'in ilk karesi, Android'in vektör çizimleri, SVG), `font/` ve `files/`; diller, bölgeler, koyu tema ve yoğunluklar için niteleyiciler (`values-tr`, `drawable-dark`, `drawable-xxhdpi`). Paketin kökündeki (`lib.rs` ya da `main.rs`) tek bir satır, Compose Multiplatform'un Gradle eklentisinin yaptığı gibi, onlardan `Res`'i yapar:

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

<!-- example: kr/resources/greeting.kr -->
```kotlin
package guide.resources

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.resources.painterResource
import dev.kompozr.resources.pluralStringResource
import dev.kompozr.resources.stringResource
import dev.kompozr.runtime.*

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
        content = {
            Image(painter_resource(Res::drawable::logo()), Some(string_resource(Res::string::app_name())));
            // Strings in the UI's language, with their arguments; plurals by the language's rules.
            Text(string_resource_formatted(Res::string::welcome(), &[&name]));
            Text(plural_string_resource_formatted(Res::plurals::messages(), unread, &[&unread]));
        },
    );
}
```

Dizgiler arayüzün dilini izler (sistemin dilini ya da uygulama kendisininkini koyduysa `LocalStrings`'inkini); biçimleme bağımsız değişkenleri Android'deki gibidir (`%1$s`, `%1$d`), çoğullar her dilin kurallarına göre seçilir. Android için yazılmış kod için Android'in biçimi, `R.string.welcome` ve `stringResource(id = …)`, de çalışır. `Res.getUri("files/…")` bir dosyanın adresini verir: `AsyncImage` (Coil 3'ünki, `kompoz-coil`'de: `coil` özelliği) ya da bir WebView için.

Çizimler Compose Multiplatform'un çizdiği gibi çizilir. Bir Android vektör çizimini tek bir okuyucu, Android'in kaynaklarının okuduğu gibi okur: `painterResource`, `vectorResource` ve bir `animatedVectorResource`'un çizimi için aynı okuyucu. Bir SVG, Skia'nın SVG modülünün çizdiği gibi ve fazlasıyla çizilir: yazısı (`text`, `tspan`, `textPath`, sistemin yazı tipleriyle), resimleri (`data:` adresleri ve `drawable/`'da yanındaki, onunla okunan dosyalar), maskeleri, desenleri ve işaretçileri, bir `foreignObject`'in SVG'si ve XHTML'inin yazısı paragraflar olarak, ve süzgeçleri (bulanıklaştırma, kaydırma, renk matrisi, doldurma, birleştirme, üst üste koyma, karıştırma, gölge, bileşen aktarımı, morfoloji, döşeme ve türbülans; sRGB demedikçe linearRGB'de). Çizmedikleri [sınırlarda](../../limits.tr.md).

## Tarihler ve saatler

Tarihler ve saatler Android'in yazdığı gibi yazılır: uygulamanın dilinde (dizgilerinin dili), sistemin saat diliminde ve kullanıcının 12/24 saat seçimiyle. `java.text.DateFormat` (`DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT, locale)`; Rust: `DateFormat::date_time_instance_for(DateFormat::SHORT, DateFormat::SHORT, locale).format(time)`), Android'in `DateFormat`'ı (`is24HourFormat`, `getBestDateTimePattern`, `getTimeFormat`; Rust: `AndroidDateFormat`) ve `DateUtils` (bayraklarıyla `formatDateTime`, `getRelativeTimeSpanString`: "5 dakika önce", "Dün") vardır. Kalıplar CLDR'ınkidir (Türkçede `26.12.2026 05:21`, Amerikan İngilizcesinde `Dec 26, 2026, 5:21 AM`); göreli zamanlar da öyle, ICU'nun bildiği her dilde. Bir kompozisyonda `rememberDateFormat` ve `relativeTimeSpanString`, uygulamanın dili, sistemin saat dilimi ya da saat biçimi değişince yeniden yazar; kompozisyon dışında düz işlevler öntanımlı dili ve dilimi kullanır.

<!-- example: kr/resources/dates.kr -->
```kotlin
package guide.resources

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.DateUtils
import dev.kompozr.ui.rememberDateFormat
import dev.kompozr.ui.relativeTimeSpanString
import java.text.DateFormat

@Kompozable
fun FileRow(name: String, modified: Long, now: Long) {
    // A date and time in the app's language, the system's time zone and its clock: made again as they change.
    val format = rememberDateFormat(DateFormat.MEDIUM, DateFormat.SHORT)
    Column {
        Text(name)
        Text(format.format(modified))
        // "5 minutes ago", "Yesterday", or the date a week or more away.
        Text(relativeTimeSpanString(modified, now, DateUtils.MINUTE_IN_MILLIS, DateUtils.FORMAT_ABBREV_MONTH))
    }
}
```

<!-- example: rs/resources/dates.rs -->
```rust
use kompoz::prelude::*;
use kompoz::runtime::kt::DateFormat;
use kompoz::ui::text_format::{DateUtils, relative_time_span_string, remember_date_format};

#[kompozable]
pub fn FileRow(name: String, modified: i64, now: i64) {
    // A date and time in the app's language, the system's time zone and its clock: made again as they change.
    let format = remember_date_format(Some(DateFormat::MEDIUM), Some(DateFormat::SHORT));
    Column(
        content = {
            Text(name.clone());
            Text(format.format(modified));
            // "5 minutes ago", "Yesterday", or the date a week or more away.
            Text(relative_time_span_string(modified, now, DateUtils::MINUTE_IN_MILLIS, DateUtils::FORMAT_ABBREV_MONTH));
        },
    );
}
```

Saat dilimi her platformda sistemin dilimidir (Android'inki, macOS'unki, web sayfasınınki, `TZ`, yoksa yaz saati kurallarıyla `/etc/localtime`, Windows'unki) ve değiştikçe izlenir; saat biçimi, sistemde bunun için bir seçim varsa kullanıcınınkidir (Android'in ayarı, macOS'un "24 saat", GNOME'un `clock-format`'ı, Windows'un saat biçimi), yoksa dilinki.
