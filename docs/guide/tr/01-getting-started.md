# 1. Başlarken

## Kurulum

KompozR, Rust'ın kararlı araç takımını ve derlediğiniz her platformun kendi parçalarını ister: Linux'ta ve Windows'ta Vulkan yükleyicisi, macOS'ta Xcode'un komut satırı araçları, Android için Android SDK ve NDK, web için `rust-src` ile birlikte gecelik (nightly) araç takımı. Kurulum betikleri neyin olduğuna bakar, eksikleri her adımdan önce sorarak kurar; yönetici yetkisi isteyen komutu olduğu gibi yazar ve ancak siz evet dedikten sonra çalıştırır:

```bash
scripts/install.sh --check      # Linux ve macOS: yalnızca neyin olup neyin eksik olduğunu söyler
scripts/install.sh my-app       # eksikleri kurar, sonra my-app adlı yeni bir uygulama yapar
```

```powershell
scripts\install.ps1 -Check      # Windows
```

İletileri, sisteminizin diline göre İngilizce ya da Türkçedir.

## Yeni bir uygulama

KompozR'ın bir kopyasının içinden:

```bash
cargo xtask new my-app                    # arayüzü Kotlin yazımıyla (src/app.kt)
cargo xtask new my-app --rust             # arayüzü Rust ile (src/lib.rs)
cargo xtask new my-app --android --web    # Android projesi ve web sayfasıyla birlikte
```

Uygulama bulunduğunuz klasörde, ya da `--path <klasör>` ile verilen klasörde yapılır. Kopyanın `examples/` klasöründe yapılırsa (`--path examples`) KompozR'ın çalışma alanının bir paketi olur ve aşağıdaki görevler onu adıyla bulur; başka her yerde kendi çalışma alanıdır.

Yeni paket; bildirim dosyasını (`[package.metadata.kompoz]` ile: uygulamanın adı, kimliği, simgeleri, paketlerin onun için söyledikleri), simgelerini, Windows kaynaklarını ve tıklamaları sayan bir arayüzü içerir. `cargo run` ile çalışır; ekran yoksa `KOMPOZ_HEADLESS=1 KOMPOZ_SCRIPT="wait 30; shot shot.png; quit" cargo run` onu bir PNG'ye çizer.

## İki yazım

`cargo xtask new`'in yazdığı arayüz, Kotlin yazımıyla: bir Compose uygulamasının yazdığı Kotlin'in ta kendisi, içe aktarmalarıyla birlikte.

<!-- example: kt/getting_started/app.kt -->
```kotlin
// src/app.kt: the app's UI, as a Compose app writes it.

package guide.start

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Alignment
import plyg.kompozr.ui.Modifier

@Kompozable
fun App() {
    var count by remember { mutableStateOf(0) }
    MaterialTheme {
        Surface(modifier = Modifier.fillMaxSize()) {
            Column(
                modifier = Modifier.fillMaxSize().padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text("Hello, KompozR!", style = MaterialTheme.typography.headlineMedium)
                Text("Clicked $count times")
                Button(onClick = { count++ }) {
                    Text("Click me")
                }
            }
        }
    }
}
```

Program `.kt` dosyasını `kompoz_file!` ile okur; bu makro dosyayı derleme sırasında, bulunduğu yerde Rust'a çevirir:

<!-- example: examples/hello_kotlin.rs -->
```rust
// src/main.rs of an app whose UI is in Kotlin's syntax: the .kt file is translated where it is read.

use kompoz::prelude::*;
use std::process::ExitCode;

kompoz_file!("kt/getting_started/app.kt");

fn main() -> ExitCode {
    // (its id is Cargo.toml's [package.metadata.kompoz] one: the one its packages have)
    App::new("Hello").id(kompoz::app_id!()).size(480.dp(), 640.dp()).run(App)
}
```

Aynı arayüz Rust ile. Oluşturulabilir bir işlev `#[kompozable]` ile işaretlenir; Compose'un işlevleri adlarını korur (`Column`, `Text`), parametre ve yöntem adları alt çizgilidir (`vertical_arrangement`, `fill_max_size()`), `16.dp` ise `16.dp()` olur. Bir `#[kompozable]` gövdesinde çağrılar Kotlin'deki gibi adlı bağımsız değişken alır (`modifier = …`), verilmeyenler varsayılanlarında kalır:

<!-- example: rs/getting_started/app.rs -->
```rust
// src/app.rs: the same UI in Rust.

use kompoz::prelude::*;

#[kompozable]
pub fn App() {
    let mut count = remember(mutable_state_of(0));
    MaterialTheme(
        content = {
            Surface(
                modifier = Modifier.fill_max_size(),
                content = {
                    Column(
                        modifier = Modifier.fill_max_size().padding(24.dp()),
                        vertical_arrangement = Arrangement::spaced_by_aligned(16.dp(), Alignment::CenterVertically),
                        horizontal_alignment = Alignment::CenterHorizontally,
                        content = {
                            Text("Hello, KompozR!", style = MaterialTheme::typography().headline_medium);
                            Text(format!("Clicked {count} times"));
                            Button(on_click = count += 1, content = { Text("Click me") });
                        },
                    );
                },
            );
        },
    );
}
```

<!-- example: examples/hello_rust.rs -->
```rust
// src/main.rs of an app whose UI is in Rust.

#![allow(non_snake_case)]

#[path = "../rs/getting_started/app.rs"]
mod app;

use kompoz::prelude::*;
use std::process::ExitCode;

fn main() -> ExitCode {
    // (its id is Cargo.toml's [package.metadata.kompoz] one: the one its packages have)
    App::new("Hello").id(kompoz::app_id!()).size(480.dp(), 640.dp()).run(app::App)
}
```

İki yazım aynı API'dir: aynı pakette bir Kotlin dosyası Rust oluşturulabilirlerini, Rust da Kotlin olanları çağırabilir. `use kompoz::prelude::*` bir uygulamanın kullandığı her şeyi getirir; bir uygulamanın tek bağımlılığı `kompoz` paketidir.

## Çalıştırmak

```bash
cargo run                                          # bu bilgisayar: Wayland ya da X11, Windows, macOS
cargo xtask dev -p my-app                          # her kaydedişte yeniden derlenip başlatılır (13. bölüm)
cargo xtask dev web -p my-app                      # web: http://127.0.0.1:8765/ adresinde
cargo xtask dev android -p my-app                  # Android, bir cihazda ya da öykünücüde (adb ile)
cargo xtask package linux --package my-app         # dağıtacağınız paketler (13. bölüm)
```

`-p` ve `--package`, KompozR'ın çalışma alanındaki bir paketi adlandırır: `--path examples` ile yapılmış bir uygulamayı. Başka bir yerde yapılmış bir uygulamanın kendi klasöründe `cargo kompoz …` vardır (kopyaya yol ile bağlıysa, kopyanın görevleri) ve görevler onu bildirim dosyasından alır: orada çalıştırılan `cargo kompoz dev`, `cargo kompoz dev web`, `cargo kompoz dev android` ve `cargo kompoz preview` klasörün kendi uygulamasını alır (`--manifest-path <Cargo.toml>` başkasını adlandırır), paketleri de `cargo kompoz package linux --manifest-path Cargo.toml` ile yapılır. Sıcak yeniden başlatma uygulamanın kendi çalışma alanını izler; `dev android` uygulamanın kendi Android projesini (`new --android`'in yaptığı `android/` klasörü) derler.

Her platform KompozR'ın kendisinindir: Wayland ve X11 (XDG portalları ve AT-SPI ile), Win32 (UI Automation ile), AppKit (NSAccessibility ile), Android (etkinliği, giriş bağlantısı ve erişilebilirliği) ve web (WebGPU, DOM'un girişi ve erişilebilirliği). Çizici Vulkan, Metal ya da WebGPU ile, Windows'ta Direct3D 11 ile de çizer (10. bölüm).
