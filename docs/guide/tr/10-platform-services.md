# 10. Platform hizmetleri

Bir uygulamanın sistemden istedikleri her platformun kendi arayüzlerinden geçer; bunlar KompozR'da yazılmıştır, arada bir pencere kitaplığı yoktur.

## Pencereler, sistem tepsisi ve bildirimler

Çok pencereli bir uygulama Compose Desktop'takidir: `application { }` onu çalıştırır, her `Window` oluşturmada kaldıkça sistemin bir penceresidir, `Tray` sistem tepsisine bir simge koyar (Linux'ta StatusNotifierItem, Windows'ta bildirim alanı, macOS'ta menü çubuğunun ek öğeleri) ve durumu üzerinden bildirim gönderir.

<!-- example: kt/platform/windows.kt -->
```kotlin
package guide.platform

import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.painter.ColorPainter
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.*

// An app of a window and a tray icon; the window can be closed and opened again from the tray.
@Composable
fun ApplicationScope.Messenger() {
    var open by remember { mutableStateOf(true) }
    val tray = rememberTrayState()
    Tray(icon = ColorPainter(Color(0xFF6750A4)), state = tray, tooltip = "Messenger", onAction = { open = true }) {
        Item("Open", onClick = { open = true })
        Item("Quit", onClick = ::exitApplication)
    }
    if (open) {
        Window(
            onCloseRequest = { open = false },
            title = "Messenger",
            state = rememberWindowState(size = DpSize(400.dp, 300.dp)),
        ) {
            // A notification, through the tray icon's state.
            Button(onClick = { tray.sendNotification(Notification("Messenger", "A new message", Notification.Type.Info)) }) {
                Text("Notify")
            }
        }
    }
}

fun main() = application { Messenger() }
```

<!-- example: rs/platform/windows.rs -->
```rust
use kompoz::prelude::*;
use std::process::ExitCode;
use std::rc::Rc;

// An app of a window and a tray icon; the window can be closed and opened again from the tray.
#[kompozable]
pub fn Messenger(app: ApplicationScope) {
    let open = remember(|| mutable_state_of(true));
    let tray = remember_tray_state();
    Tray(
        icon = Rc::new(ColorPainter(Color(0xFF6750A4_i64))),
        state = tray.clone(),
        tooltip = Some("Messenger".to_string()),
        on_action = || open.set(true),
        menu = |menu: &MenuScope| {
            menu.Item(text = "Open".to_string(), on_click = || open.set(true));
            menu.Item(text = "Quit".to_string(), on_click = || app.exit_application());
        },
    );
    if open.get() {
        Window(
            on_close_request = || open.set(false),
            title = "Messenger".to_string(),
            state = remember_window_state(size = DpSize(400.dp(), 300.dp())),
            content = |_: &FrameWindowScope| {
                // A notification, through the tray icon's state.
                Button(
                    on_click = || {
                        tray.send_notification(Notification::new("Messenger", "A new message", NotificationType::Info))
                    },
                    content = || Text("Notify"),
                );
            },
        );
    }
}

pub fn main() -> ExitCode {
    // (a plain function's closure calling a composable: kompozable_lambda!)
    application(kompozable_lambda!(|app: &ApplicationScope| Messenger(app.clone())))
}
```

`singleWindowApplication`, `rememberWindowState` (yerleşim, konum, boyut; sıcak yeniden başlatmada korunur), `MenuBar` (pencerenin menü çubuğu), `Popup` ve `Dialog`, sistemin çizmediği yerde KompozR'ın kendi başlık çubuğu da vardır. Android'de ve webde uygulama tek penceredir: `App::new(…).run(Content)` her platform için programdır.

## Uygulamanın kimliği

Her uygulamanın ters alan adı biçiminde bir kimliği vardır (`com.example.notes`): Wayland'in `app_id`'si, X11'in `WM_CLASS`'ı, Windows'un AppUserModelID'si (görev çubuğundaki gruplama, bildirimler), macOS günlüğünün alt sistemi; ayrıca paketlerin adları: `StartupWMClass`'ıyla masaüstü girdisi, macOS'un paket kimliği, Android'in uygulama kimliği, Flatpak'inki. Onu uygulamanın `Cargo.toml`'una bir kez yazın:

```toml
[package.metadata.kompoz]
name = "Notes"
id = "com.example.notes"
```

ve uygulamaya, başlarken programlarının (1. bölüm) yaptığı gibi verin: `App::new("Hello").id(kompoz::app_id!())`. Makro bu kimliği derleme sırasında okur (yoksa paketin adını); böylece çalışan uygulama ve paketleri (13. bölüm) aynı kimliği söyler, masaüstü de uygulamanın pencereleri için adını ve simgesini bulur. Çalışırken sırasıyla `FLATPAK_ID` (bir Flatpak'in korumalı alanında), `KOMPOZ_APP_ID` (bir başlatıcınınki ya da bir sınamanınki), uygulamanın kendi kimliği ve programın adı belirler; sonucu `kompoz::platform::system::app_id()` okur.

## Pano

`LocalClipboard` sistemin panosudur; Compose'daki gibi okuması ve yazması askıya alınır (suspend), bu yüzden bir eşyordamda çalışırlar. Metin, HTML, resimler ve dosyalar her platformun biçimlerinden geçer.

<!-- example: kt/platform/clipboard.kt -->
```kotlin
package guide.platform

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import kotlinx.coroutines.launch

// The system's clipboard: its reads and writes suspend, so they run in a coroutine.
@Composable
fun ShareCode(code: String) {
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    var pasted by remember { mutableStateOf("") }
    Column {
        Button(onClick = { scope.launch { clipboard.setClipEntry(ClipEntry.withPlainText(code)) } }) { Text("Copy $code") }
        Button(onClick = { scope.launch { pasted = clipboard.getClipEntry()?.readPlainText() ?: "" } }) { Text("Paste") }
        Text("Pasted: $pasted")
    }
}
```

<!-- example: rs/platform/clipboard.rs -->
```rust
use kompoz::prelude::*;

// The system's clipboard: its reads and writes are async, so they run in a coroutine.
#[kompozable]
pub fn ShareCode(code: String) {
    let clipboard = LocalClipboard.current();
    let scope = remember_coroutine_scope();
    let pasted = remember(|| mutable_state_of(String::new()));
    Column(
        content = || {
            Button(
                on_click = || {
                    let (clipboard, code) = (clipboard.clone(), code.clone());
                    scope.launch(async move { clipboard.set_clip_entry(Some(ClipEntry::with_plain_text(code))).await });
                },
                content = || Text(format!("Copy {code}")),
            );
            Button(
                on_click = || {
                    let (clipboard, pasted) = (clipboard.clone(), pasted.clone());
                    scope.launch(async move {
                        let entry = clipboard.get_clip_entry().await;
                        pasted.set(entry.and_then(|e| e.read_plain_text()).unwrap_or_default());
                    });
                },
                content = || Text("Paste"),
            );
            Text(format!("Pasted: {}", pasted.get()));
        },
    );
}
```

## Sürükle-bırak

`Modifier.dragAndDropSource` ve `Modifier.dragAndDropTarget` Compose'unkilerdir ve uygulamalar arasında da çalışır: sistemin dosya yöneticisinden ya da tarayıcıdan sürüklenen metin, dosya ve resimler içeri, uygulamadan dışarı; Wayland'de, X11'de (XDND), Windows'ta (OLE), macOS'ta ve webde. `contentReceiver`, bir metin alanına bırakılanı ya da yapıştırılanı alır.

Bir kaynak, sürükleme başlarken sürüklenenin taşıdığını verir; bir hedef, her sürükleme başlarken onu isteyip istemediğini söyler (burada: metin taşıyabilen birini) ve üzerine bırakılanı alır. `event.dragData()` onu Compose'un masaüstündeki gibi okur: aşağıdaki sepet meyveleri de başka bir uygulamadan bırakılan metni de aynı biçimde alır.

<!-- example: kt/platform/dragdrop.kt -->
```kotlin
package guide.platform

import androidx.compose.foundation.draganddrop.dragAndDropSource
import androidx.compose.foundation.draganddrop.dragAndDropTarget
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draganddrop.*
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.unit.dp

// Fruits dragged into a basket: each fruit a source carrying its name as text, the basket a target taking text —
// from the fruits, or dropped from another app.
@Composable
fun FruitBasket() {
    var basket by remember { mutableStateOf(listOf<String>()) }
    val target = remember {
        object : DragAndDropTarget {
            override fun onDrop(event: DragAndDropEvent): Boolean {
                val data = event.dragData()
                if (data !is DragData.Text) return false
                basket = basket + data.readText()
                return true
            }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (fruit in listOf("Apple", "Pear")) {
                Text(fruit, Modifier.dragAndDropSource { _ ->
                    DragAndDropTransferData(clipEntry = ClipEntry.withPlainText(fruit))
                }.padding(8.dp))
            }
        }
        Box(
            Modifier.fillMaxWidth().height(120.dp)
                .dragAndDropTarget(shouldStartDragAndDrop = { it.hasMimeType("text/plain") }, target = target),
        ) {
            Text("Basket: ${basket.joinToString()}")
        }
    }
}
```

<!-- example: rs/platform/dragdrop.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

// The basket's target: it takes text — from the fruits, or dropped from another app.
struct Basket(MutableState<Vec<String>>);

impl DragAndDropTarget for Basket {
    fn on_drop(&self, event: &DragAndDropEvent) -> bool {
        let data = event.drag_data();
        if !matches!(data, DragData::Text { .. }) {
            return false;
        }
        self.0.update(|basket| basket.push(data.read_text()));
        true
    }
}

// Fruits dragged into a basket: each fruit a source carrying its name as text.
#[kompozable]
pub fn FruitBasket() {
    let basket = remember(|| mutable_state_of(Vec::<String>::new()));
    let target: Rc<dyn DragAndDropTarget> = remember(|| Rc::new(Basket(basket.clone())));
    Column(
        vertical_arrangement = Arrangement::spaced_by(16.dp()),
        content = || {
            Row(
                horizontal_arrangement = Arrangement::spaced_by(8.dp()),
                content = || {
                    for fruit in ["Apple", "Pear"] {
                        let carried = move |_| {
                            Some(DragAndDropTransferData {
                                clip_entry: ClipEntry::with_plain_text(fruit),
                                ..Default::default()
                            })
                        };
                        Text(fruit, modifier = Modifier.drag_and_drop_source(carried).padding(8.dp()));
                    }
                },
            );
            Box(
                modifier = Modifier
                    .fill_max_width()
                    .height(120.dp())
                    .drag_and_drop_target(|event| event.has_mime_type("text/plain"), target.clone()),
                content = || Text(format!("Basket: {}", basket.get().join(", "))),
            );
        },
    );
}
```

## Dosya pencereleri

FileKit'in API'si (`kompoz-filekit`) sistemin kendi pencerelerini açar: Linux'ta XDG portalının dosya seçicisi, Windows'ta `IFileOpenDialog`, macOS'ta `NSOpenPanel`/`NSSavePanel`, Android'de Storage Access Framework, webde tarayıcının seçicileri. Bir `PlatformFile` seçileni okur ve yazar.

<!-- example: kt/platform/files.kt -->
```kotlin
package guide.platform

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import io.github.vinceglb.filekit.dialogs.FileKitType
import io.github.vinceglb.filekit.dialogs.compose.rememberFilePickerLauncher
import io.github.vinceglb.filekit.name
import io.github.vinceglb.filekit.readString
import kotlinx.coroutines.launch

// The system's file dialog (FileKit): a launcher remembered, launched from a click, its result a PlatformFile.
@Composable
fun OpenNote() {
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf("none") }
    var text by remember { mutableStateOf("") }
    val picker = rememberFilePickerLauncher(type = FileKitType.File("txt", "md")) { file ->
        if (file != null) scope.launch {
            name = file.name
            text = file.readString()
        }
    }
    Column {
        Button(onClick = { picker.launch() }) { Text("Open a note") }
        Text("File: $name")
        Text(text)
    }
}
```

<!-- example: rs/platform/files.rs -->
```rust
use kompoz::prelude::*;

// The system's file dialog (FileKit): a launcher remembered, launched from a click, its result a PlatformFile.
#[kompozable]
pub fn OpenNote() {
    let scope = remember_coroutine_scope();
    let name = remember(|| mutable_state_of("none".to_string()));
    let text = remember(|| mutable_state_of(String::new()));
    let picker = remember_file_picker_launcher(
        r#type = FileKitType::File(["txt", "md"]),
        on_result = |file: Option<PlatformFile>| {
            if let Some(file) = file {
                let (name, text) = (name.clone(), text.clone());
                scope.launch(async move {
                    name.set(file.name());
                    text.set(file.read_string().await);
                });
            }
        },
    );
    Column(
        content = || {
            Button(on_click = || picker.launch(), content = || Text("Open a note"));
            Text(format!("File: {}", name.get()));
            Text(text.get());
        },
    );
}
```

`rememberFileSaverLauncher`, `rememberDirectoryPickerLauncher`, birden çok dosya (`FileKitMode.Multiple`), resimler ve videolar (`FileKitType.ImageAndVideo`) FileKit'teki gibi vardır.

## WebView

`kompoz-webview`, compose-webview-multiplatform'un API'sidir; her platformun kendi motoruyla çalışır: Linux'ta WPE WebKit ve Android'in `WebView`'ı (ikisi de KompozR'ın kendi içeriğine çizilir), Windows'ta WebView2 (o da içeriğe çizilir; başka içerik üstüne çizilebilir), macOS'ta WKWebView ve webde bir `iframe` (ikisi de pencerenin üstüne konur: üstlerine bir şey çizilmez ve dikdörtgen biçimde kırpılırlar).

<!-- example: kt/platform/webview.kt -->
```kotlin
package guide.platform

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import com.multiplatform.webview.web.WebView
import com.multiplatform.webview.web.rememberWebViewNavigator
import com.multiplatform.webview.web.rememberWebViewState

// A web page in the UI, by the platform's own engine; its state says what it shows.
@Composable
fun Browser() {
    val state = rememberWebViewState("https://example.org")
    val navigator = rememberWebViewNavigator()
    Column {
        Row {
            Button(onClick = { navigator.navigateBack() }, enabled = navigator.canGoBack) { Text("Back") }
            Text(state.pageTitle ?: "Loading…")
        }
        WebView(state = state, navigator = navigator, modifier = Modifier.fillMaxSize())
    }
}
```

<!-- example: rs/platform/webview.rs -->
```rust
use kompoz::prelude::*;

// A web page in the UI, by the platform's own engine; its state says what it shows.
#[kompozable]
pub fn Browser() {
    let state = remember_web_view_state("https://example.org");
    let navigator = remember_web_view_navigator();
    Column(
        content = || {
            Row(content = || {
                Button(
                    on_click = || navigator.navigate_back(),
                    enabled = navigator.can_go_back(),
                    content = || Text("Back"),
                );
                Text(state.page_title().unwrap_or_else(|| "Loading…".to_string()));
            });
            WebView(state.clone(), navigator = navigator.clone(), modifier = Modifier.fill_max_size());
        },
    );
}
```

Kendi HTML'iniz (`rememberWebViewStateWithHTMLData`), bir JavaScript köprüsü (`WebViewJsBridge`), çerezler, isteklerin yakalanması ve sayfanın kaydedilen durumu da vardır.
