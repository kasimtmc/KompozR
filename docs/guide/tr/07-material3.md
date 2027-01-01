# 7. Material 3

`kompoz-material3` Compose'un Material 3'ü (Expressive bileşenleriyle material3 1.6), `kompoz-material3-adaptive` de uyarlanabilir yerleşimleridir (adaptive 1.4): aynı bileşenler, ölçüler, renkler, hareket ve davranış. Material 3 `kompoz`'un `material3` özelliğiyle gelir; uyarlanabilir yerleşimler ve gezinme takımı da `material3-adaptive` ile. [Bileşenler listesi](../../components.tr.md) hepsini sayar.

## Bir ekran

`Scaffold` bir ekranın çubuklarını, yüzen eylem düğmesini ve bildirim şeritlerini yerleştirir; içeriğe onların bıraktığı yeri iç boşluk olarak verir.

<!-- example: kr/material3/scaffold.kr -->
```kotlin
package guide.material

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material.icons.core.Add
import dev.kompozr.material.icons.core.Icons
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

@Kompozable
fun NotesScreen() {
    val snackbars = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    var notes by remember { mutableStateOf(listOf<String>()) }
    Scaffold(
        topBar = { TopAppBar(title = { Text("Notes") }) },
        snackbarHost = { SnackbarHost(snackbars) },
        floatingActionButton = {
            FloatingActionButton(onClick = {
                notes = notes + "Note ${notes.size + 1}"
                scope.launch { snackbars.showSnackbar("Note added") }
            }) {
                Icon(Icons.Filled.Add, contentDescription = "Add a note")
            }
        },
    ) { padding ->
        // The content gets the space the bars leave as padding.
        Column(modifier = Modifier.padding(padding).padding(16.dp)) {
            if (notes.isEmpty()) Text("No notes yet")
            notes.forEach { Text(it) }
        }
    }
}
```

Rust'ta `Icon` bir boyayıcı (painter) alır; Kotlin'in `Icon(imageVector, …)` aşırı yüklemesi `VectorIcon`'dur. Bir tıklamadan başlatılan eşyordam, kullandıklarının kopyasını alır (`async move`), çünkü `launch` bir oluşturulabilir çağrısı değildir.

`TopAppBar` Compose'ta deneyseldir, Compose onun için `@OptIn(ExperimentalMaterial3Api::class)` ister; KompozR'da onay ek açıklaması yoktur, bu yüzden olduğu gibi kullanılır (uyarlanan bir `@OptIn` kabul edilir ve yok sayılır: [Kotlin yazımı](14-kotlin-syntax.md)).

<!-- example: rs/material3/scaffold.rs -->
```rust
use kompoz::Icons;
use kompoz::prelude::*;

#[kompozable]
pub fn NotesScreen() {
    let snackbars = remember(SnackbarHostState::new);
    let scope = remember_coroutine_scope();
    let mut notes = remember(mutable_state_of(Vec::<String>::new()));
    Scaffold(
        top_bar = { TopAppBar(title = { Text("Notes") }) },
        snackbar_host = { SnackbarHost(snackbars.clone()) },
        floating_action_button = {
            FloatingActionButton(
                on_click = {
                    let mut list = notes;
                    list.push(format!("Note {}", list.len() + 1));
                    notes = list;
                    scope.launch({
                        snackbars.show_snackbar("Note added".to_string()).await;
                    });
                },
                // (Kotlin's Icon(ImageVector) overload: VectorIcon)
                content = { VectorIcon(Icons::Filled::Add(), Some("Add a note".to_string())) },
            );
        },
        content = |padding: PaddingValues| {
            // The content gets the space the bars leave as padding.
            Column(
                modifier = Modifier.padding_values(padding).padding(16.dp()),
                content = {
                    if notes.is_empty() {
                        Text("No notes yet");
                    }
                    for note in notes {
                        Text(note);
                    }
                },
            );
        },
    );
}
```

## Bir tema

`MaterialTheme` içeriğine bir renk şeması, bir tipografi ve şekiller verir; bileşenler renklerini ondan okur. Burada uygulamanın kendi renkleri sistemin açık ya da koyu temasını izler (her platformun kendi ayarı: XDG portalı, Windows'un ve macOS'un görünümü, Android'in gece kipi, tarayıcının `prefers-color-scheme`'i); kendi tema ayarı olan bir uygulama seçimini `setDefaultNightMode` ile verir, `isSystemInDarkTheme()` da onu söyler (10. bölüm).

<!-- example: kr/material3/theme.kr -->
```kotlin
package guide.material

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.sp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.text.FontFamily
import dev.kompozr.ui.isSystemInDarkTheme

private val Light = lightColorScheme(primary = Color(0xFF00629D), secondary = Color(0xFF50606F))
private val Dark = darkColorScheme(primary = Color(0xFF9BCBFF), secondary = Color(0xFFB8C8DA))

// The app's theme: its colors (light or dark as the system is), its type.
@Kompozable
fun AppTheme(content: @Kompozable () -> Unit) {
    val base = Typography()
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) Dark else Light,
        typography = base.copy(titleLarge = base.titleLarge.copy(fontFamily = FontFamily.Serif, fontSize = 24.sp)),
        content = content,
    )
}

@Kompozable
fun ThemedButton() {
    AppTheme {
        // Components take their colors from the theme; read it with MaterialTheme.colorScheme.
        Column {
            Text("Welcome", style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.primary)
            Button(onClick = {}) { Text("Continue") }
        }
    }
}
```

<!-- example: rs/material3/theme.rs -->
```rust
use kompoz::prelude::*;

fn light() -> ColorScheme {
    named_args!(light_color_scheme(primary = Color(0xFF00629D_i64), secondary = Color(0xFF50606F_i64)))
}

fn dark() -> ColorScheme {
    named_args!(dark_color_scheme(primary = Color(0xFF9BCBFF_i64), secondary = Color(0xFFB8C8DA_i64)))
}

// The app's theme: its colors (light or dark as the system is), its type.
#[kompozable]
pub fn AppTheme(content: impl Fn() + 'static) {
    let base = Typography::default();
    let title = TextStyle { font_family: Some(FontFamily::Serif), font_size: 24.sp(), ..base.title_large.clone() };
    MaterialTheme(
        color_scheme = if is_system_in_dark_theme() { dark() } else { light() },
        typography = Typography { title_large: title, ..base },
        content = content,
    );
}

#[kompozable]
pub fn ThemedButton() {
    AppTheme(
        content = {
            // Components take their colors from the theme; read it with MaterialTheme::color_scheme().
            Column(
                content = {
                    Text(
                        "Welcome",
                        style = MaterialTheme::typography().title_large,
                        color = MaterialTheme::color_scheme().primary,
                    );
                    Button(on_click = {}, content = { Text("Continue") });
                },
            );
        },
    );
}
```

`dynamicLightColorScheme`/`dynamicDarkColorScheme`, platformun bir vurgu rengi varsa onu alır (Android 12'nin duvar kâğıdı renkleri, masaüstünün vurgu rengi); `wallpaperLightColorScheme`/`wallpaperDarkColorScheme` aynı yolla duvar kâğıdının kendi renklerinden yapılır, platform onları okuyorsa (Android, Linux, Windows) ve uygulamada `kompoz-wallpaper-color-scheme` kütüphanesi varsa (`wallpaper-color-scheme` özelliği). Duvar kâğıdının renkleri yoksa (kütüphane yok, duvar kâğıdı okunmadı, resmi kayıp ya da okunamıyor) duvar kâğıdı şemaları vurgu renginin şemalarıdır (`dynamicLightColorScheme`/`dynamicDarkColorScheme`) ve `isWallpaperColorAvailable()` false'tur; platform vurgu rengi de vermiyorsa her biri Material'ın temel şemasıdır. `expressiveLightColorScheme` ve `MaterialExpressiveTheme` Expressive görünümü verir. Material'ın simgelerinin hepsi vardır: `Icons.Filled.Add` (Rust: `Icons::Filled::Add()`); temel takım `icons` özelliğiyle, bir temanın bütün simgeleri, geniş takımınkiler de, `icons-filled`, `icons-outlined`, `icons-rounded`, `icons-sharp` ya da `icons-twotone` ile gelir.

## KompozR'ın kendi hareketli bileşenleri

`kompoz-motion` (`motion` özelliği), Compose'un değil KompozR'ın kendi hareketli bileşenlerini ekler. Kotlin onları kendi paketlerinden, `dev.kompozr.motion`'dan içe aktarır; Rust'ta ön yüklemededirler. Temanın renkleriyle çizilirler. Sistemin animasyonları kapalıyken (Android'in animasyon süresi ölçeği 0 iken) her biri dinlenme duruşunda durur.

- İlerleme göstergeleri: `StripedLinearProgressIndicator`, `SegmentedLinearProgressIndicator`, `PulsingLinearProgressIndicator`, `GradientCircularProgressIndicator` ve `DotsProgressIndicator`. Her biri `progress = { … }` ile belirli, onsuz belirsizdir (Rust: `Indeterminate…`). Varsayılanları `MotionIndicatorDefaults`'tadır.
- `thumb` yuvası için `Slider` imleçleri: `SunThumb` (ışınlı bir daire: ışınların sayısı, uzunluğu ve kalınlığı; `SunRayMotion` onları döndürür, nabız gibi uzatıp kısaltır ya da ikisini birden yapar), `HaloThumb` ve `MorphThumb` (basılı tutulunca biçim değiştiren bir Material şekli). Her biri basılıyken ya da sürüklenirken büyür.
- Adımsız bir izde işaretler: `SliderDefaults.MarkedTrack(state, SliderMarks.evenly(3))`, ya da kesirlerde (`SliderMarks.at(…)`) veya değerlerde (`SliderMarks.values(…)`) işaretler. Değer yine serbestçe kayar. Compose'un kendi `SliderDefaults.Track`'i değişmez.

<!-- example: kr/material3/motion.kr -->
```kotlin
package guide.material

import dev.kompozr.motion.*
import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

// An upload: KompozR's own striped bar while it is under way, a sun for the slider's thumb, and marks at its
// quarters without holding the value to them.
@Kompozable
fun UploadScreen(sent: Float) {
    val volume = rememberSliderState(value = 40f, trackRange = 0f..100f)
    val source = remember { MutableInteractionSource() }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text("Uploading")
        StripedLinearProgressIndicator(progress = { sent }, modifier = Modifier.fillMaxWidth())
        DotsProgressIndicator()
        Slider(
            state = volume,
            onValueChange = { volume.value = it },
            interactionSource = source,
            thumb = { SunThumb(source, rayCount = 10, rayMotion = SunRayMotion.Rotate) },
            track = { SliderDefaults.MarkedTrack(it, SliderMarks.evenly(3)) },
        )
    }
}
```

Rust'ta belirsiz noktalar `IndeterminateDotsProgressIndicator()`'dır; `Slider`'ın yuvaları `Some(Rc::new(…))` alır.

<!-- example: rs/material3/motion.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

// An upload: KompozR's own striped bar while it is under way, a sun for the slider's thumb, and marks at its
// quarters without holding the value to them.
#[kompozable]
pub fn UploadScreen(sent: f32) {
    let volume = remember_slider_state(40.0, 0, 0.0..=100.0);
    let source = remember(MutableInteractionSource::new);
    Column(
        vertical_arrangement = Arrangement::spaced_by(12.dp()),
        content = {
            Text("Uploading");
            StripedLinearProgressIndicator(move || sent, modifier = Modifier.fill_max_width());
            IndeterminateDotsProgressIndicator();
            let thumb_source = source.clone();
            StateSlider(
                volume.clone(),
                {
                    let volume = volume.clone();
                    move |v| volume.set_value(v)
                },
                interaction_source = Some(source.clone()),
                thumb = Some(Rc::new(move |_| {
                    SunThumb(thumb_source.clone(), ray_count = 10, ray_motion = SunRayMotion::Rotate)
                })),
                track = Some(Rc::new(|s| SliderDefaults.MarkedTrack(s, SliderMarks.evenly(3)))),
            );
        },
    );
}
```
