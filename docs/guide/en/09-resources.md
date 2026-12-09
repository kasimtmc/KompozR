# 9. Resources

`kompoz-resources` is Compose Multiplatform's resources: a `kompozResources/` folder beside your `Cargo.toml` (Compose Multiplatform's `composeResources/` under KompozR's name: a `composeResources/` folder without it is a build error that names the new one; inside it, Compose Multiplatform's layout as it is), with `values/` (strings, plurals, string arrays), `drawable/` (PNG, JPEG, WebP, BMP, a GIF's first frame, Android's vector drawables, SVG), `font/` and `files/`, and qualifiers for languages, regions, the dark theme and densities (`values-tr`, `drawable-dark`, `drawable-xxhdpi`). One line in the crate's root (its `lib.rs` or `main.rs`) makes `Res` of them, as Compose Multiplatform's Gradle plugin does:

```rust
kompoz_resources!();
```

`Res.string.welcome`, `Res.plurals.messages`, `Res.drawable.logo` (Rust: `Res::string::welcome()`) are then known to the compiler: a resource that doesn't exist is a compile error. The files are embedded in the program, so every platform has them; a changed file rebuilds it (for an added or removed one to do so too, a build script with `println!("cargo:rerun-if-changed=kompozResources");`).

The strings of the example:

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

Strings follow the UI's language (the system's, or `LocalStrings`' where an app sets its own), formatting arguments as Android does (`%1$s`, `%1$d`) and plurals by each language's rules. Android's style, `R.string.welcome` and `stringResource(id = …)`, works too, for code written for Android. `Res.getUri("files/…")` gives a file's URI, for `AsyncImage` (Coil 3's, in `kompoz-coil`) or a WebView.
