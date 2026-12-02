# 10. Platform services

What an app asks of the system goes through each platform's own interfaces, written in KompozR: no windowing library in between.

## Windows, the tray and notifications

An app of several windows is Compose Desktop's: `application { }` runs it, each `Window` is a window of the system while it is in the composition, `Tray` puts an icon in the system's tray (the StatusNotifierItem on Linux, the notification area on Windows, the menu bar's extras on macOS) and sends notifications through its state.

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

`singleWindowApplication`, `rememberWindowState` (placement, position, size, kept across a hot restart), `MenuBar` (the window's menu bar), `Popup` and `Dialog`, and KompozR's own title bar where the system draws none are there too. On Android and the web the app is one window: `App::new(…).run(Content)` is the program for every platform.

## The app's identity

Each app has an id, reverse DNS (`com.example.notes`): Wayland's `app_id`, X11's `WM_CLASS`, Windows' AppUserModelID (the taskbar's grouping, notifications), the macOS log's subsystem; and the packages' names: the desktop entry with its `StartupWMClass`, macOS's bundle id, Android's application id, Flatpak's. Write it once in the app's `Cargo.toml`:

```toml
[package.metadata.kompoz]
name = "Notes"
id = "com.example.notes"
```

and give it to the app as the getting-started programs (part 1) do: `App::new("Hello").id(kompoz::app_id!())`. The macro reads that id at compile time (without one, the package's name), so the running app and its packages (part 13) say the same id, and the desktop finds the app's name and icon for its windows. At run time `FLATPAK_ID` (in a Flatpak's sandbox), then `KOMPOZ_APP_ID` (a launcher's or a test's), then the app's own id, then the program's name decide it; `kompoz::platform::system::app_id()` reads the result.

## The clipboard

`LocalClipboard` is the system's clipboard; reading and writing it suspend, as in Compose, so they run in a coroutine. Text, HTML, images and files go through each platform's formats.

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

## Drag and drop

`Modifier.dragAndDropSource` and `Modifier.dragAndDropTarget` are Compose's, between apps too: text, files and images dragged in from the system's file manager or browser, and out of the app, on Wayland, X11 (XDND), Windows (OLE), macOS and the web. `contentReceiver` takes what is dropped or pasted into a text field.

A source gives what its drag carries as the drag starts; a target says, as each drag starts, whether it wants it (here: one that may carry text), and takes what is dropped on it. `event.dragData()` reads it as Compose for desktop does: the basket below takes the fruits and text dropped from another app alike.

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

## File dialogs

FileKit's API (`kompoz-filekit`) opens the system's own dialogs: the XDG portal's file chooser on Linux, `IFileOpenDialog` on Windows, `NSOpenPanel`/`NSSavePanel` on macOS, the Storage Access Framework on Android, the browser's pickers on the web. A `PlatformFile` reads and writes what was chosen.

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

`rememberFileSaverLauncher`, `rememberDirectoryPickerLauncher`, several files at once (`FileKitMode.Multiple`) and images and videos (`FileKitType.ImageAndVideo`) are there as in FileKit.

## WebView

`kompoz-webview` is compose-webview-multiplatform's API over each platform's own engine: WPE WebKit on Linux and Android's `WebView` (both drawn into KompozR's own content), WebView2 on Windows (drawn into the content too, so other content can be drawn over it), WKWebView on macOS and an `iframe` on the web (both placed over the window: nothing is drawn over them, and they are clipped to a rectangle).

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

HTML of your own (`rememberWebViewStateWithHTMLData`), a JavaScript bridge (`WebViewJsBridge`), cookies, request interception and the page's saved state are there too.
