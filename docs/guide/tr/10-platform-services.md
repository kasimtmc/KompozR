# 10. Platform hizmetleri

Bir uygulamanın sistemden istedikleri her platformun kendi arayüzlerinden geçer; bunlar KompozR'da yazılmıştır, arada bir pencere kitaplığı yoktur.

## Pencereler, sistem tepsisi ve bildirimler

Çok pencereli bir uygulama Compose Desktop'takidir: `application { }` onu çalıştırır, her `Window` oluşturmada kaldıkça sistemin bir penceresidir, `Tray` sistem tepsisine bir simge koyar (Linux'ta StatusNotifierItem, Windows'ta bildirim alanı, macOS'ta menü çubuğunun ek öğeleri) ve durumu üzerinden bildirim gönderir.

<!-- example: kr/platform/windows.kr -->
```kotlin
package guide.platform

import dev.kompozr.graphics.Color
import dev.kompozr.graphics.DpSize
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// An app of a window and a tray icon; the window can be closed and opened again from the tray.
@Kompozable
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
    let mut open = remember(mutable_state_of(true));
    let tray = remember_tray_state();
    Tray(
        icon = Rc::new(ColorPainter(Color(0xFF6750A4_i64))),
        state = tray.clone(),
        tooltip = Some("Messenger".to_string()),
        on_action = open = true,
        menu = |menu: &MenuScope| {
            menu.Item(text = "Open".to_string(), on_click = open = true);
            menu.Item(text = "Quit".to_string(), on_click = { app.exit_application() });
        },
    );
    if open {
        Window(
            on_close_request = open = false,
            title = "Messenger".to_string(),
            state = remember_window_state(size = DpSize(400.dp(), 300.dp())),
            content = {
                // A notification, through the tray icon's state.
                Button(
                    on_click = {
                        tray.send_notification(Notification::new("Messenger", "A new message", NotificationType::Info))
                    },
                    content = { Text("Notify") },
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

`singleWindowApplication`, `rememberWindowState` (yerleşim, konum, boyut; sıcak yeniden başlatmada korunur), `MenuBar` (pencerenin menü çubuğu), `Popup` ve `Dialog`, sistemin çizmediği yerde KompozR'ın kendi başlık çubuğu da vardır. Bir tepsi simgesinin `onAction`'ı Windows'ta, Compose Desktop'takindeki gibi çift tıklamada çalışır; `Tray(actionOnSingleClick = true)` onu orada tek tıklama yapar (çift tıklama yine tek eylemdir, simgedeki Enter de; menü sağ tıklamanın kalır). Linux'ta tek tıklama zaten eylemdir (StatusNotifierItem'ın `Activate`'i: KompozR'ın öğesi yalnızca bir menü olduğunu söylemediğinden KDE Plasma ve öteki konaklar onu sol tıklamada gönderir; menü sağ tıklamanındır), macOS'ta da tıklamalar Compose Desktop'taki gibi tektir (sol tıklama menüyü açar, sağ tıklama eylemdir; menü yoksa sol tıklama da eylemdir): parametre ikisinde de bir şey değiştirmez. Android'de ve webde uygulama tek penceredir: `App::new(…).run(Content)` her platform için programdır.

### Sıradan bir pencerenin arkasında buzlu cam

`Window(transparent = true, backdrop = …)` (ve `singleWindowApplication(backdrop = …)`, Rust'ta `single_window_application(backdrop = …)`) sistemden pencerenin arkasındakini, içeriğinin hiçbir şey çizmediği ya da yarı saydam çizdiği her yerde bulanıklaştırmasını ister: KompozR'ın kendisinindir — Compose for Desktop'ta böyle bir parametre yoktur. Pencere sistemin başlık çubuğunu ve çerçevesini korur: bulanıklık içeriğinin tamamını (istemci alanını) kaplar, çevresindeki çerçeve sistemin kendisinindir — KDE Plasma'da KWin'in süslemeleri (Wayland'ın xdg-decoration'ı, X11'in çerçevesi), Windows'un düğmeleri, yaslaması ve boyutlandırmasıyla başlık çubuğu, macOS'un başlık çubuğu. Windows 11'de malzeme, sistemin kendi uygulamalarındaki gibi başlık çubuğunun altında da sürer (DWM'nin çerçevesi istemci alanının üstüne genişletilir).

`WindowBackdrop.Blur`, bulanıklaştırabilen her platformdaki düz bulanıklıktır; `WindowBackdrop.Mica`, `Acrylic` ve `MicaAlt` Windows 11'in malzemeleridir (`Mica` uygulamanın ana penceresininki, `Acrylic` bir açılır pencerenin ya da panelinki, `MicaAlt` sekmeli bir pencereninki), `WindowBackdrop(material)` ise `WindowBackdropMaterial`'ın herhangi birini adlandırır, macOS'un NSVisualEffectView malzemeleri de aralarındadır (`Sidebar`, `HudWindow`, `Popover`, `Menu`, `Titlebar`, …). Her platform ötekileri kendisinin en yakınına eşler. Pencere `transparent` olmalıdır: opak bir pencerenin kendi arka planı onu örteceğinden arka planı bırakılır (bir kez günlüğe yazılır).

`LocalWindowBackdrop.current` içeriğe ne aldığını söyler: `isBlurred`, sistem pencerenin arkasını bulanıklaştırdıkça doğrudur; canlı izlenen bir durumdur (bileşikleyicinin bulanıklığı kapatılıp açıldıkça, Windows'un saydamlık efektleri, macOS'un Saydamlığı azalt ayarı), böylece içerik bir şey bulanıklaşmayan yerde kendi daha yoğun tonunu çizebilir. Platformun bulanıklaştıramadığı yerde pencere yalnızca saydam kalır: GNOME (Mutter), Weston ve protokolleri olmayan öteki bileşikleyiciler, Windows 10, web ve Android. Her platformun bunu nasıl yaptığı: [sınırlar](../../limits.tr.md#pencere-arka-planları).

<!-- example: kr/platform/backdrop.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.DpSize
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// Frosted glass behind a normal window: the system's title bar and frame kept, the system blurring what is behind
// the window's content (Mica on Windows 11, a blur on KDE Plasma and macOS); where it can't, a stronger tint of its
// own keeps the text readable.
@Kompozable
fun ApplicationScope.GlassNotes() {
    Window(
        onCloseRequest = ::exitApplication,
        title = "Notes",
        transparent = true,
        backdrop = WindowBackdrop.Mica,
        state = rememberWindowState(size = DpSize(480.dp, 320.dp)),
    ) {
        val blurred = LocalWindowBackdrop.current.isBlurred
        val tint = Color.White.copy(alpha = if (blurred) 0.25f else 0.9f)
        Column(Modifier.fillMaxSize().background(tint).padding(16.dp)) {
            Text("Notes")
            Text(if (blurred) "The desktop shows through, blurred" else "Just transparent here")
        }
    }
}
```

<!-- example: rs/platform/backdrop.rs -->
```rust
use kompoz::prelude::*;

// Frosted glass behind a normal window: the system's title bar and frame kept, the system blurring what is behind
// the window's content (Mica on Windows 11, a blur on KDE Plasma and macOS); where it can't, a stronger tint of its
// own keeps the text readable.
#[kompozable]
pub fn GlassNotes(app: ApplicationScope) {
    Window(
        on_close_request = { app.exit_application() },
        title = "Notes".to_string(),
        transparent = true,
        backdrop = WindowBackdrop::Mica,
        state = remember_window_state(size = DpSize(480.dp(), 320.dp())),
        content = {
            let blurred = LocalWindowBackdrop.current().is_blurred();
            let tint = Color::White.copy(alpha = if blurred { 0.25 } else { 0.9 });
            Column(
                modifier = Modifier.fill_max_size().background(tint).padding(16.dp()),
                content = {
                    Text("Notes");
                    Text(if blurred { "The desktop shows through, blurred" } else { "Just transparent here" });
                },
            );
        },
    );
}
```

Rust'taki adlar: `WindowBackdrop` (`WindowBackdrop::None`, `Blur`, `Acrylic`, `Mica`, `MicaAlt`; `WindowBackdrop(material = …)`; `.copy(material = …)`), `WindowBackdropMaterial`, `LocalWindowBackdrop` (bir `WindowBackdropInfo`: `is_blurred()`, `backdrop()`). Kendi platformunuz `Platform::set_backdrop` ile bulanıklaştırır, bunu yapıp yapmadığını `Platform::backdrop_shown` ile söyler. Çerçevesiz bir pencerenin arka planı onun şeklini izler: yuvarlak köşelerini, gölgesi için ayrılan yeri ise hiçbir zaman (sonraki bölüm). Windows'ta saydam bir pencere, hiçbir şey çizmediği yerin üstündeki tıklamaları katmanlı bir pencere gibi arkasındaki pencereye, hangi programın olursa olsun, geçirir; bunu çizilen şekillere göre anlar (yuvarlak bir kartın köşesinin dışını da; yazıları ve resimleri kutularına göre). Bir arka planın camı ise kendi tıklamalarını alır.

### Kendi görünümünde bir pencere

`Window(undecorated = true)` pencerenin sistem çerçevesi olmadan açılmasıdır: başlık çubuğunu uygulama kendisi çizer; Compose Desktop'ın `WindowDraggableArea`'sı (pencerenin `FrameWindowScope`'unda) bir alanın sürüklenince pencereyi taşımasını sağlar. KompozR'da bu alan tam bir başlık çubuğudur: çift tıklama, masaüstü başlık çubuğunda çift tıklamanın ne yapacağını nasıl söylüyorsa onu yapar (KDE'nin `kwinrc`'si, GNOME'un `action-double-click-titlebar`'ı, macOS'un Sistem Ayarları; hiçbiri bir şey söylemiyorsa ve Windows'ta pencereyi büyütür ya da eski boyutuna getirir); ikincil düğmeye basmak pencere yöneticisinin menüsünü orada açar (Wayland'ın `show_window_menu`'sü, X11'in `_GTK_SHOW_WINDOW_MENU`'sü, Windows'un sistem menüsü; macOS'ta yoktur). `resizable` olan (varsayılan budur) çerçevesiz bir pencere her pencere gibi kenarlarından boyutlandırılır: KompozR, Compose Desktop'ın `UndecoratedWindowResizer`'ı gibi kenarların içine, içeriğin üstüne 8 dp genişliğinde bir şerit koyar; her kenar ve köşe için sistemin boyutlandırma imleci gösterilir, boyutlandırmayı (yaslama ve döşemesiyle birlikte) pencere yöneticisi yapar. Şerit pencere serbestken vardır (büyütülmüş ya da tam ekranken yoktur). `Modifier.windowResizeHandle(edge)` (KompozR'a özgü) herhangi bir yerleşimi böyle bir tutamak yapar: köşede bir tutamak, içeriden çizilmiş bir çerçeve.

`Modifier.windowCaptionButton(button)` (KompozR'a özgü) uygulamanın kendi başlık çubuğundaki bir düğmeyi işaretler: Windows'ta yeri sisteme başlık çubuğunun küçültme, büyütme ya da kapatma düğmesi olarak bildirilir; böylece işaretçi uygulamanın Büyüt düğmesinin üstünde durunca Windows 11 yaslama düzenlerini gösterir. Düğmenin üstüne gelme, basma ve tıklama yine uygulamanındır. Başka platformlarda bir şey değiştirmez.

Saydam ve çerçevesiz bir pencerede `cornerRadius` köşeleri yuvarlar, `shadow` (Compose'un `Modifier.dropShadow`'daki `Shadow`'u) çevresine gölge koyar; ikisi de KompozR'a özgüdür ve pencere açılırken okunur. Gölge pencerenin dışındadır: Wayland'da ve X11'de KompozR pencerenin çevresinde gölgeye yer ayırır ve bileşiğe pencerenin geometrisini bu yer olmadan bildirir (`xdg_surface.set_window_geometry`, `_GTK_FRAME_EXTENTS`); böylece masaüstü pencerenin kendisini yerleştirir, yaslar ve döşer. Windows'ta bu yer pencerenin kendisinindir ve işaretçiyi geçirir. Girdi yuvarlak köşeleri izler: gölgeye ya da bir köşenin dışına yapılan tıklama arkadaki pencereye gider (Wayland'ın girdi bölgesi, X11'in girdi şekli, Windows'ta işaretçinin geçirilmesi). Boyutlandırma şeridi ise yerel pencereler kenarlarının hemen dışından boyutlandırıldığı gibi gölgenin 8 dp içine uzanır. macOS pencerenin gölgesini, pencerenin çizdiğinden (yuvarlak köşeleri de dahil) kendisi çizer: orada `shadow` gölgeyi yalnızca açar ya da kapatır. Büyütülmüş ya da tam ekran pencerenin gölge yeri, gölgesi yoktur, köşeleri düzdür. `shadow` verilmezse gölge yoktur. Opak ve çerçevesiz bir pencerede `cornerRadius`, Windows 11'den onun yuvarlak köşelerini (ve gölgesini) ister; yarıçap sistemin yarıçapıdır.

Hepsini tek bir yarıçap biçimlendirir: içeriğin kırpılması, gölge, girdi ve arka planın bulanık bölgesi (Windows'ta DWM'nin köşeleri de) pencerenin `cornerRadius`'unu izler; pencere büyütülmüş ya da tam ekranken köşeler düzdür. Gölge yalnızca pencerenin dışına çizilir (`Modifier.dropShadowOutside`, KompozR'a özgü, CSS'in `box-shadow`'u gibi); böylece yarı saydam içeriği ya da camı hiçbir zaman koyulaştırmaz. Arka planı olan bir pencerede bulanık bölge, gölgenin yerinin içindeki pencerenin kendisidir; arka planı bütün pencereyi dolduran Windows 11'de, arka planla açılan bir pencerenin KompozR'ın ayırdığı yer yerine DWM'nin kendi gölgesi ve yuvarlak köşeleri olur.

`frameStyle` (KompozR'a özgü) bunların hepsini tek bir değer olarak verir: `WindowFrameStyle(cornerRadius = 12.dp, shadow = WindowFrameStyle.defaultShadow(), backdrop = WindowBackdrop.None, resizeBand = true)` köşeleri yuvarlar, pencerenin çevresine yumuşak bir gölge koyar (16 dp, biraz aşağıda), arka planını belirler ve KompozR'ın boyutlandırma şeridini tutar (şerit olmadan pencereyi yalnızca uygulamanın kendi `Modifier.windowResizeHandle`'ları boyutlandırır). Verdiği her parça kendi parametresinin (`cornerRadius`, `shadow`, `backdrop`) üstüne geçer; vermediği bir parça (`null` bir `shadow`, 0 yarıçap, arka plan yok) parametreninkidir. Varsayılan olan `WindowFrameStyle.None` hiçbir şey vermez; sıradan bir pencere değişmez. Uygulamanın kendi görünümünde, cam bir pencere:

<!-- example: kr/platform/glass_window.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.DpSize
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A glass window of the app's own look: no system frame; its corners rounded, a soft shadow round it and the blur
// behind it as one frame style (one radius for all of them); its own title bar dragging it; resized from its edges.
@Kompozable
fun ApplicationScope.GlassWindow() {
    Window(
        onCloseRequest = ::exitApplication,
        title = "Glass",
        undecorated = true,
        transparent = true,
        frameStyle = WindowFrameStyle(cornerRadius = 14.dp, backdrop = WindowBackdrop.Blur),
        state = rememberWindowState(size = DpSize(420.dp, 280.dp)),
    ) {
        val blurred = LocalWindowBackdrop.current.isBlurred
        Column(Modifier.fillMaxSize().background(Color.White.copy(alpha = if (blurred) 0.3f else 0.9f))) {
            WindowDraggableArea(Modifier.fillMaxWidth().height(36.dp)) {
                Text("Glass", Modifier.padding(start = 12.dp, top = 8.dp))
            }
            Text("Content", Modifier.padding(12.dp))
        }
    }
}
```

<!-- example: rs/platform/glass_window.rs -->
```rust
use kompoz::prelude::*;

// A glass window of the app's own look: no system frame; its corners rounded, a soft shadow round it and the blur
// behind it as one frame style (one radius for all of them); its own title bar dragging it; resized from its edges.
#[kompozable]
pub fn GlassWindow(app: ApplicationScope) {
    Window(
        on_close_request = { app.exit_application() },
        title = "Glass".to_string(),
        undecorated = true,
        transparent = true,
        frame_style = WindowFrameStyle(corner_radius = 14.dp(), backdrop = WindowBackdrop::Blur),
        state = remember_window_state(size = DpSize(420.dp(), 280.dp())),
        content = |scope: &FrameWindowScope| {
            let blurred = LocalWindowBackdrop.current().is_blurred();
            Column(
                modifier =
                    Modifier.fill_max_size().background(Color::White.copy(alpha = if blurred { 0.3 } else { 0.9 })),
                content = || {
                    scope.WindowDraggableArea(
                        modifier = Modifier.fill_max_width().height(36.dp()),
                        content = || Text("Glass", modifier = Modifier.padding_sides(start = 12.dp(), top = 8.dp())),
                    );
                    Text("Content", modifier = Modifier.padding(12.dp()));
                },
            );
        },
    );
}
```

Kendi başlık çubuğu ve yuvarlak köşeleriyle, parçaları tek tek parametreler olarak verilmiş pencere:

<!-- example: kr/platform/title_bar.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.DpSize
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A window of its own look: no system frame, its corners rounded and a soft shadow round it (KompozR's own), its
// own title bar; resized from its edges as any window (the band inside them is KompozR's).
@Kompozable
fun ApplicationScope.Studio() {
    val state = rememberWindowState(size = DpSize(640.dp, 420.dp))
    Window(
        onCloseRequest = ::exitApplication,
        title = "Studio",
        undecorated = true,
        transparent = true,
        cornerRadius = 12.dp,
        shadow = Shadow(radius = 16.dp, alpha = 0.35f),
        state = state,
    ) {
        Column(Modifier.fillMaxSize().background(Color.White)) {
            TitleBar(state, onClose = ::exitApplication)
            Text("Content", Modifier.padding(16.dp))
        }
    }
}

// The title bar: dragged, double-clicked (maximized, or what the desktop says) and right-clicked (the window's menu)
// as the system's; its buttons the app's, told to Windows as its own (Maximize: Windows 11's snap layouts).
@Kompozable
fun FrameWindowScope.TitleBar(state: WindowState, onClose: () -> Unit) {
    WindowDraggableArea(Modifier.fillMaxWidth().height(40.dp).background(Color(0xFFF3EDF7))) {
        Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
            Text("Studio", Modifier.padding(start = 12.dp).weight(1f))
            TextButton(
                onClick = { state.isMinimized = true },
                modifier = Modifier.windowCaptionButton(WindowButton.Minimize),
            ) { Text("–") }
            TextButton(
                onClick = {
                    state.placement = if (state.placement == WindowPlacement.Maximized) {
                        WindowPlacement.Floating
                    } else {
                        WindowPlacement.Maximized
                    }
                },
                modifier = Modifier.windowCaptionButton(WindowButton.Maximize),
            ) { Text("□") }
            TextButton(onClick = onClose, modifier = Modifier.windowCaptionButton(WindowButton.Close)) { Text("×") }
        }
    }
}

fun studioMain() = application { Studio() }
```

<!-- example: rs/platform/title_bar.rs -->
```rust
use kompoz::prelude::*;
use std::process::ExitCode;
use std::rc::Rc;

// A window of its own look: no system frame, its corners rounded and a soft shadow round it (KompozR's own), its
// own title bar; resized from its edges as any window (the band inside them is KompozR's).
#[kompozable]
pub fn Studio(app: ApplicationScope) {
    let state = remember_window_state(size = DpSize(640.dp(), 420.dp()));
    let close: Rc<dyn Fn()> = Rc::new(move || app.exit_application());
    Window(
        on_close_request = { close() },
        title = "Studio".to_string(),
        undecorated = true,
        transparent = true,
        corner_radius = 12.dp(),
        shadow = Some(ShapeShadow(16.dp(), alpha = 0.35)),
        state = state.clone(),
        content = move |scope: &FrameWindowScope| {
            Column(
                modifier = Modifier.fill_max_size().background(Color::White),
                content = || {
                    TitleBar(scope.clone(), state.clone(), close.clone());
                    Text("Content", modifier = Modifier.padding(16.dp()));
                },
            );
        },
    );
}

// The title bar: dragged, double-clicked (maximized, or what the desktop says) and right-clicked (the window's menu)
// as the system's; its buttons the app's, told to Windows as its own (Maximize: Windows 11's snap layouts).
#[kompozable]
pub fn TitleBar(scope: FrameWindowScope, state: WindowState, close: Rc<dyn Fn()>) {
    scope.WindowDraggableArea(
        modifier = Modifier.fill_max_width().height(40.dp()).background(Color(0xFFF3EDF7_i64)),
        content = || {
            Row(
                modifier = Modifier.fill_max_size(),
                vertical_alignment = Alignment::CenterVertically,
                content = || {
                    Text("Studio", modifier = Modifier.padding_sides(start = 12.dp()).weight(1.0));
                    let minimize = state.clone();
                    TextButton(
                        on_click = move || minimize.set_is_minimized(true),
                        modifier = Modifier.window_caption_button(WindowButton::Minimize),
                        content = || Text("–"),
                    );
                    let maximize = state.clone();
                    TextButton(
                        on_click = move || {
                            maximize.set_placement(match maximize.placement() {
                                WindowPlacement::Maximized => WindowPlacement::Floating,
                                _ => WindowPlacement::Maximized,
                            })
                        },
                        modifier = Modifier.window_caption_button(WindowButton::Maximize),
                        content = || Text("□"),
                    );
                    let close = close.clone();
                    TextButton(
                        on_click = move || close(),
                        modifier = Modifier.window_caption_button(WindowButton::Close),
                        content = || Text("×"),
                    );
                },
            );
        },
    );
}

pub fn main() -> ExitCode {
    application(kompozable_lambda!(|app: &ApplicationScope| Studio(app.clone())))
}
```

### Masaüstünün istediği kendi çerçeve: Yurt

Bazı masaüstleri her uygulamanın kendi çerçevesini çizmesini ister, böylece bütün pencereler aynı görünür: Yurt masaüstü böyledir. `Window(ownFrame = true)` (KompozR'ın kendi) bu çerçeveyi tek satırla ister; çerçeve yalnızca oturum istediğinde çizilir: `XDG_CURRENT_DESKTOP` (`:` ile ayrılmış bir liste) `Yurt` adını taşıdığında ya da denemek için `KOMPOZ_OWN_FRAME=1` onu zorladığında (`KOMPOZ_OWN_FRAME=0` Yurt'ta da kapatır). Başka her yerde pencere tam olarak öbür parametrelerinin dediğidir, sistemin çerçevesi ve başlık çubuğu da dahil; karar başka hiçbir şeye bakmaz (compositor'ın pencereyi süsleyip süslemeyeceğine de: çerçevesiz pencere başlık istemediği için iki başlık hiç görünmez). Çerçeve window-frame kütüphanesinindir (`kompoz`'un `window-frame` özelliği): onu eklemeyen uygulama ondan hiçbir şey taşımaz, `Window(ownFrame = true)` öbür parametrelerinin dediği çerçeveyi korur (masaüstü çerçeve istediğinde standart hata bunu bir kez söyler).

Çerçeve çizilirken pencere çerçevesiz ve saydamdır, köşeleri 12 dp yuvarlanır ve çevresinde yumuşak bir gölge olur (kendi `cornerRadius`, `shadow` ya da `frameStyle` bir değer veriyorsa onunki), `backdrop`'u korunur, kenarında ince açık bir çizgi vardır (camın kenarı: şeridin içerik renginin açık bir tonu, köşeleri izler); büyütülünce köşeleri kare olur, gölgesi ve kenar çizgisi kalkar, tam ekranda şeridi gizlenir. Kenarları onu her çerçevesiz pencere gibi yeniden boyutlandırır. KompozR tepesine 40 dp yüksekliğinde bir başlık şeridi çizer, içerik onun altından başlar: ad ve simge yoktur, yalnızca sonunda Küçült, Büyüt (büyütülmüşken Geri al) ve Kapat durur; ince çizgili simgeler şeridin içerik rengiyle boyanır: uygulamanın temasınınki (penceresinin en dıştaki `MaterialTheme`'i çerçeveye `onSurface` ve `surface` renklerini bildirir; uygulamanın kendi teması bunu `WindowFrameTheme(contentColor, background)` ile yapar), hiçbir tema bildirmiyorsa sistem temasınınki. Uygulama `ownFrame = true` dışında hiçbir şeyi değiştirmez. Şerit pencerenin camının parçasıdır: kendi rengi ve ayracı yoktur, yalnızca dikkatle bakınca seçilen çok hafif bir gölgesi vardır (açık temada camın üstünde siyahın %4'ü, koyu temada %10'u). İmlecin üstünde durduğu düğmede içerik renginin hafif bir katmanı çıkar (Kapat'ta yumuşak bir kırmızı); pencere etkin değilken düğmeler soluklaşır. Şeridin boş yerinden sürüklemek pencereyi taşır, çift tıklamak büyütür ya da eski boyuna döndürür (masaüstü başlık çubuğuna çift tıklamaya ne diyorsa o), ikincil düğme compositor'ın pencere menüsünü açar (Wayland'in `xdg_toplevel.show_window_menu`'sü; olmayan yerde hiçbir şey). Küçült ve Büyüt yalnızca pencere yöneticisi onları yapıyorsa (compositor gönderdiğinde Wayland'in `xdg_toplevel.wm_capabilities`'i) ve pencere onları çıkarmıyorsa (`minimizable`, `maximizable`: bir diyaloğun yalnızca Kapat'ı, aşağıda) görünür. Kapat, sistemin Kapat'ı gibi pencerenin `onCloseRequest`'ini çağırır: penceresi kapanınca tepside çalışmayı sürdüren bir uygulama yine sürdürür. Şeridin düğmeleri klavye odağını hiç almaz; ekran okuyucular onları adlarıyla, uygulamanın dilinde düğme olarak görür.

`WindowTitleBar(modifier, contentColor, tint, content)` (window-frame kütüphanesinin, KompozR'ın kendi) bu şerittir. İçerik onu tepesine koyarsa pencerenin şeridi odur ve KompozR içeriğin üstüne kendininkini çizmez: `contentColor` bir renk veriyorsa o renkte (belirtilmezse KompozR'ın kendi şeridindeki gibi uygulamanın temasınınki; pencerenin kenar çizgisi de onu izler), gölgesi `tint` (belirtilmezse `WindowTitleBarDefaults.tint(contentColor)`: `LightTint` ya da `DarkTint`), `content` de şeridin başından başlar: bir sekme satırı, uygulamanın kendi boşluğunun koyduğu yerden (Raf'ın sekmeleri ana alanla aynı hizadan başlar, kenar çubuğunun üstü boş cam kalır); öğelerinin arasındaki boşluklar yine pencereyi taşır. `content` yoksa şerit boş camdır. Pencerenin kendi çerçevesi yokken hiçbir şey çizmez; aynı içerik her yerde çalışır. `LocalWindowFrame.current` içeriğe ne olduğunu söyler: `isActive`, `isTitleBarShown`, `titleBarHeight` (40 dp; gösterilmezken 0), `isMaximized`, `canMinimize`, `canMaximize`, `isTitleBarPlacedByContent`.

Camın üstüne kendi zeminini (yarı saydam bir yüzey, bir geçiş) yalnızca içeriğinin altına seren bir uygulamada KompozR'ın kendi şeridi o zeminin dışında kalır: şerit çıplak camdır, bu yüzden altındaki içerikten daha açık (ya da daha koyu) görünür. Böyle bir uygulama `WindowTitleBar()`'ı zemini seren kutunun en üstüne, onun içine koyar: şerit o zaman içeriğin zeminini paylaşır ve pencere tek bir yüzey gibi görünür. Zemini pencerenin `background`'u olan (ya da hiç zemin sermeyen) bir uygulamanın yapacağı bir şey yoktur.

<!-- example: kr/platform/own_frame.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.graphics.DpSize
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*
import dev.kompozr.window.frame.*

// A player whose window draws its own frame where the desktop asks for it (Yurt), the system's elsewhere: one line;
// KompozR's title bar above the content, in the colors of the app's theme (nothing else to do).
@Kompozable
fun ApplicationScope.Player() {
    Window(
        onCloseRequest = ::exitApplication,
        title = "Player",
        transparent = true,
        backdrop = WindowBackdrop.Blur,
        ownFrame = true,
    ) {
        MaterialTheme(colorScheme = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme()) {
            Text("Now playing", Modifier.padding(16.dp))
        }
    }
}

// A file manager placing the bar itself, in its theme: its tabs in the bar, lined up with its main area (the glass
// above its side bar left empty), its panels below the bar; where the window has no frame of its own (outside Yurt)
// the bar is nothing and the tabs stay above the content.
@Kompozable
fun ApplicationScope.Files() {
    Window(
        onCloseRequest = ::exitApplication,
        title = "Files",
        transparent = true,
        backdrop = WindowBackdrop.Blur,
        ownFrame = true,
        state = rememberWindowState(size = DpSize(800.dp, 560.dp)),
    ) {
        MaterialTheme {
            val frame = LocalWindowFrame.current
            var selected by remember { mutableStateOf(0) }
            val tabs: @Kompozable () -> Unit = {
                Row(Modifier.padding(start = 200.dp)) {
                    listOf("Home", "Downloads").forEachIndexed { i, name ->
                        FilterChip(selected = i == selected, onClick = { selected = i }, label = { Text(name) })
                    }
                }
            }
            val panel = MaterialTheme.colorScheme.surface.copy(alpha = 0.6f)
            Column(Modifier.fillMaxSize()) {
                WindowTitleBar(content = tabs)
                if (!frame.isTitleBarShown) tabs()
                Row(Modifier.fillMaxSize().padding(8.dp)) {
                    Box(Modifier.width(192.dp).fillMaxHeight().background(panel, RoundedCornerShape(12.dp)))
                    Box(Modifier.padding(start = 8.dp).fillMaxSize().background(panel, RoundedCornerShape(12.dp))) {
                        Text(if (selected == 0) "Home" else "Downloads", Modifier.padding(16.dp))
                    }
                }
            }
        }
    }
}
```

<!-- example: rs/platform/own_frame.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

// A player whose window draws its own frame where the desktop asks for it (Yurt), the system's elsewhere: one line;
// KompozR's title bar above the content, in the colors of the app's theme (nothing else to do).
#[kompozable]
pub fn Player(app: ApplicationScope) {
    Window(
        on_close_request = { app.exit_application() },
        title = "Player".to_string(),
        transparent = true,
        backdrop = WindowBackdrop::Blur,
        own_frame = true,
        content = |_: &FrameWindowScope| {
            let scheme = if is_system_in_dark_theme() { dark_color_scheme() } else { light_color_scheme() };
            MaterialTheme(
                color_scheme = scheme,
                content = || Text("Now playing", modifier = Modifier.padding(16.dp())),
            );
        },
    );
}

// A file manager placing the bar itself, in its theme: its tabs in the bar, lined up with its main area (the glass
// above its side bar left empty), its panels below the bar; where the window has no frame of its own (outside Yurt)
// the bar is nothing and the tabs stay above the content.
#[kompozable]
pub fn Files(app: ApplicationScope) {
    Window(
        on_close_request = { app.exit_application() },
        title = "Files".to_string(),
        transparent = true,
        backdrop = WindowBackdrop::Blur,
        own_frame = true,
        state = remember_window_state(size = DpSize(800.dp(), 560.dp())),
        content = |_: &FrameWindowScope| MaterialTheme(content = || FilesContent()),
    );
}

#[kompozable]
fn FilesContent() {
    let frame = LocalWindowFrame.current();
    let selected = remember(|| mutable_state_of(0usize));
    let tabs: Rc<dyn Fn()> = {
        let selected = selected.clone();
        Rc::new(move || {
            let selected = selected.clone();
            kompozable_block!({
                let selected = selected.clone();
                Row(
                    modifier = Modifier.padding_sides(start = 200.dp()),
                    content = move || {
                        for (i, name) in ["Home", "Downloads"].into_iter().enumerate() {
                            let on = selected.clone();
                            FilterChip(
                                selected = selected.get() == i,
                                on_click = move || on.set(i),
                                label = move || Text(name),
                            );
                        }
                    },
                );
            });
        })
    };
    let colors = MaterialTheme::color_scheme();
    let panel = colors.surface.copy(alpha = 0.6);
    Column(
        modifier = Modifier.fill_max_size(),
        content = move || {
            WindowTitleBar(content = Some(tabs.clone()));
            if !frame.is_title_bar_shown() {
                tabs();
            }
            let selected = selected.clone();
            Row(
                modifier = Modifier.fill_max_size().padding(8.dp()),
                content = move || {
                    let round = RoundedCornerShape(12.dp());
                    Box(modifier = Modifier.width(192.dp()).fill_max_height().background_with(panel, round.clone()));
                    let selected = selected.clone();
                    Box(
                        modifier = Modifier.padding_sides(start = 8.dp()).fill_max_size().background_with(panel, round),
                        content = move || {
                            let page = if selected.get() == 0 { "Home" } else { "Downloads" };
                            Text(page, modifier = Modifier.padding(16.dp()));
                        },
                    );
                },
            );
        },
    );
}
```

Rust'taki adlar: `Window(own_frame = true)`, `WindowTitleBar(modifier, content_color, tint, content: Option<Rc<dyn Fn()>>)`, `WindowTitleBarDefaults` (`Height`, `LightTint`, `DarkTint`, `tint(content_color)`, `edge_color(content_color)`), `LocalWindowFrame` (bir `WindowFrameInfo`: `is_active()`, `is_title_bar_shown()`, `title_bar_height()`, `is_maximized()`, `can_minimize()`, `can_maximize()`, `is_title_bar_placed_by_content()`), `own_frame_wanted(force, desktops)` (ortamın değerlerine göre karar), `OWN_FRAME_ENV`. `WindowProperties::own_frame` pencerenin çerçeveyi çizip çizmediğini söyler. Kendi platformunu yazan, pencere yöneticisinin hangi düğmeleri yaptığını `Platform::window_capabilities` ile bildirir. Kütüphane `kompoz::window_frame`'dir (`kompoz-window-frame` paketi; adları prelude'da); `examples/window-frame` örneği iki biçimi de gösterir (`KOMPOZ_OWN_FRAME=1 cargo run -p window-frame`). Her platformun ne yaptığı docs/limits.tr.md'dedir.

### Masaüstünün kendi ayarları: Yurt'un koyu teması ve duvar kâğıdı renkleri

Çoğu masaüstünde bir uygulama kendi tema ayarını (açık, koyu, sistemin) ve kendi "duvar kâğıdının renklerini kullan" ayarını sunar. Yurt masaüstünde ikisi de sistemin ayarlarıdır, her uygulama için aynıdır ve onları Yurt'un Kilim'i (duvar kâğıdını çizen program) tutar: uygulama orada kendi ayarlarını gizler ve sistemin ayarına uyar. İki küçük sorgu bunun nerede böyle olduğunu söyler (KompozR'ın kendisinin; Yurt böyle ilk masaüstüdür):

- `isDarkThemeSystemSetting()` (kompoz-ui'nin `is_dark_theme_system_setting`'i, prelude'da): Yurt'ta doğru (`XDG_CURRENT_DESKTOP`, `:` ile ayrılmış bir liste, Linux'un Wayland ya da X11 platformu başlarken `Yurt` adını taşıyorsa); başka Linux masaüstlerinde, Windows'ta, macOS'ta, Android'de, web'de ve başsız platformda yanlış. Temanın kendisi yine `isSystemInDarkTheme()` ile gelir (Yurt'ta ayarlar portalının renk düzeninden; onu Kilim yazar).
- `isWallpaperColorSystemSetting()` (wallpaper-color-scheme kütüphanesinin `is_wallpaper_color_system_setting`'i): duvar kâğıdının renkleri için aynısı.

```kotlin
@Composable
fun AppearanceSettings(settings: Settings) {
    if (!isDarkThemeSystemSetting()) ThemeChoice(settings)            // açık, koyu, sistemin
    if (!isWallpaperColorSystemSetting()) WallpaperColorSwitch(settings)
}
```

Yurt'ta duvar kâğıdının paleti, her uygulama için aynı, Kilim'inkidir: Kilim bir KompozR uygulamasıdır, paleti bu kütüphaneyle çıkarır ve bir dosyaya yazar, `~/.config/yurt/kilim-palet.toml` (`$XDG_CONFIG_HOME` ayarlıysa onun altında; `yurtPaletteFile()`, Rust'ta `linux::yurt_palette_file()`); Yurt'ta kütüphane öbür her uygulamada duvar kâğıdını çözmek yerine bu dosyayı okur (Kilim yeniden yazdıkça da izler; dosya silinince palet yoktur). Dosya paletin nereden geldiğini de söyler: `PaletteSource.Wallpaper` (duvar kâğıdının renkleri), `PaletteSource.Default` (KompozR'ın varsayılanı, Google mavisininki; duvar kâğıdının renkleri kapalı) ya da `PaletteSource.Chosen(color)` (kullanıcının seçtiği bir rengin paleti). `wallpaperPaletteSource()` onu `LocalWallpaperTonalPalette`'in yanında okur (değiştikçe yeniden oluşturulur); başka yerlerde palet olan her yerde `Wallpaper`'dır. Yurt camını paletle yalnızca palet duvar kâğıdınınken renklendirir.

Kilim'in tarafı, Rust'ta:

```rust
use kompoz_graphics::Color;
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_graphics::material_color::wallpaper::GOOGLE_BLUE;
use kompoz_wallpaper_color_scheme::linux::yurt_palette_file;
use kompoz_wallpaper_color_scheme::palette::{PaletteSource, WallpaperPalette, palette_of, write_palette_file};

fn write_palette(picture: &str, wallpaper_colors_on: bool, chosen: Option<Color>) -> std::io::Result<()> {
    // KompozR'ın varsayılan paleti: Google mavisininki (Android'in ve bu kütüphanenin, duvar kâğıdının rengi olmadığında yaptığı).
    let default = || WallpaperPalette {
        palette: DynamicTonalPalette::from_seed(Color::from_argb(GOOGLE_BLUE)),
        source: PaletteSource::Default,
    };
    let palette = match (wallpaper_colors_on, chosen) {
        (true, _) => palette_of(picture)
            .map(|palette| WallpaperPalette { palette, source: PaletteSource::Wallpaper })
            .unwrap_or_else(default),
        (false, Some(color)) => {
            WallpaperPalette { palette: DynamicTonalPalette::from_seed(color), source: PaletteSource::Chosen(color) }
        }
        (false, None) => default(),
    };
    // Bütün olarak yazılır (yanına yazılan bir dosya üstüne taşınır): okuyan hiçbir zaman yarısını görmez.
    write_palette_file(&yurt_palette_file().to_string_lossy(), Some(&palette))
}
```

Dosya, sürümü olan küçük bir TOML'dur; her ana rengin 13 tonu 100'den 0'a yazılır, okunan palet de yazılanın tam kendisidir:

```toml
# The wallpaper's palette (kompoz-wallpaper-color-scheme): each key color's 13 tones, tone 100 to tone 0.
version = 1
source = "chosen"
chosen = "#FF2E7D32"
accent1 = ["#FFFFFFFF", …, "#FF000000"]
accent2 = [ … ]
accent3 = [ … ]
neutral1 = [ … ]
neutral2 = [ … ]
```

`source` `"wallpaper"`, `"default"` ya da `"chosen"`'dır (`chosen` ile). Kilim her zaman bir palet yazar; dosya yine de palet olmadığını söyleyebilir (yalnızca sürüm: `write_palette_file(path, None)`), ayrıca olmayan, okunamayan, başka sürümden ya da bu biçimde olmayan bir dosya da palet yok demektir. Biçimin adları: `palette::palette_file_text`, `palette_from_file_text`, `write_palette_file`, `read_palette_file`, `PALETTE_FILE_VERSION`; `WallpaperPalette { palette, source }`, `current_wallpaper_palette()`.

### Başka bir uygulamanın penceresi üstünde diyaloglar: masaüstü portalı

Bir masaüstü portalının arka ucu (bir Linux masaüstünün her uygulama için gösterdiği dosya seçici), diyaloglarını isteyen uygulamanın penceresinin üstünde, o pencerenin çocuğu olarak açar: dizgici diyaloğu onun üstünde tutar ve ortasına koyar. Portal bu pencereyi arka uca bir dizge olarak, `parent_window` olarak verir; `ForeignParent.parse(handle)` (KompozR'ın kendi adı) onu okur, `Window(foreignParent = …)` da pencereyi onun çocuğu olarak açar: Wayland'de `wayland:<handle>` xdg-foreign ile (`zxdg_importer_v2`) içe alınır ve pencere ilk görünmeden önce onun ebeveyni yapılır; X11'de `x11:<onaltılık kimlik>` pencerenin `WM_TRANSIENT_FOR`'u olur. Bunun hiçbir parçası hata vermez: boş ya da bozuk bir dizge ebeveyn değildir (`parse` `null` verir); ebeveynin alınamadığı yerde (başka bir pencere sisteminin tutamacı, içe alıcısı olmayan bir dizgici, onun tanımadığı ya da penceresi gitmiş bir tutamaç) pencere ebeveynsiz açılır, standart hata nedenini bir kez söyler. Windows'ta, macOS'ta, Android'de ve web'de bu parametre hiçbir şey yapmaz (docs/limits.tr.md). Onu vermeyen uygulama bunun için hiçbir şey ödemez.

Böyle bir diyaloğun yalnızca Kapat düğmesi vardır: `Window(minimizable = false, maximizable = false)` (KompozR'ın kendi adları) Küçült ile Büyüt'ü başlık çubuğundan, nerede çizilirse çizilsin, çıkarır: KompozR'ın kendi çerçevesi (Yurt'unki, `WindowTitleBar`) ve dizgicinin çizmediği yerde KompozR'ın kendi başlık çubuğu yalnızca Kapat'ı gösterir; X11'in pencere yöneticisine Motif ipuçlarıyla söylenir; Windows düğmeleri (ve sistem menüsünün öğelerini) kaldırır; macOS pencereyi simge durumuna küçültülemez yapar, yakınlaştırma düğmesini devre dışı bırakır. Başlık çubuğuna çift tıklamak o zaman hiçbir şeyi büyütmez, kullanıcının başka bir küçültmesi ya da büyütmesi de (uygulamanın kendi `WindowState.placement`'ı yine yapar).

Arka ucun kendi penceresi yoktur; istekler geldikçe diyalog açıp kapatır: kompozisyondaki her `Window` bir penceredir, Compose Desktop'takiler gibi; kapatılan çıkarılır. `application { }` Compose Desktop'taki gibi biter: hiçbir pencere açık değilken ve hiçbir efektin eşyordamı çalışmıyorken. Böylece arka ucun istekleri okuyan `LaunchedEffect`'i, açık diyalog yokken de onu çalışır tutar; `exitApplication()` ne açık olursa olsun onu bitirir.

<!-- example: kr/platform/portal_dialogs.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.consumeEach
import dev.kompozr.graphics.DpSize
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A desktop portal's file chooser: no window of its own; each request (the parent_window the portal hands it) opens a
// dialog over the window of the app that asked, Close alone in its title bar, gone once closed. The effect reading
// the requests keeps the application running while no dialog is open.
@Kompozable
fun FileChooserPortal(requests: Channel<String>) {
    val dialogs = remember { mutableStateListOf<String>() }
    LaunchedEffect(Unit) {
        requests.consumeEach { parent -> dialogs.add(parent) }
    }
    // (one dialog for each window that asks)
    for (parent in dialogs) {
        key(parent) {
            Window(
                onCloseRequest = { dialogs.remove(parent) },
                title = "Open a file",
                state = rememberWindowState(size = DpSize(640.dp, 420.dp)),
                minimizable = false,
                maximizable = false,
                foreignParent = ForeignParent.parse(parent),
            ) {
                Text("Files")
            }
        }
    }
}
```

<!-- example: rs/platform/portal_dialogs.rs -->
```rust
use kompoz::prelude::*;

// A desktop portal's file chooser: no window of its own; each request (the parent_window the portal hands it) opens a
// dialog over the window of the app that asked, Close alone in its title bar, gone once closed. The effect reading
// the requests keeps the application running while no dialog is open.
#[kompozable]
pub fn FileChooserPortal(requests: Channel<String>) {
    let dialogs = remember(mutable_state_list_of(Vec::<String>::new()));
    let opened = dialogs.clone();
    LaunchedEffect((), async move {
        requests.consume_each(|parent| opened.add(parent)).await;
    });
    // (one dialog for each window that asks)
    for parent in dialogs.to_vec() {
        let dialogs = dialogs.clone();
        key(&parent.clone(), move || {
            let (dialogs, closed) = (dialogs.clone(), parent.clone());
            Window(
                on_close_request = move || dialogs.retain(|p| *p != closed),
                title = "Open a file".to_string(),
                state = remember_window_state(size = DpSize(640.dp(), 420.dp())),
                minimizable = false,
                maximizable = false,
                foreign_parent = ForeignParent::parse(&parent),
                content = |_: &FrameWindowScope| Text("Files"),
            );
        });
    }
}
```

Rust'taki adlar: `ForeignParent` (`ForeignParent::Wayland(handle)`, `ForeignParent::X11(id)`; `ForeignParent::parse(&str) -> Option<ForeignParent>`, okunduğu gibi yazan `handle()` ve `Display`), `Window(foreign_parent, minimizable, maximizable)`, `WindowProperties::{foreign_parent, minimizable, maximizable}`. Kendi platformunu yazan bunları `WindowSpec`'in aynı adlı alanları, `Platform::set_foreign_parent` ve `Platform::set_window_buttons` ile izler. `PlatformCallbacks::portal_parent_window` öbür yüzdür: bir pencerenin kendi tutamacı, bir uygulamanın portala verdiği. Her platformun ne yaptığı docs/limits.tr.md'dedir.

## Katman pencereleri: paneller ve başlatıcılar

`Window(layer = WindowLayer(…))` bir pencereyi masaüstünün bir katmanı yapar: ekranın bir kenarında bir panel, ortasında bir başlatıcı ya da bir yer paylaşımı (overlay). Başlık çubuğu ve görev çubuğu düğmesi yoktur; platform onu `anchor`'ın dediği yere koyar, `level`'ın dediği gibi öbür pencerelerin önüne ya da arkasına yerleştirir ve `reserve_space` ile öbür pencereler, görev çubuğundan uzak durdukları gibi onun kalınlığından uzak durur. Ekranı platform seçer (birincil ekran; Wayland'de birleştiricinin seçtiği). Kotlin ve Rust aynı türü yazar: `WindowLayer`.

<!-- example: kr/platform/layer_window.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.DpSize
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A panel along the top of the screen that keeps the other windows out of its 36 dp, and a launcher in the middle of it
// that takes the keyboard as it is clicked, Escape closing it. The panel's 8 dp margin keeps it 8 dp in from the top,
// the left and the right of the screen.
@Kompozable
fun ApplicationScope.Shell() {
    var launcher by remember { mutableStateOf(false) }
    Window(
        onCloseRequest = ::exitApplication,
        title = "Panel",
        layer = WindowLayer(
            anchor = LayerAnchor.Top,
            level = LayerLevel.Top,
            keyboard = LayerKeyboard.None,
            reserveSpace = true,
            margin = 8.dp,
        ),
        state = rememberWindowState(size = DpSize(800.dp, 36.dp)),
    ) {
        Row(Modifier.fillMaxSize().background(Color(0xFF202030))) {
            Button(onClick = { launcher = true }) { Text("Apps") }
        }
    }
    if (launcher) {
        Window(
            onCloseRequest = { launcher = false },
            title = "Launcher",
            layer = WindowLayer(
                anchor = LayerAnchor.Center,
                level = LayerLevel.Overlay,
                keyboard = LayerKeyboard.OnDemand,
                closeOnEscape = true,
            ),
            state = rememberWindowState(size = DpSize(480.dp, 320.dp)),
        ) {
            Column(Modifier.fillMaxSize().background(Color.White).padding(16.dp)) {
                Text("Type to search; Escape closes")
            }
        }
    }
}
```

<!-- example: rs/platform/layer_window.rs -->
```rust
use kompoz::prelude::*;

// A panel along the top of the screen that keeps the other windows out of its 36 dp, and a launcher in the middle of it
// that takes the keyboard as it is clicked, Escape closing it. The panel's 8 dp margin keeps it 8 dp in from the top,
// the left and the right of the screen.
#[kompozable]
pub fn Shell(app: ApplicationScope) {
    let mut launcher = remember(mutable_state_of(false));
    Window(
        on_close_request = { app.exit_application() },
        title = "Panel".to_string(),
        layer = Some(named_args!(WindowLayer(
            anchor = LayerAnchor::Top,
            level = LayerLevel::Top,
            keyboard = LayerKeyboard::None,
            reserve_space = true,
            margin = 8.dp()
        ))),
        state = remember_window_state(size = DpSize(800.dp(), 36.dp())),
        content = |_: &FrameWindowScope| {
            Row(
                modifier = Modifier.fill_max_size().background(Color(0xFF202030_i64)),
                content = || {
                    Button(on_click = launcher = true, content = { Text("Apps") });
                },
            );
        },
    );
    if launcher {
        Window(
            on_close_request = launcher = false,
            title = "Launcher".to_string(),
            layer = Some(named_args!(WindowLayer(
                anchor = LayerAnchor::Center,
                level = LayerLevel::Overlay,
                keyboard = LayerKeyboard::OnDemand,
                close_on_escape = true
            ))),
            state = remember_window_state(size = DpSize(480.dp(), 320.dp())),
            content = |_: &FrameWindowScope| {
                Column(
                    modifier = Modifier.fill_max_size().background(Color::White).padding(16.dp()),
                    content = || Text("Type to search; Escape closes"),
                );
            },
        );
    }
}
```

Bir pencere ya katman ya da açılır pencere (popup: `Window(popup = …)`, tepsi simgesinin paneli) olabilir, ikisi birden olamaz: ikisi birlikte verilirse `Window` panik eder. İkisinden biri verilince, kaldırılınca ya da değişince pencere yeniden açılır (katmanın yönü değişince yalnızca yer değiştirir, aşağıda); odak başka yere gidince pencere kapanmaz (açılır pencerenin kapanır). Esc bir katmanı yalnızca katman bunu istiyorsa, `close_on_escape = true` (bir başlatıcınınki, bir menününkü), ve klavyeyi alıyorsa kapatır: içindeki hiçbir şey tuşu kullanmazsa `on_close_request` çalışır. Bu olmadan (varsayılan: bir panel) Esc yalnızca içeriğinindir. `focusable` olmayan bir `Window`, `keyboard` ne derse desin, katman olarak her platformda hiç klavye almaz.

Kenarlıksız ve saydam bir katman (`undecorated = true, transparent = true`), `Window`'un `corner_radius`'unu ve `shadow`'unu yüzen bir pencere gibi alır: içeriği yuvarlak köşelere kırpılır, arka planının bulanıklığı onları izler, gölgesi dışında kalır ve oraya yapılan tıklamalar arkadaki pencereye gider. Katmanın kendisi `margin`'in dediği yerde durur ve yalnızca kendi kalınlığını ayırır; bağlı olduğu bir kenarda gölge `margin`'den öteye uzanmaz (ekranın tepesine yaslanmış bir panelin gölgesi yalnızca altındadır).

### Nereye gider

`LayerAnchor`'ın üç ad takımı vardır; Compose'un `Alignment` ve `AbsoluteAlignment`'ı iki takım kullanır:

- Hiçbir yana bağlı olmayanlar: `Top` ve `Bottom` o kenar boyunca uzanır (pencerenin kenarı kesen boyutu, yani kalınlığı kendisinindir), `Center` pencerenin kendi boyutunu ortada tutar, `Fill` bütün ekrandır (macOS'ta görünür çerçevesi: menü çubuğunun altı, Dock'un yanı).
- Göreli olanlar, yerleşim yönüyle çevrilir: `Start` ve `End`, bir metin satırının başladığı ve bittiği yan kenar boyunca uzanır; `TopStart`, `TopEnd`, `BottomStart` ve `BottomEnd` köşelerdir. Soldan sağa yazılan bir yerleşimde `Start` sol kenar, `TopEnd` sağ üst köşedir; sağdan sola yazılanda `Start` sağ kenar, `TopEnd` sol üst köşedir.
- Fiziksel olanlar, hiç çevrilmez: `Left`, `Right`, `TopLeft`, `TopRight`, `BottomLeft`, `BottomRight`. Her dilde ekranın solunda kalması gereken panel `Left` olur; okuyucuyu izleyen, örneğin bir kenar çubuğu, `Start` olur.

Yön, `Window(…)` çağrısının bulunduğu yerdeki yöndür (Compose Desktop'ın penceresinin aldığı gibi): pencerenin çevresinde verilmiş bir `LocalLayoutDirection`, o yoksa sistemin dili (ya da `KOMPOZ_LAYOUT_DIRECTION`). Bir uygulamada pencerenin yönü, `Window(…)`'un çevresinde bir yön verilmedikçe uygulama kökünün yönünü (sistemin dilini) izler; `LocalConfiguration`'ın yönü, `LocalLayoutDirection` verilmiş olan yerde de sistemin yönü olarak kalır. Pencerenin içeriğinde verilen bir yön katmanı oynatmaz. Pencere açıkken yön değişirse pencere yeniden açılmadan yeni adın gösterdiği yere geçer.

`margin`, katmanın bağlandığı her kenardan uygulanır. 8 dp kenar boşluklu bir üst panel, ekranın üstünden, solundan ve sağından 8 dp içeridedir; bir köşe iki kenarından o kadar içeridedir; `Fill` dördünden, `Center` hiçbirinden. `reserve_space` kenar bağlarına (`Top`, `Bottom`, `Start`, `End`, `Left`, `Right`) özgüdür: öbür pencerelerin uzak durduğu yer, pencerenin kalınlığı ile o kenardaki kenar boşluğudur (Wayland'de KompozR kalınlığı ister, kenar boşluğunu protokolün dediği gibi birleştirici ekler).

### Düzey ve klavye

`LayerLevel` katmanları masaüstünün kendi katmanları gibi sıralar: `Background` (duvar kâğıdı) pencerelerin simgelerinin arkasında, `Bottom` pencerelerin arkasında, `Top` (panel) pencerelerin önünde, `Overlay` (başlatıcı) her şeyin, tam ekran pencerelerin de önündedir.

`LayerKeyboard` katmanın klavyeyi ne zaman aldığını söyler: `None` hiçbir zaman (yalnızca tıklanan bir panel), `OnDemand` tıklanınca (bir başlatıcının arama alanı), `Exclusive` açılırken (bir kilit ekranı). Pencere açılırken klavyeyi yalnızca `Exclusive` alır (wlr-layer-shell'i 4. sürümden eski, isteğe bağlı klavyesi olmayan bir Wayland birleştiricisinde `OnDemand` bir katman klavyenin hepsini almak yerine hiç almaz: docs/limits.md). Klavyeyi katman kapanana dek yalnızca Wayland'in `Top` ve `Overlay` katmanları tutar; onun alt katmanlarında, X11'de, Windows'ta ve macOS'ta kullanıcı başka bir pencereye tıklayarak onu alabilir. Yalnızca tıklanan bir panel `LayerKeyboard::None`'dır (varsayılan `OnDemand` ile bir tıklama tuşları ona verir; kullanılmayan bir Esc onu yalnızca `close_on_escape` ile kapatır).

### Her platform ne yapar

- Wayland: bir wlr-layer-shell yüzeyi; katmanı, bağları, kenar boşlukları, ayrılan bölge ve klavye etkileşimi protokoldeki gibidir (KDE Plasma, Sway, Hyprland, cosmic-comp). Çıktıyı birleştirici seçer; bir kenar boyunca uzanan boyutu da birleştiricinindir ve çıktı değişince yeniden bildirilir (çözünürlük değişince panel yeni genişliği alır). Çıktı gidince (bir monitör çıkarılınca ya da kapatılınca) birleştirici katmanı kaldırır: KompozR pencereyi birleştiricinin sonra seçtiği çıktıda, ya da bir çıktı geri gelir gelmez, içeriği korunarak yeniden açar; pencere bu yüzden hiç kapanmaz (`on_close_request` çağrılmaz). Birleştiricide layer-shell yoksa (GNOME) pencere kendi boyutunda sıradan, süssüz bir pencere olarak açılır: yer ayıramaz, öne alınmış kalamaz, bir kenara yapışamaz, ama çökmez.
- X11: bir kenarda, yer ayırsın ayırmasın süssüz bir dock penceresi (ayırdığı yerde `_NET_WM_STRUT_PARTIAL` ile); köşedeki, `Center` ya da `Fill` olan süssüz bir yardımcı (utility) pencere. `Top` ve `Overlay` ikisi de öbürlerinin önünde, `Background` ve `Bottom` ikisi de arkasındadır. Birincil monitördedir (RandR), çalışma alanına değil bütün monitöre göre yerleşir, bu yüzden aynı kenardaki masaüstü panelinin üstüne biner; ekran değişince, boyutu yeniden istenince (pencere durumunun) ve masaüstünün ölçeği değişince (`Xft.dpi`: kenar boşluğu ve boyutu dp'dir) onu izler. İki monitörün arasındaki bir kenarda (soldakinin sağ kenarı) hiç yer ayırmaz: EWMH'nin strut'ları ekranın kenarından sayılır, orada biri komşu monitörü de alırdı (docs/limits.md).
- Windows: `WS_EX_TOOLWINDOW` bir pencere; görev çubuğunda ve Alt+Tab'da görünmez; yer ayırdığı yerde bir AppBar'dır (`SHAppBarMessage`): çalışma alanı küçülür ve büyütülmüş bir pencere panelin kenarında durur; etkinleştirilince ve taşınınca kabuğa bildirir, giderken yerini geri verir. `Background` ve `Bottom` ikisi de `HWND_BOTTOM`'dadır; `Overlay` yalnızca en üstte (topmost) olur. Yer ayıran bir `Top` paneli tam ekran bir uygulama açıkken onun arkasına geçer; yer ayırmayan onun üstünde kalır. Klavyeyi almış bir katman kapanırken öndeki pencere olmayı (foreground) aldığı pencereye geri verir; bir `None` katmanı ne bir tıklamayla ne de Windows'ça etkinleştirilir. Birincil monitör.
- macOS: her çalışma alanında bir pencere düzeyinde çerçevesiz bir pencere: `Top` uygulama pencerelerinin önünde ama Dock'un ve menü çubuğunun arkasında, `Overlay` onların da önünde; `Fill` ekranın görünür alanıdır. Yer ayırmaz: macOS'ta bir pencerenin öbürlerini bir kenardan uzak tutmasının yolu yoktur, bu yüzden orada `reserve_space`'in etkisi yoktur.

`examples/layer-panel`, anchor, level, klavye, yer ayırma ve kenar boşluğu ortam değişkenlerinden verilen bir panel ve bir başlatıcıdır (README'si her durumu her platformda nasıl deneyeceğinizi anlatır).

## Farenin ayarları

Çift tıklama, bir sürüklemenin başlaması ve metin imlecinin yanıp sönmesi, sistemin kendi uygulamalarındaki gibi sistemin ayarlarına uyar: çift dokunmanın süresi (`LocalViewConfiguration.current.doubleTapTimeoutMillis`, `combinedClickable`'ın `onDoubleClick`'inin ve `detectTapGestures`'ın `onDoubleTap`'inin beklediği) sistemin çift tıklama süresidir, dokunma eşiği sürükleme eşiğidir. Windows `GetDoubleClickTime`'ı, sürükleme dikdörtgenini ve imlecin yanıp sönmesini okur; macOS `NSEvent.doubleClickInterval`'ı; Android ViewConfiguration'ını. Linux'ta her masaüstünün kendi yeri okunur ve değiştikçe izlenir: KDE Plasma'da kdeglobals'ın `[KDE]` grubu (`DoubleClickInterval`, `StartDragDist`, `CursorBlinkRate`, Qt'nin KDE temasının okuduğu gibi, ayarlanmamış bir anahtar için onun varsayılanları), GNOME'da ve GTK masaüstlerinde ayarlar portalı üzerinden GSettings'in `org.gnome.desktop.peripherals.mouse`'u (`double-click`, `drag-threshold`) ve `org.gnome.desktop.interface`'i (`cursor-blink`, `cursor-blink-time`), X11'de de önce, GTK'nin okuduğu gibi XSETTINGS yöneticisinin `Net/DoubleClickTime`, `Net/DoubleClickDistance`, `Net/DndDragThreshold`, `Net/CursorBlink` ve `Net/CursorBlinkTime`'ı. Hiçbiri bir şey söylemiyorsa çift tıklama süresi GTK'nin, GNOME'un, Qt'nin ve KDE'nin varsayılanı olan 400 ms'dir (Compose for Desktop sistem ne derse desin Android'in 300 ms'sini tutar); hiçbir masaüstünün ayarının inmediği 100 ms'nin altındaki bir süre (yanlış okunmuş bir değer) hiç söylenmemiş sayılır, 5 saniyeden uzunu 5 saniyedir. Webde sistemin bir değeri yoktur: Compose'un 300 ms'si.

Girdi olayları pencere sisteminin kendi zamanını taşır, Compose'unkilerin bir olayın kendi zamanını aldığı gibi (AWT'nin `MouseEvent.when`'i, Android'in `eventTime`'ı): Linux'ta bileşikçinin ya da X sunucusunun. Bir dokunmatik yüzeyin dokunarak tıklamasını libinput bekletir (bir dokunuşun bırakılışı ancak dokun-sürükle süresi bitince, arkasından hemen sonraki dokunuşun basılışıyla gönderilir); dokunuşların yapıldığı zamanlarla çift dokunuş bir çift tıklamadır.

Bir düğüm, işaretçi üstündeyken onu gizleyebilir: `Modifier.pointerHoverIcon(PointerIcon.Hidden)` (KompozR'a özgü; Compose'ta böyle bir simge yoktur). Örneğin tam ekran bir videonun denetimleri birkaç saniye hareketsizlikten sonra gizlenir, işaretçi de onlarla birlikte; bir sonraki harekette varsayılan simge geri gelir. İşaretçiyi yalnızca o düğümün alanı, o pencerede gizler: Wayland'da yüzeysiz `wl_pointer.set_cursor` (cursor-shape-v1 olsun olmasın), X11'de pencerenin kendine ait boş bir imleç (XFixes'in her yerde gizlemesi değil), Windows'ta `SetCursor(NULL)`, macOS'ta boş bir `NSCursor` (sayılan `NSCursor.hide` değil), webde CSS'in `cursor: none`'ı, Android'de `PointerIcon.TYPE_NULL`.

## Uygulamanın kimliği

Her uygulamanın ters alan adı biçiminde bir kimliği vardır (`com.example.notes`): Wayland'in `app_id`'si, X11'in `WM_CLASS`'ı, Windows'un AppUserModelID'si (görev çubuğundaki gruplama, bildirimler), macOS günlüğünün alt sistemi; ayrıca paketlerin adları: `StartupWMClass`'ıyla masaüstü girdisi, macOS'un paket kimliği, Android'in uygulama kimliği, Flatpak'inki. Onu uygulamanın `Cargo.toml`'una bir kez yazın:

```toml
[package.metadata.kompoz]
name = "Notes"
id = "com.example.notes"
```

ve uygulamaya, başlarken programlarının (1. bölüm) yaptığı gibi verin: `App::new("Hello").id(kompoz::app_id!())`. Makro bu kimliği derleme sırasında okur (yoksa paketin adını); böylece çalışan uygulama ve paketleri (13. bölüm) aynı kimliği söyler, masaüstü de uygulamanın pencereleri için adını ve simgesini bulur. Çalışırken sırasıyla `FLATPAK_ID` (bir Flatpak'in korumalı alanında), `KOMPOZ_APP_ID` (bir başlatıcınınki ya da bir sınamanınki), uygulamanın kendi kimliği ve programın adı belirler; sonucu `kompoz::platform::system::app_id()` okur.

## KompozR kütüphaneleri ve kurucuları

Bazı KompozR kütüphaneleri kendi platform parçalarını taşır — mpv oynatıcısı; her platformun medya motorları
(`kompoz-media`: GStreamer, Media Foundation, AVFoundation, MediaCodec, web'in `<video>`'su ve KompozR'ın kendi
oynatıcısı; `kompoz-media-exoplayer`: Android'de Media3'ün ExoPlayer'ı); sistemin medya denetimleri (`kompoz-media-control`: MPRIS, System Media Transport Controls, Now
Playing); Android'in ve web'in medya oturumları (`kompoz-media-session`; Android'de Media3'ün oturumu,
`kompoz-media-session-media3`); HLS, DASH ve Smooth Streaming (her biri kendi
biçimini kaydeder); WebView'in motorları (`kompoz-webview`); FileKit'in dosya pencereleri (`kompoz-filekit`);
uygulamanın girişinin uygulama yerine çalıştırdığı önizlemeler (`kompoz-preview`); her platformun kendi istemcisi
üstünde Ktor'un HTTP istemcisi (`kompoz-http`); uygulamanın kendini güncellemesi (`kompoz-updater`); OpenGL ES 3 /
WebGL 2 GPU arka ucu (`kompoz-gpu-gles`); bir pencerenin kendi çerçevesi (`kompoz-window-frame`); sistem hizmetleri
(gizli bilgi deposu, kimlik doğrulama istemi, titreşim motoru, kamera, …: sonraki kısım) — ve onları platform
başlarken kurar
(Android'de ayrıca uygulamanın kütüphanesi yüklenirken kendi yerel yöntemlerini kaydeder). Çekirdek platform
hiçbirinin adını anmaz; onları eklemeyen uygulama hiçbirini derlemez: bir kütüphane ancak uygulama ona bağımlıysa
programdadır. Bir kütüphane
programda bulunmakla kendini kaydeder; her platform, her kütüphanenin kurucularını aynı noktalarda, belirli bir
sırayla (kütüphanenin sırası, sonra adı) ve her birini bir kez çalıştırır.

Şemsiye `kompoz` paketini kullanan uygulama hiçbir şey yazmaz: şemsiye, uygulamanın özelliklerini açtığı kütüphaneleri
bağlar (1. bölüm, "Özellikler"). Paketlere
doğrudan bağımlı olan uygulama eklediği kütüphaneleri `main.rs`'te (ya da Android kütüphanesinin `lib.rs`'inde) bir
kez adlarıyla bağlar — programın hiç anmadığı bir kütüphane bağlanmaz, kurucuları da çalışmaz:

```rust
kompoz_platform::link_libraries!(kompoz_mpv, kompoz_media, kompoz_media_session, kompoz_webview, kompoz_filekit);
```

Kütüphanenin öbür yarıları da onunla aynı yoldan gelir. Android'de paketinin yanında kendi Gradle modülü vardır
(`kompoz-media/android`, `:kompoz-media`'dır; `kompoz-media-session/android`, manifestosunun oynatma servisi ve
izinleriyle `:kompoz-media-session`'dır; `kompoz-media-session-media3/android` `:kompoz-media-session-media3`'tür; `kompoz-webview/android` `:kompoz-webview`, `kompoz-filekit/android` FileKit'in pencere etkinliğiyle `:kompoz-filekit`'tir); uygulamanın
settings.gradle.kts'i, `kompoz new --android`'in yazdığı gibi, her paketin klasörünü `cargo metadata` ile bulur.
Web'de manifestosunda adı geçen kendi JavaScript modülü vardır:

```toml
[package.metadata.kompoz.web]
module = "src/web/media.js"            # sayfanın yapıştırıcısının bir parçası: `imports(glue)`'su
files = ["src/web/decoder-worker.js"]  # yanında sunulur
```

`kompoz web build` (ve `package web`) uygulamanın bağımlılıklarında böyle kütüphaneleri arar, her modülü
sayfanın yanına `<paket>.js` olarak koyar ve onları sayfanın platformun kendi parçasından sonra yüklediği
`libraries.js`'te sayar; modülün içe aktarımları paketinin Rust'ının bildirdikleridir, uygulamaya söyledikleri de kendi
türünden kayıtlar olarak döner (`kompoz_platform::backend::web::on_record`).

Program böyle bağlanamıyorsa (başka bir bağlayıcıya verilen statik kütüphane) ya da bir sınamada, kütüphaneyi açıkça
kaydedin: `App::new("Player").library(my_library::KOMPOZ_LIBRARY)`. Kütüphanenin kendi paketi kökünde bir kez `library!`
yazar, gereken kancalarla (`kompoz_platform_sys::library`: süreç başına bir kez `on_register`, Android'de
`on_jni_load`, her platform başlangıcında `on_start` ve `on_stop`, `KOMPOZ_INFO=1` bloğundaki satırı için
`on_info`, medya kütüphanesinin motorunu adlandırdığı gibi); `KOMPOZ_LOG_LIBRARIES=1` platformun başlattığı
kütüphaneleri günlüğe yazar. Bir kütüphanenin arka ucunun çekirdekten kompoz-platform-sys'in FFI yardımcılarının
(paylaşılan `dl` yükleyicisi, JNI, HTTP istemcisi …) ötesinde istedikleri belgelenmiş `kompoz_platform::backend`
modülündedir: ekranın tepe parlaklığı ve HDR payı, kompoz-pip'in resim içinde resim denetimlerinin gösterdiği etkin medya,
web sayfasının kayıtları ve turları, seçilen dosyaları ve indirmeleri, uygulama girişinin kancası
(`set_entry_hook`: kompoz-preview'un uygulama yerine çalıştırdığı), konakların yaşam döngüsü (`on_lifecycle_changed`),
bir masaüstünün kendisinin sorduğu bir iznin sağlayıcısı (`set_permission_provider`: kameranınki, bildirimlerinki),
piksellere çizilen bir simge (`paint_image`) ve bir menünün öğeleri platformların gösterdiği gibi (`menu_item`;
Linux'ta pencere menülerinin de paylaştığı `backend::linux::dbusmenu`), Windows'ta platformun, iletilerine bir
kütüphanenin bağlandığı yardımcı penceresi (`backend::windows`) ve açılır menüsü (`windows_popup_menu`: bir tepsi
simgesininki), macOS'ta da Bildirim Merkezi'nin ve durum çubuğu öğelerinin gerektirdikleri (`backend::macos`:
uygulamanın paketi, birkaç boyutlu bir görüntü, bir menü öğesi, birincil ekranın yüksekliği). Ana makinenin kendi
penceresi `PlatformCallbacks::native_window`'dur (masaüstü portalı için de `portal_parent_window`); bir kütüphanenin
Android kodu uygulamaya çekirdek modülün herkese açık `KompozRuntime.applicationContext` ve
`KompozRuntime.activity`'siyle ulaşır (görünümü `KompozActivity.kompozView()`), uygulamayı açan intent'leri de
`KompozRuntime.addOpenedHandler` ile duyar (tıklanan bir bildirim).

Her Android parçasının tek bir Kotlin paketi vardır: çekirdeğinki (`KompozRuntime`, `KompozActivity`, `KompozService`,
…) `dev.kompozr`, bir kütüphaneninki `dev.kompozr.<kütüphane>`'dir (`dev.kompozr.webview.KompozWebView`,
`dev.kompozr.filekit.KompozFiles`, `dev.kompozr.media.exoplayer.KompozMediaPlayer`); crate adının her sözcüğü için bir nokta
(`kompoz-storage-volumes`: `dev.kompozr.storage.volumes`, `kompoz-media-dash`: `dev.kompozr.media.dash`). Gradle
modülünün `namespace`'i o pakettir; `cargo xtask android-packages --check` ikisini de ve Rust tarafının adını verdiği
her sınıfın (`find_class`, bir JNI imzasının `Ldev/kompozr/…;`'u, bir `Java_dev_kompozr_…` sembolü) var olduğunu
denetler.

WebView, dosya pencereleri ve önizlemeler de böyle kütüphanelerdir; hiçbiri çekirdekte değildir:

- WebView'in motorları kompoz-webview'undur; platform başlarken onun başlangıç kancası kurar: Linux'ta WPE WebKit
  (`kompoz_webview::linux`), paketin içinde WebView2, WKWebView, Android'in WebView'i ve web'in `<iframe>`'i; ortak
  yanları `kompoz_webview::engine`'dedir. Android sınıfı `crates/libs/kompoz-webview/android`'daki (`:kompoz-webview`)
  `dev.kompozr.webview.KompozWebView`'dir. Yerel bir görünümün, uygulamanın üstüne çizdiklerinin çevresinde görünen
  parçaları `kompoz_ui::platform::visible_parts`'tır (`kompoz_webview::engine::visible_parts` olarak da).
- Dosya pencereleri kompoz-filekit'indir: isteği ve türleri `kompoz_filekit::file_dialog`'dadır (`FileDialogRequest`,
  `FileKitType` ve türü; bu ikisi paketin kökünde de, şemsiyeyle `kompoz::ui::file_dialog`'da da), masaüstlerinin
  pencereleri `kompoz_filekit::{linux, windows, macos}`'tadır, Android'de de `dev.kompozr.filekit.KompozFiles` ve pencere
  etkinliği `crates/libs/kompoz-filekit/android`'dadır (`:kompoz-filekit`). Bir arayüz iş parçacığının gösterdiği
  pencereler bir `kompoz_filekit::FileDialogs`'tur; `set_file_dialogs` başkalarını kurmadıkça platformunkidir: bir
  sınama pencereleri kendi `FileDialogs`'unu vererek yanıtlar (`set_file_dialogs(Some(…))`). Kotlin'de `FileKitType`,
  `dev.kompozr.filekit.FileKitType`'tır.
- Önizlemeler kompoz-preview'undur: `kompoz_preview::render` (`KOMPOZ_PREVIEW`), `backend::set_entry_hook` üzerinden
  uygulamanın yerine çalışır.

### KompozR kütüphaneleri olarak sistem hizmetleri

Sistem hizmetleri de KompozR kütüphaneleridir; her biri kendi platform parçalarını taşır ve bu bölümde kendi kısmı
vardır. Her biri şemsiyenin, paketin `kompoz-` olmadan adıyla bir özelliğidir (`secrets`, `haptics`, `open-with`, …;
1. bölüm) ve şemsiyede aynı adlı yoldadır (`kompoz::secrets`, `kompoz::haptics`, `kompoz::open_with`, …). Android'de
kendi tarafı olanların paketinin yanında bir Gradle modülü vardır (`crates/libs/<paket>/android`, modülü
`:<paket>`); kütüphanenin gerektirdiklerini onun manifestosu bildirir, bunlar uygulamanınkine katılır: uygulamanın
manifestosu hiçbirini bildirmez.

| Kütüphane | Nedir | Android'de |
|---|---|---|
| `kompoz-secrets` | gizli bilgi deposu: Secret Service, anahtar zinciri, Credential Manager, Android Keystore | `:kompoz-secrets` |
| `kompoz-authentication` | kimlik doğrulama istemi: polkit, Windows Hello, LocalAuthentication, BiometricPrompt | `:kompoz-authentication`, `USE_BIOMETRIC` |
| `kompoz-privileged` | uygulamanın polkit ile root olarak çalışan bir yardımcısı (Linux) | — |
| `kompoz-folder-watch` | izlenen klasörler: inotify, ReadDirectoryChangesW, FSEvents | — (inotify) |
| `kompoz-storage-volumes` | depolama birimleri; bağlanmaları, ayrılmaları ve çıkarılmaları | `:kompoz-storage-volumes` |
| `kompoz-trash` | çöp kutusu: oraya taşınan, listelenen, geri yüklenen, kalıcı olarak silinen dosyalar | `:kompoz-trash` (MediaStore'un çöp kutusu) |
| `kompoz-recent-files` | sistemin son kullanılan dosyalar listesi | — (uygulamanın kendi listesi) |
| `kompoz-file-permissions` | dosyaların kipleri ve sahipleri | — |
| `kompoz-file-links` | sembolik bağlantılar, Windows'un bağlantı noktaları (junction) ve `.lnk` kısayolları | — |
| `kompoz-thumbnails` | paylaşılan küçük resim önbelleği (Linux'ta freedesktop.org'unki) | — |
| `kompoz-icon-theme` | masaüstünün simge teması, bir dosya türünün simgesi | — |
| `kompoz-open-with` | "Birlikte aç": bir dosyayı açan uygulamalar, sistemin seçicisi, "varsayılan yap" | `:kompoz-open-with` |
| `kompoz-share` | sistemin paylaşım sayfası (Android, Windows, macOS) | `:kompoz-share` |
| `kompoz-content-picker` | uygulamanın başka uygulamaların `GET_CONTENT` ve `OPEN_DOCUMENT` isteklerini yanıtlaması (Android) | `:kompoz-content-picker` |
| `kompoz-pdf` | PDF sayfaları: `PdfRenderer`, masaüstlerinde PDFium ya da Poppler | `:kompoz-pdf` |
| `kompoz-haptics` | titreşim motoru: Android'in titreşimcisi, web'in Vibration API'si, feedbackd, bir Force Touch dokunmatik yüzeyi | `:kompoz-haptics`, `VIBRATE` |
| `kompoz-camera` | kameralar (`kompoz-qr` onları kullanır): Camera2, V4L2, Media Foundation, AVFoundation | `:kompoz-camera`, `CAMERA` |
| `kompoz-audio` | yazıldıkça çalan ses, çıkış aygıtları: PulseAudio ya da PipeWire, WASAPI, Core Audio, AAudio, web'in AudioContext'i | `:kompoz-audio` |
| `kompoz-wake-lock` | uzun bir iş için aygıtın uyanık tutulması | `:kompoz-wake-lock`, `WAKE_LOCK` |
| `kompoz-single-instance` | bir masaüstü uygulamasının açılışlarının birbirini bulması | — |
| `kompoz-notifications` | uygulamanın bildirimleri ve uzun işleri | `:kompoz-notifications`, `POST_NOTIFICATIONS`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC` |
| `kompoz-tray` | masaüstlerinin tepsi simgeleri, `Tray` ve `rememberTrayState`, bildirimleriyle (`kompoz-notifications` üzerinden) | — (orada yoktur) |
| `kompoz-pip` | etkinliğin resim içinde resmi | `:kompoz-pip` |
| `kompoz-datastore` | ayarlar ve veriler, Jetpack DataStore | — |
| `kompoz-intent` | bir intent'le başlatılan ya da çözümlenen başka bir uygulamanın etkinliği | `:kompoz-intent` |
| `kompoz-broadcast` | Android'in yayın alıcıları (`kompoz-intent` üstünde) | `:kompoz-broadcast` |
| `kompoz-shortcuts` | ana ekrana ya da masaüstüne iğnelenen, uygulamanın bir yerine giden kısayol | `:kompoz-shortcuts` |
| `kompoz-installer` | Android'in `PackageInstaller`'ıyla kurulan bir APK | `:kompoz-installer`, `REQUEST_INSTALL_PACKAGES` |
| `kompoz-apk` | Android'de bir APK'nın okunan bilgileri | `:kompoz-apk` |
| `kompoz-wallpaper-color-scheme` | Material 3'ün duvar kâğıdı renk şemalarının okuduğu, duvar kâğıdının kendi renkleri | `:kompoz-wallpaper-color-scheme` |
| `kompoz-wallpaper` | "Duvar kâğıdı yap" | `:kompoz-wallpaper`, `SET_WALLPAPER` |
| `kompoz-file-manager-service` | masaüstünün dosya yöneticisi olarak uygulama (`org.freedesktop.FileManager1`) | — |
| `kompoz-terminal` | "Burada uçbirim aç" | — |

Şemsiye uygulamanın açtıklarını bağlar; doğrudan paketlerle çalışan bir uygulama eklediklerini bağlar:

```rust
kompoz_platform::link_libraries!(kompoz_haptics, kompoz_camera, kompoz_single_instance);
```

Şemsiyeyle bu hizmetlerin bazılarına `kompoz::ui` altından da erişilir: `kompoz::ui::secret_store`,
`kompoz::ui::authentication`, `kompoz::ui::camera`, `kompoz::ui::folder_watch`, `kompoz::ui::haptics`,
`kompoz::ui::notifications`, `kompoz::ui::storage_volumes`, `kompoz::ui::window`'da da tepsininkiler (`Tray`,
`TrayState`, `remember_tray_state`, `is_tray_supported`, …) ve bir bildirimin adları (`Notification`,
`NotificationType`, `remember_notification`).

Bir sınama, bir kütüphanenin arka ucuna platformunki yerine kendi sahtesini verir: `set_secret_backend`
(`MemorySecretBackend` ile), `set_authentication_backend`, `set_privileged_backend`, `set_folder_watch_backend`,
`set_storage_volumes_backend`, `set_trash_backend`, `set_recent_files_backend`, `set_open_with_backend`,
`set_share_backend`, `set_content_picker_backend`, `set_pdf_backend`, `set_haptics_backend`, `set_camera_backend`,
`set_audio_devices_backend` ve `set_output_backend` (kompoz-audio'nunkiler), `set_wake_lock_backend`,
`set_notifications_backend`, `set_tray_backend`, `set_activities_backend` (kompoz-intent'inki),
`set_broadcast_receivers_backend`, `set_shortcuts_backend`, `set_package_installer_backend`, `set_apk_backend`,
`set_wallpaper_backend`, `set_file_manager_service_backend`, `set_terminal_backend`; kompoz-thumbnails sınamanın kendi
önbelleğini alır (`set_thumbnail_cache`).

Tepsinin Android ya da web tarafı yoktur: orada `isTraySupported()` `false`'tur ve bir `Tray` hiçbir şey göstermez.
Arka uçları kütüphanenin kendisinindir (Linux'ta StatusNotifierItem ve izleyicisi, Windows'ta bildirim alanı, macOS'ta
durum çubuğunun öğeleri); başsız platformda kendisine verileni kaydeder (`kompoz::tray::RecordingTray`) ve
`kompoz::tray::trays()` oluşturmadaki tepsi simgelerini listeler. Simgesini ve menülerini çekirdeğin
`kompoz_platform::backend`'inin verdikleriyle çizer (yukarıda); bir tepsi simgesi uygulamayı penceresizken
kompoz-ui'nin `WindowRegistry::hold_keep_alive`'ı ile çalışır tutar. Genel menü için D-Bus üzerinden dışa verilen
pencere menüleri çekirdeğindir; macOS'ta, tepsi simgelerinin bildirimlerinin de paylaştığı, süreç için tek
temsilcisiyle Bildirim Merkezi kompoz-notifications'ındır.

Duvar kâğıdının kendi renkleri (`kompoz-wallpaper-color-scheme`) Android'in WallpaperManager'ından, Linux
masaüstlerinin duvar kâğıdından (KDE Plasma'nın ayar dosyası, GNOME ailesinin ayarları, Cinnamon'unki, MATE'inki ve
Xfce'ninki, bir de Yurt'unki: Kilim'in `~/.config/yurt/kilim-palet.toml` dosyasına yazdığı palet, hiçbir resim
çözülmeden; yukarıdaki "Masaüstünün kendi ayarları"na bakın) ve Windows'unkinden (her ekranınki) gelir, değiştikçe
izlenir. Çekirdek, kütüphanenin ayarladığı `LocalWallpaperTonalPalette`'i tutar
(`kompoz_ui::platform::set_wallpaper_tonal_palette`); kütüphane yoksa `None` kalır ve Material 3'ün
`wallpaperLightColorScheme()` / `wallpaperDarkColorScheme()`'sı vurgu renginin şemalarına
(`dynamicLightColorScheme()` / `dynamicDarkColorScheme()`), sistemin vurgu rengi de yoksa temel şemasına döner —
duvar kâğıdının resmi kayıp ya da okunamıyorken de öyle (kütüphane bunu her resim için bir kez günlüğe yazar).

Resim içinde resim (`kompoz-pip`), Android'in sistem penceresi, masaüstlerinin KompozR denetimli küçük penceresi ve
tarayıcının Document Picture-in-Picture'ıdır. Kütüphane kompoz-platform'un `picture-in-picture` özelliğini açar; bu
yüzden onsuz bir uygulama masaüstlerinin resim içinde resminden hiçbir şey derlemez, orada da
`enterPictureInPictureMode` `false` döndürür ve `maxNumPictureInPictureActions` 0'dır. Kütüphane, başlarken çekirdeğe
arka ucunu verir (`kompoz_platform::set_pip_backend`: denetimlerini, Android'in ve tarayıcının çağrılarını).

Çekirdek, kendi bileşenlerinin ve uygulamanın yapısının gerektirdiklerini tutar: `LocalHapticFeedback` (uzun basmanın
ya da bir metin tutamacının istediği, sistemin kendi geri bildirimi), çalışma zamanı izinleri, güvenli pencereler,
aygıtta kamera olup olmadığı (medya sorgusununki), tek örnek isteği ve çalışan uygulamanın duyduğu açılışlar
(Android'in yeni intent'leri, yeniden açılan bir macOS paketi), `dynamicColorScheme`'in okuduğu sistemin kendi renkleri
(Android 12'ninkiler, vurgu rengi: koyu tema gibi sistemin görünüşünün bir parçası), `LocalWallpaperTonalPalette` ve
etkinliğin resim içinde resim API'si (kompoz-lifecycle'ınki: uygulamanın çağırdığı; işi `kompoz-pip` yapar).

## Tek örnek

Bir kez çalışması gereken bir uygulama (bir düzenleyici, bir oynatıcı, bağlantılarla açılan bir uygulama) bunu başlarken ister: `App::new("Düzenleyici").single_instance(true)`, Kotlin sözdiziminde `application(singleInstance = true)`. Çalışırken yeniden başlatılınca yeni süreç komut satırını, başlatıldığı dizini ve etkinleştirme jetonunu çalışana verir ve pencere açmadan biter (çıkış kodu 0). Çalışan uygulama penceresini öne getirir (bunu başlatmanın jetonu izinli kılar: Wayland'in xdg-activation'ı, X11'in başlatma bildirimi, Windows'un `AllowSetForegroundWindow`'u), argümanlardaki bir adresi derin bağlantı olarak açar (8. bölüm) ve başlatmayı `SecondInstanceHandler`'larına verir: `args` (önce programın adı), `cwd`, `activationToken`.

<!-- example: kr/platform/single_instance.kr -->
```kotlin
package guide.platform

import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// An editor that runs once: started again with files, it opens them in the window already there.
fun editorMain() = application(singleInstance = true) { Editor() }

// Its window.
@Kompozable
fun ApplicationScope.Editor() {
    Window(onCloseRequest = ::exitApplication, title = "Editor") { OpenedFiles() }
}

// The files of the later launches (each launch's arguments after the program's name).
@Kompozable
fun OpenedFiles() {
    val files = remember { mutableStateListOf<String>() }
    SecondInstanceHandler { launch ->
        files.addAll(launch.args.drop(1))
    }
    Column {
        for (file in files) Text("Opened: $file")
    }
}
```

<!-- example: rs/platform/single_instance.rs -->
```rust
use kompoz::prelude::*;

// An editor that runs once: started again with files, it opens them in the window already there.
#[allow(dead_code)]
pub fn editor_main() -> ExitCode {
    App::new("Editor").id(kompoz::app_id!()).single_instance(true).run(OpenedFiles)
}

// The files of the later launches (each launch's arguments after the program's name).
#[kompozable]
pub fn OpenedFiles() {
    let files = remember(mutable_state_list_of(Vec::<String>::new()));
    let list = files.clone();
    SecondInstanceHandler(
        on_second_instance = move |launch: SecondInstance| {
            list.update(|all| all.extend(launch.args.into_iter().skip(1)));
        },
    );
    Column(
        content = {
            for file in files.to_vec() {
                Text(format!("Opened: {file}"));
            }
        },
    );
}
```

Uygulama kimliğiyle (yukarıda) tanınır: her kullanıcı ve oturum için bir örnek. Linux'ta kimlik oturum veri yolunda bir addır, masaüstünün `org.freedesktop.Application` arayüzüyle (böylece `DBusActivatable` bir masaüstü dosyası da onu etkinleştirebilir); oturum veri yolu yoksa soyut bir Unix soketi. Windows'ta oturumun adlı bir muteksi ve adlı bir borusu; macOS'ta kullanıcının geçici dizininde bir Unix soketi, bir de sistemin kendisi: yeniden açılan bir paket (Dock simgesi, Finder, `open`) ya da URL'lerle açılması, istense de istenmese de çalışan uygulamaya sonraki bir başlatma olarak gelir. Android tek bir etkinlik tutar (manifest'in `launchMode`'u, `singleTask` ya da `singleTop`): her yeni niyet (intent) sonraki bir başlatmadır, VIEW verisi argümanlarda. Web'de yoktur, her sekme kendi uygulamasıdır. Başsız platformda (`KOMPOZ_HEADLESS=1`) her çalıştırma kendinindir, `KOMPOZ_HEADLESS_SINGLE_INSTANCE=<grup>` bir grup adı vermedikçe: o zaman o grubun başsız çalıştırmaları kendi aralarında tek örnektir, sonraki biri başlatmasını yukarıdaki gibi ilkine verir; böylece bir test bu devri sınayabilir (12. bölüm). Kimliği değil `<uygulama kimliği>.headless.<grup>` adını sahiplenirler: bir testin çalıştırması komut satırını kullanıcının çalışan uygulamasına da başka bir grubun çalıştırmalarına da hiç vermez. Bkz. [sınırlar](../../limits.tr.md).

## Windows'ta GPU arka ucunu seçmek

KompozR'ın çizicisi Windows'ta Vulkan ya da Direct3D 11 ile çizer; iki yolda da resimler aynıdır. Uygulama seçimini başlarken yapar: Kotlin sözdiziminde `application(gpuBackend = GpuBackend.Direct3D11)`, Rust'ta `App::new("Araç").gpu_backend(GpuBackend::Direct3D11, GpuFallback::Auto)`. Seçenekler:

- `GpuBackend.Auto` (varsayılan): bir GPU'nun Vulkan sürücüsü varsa Vulkan; yoksa GPU'da Direct3D 11, Direct3D 11 çizebilen GPU yoksa (özellik düzeyi 11_0 ya da üstü; 10_x donanım WARP'ta çizer) WARP'ta (Windows'un işlemcide çizen kendi çizicisi); ardından uygulama getiriyorsa lavapipe üzerinde Vulkan.
- `GpuBackend.Vulkan`: Vulkan (GPU'nun sürücüsü, yoksa uygulamayla gelen lavapipe).
- `GpuBackend.Direct3D11`: Direct3D 11 (GPU, yoksa WARP).
- `GpuBackend.Software`: işlemcide: önce WARP, sonra lavapipe.

`gpuFallback`, seçilen arka uç bulunamazsa ne olacağını söyler: `GpuFallback.Auto` (varsayılan) sırada `Auto`'nun sırasını dener; uygulama çalışır, günlüğü neyin çizdiğini yazar. `GpuFallback.Fail` uygulamayı başlatmaz (hiç GPU yokken olduğu gibi bir hata gösterilir). Öteki platformlarda tek bir arayüz vardır (Linux'ta ve Android'de Vulkan, Apple'ın sistemlerinde Metal, web'de WebGPU): orada olmayan bir seçim hiç denenmez: `Auto` olur ya da `Fail` ile uygulama başlamaz, günlük nedenini yazar. İki GPU olan yerde hangisinin çizeceği (`App::gpu_priority`, `KOMPOZ_GPU_PRIORITY=auto|integrated|discrete`: ekranınki, tümleşik olan, ayrık olan) ayrı bir seçimdir, iki arka uçta da aynıdır.

<!-- example: kr/platform/gpu_backend.kr -->
```kotlin
package guide.platform

import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A tool that draws with Direct3D 11 on Windows (elsewhere, and where it can't be had, the platform's own order).
fun toolMain() = application(gpuBackend = GpuBackend.Direct3D11, gpuFallback = GpuFallback.Auto) { Tool() }

// Its window.
@Kompozable
fun ApplicationScope.Tool() {
    Window(onCloseRequest = ::exitApplication, title = "Tool") { DrawnWith() }
}

// What draws it, for its about box.
@Kompozable
fun DrawnWith() {
    Text("Drawn with: " + activeGpuName())
}
```

<!-- example: rs/platform/gpu_backend.rs -->
```rust
use kompoz::prelude::*;

// A tool that draws with Direct3D 11 on Windows (elsewhere, and where it can't be had, the platform's own order).
#[allow(dead_code)]
pub fn tool_main() -> ExitCode {
    App::new("Tool").id(kompoz::app_id!()).gpu_backend(GpuBackend::Direct3D11, GpuFallback::Auto).run(DrawnWith)
}

// What draws it, for its about box.
#[kompozable]
pub fn DrawnWith() {
    Text(format!("Drawn with: {}", active_gpu_name()));
}
```

`activeGpuName()` (`active_gpu_name()`) neyin çizdiğini adıyla verir: "Direct3D 11 · AMD Radeon RX 6600, feature level 11_1"; `active_gpu()` arayüzü ve aygıtın adını değer olarak verir. Pencere açılırken günlük de yazar: `kompoz: renderer: KompozR on d3d11 (…)`.

Bir paket tek bir arka uç için derlenebilir: `kompoz windows-dist --gpu-backend d3d11` (ya da `vulkan`, `software`, `auto`) programı bu seçimle derler; bu seçim uygulamanın kendi seçiminin önüne geçer. Direct3D 11 paketi yazılım Vulkan'ı getirmez (lavapipe ve `vulkan-1.dll` yok): Direct3D 11 de WARP da Windows'un parçasıdır. Ortam ikisinin de önüne geçer, kullanıcılar ve hata ayıklama için: `KOMPOZ_GPU=vulkan`, `d3d11`, `software` ya da `auto` (orada adı verilen arka uç tek denenendir), `KOMPOZ_GPU_SOFTWARE=1` (işlemcide: Direct3D 11 için WARP, Vulkan için lavapipe), `KOMPOZ_GPU_DEVICE=<adın bir parçası>` (hangi GPU), `KOMPOZ_GPU_VALIDATION=1` (Windows'un isteğe bağlı Grafik Araçları kuruluysa Direct3D'nin hata ayıklama katmanı). KompozR yanlış çizdiğini bildiği sürücüleri atlar (henüz listede sürücü yok; `KOMPOZ_GPU_BLOCK=<adın bir parçası>` bu yolu dener).

Direct3D 11'de uygulama Vulkan'da aldığı her şeyi alır: yollar, kırpmalar, katmanlar, efektler ve gölgeler, yazılar ve renkli glifler, kendi renk uzaylarında resimler, Windows'un çözücüleriyle kopyasız paylaşılan video kareleri (NV12, P010), HDR pencereler (Windows'un HDR'ı açıkken HDR10 ve scRGB), yerel video katmanlarının altında DirectComposition, pikselleri geri okumak. Windows'un kaldırdığı bir aygıt (sürücünün sıfırlanması, güncellenmesi ya da çökmesi) yeniden yapılır, pencere onda yeniden çizilir. Bkz. [sınırlar](../../limits.tr.md).

## Eski donanım için OpenGL ES 3 ve WebGL 2

Vulkan'ın ya da WebGPU'nun bulunamadığı yerde de çalışması gereken bir uygulama — Vulkan sürücüsü olmayan ya da KompozR'ın atladığı bir sürücüsü olan bir GPU; WebGPU'su olmayan bir tarayıcı (26'dan önceki Safari, Linux'ta WebKit) — `gles` kütüphanesini ekler: `kompoz = { …, features = ["gles"] }` (doğrudan sandıklar üzerindeki bir uygulama `kompoz-gpu-gles`'i ekler ve bir kez adını verir: `kompoz_platform::link_libraries!(kompoz_gpu_gles);`). OpenGL ES 3.0 ile (Linux'ta — Wayland, X11 — ve Android'de EGL üzerinden) ve web'de WebGL 2 ile çizer; öteki arka uçlarla aynı gölgelendiriciler (aynı kaynaklardan üretilen GLSL ES'leri), aynı resimler. Onu eklemeyen uygulama ondan hiçbir şey taşımaz: ne arka ucu ne gölgelendiricilerin GLSL ES'ini.

Eklendiğinde platformun kendiliğinden sırası onu kendi arka uçlarından sonra alır: Linux'ta GPU'da Vulkan, sonra GPU'da OpenGL ES, sonra işlemcide Vulkan (lavapipe), sonra işlemcide OpenGL ES (llvmpipe: hiç Vulkan sürücüsü olmayan yerde); Android'de Vulkan, sonra OpenGL ES; web'de WebGPU, sonra WebGL 2; ekransız çalıştırmalar (testler, ekran görüntüleri) yerel arka ucu önde tutar, resimleri lavapipe'ınki kalır. Uygulama da onu seçebilir: `GpuBackend.Gles` (`GpuBackend::Gles`), yedek seçim yukarıdaki gibi; `KOMPOZ_GPU=gles` ikisinin de önüne geçer. Masaüstü OpenGL yoktur; Windows'ta ve Apple'ın sistemlerinde de bir şey yoktur (kütüphane orada hiçbir şey kaydetmez).

Öteki arka uçlardan eksiği vardır: HDR pencere yok, çözücülerle kopyasız paylaşılan video kareleri yok (yüklenirler; web bir `<video>`'nun karelerini kopyalar), GPU zamanlaması yok, ardışık düzenler uygulama çalışırken kaynaktan derlenir (çalıştırmalar arasında saklanmaz), 16 bitlik video düzlemleri yalnızca sürücüde `EXT_texture_norm16` varsa. Bkz. [sınırlar](../../limits.tr.md).

## Pano

`LocalClipboard` sistemin panosudur; Compose'daki gibi okuması ve yazması askıya alınır (suspend), bu yüzden bir eşyordamda çalışırlar. Metin, HTML, resimler ve dosyalar her platformun biçimlerinden geçer.

<!-- example: kr/platform/clipboard.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.ClipEntry
import dev.kompozr.ui.LocalClipboard

// The system's clipboard: its reads and writes suspend, so they run in a coroutine.
@Kompozable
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
    let mut pasted = remember(mutable_state_of(String::new()));
    Column(
        content = {
            Button(
                on_click = { scope.launch({ clipboard.set_clip_entry(Some(ClipEntry::with_plain_text(code))).await }) },
                content = { Text(format!("Copy {code}")) },
            );
            Button(
                on_click = {
                    scope.launch({
                        let entry = clipboard.get_clip_entry().await;
                        pasted = entry.and_then(|e| e.read_plain_text()).unwrap_or_default();
                    });
                },
                content = { Text("Paste") },
            );
            Text(format!("Pasted: {pasted}"));
        },
    );
}
```

### Arka planda ve hiçbir pencere açıkken kopyalamak

`LocalClipboard` bir pencereye gerek duymaz: `application { }`'in kendi bileşiminde de vardır; böylece yalnızca bir
bildirim alanı simgesi olan ya da arka planda çalışan bir uygulama da öndeki bir uygulama gibi kopyalar — örneğin
genel bir kısayolla ya da başka bir yerden metin geldikçe. Her platform, kopyalananı başka bir kopya onun yerini
alana dek sunar; pencere açık olsun olmasın: Windows uygulamanın gizli yardımcı penceresiyle, macOS sistemin panosuyla,
X11 panonun kendine ait gizli bir penceresiyle (uygulama yaşadıkça seçimin sahibi odur). Wayland'de
uygulama, birleştiricide varsa ext-data-control ya da wlr-data-control ile kopyalar (KDE Plasma, Sway, Hyprland ve
öbür wlroots birleştiricileri); odakta olsun olmasın: bu yol klavye odağı, bir girdinin sıra numarası ya da yüzey
istemez, bu yüzden bir pencere odaktayken de kullanılır (odağın nerede olduğuna ve son girdinin ne kadar eski
olduğuna bağlı olmayan tek bir yol). data-control yoksa (GNOME'un Mutter'ı, Weston) kopya wl_data_device'tan geçer;
birleştirici bunu yalnızca penceresinde klavye olan uygulamadan kabul eder. Klavye yokken yapılan bir kopyanın büyük
olasılıkla reddedileceği günlüğe yazılır.

Dosyalar (`ClipEntry.withFiles`) Linux'ta `text/uri-list` olarak (RFC 2483: yüzde kodlamalı `file://` adresleri, her
biri bir satırda, CRLF ile biten), `x-special/gnome-copied-files` olarak (`copy`, ardından her satırda bir adres:
Nautilus'un ve GTK uygulamalarının yapıştırdığı) ve girdinin kendi metni yoksa metin olarak yollarıyla (bir uçbirime
ya da düzenleyiciye yapıştırmak için) sunulur. `ClipMetadata`'sı hassas olan bir girdi (`withSensitive(true)`: bir
parola) ayrıca içinde `secret` yazan `x-kde-passwordManagerHint` olarak sunulur; Wayland'de de X11'de de, odakta olsun
olmasın: KDE'nin Klipper'ı ve aynı ipucuna bakan pano geçmişleri (örneğin wlroots'ta cliphist) onu dışarıda bırakır;
GNOME'un buna uyacak kendi geçmişi yoktur. Windows onu `ExcludeClipboardContentFromMonitorProcessing` ile, macOS
`org.nspasteboard.ConcealedType` ile işaretler.

Bir dosya yöneticisinin "Kes"i aynı girdinin işaretlenmişidir: `entry.withCut(true)` dosyaların yapıştırıldıkları
yere taşınacağını söyler, `entry.isCut` işareti geri okur, uygulamanın kendisininkini ya da başka bir uygulamanınkini
(bir girdi işaretlenmedikçe kopyalanmıştır, `false`). Linux'ta işaret, GNOME'un `x-special/gnome-copied-files`'ın
ilk satırındaki `cut`'ı ve KDE'nin içinde `1` yazan `application/x-kde-cutselection`'ıdır (Dolphin'in yazıp
okuduğu); Windows Gezgin'in `Preferred DropEffect`'ini yazar (kesilen dosyalar için bir taşıma, `DROPEFFECT_MOVE`;
kopyalananlar için kopya ve bağlantı) ve başka bir uygulamanın dosyalarından da aynısını okur. macOS'ta ve
Android'de kesilen dosyalar için bir sistem işareti yoktur (Finder taşımaya kullanıcı yapıştırırken, ⌥⌘V ile karar
verir): orada sistemin panosuna bir işaret ulaşmaz, dosyalar kopyalanmış olarak yapıştırılır.

### Panoyu izlemek

`ClipboardChangedEffect`, oluşturulduğu sürece pano her değiştiğinde (başka bir uygulama ya da bu uygulama kopyalayınca) bloğunu çalıştırır (KompozR'ın: Compose'da yok; Android'in `OnPrimaryClipChangedListener`'ı bir oluşturulabilir olarak). `Clipboard`'un `addPrimaryClipChangedListener` ve `removePrimaryClipChangedListener`'ı oluşturulabilir olmadan aynısıdır. Platform panoyu yalnız dinleyen varken izler. Neyi bildirebildiğini `watchSupport()` söyler, içerik oluşturulurken platformdan okunur:

- `InBackground`: her değişiklik, uygulama arka plandayken de: X11 (XFixes), ext-data-control ya da wlr-data-control olan Wayland (KDE, wlroots bileşikleri; GNOME'unki değil), Windows (`AddClipboardFormatListener`), macOS (dinleyen varken panonun değişiklik sayacı saniyede iki kez okunur: macOS kimseye bildirmez), başsız platform;
- `WhileFocused`: yalnız uygulama klavye odağındayken: data-control'süz Wayland (seçim yalnız odaktaki istemciye bildirilir), Android 10 ve sonrası (sistem yalnız öndeki uygulamaya ya da giriş yöntemine bildirir);
- `Unsupported`: hiç: web (böyle bir olay yok; panoyu bir hareket olmadan okumak kullanıcıdan izin ister).

<!-- example: kr/platform/clipboard_watch.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// The texts copied while the app runs, newest first: in this app or another, as the platform tells.
@Kompozable
fun CopiedTexts() {
    val clipboard = LocalClipboard.current
    val copied = remember { mutableStateListOf<String>() }
    ClipboardChangedEffect {
        val text = clipboard.getClipEntryNow()?.readPlainText()
        if (text != null) copied.add(0, text)
    }
    Column {
        if (clipboard.watchSupport() == ClipboardWatchSupport.Unsupported) Text("This platform doesn't tell")
        for (text in copied) Text("Copied: $text")
    }
}
```

<!-- example: rs/platform/clipboard_watch.rs -->
```rust
use kompoz::prelude::*;

// The texts copied while the app runs, newest first: in this app or another, as the platform tells.
#[kompozable]
pub fn CopiedTexts() {
    let clipboard = LocalClipboard.current();
    let copied = remember(mutable_state_list_of(Vec::<String>::new()));
    let (c, list) = (clipboard.clone(), copied.clone());
    ClipboardChangedEffect(
        on_change = move || {
            if let Some(text) = c.get_clip_entry_now().and_then(|e| e.read_plain_text()) {
                list.add_at(0, text);
            }
        },
    );
    Column(
        content = {
            if clipboard.watch_support() == ClipboardWatchSupport::Unsupported {
                Text("This platform doesn't tell");
            }
            for text in copied.to_vec() {
                Text(format!("Copied: {text}"));
            }
        },
    );
}
```

## Sistemin kendi bağlam menüsü

`Modifier.platformContextMenu` (KompozR'ın kendisinin; Compose'da yok) uygulamanın bir parçası — bir dosyanın
satırı, bir resim — için platformun kendi bağlam menüsünü, platformun menülerini açtığı yerde açar: ikincil tık
(farenin sağ düğmesi), bir parmağın ya da kalemin uzun basışı, parça ya da içindeki bir şey odaktayken Menü tuşu veya
Shift+F10. Öğeleri Compose Desktop'ın menü öğeleridir, bir tepsi simgesininkiler gibi bir `MenuScope` içinde kurulur:
`Item`, `CheckboxItem`, `RadioButtonItem`, `Separator` ve `Menu` (alt menü); simgeleri, etkin olup olmamaları ve
işaretleriyle. Her platform onları kendi yoluyla gösterir:

- Windows: işaretçide bir açılır menü (`TrackPopupMenuEx`), uygulamanın açık ya da koyu temasında; alt menüler,
  işaretler, devre dışı öğeler, simgeler ve kısayolların yazılarıyla;
- macOS: pencerede işaretçide açılan bir `NSMenu`;
- Android: yerin üstünde yüzen araç çubuğu (yüzen bir `ActionMode`); öğeleri yer oldukça sırada, gerisi taşma
  düğmesinin arkasında (`placement = MenuItemPlacement.Overflow` birini doğrudan oraya koyar); başka yere dokunmak ya da
  geri tuşu onu kapatır.

Platformun kendi menüsü olmayan yerde — Linux, web — `fallback`, menünün istendiği yerle (parçanın koordinatlarında:
işaretçi, tuşlarla ise parçanın sol alt köşesi) çağrılır ve uygulama kendi menüsünü gösterir: örneğin bir
`DropdownMenu`. Seçilen öğenin tıklaması menü kapandıktan sonra UI iş parçacığında çalışır.

Menüler iç içe olabilir: bir klasörün zemininin bir menüsü, içindeki her dosyanın da kendi menüsü olabilir; işaretçinin
altındaki en içteki açılır — bir dosyanın üstünde dosyanınki, aralarında klasörünki; tuşlar odaktaki parçanın en
yakınını açar. Bir parçanın içindeki tıklama menüsünü engellemez (tıklama yalnızca birincil düğmeyi alır, bir
parmağın basışı da basılı tutulunca menüyü yine açar); içindeki uzun tıklama (`combinedClickable(onLongClick = …)`)
Compose'daki gibi uzun basışı alır, menüye ikincil tıklama kalır.

<!-- example: kr/platform/context_menu.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A file's row with the system's own context menu: a right click, a long press, the Menu key or Shift+F10 open it
// (Windows' popup menu, macOS's menu, Android's floating toolbar). Where the platform has none (Linux, the web)
// the app's own dropdown opens instead.
@Kompozable
fun FileActions(name: String) {
    var last by remember { mutableStateOf("nothing yet") }
    var hidden by remember { mutableStateOf(false) }
    var ownMenu by remember { mutableStateOf(false) }
    Box(
        Modifier.fillMaxWidth().padding(8.dp).platformContextMenu(fallback = { ownMenu = true }) {
            Item("Open", onClick = { last = "opened" })
            CheckboxItem("Hidden", checked = hidden, onCheckedChange = { hidden = it })
            Menu("Sort") {
                Item("By name", onClick = { last = "sorted by name" })
                Item("By date", onClick = { last = "sorted by date" })
            }
            Separator()
            // (behind the overflow button of Android's floating toolbar)
            Item("Delete", placement = MenuItemPlacement.Overflow, onClick = { last = "deleted" })
        },
    ) {
        Text("$name: $last")
        DropdownMenu(expanded = ownMenu, onDismissRequest = { ownMenu = false }) {
            DropdownMenuItem(text = { Text("Open") }, onClick = {
                last = "opened"
                ownMenu = false
            })
            DropdownMenuItem(text = { Text("Delete") }, onClick = {
                last = "deleted"
                ownMenu = false
            })
        }
    }
}
```

<!-- example: rs/platform/context_menu.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

// A file's row with the system's own context menu: a right click, a long press, the Menu key or Shift+F10 open it
// (Windows' popup menu, macOS's menu, Android's floating toolbar). Where the platform has none (Linux, the web)
// the app's own dropdown opens instead.
#[kompozable]
pub fn FileActions(name: String) {
    let mut last = remember(mutable_state_of("nothing yet".to_string()));
    let mut hidden = remember(mutable_state_of(false));
    let own_menu = remember(mutable_state_of(false));
    let open_own_menu = own_menu.clone();
    Box(
        modifier = Modifier.fill_max_width().padding(8.dp()).platform_context_menu(
            fallback = Some(Rc::new(move |_: Offset| open_own_menu.set(true)) as Rc<dyn Fn(Offset)>),
            items = |menu: &MenuScope| {
                menu.Item(text = "Open".to_string(), on_click = last = "opened".to_string());
                menu.CheckboxItem(text = "Hidden".to_string(), checked = hidden, on_checked_change = |it| hidden = it);
                menu.Menu(
                    text = "Sort".to_string(),
                    content = |sort: &MenuScope| {
                        sort.Item(text = "By name".to_string(), on_click = last = "sorted by name".to_string());
                        sort.Item(text = "By date".to_string(), on_click = last = "sorted by date".to_string());
                    },
                );
                menu.Separator();
                // (behind the overflow button of Android's floating toolbar)
                menu.Item(
                    text = "Delete".to_string(),
                    placement = MenuItemPlacement::Overflow,
                    on_click = last = "deleted".to_string(),
                );
            },
        ),
        content = {
            Text(format!("{name}: {last}"));
            DropdownMenu(
                expanded = own_menu.get(),
                on_dismiss_request = { own_menu.set(false) },
                content = {
                    DropdownMenuItem(
                        text = { Text("Open") },
                        on_click = {
                            last = "opened".to_string();
                            own_menu.set(false);
                        },
                    );
                    DropdownMenuItem(
                        text = { Text("Delete") },
                        on_click = {
                            last = "deleted".to_string();
                            own_menu.set(false);
                        },
                    );
                },
            );
        },
    );
}
```

Değiştirici olmadan `LocalPlatformContextMenu.current.show(anchor, items, onDismiss)`, `MenuItem`'lardan bir menüyü
(`menuItems { … }` onları bir `MenuScope` içinde kurar) pencerenin piksellerinde bir çapada gösterir ve platformun onu
gösterip göstermediğini söyler. `LocalContextMenuRepresentation`'a verilen `PlatformContextMenuRepresentation(fallback)`
her `ContextMenuArea`'nın menüsünü platformun kendisininki olarak gösterir; olmayan yerde KompozR'ın çizdiğine döner.

Bir metnin dokunarak seçimi araç çubuğunu da aynı yolla gösterir: Android'de metnin bağlam menüsünün etkin her öğesi —
uygulamanın `appendTextContextMenuComponents` (Compose 1.8'inki) ile eklediği kendi öğeleri de, gruplarına göre
ayrılmış olarak — yüzen araç çubuğuna girer; kes, kopyala, yapıştır, tümünü seç ve otomatik doldur sistemin kendi
yazılarıyla adlanır. Bir öğenin `leadingIcon`'u araç çubuğu için onun yazı renginde çizilir ve taşma panelinde öğenin
yazısının yanında görünür. Metnin kendi öğelerinden sonra başka uygulamaların metin eylemleri gelir — Çevir, bir
sözlüğünki: Compose'un Android menülerindeki gibi Android'in `ACTION_PROCESS_TEXT` etkinlikleri —,
`KompozFoundationFlags.isSmartSelectionEnabled` açıkken; seçilen biri seçimin üzerinde çalışır, bir metin alanında da
geri verdiği metin seçimin yerini alır. Anahtarları `TextContextMenuKey.ProcessText`'tir, `filterTextContextMenuComponents`
onları dışarıda bırakabilsin diye. Web'de sayfanın araç çubuğu beş standart öğeyi tutar; uygulamanın öğeleri orada sağ
tıkın açılır menüsünde görünür.

## Uygulamanın kendi açık ya da koyu teması: gece modu

Kendi tema ayarı olan bir uygulama — sistemin, açık, koyu — seçimini KompozR'a `setDefaultNightMode(mode)` ile
söyler (KompozR'ın kendisinin; Compose'da yok, Android'de AndroidX AppCompat'ın
`AppCompatDelegate.setDefaultNightMode`'u gibi çalışır): `NightMode.FollowSystem` (varsayılan), `NightMode.No` (açık)
ya da `NightMode.Yes` (koyu). Bundan sonra `isSystemInDarkTheme()` uygulamanın seçimini söyler (Android'de AppCompat'ın
gece modu altında Compose'unki gibi: yapılandırmanın `uiMode`'u uygulamanınkidir); uygulamanın teması renk düzenini
eskisi gibi ona göre seçer ve platformun uygulama için çizdiği her şey sisteme göre değil, uygulamaya göre açık ya da
koyu olur:

- Android: uygulamanın gece modu yapılandırmasınındır (Android 12'den beri `UiModeManager.setApplicationNightMode`;
  sistem onu açılışlar arasında saklar, uygulama onunla açılır; Android 10 ve 11'de etkinliğin kendisininki); bağlam
  menülerinin ve metin seçiminin kayan araç çubuğu, sistem çubuklarının simgeleri ve etkinliğin teması (DayNight bir
  tema) ona uyar;
- Windows: pencerenin çerçevesi (DWM'nin koyu modu, başlığın renkleri) ve açılır menüler — bağlam menüleri, menü
  çubuğununkiler, tepsi simgelerininkiler, sistem menüsü;
- macOS: uygulamanın görünümü (Aqua ya da Dark Aqua); böylece pencereleri, menüleri ve panelleri;
- X11'de Linux: pencere yöneticisinin pencerenin tema türüne göre çizdiği çerçeve (GNOME'unki, Xfce'ninki); web:
  sayfanın `color-scheme`'i (tarayıcının açık ya da koyu çizdikleri) ve metin araç çubuğu;
- her yerde KompozR'ın kendi başlık çubuğu ve menü çubuğu.

`PlatformContextMenu.contentColor` menülerin yazılarının rengini uygulamanın biçiminde söyler; onunla boyanan simgeler
araç çubuğuna uyar. Gece modu uygulamanındır (her penceresinin); onu uygulamanın ayarından, ayar değiştikçe bir efektte
ayarlayın — tema `MaterialTheme`'in renklerinden tahmin edilmez; onlar "sistem koyu olduğu için koyu" ile "seçildiği
için koyu"yu ayıramaz.

<!-- example: kr/platform/night_mode.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// The app's own theme setting (the system's, light, dark) as its night mode: `isSystemInDarkTheme()` answers it,
// and what the platform draws for the app — its context menus and text toolbar, the window's frame, the system
// bars' icons, its menus — is light or dark with the app, whatever the system's theme is.
@Kompozable
fun ThemeSetting() {
    var choice by remember { mutableStateOf(NightMode.FollowSystem) }
    LaunchedEffect(choice) { setDefaultNightMode(choice) }
    val dark = isSystemInDarkTheme()
    MaterialTheme(colorScheme = if (dark) darkColorScheme() else lightColorScheme()) {
        Column {
            Text(if (dark) "The app is dark" else "The app is light")
            Row {
                TextButton(onClick = { choice = NightMode.FollowSystem }) { Text("System") }
                TextButton(onClick = { choice = NightMode.No }) { Text("Light") }
                TextButton(onClick = { choice = NightMode.Yes }) { Text("Dark") }
            }
        }
    }
}
```

<!-- example: rs/platform/night_mode.rs -->
```rust
use kompoz::prelude::*;

// The app's own theme setting (the system's, light, dark) as its night mode: `is_system_in_dark_theme()` answers
// it, and what the platform draws for the app — its context menus and text toolbar, the window's frame, the system
// bars' icons, its menus — is light or dark with the app, whatever the system's theme is.
#[kompozable]
pub fn ThemeSetting() {
    let mut choice = remember(mutable_state_of(NightMode::FollowSystem));
    LaunchedEffect(choice, {
        set_default_night_mode(choice);
    });
    let dark = is_system_in_dark_theme();
    MaterialTheme(
        color_scheme = if dark { dark_color_scheme() } else { light_color_scheme() },
        content = {
            Column(
                content = {
                    Text(if dark { "The app is dark" } else { "The app is light" });
                    Row(content = {
                        TextButton(on_click = { choice = NightMode::FollowSystem }, content = { Text("System") });
                        TextButton(on_click = { choice = NightMode::No }, content = { Text("Light") });
                        TextButton(on_click = { choice = NightMode::Yes }, content = { Text("Dark") });
                    });
                },
            );
        },
    );
}
```

## Sürükle-bırak

`Modifier.dragAndDropSource` ve `Modifier.dragAndDropTarget` Compose'unkilerdir ve uygulamalar arasında da çalışır: sistemin dosya yöneticisinden ya da tarayıcıdan sürüklenen metin, dosya ve resimler içeri, uygulamadan dışarı; Wayland'de, X11'de (XDND), Windows'ta (OLE), macOS'ta, Android'de ve webde. `contentReceiver`, bir metin alanına bırakılanı ya da yapıştırılanı alır.

Bir kaynak, sürükleme başlarken sürüklenenin taşıdığını verir; bir hedef, her sürükleme başlarken onu isteyip istemediğini söyler (burada: metin taşıyabilen birini) ve üzerine bırakılanı alır. `event.dragData()` onu Compose'un masaüstündeki gibi okur: aşağıdaki sepet meyveleri de başka bir uygulamadan bırakılan metni de aynı biçimde alır.

<!-- example: kr/platform/dragdrop.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// Fruits dragged into a basket: each fruit a source carrying its name as text, the basket a target taking text —
// from the fruits, or dropped from another app.
@Kompozable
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
    let mut basket = remember(mutable_state_of(Vec::<String>::new()));
    // (the target keeps the state itself: `state!(basket)`, the handle)
    let target: Rc<dyn DragAndDropTarget> = remember(Rc::new(Basket(state!(basket))));
    Column(
        vertical_arrangement = Arrangement::spaced_by(16.dp()),
        content = {
            Row(
                horizontal_arrangement = Arrangement::spaced_by(8.dp()),
                content = {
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
                content = { Text(format!("Basket: {}", basket.join(", "))) },
            );
        },
    );
}
```

Bir kaynak ile bir tıklanabilir aynı düğümde olabilir, Compose'daki gibi: farenin tıklamaları, çift tıklamaları ve uzun tıklamaları zincirde hangisi önce gelirse gelsin tıklanabilirindir; sürüklemeyi yalnızca dokunma eşiğini aşan bir sürükleme başlatır. Bir parmağın basışı ise içteki değiştiriciye gider ve orada tüketilir (Compose'un tıklanabiliri de kaynağın uzun basma algılayıcısı da onu tüketilmemiş ister): kaynak önce gelirse (`Modifier.dragAndDropSource { … }.combinedClickable(…)`) parmak tıklar, çift ve uzun tıklar, fare sürükler; kaynak sonra gelirse parmağın uzun basışı sürükler ve dokunuşları hiçbir şeyi tıklamaz.

Hedefi hatırlayın (yukarıdaki gibi `remember { object : DragAndDropTarget { … } }`): bir yeniden oluşturmada `dragAndDropTarget`'e verilen yeni bir hedef — örneğin değiştiricinin yanında yapılmış ve üzerindeki sürükleme onu yeniden oluşturan bir durumu değiştirdiğinde — Compose'daki gibi eskisinin düğümünün yerini alır ve süren sürükleme artık o düğümün değildir: ne bırakma ne bitiş bildirilir.

## Dosya pencereleri

FileKit'in API'si (`kompoz-filekit`) sistemin kendi pencerelerini açar: Linux'ta XDG portalının dosya seçicisi (portal olmayan yerde zenity'ninki ya da kdialog'unki; `KOMPOZ_FILE_DIALOG=portal|zenity|kdialog` birini seçer), Windows'ta `IFileOpenDialog`, macOS'ta `NSOpenPanel`/`NSSavePanel`, Android'de Storage Access Framework, webde tarayıcının seçicileri. Bir `PlatformFile` seçileni okur ve yazar.

<!-- example: kr/platform/files.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.filekit.FileKitType
import dev.kompozr.filekit.name
import dev.kompozr.filekit.readString
import dev.kompozr.filekit.rememberFilePickerLauncher
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

// The system's file dialog (FileKit): a launcher remembered, launched from a click, its result a PlatformFile.
@Kompozable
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
    let mut name = remember(mutable_state_of("none".to_string()));
    let mut text = remember(mutable_state_of(String::new()));
    let picker = remember_file_picker_launcher(
        r#type = FileKitType::File(["txt", "md"]),
        on_result = |file: Option<PlatformFile>| {
            if let Some(file) = file {
                scope.launch({
                    name = file.name();
                    text = file.read_string().await;
                });
            }
        },
    );
    Column(
        content = {
            Button(on_click = { picker.launch() }, content = { Text("Open a note") });
            Text(format!("File: {name}"));
            Text(text);
        },
    );
}
```

`rememberFileSaverLauncher`, `rememberDirectoryPickerLauncher`, birden çok dosya (`FileKitMode.Multiple`), resimler ve videolar (`FileKitType.ImageAndVideo`) FileKit'teki gibi vardır.

### Dosyaları kopyalamak, taşımak ve yeniden adlandırmak

Bir `PlatformFile` — bir yol, ya da Android'de seçicinin verdiği bir `content://` belgesi, seçilmiş bir klasörün
çocukları da — her yerde aynı biçimde kopyalanır, taşınır ve yeniden adlandırılır. `copyTo(destination) { copied,
total -> }` onu bir klasörün içine (kendi adıyla) ya da başka bir dosya olarak bir arka plan iş parçacığında kopyalar,
ilerlemesini giderken eşyordamın iş parçacığında bildirir (bir klasörü içindekilerin hepsiyle); `moveTo(destination)`
onu taşır (aynı diskte kaldığında bir yeniden adlandırma, yoksa bir kopya ve bir silme), `rename(newName)` onu kendi
klasöründe yeniden adlandırır (alınmış bir ad bir `IOException` fırlatır); her biri dosyayı şimdi bulunduğu yerde geri
verir. `source()` ve `sink(append)` onu hepsini bellekte tutmak yerine bir akış olarak okur ve yazar. Android'de bir
belge dosya tanımlayıcısıyla açılır, sağlayıcısı da yapabildiği yerde onu kendisi kopyalar, taşır ya da yeniden
adlandırır (`DocumentsContract.copyDocument`, `moveDocument`, `renameDocument`); başka yerde baytlar akışla aktarılır.
Android'de bir yolda yazılan, kopyalanan, taşınan, yeniden adlandırılan ya da silinen her şey medya tarayıcısına
bildirilir (`MediaScannerConnection.scanFile`), böylece galeri bir resmi orada olur olmaz gösterir;
`FileKit.scanFiles(files)` başka yoldan yazılmış dosyaları ona bildirir (`FileKit.isMediaScannerAvailable()`: yalnızca
Android'de, masaüstlerinin galerileri klasörlerini kendileri okur).

<!-- example: kr/platform/file_operations.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.filekit.*
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

// A file copied into a folder as a stream, its progress shown as it goes, then renamed there.
@Kompozable
fun CopyWithProgress(file: PlatformFile, folder: PlatformFile) {
    val scope = rememberCoroutineScope()
    var progress by remember { mutableStateOf(0f) }
    var status by remember { mutableStateOf("") }
    Column {
        Button(onClick = {
            scope.launch {
                val copy = file.copyTo(folder) { copied, total ->
                    if (total > 0) progress = copied.toFloat() / total
                }
                val renamed = copy.rename("copy of " + file.name)
                status = "Copied as ${renamed.name}"
            }
        }) { Text("Copy") }
        LinearProgressIndicator(progress = { progress })
        Text(status)
    }
}
```

<!-- example: rs/platform/file_operations.rs -->
```rust
use kompoz::prelude::*;

// A file copied into a folder as a stream, its progress shown as it goes, then renamed there.
#[kompozable]
pub fn CopyWithProgress(file: PlatformFile, folder: PlatformFile) {
    let scope = remember_coroutine_scope();
    let mut progress = remember(mutable_state_of(0f32));
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            Button(
                on_click = {
                    let (file, folder) = (file.clone(), folder.clone());
                    scope.launch({
                        let copy = file
                            .copy_to_with_progress(&folder, |copied, total| {
                                if total > 0 {
                                    progress = copied as f32 / total as f32;
                                }
                            })
                            .await;
                        let renamed = copy.rename(format!("copy of {}", file.name())).await;
                        status = format!("Copied as {}", renamed.name());
                    });
                },
                content = { Text("Copy") },
            );
            LinearProgressIndicator(progress = move || progress);
            Text(status);
        },
    );
}
```

Rust'taki adlar: `copy_to_with_progress`, `move_to`, `move_to_with_progress`, `rename` (her biri `async`), `copy_to`
(çağrıldığı yerde yapılır), `source()` (`std::io::Read`), `sink(append)` (`std::io::Write`, bırakılırken boşaltılır),
`FileKit::scan_files`, `FileKit::is_media_scanner_available`.

## Kimlik doğrulama istemi ve güvenli pencereler

`LocalAuthenticator`, kullanıcıdan kendisi olduğunu cihazın kilidini açan şeyle kanıtlamasını, sistemin kendi istemiyle ister: Android'in `BiometricPrompt`'u (parmak izi, yüz, PIN, desen ya da parola), Windows Hello, macOS'ta Touch ID ya da parola, Linux'ta polkit'inki; webde yoktur. `authenticate` istem bitene kadar askıda kalır ve `Succeeded`, `Cancelled` ya da nedeniyle `Failed` verir; eşyordamı iptal edilirse istem kaldırılır. `availability`, böyle bir istemin olup olmadığını (`isAvailable()`) ve kayıtlı bir şey olup olmadığını (`NoneEnrolled`: ekran kilidi ya da parmak izi yok) önceden söyler. Yanıtı, sistemin uygulamaya verdiği sözdür; bir anahtarın kilidini açmaz, hiçbir şeyin şifresini çözmez.

`Modifier.secureWindow()`, yerleşim ağaçta olduğu sürece (`keepScreenOn` gibi) pencereyi ekran görüntülerinin, ekran kayıtlarının ve paylaşımlarının, resmini de Android'in son uygulamalar ekranının dışında tutar: bir iletişim kutusunda ya da açılır pencerede de, güvenli bir pencerenin açtığı `Window`'lar için de. Android'de, Windows'ta ve macOS'ta vardır; Linux ve web, bir pencerenin kendini ekran yakalamalarının dışında tutmasına izin vermez.

<!-- example: kr/platform/authentication.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.authentication.*
import dev.kompozr.foundation.*
import dev.kompozr.lifecycle.rememberIsTopResumedActivity
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A note shown once the user proved it is them. While it is shown, screenshots, recordings and the recents screen
// don't have the window; as the swipe to the recents screen starts, the note is covered.
@Kompozable
fun LockedNote(note: String) {
    val authenticator = LocalAuthenticator.current
    val scope = rememberCoroutineScope()
    val inFront = rememberIsTopResumedActivity()
    var open by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf("Locked") }
    Column {
        if (open) {
            Text(if (inFront) note else "•••", Modifier.secureWindow())
            Button(onClick = { open = false }) { Text("Lock") }
        } else {
            Text(status)
            Button(onClick = {
                scope.launch {
                    val result = authenticator.authenticate(AuthenticationRequest(title = "Show the note"))
                    open = result is AuthenticationResult.Succeeded
                    status = when (result) {
                        is AuthenticationResult.Failed -> "Not unlocked: ${result.reason}"
                        else -> "Locked"
                    }
                }
            }) { Text("Unlock") }
        }
    }
}
```

<!-- example: rs/platform/authentication.rs -->
```rust
use kompoz::prelude::*;

// A note shown once the user proved it is them. While it is shown, screenshots, recordings and the recents screen
// don't have the window; as the swipe to the recents screen starts, the note is covered.
#[kompozable]
pub fn LockedNote(note: String) {
    let authenticator = LocalAuthenticator.current();
    let scope = remember_coroutine_scope();
    let in_front = remember_is_top_resumed_activity();
    let mut open = remember(mutable_state_of(false));
    let mut status = remember(mutable_state_of("Locked".to_string()));
    Column(
        content = {
            if open {
                Text(if in_front { note.clone() } else { "•••".to_string() }, modifier = Modifier.secure_window());
                Button(on_click = open = false, content = { Text("Lock") });
            } else {
                Text(status);
                Button(
                    on_click = {
                        scope.launch({
                            let result = authenticator.authenticate(AuthenticationRequest("Show the note")).await;
                            open = result.is_succeeded();
                            status = match result {
                                AuthenticationResult::Failed { reason, .. } => format!("Not unlocked: {reason:?}"),
                                _ => "Locked".to_string(),
                            };
                        });
                    },
                    content = { Text("Unlock") },
                );
            }
        },
    );
}
```

İstem, KompozR kütüphanesi `kompoz-authentication`'dır (şemsiye onu `kompoz::authentication` olarak sunar). Android'de onun Gradle modülü `:kompoz-authentication`, istemin iznini bildirir (kullanıcıya sorulmaz); izin uygulamanın manifest'ine katılır. İzni birleşik manifest'inden çıkaran bir uygulamada `availability` ve `authenticate` `MissingPermission` yanıtını verir, günlük de iznin adını yazar:

```xml
<uses-permission android:name="android.permission.USE_BIOMETRIC" />
```

Linux'ta istem, uygulamanın paketinin kurduğu kendi polkit eylemidir. İstemin ne diyeceğini uygulamanın `Cargo.toml`'una yazın; `kompoz package linux` (13. bölüm) eylemi ekler. polkit onu `/usr/share/polkit-1/actions` altından okur, bu yüzden derleme klasöründen çalıştırılan bir programın istemi yoktur:

```toml
[package.metadata.kompoz]
authentication = "Authenticate to show your notes"
```

Android'de `rememberIsTopResumedActivity()`, başka bir uygulama ya da son uygulamalar ekranı öne geçer geçmez, etkinlik duraklatılmadan önce false olur: bazı sistemler son uygulamalar resmini geç alır, arayüz o zamana kadar kendini örtebilir. Bölünmüş ekranda odak öteki uygulamadayken de false'tur, ama pencere hâlâ görünür: ikisini `LocalActivity.current?.isInMultiWindowMode` ayırır. `addOnTopResumedActivityChangedListener` hemen haber alır; `setRecentsScreenshotEnabled(false)` (Android 13) ise ekran görüntüleri çalışırken uygulamayı son uygulamalar ekranının resimlerinin dışında bırakır. Android dışında etkinlik hep en öndekidir.

## Gizli bilgi deposu

`SecretStore` küçük gizli bilgileri (bir jeton, bir API anahtarı, uygulamanın kendi şifrelemesinin anahtarı) sistemin gizli bilgi deposunda, uygulamanın kimliği altında saklar: macOS'ta oturum anahtar zinciri, Windows'ta Kimlik Bilgisi Yöneticisi, Linux'ta Secret Service (GNOME Keyring, KWallet, KeePassXC), Android'de ise Android Keystore'un tuttuğu ve hiç dışarı vermediği bir anahtarla mühürlenmiş, uygulamaya ait bir dosya. `set` ve `setString` bir gizli bilgiyi bir anahtarın değeri olarak saklar (öncekinin yerine), `get` ve `getString` geri okur (saklanan yoksa null), `delete` bir tane olup olmadığını söyler. Sistem çalışırken KompozR'ın bir iş parçacığında askıda kalırlar ve sistemin kendi istemini gösterebilirler: Linux'ta anahtarlığın parolasıyla açılması, macOS'ta programın anahtar zinciri öğesini kullanıp kullanamayacağının sorulması. Eş yordam iptal edilince Linux'un istemi kaldırılır.

Her çağrı bir `Result` verir: Kotlin'de `getOrThrow()`, `getOrNull()`, `isSuccess` ve `exceptionOrNull()` ile okunur; Rust'ta nedenini söyleyen bir `Result<_, SecretStoreError>`'dür: `Locked`, `UserCanceled`, `Unavailable` (çalışan bir Secret Service yok, web), `TooLarge` (Windows bir gizli bilgi için en çok 2560 bayt saklar), `InvalidKey` ya da sistemin kendi sözleriyle `Platform`. `SecretStore("dev.example.other")` uygulamanınki yerine başka bir hizmetin gizli bilgileridir.

Değerler verildiği gibi saklanır: üstüne kendi şifrelemesini isteyen uygulama bunu `set`'ten önce, dilediği araçla yapar.

<!-- example: kr/platform/secrets.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.secrets.*
import dev.kompozr.ui.*

// A token kept in the system's secret store, under the app's id: its calls suspend and give a Result, and a key with
// nothing kept reads as null.
@Kompozable
fun TokenBox() {
    val store = remember { SecretStore() }
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf("") }
    Column {
        Button(onClick = {
            scope.launch {
                val saved = store.setString("token", "abc123")
                status = if (saved.isSuccess) "Saved" else "Not saved: ${saved.exceptionOrNull()}"
            }
        }) { Text("Save") }
        Button(onClick = {
            scope.launch {
                val read = store.getString("token")
                status = if (read.isSuccess) "Token: ${read.getOrThrow() ?: "none"}" else "Not read: ${read.exceptionOrNull()}"
            }
        }) { Text("Read") }
        Button(onClick = {
            scope.launch {
                status = if (store.delete("token").getOrThrow()) "Deleted" else "Nothing to delete"
            }
        }) { Text("Delete") }
        Text(status)
    }
}
```

<!-- example: rs/platform/secrets.rs -->
```rust
use kompoz::prelude::*;

// A token kept in the system's secret store, under the app's id: its calls are async and give a Result, and a key
// with nothing kept reads as None.
#[kompozable]
pub fn TokenBox() {
    let store = remember(SecretStore::new());
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            Button(
                on_click = {
                    let store = store.clone();
                    scope.launch({
                        status = match store.set_string("token", "abc123").await {
                            Ok(()) => "Saved".to_string(),
                            Err(e) => format!("Not saved: {e}"),
                        };
                    });
                },
                content = { Text("Save") },
            );
            Button(
                on_click = {
                    let store = store.clone();
                    scope.launch({
                        status = match store.get_string("token").await {
                            Ok(token) => format!("Token: {}", token.as_deref().unwrap_or("none")),
                            Err(e) => format!("Not read: {e}"),
                        };
                    });
                },
                content = { Text("Read") },
            );
            Button(
                on_click = {
                    let store = store.clone();
                    scope.launch({
                        status = match store.delete("token").await {
                            Ok(true) => "Deleted".to_string(),
                            Ok(false) => "Nothing to delete".to_string(),
                            Err(e) => format!("Not deleted: {e}"),
                        };
                    });
                },
                content = { Text("Delete") },
            );
            Text(status);
        },
    );
}
```

Web'in gizli bilgi deposu yoktur: bir sayfanın sakladığını kendi kökenindeki her betik okur; bu yüzden orada `isSupported()` yanlıştır ve her çağrı `Unavailable` yanıtını verir; bir web uygulamasının jetonları sunucunun oturumunda (bir `HttpOnly` çerezinde) tutulmalıdır. Bir Flatpak, Secret Service'e bildirimine yazılan `--talk-name=org.freedesktop.secrets` ile ulaşır. Bir test, sistemin deposu yerine bir `MemorySecretBackend` koyar (`setSecretBackend`).

## Ayarlar ve veriler: DataStore

`kompoz-datastore` (şemsiyenin `datastore` özelliği) Jetpack DataStore'dur: uygulamanın küçük verileri (ayarları, durumu, birkaç yapısı) kendine ait bir dosyada tutulur, bir akış olarak okunur ve işlemlerle değiştirilir. Her değişiklik tek başına çalışan bir oku-değiştir-yaz işlemidir: işlemler kendinden öncekileri bekler, dönüştürücü veriyi bir önceki işlemin bıraktığı gibi alır ve verdiği atomik olarak yazılır (önce eşitlenen bir geçici dosya, sonra dosyanın üstüne yeniden adlandırma); bu iş arayüz iş parçacığında değil, eş yordamların işçilerinde (`Dispatchers.IO`) yapılır. Başarısız bir yazma veriyi olduğu gibi bırakır. Bir veritabanı değildir: bir depo tek bir değer tutar ve her seferinde onu bütün olarak yazar; sınırsız büyüyen ya da sorgu isteyen veriler başka yerde tutulmalıdır.

**Preferences DataStore** türü belli anahtarları ve değerlerini şemasız tutar: anahtarları `booleanPreferencesKey`, `intPreferencesKey`, `longPreferencesKey`, `floatPreferencesKey`, `doublePreferencesKey`, `stringPreferencesKey`, `stringSetPreferencesKey` ve `byteArrayPreferencesKey` yapar; `preferencesDataStore("settings")` uygulamanın `settings.preferences_pb` deposudur ve her istendiğinde (hangi birleştirilebilir işlevde ya da iş parçacığında olursa olsun) aynı depodur. `data` bir `Flow<Preferences>`'dır: önce şimdiki veri, sonra yazılan her yeni değer; `prefs[KEY]` bir anahtarı okur (değeri yoksa ya da başka türdeyse null). `edit { it[KEY] = value }` onları değiştirir (`it -= KEY` birini, `it.clear()` hepsini siler) ve tercihleri diske yazıldıktan sonra verir; hiçbir şeyi değiştirmeyen bir dönüştürücü hiçbir şey yazmaz. `updateData { … }` genel biçimdir: bütün değer girer, yenisi çıkar ve dönüştürücü askıya alınabilir.

Birleştirilebilir bir işlevde kalıp `data.collectAsState(initial)`'dır; DataStore'un kendine ait bir birleştirilebilir arayüzü yoktur, gerekmez de. `data` her okunduğunda aynı akıştır, bu yüzden onu işlevin gövdesinde toplamak doğrudur; orada ondan yapılan bir akış (`data.map { it[KEY] }`) her yeniden birleştirmede yeni bir akıştır: onu `remember` ile saklayın ya da anahtarı aşağıdaki gibi toplanan tercihlerden okuyun. Bir birleştirmenin dışında tek bir değer için `data.first()` şimdiki veriyi okur.

<!-- example: kr/platform/datastore.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.datastore.*
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

// The app's settings in a Preferences DataStore: typed keys, the data collected as state, each change an edit (one
// atomic transaction, written off the UI thread). The app's store is `preferencesDataStore("settings")`.
val DarkTheme = booleanPreferencesKey("dark_theme")
val GridColumns = intPreferencesKey("grid_columns")

@Kompozable
fun SettingsScreen(settings: DataStore<Preferences>) {
    val prefs by settings.data.collectAsState(emptyPreferences())
    val scope = rememberCoroutineScope()
    val dark = prefs[DarkTheme] ?: false
    val columns = prefs[GridColumns] ?: 3
    Column {
        Button(onClick = { scope.launch { settings.edit { it[DarkTheme] = !dark } } }) {
            Text(if (dark) "Dark theme: on" else "Dark theme: off")
        }
        Button(onClick = {
            scope.launch { settings.edit { it[GridColumns] = (it[GridColumns] ?: 3) + 1 } }
        }) { Text("$columns columns") }
        Button(onClick = { scope.launch { settings.edit { it -= GridColumns } } }) { Text("Reset the columns") }
    }
}
```

<!-- example: rs/platform/datastore.rs -->
```rust
use kompoz::prelude::*;

// The app's settings in a Preferences DataStore: typed keys, the data collected as state, each change an edit (one
// atomic transaction, written off the UI thread). The app's store is `preferences_data_store("settings")`.
fn dark_theme() -> PreferencesKey<bool> {
    boolean_preferences_key("dark_theme")
}
fn grid_columns() -> PreferencesKey<i32> {
    int_preferences_key("grid_columns")
}

#[kompozable]
pub fn SettingsScreen(settings: DataStore<Preferences>) {
    let prefs = settings.data().collect_as_state(empty_preferences());
    let scope = remember_coroutine_scope();
    let dark = prefs.value().get(&dark_theme()).unwrap_or(false);
    let columns = prefs.value().get(&grid_columns()).unwrap_or(3);
    Column(
        content = {
            Button(
                on_click = {
                    let settings = settings.clone();
                    scope.launch({
                        if let Err(e) = settings.try_edit(|p| p.set(&dark_theme(), !dark)).await {
                            eprintln!("The setting wasn't saved: {e}");
                        }
                    });
                },
                content = { Text(if dark { "Dark theme: on" } else { "Dark theme: off" }) },
            );
            Button(
                on_click = {
                    let settings = settings.clone();
                    scope.launch({
                        // (`edit` throws what `try_edit` gives as an error, as Kotlin's)
                        settings
                            .edit(|p| {
                                let n = p.get(&grid_columns()).unwrap_or(3);
                                p.set(&grid_columns(), n + 1);
                            })
                            .await;
                    });
                },
                content = { Text(format!("{columns} columns")) },
            );
            Button(
                on_click = {
                    let settings = settings.clone();
                    scope.launch({
                        settings.edit(|p| *p -= &grid_columns()).await;
                    });
                },
                content = { Text("Reset the columns") },
            );
        },
    );
}
```

**Türü belli bir DataStore** uygulamanın kendi türünden tek bir değer tutar: `DataStoreFactory.create(serializer, produceFile = { dataStoreFile("places.json") })`, ya da uygulamanın tekil deposu için `dataStore("places.json", serializer)`. `Serializer<T>` dosya yokken değeri verir (`defaultValue`), onu okur ve yazar (`readFrom`, `writeTo`). `datastore-serde` özelliğiyle `JsonSerializer` her serde türünü (`#[derive(Serialize, Deserialize)]`) JSON olarak yazar; sonradan `#[serde(default)]` ile eklenen bir alan eski dosyaları da okur.

Bir serileştiricinin okuyamadığı baytlar bir `CorruptionException`'dır: deponun okumaları ve yazmaları onunla başarısız olur (akış onu fırlatır; akışın `catch { }`'i onu yakalar), meğer ki deponun verisi dosyanınkinin yerine geçen bir `ReplaceFileCorruptionHandler { emptyPreferences() }`'ı olsun. `DataMigration`'lar (`shouldMigrate`, `migrate`, `cleanUp`) ilk okuma verisini vermeden önce sırayla çalışır, sonuçları bir kez yazılır. Bir başarısızlık, Kotlin'deki gibi fırlatılır: `edit`, `updateData` ve akış, nesnesi `DataStoreError` (`Io`, `Corruption`, `IllegalState`) olan bir `IOException`, `CorruptionException` ya da `IllegalStateException` fırlatır; Rust'ta `try_edit` ve `try_update_data` onu bunun yerine bir `Result` olarak verir.

**Her dosyaya tek depo.** Bir dosyada etkin ikinci bir depo okuma ve yazmalarında başarısız olur (DataStore'daki gibi `IllegalStateException`); bu yüzden depoyu tekil tutun: `preferencesDataStore` ve `dataStore` bunu verir. Bir depo son kopyası bırakılana dek etkindir. **Tek süreç:** bir depo başka bir sürecin kendi dosyasına yazdıklarını görmez (DataStore'un `MultiProcessDataStoreFactory`'si yoktur); iki kez başlatılabilecek bir masaüstü uygulaması kendini tek örnekli yapar (yukarıdaki `App::single_instance`).

Dosyalar `dataStoreDirectory()` içindedir: Android'de uygulamanın `filesDir/datastore` klasörü, DataStore'un kendi klasörü; böylece androidx DataStore'un yazdığı bir dosya olduğu gibi okunur, tersi de geçerlidir (tercihler dosyası bayt bayt DataStore'un protokol arabelleğidir); Linux'ta `$XDG_CONFIG_HOME/<uygulama kimliği>/datastore` (`~/.config/…`), Windows'ta `%APPDATA%\<uygulama kimliği>\datastore`, macOS'ta `~/Library/Application Support/<uygulama kimliği>/datastore`; web'de sayfanın `localStorage`'ı (kökene göre tutulur, toplam birkaç megabayt). `dataStoreFile(name)` ve `preferencesDataStoreFile(name)` orada bir dosya verir.

## Titreşim

`LocalHapticFeedback`, Compose'daki gibi, sistemin kendi geri bildirimini anlamıyla ister. `LocalHapticEngine`, Apple'ın Core Haptics'i gibi, daha ileri gider: `perform` hazır etkileri verir (hafiften serte çarpmalar, seçim, başarı, uyarı, hata); `HapticPattern` ise uygulamanın kendi desenidir: zamanı, gücü (0 ile 1 arası) ve keskinliği (boğuk bir vuruş olan 0'dan net bir tık olan 1'e) belli vuruşlar (`HapticTransient`) ve süren titreşimler (`HapticContinuous`), bir de ikisini zamanla değiştiren eğriler. Desen kurulurken denetlenir: `HapticPattern::checked` yanlışı hata olarak verir, `HapticPattern(…)` fırlatır.

`rememberHapticPlayer` (ya da motorun `prepare` işlevi) deseni önceden hazırlar; `start` yalnızca sisteme haber verir. Yineleyen bir oynatıcı desenin `durationMillis` süresi dolunca baştan başlar; `intensity` ve `sharpness` değerleri çalarken değiştirilebilir. Aynı anda tek şey hissedilir: başlayan, ötekini durdurur; uygulama gizlenince hepsi durur.

<!-- example: kr/platform/haptics.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.haptics.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// Two taps, the second weaker and duller, every 0.9 seconds.
val heartbeat = HapticPattern(
    listOf(HapticTransient(), HapticTransient(timeMillis = 150, intensity = 0.6f, sharpness = 0.2f)),
    durationMillis = 900,
)

// A heart that is felt while it beats, as strongly as the slider says; saving is a ready-made effect.
@Kompozable
fun Heart() {
    val haptics = LocalHapticEngine.current
    val beat = rememberHapticPlayer(heartbeat, isLooping = true)
    val strength = rememberSliderState(value = 1f)
    Column {
        Button(onClick = { if (beat.isPlaying()) beat.stop() else beat.start() }) {
            Text(if (beat.isPlaying()) "Stop" else "Beat")
        }
        Slider(state = strength, onValueChange = {
            strength.value = it
            beat.intensity = it
        })
        Button(onClick = { haptics.perform(HapticEffect.Success) }) { Text("Save") }
        if (!haptics.capabilities().hasVibrator) Text("No vibrator here")
    }
}
```

<!-- example: rs/platform/haptics.rs -->
```rust
use kompoz::prelude::*;

// Two taps, the second weaker and duller, every 0.9 seconds.
fn heartbeat() -> HapticPattern {
    let first = HapticEvent { time_millis: 0, duration_millis: 0, intensity: 1.0, sharpness: 0.5 };
    let second = HapticEvent { time_millis: 150, intensity: 0.6, sharpness: 0.2, ..first };
    HapticPattern::checked(vec![first, second], vec![], Some(900)).expect("a pattern")
}

// A heart that is felt while it beats, as strongly as the slider says; saving is a ready-made effect.
#[kompozable]
pub fn Heart() {
    let haptics = LocalHapticEngine.current();
    let beat = remember_haptic_player(remember(heartbeat), is_looping = true);
    let strength = remember_slider_state(value = 1.0);
    Column(
        content = {
            Button(
                on_click = {
                    if beat.is_playing() {
                        beat.stop();
                    } else {
                        beat.start();
                    }
                },
                content = { Text(if beat.is_playing() { "Stop" } else { "Beat" }) },
            );
            StateSlider(
                strength.clone(),
                on_value_change = {
                    strength.set_value(it);
                    beat.set_intensity(it);
                },
            );
            Button(on_click = { haptics.perform(HapticEffect::Success) }, content = { Text("Save") });
            if !haptics.capabilities().has_vibrator {
                Text("No vibrator here");
            }
        },
    );
}
```

`capabilities()` aygıtın neler yapabildiğini söyler: titreşim motoru var mı, gücü ayarlanabiliyor mu, Android'in hazır vuruşlarından hangileri var. Android'de vuruşlar, varsa motorun kendi hazır vuruşlarıdır; süren titreşimlerin keskinliğine Android 16'da bunu yapabilen donanım uyar; gerisi güç basamaklarından ya da açıp kapamadan oluşur. Hissedilip hissedilmeyeceğine kullanıcının dokunma geri bildirimi ayarı karar verir. Web'de telefonun tarayıcısı motoru açıp kapar (Android'de Chrome), Linux telefonlarda feedbackd titretir, Mac'in izleme dörtgeni hazır etkileri verir; başka yerlerde çağrılar bir şey yapmaz ve `false` döner.

Motor, KompozR kütüphanesi `kompoz-haptics`'tir (şemsiye onu `kompoz::haptics` olarak sunar); bileşenlerin istediği, sistemin kendi geri bildirimi `LocalHapticFeedback` ise çekirdekte kalır. Android'de kütüphanenin Gradle modülü `:kompoz-haptics` izni bildirir (sıradan bir izindir, kullanıcıya sorulmaz); izin uygulamanın manifest'ine katılır. İzni birleşik manifest'inden çıkaran bir uygulamada hiçbir şey çalmaz, günlüğe iznin adını söyleyen bir satır yazılır ve `capabilities().isPermissionMissing` doğru olur:

```xml
<uses-permission android:name="android.permission.VIBRATE" />
```

## Yazıldıkça çalan ses

`AudioTrack`, Android'in akışla çalışan ses çıkışıdır: sesini kendisi üreten ya da alan bir uygulama (bir
sentezleyici, bir görüşme, ağdan gelen bir telefonun medya sesi) ona ham PCM örnekleri yazar; o da kendisine verileni
sırasıyla çalar. `AudioFormat.Builder` örnekleri tanımlar (`setSampleRate`; `CHANNEL_OUT_MONO`, `CHANNEL_OUT_STEREO`
ve ötekileriyle `setChannelMask`; `setEncoding`: 8, 16, 24 ve 32 bitlik tamsayılar ya da kayan noktalı sayılar),
`AudioAttributes.Builder` sesin ne olduğunu söyler (`setUsage`, `setContentType`, `FLAG_LOW_LATENCY`),
`AudioTrack.Builder` da parçayı bir arabellekle (`setBufferSizeInBytes`, en az `AudioTrack.getMinBufferSize(…)`)
`MODE_STREAM` kipinde kurar.

`play` çalmayı başlatır; `write` (bir `ByteArray`, `ShortArray` ya da `FloatArray`, bir başlangıç ve bir boyutla)
örnekleri arabelleğe koyar: `WRITE_BLOCKING` yer açılmasını bekler, `WRITE_NON_BLOCKING` sığanı alır ve ne kadarını
aldığını söyler. `pause` yazılanı bekletir, `flush` atar, `stop` önce sonuna kadar çalar, `release` çıkışı kapatır.
Arabellek boşalınca çıkış sessizlik çalar ve sürer (`getUnderrunCount` kaç kez olduğunu sayar);
`getPlaybackHeadPosition` ve `getTimestamp` hangi karenin duyulduğunu söyler. Bir parça her iş parçacığından
kullanılabilir.

<!-- example: kr/platform/audio_track.kr -->
```kotlin
package guide.platform

import dev.kompozr.audio.*

// A phone's media sound as it arrives over the network: 48 kHz mono 16-bit, played as it is written.
fun phoneSound(): AudioTrack {
    val format = AudioFormat.Builder()
        .setSampleRate(48000)
        .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
        .build()
    val attributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
        .build()
    val least = AudioTrack.getMinBufferSize(48000, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT)
    return AudioTrack.Builder()
        .setAudioAttributes(attributes)
        .setAudioFormat(format)
        .setBufferSizeInBytes(least * 10)
        .setTransferMode(AudioTrack.MODE_STREAM)
        .build()
}

// A tenth of a second of a quiet square wave (about 436 Hz), written as a chunk would arrive.
fun beep(track: AudioTrack): Int {
    val chunk = ShortArray(4800) { i -> if ((i / 55) % 2 == 0) 1000.toShort() else (-1000).toShort() }
    track.play()
    return track.write(chunk, 0, chunk.size)
}
```

<!-- example: rs/platform/audio_track.rs -->
```rust
use kompoz::prelude::*;

// A phone's media sound as it arrives over the network: 48 kHz mono 16-bit, played as it is written.
pub fn phone_sound() -> AudioTrack {
    let format = AudioFormatBuilder()
        .set_sample_rate(48_000)
        .set_channel_mask(AudioFormat::CHANNEL_OUT_MONO)
        .set_encoding(AudioFormat::ENCODING_PCM_16BIT)
        .build();
    let attributes = AudioAttributesBuilder()
        .set_usage(AudioAttributes::USAGE_MEDIA)
        .set_content_type(AudioAttributes::CONTENT_TYPE_MUSIC)
        .build();
    let least = AudioTrack::get_min_buffer_size(48_000, AudioFormat::CHANNEL_OUT_MONO, AudioFormat::ENCODING_PCM_16BIT);
    AudioTrackBuilder()
        .set_audio_attributes(attributes)
        .set_audio_format(format)
        .set_buffer_size_in_bytes(least * 10)
        .set_transfer_mode(AudioTrack::MODE_STREAM)
        .build()
}

// A tenth of a second of a quiet square wave (about 436 Hz), written as a chunk would arrive.
pub fn beep(track: &AudioTrack) -> i32 {
    let chunk: Vec<i16> = (0..4800).map(|i| if (i / 55) % 2 == 0 { 1000 } else { -1000 }).collect();
    track.play();
    track.write(&chunk, 0, chunk.len() as i32)
}
```

Her platform onu kendi çıkışında çalar: Linux'ta uygulama çalışırken yüklenen PulseAudio'nunkinde (PipeWire'ınkinde
de); akışın adı uygulamanınkidir ya da `setStreamName` ile verilir, rolü niteliklerden gelir (`media.role`: video,
müzik, oyun, telefon). Windows'ta WASAPI'nin paylaşılan kipinde, akışın türü niteliklerden gelir ve oturuma ad
verilir; macOS'ta Core Audio'nun varsayılan çıkışında; Android'de AAudio ile, niteliklerin kullanım ve içerik türü ve
başarım kipiyle (aygıtta varsa MMAP üzerinden düşük gecikme); web'de bir `AudioContext` üzerinde; başsız platformda
örnekleri gerçek zamanda çeken bir kaydedicide (`kompoz::audio::device::RecordingOutput`; bir sınama ona
`set_output_backend` ile kendi zamanını verir). Linux'ta PulseAudio yoksa `build()` `AudioTrackError.NoOutput` ile
başarısız olur. Medya motorunun kendi sesi de aynı çıkışlardan çalar. `MODE_STATIC`, `ByteBuffer` ile yazma,
işaretler ve döngü noktaları yoktur (sınırlara bakın).

Çıkış, KompozR kütüphanesi `kompoz-audio`'dur (şemsiyenin `audio` özelliği, `kompoz::audio`; `media` onun üstüne
kurulur). Android'de izin istemez. Her platformdaki çıkışı gerçek bir akışta sınanır
(`crates/libs/kompoz-audio/tests/audio_device.rs`; çıkış yoksa geçilir, `KOMPOZ_AUDIO_REQUIRED=1` ise başarısız olur;
Linux'ta yalnızca `KOMPOZ_AUDIO_SINK`'in adını verdiği boş çıkışa çalar, masaüstünün hoparlörlerine asla);
bir Android öykünücüsünde `cargo xtask android audio-check --wav <dosya>` o sınamayı AAudio'da çalıştırır ve tonunu
öykünücünün sesinde bulur; ses, QEMU'nun wav sürücüsüyle dosyaya yazılır (öykünücü başlarken
`QEMU_AUDIO_DRV=wav QEMU_WAV_PATH=<dosya>` verilir, `-noaudio` verilmez).

### Çıkış aygıtları ve yüksek çözünürlüklü çıkış

`AudioManager` çıkışları Android'in adlarıyla listeler: `getDevices(GET_DEVICES_OUTPUTS)` her biri için bir
`AudioDeviceInfo` verir — `id`, `productName`, `type` (`TYPE_BUILTIN_SPEAKER`, `TYPE_WIRED_HEADPHONES`,
`TYPE_BLUETOOTH_A2DP`, `TYPE_USB_DEVICE`, `TYPE_HDMI` …), `address`, `sampleRates`, `channelCounts` ve `encodings` —,
sistemin varsayılanı başta (`isDefault`, KompozR'ın). `registerAudioDeviceCallback` ile kaydedilen bir
`AudioDeviceCallback` gelen ve giden çıkışları (takılan kulaklık, bir Bluetooth hoparlör, bir USB DAC) arayüz iş
parçacığında duyar — Android'deki gibi önce hepsini —, varsayılan değişince de KompozR'ın
`onDefaultAudioDeviceChanged`'ini; `rememberAudioOutputDevices()` listeyi bir durum olarak verir, `LocalAudioManager` de
bir bileşenin okuduğu yöneticidir. `AudioTrack.setPreferredDevice(device)` bir izi bir çıkışa gönderir (`null`:
değiştikçe izlenen varsayılan; `getRoutedDevice` nerede çaldığını söyler); bir medya oynatıcının
`setPreferredAudioDevice`'ı (Media3'ün adı; `MediaPlaybackState` ve `AudioPlayer` üzerinde) aynısını onun sesi için yapar —
boşluksuz bir çalma listesinin sıradaki öğesi ve bir geçişin (crossfade) iki öğesi de dahil; liste çalarken seçilen başka
bir aygıt, sıraya alınmış öğeyi çalanın ardına bağlı tutar.

Yüksek çözünürlüklü çalma Android 14'ün tercih edilen karıştırıcı özellikleridir: `USAGE_MEDIA` ile
`setPreferredMixerAttributes(attributes, device, AudioMixerAttributes)` aygıttan bir biçimde — örnekleme hızı ve
kodlaması (16, 24, 32 bit tamsayı ya da kayan noktalı) — çalışmasını, `MIXER_BEHAVIOR_BIT_PERFECT` ile de örnekleri hiçbir
karıştırıcı değiştirmeden çalmasını ister; `getSupportedMixerAttributes(device)` aldıklarını listeler. Hızı verilmemiş
bir biçim (KompozR'ın) her akışın kendi hızı demektir: her dosya kendi hızında, yeniden örneklenmeden çalar.
`supports(AudioOutputFeature)` her platformda bir uygulamanın neyi sunabileceğini söyler (`DeviceList`,
`DeviceSelection`, `DeviceChanges`, `NativeSampleRate`, `HighBitDepth`, `ExclusiveMode`, `BitPerfect`, `OutputPicker`):
bir ayarlar sayfası "bit-perfect" düğmesini yalnızca bir anlamı olduğu yerde gösterir.

<!-- example: kr/platform/audio_devices.kr -->
```kotlin
package guide.platform

import dev.kompozr.audio.*

// The USB DAC among the outputs, if one is plugged in.
fun usbDac(manager: AudioManager): AudioDeviceInfo? =
    manager.getDevices(AudioManager.GET_DEVICES_OUTPUTS).firstOrNull {
        it.type == AudioDeviceInfo.TYPE_USB_DEVICE || it.type == AudioDeviceInfo.TYPE_USB_HEADSET
    }

// A track sent to the DAC, bit-perfect at each stream's own rate where the platform can (else mixed): whether it is.
fun playOnDac(manager: AudioManager, track: AudioTrack): Boolean {
    val dac = usbDac(manager) ?: return false
    track.setPreferredDevice(dac)
    if (!manager.supports(AudioOutputFeature.BitPerfect)) return false
    // (no rate set: the stream's own, each file's)
    val format = AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_24BIT_PACKED).build()
    val mixer = AudioMixerAttributes.Builder(format)
        .setMixerBehavior(AudioMixerAttributes.MIXER_BEHAVIOR_BIT_PERFECT)
        .build()
    val media = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build()
    return manager.setPreferredMixerAttributes(media, dac, mixer)
}
```

<!-- example: rs/platform/audio_devices.rs -->
```rust
use kompoz::prelude::*;

// The USB DAC among the outputs, if one is plugged in.
pub fn usb_dac(manager: &AudioManager) -> Option<AudioDeviceInfo> {
    manager
        .get_devices(AudioManager::GET_DEVICES_OUTPUTS)
        .into_iter()
        .find(|d| d.r#type() == AudioDeviceInfo::TYPE_USB_DEVICE || d.r#type() == AudioDeviceInfo::TYPE_USB_HEADSET)
}

// A track sent to the DAC, bit-perfect at each stream's own rate where the platform can (else mixed): whether it is.
pub fn play_on_dac(manager: &AudioManager, track: &AudioTrack) -> bool {
    let Some(dac) = usb_dac(manager) else { return false };
    track.set_preferred_device(Some(dac.clone()));
    if !manager.supports(AudioOutputFeature::BitPerfect) {
        return false;
    }
    // (no rate set: the stream's own, each file's)
    let format = AudioFormatBuilder().set_encoding(AudioFormat::ENCODING_PCM_24BIT_PACKED).build();
    let mixer = AudioMixerAttributesBuilder(format)
        .set_mixer_behavior(AudioMixerAttributes::MIXER_BEHAVIOR_BIT_PERFECT)
        .build();
    let media = AudioAttributesBuilder().set_usage(AudioAttributes::USAGE_MEDIA).build();
    manager.set_preferred_mixer_attributes(media, dac, mixer)
}
```

Her platformda:

- **Linux** (PulseAudio, PipeWire'ın pulse sunucusu): sink'ler, değişiklikleri (sunucunun aboneliği) ve varsayılan;
  bir iz ya da oynatıcı bir sink'e adıyla gönderilir (GStreamer'ın `pulsesink`'i, aygıt değişince taşınır). PipeWire'da
  bir akış kendi hızını ister (`node.rate`): `default.clock.allowed-rates` içinde varsa grafik dosyanın hızında çalışır
  (`NativeSampleRate`). PulseAudio ve PipeWire'ın pulse sunucusu kayan noktalı karıştırır: orada özel ya da bit-perfect
  akış yoktur.
- **Windows** (WASAPI): etkin çıkış uç noktaları, bildirimleri (`IMMNotificationClient`) ve varsayılan; bir iz bir uç
  noktaya kimliğiyle gönderilir. Özel kip (`ExclusiveMode`, `BitPerfect`) uç noktayı akışın hızında ve bit
  derinliğinde açar (aldığı ilk 16, 24 ya da 32 bit tamsayı), Windows'un karıştırıcısı ve ses düzeyi aradan çıkar: 16
  ya da 24 bitlik bir dosyanın örnekleri DAC'a değişmeden varır. Windows'un Media Foundation oynatıcısı aygıt seçemez
  (sesi varsayılanda kalır: `isAudioDeviceRouted` false); Media Foundation'ın çalmadıklarını çalan KompozR'ın kendi
  motoru seçebilir.
- **macOS** (Core Audio): çıkış aygıtları (UID'leri), aygıt listesinin ve varsayılanın dinleyicileri; bir iz bir
  aygıta bir HAL çıkış birimiyle, AVPlayer'ın sesi `audioOutputDeviceUniqueID` ile gönderilir. İstenen aygıt hızı iz
  çalarken aygıtın nominal hızı yapılır (öncekisi geri verilir); özel kip aygıtı hog kipinde alır ve fiziksel biçimini
  akışın tamsayılarına ayarlar: aygıtın kendi ses düzeyinde bit-perfect.
- **Android**: AudioManager'ın kendi aygıtları ve geri çağrısı (`:kompoz-audio` Gradle modülü); seçilen aygıtta
  (`setDeviceId`), akışın kodlamasında (24 ve 32 bit Android 12'den) AAudio akışı, aygıtta varsa özel (MMAP);
  dosyanın hızındaki karıştırıcı ve USB DAC'a bit-perfect çalma için `setPreferredMixerAttributes` (Android 14);
  ExoPlayer'ın `setPreferredAudioDevice`'ı.
- **Web**: `enumerateDevices`'ın ses çıkışları ve `devicechange`'leri; tarayıcıda olduğu yerde bir izin ya da medya
  öğesinin sesi `setSinkId` ile birine gönderilir (Chromium tabanlı tarayıcılar; medya öğeleri için Firefox);
  tarayıcının kendi seçicisi `selectAudioOutput` (`AudioManager.selectAudioOutput`, KompozR'ın: Firefox), aygıtlara
  adlarını da verir. Sayfanın bağlamı tarayıcının hızında çalışır: yüksek çözünürlüklü ya da bit-perfect çıkış yoktur.

Aygıtların sınamaları: sınamanın kendi ses sunucusunda `crates/libs/kompoz-audio/tests/audio_devices.rs` (boş sink'li özel
bir PipeWire: `KOMPOZ_PRIVATE_PULSE=1`; kullanıcının varsayılanına ya da hızlarına asla dokunmaz), `FakeAudioDevices`
ile birim sınamaları.

## QR kodları ve kamera

`kompoz-qr` QR kodlarını alexzhirkevich'in qrose'u gibi çizer (Compose'un kendisinde yoktur): `rememberQrCodePainter(data) { … }` kodun bir `Painter`'ıdır; seçenekleri qrose'daki gibi kurulur — `shapes { }` (koyu ve açık pikseller, gözlerin topları ve çerçeveleri, kodun kendi dış çizgisi), `colors { }` (düz, kurulan, rastgele ve resimli fırçalar), `logo { }` (ortada bir painter; çevresi tam temizlenir ya da değdiği pikseller bırakılır), `background { }`, hata düzeltme düzeyi (`Auto` logo varken onu yükseltir) ve dört göz. KompozR kodun çevresine bir sessiz bölge ekler (`quietZone`: kodun çevresinde o kadar açık modül; qrose'daki gibi varsayılan olarak hiç yoktur): standart 4 modül ister; kodun çevresi açık renk değilse okuyucunun ona ihtiyacı vardır.

`QrScanner(onResult, onCancel)` aygıtın kamerasından kod okur: yerini bir vizörün altında kameranın görüntüsüyle doldurur, her kareyi geldikçe UI iş parçacığının dışında okur ve okunan her kodu, görüşte kaldığı sürece bir kez `onResult`'a verir. Kamera iznini kendisi ister: kullanıcıya hiç sorulmadıysa hemen; bir "hayır"dan sonra nedenini söyler ve yeniden sormak için bir düğme gösterir; kalıcı bir "hayır"dan sonra sistem ayarlarına giden bir düğme gösterir (uygulama geri geldiğinde izne yeniden bakar); kamera yoksa bunu söyler. Kapatma düğmesi ve sistemin geri hareketi `onCancel`'ı çağırır; kamera yalnızca uygulama öndeyken çalışır. Kodlayıcı ve çözücü KompozR'ın kendisinindir, saf Rust'tır; Play hizmetleri ya da ML Kit kullanılmaz: `decodeQrCode(bitmap)` bir resmi de okur.

<!-- example: kr/platform/qr.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.qr.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A pairing screen: this device's link as a QR code (qrose's rounded pixels and round eyes, in green), and a button
// that scans the other device's code instead; the scanner asks for the camera itself.
@Kompozable
fun Pairing(link: String) {
    var scanning by remember { mutableStateOf(false) }
    var paired by remember { mutableStateOf("") }
    val code = rememberQrCodePainter(link) {
        shapes {
            darkPixel = QrPixelShape.roundCorners()
            ball = QrBallShape.circle()
        }
        colors {
            dark = QrBrush.solid(Color(0xFF1B5E20))
        }
    }
    Column {
        if (scanning) {
            QrScanner(onResult = { paired = it.text; scanning = false }, onCancel = { scanning = false },
                      modifier = Modifier.size(300.dp))
        } else {
            Image(code, contentDescription = "Pairing code", modifier = Modifier.size(200.dp))
            Button(onClick = { scanning = true }) { Text("Scan") }
        }
        if (paired.isNotEmpty()) Text("Paired with $paired")
    }
}
```

<!-- example: rs/platform/qr.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

// A pairing screen: this device's link as a QR code (qrose's rounded pixels and round eyes, in green), and a button
// that scans the other device's code instead; the scanner asks for the camera itself.
#[kompozable]
pub fn Pairing(link: String) {
    let mut scanning = remember(mutable_state_of(false));
    let mut paired = remember(mutable_state_of(String::new()));
    let code = remember_qr_code_painter(link, |o: &mut QrOptionsBuilderScope| {
        o.shapes(|s| {
            s.set_dark_pixel(QrPixelShape.round_corners());
            s.set_ball(QrBallShape.circle());
        });
        o.colors(|c| c.set_dark(QrBrush.solid(Color::from_argb(0xFF1B_5E20))));
    });
    Column(
        content = {
            if scanning {
                QrScanner(
                    on_result = |result: QrScanResult| {
                        paired = result.text;
                        scanning = false;
                    },
                    on_cancel = { scanning = false },
                    modifier = Modifier.size(300.dp()),
                );
            } else {
                Image(Rc::new(code.clone()), Some("Pairing code".into()), modifier = Modifier.size(200.dp()));
                Button(on_click = { scanning = true }, content = { Text("Scan") });
            }
            if !paired.is_empty() {
                Text(format!("Paired with {paired}"));
            }
        },
    );
}
```

Kamera `LocalCamera`'nınkidir (`isAvailable()`, `permission()`, `requestPermission()`, `start(request, sink)`): Android'de Camera2, macOS'ta AVFoundation, Windows'ta Media Foundation, Linux'ta V4L2; web'de ve ekransız çalışmada kamera yoktur. Kamera, KompozR kütüphanesi `kompoz-camera`'dır (şemsiye onu `kompoz::camera` olarak sunar; `kompoz-qr` onu kullanır). Android'de izni ve uygulamanın kamerasız da çalıştığını onun Gradle modülü `:kompoz-camera` bildirir (tehlikeli bir izindir: tarayıcı kullanıcıya çalışırken sorar); bunlar uygulamanın manifest'ine katılır; macOS'ta Info.plist kameranın neden kullanıldığını söyler (`NSCameraUsageDescription`); bu yokken sormak sistemin uygulamayı kapatmasına yol açacağından KompozR sormaz, kamera kullanılamaz ve günlük nedenini söyler:

```xml
<uses-permission android:name="android.permission.CAMERA" />
<uses-feature android:name="android.hardware.camera.any" android:required="false" />
```

## Uygulamanın bildirimleri ve uzun işler

`LocalNotificationManager` uygulamanın kendi bildirimleridir, Android'in `NotificationManager`'ı gibi (masaüstlerinin tepsisi için bir tepsi simgesinin `sendNotification`'ı da vardır). Bunlar KompozR kütüphanesi `kompoz-notifications`'tır (`kompoz::notifications`; `kompoz::ui::notifications` olarak da erişilir), Android modülü `:kompoz-notifications`. `notify(id, Notification(…))` bir bildirim gösterir ya da aynı kimlikle gösterileni yerinde değiştirir (metnini, ilerlemesini), yeniden uyarmadan; `cancel(id)` onu kaldırır. Bir `Notification`'ın başlığı, metni ve türü dışında birkaç düğmesi (`actions = listOf(NotificationAction(id, title))`), bir ilerlemesi (`progress`: `NotificationProgress(progress, max = 100, indeterminate = false)`), bir `channelId`'si, `ongoing`'i (kullanıcı onu kaydırıp atamaz) ve bir `largeIcon`'ı (bir `ImageBitmap`: metninin yanında kendi resmi, Android'in `setLargeIcon`'ı gibi: bir kişinin fotoğrafı, bir albümün kapağı) olabilir. `createNotificationChannel(NotificationChannel(id, name, importance))` bir Android kanalı yapar (başka yerlerde sessiz bir kanalın bildirimleri ses çıkarmaz). `requestPermission()` kullanıcıya sorar (yanıtlayana dek bekler; izin verdiyse `true`), `areNotificationsEnabled()` izin verip vermediğini söyler.

Kullanıcının bir bildirimle yaptığı, en son oluşturulan `NotificationActionHandler`'a bir `NotificationActionEvent` olarak gelir: bildirimin kimliği ve düğmenin `actionId`'si (bildirimin kendisi tıklandıysa boş: `isDefault()`). Hiçbiri oluşturulmamışken gelen olaylar birini bekler; platform hangi iş parçacığında söylerse oradan gelirler.

`startForegroundJob(id, notification, cancelTitle = …, serviceType = …) { … }` uzun bir işi (bir kopyalama, bir yükleme) kendi iş parçacığında çalıştırır; onu İptal düğmeli, süren bir bildirim gösterir. Lambdasında `setProgress(progress, max)`, `setIndeterminate()`, `setMessage(…)` ve `setTitle(…)` bildirimi günceller (saniyede en çok birkaç kez), `isCancelled()` kullanıcının (ya da uygulamanın: `job.cancel()`) onu iptal edip etmediğini söyler, `sleep(ms)` bekler, iptal edilince erken uyanır. Verdiği `ForegroundJob` durumunu söyler (`state()`) ve bitişini bekler (`join()`: `Completed`, `Cancelled` ya da lambda paniklediyse `Failed`); bildirim iş bitince kaldırılır.

`launchForegroundJob(id, notification, cancelTitle = …, serviceType = …) { … }` aynı uzun işi arayüz iş parçacığının bir eşyordamı olarak çalıştırır: lambdası askıya alınır, `delay(ms)` ile bekler (`sleep` ile değil: o arayüz iş parçacığını tutar), ağır işi `withBackground`'a verir; arayüz bu arada sürer. Bildirim, İptal düğmesi, Android'in ön plan hizmeti ve `ForegroundJob` yukarıdaki gibidir. İptal edilince, iptal edilen bir eşyordam gibi bir sonraki askıya alınışında durur. Sayfanın bir işe verecek iş parçacığı olmayan webde ilerlemesi görünen bir işin yolu budur (aşağıda); başka yerlerde ikisi de olur.

<!-- example: kr/platform/notifications.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// Copies files as a long job: its progress in an ongoing notification (on Android a foreground service), with a
// Cancel button there. When it is done, a notification with two buttons; what the user presses comes back here.
@Kompozable
fun Copier(files: Int) {
    val notifications = LocalNotificationManager.current
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf("Idle") }
    NotificationActionHandler { event ->
        status = if (event.isDefault()) "Opened" else "Pressed ${event.actionId}"
    }
    Column {
        Text(status)
        Button(onClick = {
            scope.launch {
                notifications.requestPermission()
                val job = notifications.startForegroundJob(1, Notification("Copying", "$files files"), cancelTitle = "Cancel") {
                    var i = 0
                    while (i < files && !isCancelled()) {
                        setProgress(i, files)
                        setMessage("File ${i + 1} of $files")
                        sleep(2) // (the copying of a file)
                        i++
                    }
                }
                status = "Copying"
                status = if (job.join() == ForegroundJobState.Completed) {
                    notifications.notify(2, Notification("Copied", "$files files",
                        actions = listOf(NotificationAction("open", "Open"), NotificationAction("undo", "Undo"))))
                    "Copied"
                } else "Cancelled"
            }
        }) { Text("Copy") }
    }
}
```

<!-- example: rs/platform/notifications.rs -->
```rust
use kompoz::prelude::*;

// The job's work, on its own thread: its progress and text in the notification, stopped where it is cancelled.
fn copy(job: &ForegroundJobScope, files: i32) {
    let mut i = 0;
    while i < files && !job.is_cancelled() {
        job.set_progress(i, files);
        job.set_message(format!("File {} of {files}", i + 1));
        job.sleep(2); // (the copying of a file)
        i += 1;
    }
}

// Copies files as a long job: its progress in an ongoing notification (on Android a foreground service), with a
// Cancel button there. When it is done, a notification with two buttons; what the user presses comes back here.
#[kompozable]
pub fn Copier(files: i32) {
    let notifications = LocalNotificationManager.current();
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of("Idle".to_string()));
    NotificationActionHandler(|event| {
        status = if event.is_default() { "Opened".to_string() } else { format!("Pressed {}", event.action_id) };
    });
    Column(
        content = {
            Text(status);
            Button(
                on_click = {
                    let notifications = notifications.clone();
                    scope.launch({
                        notifications.request_permission().await;
                        let job = notifications.start_foreground_job(
                            1,
                            Notification("Copying", format!("{files} files")),
                            cancel_title = "Cancel".to_string(),
                            work = move |job| copy(job, files),
                        );
                        status = "Copying".to_string();
                        status = if job.join().await == ForegroundJobState::Completed {
                            let actions = vec![NotificationAction("open", "Open"), NotificationAction("undo", "Undo")];
                            notifications
                                .notify(2, Notification("Copied", format!("{files} files"), actions = actions));
                            "Copied".to_string()
                        } else {
                            "Cancelled".to_string()
                        };
                    });
                },
                content = { Text("Copy") },
            );
        },
    );
}
```

Android'de iş KompozR'ın ön plan hizmetinde çalışır; böylece kullanıcı başka yerdeyken sistem uygulamanın sürecini çalıştırmayı sürdürür: `ForegroundServiceType.DataSync` (varsayılan: aktarımlar için; Android 15 bu hizmetlere günde altı saat verir) ya da `ShortService` (birkaç dakika, kısa sürede bitmesi gereken işler için; kendi izni yoktur). Sistem hizmeti durdurursa (süresi dolduysa) işler iptal edilir. Bildirimler Android 13+'ta `POST_NOTIFICATIONS` ister; `requestPermission()` onu sorar (daha eskilerde verilmiştir). İzinleri, hizmeti ve yayınlarının alıcısını `:kompoz-notifications` modülünün manifest'i bildirir, bunlar uygulamanınkine katılır (iznin etkinliği çekirdeğindir); uygulamanın manifest'i hiçbirini bildirmez:

```xml
<uses-permission android:name="android.permission.POST_NOTIFICATIONS" />
<!-- startForegroundJob için: -->
<uses-permission android:name="android.permission.FOREGROUND_SERVICE" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE_DATA_SYNC" />
```

Google Play, ön plan hizmeti bildiren uygulamalara nedenini sorar (Play Console'un ön plan hizmeti beyanı). Uzun iş çalıştırmayan bir uygulama hizmeti ve iki iznini birleşik manifest'inden çıkarabilir:

```xml
<service android:name="dev.kompozr.notifications.KompozNotifications$JobService" tools:node="remove" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE" tools:node="remove" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE_DATA_SYNC" tools:node="remove" />
```

Bildirimlerin küçük simgesi beyaz bir zildir; bir uygulama kendininkini `<application>`'ının `dev.kompozr.notification_icon` meta-data'sıyla (bir drawable: uygulamanın işaretinin beyaz bir silueti; durum çubuğu yalnızca saydamlığını çizer, başlatıcı simgesinin alınmamasının nedeni budur) verir. Bir bildirime tıklamak uygulamayı açar ve işleyiciye söylenir; düğmeleri uygulamayı açmadan söylenir.

Bir bildirim her platformda, hiçbir ayar gerekmeden uygulamanın kendi simgesini gösterir. Linux'ta bu, uygulamanın kurulu olduğu simgedir: `[package.metadata.kompoz]`'daki kimliği, `kompoz package linux`'un masaüstü girdisine (`<id>.desktop`, `Icon=<id>`) ve hicolor simgelerine verdiği ad, bildirimin `app_icon`'ı ve `desktop-entry` ipucudur; böylece sunucu bildirimi uygulamaya bağlar. Kurulmamış bir paketin (açılmış bir .tar.gz, bir AppImage) programının yanındaki simgesi dosya olarak gönderilir. Derleme klasöründen çalıştırılan bir uygulamanın (`cargo run`) kurulu simgesi yoktur: uygulamanın simgesi (aşağıda) bildirimin resmi olarak, türünün simgesi (`dialog-information`, `dialog-warning`, `dialog-error`) de simgesi olarak gönderilir. Simgesi kuruluyken bir uyarının ya da bir hatanın metninin yanındaki resim türünün simgesidir. Flatpak içinde portal Flatpak'in simgesini gösterir. Windows'ta paketlenmiş bir uygulamanın toast'ları paketinin logosunu, paketlenmemiş birininkiler AppUserModelID'siyle kaydedilen simgeyi gösterir (uygulamanın aşağıdaki simgesi; önbellek klasörüne PNG olarak yazılır). macOS'ta Bildirim Merkezi uygulama paketinin simgesini gösterir (paketsiz bir programın `osascript` ile gösterilen bildirimleri Script Editor'ünküdür). Android'de yukarıdaki küçük simge; web'de sayfanın simgesi (`<link rel="icon">`'u). Bir bildirimin `largeIcon`'ı metninin yanında gösterilir: Linux'ta `image-data` ipucu (portalda `icon`), Windows'ta `appLogoOverride`, macOS'ta bir ek (yalnızca uygulama paketinden: `osascript` göstermez), Android'de `setLargeIcon`, web'de `icon`; her yönde en çok 256 piksel olarak gönderilir.

Sistemin uygulama için kendi simgesini bilmediği yerde (Linux'ta derleme klasöründen çalışan, Windows'ta paketlenmemiş bir uygulama) uygulamanın simgesi üç kaynaktan ilk bulunanıdır: uygulamanın kendi simgesi, `application(icon = …)`'a (`singleWindowApplication`'ın `icon`'ı gibi bir `Painter`) ya da `App::new(…).icon(painter)`'a verilen; yoksa simgesi olan ilk `Window`'unun `icon`'ı; o da yoksa ilk `Tray`'inin `icon`'ı. Böylece penceresiz başlayan bir uygulamanın (arka planda, yalnızca tepsi simgesiyle) da simgesi olur. Her biri verildiği anda geçerlidir: uygulamanın kendi simgesi başlangıcından, bir pencereninki pencere çizildiğinde değil oluşturulduğunda (gizliyken de). Bu yüzden hemen, pencereyi isteyen oluşturmada gönderilen bir bildirimde de simge vardır. Compose'da böyle bir parametre yoktur (bir Android uygulamasının simgesi manifest'indeki `android:icon`'dur, bir masaüstü uygulamasınınki paketlemesininki): KompozR'ınki, uygulama isterse aynı yerden, kendi manifest'inden gelir. `kompoz::app_icon!()`, `[package.metadata.kompoz]`'daki `icons`'un paketler için saydığı PNG'lerden birini derleme sırasında programa gömer (varsayılanı `icons/*.png`: en az 128 piksel genişliğindekilerin en küçüğü, yoksa en büyüğü; hiç yoksa boş), `App::new(…).icon_bytes(kompoz::app_icon!())` de onu uygulamanın kendi simgesi yapar: hiçbir çizici yokken hemen çözülür, böylece penceresiz bir `cargo run` bile ilk anından paketlerinin simgesine sahip olur. Resmi yalnızca makroyu yazan uygulama taşır.

Linux'ta onları masaüstünün bildirim sunucusu gösterir (`org.freedesktop.Notifications`: eylemleri varsa düğmeler, `value` ipucunu çiziyorsa ilerleme çubuğu, yoksa metinde yüzde); Flatpak içinde portalınki (`org.freedesktop.portal.Notification`). Windows'ta uygulamanın AppUserModelID'siyle toast'lardır (paketlenmemiş bir uygulamanınki ilk bildirimde kullanıcı için kaydedilir), ilerleme çubukları yerinde güncellenir. macOS'ta Bildirim Merkezi'nindir, uygulamanın paketinden (düğmeler kategorilerle; ilerleme metinde); paketsiz bir program onları `osascript` ile gösterir, düğmesiz ve güncellemesiz. Web'de kullanıcı izin verdiyse Notification API'ninkidir: düğme ve ilerleme çubuğu yoktur. Bir kimlikle ilk gösterilen bildirim ekrana çıkar (sessiz bir kanalınki sessizce); bir güncelleme, aynı etiketle yeniden gösterilen bildirimdir, öncekinin yerini sessizce alır (`renotify: false`), ilerleme metninde yazılıdır — Windows'taki Chrome ve Edge böyle bir güncellemeyi, webin istediği gibi, ekrana çıkarmadan bildirim merkezine koyar: ekrana çıkan bildirim ilk hâlinde kalırken bildirim merkezi ilerlemeyi gösterir (KompozR web'de ilerlemeyi ekrana çıkan bildirimlerle göstermez; bu bilerek böyle). Sayfa bir kimliğin bildirimini en çok saniyede bir gösterir, son durumu her zaman. Sayfa gizliyken (sekmesi arka planda, penceresi simge durumunda ya da örtülü: bildirimlere bakılırken) uygulamanın eşyordamları sürer — tarayıcı o sırada kare çizmez, ama gecikmeleri zamanında dolar, sayfayı bir worker'ın zamanlayıcısı uyandırır —, böylece bir ilerleme gösterilmeye devam eder. `launchForegroundJob`'un bir işi ilerlemesini masaüstlerindeki gibi zamanla gösterir, bitince son durumunu dört saniye. `startForegroundJob`'unki sayfanın iş parçacığında çalışır, `sleep`'i beklemez: işi sayfanın tek bir turunda sonuna kadar çalışır; bu yüzden bildirimi işin bittiği yerle (son ilerlemesi ve metniyle) bir kez ekrana çıkar ve dört saniye sonra kaldırılır; aradaki ilerlemesi görünmez. Bkz. [KompozR'ın yapmadıkları](../../limits.tr.md).

## Çalışma zamanı izinleri ve tüm dosyalara erişim

`LocalPermissions` uygulamanın izinleridir, Android'deki gibi. Bir izin Android'in manifest'inin onu adlandırdığı gibi adlandırılır: `Manifest.permission.CAMERA`, `RECORD_AUDIO`, `ACCESS_FINE_LOCATION`, `POST_NOTIFICATIONS`, `READ_MEDIA_IMAGES`… (başka her ad da alınır: bir uygulamanın kendi izni, daha yeni bir Android'inki). `status(permission)` bir `PermissionStatus`'tur: `Granted`, `NotDetermined` (henüz sorulmadı), `Denied` (kullanıcı hayır dedi ve yeniden sorulabilir: önce nedenini söyleyin), `DeniedPermanently` (artık yalnızca sistemin ayarları verebilir), `Unavailable` (manifest onu bildirmiyor ya da işe yarayacağı bir şey yok). `request(permissions)` birkaçını birden sorar ve kullanıcı yanıtlayana dek askıya alınır; `openAppSettings()` sistem ayarlarının uygulamaya ait sayfasını açar.

Bir oluşturulabilir işlevde Accompanist'in yoluyla: `rememberPermissionState(permission) { granted -> … }` `status`'u okunan (`isGranted`, `shouldShowRationale`, `isPermanentlyDenied`, `canRequest`) ve `launchPermissionRequest()`'i bir olay işleyicisinden çağrılan bir durum verir; `rememberMultiplePermissionsState(permissions) { result -> … }` aynısını birkaçı için verir (`permissions`, `allPermissionsGranted`, `revokedPermissions`, `shouldShowRationale`, `launchMultiplePermissionRequest()`; sonuç, sorulan her iznin verilip verilmediğinin bir eşlemidir). İkisi de uygulama ön plana dönünce durumlarını yeniden okur: kullanıcı bu arada onları ayarlarda değiştirmiş olabilir.

<!-- example: kr/platform/permissions.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A photo button that needs the camera: asked for on the first press, a word on why after a no, the app's settings
// after a no for good. As the user comes back from the settings, the status is read again.
@Kompozable
fun PhotoButton() {
    val camera = rememberPermissionState(Manifest.permission.CAMERA)
    val permissions = LocalPermissions.current
    Column {
        when {
            camera.status.isGranted -> Text("Camera ready")
            camera.status.shouldShowRationale -> {
                Text("The camera takes the photo")
                Button(onClick = { camera.launchPermissionRequest() }) { Text("Ask again") }
            }
            camera.status.isPermanentlyDenied ->
                Button(onClick = { permissions.openAppSettings() }) { Text("Open settings") }
            else -> Button(onClick = { camera.launchPermissionRequest() }) { Text("Take a photo") }
        }
    }
}
```

<!-- example: rs/platform/permissions.rs -->
```rust
use kompoz::prelude::*;

// A photo button that needs the camera: asked for on the first press, a word on why after a no, the app's settings
// after a no for good. As the user comes back from the settings, the status is read again.
#[kompozable]
pub fn PhotoButton() {
    let camera = remember_permission_state(ManifestPermission::CAMERA.to_string());
    let permissions = LocalPermissions.current();
    Column(
        content = {
            let status = camera.status();
            if status.is_granted() {
                Text("Camera ready");
            } else if status.should_show_rationale() {
                Text("The camera takes the photo");
                Button(on_click = { camera.launch_permission_request() }, content = { Text("Ask again") });
            } else if status.is_permanently_denied() {
                Button(
                    on_click = {
                        permissions.open_app_settings();
                    },
                    content = { Text("Open settings") },
                );
            } else {
                Button(on_click = { camera.launch_permission_request() }, content = { Text("Take a photo") });
            }
        },
    );
}
```

Android'de bir istek sistemin iletişim kutusudur; onu KompozR'ın saydam bir etkinliği gösterir (kameranın ve bildirimlerin istekleri de ondan geçer); uygulamanın manifest'i sorduğu her izni bildirir. Masaüstlerinde ve web'de yalnızca kameranın ve bildirimlerin izinleri platformundur: kameranınki `kompoz-camera` kütüphanesinindir (macOS'ta AVFoundation'ın yetkisi, Windows'ta gizlilik ayarı, Linux'ta aygıt dosyasının izni; kamerası olmayan web'de `Unavailable`), bildirimlerinki `kompoz-notifications` kütüphanesinin (macOS, web). Orada öteki her izin verilmiş okunur: bir masaüstü uygulaması kullanıcısının haklarına sahiptir.

Tüm dosyalara erişim (`MANAGE_EXTERNAL_STORAGE`, Android 11 ve sonrası) başka türlü sorulur: iletişim kutusu yok, kullanıcının onu uygulama için açtığı sistem ayarları sayfası var. `requestAllFilesAccess()` onu açar ve kullanıcı dönene dek askıya alınır; uygulamanın o zaman erişimi olup olmadığını verir; `isExternalStorageManager()` bunu her an söyler. Android 10'da depolama izinlerini sorar; macOS'ta Tam Disk Erişimi'dir (Sistem Ayarları'ndaki bölmesi); Linux'ta ve Windows'ta kullanıcının kendi hakları, verilmiş. Uygulamanın manifest'i onu bildirir:

```xml
<uses-permission android:name="android.permission.MANAGE_EXTERNAL_STORAGE" />
```

Google Play `MANAGE_EXTERNAL_STORAGE`'ı yalnızca asıl işi onu gerektiren uygulamaların (dosya yöneticileri, yedekleme, virüs koruması, belge yöneticileri) Play Console'un izin beyanıyla bildirmesine izin verir; ötekiler reddedilir. Yalnızca kendi dosyalarını ya da kullanıcının ortam dosyalarını okuyan bir uygulamanın ona gereksinimi yoktur.

## Depolama birimleri

`LocalStorageManager` (Android'in `StorageManager`'ı gibi; `kompoz-storage-volumes` kütüphanesi, `storage-volumes` özelliği) sistemin depolama birimlerini listeler: `storageVolumes`, `primaryStorageVolume` ve `storageVolumeOf(path)`. Bir `StorageVolume`'un `id`'si, `uuid`'si, `description`'ı (sistemin gösterdiği gibi: "Dahili depolama", "SanDisk", bir sürücünün etiketi), `directory`'si, `isPrimary`, `isRemovable`, `isEmulated` olup olmadığı, `state`'i (`Mounted`, `MountedReadOnly`, `Unmounted`, `Checking`, `Ejecting`, `Removed`, `BadRemoval`, `Unmountable`, `Locked` (şifreli, anahtarı verilmemiş), `Unknown`), `kind`'ı (`Internal`, `SdCard`, `Usb`, `Network`, `Optical`, `Other`), `fileSystem`'i, `totalBytes` ve `freeBytes`'ı vardır. `rememberStorageVolumes()` listeyi bir durum olarak verir, bir kart ya da sürücü takılıp çıkarıldıkça güncel tutulur; `StorageVolumeChangeHandler { change -> … }`'a her değişiklik söylenir (`StorageVolumeChange.Mounted`, `Unmounted`, `Changed`).

<!-- example: kr/platform/storage_volumes.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.storage.volumes.*
import dev.kompozr.ui.*

// The drives a backup can go to: the removable ones, each with its free space, the list kept up to date as drives
// come and go; a line says what changed last.
@Kompozable
fun BackupTargets() {
    val volumes by rememberStorageVolumes()
    var last by remember { mutableStateOf("") }
    StorageVolumeChangeHandler { change ->
        last = when (change) {
            is StorageVolumeChange.Mounted -> "${change.volume.description} plugged in"
            is StorageVolumeChange.Unmounted -> "${change.volume.description} taken out"
            is StorageVolumeChange.Changed -> "${change.volume.description} changed"
        }
    }
    Column {
        val drives = volumes.filter { it.isRemovable && it.isMounted() }
        if (drives.isEmpty()) Text("Plug in a drive")
        for (drive in drives) {
            Text("${drive.description}: ${drive.freeBytes / 1000000} MB free")
        }
        Text(last)
    }
}
```

<!-- example: rs/platform/storage_volumes.rs -->
```rust
use kompoz::prelude::*;

// The drives a backup can go to: the removable ones, each with its free space, the list kept up to date as drives
// come and go; a line says what changed last.
#[kompozable]
pub fn BackupTargets() {
    let volumes = remember_storage_volumes();
    let mut last = remember(mutable_state_of(String::new()));
    StorageVolumeChangeHandler(|change| {
        last = match change {
            StorageVolumeChange::Mounted(v) => format!("{} plugged in", v.description),
            StorageVolumeChange::Unmounted(v) => format!("{} taken out", v.description),
            StorageVolumeChange::Changed(v) => format!("{} changed", v.description),
        };
    });
    Column(
        content = {
            let drives: Vec<StorageVolume> =
                volumes.get().into_iter().filter(|v| v.is_removable && v.is_mounted()).collect();
            if drives.is_empty() {
                Text("Plug in a drive");
            }
            for drive in drives {
                Text(format!("{}: {} MB free", drive.description, drive.free_bytes / 1_000_000));
            }
            Text(last);
        },
    );
}
```

Android'de bunlar StorageManager'ın birimleridir (bir kartın ya da USB sürücünün yolundan okumak tüm dosyalara erişim ister); Android 11 ve sonrasında `StorageVolumeCallback`'i (öncesinde ortam yayınları) değişiklikleri söyler. Linux'ta bir dosya yöneticisinin gösterdiği bağlamalardır (GIO'nun kuralları: kök, `/media`, `/run/media`, `/mnt` ve ev klasörü altına bağlananlar, çıkarılabilir ortamlar ve ağ paylaşımları), `/proc/self/mountinfo` üzerinden izlenir; Windows'ta harfi olan sürücüler, `WM_DEVICECHANGE` ile izlenir; macOS'ta NSFileManager'ın bağlı birimleri, NSWorkspace'in bildirimleriyle izlenir. Web'de hiç yok (`isAvailable()` yanlış). Bkz. [KompozR'ın yapmadıkları](../../limits.tr.md).

### Bağlama, ayırma ve çıkarma

Bir dosya yöneticisi onları listelemekle kalmaz: `storage.mount(volume)` bir birimi bağlar (dosyalarının artık
nerede olduğunu verir), `unmount(volume)` onu ayırır ve sürücüyü takılı bırakır, `eject(volume)` sürücüsünü
çıkarmaya hazırlar ("güvenle kaldır": sürücüdeki her birim ayrılır, şifreli olan kilitlenir, sonra ortam çıkarılır ya
da sürücünün gücü kesilir), `unlock(volume, passphrase)` da `Locked` (şifreli) bir birimi uygulamanın kullanıcıya
sorduğu parolayla açar ve açtığı birimi verir, sıradaki iş onu bağlamaktır. Her biri bitene dek askıya alınır (sistem
bu arada kullanıcıdan kimlik doğrulaması isteyebilir) ve hatası neden olmadığını söyleyen bir `Result` verir:
`StorageVolumeError.Busy` (platform söyleyebiliyorsa onu meşgul tutan süreçlerle: bir `StorageVolumeProcess`'in
`pid`'i, `name`'i ve `commandLine`'ı), `NotAuthorized`, `Cancelled` (istem kapatıldı), `NotSupported`, `Locked`,
`WrongPassphrase`, `NotFound` ya da `Failed`. Bir birime şimdi ne yapılabileceği onun `actions`'ıdır
(`volume.can(StorageVolumeAction.Eject)`: sistemin kendi birimleri için hiçbir şey); platformun genel olarak ne
yapabildiği `storage.supports(StorageVolumeAction.Mount)`'tur.

<!-- example: kr/platform/storage_drives.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.storage.volumes.*
import dev.kompozr.ui.*

// A file manager's drives: each one something can be done to, with the buttons its state offers. An eject is "safely
// remove" (every volume on the drive unmounted first); a busy drive says who keeps it so.
@Kompozable
fun Drives() {
    val volumes by rememberStorageVolumes()
    val storage = LocalStorageManager.current
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf("") }
    Column {
        for (volume in volumes.filter { it.actions.isNotEmpty() }) {
            Text(volume.description)
            if (volume.can(StorageVolumeAction.Mount)) {
                Button(onClick = {
                    scope.launch {
                        val mounted = storage.mount(volume)
                        status = if (mounted.isSuccess) "Mounted at ${mounted.getOrThrow()}" else "Not mounted: ${mounted.exceptionOrNull()}"
                    }
                }) { Text("Mount") }
            }
            if (volume.can(StorageVolumeAction.Eject)) {
                Button(onClick = {
                    scope.launch {
                        val ejected = storage.eject(volume)
                        status = if (ejected.isSuccess) "Safe to remove" else "Not ejected: ${ejected.exceptionOrNull()}"
                    }
                }) { Text("Eject") }
            }
        }
        Text(status)
    }
}
```

<!-- example: rs/platform/storage_drives.rs -->
```rust
use kompoz::prelude::*;

// A file manager's drives: each one something can be done to, with the buttons its state offers. An eject is "safely
// remove" (every volume on the drive unmounted first); a busy drive says who keeps it so.
#[kompozable]
pub fn Drives() {
    let volumes = remember_storage_volumes();
    let storage = LocalStorageManager.current();
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            for volume in volumes.get().into_iter().filter(|v| !v.actions.is_empty()) {
                Text(volume.description.clone());
                if volume.can(StorageVolumeAction::Mount) {
                    Button(
                        on_click = {
                            let (storage, volume) = (storage.clone(), volume.clone());
                            scope.launch({
                                status = match storage.mount(&volume).await {
                                    Ok(directory) => format!("Mounted at {directory}"),
                                    Err(e) => format!("Not mounted: {e}"),
                                };
                            });
                        },
                        content = { Text("Mount") },
                    );
                }
                if volume.can(StorageVolumeAction::Eject) {
                    Button(
                        on_click = {
                            let (storage, volume) = (storage.clone(), volume.clone());
                            scope.launch({
                                status = match storage.eject(&volume).await {
                                    Ok(()) => "Safe to remove".to_string(),
                                    Err(e) => format!("Not ejected: {e}"),
                                };
                            });
                        },
                        content = { Text("Eject") },
                    );
                }
            }
            Text(status);
        },
    );
}
```

Linux bunu sistem veriyolundaki UDisks2 ile yapar (GNOME'un ve KDE'nin dosya yöneticileri gibi): takılı ama bağlı
olmayan sürücüler ve kilitli şifreli birimler de listelenir (`Unmounted`, `Locked`), sistemin ilkesi istiyorsa polkit
kullanıcıya sorar, meşgul bir birimin süreçleri de altında dosya açık tutan, kullanıcının kendi süreçleridir. Windows
her birimi kendisi bağlar: çıkarılabilir bir sürücünün birimi Explorer'ın "Çıkar"ı gibi ayrılır (ortamı çıkarılır),
sürücüsü de "Donanımı Güvenle Kaldır" gibi çıkarılır; hiçbir şey bağlanmaz ya da kilidi açılmaz. macOS Finder gibi
ayırır ve çıkarır (NSFileManager: birimi meşgul tutan süreç adıyla söylenir) ve DiskArbitration'ın bildiği bağlı
olmayan diskleri bağlar; şifreli bir birimin kilidi açılmaz. Android birimlerini kendisi bağlar: orada da web'de
olduğu gibi her işlem için `supports` yanlıştır.

## Ekrandayken bir yayını yanıtlamak

Başka bir uygulama, sizinki ekrandayken ona bir şey sorabilir: hemen yanıtlanmasını beklediği sıralı bir yayınla (örneğin bir paylaşım uygulamasının bir dosya yöneticisine seçili dosyaları sorması). `kompoz-broadcast` kütüphanesi (`broadcast` özelliği) Android'in alıcılarını Compose kodunun kaydettiği gibi sunar: `object : BroadcastReceiver() { override fun onReceive(context: Context, intent: Intent) { … } }`, bir `LifecycleResumeEffect` içinde `ContextCompat.registerReceiver(context, receiver, IntentFilter(action), permission, null, ContextCompat.RECEIVER_EXPORTED)` (ya da `context.registerReceiver(receiver, filter, flags)`) ile kaydedilir ve `onPauseOrDispose { context.unregisterReceiver(receiver) }` içinde kaydı silinir; bağlam `LocalContext.current`'tır. `onReceive` içinde alıcı `Intent`'i okur (`action`, `getStringExtra`, `getStringArrayListExtra`, `extras` …) ve sonucu Android'in alıcıları gibi verir: `resultCode = Activity.RESULT_OK`, `resultData`, `setResultExtras(bundleOf(anahtar to değer, …))`, `getResultExtras(true)`, `setResult(code, data, extras)`, `abortBroadcast()`. Bir `IntentFilter`'ın eylemleri, kategorileri, veri şemaları ve `priority`'si vardır; verilen izin, gönderenin alıcıya ulaşmak için sahip olması gereken izindir.

<!-- example: kr/platform/broadcast.kr -->
```kotlin
package guide.platform

import dev.kompozr.broadcast.*
import dev.kompozr.lifecycle.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A file manager's answer to another app's ordered broadcast: while the app is on screen (resumed), a receiver of
// FLUNG — only senders holding the permission reach it — answers there and then with the selected files' URIs.
@Kompozable
fun FlingAnswer(selected: List<String>) {
    val context = LocalContext.current
    val currentSelected by rememberUpdatedState(selected)
    LifecycleResumeEffect(context) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                resultCode = Activity.RESULT_OK
                setResultExtras(bundleOf("com.plyg.airlink.extra.URIS" to currentSelected.toMutableList()))
            }
        }
        ContextCompat.registerReceiver(
            context, receiver, IntentFilter("com.plyg.airlink.action.FLUNG"),
            "com.plyg.permission.AIRLINK_API", null, ContextCompat.RECEIVER_EXPORTED,
        )
        onPauseOrDispose { context.unregisterReceiver(receiver) }
    }
    Text("${selected.size} selected")
}
```

<!-- example: rs/platform/broadcast.rs -->
```rust
use kompoz::prelude::*;
use kompoz::ui::configuration::Context;

// A file manager's answer to another app's ordered broadcast: while the app is on screen (resumed), a receiver of
// FLUNG — only senders holding the permission reach it — answers there and then with the selected files' URIs.
#[kompozable]
pub fn FlingAnswer(selected: Vec<String>) {
    let context = LocalContext.current();
    let current_selected = remember_updated_state!(selected.clone());
    LifecycleResumeEffect(
        context.clone(),
        effects = move |scope: &LifecycleResumePauseEffectScope| {
            let current_selected = current_selected.clone();
            let receiver = BroadcastReceiver::from_fn(move |receiver: &BroadcastReceiver, _: &Context, _: &Intent| {
                receiver.set_result_code(Activity::RESULT_OK);
                let extras = Bundle::new();
                extras.put_string_array_list("com.plyg.airlink.extra.URIS", Some(current_selected.get()));
                receiver.set_result_extras(Some(extras));
            });
            ContextCompat::register_receiver_with_permission(
                &context,
                &receiver,
                &IntentFilter::with_action("com.plyg.airlink.action.FLUNG"),
                Some("com.plyg.permission.AIRLINK_API"),
                None,
                ContextCompat::RECEIVER_EXPORTED,
            );
            let context = context.clone();
            scope.on_pause_or_dispose(move |_| context.unregister_receiver(&receiver))
        },
    );
    Text(format!("{} selected", selected.len()));
}
```

`onReceive` UI iş parçacığında çalışır (Android'in ana iş parçacığı, alıcının kaydedildiği yer); bu yüzden uygulamanın durumunu o anki hâliyle okur ve yanıtı, döner dönmez yayının sonucu olur: hiçbir iş parçacığı beklenmez. `rememberUpdatedState`, ekran açıkken bir kez kaydedilen alıcıya en son değeri verir. Android'de her alıcı, uygulamanın bağlamıyla kaydedilen bir `BroadcastReceiver`'dır (Android 13'ten önce dışa açık olmayan bir alıcıya, `ContextCompat`'ın yaptığı gibi androidx'in `DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` izni verilir); gönderenin sahip olduğu izni uygulama kendi manifestinde bildirir (`<uses-permission>`), imza izninde uygulama iznin sahibiyle aynı imzayı taşımalıdır. Bir sonucun ekleri Android'in kendi türlerinden bir `Bundle` olarak geçer. Masaüstlerinde ve web'de yayın yoktur: kayıt bir şey yapmaz, hiçbir alıcı çağrılmaz. Testler bir `FakeBroadcasts` kurar (`set_broadcast_receivers_backend`) ve uygulamaya yayınları kendileri gönderir. `Intent` ve `IntentFilter` kompoz-intent'indir; `broadcast` onu getirir ve yeniden dışa aktarır (`kompoz_broadcast::Intent` aynı türdür): bir `Intent` verisinin türü ve bileşeniyle, bir `IntentFilter` veri türleriyle geçer (aşağıda "Başka bir uygulamanın ekranını başlatmak"). Bkz. [KompozR'ın yapmadıkları](../../limits.tr.md).

## JSON

`kompoz-json` kütüphanesi (`json` özelliği) kotlinx.serialization.json'ın öğe API'sidir; JSON'ı öğeler olarak okuyan ve yazan Kotlin kodu `import kotlinx.serialization.json.*` ile olduğu gibi taşınır: `Json.parseToJsonElement(metin)` bir belgeyi (katı RFC 8259: yorum yok, sondaki virgül yok, tırnaksız anahtar ya da değer yok, belgeden sonra bir şey yok) bir `JsonElement`'e okur — bir `JsonObject` (anahtarları kendi sıralarıyla; `nesne["anahtar"]`, `keys`, `entries`, `containsKey` … ile okunur), bir `JsonArray` (bir liste: `dizi[0]`, `map { … }` …), bir `JsonPrimitive` ya da `JsonNull`. Her değer olması gereken tür olarak okunur: `element.jsonObject`, `.jsonArray`, `.jsonPrimitive` (değilse bir `IllegalArgumentException`), `primitive.content`, `contentOrNull`, `int`, `long`, `double`, `boolean` ve bunların `…OrNull`'ları, `isString`. `buildJsonObject { put(anahtar, değer); putJsonObject(anahtar) { … }; putJsonArray(anahtar) { … } }` ve `buildJsonArray { add(değer) … }` bir öğe kurar; `toString()` onu kotlinx'in kaçışlarıyla tek satıra yazar. `Json { prettyPrint = true }.encodeToString(JsonElement.serializer(), element)` onu insanlar için yazar (`prettyPrintIndent` de var).

<!-- example: kr/platform/json.kr -->
```kotlin
package guide.platform

import kotlinx.serialization.json.*

// One request of a local API that speaks a JSON object per line (Konrul's): built, written on one line; its answer
// read as elements — what is there, looked up by key, each value as the type it should be.
fun requestLine(id: Int, method: String, visibleOnly: Boolean): String {
    val request = buildJsonObject {
        put("id", id)
        put("method", method)
        putJsonObject("params") {
            put("visibleOnly", visibleOnly)
        }
    }
    return request.toString()
}

fun deviceNames(answerLine: String): List<String> {
    val answer = Json.parseToJsonElement(answerLine).jsonObject
    val devices = answer["result"]?.jsonArray ?: return emptyList()
    return devices.map { it.jsonObject["name"]?.jsonPrimitive?.content ?: "?" }
}

// The same element written for people to read.
fun pretty(answerLine: String): String {
    val answer = Json.parseToJsonElement(answerLine)
    return Json { prettyPrint = true }.encodeToString(JsonElement.serializer(), answer)
}
```

<!-- example: rs/platform/json.rs -->
```rust
use kompoz::prelude::*;

// One request of a local API that speaks a JSON object per line (Konrul's): built, written on one line; its answer
// read as elements — what is there, looked up by key, each value as the type it should be.
pub fn request_line(id: i32, method: &str, visible_only: bool) -> String {
    let request = build_json_object(|o| {
        o.put("id", id);
        o.put("method", method);
        o.put_json_object("params", |p| {
            p.put("visibleOnly", visible_only);
        });
    });
    request.to_string()
}

pub fn device_names(answer_line: &str) -> Vec<String> {
    let answer = Json.parse_to_json_element(answer_line).json_object();
    let Some(devices) = answer.get("result").map(|r| r.json_array()) else { return Vec::new() };
    devices
        .iter()
        .map(|d| d.json_object().get("name").map(|n| n.json_primitive().content()).unwrap_or_else(|| "?".into()))
        .collect()
}

// The same element written for people to read.
pub fn pretty(answer_line: &str) -> String {
    let answer = Json.parse_to_json_element(answer_line);
    Json::new(|j| j.pretty_print = true).encode_to_string_with(JsonElement::serializer(), &answer)
}
```

Bir sayı metnini korur (`12345678901234567890`, `1e2`): sayı olarak okunana kadar hiçbir şey kaybolmaz ve okunduğu gibi geri yazılır. JSON olmayan bir belge kotlinx'in `SerializationException`'ını fırlatır (Rust'ta `try_parse_to_json_element` bir `JsonDecodingException` verir): iletisi neyin yanlış olduğunu ve nerede olduğunu söyler — bayt konumu, yol (`$.result[2].name`), satır ve sütun — çevresindeki metinle birlikte. Diziler ve nesneler 512 düzey iç içe olabilir; daha derin bir belge okunmaz, reddedilir. `json-serde` özelliğiyle öğeler serde'nin `Serialize` ve `Deserialize`'ıdır; kendi serde türleri olan bir Rust uygulaması için.

Bir Rust uygulamasının kendi türleri `#[derive(Serializable)]` ile kotlinx'in `@Serializable` sınıflarıdır: `Json.encode_to_string(&değer)` birini yazar, `Json.decode_from_string::<T>(metin)` onu geri okur, `Json::new(|j| { j.ignore_unknown_keys = true; j.encode_defaults = true; })` onları `Json { … }` gibi yapılandırır — bir yapı özelliklerinin bir nesnesidir, birim değişkenli bir enum girdisinin adı, alanları olan bir enum mühürlü bir sınıf (`{"type":"file_offer",…}`); kotlinx'in `@SerialName`, `@Transient`, varsayılan değerler, `@EncodeDefault` ve `@JsonClassDiscriminator`'ı nitelik olarak vardır. Serde'den geçen bir uygulamanın biçimleri için metin bayt bayt serde_json'ınkidir; böylece uygulama serde kullanan sürümleriyle konuşmayı sürdürür: [türlü JSON başvurusu](../../reference/tr/json-serialization.md) her niteliği, yapılandırmayı, yanlarında serde'nin niteliklerini ve metinlerin ayrıldığı yerleri anlatır. Kotlin sözdiziminin `@Serializable` sınıfları savedstate'indir; hoşgörülü kip de KompozR'da yoktur: bkz. [KompozR'ın yapmadıkları](../../limits.tr.md).

### Rust'ın kendi biçimleri ve serde_json'ın `Value`'sundan geçiş

Kotlin öğeleri kurucularla kurar ve güvenli çağrılarla okur, çünkü sözdiziminde başka bir şey yoktur; Rust'ta bir yazım biçimi, dizinleme ve ödünç alma vardır ve kompoz-json'ın bunlara ait biçimleri kotlinx'inkilerin yanında durur; böylece JSON'ını serde_json'ın `Value`'su olarak tutan bir Rust uygulaması, kodunun biçimi değişmeden öğelere geçer:

- `json_of!` bir öğeyi JSON olarak yazar: `json_of!({ "id": id, "method": "devices.list", "params": { "online": true, "name": name }, "fields": ["name", "address"] })`, `buildJsonObject { put("id", id); … putJsonObject("params") { … }; putJsonArray("fields") { … } }`'un kurduğunu kurar (üyeleri yazıldıkları sırayla). Bir değer `null`, iç içe bir nesne ya da dizi veya değeri bir öğe olan herhangi bir Rust ifadesidir — bir metin (`&str`, `String`, `Cow<str>`), herhangi bir tamsayı ya da kayan noktalı sayı, bir `bool`, bir `Option` (yoksa `null`), bir `Vec`, bir dilim ya da bir dizi, metin anahtarlı bir `HashMap` ya da `BTreeMap`, bir `JsonElement`, `JsonObject` ya da `JsonArray` veya bunlardan birine bir başvuru. Bir anahtar bir metin ya da metin veren herhangi bir ifadedir (`name: 1`, `format!("k{i}"): 2`); sondaki virgüle izin verilir. Adı `json!` değil `json_of!`'dur (Kotlin'in `listOf`'u, `mapOf`'u gibi): geçiş sürerken ikisine birden sahip bir uygulama birini ötekiyle hiç karıştırmaz ve `kompoz::json` kütüphanenin modülü olarak kalır.
- Değiştirmek: kotlinx'in `JsonObject`'i salt okunur bir eşlemdir, paylaşılır ve yerinde hiç değişmez; Kotlin onu kopyalayarak değiştirir — `JsonObject(obj.toMutableMap().apply { put("k", v) })` —, bu yüzden Rust'ınki `obj.to_mutable_map()`'tir: bir `MutableJsonObject` (`put`, `put_all`, `remove`, `get`, `get_mut`, olmayan bir üyeyi koyan `m["k"] = v`), `into_json_object()` ile (kopyasız) yeniden bir nesne yapılır. `into_mutable_map()` başka hiçbir şeyin paylaşmadığı bir nesneyi (yeni okunmuş birini) kopyalamadan alır. Bir kerede değişmiş bir kopya Kotlin'in `obj + ("k" to v)` ve `obj - "k"`'sıdır: `obj.plus("k", v)`, `obj.minus("k")`; bir dizininkiler `array.to_mutable_list()` (bir `Vec`), `JsonArray::from(list)` ile geri dönüş ve `array.plus(e)`'dir.
- Paniksiz okumak: `element["result"]["devices"][0]`, orada bir şey olmadığında — olmayan bir üye, aralık dışında bir dizin, bir metne, bir sayıya ya da null'a atılan bir adım — serde_json'ın dizinlemesinde olduğu gibi `JsonNull`'dır; öğede, değer orada değilse ya da istenen türde değilse hiçbir şey vermeyen okuyucular vardır: öğenin kendisinde kotlinx'in `jsonPrimitive.…OrNull`'ları (`content_or_null`, `int_or_null`, `long_or_null`, `double_or_null`, `float_or_null`, `boolean_or_null`: bir ilkelin içeriği kotlinx'in okuduğu gibi okunur, `"12"` metni de bir `Int`'tir) ve JSON türününkiler (`as_str`, `as_i64`, `as_u64`, `as_f64`, `as_bool`: serde_json'ınkiler gibi, metin yalnızca bir metinden, sayı yalnızca bir sayıdan). `e["a"]["b"].int_or_null()`, Kotlin'in `e.jsonObject["a"]?.jsonObject?.get("b")?.jsonPrimitive?.intOrNull`'udur.

serde_json'ın her çağrısı ve kompoz-json'daki biçimi:

| serde_json | kompoz-json |
|---|---|
| `Value`, `Value::Null` | `JsonElement`, `JsonNull` |
| `Value::Object(map)`, `Value::Array(vec)` | `JsonElement::Object(object)`, `JsonElement::Array(array)` |
| `Value::String`, `Value::Number`, `Value::Bool` | `JsonElement::Primitive(p)`: `e.is_string()`, `e.is_number()`, `e.is_boolean()` |
| `json!({ "a": x, "b": [1, null] })` | `json_of!({ "a": x, "b": [1, null] })` |
| `serde_json::from_str::<Value>(metin)` | `Json.try_parse_to_json_element(metin)` (nerede olduğunu söyleyen bir `JsonDecodingException`); `.unwrap_or_default()`, serde_json'ınki `Value::Null` olduğu gibi `JsonNull`'dır |
| `value.to_string()`, `serde_json::to_string(&value)` | `element.to_string()` |
| `serde_json::to_string_pretty(&value)` | `Json::new(\|j\| j.pretty_print = true).encode_to_string(&element)` (kotlinx'teki gibi düzey başına dört boşluk) |
| `v["a"]["b"]`, `v[0]`, `v.get("a")` | aynısı: `e["a"]["b"]`, `e[0]` (bir şey olmadığında `JsonNull`), `e.get("a")` (`Option<&JsonElement>`) |
| `v.as_str()`, `as_i64()`, `as_u64()`, `as_f64()`, `as_bool()` | aynı adlar; üslü yazılmış bir tamsayı (`1e3`), kotlinx'in okuduğu gibi bir tamsayıdır |
| `v.is_null()`, `is_object()`, `is_array()`, `is_string()`, `is_number()`, `is_boolean()` | aynı adlar |
| `v.as_object()`, `v.as_array()` | aynı adlar: `Option<&JsonObject>` (`get`, `iter`, `keys`, `len`), `Option<&JsonArray>` (bir dilim: `iter`, `len`, `first`) |
| `v.as_object_mut()`, `let Value::Object(mut m) = v` | `let JsonElement::Object(o) = e else { … }; let mut m = o.into_mutable_map()` (başka hiçbir şey paylaşmıyorsa kopyasız) ya da bir kopya için `object.to_mutable_map()` |
| `v["k"] = x.into()`, `m.insert("k".into(), x)`, `m.remove("k")` | `m["k"] = x.into()`, `m.put("k", x)`, `m.remove("k")` (ötekiler sıralarını korur) |
| değişmiş nesne bir değer olarak: `v` | `m.into_json_object()`, `JsonElement::from(m)` |
| `Value::from(vec)`, `Value::Array(vec)` | `JsonElement::from(vec)`, `JsonArray::from(vec)` |
| `Value::from(map)` (`String` anahtarlı bir eşlem) | `JsonElement::from(map)`, `JsonObject::from(map)` (metin anahtarlı bir `HashMap` ya da `BTreeMap`) |
| `serde_json::to_string(&my_struct)`, `from_str::<MyStruct>(metin)` (bir `#[derive(Serialize, Deserialize)]` türü) | `#[derive(Serializable)]`: `json.encode_to_string(&v)`, `json.try_decode_from_string::<MyStruct>(metin)`, aynı metin (serde niteliklerinin her birinin karşılığı [türlü JSON başvurusunda](../../reference/tr/json-serialization.md)) |
| `serde_json::to_value(&v)`, `from_value::<T>(value)` | `json.encode_to_json_element(&v)`, `json.try_decode_from_json_element::<T>(&öğe)` |

Farklı olan: bir öğe paylaşılır ve değişmez — bir kopyası bir başvuru sayacı adımıdır, böylece bir iş parçacığında okunan bir belge arayüz iş parçacığına bütün olarak gider — ve yalnızca kopyası üzerinden değişir; bir nesne üyelerini geldikleri sırayla tutar (serde_json'ınki bunu yalnızca `preserve_order` özelliğiyle yapar); bir sayı metnini korur, böylece `18446744073709551615`'in `as_u64`'ü tamdır ve bir tamsayı okunduğu gibi geri yazılır.

## Başka bir uygulamanın yerel API'siyle konuşmak

Başkalarına yerel bir API sunan bir uygulama genellikle platformun bir kanalı üzerinden satır başına bir JSON nesnesi konuşur: Linux'ta ve macOS'te bir Unix soketi, Windows'ta adlandırılmış bir boru, Android'de bir içerik sağlayıcı. Örneğin Konrul'unki: bir istek `{"id":1,"method":"status"}` tek satır olarak yazılır, yanıtı `{"id":1,"result":"ready"}` tek satır olarak okunur.

Android'de bir sağlayıcının yöntemi, Android'deki gibi `context.contentResolver.call(Uri.parse("content://<yetki>"), yöntem, arg, extras)` ile çağrılır: istek satırı `arg`'a girer, yanıt `Bundle` içinde döner (Konrul'unki `"response"` içinde). `ContentResolver` ve `Uri` (`android.net.Uri`: `Uri.parse`, `getAuthority()`, `getPathSegments()`, `getQueryParameter(anahtar)`, `Uri.encode` …) KompozR'ın kendisinindir; `Bundle` yaşam döngüsü kütüphanesininkidir (`getString`, `bundleOf` …). Çağrı sağlayıcı yanıtlayana kadar bekler, bu da saniyeler sürebilir; bu yüzden UI iş parçacığının dışında yapılır (`withContext(Dispatchers.IO)`); UI iş parçacığında yapılırsa Android'deki gibi çalışır ve dönene kadar kareyi tutar. Android'inki gibi fırlatır: kurulu hiçbir uygulamada o yetki yoksa bir `IllegalArgumentException`, sağlayıcı bu uygulamanın çağırmasına izin vermiyorsa bir `SecurityException`, yoksa sağlayıcının kendi istisnası (Rust'ta `try_call` her birini bir `ContentResolverError` olarak verir).

<!-- example: kr/platform/provider_call.kr -->
```kotlin
package guide.platform

import android.net.Uri
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*
import dev.kompozr.lifecycle.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// Another app's local API on Android (Konrul's): one JSON request in a content provider call's arg, its JSON answer
// in the bundle's "response" — called off the UI thread, as a provider may take seconds to answer. Null when the app
// isn't installed (IllegalArgumentException) or doesn't let this one call (SecurityException).
suspend fun konrulRequest(context: Context, method: String): JsonObject? {
    val line = buildJsonObject {
        put("id", 1)
        put("method", method)
    }.toString()
    val resolver = context.contentResolver
    val response = withContext(Dispatchers.IO) {
        try {
            resolver.call(Uri.parse("content://com.plyg.airlink.api"), "request", line, null)?.getString("response")
        } catch (e: IllegalArgumentException) {
            null
        } catch (e: SecurityException) {
            null
        }
    } ?: return null
    return Json.parseToJsonElement(response).jsonObject
}

@Kompozable
fun KonrulStatus() {
    val context = LocalContext.current
    var status by remember { mutableStateOf("Asking Konrul…") }
    LaunchedEffect(context) {
        val answer = konrulRequest(context, "status")
        status = answer?.get("result")?.jsonPrimitive?.content ?: "Konrul isn't there"
    }
    Text(status)
}
```

<!-- example: rs/platform/provider_call.rs -->
```rust
use kompoz::prelude::*;
use kompoz::ui::configuration::Context;

// Another app's local API on Android (Konrul's): one JSON request in a content provider call's arg, its JSON answer
// in the bundle's "response" — called off the UI thread, as a provider may take seconds to answer. None when the app
// isn't installed or doesn't let this one call (the call's error).
pub async fn konrul_request(context: &Context, method: &str) -> Option<JsonObject> {
    let line = build_json_object(|o| {
        o.put("id", 1);
        o.put("method", method);
    })
    .to_string();
    let resolver = context.content_resolver();
    let response = with_context_background(Dispatchers::IO, move || async move {
        let uri = Uri::parse("content://com.plyg.airlink.api");
        let answer = resolver.try_call(&uri, "request", Some(&line), None).ok().flatten();
        answer.and_then(|a| a.get_string("response"))
    })
    .await?;
    Json.try_parse_to_json_element(&response).ok().map(|e| e.json_object())
}

#[kompozable]
pub fn KonrulStatus() {
    let context = LocalContext.current();
    let status = remember(|| mutable_state_of("Asking Konrul…".to_string()));
    let s = status.clone();
    LaunchedEffect(context.clone(), async move {
        let answer = konrul_request(&context, "status").await;
        s.set(
            answer
                .and_then(|a| a.get("result"))
                .map(|r| r.json_primitive().content())
                .unwrap_or_else(|| "Konrul isn't there".into()),
        );
    });
    Text(status.get());
}
```

Android 11'den beri bir uygulama yalnızca adını verdiği uygulamaları görür: başkasının sağlayıcısını çağıran uygulama onu manifestinin `<queries>` kısmında adlandırır (`<provider android:authorities="com.plyg.airlink.api" />`) ve sağlayıcının istediği izne sahip olur (`<uses-permission>`). Masaüstlerinde ve web'de içerik sağlayıcı yoktur: çağrı `UnsupportedOperationException` fırlatır. Testler bir `FakeContentProviders` kurar (`set_content_resolver_backend`); sağlayıcıları testin dediği gibi yanıtlar.

Linux'ta ve macOS'te aynı satırlar bir Unix soketinden, Windows'ta adlandırılmış bir borudan, Rust'ın standart kütüphanesiyle geçer: `std::os::unix::net::UnixStream::connect(yol)` ve `std::fs::OpenOptions::new().read(true).write(true).open(r"\\.\pipe\<ad>")`; her satır `write_all` ile yazılır, bir `std::io::BufReader`'ın `read_line`'ıyla geri okunur, sonra `Json.parseToJsonElement` ile çözümlenir. KompozR'ın bunlar için kendi satır protokolü yardımcısı yoktur: Kotlin sözdiziminden uygulamanın bir Rust işleviyle ulaşılır.

## Dosyaların türleri ve simgeleri

`mime` kütüphanesi (kompoz-mime crate'i) Android'in `MimeTypeMap`'i ve `URLConnection`'ın tahminleridir, her platformda aynı tablo: `MimeTypeMap.getSingleton().getMimeTypeFromExtension("pdf")` `"application/pdf"`'tir; `getExtensionFromMimeType`, `hasMimeType`, `hasExtension` ve `MimeTypeMap.getFileExtensionFromUrl(url)` Android'dekiler gibidir. `guessContentTypeFromName(name)` bir adı okur (uzantısını, `.tar.gz` gibi olanları ve `Makefile`, `Dockerfile`, `.bashrc` gibi adları); `guessContentTypeFromBytes(bytes)` bir dosyanın ilk baytlarını okur — resimler, ses ve video kapsayıcıları, PDF, ZIP ve ondan yapılan biçimler (APK, JAR, OpenDocument ve Office dosyaları, EPUB), arşivler, çalıştırılabilir dosyalar, yazı tipleri, SQLite ve metin (bir betiğin `#!`'i, HTML, SVG, XML, bir takvim, bir kişi kartı, öteki metinler `text/plain` olarak) —; `guessContentTypeFromFile(path)` ikisini de yapar, bir klasörün türü `MIME_TYPE_DIR`'dir (`inode/directory`; Android'in kendi `vnd.android.document/directory`'si `ANDROID_MIME_TYPE_DIR`). FileKit'in `PlatformFile.mimeType()`'ı da aynı tabloyu okur.

Linux'ta `kompoz`'un `mime-shared-mime-info` özelliği (kompoz-mime'ın `shared-mime-info`'su) önce masaüstünün kendi MIME veritabanını yanıtlatır; böylece bir dosyanın türü, masaüstünün dosya yöneticilerinin gösterdiği türdür: XDG veri dizinlerinin paylaşılan MIME bilgisi (`~/.local/share/mime`, sonra `$XDG_DATA_DIRS`'teki her dizinin `mime`'ı; her birinin `mime.cache`'i, yoksa `globs2`, `magic`, `aliases` ve `subclasses` dosyaları), bir kez, GLib'in okuduğu gibi okunur. Bir adın türü onun kalıplarınındır (önce tam ad, sonra en uzun `*.uzantı` soneki, sonra öteki kalıplar; en ağırlıklısı önce; bir kalıp büyük-küçük harfe duyarlı olduğunu söylemedikçe harf farkı gözetilmez), baytların türü en yüksek öncelikli eşleşen sihirli sayınındır; `guessContentTypeFromFile(path)` GIO gibi karar verir: adına tek tür uyan dosya o türdendir; birkaçı uyarsa (`x.doc` adlı bir metin) baytları aralarından seçer; güçlü bir sihirli sayı eşleşmesi (öncelik 80 ya da üstü) addan üstün gelir. `canonicalMimeType` ve `compareMimeTypes` veritabanının öteki adlarını tanır; `mimeTypeParents(type)` bir türün üst türlerini verir (`text/x-csrc`: `text/plain`), `isMimeTypeA(type, supertype)` bir türün ötekinin bir çeşidi olup olmadığını söyler (`isMimeTypeA("image/svg+xml", "application/xml")`; `image/*` gibi bir kalıp da olur); `usesSharedMimeInfo()` veritabanının kullanılıp kullanılmadığını söyler. Veritabanının hakkında bir şey söylemediği türlerde, öteki platformlarda ve bu özelliği eklemeyen bir uygulamada yanıtlar tablonundur; `mimeTypeParents` ve `isMimeTypeA` o zaman yalnız belirtimin kurallarını bilir (bir metin `text/plain`'in, her dosyanın türü `application/octet-stream`'in bir çeşididir).

`file-icons` kütüphanesi (kompoz-file-icons crate'i) bir dosyayı bir `FileType`'a çevirir — `Folder`, `Image`, `Video`, `Audio`, `Pdf`, `Archive`, `Code`, `Text`, `Document`, `Spreadsheet`, `Presentation`, `Ebook`, `Apk`, `Font`, `Executable`, `DiskImage`, `Calendar`, `Contact`, `Email`, `Subtitles`, `Database`, `Model`, `Key` ya da `Unknown` —: MIME türüne (`FileType.ofMimeType`), adına (`ofFileName`, `ofExtension`), ikisine (`FileType.of(name, mimeType, isDirectory)`) ya da baytlarına (`ofFile(path)`) göre; ve onun Material simgesini her temada verir: `filledIcon()`, `outlinedIcon()`, `roundedIcon()`, `sharpIcon()`, `twoToneIcon()` (her biri o temanın `icons-<tema>` özelliğiyle; genişletilmiş setin simgeleri, bir belgeninki, bir kitabınki ve düz bir dosyanınki otomatik aynalananlar). Bir dosyanın ya da türün sistemdeki kendi simgesi — Linux'ta masaüstünün simge teması, Windows'ta kabuğunki, macOS'ta NSWorkspace'inki — `kompoz-icon-theme`'indir (`fileTypeIcon`, `mimeTypeIcon`: aşağıda "Küçük resimler, simgeler, ayrıcalıklı bir yardımcı, kısayollar").

<!-- example: kr/platform/file_types.kr -->
```kotlin
package guide.platform

import dev.kompozr.file.icons.*
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.mime.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A file manager's row: the file type's icon (by its name), its name and its MIME type.
@Kompozable
fun FileRow(name: String) {
    val type = FileType.ofFileName(name)
    val mimeType = guessContentTypeFromName(name) ?: "unknown"
    Row(verticalAlignment = Alignment.CenterVertically) {
        Icon(type.outlinedIcon(), contentDescription = null)
        Spacer(Modifier.width(8.dp))
        Column {
            Text(name)
            Text(mimeType, style = MaterialTheme.typography.bodySmall)
        }
    }
}
```

<!-- example: rs/platform/file_types.rs -->
```rust
use kompoz::prelude::*;

// A file manager's row: the file type's icon (by its name), its name and its MIME type.
#[kompozable]
pub fn FileRow(name: String) {
    let file_type = FileType::of_file_name(&name);
    let mime_type = kompoz::mime::guess_content_type_from_name(&name).unwrap_or("unknown");
    Row(
        vertical_alignment = Alignment::CenterVertically,
        content = || {
            VectorIcon(file_type.outlined_icon(), None);
            Spacer(Modifier.width(8.dp()));
            Column(
                content = || {
                    Text(name.clone());
                    Text(mime_type, style = MaterialTheme::typography().body_small);
                },
            );
        },
    );
}
```

## Büyük metin dosyalarını görüntüleme

`textviewer` kütüphanesi (kompoz-textviewer crate'i) bir metin ya da kod dosyasını ne kadar büyük olursa olsun gösterir: `TextViewer(state)`, `rememberTextViewerState(path)` ile (ya da bellekteki baytların veya uygulamanın kendi `TextDocumentSource`'unun bir `TextDocument`'i için `rememberTextViewerState(document)`). Dosya hiçbir zaman bütün olarak okunmaz: satırları arayüz iş parçacığının dışında parça parça bulunur (geldikçe gösterilir; `isLoading()` ve `loadProgress()` ne kadar ilerlediğini söyler), bir satır gösterildiğinde okunur (birkaç blok saklanır), 4 KiB'tan uzun bir satır kendi satırlarına bölünür. Görüntüleyicide metin yana kaydıkça yerinde duran bir kenar boşluğunda satır numaraları (`lineNumbers`), kaydırılan ya da kaydırılmayan uzun satırlar (`softWrap`), seçme ve kopyalama (`selectable`), masaüstlerinde bir kaydırma çubuğu (`scrollbar`), eş aralıklı bir yazı stili (`TextViewerDefaults.textStyle()`) ve temadan gelen renkler (`TextViewerDefaults.colors()`, ya da sizin bir `TextViewerColors`'unuz) vardır.

Sözdizimi renklendirmesi basittir ve satır satır yapılır (anahtar sözcükler, türler, dizgeler, yorumlar, sayılar, ek açıklamalar; sonraki satırlara süren bir blok yorumu ya da dizge): `SyntaxLanguage`'da Rust, Kotlin, Java, C, C++, C#, JavaScript, TypeScript, Python, Go, Swift, Dart, kabuk, Ruby, PHP, Lua, SQL, JSON, YAML, TOML, XML/HTML, CSS ve makefile'lar vardır; dosyanın adına (`SyntaxLanguage.forFileName`) ya da ilk satırına (bir `#!`) göre seçilir; `state.setLanguage(…)` başka birini koyar, sizin bir diliniz de anahtar sözcükleri, yorumları ve dizgeleri verilmiş bir `SyntaxLanguage(name)`'dir. `state.search(query, ignoreCase)` her eşleşmeyi arayüz iş parçacığının dışında bulur (`matchCount()`, `matches()`; en çok bir milyon), işaretler, ilkine kaydırır; `nextMatch()`, `previousMatch()`, `selectMatch(i)`, `scrollToLine(n)` onu taşır.

<!-- example: kr/platform/text_viewer.kr -->
```kotlin
package guide.platform

import dev.kompozr.coroutines.*
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.textviewer.*
import dev.kompozr.ui.*

// A log file viewed however big it is: its rows read in pieces as they are shown, line numbers, a search field and
// a button to the next match.
@Kompozable
fun LogViewer(path: String) {
    val state = rememberTextViewerState(path)
    val scope = rememberCoroutineScope()
    val query = rememberTextFieldState()
    // A search for what is typed, run again as it changes.
    LaunchedEffect(query.text.toString()) { state.search(query.text.toString(), true) }
    Column(Modifier.fillMaxSize()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(state = query, modifier = Modifier.weight(1f))
            Text("${state.matchCount()} found")
            TextButton(onClick = { scope.launch { state.nextMatch() } }) { Text("Next") }
        }
        val error = state.error()
        if (error != null) {
            Text("Can't open it: $error")
        }
        TextViewer(state, modifier = Modifier.weight(1f))
    }
}
```

<!-- example: rs/platform/text_viewer.rs -->
```rust
use kompoz::prelude::*;

// A log file viewed however big it is: its rows read in pieces as they are shown, line numbers, a search field and
// a button to the next match.
#[kompozable]
pub fn LogViewer(path: String) {
    let state = remember_text_viewer_state(path);
    let scope = remember_coroutine_scope();
    let query = remember_text_field_state();
    // A search for what is typed, run again as it changes.
    let typed = query.text().to_string();
    LaunchedEffect(typed.clone(), {
        let state = state.clone();
        async move { state.search(&typed, true) }
    });
    Column(
        modifier = Modifier.fill_max_size(),
        content = || {
            Row(
                vertical_alignment = Alignment::CenterVertically,
                content = || {
                    OutlinedTextField(query.clone(), modifier = Modifier.weight(1.0));
                    Text(format!("{} found", state.match_count()));
                    let (scope, s) = (scope.clone(), state.clone());
                    TextButton(
                        on_click = move || {
                            let s = s.clone();
                            scope.launch(async move { s.next_match().await });
                        },
                        content = || Text("Next"),
                    );
                },
            );
            if let Some(error) = state.error() {
                Text(format!("Can't open it: {error}"));
            }
            TextViewer(state.clone(), modifier = Modifier.weight(1.0));
        },
    );
}
```

## PDF sayfaları

`pdf` kütüphanesi (kompoz-pdf crate'i) bir PDF belgesinin sayfalarını Android'in `android.graphics.pdf.PdfRenderer`'ının API'siyle bit eşlemlere çizer: `PdfRenderer.open(path)` (bir yol; Android'de bir `content://` URI'si de; şifreli bir belge için `openWithPassword`), `pageCount()`, `openPage(i)` genişliği (`width`) ve yüksekliği (`height`) punto (1/72 inç) cinsinden bir `PdfPage`, `page.render(width, height, mode)` bir `ImageBitmap` (sayfanın arkası beyaz; `PdfRenderMode.ForDisplay` ya da `ForPrint`), `renderScaled(scale)` punto başına bir piksel sayısıyla. Çizmek bekletir: bir kompozisyonda `rememberPdfDocument(path)` belgeyi arayüz iş parçacığının dışında açar (`error()`, `isLoading()`, `pageCount()`, `pageSize(i)`), `rememberPdfPage(document, pageIndex, width)` bir sayfanın bit eşlemidir (bir durum olarak), `PdfPageImage(document, pageIndex)` de bir sayfayı yerleştirildiği genişlikte, yüksekliği sayfanın en-boy oranıyla gösterir.

<!-- example: kr/platform/pdf_pages.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.pdf.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A PDF document's pages one under the other, each rendered at the width it is shown at; why it can't be shown,
// where it can't (no PDF engine on this system, a damaged file).
@Kompozable
fun PdfPages(path: String) {
    val document = rememberPdfDocument(path)
    val error = document.error()
    if (error != null) {
        Text("Can't show it: $error")
    } else if (document.isLoading()) {
        Text("Opening…")
    } else {
        Text("${document.pageCount()} pages")
        LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(document.pageCount()) { index ->
                PdfPageImage(document, index, modifier = Modifier.fillMaxWidth())
            }
        }
    }
}
```

<!-- example: rs/platform/pdf_pages.rs -->
```rust
use kompoz::prelude::*;

// A PDF document's pages one under the other, each rendered at the width it is shown at; why it can't be shown,
// where it can't (no PDF engine on this system, a damaged file).
#[kompozable]
pub fn PdfPages(path: String) {
    let document = remember_pdf_document(path);
    if let Some(error) = document.error() {
        Text(format!("Can't show it: {error}"));
    } else if document.is_loading() {
        Text("Opening…");
    } else {
        Text(format!("{} pages", document.page_count()));
        LazyColumn(
            vertical_arrangement = Arrangement::spaced_by(8.dp()),
            content = |scope: &mut LazyListScope| {
                let document = document.clone();
                scope.items(
                    document.page_count(),
                    item_content = move |index: i32| {
                        PdfPageImage(document.clone(), index, modifier = Modifier.fill_max_width());
                    },
                );
            },
        );
    }
}
```

Motor platformunkidir: Android'de kendi `PdfRenderer`'ı (kütüphanenin Gradle modülü, `:kompoz-pdf`; parola Android 15 ister); Linux'ta, Windows'ta ve macOS'te uygulama çalışırken yüklenen, hiç bağlanmayan bir PDF motoru — PDFium (`libpdfium.so`, `pdfium.dll`, `libpdfium.dylib`; sistemin ya da uygulamanın programının yanındaki kendi kopyası; `KOMPOZ_PDFIUM_LIBRARY` bir dosya adı verir), yoksa Poppler'ın GLib API'si (cairo ile `libpoppler-glib.so.8`: Debian ve Ubuntu'da `libpoppler-glib8`, Fedora ve Arch'ta `poppler-glib`). Hangisinin çizdiğini `currentPdfEngine()` söyler; hiçbiri yoksa `PdfRenderer.open` `PdfError.Unsupported` ile başarısız olur ve nedenini `pdfUnavailableReason()` söyler. `KOMPOZ_PDF_ENGINE=pdfium|poppler|none` birini seçer. Web'de motor yok: pdf.js tarayıcınınki olurdu, o da çevrim dışı yok. Sizin bir motorunuz (MuPDF, bir testinki) `setPdfBackend`'e verilen bir `PdfBackend`'dir. Bkz. [KompozR'ın yapmadıkları](../../limits.tr.md).

## Ses etiketleri

`audio-tags` kütüphanesi (kompoz-audio-tags crate'i; KompozR'ın kendi, Rust'ta yazılmış, hiçbir sistem kütüphanesi istemez) bir müzik dosyasının etiketlerini okur ve yazar: FLAC (Vorbis yorumu, PICTURE blokları), MP3 (ID3v2.2, 2.3 ve 2.4 — eşzamansızlaştırma, genişletilmiş başlıklar, sıkıştırılmış çerçeveler —, ID3v1 ve v1.1, APEv2), MP4 (M4A, M4B: AAC, ALAC; `ilst` öğeleri, `covr`, serbest biçimli `----` öğeleri), Ogg Vorbis ve Opus (yorum başlıkları, `METADATA_BLOCK_PICTURE`), WAV (bir `id3 ` parçası, LIST INFO), AIFF/AIFF-C (bir `ID3 ` parçası, metin parçaları), WavPack ve Monkey's Audio (APEv2), DSF ve DSDIFF (ID3v2) ve CAF (`info` parçası, yalnızca okunur). `AudioTags.read(path)` (`readBytes(bytes)`, `readFd(fd)`; bir `Result`) alanları özellik olarak verir — `title`, `artist`, `album`, `albumArtist`, `trackNumber`, `trackTotal`, `discNumber`, `discTotal`, `date`, `year`, `genre`, `comment`, `composer` —; ayrıca `replayGain` (parçanın ve albümün kazancı ve tepe değeri; bir Opus dosyasının R128 kazançları ReplayGain'inkiler olarak), `pictures()` (her biri bir `Picture`: `pictureType`, `mimeType`, `description` ve `data`) ve `frontCover()`, `format` ve `rawTags()`: her etiket dosyadaki hâliyle. `get(key)` ve `getAll(key)` bir alanı `TagKey`'iyle okur; birkaç değer (iki sanatçı) birkaç değer olarak kalır. 0 olan bir parça ya da disk numarası (ya da toplamı), okunsa da ayarlansa da yoktur: numarasız bir toplam (bazı etiketleyicilerin yazdığı `0/12`) `trackNumber == null`, `trackTotal == 12` diye okunur ve her biçimin kendi yoluyla kaydedilir, hiçbir zaman 0 numarası olarak değil (Vorbis yorumlarında yalnız `TRACKTOTAL`, MP4'ün `trkn`'inde iTunes'un "numara yok"u, ID3v2'de ve APEv2'de kendi başına bir `TRACKTOTAL` alanı).

Bir müzik arşivinin kayıpsız ve DSD dosyalarının etiketleri her biçimin onları tuttuğu yerdedir: WavPack'in (`.wv`) ve Monkey's Audio'nun (`.ape`) dosyanın sonundaki APEv2 etiketi (dosyada yoksa yenisi yazılır; ardındaki ID3v1 güncellenir, bir Monkey's Audio dosyasının önündeki ID3v2 okunur ve olduğu gibi korunur), bir DSF dosyasının ID3v2 etiketi (sonunda, başlığının gösterdiği yerde; kaydedilirken başlığın boyutu ve göstericisi ayarlanır) ve bir DSDIFF (`.dff`) dosyasının `ID3 ` parçası (`DIIN` parçasının başlığı ve sanatçısı okunur). Bir CAF dosyasının `info` parçası (Apple'ın adları: başlık, sanatçı, albüm, parça numarası, yıl, tür, besteci, …; `rawTags()` içinde `TagFormat.CafInfo`) yalnızca okunur: kaydetmek `TagError.Unsupported` verir. `format` dosyanın `AudioFormat`'ıdır: `Flac`, `Mp3`, `Mp4`, `OggVorbis`, `OggOpus`, `Wav`, `Aiff`, `WavPack`, `MonkeysAudio`, `Dsf`, `Dff` ya da `Caf`; her birinin aşağıdaki özellikleri vardır (bir DSD dosyasının hızı 1 bitlik akışınkidir, `bitsPerSample`'ı 1).

Sesin özellikleri, hiçbir şey çözülmeden, dosya söylüyorsa başlıklarından okunur (söylemiyorsa her biri `null`): `durationMs`; Hz cinsinden `sampleRate` (bir Opus akışınınki 48000, çözüldüğü hız; HE-AAC'ınki SBR uzantısının söylediği hız); yalnızca kayıpsız ya da sıkıştırılmamış sesin `bitsPerSample`'ı — FLAC, ALAC, PCM ya da kayan noktalı bir WAV (`WAVE_FORMAT_EXTENSIBLE` ise geçerli bitleri), bir AIFF ya da sıkıştırılmamış bir AIFF-C —, böyle bir derinliği olmayan MP3, AAC, Vorbis ve Opus için `null`; saniyedeki bit cinsinden `bitrate` — bir MP3'ün Xing ya da VBRI başlığından ortalaması, yoksa çerçevelerinden sabit bit hızı (LAME `Info` başlıklı bir dosyanınki de), AAC'ın `esds`'i söylüyorsa ortalaması, bir WAV'ın bayt hızı, bunların dışında sesin baytları bölü uzunluğu (FLAC'ın çerçeveleri, bir MP4'ün örnekleri, bir Ogg akışının ses sayfaları, bir AIFF'in `SSND`'si; etiketler, resimler ve dolgu hariç) —; ve `channels`. Bir masaüstü oynatıcının "WAV · 44.1 kHz · 16-bit · 1411 kbps" satırı bu dördüdür. Salt okunurdur: bir kayıt onları hiçbir zaman değiştirmez.

Bir alanın ayarlayıcısı (`tags.title = "…"`, kaldırmak için `null`), `setAll(key, values)`, `setReplayGain(gain)`, `setPicture(picture)` (kendi türündeki resimlerin yerine), `removePictures(type)`, `removeAllPictures()`, `setRaw(key, values)` ve `removeRaw(key)` etiketleri bellekte değiştirir; `save(path)` onları yazar (hiçbir şey farklı değilse `SaveOutcome.Unchanged`: hiçbir şey yazılmaz). Bir kaydetme yalnızca dosya okunduğundan beri değişeni yazar: başka her etiket, çerçeve, atom ve yorum — bu kütüphanenin bilmedikleri de — ve ses bayt bayt aynı kalır. Yeni etiketler dosyanın dolgusuna sığıyorsa (FLAC'ın PADDING bloğu, ID3v2'nin dolgusu, MP4'ün `free` atomları, bir Ogg yorum başlığının dolgusu) yerinde yazılır (`SaveOutcome.InPlace`): yalnızca o baytlar. Sığmıyorsa `save(path)` yeni dosyanın tamamını eskisinin yanına yazar, eşitler, ona eskisinin izinlerini verir ve onu eskisinin üzerine yeniden adlandırır (`SaveOutcome.Replaced`): bir kesinti eski dosyayı bütün bırakır. Büyüyen bir dosya yeni dolgu alır; böylece sonraki düzenlemeleri yerinde yapılır.

<!-- example: kr/platform/audio_tags.kr -->
```kotlin
package guide.platform

import dev.kompozr.audio.tags.*
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A music player's line of a track: its title and artist from the file's tags, and its length.
fun trackLine(path: String): String {
    val read = AudioTags.read(path)
    if (!read.isSuccess) return "Can't read it: ${read.exceptionOrNull()}"
    val tags = read.getOrThrow()
    val title = tags.title ?: "Untitled"
    val artist = tags.artist ?: "Unknown artist"
    return "$title — $artist (${tags.durationMs ?: 0} ms)"
}

// What a player shows of the audio, read from its headers (nothing decoded): "Wav · 44.1 kHz · 16-bit · 1411 kbps".
fun qualityLine(path: String): String {
    val read = AudioTags.read(path)
    if (!read.isSuccess) return ""
    val tags = read.getOrThrow()
    var line = "${tags.format}"
    val rate = tags.sampleRate
    if (rate != null) line += " · ${rate / 1000}.${rate % 1000 / 100} kHz"
    val bits = tags.bitsPerSample
    if (bits != null) line += " · $bits-bit"
    val bitrate = tags.bitrate
    if (bitrate != null) line += " · ${(bitrate + 500) / 1000} kbps"
    return line
}

// Its title changed and a front cover set: only those written, every other tag and the audio as they were.
fun retag(path: String, title: String, cover: ByteArray): SaveOutcome {
    val tags = AudioTags.read(path).getOrThrow()
    tags.title = title
    tags.setPicture(Picture.frontCover(cover))
    return tags.save(path).getOrThrow()
}

@Kompozable
fun TrackRow(path: String, cover: ByteArray) {
    var line by remember(path) { mutableStateOf(trackLine(path)) }
    val quality = remember(path) { qualityLine(path) }
    Column {
        Text(line)
        Text(quality)
        Button(onClick = {
            retag(path, "Yeni başlık", cover)
            line = trackLine(path)
        }) { Text("Retitle") }
    }
}
```

<!-- example: rs/platform/audio_tags.rs -->
```rust
use kompoz::audio_tags::Picture;
use kompoz::prelude::*;

// A music player's line of a track: its title and artist from the file's tags, and its length.
pub fn track_line(path: &str) -> String {
    let tags = match AudioTags::read(path) {
        Ok(tags) => tags,
        Err(e) => return format!("Can't read it: {e}"),
    };
    let title = tags.title().unwrap_or_else(|| "Untitled".into());
    let artist = tags.artist().unwrap_or_else(|| "Unknown artist".into());
    format!("{title} — {artist} ({} ms)", tags.duration_ms().unwrap_or(0))
}

// What a player shows of the audio, read from its headers (nothing decoded): "Wav · 44.1 kHz · 16-bit · 1411 kbps".
pub fn quality_line(path: &str) -> String {
    let Ok(tags) = AudioTags::read(path) else { return String::new() };
    let mut line = format!("{:?}", tags.format());
    if let Some(rate) = tags.sample_rate() {
        line += &format!(" · {}.{} kHz", rate / 1000, rate % 1000 / 100);
    }
    if let Some(bits) = tags.bits_per_sample() {
        line += &format!(" · {bits}-bit");
    }
    if let Some(bitrate) = tags.bitrate() {
        line += &format!(" · {} kbps", (bitrate + 500) / 1000);
    }
    line
}

// Its title changed and a front cover set: only those written, every other tag and the audio as they were.
pub fn retag(path: &str, title: &str, cover: Vec<u8>) -> Result<SaveOutcome, TagError> {
    let mut tags = AudioTags::read(path)?;
    tags.set_title(Some(title.to_string()));
    tags.set_picture(Picture::front_cover(cover));
    tags.save(path)
}

#[kompozable]
pub fn TrackRow(path: String, cover: Vec<u8>) {
    let mut line = remember_keyed(path.clone(), mutable_state_of(track_line(&path)));
    let quality = remember_keyed(path.clone(), quality_line(&path));
    Column(
        content = {
            Text(line.clone());
            Text(quality.clone());
            Button(
                on_click = {
                    retag(&path, "Yeni başlık", cover.clone()).expect("saved");
                    line = track_line(&path);
                },
                content = { Text("Retitle") },
            );
        },
    );
}
```

Okumak ve kaydetmek dosyanın G/Ç'sini çağrıldıkları yerde yapar: bir oynatıcı onları arayüz iş parçacığının dışında çağırır (`withContext(Dispatchers.IO)`); örnek kısa kalsın diye bunu yapmıyor. Kotlin'de `Picture`, `dev.kompozr.audio.tags` içe aktarıldığında etiketlerinkidir; ön tanımlı olan Compose'unkidir (Rust'ta: `kompoz::audio_tags::Picture`).

Android'de Depolama Erişim Çerçevesi'yle seçilen bir belgenin yerine yeni bir dosya konamaz: onu `contentResolver.openFileDescriptor(uri, "rw")` ile açıp `fd`'sini `readFd(fd)`'ye ve `saveFd(fd)`'ye verin (Rust'ta: okumaya ve yazmaya açık her dosya üzerinde `save_to`, `save_fd`); tanımlayıcı açık ve sizin kalır. Açık bir dosya üzerinde hiçbir şey yeniden adlandırılmaz; bu yüzden etiketleri büyüten bir kaydetme her biçimin izin verdiği en güvenli yolu izler. Etiketler sesin ardındaysa ya da oraya konabiliyorsa (bir MP3'ün APEv2'si ve ID3v1'i, bir WAV'ın ya da AIFF'in parçası, bir MP4'ün `moov`'u — yenisi sona eklenir, eskisi tek bir 4 baytlık yazmayla `free` atomu yapılır) sesin baytlarına hiç yazılmaz (`SaveOutcome.Resized`): bir kesinti bir MP4'ü, WAV'ı ya da AIFF'i eski ya da yeni etiketleriyle bütün ve çalınabilir bırakır. Etiketlerin sesin önünde kalması gerekiyorsa (bir FLAC'ın üst verisi, bir MP3'ün ID3v2 etiketi, bir Ogg dosyasının yorum başlığı) ses sonundan geriye doğru 1 MiB'lık parçalarla sona doğru taşınır, eşitlenir, yeni etiketler ancak ondan sonra yazılır (`SaveOutcome.Shifted`): taşınırken gelen bir kesinti eski etiketleri ve sesin her baytını dosyada bırakır, büyüme kadar uzun bir kesimi iki kez — yeniden kaydetmekle kurtarılır, ama o zamana dek o noktadan sonrası temiz çalmayabilir. Bir tanımlayıcı üzerinden kaydedilen bir MP4 eski `moov`'unu bir `free` atomu olarak, yenisini sonda tutar; bir yol üzerinden kaydetme onu sıkı yazar, parça konumları (`stco`, `co64`) onunla birlikte kayar. Bkz. [KompozR'ın yapmadıkları](../../limits.tr.md).

## Çalan sesin spektrumu

`audio-spectrum` kütüphanesi (kompoz-audio-spectrum crate'i; KompozR'ın kendi, `media` üzerine kurulu) bir `MediaPlaybackState`'in çaldığı sesi kare kare çözümler: bir müzik çaların çubukları ya da telleri kendi bantlarıyla titreyen bir konum çubuğu. `rememberAudioSpectrum(player, bands = 32, minHz = 20f, maxHz = 20000f, smoothing = SpectrumSmoothing(), fftSize = 2048)` bir `AudioSpectrumState` verir: `bands`, `minHz` ile `maxHz` arasında logaritmik aralıklı `bands` bandın enerjisidir (1 ile 256 bant; `fftSize` 256 ile 32768 arası, ikinin bir kuvveti), her biri 0..1 (-60 dBFS'den 0 dBFS'ye: bir banttaki tam ölçekli bir sinüs 1 okunur); `level` aynı ölçekte RMS düzeyidir, `rms` ve `peak` doğrusal olanlar; `beat` bir vuruşta (bantların enerjisinde son saniyeninkinin epey üstünde bir sıçrama, spektral akı) 1 olur ve 0'a iner, `beats` onları sayar; `fft` her FFT kutusunun büyüklüğüdür (`fftSize / 2 + 1` tane, her biri bir sinüsün genliği), `waveform` da çözümlenen örnek penceresi (tek kanal, -1..1). `SpectrumSmoothing(attackMs = 20f, releaseMs = 250f, beatReleaseMs = 150f)` bantların ve düzeyin ne hızla yükselip düşeceğini belirler (`SpectrumSmoothing.NONE`: oldukları gibi).

Durum her ekran karesinde bir kez değişir. Bir `Canvas`'ın çiziminde (ya da bir `drawBehind`'da, bir `graphicsLayer`'da) okunursa, bir animasyonun yaptığı gibi hiçbir şeyi yeniden oluşturmadan onu her karede yeniden çizer; bir oluşturulabilirde okunursa onu her karede yeniden oluşturur. Bu, *duyulanın* çözümlemesidir: her motor çaldığı sesi, ses etkilerinden sonra, duyulduğu medya zamanıyla damgalanmış olarak oynatıcının musluğuna verir; spektrum onu dinleyicinin şu an duyduğu konumda okur (çıkışın gecikmesi, motorun konumunun saydığı gibi sayılır). Duraklatılmışken, durmuşken, öğeler arasında ya da konum atlanırken hiçbir şey duyulmaz ve çubuklar bırakma hızıyla 0'a döner; dinginken ve çalmıyorken kare istemeyi bırakır.

Kullanılmadıkça hiçbir maliyeti yoktur: musluk bir spektrum onu gözlemleyene dek hiçbir şey tutmaz (o zaman yaklaşık 5,5 saniyelik tek kanallı örneklerin arabelleği; son spektrum oluşumdan çıkınca bırakılır) ve kütüphaneyi yalnızca onu ekleyen bir uygulama derler. Çözümleme — bir Hann penceresi ve KompozR'ın kendi taban-2 FFT'si, bantlar kapsadıkları kutular üzerinden toplanır — her karede bir kez arayüz iş parçacığında çalışır.

<!-- example: kr/platform/audio_spectrum.kr -->
```kotlin
package guide.platform

import dev.kompozr.audio.spectrum.*
import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.Offset
import dev.kompozr.graphics.Size
import dev.kompozr.graphics.dp
import dev.kompozr.media.engine.MediaPlaybackState
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

// The sound a player plays as bars: 8 bands from 100 Hz to 10 kHz. Read while drawing, the spectrum draws the Canvas
// again every frame without composing anything again; a beat makes the bars brighter for a moment.
@Kompozable
fun SpectrumBars(player: MediaPlaybackState) {
    val spectrum = rememberAudioSpectrum(player, bands = 8, minHz = 100f, maxHz = 10000f)
    Canvas(modifier = Modifier.size(160.dp, 64.dp)) {
        val bands = spectrum.bands
        val width = size.width / bands.size
        for (i in bands.indices) {
            val height = size.height * bands[i]
            drawRect(
                Color(0xFF6750A4),
                topLeft = Offset(i * width, size.height - height),
                size = Size(width * 0.8f, height),
                alpha = 0.6f + 0.4f * spectrum.beat,
            )
        }
    }
}
```

<!-- example: rs/platform/audio_spectrum.rs -->
```rust
use kompoz::prelude::*;
use kompoz::ui::draw::DrawScope;

// The sound a player plays as bars: 8 bands from 100 Hz to 10 kHz. Read while drawing, the spectrum draws the Canvas
// again every frame without composing anything again; a beat makes the bars brighter for a moment.
#[kompozable]
pub fn SpectrumBars(player: MediaPlaybackState) {
    let spectrum = named_args!(remember_audio_spectrum(player, bands = 8, min_hz = 100.0, max_hz = 10_000.0));
    Canvas(
        Modifier.size_wh(160.dp(), 64.dp()),
        on_draw = move |scope: &mut DrawScope| {
            let bands = spectrum.bands();
            let size = scope.size();
            let width = size.width / bands.len() as f32;
            for (i, band) in bands.iter().enumerate() {
                let height = size.height * band;
                named_args!(scope.draw_rect(
                    Color(0xFF6750A4_i64),
                    top_left = Offset::new(i as f32 * width, size.height - height),
                    size = Size::new(width * 0.8, height),
                    alpha = 0.6 + 0.4 * spectrum.beat(),
                ));
            }
        },
    );
}
```

Bir video oynatıcının `playerState.playback`'i onun `MediaPlaybackState`'idir; bir ses oynatıcı `createMediaPlaybackState(audioOnly = true)`'dur. Compose olmadan `AudioSpectrum::new(&player, SpectrumConfig { .. })` musluğu gözlemler ve `update(frame_time_nanos)` o karede duyulanı çözümler; `frame()`'i aynı `SpectrumFrame`'dir. `SpectrumAnalyzer` her örneği çözümler (`analyze(samples, rate, dt_s)`), `player.heard_audio(&mut window)` de şu an duyulan örnekleri verir.

KompozR'ın üzerinden çaldığı her motor musluğu besler: kendi motoru (yazılım motoru, her platformda), Linux'ta GStreamer, Windows'ta Media Foundation, macOS'te AVFoundation (medyanın ses karışımı bir spektrum onu gözlemleyince konur), Android'de KompozR'ın MediaCodec motoru ve ExoPlayer (ses zincirleri: `Visualizer` yok, kayıt izni yok), web'de de öğenin WebAudio grafiği (ses etkilerindeki gibi ilk seferde onun için yapılır) ya da KompozR'ın orada çaldığı ses. mpv'nin istemci API'si örnek vermez; bu yüzden bir `MpvPlayer`'ın spektrumu yoktur; CORS olmadan sunulan başka kökenli bir web medyasının da (sayfa sesini okuyamaz), bir AVFoundation HLS akışının da (ses karışımı ona uygulanmaz). Bkz. [KompozR'ın yapmadıkları](../../limits.tr.md).

## Android: etkinlik olmadan ve yeniden yapılan bir etkinlik

KompozR'ın yerel yanı etkinlikle değil, uygulamanın süreciyle başlar: `KompozRuntime.ensureStarted(context)` uygulamanın kitaplık dosyasını yükler ve ona varlıklarını, dosyalarını ve önbelleğini, medya motorlarının bağlamını ve ana iş parçacığında bir kuyruk verir. `KompozActivity` onu çağırır, `KompozApplication` (sürecle başlatmak için bir uygulamanın `<application>`'ındaki `android:name`'i), `KompozService` ve bildirimlerin alıcısı ile iş hizmeti de: uygulamanın arayüzü kapalıyken basılan bir bildirim düğmesi Rust kodunu etkinlik olmadan çalıştırır. `android_app!(App, Content, process = on_start)` süreç başlarken `on_start`'ı bir kez çalıştırır (`set_background_notification_action_handler`, `register_service` için bir yer); `android::runtime::run_on_main_thread` ve `spawn_on_main_thread` işi ana iş parçacığında çalıştırır, orada bir etkinlik olsun ya da olmasın.

Uygulamanın kendi hizmeti, manifest'inde bildirilen bir `dev.kompozr.KompozService` alt sınıfıdır; yaşamı, sınıfın adıyla `register_service` ile kaydedilen bir Rust `BackgroundService`'idir: `on_create`, `on_start_command` (niyetin eylemi, verisi ve düz ekleri; sonucu `StartMode::NotSticky`, `Sticky` ya da `RedeliverIntent`), `on_timeout` (bir ön plan hizmetinin süresi doldu) ve `on_destroy`; `ServiceHandle`'ı onu durdurur.

Süreç yaşarken yok edilen bir etkinlik (manifest'in üstlenmediği bir yapılandırma değişikliği, "Etkinlikleri tutma", sistemin etkinliği geri alması) uygulamayı bitirmez: sonraki etkinliğe aynı kompozisyon verilir, böylece tüm durumu kalır (hatırlanan değerler, görünüm modelleri, eşyordamlar, geri yığını, bir metin alanına yazılanlar); giriş yöntemine yeniden söylenir. Yalnızca etkinliğin kendi nesneleri yenidir. Sistemin öldürdüğü bir süreç sıfırdan başlar, `rememberSaveable`'ın kaydedilen durumu dışında.

Android'de her açılır pencerenin ve iletişim kutusunun kendi `LocalWindowInfo`'su vardır, Compose'un kendi pencereleri gibi: `isWindowFocused` yalnızca en üstteki odaklanabilir olanda doğrudur, böylece bir iletişim kutusunun altındaki içerik onu yanlış okur. Masaüstlerinde açılır pencereler penceresinin katmanlarıdır; içerikleri onunkini okur.

## WebView

`kompoz-webview`, compose-webview-multiplatform'un API'sidir; her platformun kendi motoruyla çalışır: Linux'ta WPE WebKit ve Android'in `WebView`'ı (ikisi de KompozR'ın kendi içeriğine çizilir), Windows'ta WebView2 (o da içeriğe çizilir; başka içerik üstüne çizilebilir), macOS'ta WKWebView ve webde bir `iframe` (ikisi de pencerenin üstüne konur; görünen kısımlarına ve uygulamanın üstlerine çizdiği yerlere göre kırpılırlar, ama döndürülemez, ölçeklenemez, biçimlendirilemezler).

<!-- example: kr/platform/webview.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.webview.WebView
import dev.kompozr.webview.rememberWebViewNavigator
import dev.kompozr.webview.rememberWebViewState

// A web page in the UI, by the platform's own engine; its state says what it shows.
@Kompozable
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
        content = {
            Row(content = {
                Button(
                    on_click = { navigator.navigate_back() },
                    enabled = navigator.can_go_back(),
                    content = { Text("Back") },
                );
                Text(state.page_title().unwrap_or_else(|| "Loading…".to_string()));
            });
            WebView(state.clone(), navigator = navigator.clone(), modifier = Modifier.fill_max_size());
        },
    );
}
```

Kendi HTML'iniz (`rememberWebViewStateWithHTMLData`), bir JavaScript köprüsü (`WebViewJsBridge`), çerezler, isteklerin yakalanması ve sayfanın kaydedilen durumu da vardır. `baseUrl` ile `loadHtml`, HTML'i o adreste gösterir (göreli bağlantıları ona göre çözülür; web dışında kökeni, dolayısıyla çerezleri de o sitenindir; durumun `lastLoadedUrl` değeri `historyUrl`, yoksa `baseUrl` olur); `postUrl` gövdesini bir form olarak gönderir. Çerez yöneticisi daha hiçbir WebView gösterilmeden de çalışır.

Webde WebView kendi geçmişini tutar: her yükleme ve uygulamanın kendi kökeninden bir sayfanın her hareketi (bir bağlantı, bir form, `location`, `pushState`, `history.back()`) sekmenin geçmişine kayıt eklemeden iframe'e girer; böylece tarayıcının geri düğmesi uygulamanın kalır ve `navigateBack` sayfayı izler; bu hareketler istek yakalayıcıya sorulur. `PlatformWebSettings.WasmJSWebSettings` iframe'in arka planını, kenarlığını, korumalı alanını (sandbox), tam ekranını, kabının biçemini ve motorun konsol günlüğünü ayarlar; çerezler uygulamanın kökenininkidir. Kaydedilen durum (`rememberSaveableWebViewState`) webde bütün geçmiş ve sayfanın kaydırması, macOS'ta WKWebView'ın etkileşim durumu, Windows'ta ise yalnızca sayfa ve kaydırmasıdır (WebView2'nin verecek bir geçmişi yoktur).

## Android'de bir videonun penceresi

Uygulamanın kendi oynatıcısının (libmpv, MediaCodec, kendi çizicisi) çizdiği bir video doğrudan Android'in yüzeyine gider: `AndroidExternalSurface` (Compose'unki, bir `SurfaceView`) olduğu yere bir yüzey yerleştirir ve onu uygulamaya (`onInit { onSurface { surface, width, height -> … } }`) `ANativeWindow*`'ı (`surface.nativeWindow()`) ve `android.view.Surface`'ı (`surface.javaSurface()`: libmpv'nin `wid`'i) olarak verir; değiştikçe ve giderken `surface.onChanged` ve `surface.onDestroyed` çağrılır. Varsayılan olarak uygulamanın içeriğinin arkasındadır (`zOrder`): uygulamanın üstüne çizdiği — oynatıcının denetimleri — görüntünün üstünde görünür. `AndroidEmbeddedExternalSurface` (Compose'da bir `TextureView`) ise uygulamanın kendi içeriği gibi çizilir: kırpılır, soldurulur, dönüştürülür; her kare kopyalanır.

Resim içinde resim etkinliğindir (`LocalActivity.current`): Android'in `PictureInPictureParams.Builder()`'ıyla (en-boy oranı, kendiliğinden girme, kesintisiz boyutlanma, bir lambda çalıştıran `RemoteAction` eylemleri) `enterPictureInPictureMode` ve `setPictureInPictureParams`; penceresinin nereden büyüyeceği için `Modifier.pictureInPictureSourceRectHint()`; arayüzün orada yalnızca görüntüyü göstermesi için `rememberIsInPipMode()`. Kullanıcı uygulamadan çıkarken yalnızca bir video oynuyorsa kendiliğinden girmesi için (Android'in önerdiği yol) parametrelerde `setAutoEnterEnabled(isPlaying)` oynatma değiştikçe güncel tutulur (ona bağlı bir efektle) ve oynatıcının ekranı kompozisyondan çıkarken `false` yapılır (`DisposableEffect`'in `onDispose`'u); KompozR'ın etkinliği eski Android'lerde de girer (`onUserLeaveHint`). Uygulamanın kökü orada yalnızca videoyu gösteriyorsa oynatıcı, bu sırada kompozisyondan çıkan ekranın dışında tutulur (bir ViewModel'de): oynamayı sürdürür, ekran geri gelince onu yeniden bulur. Pencereyi X'iyle kapatmak, etkinliği resim içinde resimdeyken ya da ondan yeni çıkmışken, bir `ON_RESUME`'dan önce durdurur (`ON_STOP`): Android'in önerdiği gibi video o zaman duraklatılır, tam ekrana dönerken (sürdürülünce) duraklatılmaz. Etkinliğin, uygulamanın manifest'inde `android:supportsPictureInPicture="true"` olması gerekir. `Modifier.screenBrightness`, `Modifier.screenOrientation` ve `Modifier.hideSystemBars`, `keepScreenOn` gibi, yerleşim ağaçta durdukça geçerlidir.

<!-- example: kr/platform/video.kr -->
```kotlin
package guide.platform

import android.util.Rational
import android.view.Surface
import dev.kompozr.foundation.*
import dev.kompozr.lifecycle.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// What draws the video: a player of the app's own (libmpv, MediaCodec, a renderer), given the surface itself.
interface VideoRenderer {
    fun attach(surface: Surface, width: Int, height: Int)
    fun resize(width: Int, height: Int)
    fun detach()
}

// A video's screen on Android: the picture drawn straight into a surface behind the controls, the controls hidden in
// picture-in-picture (entered by a button, or by itself as the user leaves), the screen brighter, landscape and
// immersive while it is shown.
@Kompozable
fun VideoScreen(player: VideoRenderer) {
    val activity = LocalActivity.current
    val inPip = rememberIsInPipMode()
    LaunchedEffect(Unit) {
        val params = PictureInPictureParams.Builder()
            .setAspectRatio(Rational(16, 9))
            .setAutoEnterEnabled(true)
            .build()
        activity?.setPictureInPictureParams(params)
    }
    Box(
        modifier = Modifier.fillMaxSize()
            .screenBrightness(0.8f)
            .screenOrientation(ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE)
            .hideSystemBars(),
    ) {
        AndroidExternalSurface(modifier = Modifier.fillMaxSize().pictureInPictureSourceRectHint()) {
            onSurface { surface, width, height ->
                player.attach(surface, width, height)
                surface.onChanged { w, h -> player.resize(w, h) }
                surface.onDestroyed { player.detach() }
            }
        }
        if (!inPip) {
            Button(
                onClick = { activity?.enterPictureInPictureMode(PictureInPictureParams.Builder().build()) },
                modifier = Modifier.align(Alignment.BottomCenter),
            ) {
                Text("Picture in picture")
            }
        }
    }
}
```

<!-- example: rs/platform/video.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

// What draws the video: a player of the app's own (libmpv, MediaCodec, a renderer), given the surface itself.
pub trait VideoRenderer {
    fn attach(&self, surface: &AndroidSurface, width: i32, height: i32);
    fn resize(&self, width: i32, height: i32);
    fn detach(&self);
}

// A video's screen on Android: the picture drawn straight into a surface behind the controls, the controls hidden in
// picture-in-picture (entered by a button, or by itself as the user leaves), the screen brighter, landscape and
// immersive while it is shown.
#[kompozable]
pub fn VideoScreen(player: Rc<dyn VideoRenderer>) {
    let activity = LocalActivity.current();
    let in_pip = remember_is_in_pip_mode();
    LaunchedEffect((), {
        let params = PictureInPictureParamsBuilder()
            .set_aspect_ratio(Some(Rational(16, 9)))
            .set_auto_enter_enabled(true)
            .build();
        if let Some(activity) = activity {
            activity.set_picture_in_picture_params(&params);
        }
    });
    Box(
        modifier = Modifier
            .fill_max_size()
            .screen_brightness(0.8)
            .screen_orientation(ActivityInfo::SCREEN_ORIENTATION_SENSOR_LANDSCAPE)
            .hide_system_bars(),
        content = {
            AndroidExternalSurface(
                modifier = Modifier.fill_max_size().picture_in_picture_source_rect_hint(),
                on_init = |scope| {
                    let player = player.clone();
                    scope.on_surface(move |_, surface, width, height| {
                        let player = player.clone();
                        async move {
                            player.attach(&surface, width, height);
                            let (p, q) = (player.clone(), player.clone());
                            surface.on_changed(move |_, w, h| p.resize(w, h));
                            surface.on_destroyed(move |_| q.detach());
                        }
                    });
                },
            );
            if !in_pip {
                Button(
                    on_click = {
                        if let Some(activity) = &activity {
                            activity.enter_picture_in_picture_mode(&PictureInPictureParamsBuilder().build());
                        }
                    },
                    modifier = Modifier.align(Alignment::BottomCenter),
                    content = { Text("Picture in picture") },
                );
            }
        },
    );
}
```

Yüzeyler ve pencere denetimleri Android'indir: başka yerlerde yüzeyler yerleşir ve hiçbir şey göstermez, pencere denetimleri bir şey yapmaz (masaüstünde tam ekran `WindowState.placement`'tır). Resim içinde resim öyle değil: sonraki bölüm. Bkz. [KompozR'ın yapmadıkları](../../limits.tr.md).

KompozR'ın etkinliği baştan kenardan kenaradır, androidx.activity'nin `enableEdgeToEdge()`'i nasıl yapıyorsa: içerik saydam sistem çubuklarının altında, simgeleri gece kipine uyar. Kendi koyu teması (bir anahtarı) olan bir uygulama çubukları Compose'un uygulamaları gibi ona uydurur: bir `DisposableEffect(activity, darkTheme)` içinde `activity?.enableEdgeToEdge(statusBarStyle = SystemBarStyle.auto(0, 0) { darkTheme }, navigationBarStyle = SystemBarStyle.auto(DefaultLightScrim, DefaultDarkScrim) { darkTheme })` (vitrinin `ShowcaseApp`'i böyle yapar). `SystemBarStyle.dark(scrim)` ve `SystemBarStyle.light(scrim, darkScrim)` bir çubuğun görünüşünü sabitler ve perdesini çizer. Biçemlere yapılandırma değiştikçe yeniden bakılır. Başka yerlerde çağrı bir şey değiştirmez.

## Masaüstünde ve web'de resim içinde resim

Resim içinde resim, Android'de de, `kompoz-pip` kütüphanesinindir (şemsiyenin `pip` özelliği, `full`'da vardır;
doğrudan crate'lerle: `kompoz_platform::link_libraries!(kompoz_pip);`). Aynı API bir masaüstünün ya da web'in penceresini resim içinde resme alır: etkinliğin `enterPictureInPictureMode(params)` ve `setPictureInPictureParams(params)`'ı, `rememberIsInPipMode()`, `isInPictureInPictureMode`, `LocalActivity.current?.maxNumPictureInPictureActions` (platformda varsa 0'dan büyük: bir düğme göstermeden önce sorulacak yer), içindeyken yaşam döngüsü `STARTED` (duraklatılmış), penceresi kapatılınca `ON_STOP`, `framesPaused` ve `lifecycleState` Android'deki gibi. Uygulamanın kendi penceresi küçük pencere olur: ötekilerin üstünde, görev çubuğunun dışında, parametrelerin en-boy oranında, ekranın genişliğinin dörtte biri (240 ile 560 dp arası), sağ alt köşesinde; uygulamanın orada oluşturduğu Android'dekiyle aynıdır (`rememberIsInPipMode()`: yalnızca video). İşaretçi üstüne gelince KompozR denetimlerini üstüne çizer: kapat (pencere geri döner ve simge durumuna küçülür, etkinlik durur), uygulamaya dön (pencere eskisi gibi, önde) ve parametrelerin `RemoteAction`'ları (ilk üçü, simgeleriyle: bir kaynağın kodlanmış resmi ya da KompozR'ın çizdiği sistemin `ic_media_play`, `ic_media_pause`, `ic_media_next`, `ic_media_previous`'ı); sürüklenerek taşınır, kenarlarından ve köşelerinden en-boy oranı korunarak boyutlanır. `setAutoEnterEnabled(true)` ile pencere simge durumuna küçültülünce kendiliğinden girer (Android'inki kullanıcı uygulamadan çıkınca girdiği gibi); kapatıldıktan sonra pencere geri getirilene dek yeniden girilmez.

- Windows: çerçevesiz bir `WS_EX_TOPMOST` araç penceresi (görev çubuğunun ve Alt+Tab'ın dışında); en-boy oranını Windows'un kendi boyutlandırması korur.
- macOS: yüzen düzeyde, her Space'te ve tam ekran uygulamaların üstünde kenarlıksız bir pencere, içeriğinin en-boy oranı ayarlı; önce tam ekran pencereden çıkılır.
- Linux X11: `_NET_WM_STATE_ABOVE`, her masaüstünde olması istenir (yapışkan, `_NET_WM_DESKTOP` hepsi), görev çubuğunun ve sayfalayıcının dışında, süslemesiz, en-boy oranı boyut ipuçlarında; pencere yöneticisi taşır ve boyutlar (`_NET_WM_MOVERESIZE`).
- Linux Wayland: bir istemci bir pencereyi ötekilerin üstüne koyamaz, yerini de belirleyemez. Bileşikleştiricide wlr-layer-shell varsa (KDE Plasma, Sway, Hyprland) pencere, çıkışın sağ alt köşesinde bir kaplama katman yüzeyi olarak yeniden açılır (o çıkış içinde KompozR taşır ve boyutlar); başka yerlerde (GNOME) bileşikleştiricinin yerleştirdiği küçük, çerçevesiz bir pencere olur. Bir resim içinde resim protokolü (`xx_pip_v1`) hazırlanıyor; KWin'de bir anahtarın arkasında deneysel bir sürümü var, henüz kullanılmıyor.
- Web: Document Picture-in-Picture API'si (Chromium 116+): uygulamanın tuvali tarayıcının kendi resim içinde resim penceresine gider, o kapanınca geri gelir. Tarayıcı bir kullanıcı hareketi ister: bir tıklamadan (bir düğme) girilir; kendiliğinden girme ortam oturumunun `enterpictureinpicture`'ıdır (Chromium, bir video oynarken ve sekme gizlenince). Firefox'ta ve Safari'de Document Picture-in-Picture yok: orada `maxNumPictureInPictureActions` 0'dır. Safari bir videonun kendi resim içinde resmini (aşağıda) sunar; Firefox ise bir sayfaya hiçbirini açma yolu vermez (onun resim içinde resmi, sayfanın gösterdiği bir `<video>` üzerindeki kullanıcının düğmesidir ve KompozR videolarını tuvalinde çizer), bu yüzden orada ikisi de desteklenmez ve uygulama iki düğmeyi de göstermemelidir — video sekmesinde oynamayı sürdürür.

Bir video oynatıcının kendisininki de var: ortam oynatıcısının `isPipSupported`, `isPipEnabled` (uygulamanın izni, başta kapalı), `isPipActive` ve `enterPip()`'i (Nucleus'unki, bir `PipResult`). Platformda varsa video öğesininkidir — macOS'ta AVKit'in `AVPictureInPictureController`'ı, tarayıcının `<video>` resim içinde resmi (Chromium'unki, Safari'ninki; hiçbir sayfanın açamadığı Firefox'unki değil) —: videoyu kendi denetimleriyle tek başına gösteren sistem penceresi; başka yerlerde (Windows, Linux, Android) videonun en-boy oranıyla etkinliğinki.

Simge durumundaki bir pencere her masaüstünde olduğu gibi oluşturmayı sürdürür (kareler duraklatılmış, efektleri ve yaşam döngüsü `STARTED`); bileşikleştiricinin gizli bir pencerenin kare geri çağrılarını durdurduğu Wayland'de de.

## Video ve HDR

`VideoPlayerSurface` çözücünün karelerini geldikleri gibi GPU'da çizer: platformun verdiği yerde çözücünün kendi
tamponları (Linux'ta VA-API dmabuf'u, macOS'ta IOSurface, Windows'ta paylaşılan Direct3D 11 dokusu, Android'de bir
ImageReader'ın AHardwareBuffer'ı), YCbCr'den orada, akışın renkleriyle çevrilir. HDR bir video (HDR10, HLG) ekranın SDR beyazına ton eşlenir, ekran HDR ise HDR
gösterilir: `LocalHdrCapabilities.current` pencerenin ekranının ne gösterdiğini söyler (HDR türleri, tepe ve SDR beyazı
parlaklıkları, `is_hdr()`, `headroom()`), Android'in `Display.getHdrCapabilities()`'i gibi; HDR video gösterilirken
pencere kendiliğinden HDR renk uzayına geçer. Bir oynatıcının `VideoOutput::video_color()`'ı (ve `is_hdr()`'ı)
videonun renklerini söyler, media3'ün `Format.colorInfo`'su gibi. `KOMPOZ_HDR=0` pencereleri SDR'de tutar;
`KOMPOZ_HDR=1` sistemin söylemediği yerde ekranı HDR sayar (HDR'yi yöneten bir Wayland bileşikleyicisi);
`KOMPOZ_HDR=extended` Android 14+'ta HDR10 yerine genişletilmiş aralıklı çıkışı dener (sınırlara bakın). Web'de HDR bir videonun tuvali WebGPU'nun
genişletilmiş ton eşlemesiyle yarım kayan noktalı olur (tarayıcıda yoksa SDR).

`VideoPlayerSurface(state, surface_type = VideoSurfaceType::NativeLayer)` (media3'ün `SURFACE_TYPE_SURFACE_VIEW`'ı;
varsayılan `Texture`, `SURFACE_TYPE_TEXTURE_VIEW`'dır) videoyu bunun yerine sistemin kendi yüzeyinde gösterir —
Android'de pencerenin arkasındaki SurfaceView, Wayland'de bir alt yüzey, web'de tuvalin altındaki `<video>`, macOS
görünümünün Metal katmanının altındaki bir AVPlayerLayer, Windows penceresinin arayüzünün altındaki bir
DirectComposition görseli (bir tane varken pencere DirectComposition üzerinden gösterilir); X11'de içeriğin üstünde,
uygulamanın çizdiği yerden kesilen bir çocuk pencere — çözücünün tamponlarını sistem birleştirir: en az güç ve kopya,
ama KompozR'ın kırpmaları, dönüşümleri, saydamlığı ve etkileri resme ulaşmaz. Uygulamanın üstüne çizdikleri
(altyazılar, üst katman, yarı saydam denetimler ve gölgeleri) resimle karışır; yalnızca X11'de yarı saydam bir kısım
orada resmi değil uygulamanın karesini gösterir. Resim `content_scale` neyse öyle ölçeklenir, içerik olarak çizilen
kareler gibi: yüzey resim kadar büyüktür, ortalanır ve taştığı yerde kutu onu keser (Crop); kendi siyah şeritleri
yoktur (kenar boşlukları yüzeyin altına çizileni gösterir). Döndürülmüş saklanan bir video (bir telefonun dikey
çekimi) orada da dik gösterilir; yüzey döndürülmüş resmin biçimindedir.
Platformda böyle bir yüzey yoksa kareler içerik olarak çizilir.
Her platform için [sınırlara](../../limits.tr.md#video-oynatıcı) bakın.

KompozR'ın VP8 ve VP9 için kendi yazılım çözücüleri (`kompoz-vpx`, bir platformun kendi çözücüsü olmadığı yerler için),
hızları, lisans ve patent durumları: [yazılım video çözücüleri](../../reference/tr/software-video-decoders.md);
AV1 için (`kompoz-av1`): [AV1 çözücüsü](../../reference/tr/av1-decoder.md). Çizici, verdikleri her kare düzenini
(8, 10 ve 12 bitte 4:2:0, 4:2:2, 4:4:0 ve 4:4:4, düzlemlerde RGB, tek renkli) çizer; düzlemleri çözücünün yazdığı
gibi verilir.

## KompozR'ın kendisinin çözdüğü videolar

AV1, VP9, VP8 ve Theora, cihazda hangi çözücüler olursa olsun her platformda oynar: platformun bir video için çözücüsü
yoksa — kodeğinin ya da profilinin veya bit derinliğinin çözücüsü yoksa (AV1 çözücüsü 8 bit olan bir telefonda 10
bitlik bir AV1, bir VP9 profil 2) — KompozR görüntüyü kendi çözücüleriyle (`kompoz-av1`, `kompoz-vpx`,
`kompoz-theora`) işlemcide, arayüz iş parçacığının dışında çözer ve karelerini çizicinin önüne çözücünün yazdığı gibi
koyar. Oynatıcı platformun çözücüsündeki gibi davranır: ses eş zamanlı, tam ve anahtar kare atlamaları, çözme geride
kalınca atlanan kareler, istatistikler, küçük resimler ve video izinin `playable` değeri.
`create_media_playback_state(extension_renderer_mode = …)` (Media3'ün `EXTENSION_RENDERER_MODE_*` değerleri) her
oynatıcı için seçer: varsayılan `ON`, KompozR'ın çözücülerini yalnızca platformun videoyu çözemediği yerde kullanır;
`PREFER` onları çözebildikleri her videoda kullanır, her cihazda aynı görüntü; `OFF` hiç kullanmaz (böyle bir videonun
izi o zaman oynatılamaz diye bildirilir). Her kodek ailesi, uygulamanın yalnızca o kodeği kendisi oynatacağı yerde
eklediği bir KompozR kütüphanesidir: `media-codecs-av1` (AV1; derlenmesi nasm ister), `media-codecs-vpx` (VP8 ve VP9)
ve `media-codecs-theora` (`media-codecs` hepsi, sesinkiler de). Yalnız `media`'da hiçbiri yoktur: hiçbir kütüphanesi
eklenmemiş bir kodek yalnızca platformun onu çözdüğü yerde oynar.

- **Linux**: KompozR'ın çözücüleri uygulamanın sürecinde GStreamer öğeleridir (`kompozav1dec`, `kompozvp9dec`,
  `kompozvp8dec`, `kompoztheoradec`); ortamın geri kalanını — sesi, altyazıları, uyarlanabilir yayınları — GStreamer
  her zamanki gibi oynatır.
- **Android**: ExoPlayer onları bir Media3 eklenti oluşturucusu olarak alır; MediaCodec motoru onları sesin saatine göre
  gösterir. Android'in ayıklayıcılarının okumadığı Theora (Ogg ya da Matroska içinde) sesiyle oynar. Yerel bir
  SurfaceView'da (`VideoSurfaceType::NativeLayer`) kareleri, görünümün penceresinde KompozR'a ait bir katmanda, HDR de
  içinde, gösterilir: bileştirici alabiliyorsa çözüldüğü gibi, yoksa KompozR'ın çizicisi onları GPU'da katmana çizer
  (renk dönüşümü ve görünüşle, her HDR sahnesi kendi tepesine göre ton eşlenerek).
- **Windows**: süreçte kayıtlı, KompozR'ın bir Media Foundation çözücüsü; kodekler Mağaza'nın video eklentileri olmadan
  da oynar. Farklı kiplerde oynatıcılar aynı anda açık olsa da her oynatıcının kipi kendinedir; kareleri Media
  Foundation'ın dönüştürdüğü gibi değil, KompozR'ın çözdüğü gibi gösterilir — yerel bir katmanda da (orada KompozR'ın
  çizicisi çizer) ve küçük resimlerde de.
- **macOS**: MP4 ve QuickTime dosyalarında ses AVFoundation'da çalmayı sürdürürken KompozR, VideoToolbox'ın
  çözemediği görüntüyü (VP8; Mac'in donanım çözücüsü yoksa VP9 ve AV1) çözer.
- **Web**: tarayıcının o kodek için WebCodecs çözücüsü varsa o, yoksa uygulamanın modülüne derlenmiş KompozR
  çözücüleri (Chrome'da Theora, Safari'de AV1 ya da Ogg, her yerde IVF), sayfanın iş parçacığı dışında bir çözme
  işçisinde (dosya orada HTTP aralık istekleriyle okunur; büyük bir dosyada uzağa atlamak yalnızca o çevreyi indirir);
  tarayıcı sesi çalabiliyorsa `<video>` (KompozR görüntüyü gösterdiğinde bir `<audio>`) sesi yine çalar, görüntü ona
  uyar. HDR kareler renklerini korur (PQ, HLG, BT.2020 ve HDR10'un üst verisi), WebCodecs'inkiler de. Tarayıcının
  çözemediği HLS ve DASH sürümleri (Media Source Extensions'ının almadığı AV1 ya da VP9) aynı çözücülerle oynar,
  kaydedilmiş indirmeler de Cache Storage'dan çevrimdışı oynar. Çapraz köken yalıtımlı bir sayfada
  (`Cross-Origin-Opener-Policy: same-origin` ve `Cross-Origin-Embedder-Policy: require-corp` başlıklarıyla sunulan,
  uygulaması `kompoz web build --threads` ile derlenmiş) AV1 ve VP9 birden çok iş parçacığında çözülür, böylece
  1080p yetişir; başka yerlerde işçinin tek iş parçacığında. Barındırma için
  [başvuruya](../../reference/tr/software-video-decoders.md) bakın.
- **Başsız (headless)**: bu kodekleri KompozR'ın kendi motoru oynatır, her makinede aynı.

Her platformda bu kareler çözücünün onlar için söylediklerini korur: H.273'ün adlandırdığı her renk (YCgCo, ICtCp, ST
2085, renk koordinatlarından türetilen matrisler, film ana renkleri, BT.1361 eğrisi ve ötekiler; platformun kendi boru
hattının adını bilmediği yerde de), her düzen ve derinlik, HDR10'un durağan üst verisi ve her karenin dinamik HDR üst
verisi — AV1'in üst veri OBU'larındaki HDR10+ ve bir Dolby Vision RPU'sunun 1. düzeyi, WebM'in BlockAdditional'ındaki
VP9 HDR10+'sı —; böylece ton eşleme her sahnenin tepesini izler. Dolby Vision profil 10 bir video AV1 tabanını kendi
renkleriyle oynatır (10.1 HDR10, 10.4 HLG olarak).

Platform dosyanın kabını okuyamıyorsa (macOS'ta WebM, Matroska, Ogg ve IVF; Windows'ta IVF; Windows'un okumadığı bir
Ogg; tarayıcının oynatamadığı IVF ya da Ogg), onu KompozR'ın kendi motoru oynatır — görüntüsünü de sesini de; sesi de
KompozR çözer (aşağıda). Bkz. [sınırlar](../../limits.tr.md#video-oynatıcı).

## KompozR'ın kendisinin çözdüğü sesler

Opus, Vorbis, FLAC, MPEG sesi (MP3 ile Katman I ve II) ve PCM (WAV'ın, Matroska'nın, QuickTime'ın ve MP4'ün; A-law ve
μ-law da) platformun çözemediği yerde KompozR'ın Rust ile yazılmış kendi çözücüleriyle (`kompoz-opus`,
`kompoz-vorbis`, `kompoz-flac`, `kompoz-mp3`) çözülür: önce platformun çözücüsü çalar, yoksa KompozR'ınki; kural
videolardaki `extension_renderer_mode` ile aynıdır (`ON` platformda çözücü yoksa, `PREFER` her zaman, `OFF` hiçbir
zaman). Başvuru çözücülerinin verdiği örnekleri verirler (FLAC ve PCM aynı örnekleri; Opus, RFC 8251'in
`opus_compare` ölçüsüyle libopus'a karşı denetlenir; Vorbis, libvorbis'ten bir kayan nokta yuvarlaması kadar ayrılır;
MPEG sesi, ISO/IEC 11172-4'ün tam doğruluğuyla mpg123'e karşı denetlenir); her kabın baş ve son kırpması uygulanır (Ogg'un ön atlaması ve son granül
konumu, Matroska'nın `CodecDelay` ve `DiscardPadding` değerleri, MP4'ün düzenleme listesi, LAME'in ve Xing'in boşluksuz
başlıkları). Neleri çözdükleri, nasıl denetlendikleri ve lisansları:
[yazılım ses çözücüleri](../../reference/tr/software-sound-decoders.md). Video çözücüleri gibi her biri ayrı bir
kütüphanedir: `media-codecs-opus`, `media-codecs-vorbis`, `media-codecs-flac`, `media-codecs-mp3`.

Bir müzik arşivinin kayıpsız ve DSD biçimlerinin de KompozR'ın kendi çözücüleri vardır, her biri ayrı bir
kütüphane: ALAC (`media-codecs-alac`), WavPack (`media-codecs-wavpack`: kayıpsız ve hibrit bir dosyanın kayıplı
kısmı), Monkey's Audio (`media-codecs-ape`: 3.95 ile 3.99 sürümleri) ve DSD (`media-codecs-dsd`: DSF ve DSDIFF,
DSD64'ten DSD512'ye, 120 dB'lik doğrusal evreli Kaiser pencereli bir FIR ile 176,4 kHz'lik, 48 kHz'in katlarındaki
DSD için 192 kHz'lik PCM'e — `kompoz::media_codec_dsd::set_pcm_rate(PcmRate::Standard)` ile bunun yarısına —
çevrilir). KompozR'ın ayırıcısı AIFF ve AIFF-C, CAF, `.wv`, `.ape`,
`.dsf` ve `.dff` dosyalarını, MP4 ve Matroska'daki ALAC'ı okur; platformun motorunun çalamadığı her yerde KompozR'ın
kendi motoru çalar (Linux'ta da, sesi PulseAudio ya da PipeWire'da). Kayıpsızlar ffmpeg'in ve `wvunpack`'in verdiği
örnekleri bit bit verir. Her birinin neyi çözüp neyi dışarıda bıraktığı, süzgecin ölçüleri:
[kayıpsız ve DSD ses](../../reference/tr/lossless-sound-decoders.md).

KompozR'ın kendi motoru Matroska ve WebM, Ogg, MP4 ve QuickTime, FLAC, MP3, WAV, AIFF, CAF, WavPack, Monkey's
Audio, DSF ve DSDIFF dosyalarının sesini okur ve platformun ses çıkışında çalar — macOS'ta Core Audio, Windows'ta
WASAPI, Linux'ta PulseAudio (ya da PipeWire'ınki), Android'de AAudio, webde bir `AudioContext` —; görüntü, duyulan
sese uyar (ExoPlayer'daki gibi). Oturumlarında öbür motorlardakiler vardır: tam atlamalar, ses düzeyi, perdesi korunan
ya da hıza uyan hız, ekolayzır ve ses yüksekliği, atlanan sessizlikler, ses izi seçimi (`select_track`), yalnızca ses
çalan oynatıcılar. Çaldığı yerler:

- **macOS**: WebM, Matroska, Ogg ve IVF dosyaları (AVFoundation hiçbirini okumaz), görüntülü ya da görüntüsüz; bir de
  AVFoundation'ın açtığı ama sesini AudioToolbox'ın çözemediği yerel bir dosya (MP4 içinde Vorbis; çözücüsü olmayan
  bir Mac'te Opus, FLAC ya da MPEG sesi; `PREFER` ile hepsi), motor dosyanın tamamını çalabildiğinde: görüntü yoksa,
  oynatıcı yalnızca sesliyse ya da görüntüyü KompozR çözüyorsa; bir de WavPack, Monkey's Audio, DSF ve DSDIFF
  dosyaları.
- **Windows**: IVF dosyaları, Windows'un Ogg okuyamadığı yerde (Web Media Extensions yoksa) Ogg dosyaları ve AIFF,
  CAF, WavPack, Monkey's Audio, DSF ve DSDIFF dosyaları.
- **Linux**: AIFF, CAF, WavPack, Monkey's Audio, DSF ve DSDIFF dosyaları; sesleri GStreamer üzerinden değil,
  PulseAudio'da (ya da PipeWire'ın pulse sunucusunda) çalar.
- **Android**: MediaCodec motorunda, MediaExtractor'ın okumadığı AIFF, CAF, WavPack, Monkey's Audio, DSF ve DSDIFF
  dosyaları.
- **Web**: görüntüsünü KompozR'ın çözdüğü ve sesini tarayıcının çalamadığı bir ortam (Safari'de bir Ogg) ve
  tarayıcının çalamadığı yalnızca sesli bir dosya (bu kayıpsız ve DSD dosyaları da); ses, sayfanın iş parçacığının
  dışında, dosyayı HTTP aralık istekleriyle okuyan çözme işçisinde çözülür (uzun bir kaydın sonlarına atlamak yalnızca
  oranın çevresini indirir).
- **Başsız (headless)**: ses dosyaları ve videolar; ses çözülür ama duyulmaz (çıkış yok), saat gerçek zamanda ilerler.

Platformların kendi motorları KompozR'ın ses çözücülerini kendi içlerinde kullanır, ortamın geri kalanı yine onlarındır:

- **Linux**: GStreamer öğeleri (`kompozopusdec`, `kompozvorbisdec`, `kompozflacdec`, `kompozmpadec`); `PREFER` ile
  GStreamer'ın çözücülerinin üstünde, `ON` ile altında sıralanır, `OFF` ile kaydedilmez.
- **Windows**: süreçte kaydedilen bir Media Foundation ses çözücü dönüştürücüsü (Opus, Vorbis, FLAC, MP3, MPEG sesi):
  `ON` ile Windows'un çözücüsü olmayan kodekler için, `PREFER` ile hepsi için; her oynatıcının kipi kendi ortamı için
  karar verir.
- **Android**: ExoPlayer'ın `KompozAudioRenderer`'ı, oynatıcının kipine göre yerleşen bir Media3 eklenti oluşturucusu
  (`ON` ile MediaCodec'inkinden sonra, `PREFER` ile önce); MediaCodec motoru onlarla doğrudan çözer.

AAC, AC-3, E-AC-3, DTS, TrueHD ve KompozR'ın çözücüsü olmayan öbür sesler platforma bırakılır: platformda da çözücü
yoksa izleri `playable` değeri false olarak listelenir.

<!-- example: kr/platform/software_decoders.kr -->
```kotlin
package guide.platform

import dev.kompozr.media.engine.*

// A player of a video library made of AV1 and VP9 files: KompozR's own decoders decode them on every device, the
// same pictures everywhere, rather than the platform's where it has one (Media3's EXTENSION_RENDERER_MODE_PREFER).
// `ON`, the default, uses them only where the platform has no decoder for the video; `OFF` never.
fun libraryPlayer(): MediaPlaybackState =
    createMediaPlaybackState(extensionRendererMode = ExtensionRendererMode.PREFER)
```

<!-- example: rs/platform/software_decoders.rs -->
```rust
use kompoz::media_engine::{ExtensionRendererMode, MediaPlaybackState, create_media_playback_state};

// A player of a video library made of AV1 and VP9 files: KompozR's own decoders decode them on every device, the
// same pictures everywhere, rather than the platform's where it has one (Media3's EXTENSION_RENDERER_MODE_PREFER).
// `ON`, the default, uses them only where the platform has no decoder for the video; `OFF` never.
pub fn library_player() -> MediaPlaybackState {
    kompoz::named_args!(create_media_playback_state(extension_renderer_mode = ExtensionRendererMode::PREFER))
}
```

## Android'in medya motorları

Android'de aynı oynatıcının arkasında iki motor vardır. KompozR'ın kendi MediaCodec motoru `media` kütüphanesinindir:
yalnızca NDK'nin MediaExtractor'ını, MediaCodec'ini ve AAudio'sunu kullanır, Java yanı (`:kompoz-media`) hiçbir AndroidX
ve Media3 taşımaz — hiçbir Google ya da AndroidX kitaplığı taşımaması gereken bir uygulama yalnızca `media`'yı ekler ve
dosyaları, `content://` ve `fd:` kaynaklarını ("birlikte aç"ın verdiği, bir galerinin MediaStore videoları),
varlıkları ve http(s) ortamlarını oynatır: çözücünün donanım arabellekleri GPU'da, HDR10/HLG/HDR10+, Dolby Vision
(çözücüsüyle ya da uyumlu temel katmanıyla), izleri ve akış içi altyazıları, perdesi korunan hız, döngüler, atlamalar,
yerel katman ve küçük resimlerle. ExoPlayer (Media3) ayrı bir kütüphanedir, `media-exoplayer` (kompoz-media-exoplayer;
Gradle modülü Media3'ün ExoPlayer'ıyla `:kompoz-media-exoplayer`): uyarlamalı akışları (HLS, DASH, Smooth Streaming;
`media-streaming` özelliği onu getirir) oynatır, ortamları çevrimdışı oynatmak için indirir, bir disk önbelleği tutar.
Eklendiğinde bağlanırken kendini kaydeder ve `AndroidEngine::Auto` (varsayılan) onu seçer; o yokken `Auto`
MediaCodec'tir, ExoPlayer'ı istemek neyin ekleneceğini söyleyerek başarısız olur, MediaCodec motorunda açılan bir
uyarlamalı akış ExoPlayer'ın olduğunu söyleyen bir kaynak hatasıyla başarısız olur, bir indirme de günlükte bunu
söyleyerek reddedilir. `set_default_android_engine` motoru bütün uygulama için,
`create_media_playback_state(android_engine = …)` tek bir oynatıcı için söyler. Sistemin medya oturumu
`media-control`'ündür ve iki motorun oynatmasını da gösterir: MediaStyle bildirimi ve `mediaPlayback` ön
plan hizmetiyle çerçevenin kendi `android.media.session.MediaSession`'ı (`:kompoz-media-session`, AndroidX'siz: kilit
ekranı, hızlı ayarlar, kulaklıkların ve Bluetooth'un tuşları) ya da Android Auto, Wear OS ve oynatmayı sürdürme için
gezilebilir kitaplığıyla Media3'ün oturumu (`:kompoz-media-session-media3`: `media-control` ile birlikte
`media-exoplayer`'ın da açtığı `media-session-media3`). Platformun ne gösterdiğini `is_media_session_available()` ve
`is_media_library_available()` söyler.

Hiçbir motor bir oynatıcı açılırken ya da giderken arayüz iş parçacığını bekletmez: görünüme kaydırılıp yeniden
çıkarılan bir video bölümü kaydırmayı akıcı bırakır. ExoPlayer'ın oynatıcısı kendine ait bir iş parçacığında kurulur
ve arayüz iş parçacığı ilk boş kaldığında ona verilir (uygulamanın bu arada istedikleri o zaman sırayla yapılır);
bırakılan bir oynatıcı hemen durdurulur, çözücüleri oynatma iş parçacığında bırakılır, o iş parçacığı işini bitirince de
oynatıcı bırakılır. MediaCodec motorunun oynatıcısı baştan kendi iş parçacığıdır.

İkisi de bir ortamın ses izlerini aynı biçimde listeler, AC-3, E-AC-3 ve DTS olanları da; her birini kodlamasının MIME
türüyle (`sample_mime_type`, Kotlin'de `sampleMimeType`, Media3'ün adlarıyla: `audio/ac3`, `audio/eac3`,
`audio/vnd.dts`, `video/hevc`, …; her platformun motoru söyleyebildiği yerde doldurur). Aygıtta çözücüsü olmayan bir
izin (çoğu telefonda DTS) `tracks` içindeki `playable`'ı false'tur: onu seçmek bir şey yapmaz ve başka sesi olmayan bir
video sessiz oynar; uygulama böylece nedenini söyleyebilir. Tek sesi böyle bir iz olan ve görüntü göstermeyen bir ortam
iki motorda da aynı biçimde açılamaz: `VideoPlayerError.CodecError`, iletisi biçimleri adlandıran "format not
supported: …" (çözücüsü olmadığında GStreamer motoru da böyle yapar).


<!-- example: kr/platform/media_engine.kr -->
```kotlin
package guide.platform

import dev.kompozr.media.engine.*

// An app that carries no Google or AndroidX library has `media` without `media-exoplayer`: its players play through
// KompozR's own MediaCodec engine. Said here too, an app with both picks it for every player.
fun useOwnEngine() {
    setDefaultAndroidEngine(AndroidEngine.MediaCodec)
}

// One player on ExoPlayer (`media-exoplayer`) whatever the app's default: an HLS stream, only ExoPlayer plays it.
fun streamPlayer(): MediaPlaybackState = createMediaPlaybackState(androidEngine = AndroidEngine.ExoPlayer)
```

<!-- example: rs/platform/media_engine.rs -->
```rust
use kompoz::media_engine::{
    AndroidEngine, MediaPlaybackState, create_media_playback_state, set_default_android_engine,
};

// An app that carries no Google or AndroidX library has `media` without `media-exoplayer`: its players play through
// KompozR's own MediaCodec engine. Said here too, an app with both picks it for every player.
pub fn use_own_engine() {
    set_default_android_engine(AndroidEngine::MediaCodec);
}

// One player on ExoPlayer (`media-exoplayer`) whatever the app's default: an HLS stream, only ExoPlayer plays it.
pub fn stream_player() -> MediaPlaybackState {
    kompoz::named_args!(create_media_playback_state(android_engine = AndroidEngine::ExoPlayer))
}
```

## Boşluksuz çalma listeleri ve çapraz geçişler

Bir çalma listesinin ses öğeleri aralarında hiçbir şey olmadan art arda çalar: sonraki öğe önceden
açılır ve sesi öncekinin sesini örneği örneğine izler, her dosyanın kodlayıcı gecikmesi ve dolgusu atılarak — bir
MP3 kodlayıcısının ilk örnekten önce ve son örnekten sonra koyduğu sessizlik (ne kadar olduğunu LAME'in ya da
Xing'in başlığı söyler), bir MP4'ün düzenleme listesi ya da iTunSMPB'si, Ogg'un pre-skip'i ve son granülü —; böylece
tek parça kaydedilmiş bir albüm tek parça çalar. KompozR'ın kendi motoru bunu ayırıcılarının okuduğu her biçimde,
Android'in MediaCodec motoru yerel öğelerde aynı AAudio akışında (MediaExtractor'ın `encoder-delay`'i ve
`encoder-padding`'i), ExoPlayer Media3'ün yaptığı gibi, Linux'ta GStreamer'ın playbin3'ü kendi kırpmasıyla yapar;
macOS'un kuyruk oynatıcısı da sonraki öğeye boşluksuz geçer; Windows'un Media Foundation'ı sonraki öğeyi sonda
yerine koyar (önceden açılır, ama boşluksuz değil). Resmi olan bir öğe kendi başına açılır, hiç birleştirilmez
(hangi motorun neyi kırptığını [sınırlar](../../limits.tr.md#video-oynatıcı) söyler).

`MediaPlaybackState.crossfade` öğeleri bunun yerine üst üste bindirir: `duration_ms` uzunluğunda (en çok
`MAX_CROSSFADE_MS`, 12 sn) bir `MediaCrossfade` ve bir `CrossfadeCurve` — `EQUAL_POWER` (varsayılan: müzik
oynatıcılarının yaptığı gibi ses yüksekliği eşit kalır) ya da `LINEAR`. Hiçbiri, yani varsayılan, boşluksuzdur.
KompozR'ın kendi motoru iki öğenin örneklerini eğri boyunca karıştırır; başka yerlerde oynatıcı sonraki öğeyi kendi
oturumunda, geçerli öğenin sonunun üstünde çalar, ses düzeyleri geçişle değişir. Öğe (`current_index`,
`on_item_changed`) sonrakinin duyulmaya başladığı anda değişir.

<!-- example: kr/platform/crossfade.kr -->
```kotlin
package guide.platform

import dev.kompozr.media.engine.*

// A music player's playlist: its songs joined gaplessly (each file's encoder delay and padding left out: an album
// recorded as one plays as one), or, as the listener asks in the settings, overlapped over their last seconds.
fun setCrossfade(player: MediaPlaybackState, seconds: Long) {
    player.crossfade = if (seconds > 0) MediaCrossfade(durationMs = seconds * 1000, curve = CrossfadeCurve.EQUAL_POWER) else null
}
```

<!-- example: rs/platform/crossfade.rs -->
```rust
use kompoz::media_engine::{CrossfadeCurve, MediaCrossfade, MediaPlaybackState};

// A music player's playlist: its songs joined gaplessly (each file's encoder delay and padding left out: an album
// recorded as one plays as one), or, as the listener asks in the settings, overlapped over their last seconds.
pub fn set_crossfade(player: MediaPlaybackState, seconds: i64) {
    let crossfade =
        (seconds > 0).then_some(MediaCrossfade { duration_ms: seconds * 1000, curve: CrossfadeCurve::EQUAL_POWER });
    player.set_crossfade(crossfade);
}
```

## Tek bir dosya olarak sunulan canlı bir akış

Canlı bir kodlayıcının sunucusu akışını çoğu zaman düz HTTP üzerinden tek bir aşamalı dosya olarak gönderir —
kodlandıkça yazılan parçalı bir MP4 (CMAF: örneğin H.264 ya da HEVC ve AAC) —; `Content-Length` olmadan (ya da
parçalar hâlinde), sonu bilinmeden ve bayt aralıkları sunulmadan. KompozR onu Media3 gibi oynatır: ilk istek hiçbir
aralık istemez, uzunluk söylemeyen ya da aralık sunmayan (`Accept-Ranges: none`) bir sunucu o tek bağlantı üzerinden
akış geldikçe okunur, parçaları geldikçe oynatılır; hiçbir şey bir aralık istemez ya da dosyanın sonunu aramaz,
ortamın başlığının örnek tablolarına da gerek yoktur. Böyle bir ortam süresiz hazır olur (`duration_ms` 0, Media3'ün
`C.TIME_UNSET`'i) ve içinde atlanamaz: `is_seekable` (Kotlin'de `isSeekable`) Media3'ün
`isCurrentMediaItemSeekable`'ı gibi false'tur, böylece bir uygulama atlama çubuğunu gizler; `seek_to`/`seek_to_millis`
onu olduğu yerde bırakır. Baytları beklenirken oynatıcı arabelleğe alır; sunucu bağlantıyı kapattığı yerde biter.
Bitişinden sonra yeniden oynatılınca ya da döngüye alınınca sunucusundan başından yeniden istenir. `stop()` onu
bırakır, Media3'ün `ExoPlayer.stop()`'unun ortamı ve yüklemesini bırakması gibi: bağlantısı hemen kapanır (sunucunun
üreticisi istemcinin gittiğini görür ve durabilir: örneğin okundukça kodlayan bir masaüstüne yayın yapan bir telefon),
ileriye doğru daha fazla okunmaz ve öğe geçerli kalır, 0 konumunda, oynamadan (`has_media` true kalır, izler boşalır);
`play()` sonra onu sunucusundan başından (canlı bir akışın canlı ucundan) yeniden ister, bu arada yükleniyor olur,
Media3'ün `stop()`'tan sonraki `prepare()`'i gibi. Hâlâ açılmakta olan bir ortam da `stop()` ile aynı biçimde bırakılır.
İçinde atlanabilen bir ortam `stop()`'ta oturumunu korur (başında duraklatılmış, ilk karesi gösterili, hemen yeniden
oynatılır). Böyle bir akışta
atlayan bir uygulama URL'sini sunucusunun aldığı başlangıçla yeniden açar (örneğin Konrul'un `?start_ms=…`'i).

Ortamı kendisi okuyan her motor onu böyle oynatır: Android'de KompozR'ın MediaCodec motoru (NDK'nin MediaExtractor'ı
akışı geldikçe okur, Java'nın bağlantısı hiçbir aralık istemez) ve her platformda KompozR'ın kendi yazılım motoru (MP4
ayrıştırıcısı parça parça okur, platformun HTTP istemcisi — libcurl, WinHTTP, NSURLSession — gövdeyi geldikçe verir).
ExoPlayer, GStreamer, Media Foundation ve AVFoundation böyle bir akışı kendi HTTP kaynaklarıyla okur. Geldikçe okunan
bir ortamın küçük resmi olmaz, KompozR'ın ayrıştırıcısı da böyle yalnızca bir MP4 okur (bkz. [KompozR'ın
yapmadıkları](../../limits.tr.md)).

## Bir ortamın ne olduğu

`probeMedia` (Rust'ta `probe_media`) bir ortamın ne olduğunu onu oynatmadan söyler: bir galerinin her video için
gösterdiği ya da bir uygulamanın açmadan önce bilmesi gereken şey. Bir oynatıcının açtıklarını alır (bir yol, bir `file:`
URI'si, başlıklarıyla bir http(s) adresi; Android'de `content://`, `fd:N` ve `asset:///` de) ve bir `MediaProbe` verir,
ortam okunamıyorsa null:

- `durationMs` ve kapsayıcının `mimeType`'ı;
- `video`: gösterildiği gibi `width` ve `height` (döndürülmüş, piksellerinin biçimi uygulanmış), `rotation`, `frameRate`,
  `mimeType` ve RFC 6381 `codecs`, `bitrate`, `bitDepth`, `dynamicRange` (`Sdr`, `Hlg`, `Hdr10`, `Hdr10Plus`, profili ve
  temel katmanının uyumluluk numarasıyla `DolbyVision`), `color` ve bir kameranın `logCurve`'ü;
- `audioTracks` (`mimeType`, `channels`, `sampleRate`, `language`, `label`, `isDefault`) ve `subtitleTracks`.

<!-- example: kr/platform/media_probe.kr -->
```kotlin
package guide.platform

import dev.kompozr.material3.*
import dev.kompozr.media.engine.*
import dev.kompozr.runtime.*

// What a gallery says of a video: its size as shown, its length, its HDR. Nothing is played or decoded for it.
suspend fun describeVideo(uri: String): String {
    val media = probeMedia(uri) ?: return "Not a media file"
    val video = media.video ?: return "Sound only"
    val seconds = (media.durationMs ?: 0L) / 1000
    val light = when (val range = video.dynamicRange) {
        is DynamicRange.DolbyVision -> "Dolby Vision ${range.profile}"
        DynamicRange.Hdr10Plus -> "HDR10+"
        DynamicRange.Hdr10 -> "HDR10"
        DynamicRange.Hlg -> "HLG"
        else -> "SDR"
    }
    return "${video.width} × ${video.height}, $seconds s, $light"
}

@Kompozable
fun VideoCaption(uri: String) {
    var caption by remember(uri) { mutableStateOf("…") }
    LaunchedEffect(uri) { caption = describeVideo(uri) }
    Text(caption)
}

// The same of a URL that wants a header.
suspend fun isHdrOnline(url: String, token: String): Boolean {
    val media = probeMedia(url, headers = mapOf("Authorization" to "Bearer $token"))
    val range: DynamicRange = media?.video?.dynamicRange ?: return false
    return range.isHdr()
}
```

<!-- example: rs/platform/media_probe.rs -->
```rust
use kompoz::media_engine::{DynamicRange, probe_media};
use kompoz::prelude::*;
use kompoz::runtime::kt::KtMap;

// What a gallery says of a video: its size as shown, its length, its HDR. Nothing is played or decoded for it.
pub async fn describe_video(uri: String) -> String {
    let Some(media) = probe_media(uri).await else { return "Not a media file".into() };
    let Some(video) = media.video else { return "Sound only".into() };
    let seconds = media.duration_ms.unwrap_or(0) / 1000;
    let light = match video.dynamic_range {
        DynamicRange::DolbyVision { profile, .. } => format!("Dolby Vision {profile}"),
        DynamicRange::Hdr10Plus => "HDR10+".into(),
        DynamicRange::Hdr10 => "HDR10".into(),
        DynamicRange::Hlg => "HLG".into(),
        DynamicRange::Sdr => "SDR".into(),
    };
    format!("{} × {}, {seconds} s, {light}", video.width, video.height)
}

#[kompozable]
pub fn VideoCaption(uri: String) {
    let mut caption = remember_keyed(uri.clone(), mutable_state_of("…".to_string()));
    LaunchedEffect(uri.clone(), { caption = describe_video(uri).await });
    Text(caption);
}

// The same of a URL that wants a header.
pub async fn is_hdr_online(url: String, token: String) -> bool {
    let headers: KtMap<String, String> =
        [("Authorization".to_string(), format!("Bearer {token}"))].into_iter().collect();
    let media = kompoz::named_args!(probe_media(url, headers = headers)).await;
    media.and_then(|m| m.video).is_some_and(|v| v.dynamic_range.is_hdr())
}
```

Arayüz iş parçacığı onu hiç beklemez. KompozR MP4/QuickTime, Matroska/WebM ve MPEG-TS dosyalarını her platformda aynı
biçimde kendisi okur, yalnızca başlıklarını (bir taşıma akışının başını ve sonunu; HTTP üzerinden birkaç aralık isteği); öteki ortamlar platforma sorulur ve o daha azını
söyleyebilir: [sınırlara](../../limits.tr.md#video-oynatıcı) bakın.

## Bir videonun kapağı

`loadVideoThumbnail` (Rust'ta `load_video_thumbnail`, Nucleus'unki) bir videonun bir karesini, herhangi bir oynatıcıdan
ayrı çözülmüş bir `ImageBitmap` olarak verir: bir galerinin kapağı, bir arama çubuğunun önizlemesi, bir bölümün resmi.
Bir oynatıcının açtıklarını alır (bir yol, bir `file:` URI'si, `headers`'ıyla bir http(s) adresi; Android'de
`content://`, `fd:N` ve `asset:///` de), milisaniye olarak zamanı ve `maxSize`'ı, uzun kenarın sınırını (öntanımlı 320):
kare sığacak kadar küçültülür, biçimi korunur, hiç büyütülmez. Ortam okunamıyorsa ya da videosu yoksa null'dır. Bir
çözücünün paniği de null verir: bir çözücüyü tökezleten bozuk bir video uygulamayı çökertmez (standart hata, URI'yi ve
paniğin iletisini vererek uyarır: panikleyen bir çözücü yine de bildirilecek bir hatadır).

`seekMode` hangi kare olduğunu söyler: `SeekMode.EXACT` (öntanımlı) duraklatılmış bir oynatıcının o zamanda gösterdiği
karedir, öncesindeki anahtar kareden çözülür; `SeekMode.CLOSEST_SYNC` zamana en yakın anahtar karedir, yalnızca o kare
çözülür — bir galerinin kapaklarının istediği, anahtar kareler saniyelerce aralıklıysa çok daha hızlı (Android'in
`MediaMetadataRetriever`'ı buna `OPTION_CLOSEST_SYNC` der). Kare bir oynatıcının gösterdiği gibidir: anamorfik bir
videonun pikselleri biçimlerine göre gerilmiş, bir telefonun dik çekimi dik döndürülmüş, HDR bir SDR resim için ton
eşlenmiş.

<!-- example: kr/platform/video_cover.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.graphics.*
import dev.kompozr.material3.*
import dev.kompozr.media.player.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A gallery's cover of a video: the key frame nearest its first second (that frame alone decoded: fast), fitted to
// 256 px with its shape kept, decoded on a background thread; a grey box until it comes, "No video" where none does.
@Kompozable
fun VideoCover(uri: String, modifier: Modifier = Modifier) {
    var cover by remember(uri) { mutableStateOf<ImageBitmap?>(null) }
    var missing by remember(uri) { mutableStateOf(false) }
    LaunchedEffect(uri) {
        cover = loadVideoThumbnail(uri, positionMs = 1_000, maxSize = 256, seekMode = SeekMode.CLOSEST_SYNC)
        missing = cover == null
    }
    val bitmap = cover
    if (bitmap != null) {
        Image(bitmap = bitmap, contentDescription = "Cover", modifier = modifier, contentScale = ContentScale.Crop)
    } else {
        Box(modifier.background(Color.LightGray)) {
            if (missing) Text("No video")
        }
    }
}

// A seek bar's preview: exactly the frame at the time (decoded from the key frame before it).
suspend fun seekPreview(uri: String, positionMs: Long): ImageBitmap? =
    loadVideoThumbnail(uri, positionMs, maxSize = 160)
```

<!-- example: rs/platform/video_cover.rs -->
```rust
use kompoz::graphics::ImageBitmap;
use kompoz::media_player::{SeekMode, load_video_thumbnail};
use kompoz::prelude::*;

// A gallery's cover of a video: the key frame nearest its first second (that frame alone decoded: fast), fitted to
// 256 px with its shape kept, decoded on a background thread; a grey box until it comes, "No video" where none does.
#[kompozable]
pub fn VideoCover(uri: String, #[default(Modifier)] modifier: Modifier) {
    let mut cover = remember_keyed(uri.clone(), mutable_state_of(None::<ImageBitmap>));
    let mut missing = remember_keyed(uri.clone(), mutable_state_of(false));
    LaunchedEffect(uri.clone(), {
        cover =
            kompoz::named_args!(load_video_thumbnail(uri, 1_000, max_size = 256, seek_mode = SeekMode::CLOSEST_SYNC))
                .await;
        missing = cover.is_none();
    });
    match cover.clone() {
        Some(bitmap) => {
            BitmapImage(bitmap, Some("Cover".into()), modifier = modifier, content_scale = ContentScale::Crop)
        }
        None => Box(
            modifier = modifier.background(Color::LightGray),
            content = || {
                if missing {
                    Text("No video");
                }
            },
        ),
    }
}

// A seek bar's preview: exactly the frame at the time (decoded from the key frame before it).
pub async fn seek_preview(uri: String, position_ms: i64) -> Option<ImageBitmap> {
    kompoz::named_args!(load_video_thumbnail(uri, position_ms, max_size = 160)).await
}
```

Kare arka planda bir iş parçacığında çözülürken askıya alınır (arayüz iş parçacığı hiç beklemez); aynı anda birçok
kapak her biri kendi başına çözülür. Ortamı oynatacak motor onu çözer, kod çözücüsünü oynatırken seçeceği gibi seçerek:
Linux'ta kendine ait bir GStreamer hattı (GStreamer'ın akış için kod çözücüsü olmadığında KompozR'ın AV1, VP9, VP8 ve
Theora kod çözücüleri), Windows'ta bir Media Foundation kaynak okuyucusu (IVF ve Ogg için KompozR'ın ayrıştırıcısı ve kod
çözücüleri), macOS'ta `AVAssetImageGenerator` (AVFoundation'ın açmadıkları için KompozR'ın kod çözücüleri), Android'de
MediaCodec üzerinden cihazın kod çözücüsü (ya da ExoPlayer'ın `MediaMetadataRetriever`'ı), başsız platformda KompozR'ın
kod çözücüleri, web'de kendine ait bir `<video>` (başka bir kökenin ortamı CORS ister). Bir videonun onu çözmeden ne
olduğu — boyutu, uzunluğu, HDR'ı — [`probeMedia`'nın](#bir-ortamın-ne-olduğu) işidir.

İkisi de, Android'in `MediaMetadataRetriever`'ı gibi, herhangi bir iş parçacığından çağrılabilir: bir eşyordamdan ya da
uygulamanın onları kendi yürütücüsüyle (`block_on`) bekleyen kendi bir iş parçacığından. Platformun motoru sürecindir,
platform başlarken kurulur; böyle bir iş parçacığı da arayüz iş parçacığının yapacağı gibi çözer ve inceler
(`probeMedia`'nın süre sınırları o zaman duvar saatinindir; açtığı bir oturum motorunun oturumlarının yaşadığı yerde
çalışır: ExoPlayer'ınki Java'nın ana iş parçacığında). Platform başlamadan önce böyle bir iş parçacığında henüz motor
yoktur: `loadVideoThumbnail` null'dır, `probeMedia` yalnızca KompozR'ın kendi okuduğunu söyler ve bu bir kez günlüğe
yazılır.

## Log görüntü ve LUT'lar

Bir videonun renkleri, etiketlerinin söylediğinin ötesinde, her platformda (web'in SDR videosunda da), işleyici
kareyi çizerken değiştirilebilir:
`state.playback().set_color_transform(…)`. Kamera log görüntüsü (S-Log3, V-Log, Canon Log 3, LogC3, Apple Log, F-Log)
izlenebilir kılınana dek soluk, log olarak görünür — `ColorTransform::ToDisplay { curve: None, view: LogView::Sdr }`
ortamın üst verisinin adlandırdığı eğriyi alır (`detected_log_curve()`; kamera söylemiyorsa `curve:
Some(LogCurve::SLog3)` ile siz söyleyin), `LogView::Hdr` bir HDR görünümü verir. Bir renk düzenleme LUT'u,
`Lut3d::parse_cube`'un okuduğu bir `.cube` dosyasıdır ve `ColorTransform::Lut { lut, stage: LutStage::Display }` (karenin
gösterdiğine) ya da `LutStage::Input` (çözülmüş değerlere, bir kamera LUT'u) ile uygulanır;
`ColorTransform::ToDisplayThenLut` ikisini tek tabloda yapar.

```rust
let lut = Arc::new(Lut3d::parse_cube(&std::fs::read_to_string(path)?)?);
state.playback().set_color_transform(ColorTransform::ToDisplayThenLut { curve: None, lut });
```

Her motor ortamın kabının söylediklerini aynı biçimde okur: kamera üst verisinin adlandırdığı log
eğrisi (MP4/MOV kutuları, Matroska etiketleri; AVFoundation'ın koyduğu Apple Log etiketi), her karenin HDR10+ üst
verisi (sahnenin tepesi ton eşlemeyi yönlendirir; platformun çözücüsü onu vermiyorsa dosyanın kendi örneklerinden
okunur — web'de değil, tarayıcılar hiçbir karenin üst verisini vermez) ve Dolby Vision, platformun Dolby Vision
çözücüsüyle, yoksa uyumlu temel katmanıyla oynatılır; Dolby Vision çözücüsü olmayan bir aygıtta profil 5 akışı bunu
söyleyen bir `VideoPlayerError::CodecError`'dır, asla yanlış renkli bir resim değil.
`kompoz_video::container::probe` bir uygulamaya bir dosyanın aynı okumasını verir (`ContainerColor { log,
dolby_vision, hdr10plus }`), bir kitaplığın videolarının oynamadan önce ne olduğunu söylemek için.

## Video düzenleme ve dışa aktarma

`kompoz::media_transformer`, Media3'ün Transformer'ıdır (`androidx.media3.transformer`), Media3'ün adlarıyla:
`EditedMediaItem`'lardan oluşan `EditedMediaItemSequence`'lerin bir `Composition`'ı, kendi iş parçacığında bir MP4
dosyasına aktarılır. `kompoz::media_effect` onun efektlerini taşır (`androidx.media3.effect`); bir oynatıcı aynı
efektleri oynatırken de çizer.

```rust
use kompoz::media_effect::*;
use kompoz::media_transformer::*;

let look = SingleColorLut::create_from_cube_file("/sdcard/Looks/teal.cube")?;
let clip = EditedMediaItem::Builder(
    MediaItem::Builder()
        .set_uri("/sdcard/DCIM/a.mp4")
        .set_clipping_configuration(
            ClippingConfiguration::Builder().set_start_position_ms(2_000).set_end_position_ms(9_000).build(),
        )
        .build(),
)
.set_speed(ConstantSpeedProvider(0.5))
.set_effects(Effects::new(vec![], vec![look.into(), Presentation::create_for_height(1080).into()]))
.build();
let music = EditedMediaItemSequence::Builder(vec![
    EditedMediaItem::Builder(MediaItem::from_uri("/sdcard/Music/b.m4a")).set_remove_video(true).build(),
])
.set_is_looping(true)
.build();
let composition = Composition::Builder(vec![EditedMediaItemSequence::new(vec![clip], false), music]).build();

let transformer = Transformer::Builder().add_listener(Rc::new(ListenerFns {
    on_completed: Some(Box::new(|_, result| println!("{} bayt", result.file_size_bytes))),
    on_error: Some(Box::new(|_, _, e| println!("{e}"))),
    ..ListenerFns::default()
})).build();
transformer.start(composition, "/sdcard/Movies/out.mp4");
// transformer.get_progress(&mut holder) == ProgressState::Available: holder.progress 0..100
// transformer.cancel(): durur, dosya silinir, hiçbir dinleyiciye söylenmez
```

- **Zaman çizelgesi.** Bir dizinin öğeleri birbirini izler; her biri kırpılmış (`ClippingConfiguration`) ve kendi
  hızındadır (`ConstantSpeedProvider` ya da hızı zamanla değiştiren bir `SpeedProvider`: 0,25× ile 4× arası, ses
  perdesi korunarak uzatılır). Videosu olan her dizi görüntünün bir katmanıdır (aşağıda); her dizinin sesi
  karıştırılır. Döngülü bir dizi (arka plan müziği), döngülü olmayan en uzun dizi bitene dek yinelenir;
  `set_audio_fade_out_at_end(duration_us, DefaultGainProvider::FADE_OUT_LINEAR)` onu kompozisyonun sonunda kısarak
  susturur. `set_remove_audio` / `set_remove_video` bir izi dışarıda bırakır.
- **Boşluklar ve bir zaman çizelgesinin başlangıçları.** `EditedMediaItemSequence::Builder(…).add_gap(duration_us)`
  (Media3'ün `addGap`'i) o süre boyunca katmanını boş (altında bir şey yoksa siyah), sesini sessiz bırakır.
  `EditedMediaItemSequence::from_timeline(vec![(start_us, item), …])` (KompozR'ın) her öğeyi çıktının zamanında (hızı
  uygulandıktan sonra) kendi başlangıcına koyar: önceki öğe bittikten sonra başlıyorsa arada bir boşluk kalır, yaklaşık
  bir çıktı karesi içindeyse ona bitişik sayılır; önceki bitmeden başlaması, öğe en az o kadar uzun bir geçişle
  girmiyorsa dışa aktarmanın hatasıdır (`ERROR_CODE_FAILED_RUNTIME_CHECK`).
- **Birkaç iz.** Video dizileri katmanlardır: 0. dizi en üstte, sonraki her biri öncekilerin altında (Media3'ün
  `DefaultVideoCompositor` sırası), siyahın üstünde. `Composition::Builder(…).set_video_compositor_settings(s)`
  (Media3'ün `VideoCompositorSettings`'i: `output_size(input_sizes)`, bir `StaticOverlaySettings` — çapalar, ölçek,
  döndürme, saydamlık — veren `overlay_settings(input_id, t)`) onları yerleştirir; varsayılan Media3'ünkidir (ilk
  girdinin boyutu, her girdi kendi boyutunda ortada). `TrackLayout::new(output_size, vec![TrackPlacement::new(rect)…])`
  (KompozR'ın) alışılmış düzenleyicininkidir: her iz görüntünün kesirleriyle (`0..1`) verilen bir dikdörtgende, karesi
  öğenin kendi efektlerinden (kırpma, döndürme) sonra sığdırılmış (`ContentScale::Fit`, `Crop`…), ona kırpılmış, bir
  saydamlıkla; `TrackPlacement::hidden()` birini gizler. `input_id` ve `TrackLayout`'un `tracks[i]`'si yalnız video
  dizilerini sayar (video öğesi olmayan bir dizi — müzik — girdi değildir); yerleşimi olmayan bir iz tam ekrandır,
  fazla bir yerleşim kullanılmaz. Gizli bir iz (ya da saydamlığı 0 olan) video kod çözücüsü açmaz: sesi yine çalar.
- **Geçişler.** `EditedMediaItem::Builder(…).set_transition_in(Transition::new(kind, duration_us)?)` (ve
  `set_transition_out`; KompozR'ın, Media3'te yok) `TransitionKind::Crossfade`, `FadeToBlack`, `SlideLeft` ya da
  `SlideRight` ile, 0,2 s ile 2 s arası. Bir dizinin iki öğesi arasında gelen öğe, öteki bitmeden o kadar önce başlar:
  çapraz geçiş birini ötekine eritir (ses, her öğenin kendi ses düzeyi üstünde eşit güçle çapraz geçer), siyaha geçiş
  ilkini ilk yarıda siyaha, ikincisini ikinci yarıda siyahtan getirir (ses önce kısılır, sonra açılır), kaydırma ikinci
  girerken ilkini dışarı iter, ikisi de ize kırpılır. Bir boşluktan sonra giren ya da birinden önce çıkan öğe altındaki
  katmanlara karşı geçer (çapraz geçiş onu üstlerinde belirginleştirir, siyaha geçiş yalnız o katmana dokunur, resim
  içinde resim kendi dikdörtgeninde kayar).
- **Kare hızı.** Boşluksuz ve geçişsiz tek bir video dizisi kaynağının karelerini ve zamanlarını korur.
  Yoksa dışa aktarma kendi saatiyle çizer: `Composition::Builder(…).set_frame_rate(fps)`, varsayılanı ilk videonun hızı
  (en çok 60); her katman her tıkta o ana dek gelmiş son karesini gösterir. Yalnız ekrandaki öğelerin kod çözücüsü
  açıktır.
- **Kompozisyon efektleri.** `Composition::Builder(…).set_effects(effects)` birleştirilmiş görüntünün üstüne bir kez
  çizilir (oradaki bir `Presentation` çıktının boyutunu verir, bir renk efekti ya da bindirme bütün katmanları kaplar);
  bir öğenin kendi efektleri, yerleştirilmeden önce kendi katmanına çizilir.
- **Video efektleri.** `ScaleAndRotateTransformation`, `Presentation` (bir boyut, bir en-boy oranı; sığdır, kırp ya
  da ger), `Crop`, `MatrixTransformation`, `RgbMatrix` (`RgbAdjustment`, `RgbFilter`, `Contrast`, `Brightness`),
  `HslAdjustment`, `SingleColorLut` (bir `.cube` dosyası, 33³ ya da her boyut) ve `TextOverlay` ile `BitmapOverlay`
  taşıyan `OverlayEffect`; sabit ya da zamanla değişen, `StaticOverlaySettings` ile yerleştirilen ve bir zaman
  aralığında gösterilen (`TextureOverlay::with_time_range`). Renk efektleri işleyicinin uyguladığı tek bir tabloya
  pişirilir; geometri ve bindirmeleri KompozR'ın GPU işleyicisi çizer. Kotlin söz diziminde her efekt sınıfı, bir
  `Effect` beklenen yerde bir `Effect`'tir; `TextOverlay` ile `BitmapOverlay` da Kotlin'deki gibi birer
  `TextureOverlay`'dir
  (`setVideoEffects(listOf(HslAdjustment.Builder().adjustSaturation(-100f).build(), Presentation.createForHeight(720)))`,
  Guava'nın `ImmutableList.of(…)`'u da); şemsiye crate'in ön yüklemesinde efekt ve dönüştürücü sınıfları vardır.
- **HDR.** `Composition::HDR_MODE_KEEP_HDR` (varsayılan) PQ ve HLG videoyu HDR tutar: çıktı, girdinin aktarım
  eğrisinde ve HDR10 üst verisiyle HEVC Main 10'dur; SDR için yapılmış bir `.cube` görünümü ışığa SDR'ın aralığında
  uygulanıp geri getirilir (SDR beyazının ötesindeki parlak yerler parlaklığını korur).
  `HDR_MODE_TONE_MAP_HDR_TO_SDR_USING_OPEN_GL` (ya da `…_USING_MEDIACODEC`) SDR'a ton eşler. Aygıt HEVC Main 10
  kodlayamıyorsa dışa aktarma ton eşler ve bunu `Listener::on_fallback_applied` ile söyler.
- **Ses.** `Effects`'in ses işlemcileri her öğenin sesinde çalışır (bir `ChannelMixingMatrix` ile
  `ChannelMixingAudioProcessor`, `SonicAudioProcessor`, bir `DefaultGainProvider` ile `GainProcessor` — Media3'ün;
  verilen zamanlarda açılıp kısılan sesler, `FADE_IN_LINEAR`, `FADE_OUT_EQUAL_POWER`… ya da uygulamanın kendi
  `FadeProvider`'ı — ya da uygulamanın kendi `AudioProcessor`'ı); kompozisyonunkiler karışımda. Çıktı, ilk öğenin
  örnekleme hızında, tek ya da çift kanallı AAC'dir.
- **Paylaşılan görünümler.** Bir `SingleColorLut` kopyalanmaz, paylaşılır: kopyaları (birçok öğede tek görünüm)
  GPU'da tek tablo ve tek dokudur. `SingleColorLut::from_values(size, values)` (KompozR'ın) `.cube` metni yazmadan
  renklerinden (her biri `r, g, b`, kırmızı en hızlı değişen) bir tane yapar.

```rust
use kompoz::graphics::Rect;
use kompoz::media_transformer::*;

// Çapraz geçen iki klibin üstünde sağ üst köşede bir yüz, onlarla sonraki arasında bir ara, kısılarak biten müzik.
let item = |uri: &str| EditedMediaItem::Builder(MediaItem::from_uri(uri)).build();
let crossfade = Transition::new(TransitionKind::Crossfade, 500_000)?;
let main = EditedMediaItemSequence::Builder(vec![item("a.mp4")])
    .add_item(EditedMediaItem::Builder(MediaItem::from_uri("b.mp4")).set_transition_in(crossfade).build())
    .add_gap(1_000_000)
    .add_item(item("c.mp4"))
    .build();
let face = EditedMediaItemSequence::new(vec![item("face.mp4")], false);
let music = EditedMediaItemSequence::Builder(vec![item("music.m4a")])
    .set_is_looping(true)
    .set_audio_fade_out_at_end(2_000_000, DefaultGainProvider::FADE_OUT_LINEAR)
    .build();
let layout = TrackLayout::new(
    (1920, 1080),
    vec![TrackPlacement::new(Rect::new(0.7, 0.05, 0.95, 0.3)), TrackPlacement::full_screen()],
);
let composition =
    Composition::Builder(vec![face, main, music]).set_video_compositor_settings(layout).build();
```
- **Çıktı.** H.264 (`VIDEO_H264`, varsayılan) ya da HEVC (`set_video_mime_type(VIDEO_H265)`) ile MP4; aygıtın
  kodlayıcılarıyla (varsa donanım kodlayıcıları; istenen biçimin kodlayıcısı yoksa başka biçim, `on_fallback_applied`
  ile söylenir). Dinleyicilere arayüz iş parçacığında söylenir; arayüz iş parçacığı yoksa (bir araç, bir sınama)
  `wait_for_completion()` bekler ve onlara çağıran iş parçacığında söyler.
- **Yapıldıkça parçalı MP4.** `set_muxer_factory(InAppFragmentedMp4Muxer::Factory(fragment_duration_ms))`
  (Media3'ün `Muxer.Factory`'si; varsayılan `InAppMp4Muxer::Factory()`, bir MP4 dosyası) parçalı MP4 yazar: başlatma
  kesimi (`ftyp`, `moov`), ardından her biri bir anahtar karede başlayan, yaklaşık o süredeki parçalar (`moof`,
  `mdat`) (video her parça süresinde bir anahtar kareyle kodlanır; süre verilmezse 2 sn). `start` onları yapıldıkça
  dosyaya yazar; `start_to_stream(composition, stream)` uygulamanın bir `impl Write + Send`'ine verir — bir soket, bir
  HTTP yanıtının gövdesi, bir kanalın göndericisi —, `start_to_file_and_stream` ikisine birden. Her parça (başlatma
  kesimi, ardından her parça) yapılır yapılmaz dışa aktarmanın iş parçacığında tek bir `write_all` ile bütün olarak
  yazılır ve boşaltılır (`flush`); böylece bir sunucu onu hemen gönderir, bir oynatıcı dışa aktarma bitmeden başlar.
  Akışın bir parçayı geri çevirmesi (istemci gitmiş) dışa aktarmayı `ERROR_CODE_MUXING_FAILED` ile bitirir;
  `cancel()` onu durdurur.
- **Bir videonun içlerinden başlamak.** Bir kırpmanın başlangıcına (`ClippingConfiguration::set_start_position_ms`)
  her platformda ondan önceki anahtar kareye atlanarak varılır: dışa aktarma yalnızca o anahtar kareden sonraki
  resimleri çözer, medyayı hiçbir zaman başından çözmez. Kendisine gönderilen bir akışta atlayan bir oynatıcı
  (parçalı MP4 parçalarının dizinini taşımaz), uygulamanın yeni konumdan başka bir dışa aktarma başlatmasıdır.

```rust
use kompoz::media_effect::*;
use kompoz::media_transformer::*;

// Masaüstündeki bir video 720p H.264 ve AAC'ye küçültülür, telefonun istediği yerden, yapıldıkça akıtılır.
fn stream_from(uri: &str, position_ms: i64, response_body: impl std::io::Write + Send + 'static) -> Transformer {
    let clip = ClippingConfiguration::Builder().set_start_position_ms(position_ms).build();
    let item = EditedMediaItem::Builder(MediaItem::Builder().set_uri(uri).set_clipping_configuration(clip).build())
        .set_effects(Effects::new(vec![], vec![Presentation::create_for_height(720).into()]))
        .build();
    let transformer = Transformer::Builder()
        .set_video_mime_type(VIDEO_H264)
        .set_audio_mime_type(AUDIO_AAC)
        .set_muxer_factory(InAppFragmentedMp4Muxer::Factory(1_000))
        .build();
    transformer.start_to_stream(Composition::of_item(item), response_body);
    transformer // (istemci gitti ya da atladı: transformer.cancel())
}
```
- **Önizleme.** `VideoPlayerState::set_video_effects(effects)` (ExoPlayer'ın `setVideoEffects`'i) oynayan bir videoyu
  aynı efektlerle çizer, HDR'ı HDR tutarak — `VideoPlayerSurface`'in doku kipinde (varsayılan) ve KompozR'ın içine
  çizdiği yerel katmanında (Windows; Android'de KompozR'ın çözücülerinin kareleri); platformun çözücüsünün karelerini
  kendisinin gösterdiği yerde değil.
- **Bir kompozisyonun önizlemesi.** `CompositionPlayer` (Media3'ünkü) bir `Composition`'ı dışa aktarmanın çizdiği
  gibi oynatır — her iz bir katman, geçişler, boşluklar, öğelerin ve kompozisyonun efektleri, her dizinin sesi
  kazançları ve geçişleriyle karıştırılmış — dışa aktarmanın kendi hattından (platformun çözücüleri, KompozR'ın GPU
  çizicisi). Bir `VideoPlayerState`'tir: `VideoPlayerSurface` onu gösterir; konumu, oynatma, duraklatma, atlamalar,
  döngü ve ses düzeyi durumunkilerdir. `remember_composition_player(|| CompositionPlayer::Builder())` kompozisyon
  onu tuttukça yaşayan birini yapar (birinin dışında `CompositionPlayer::Builder()…build()` ve `release()`).
  - `set_composition(c)` kompozisyonu açar, ilk karesinde duraklatılmış; her düzenlemede yeniden verildiğinde konumu
    ve ortamı ile kırpması aynı kalan öğelerin her çözücüsünü tutar: bir öğenin efektleri, hızı, ses düzeyi, yeri ya
    da geçişleri değişince hiçbiri yeniden açılmaz (bir renk kaydırıcısını sürüklemek duraklatılmış kareyi yeniden
    çizer, hiçbir şey çözülmez). Ses yalnız değiştiği yerde konumdan yeniden karıştırılır.
    `set_composition_from(c, ms)` bir konumdan başlar.
  - Duraklatılınca son kare gösterilmeye devam eder. Bir atlama, gösterilen karenin biraz ötesine düşüyorsa ileri
    doğru çözer, yoksa çözücüyü atlatır. Bir kaydırıcı sürüklenirken `set_scrubbing_mode_enabled(true)`
    (Media3'ünkü): oynatma bekletilir, her atlama zamanındaki ya da önceki anahtar kareyi gösterir; `false` tam kareyi
    gösterir ve oynuyorduysa yeniden oynatır.
  - `Builder().set_max_height(720)` (varsayılan; kompozisyon kendi boyutunda yerleştirilip daha küçük çizilir) ve
    `set_frame_rate(30.0)` (zayıf bir aygıtta 15): resimler her zaman SDR'dır (HDR video ton eşlenir — dışa aktarma
    onu HDR tutar). Zamanına geç çizilen bir resim düşürülür, `stats().dropped_frames`'te sayılır ve düştükçe
    aşağı yukarı her saniye `CompositionPlayerListener::on_dropped_video_frames(count, elapsed_ms)` (Media3'ün
    `AnalyticsListener`'ınınki) ile söylenir: uygulama hızı ya da katmanları azaltabilir.
  - Çözücüsü açılamayan bir ortam (gitmiş bir dosya, donanım çözücüleri tükenmiş bir aygıt) dışarıda bırakılır —
    öğeleri hiçbir şey göstermez ve sessizdir — ve `on_media_left_out(uri, message)` ile söylenir; önizleme sürer.
    Hiç önizlenemeyen bir kompozisyon (zaman çizelgesi yanlış) `on_player_error`'dır, öncekisi tutulur.

```rust
use kompoz::media_player::{VideoPlayerState, VideoPlayerSurface};
use kompoz::media_transformer::*;
use kompoz::prelude::*;
use std::rc::Rc;

// Bir düzenleyicinin önizlemesi: kompozisyon her düzenlemede yeniden verilir (bir parlaklık kaydırıcısını sürüklemek
// duraklatılmış kareyi yeniden çizer, hiçbir çözücü yeniden açılmaz), bir sarma çubuğu sürüklenirken anahtar karelere
// atlar.
#[kompozable]
fn Preview(composition: Composition) {
    let player = remember_composition_player(|| CompositionPlayer::Builder().set_max_height(720));
    let edited = player.clone();
    SideEffect(move || edited.set_composition(composition));
    VideoPlayerSurface(Rc::new(player.clone()), modifier = Modifier.fill_max_width());
    let (scrub, done) = (player.clone(), player.clone());
    Slider(
        player.slider_pos() / 1000.0,
        move |v: f32| {
            scrub.set_scrubbing_mode_enabled(true);
            scrub.seek_to_millis((v * scrub.get_duration() as f32) as i64);
        },
        on_value_change_finished = Some(Rc::new(move || done.set_scrubbing_mode_enabled(false))),
    );
}
```

Dışa aktarma Android'de (MediaCodec ve MediaMuxer), Linux'ta (GStreamer), Windows'ta (Media Foundation'ın kaynak
okuyucusu, kodlayıcıları ve hedef yazıcısı) ve macOS'ta (AVFoundation'ın AVAssetReader'ı ve AVAssetWriter'ı,
VideoToolbox'ın ve AudioToolbox'ın kodlayıcıları) çalışır; öteki platformlar dinleyicinin `on_error`'ına orada henüz
desteklenmediğini söyler (sınırlara bakın). Parçalı MP4'ü Android'de ve Linux'ta KompozR'ın kendi birleştiricisi
yazar (MediaMuxer ve GStreamer'ın `mp4mux`'u, bir uygulamanın yapıldıkça alabileceği parçalar yazmaz), Windows'ta
Media Foundation'ın parçalı MP4 hedefi, macOS 11 ve sonrasında AVAssetWriter'ın kesimleri; her birinin ne yazdığını
[parçalı MP4 başvurusu](../../reference/tr/fragmented-mp4.md) söyler.

## Pencerenin içinde mpv

`kompoz::mpv`, KompozR'ın kendi medya motoru yerine [mpv](https://mpv.io) ile oynatır: mpv'nin bütün biçimleri,
süzgeçleri, altyazı çizicisi ve seçenekleri, resmi uygulamanın penceresinin içinde. libmpv bağlanmaz: uygulama
çalışırken yüklenir (`libmpv.so.2`; Windows'ta `libmpv-2.dll`; macOS'ta `libmpv.2.dylib`, Homebrew'un yerleri de),
böylece bir uygulama kurulu olmadığı yerde de derlenir ve çalışır, orada bunu söyler. Linux'ta bir uygulamanın
AppImage'ı ve Flatpak'ı kendi libmpv'sini programın yanında taşır (`kompoz package linux`; manifestin
`mpv = { codecs_left_out = ["hevc", "vvc"] }` değeriyle seçilen kodekler olmadan derlenmiş), önce o yüklenir;
Windows'ta klasörü ve zip'i programın yanında `libmpv-2.dll`'yi taşır (`--mpv` ile `kompoz windows-dist` ve
`package windows`: araçlar bölümünün paketleme kısmına bakın), Windows önce onu yükler. `KOMPOZ_MPV_LIBRARY=<dosya>`
başka bir dosyayı yükler, `KOMPOZ_NO_MPV=1` hiçbirini.

`rememberMpvPlayerState(options)` kompozisyon onu tuttukça yaşayan bir mpv örneği yapar (seçenekleri o başlamadan,
KompozR'ın varsayılanlarının üzerine konur), `MpvPlayer(state)` videosunu gösterir. Durum, mpv'nin özelliklerini bir
kompozisyonun okuduğu durumlar olarak izler (`timePos`, `duration`, `progress`, `isPaused`, `isPlaying`, `eofReached`,
`isIdle`, `isBuffering`, `isSeekable`, `volume`, `isMuted`, `speed`, `videoWidth`, `videoHeight`, `mediaTitle`,
`path`), `property(name)` de herhangi bir başkasını, ilk okunuşundan başlayarak. Denetimleri mpv'nin komutlarıdır:
`load`, `append`, `play`, `pause`, `togglePause`, `stop`, `seekTo`, `seekBy`, `seekToPercent`, `next`, `previous`;
`volume`, `isMuted`, `speed`, `isPaused` atanabilir. Gerisi için mpv'nin kendi API'si: `command(listOf(…))` ve
`setProperty(name, value)` (değerler `MpvNode`'dur: metinler, bayraklar, sayılar, listeler ve eşlemler), bir komutun
sonucunu bekleyen `commandAsync`, `events` (mpv'nin olaylarının akışı: dosya yüklendi, dosyanın sonu ve nedeni,
atlamalar, günlük iletileri…) ve örneğin kendisi için `state.mpv`. mpv'nin reddettiği bir komut ya da oynatamadığı bir
dosya durumun `error`'ıdır.

<!-- example: kr/platform/mpv.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.mpv.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A video played by mpv in the window: libmpv loaded as the app runs, the picture drawn as the app's content, the
// position and the pause followed as states, a property and a command of mpv's own at hand. Where libmpv can't be
// loaded the player says why in its place.
@Kompozable
fun MpvScreen(url: String) {
    val mpv = rememberMpvPlayerState(mapOf("hwdec" to "auto-safe", "sub-auto" to "fuzzy"))
    LaunchedEffect(url) { mpv.load(url) }
    Column(modifier = Modifier.fillMaxSize()) {
        MpvPlayer(mpv, modifier = Modifier.fillMaxWidth().weight(1f), surfaceType = MpvSurfaceType.Texture)
        // The slider shows the position as mpv tells it; a drag seeks.
        val position = rememberSliderState()
        position.value = mpv.progress
        Slider(state = position, onValueChange = { mpv.seekToPercent(it * 100.0) }, enabled = mpv.isSeekable)
        Row {
            Button(onClick = { mpv.togglePause() }) { Text(if (mpv.isPaused) "Play" else "Pause") }
            Button(onClick = { mpv.command(listOf("cycle", "sub")) }) { Text("Subtitles") }
            Text("${mpv.timePos.toInt()} / ${mpv.duration.toInt()} s · ${mpv.property("video-codec").asStr() ?: ""}")
        }
    }
}
```

<!-- example: rs/platform/mpv.rs -->
```rust
use kompoz::prelude::*;

// A video played by mpv in the window: libmpv loaded as the app runs, the picture drawn as the app's content, the
// position and the pause followed as states, a property and a command of mpv's own at hand. Where libmpv can't be
// loaded the player says why in its place.
#[kompozable]
pub fn MpvScreen(url: String) {
    let options = [("hwdec", "auto-safe"), ("sub-auto", "fuzzy")].map(|(k, v)| (k.to_string(), v.to_string()));
    let mpv = remember_mpv_player_state(options.into_iter().collect());
    LaunchedEffect(url.clone(), {
        let (mpv, url) = (mpv.clone(), url.clone());
        async move { mpv.load(url) }
    });
    Column(
        modifier = Modifier.fill_max_size(),
        content = || {
            MpvPlayer(
                mpv.clone(),
                modifier = Modifier.fill_max_width().weight(1.0),
                surface_type = MpvSurfaceType::Texture,
            );
            // The slider shows the position as mpv tells it; a drag seeks.
            let position = remember_slider_state();
            position.set_value(mpv.progress());
            let m = mpv.clone();
            StateSlider(position, move |p: f32| m.seek_to_percent(f64::from(p) * 100.0), enabled = mpv.is_seekable());
            Row(content = || {
                let m = mpv.clone();
                Button(
                    on_click = move || m.toggle_pause(),
                    content = || {
                        Text(if mpv.is_paused() { "Play" } else { "Pause" });
                    },
                );
                let m = mpv.clone();
                Button(
                    on_click = move || {
                        m.command(vec!["cycle", "sub"]);
                    },
                    content = || Text("Subtitles"),
                );
                let codec = mpv.property("video-codec");
                Text(format!(
                    "{} / {} s · {}",
                    mpv.time_pos() as i32,
                    mpv.duration() as i32,
                    codec.as_str().unwrap_or_default()
                ));
            });
        },
    );
}
```

Resmin nasıl gösterildiğini `VideoPlayerSurface`'inki gibi `surfaceType` söyler:

- **`MpvSurfaceType.Texture`** (varsayılan): mpv'nin render API'si her kareyi gösterildiği boyutta, KompozR'ın içerik
  olarak çizdiği bir resme çizer — başka her şey gibi kırpılır, soldurulur, dönüştürülür, üzerine çizilir. Linux'ta
  OpenGL ile KompozR'ın Vulkan çizicisinin içe aldığı dmabuf'lara çizer (kopyasız; çizicinin GPU'sunda), olmazsa belleğe
  geri okunan bir dokuya; Windows ve macOS'ta mpv'nin yazılım çizicisi çizer (işlemcinin: küçük videolara yeter,
  büyüklerde yavaştır). Hangisi olduğunu `state.videoOutput` söyler.
- **`MpvSurfaceType.NativeLayer`**: resim pencerenin yerel bir katmanında, sistemin birleştirdiği; oluşturulabilir işlev onun
  üzerinde bir deliktir (uygulamanın üzerine çizdiği resmin üzerinde görünür; KompozR'ın kırpmaları, dönüşümleri ve
  saydamlığı ona ulaşmaz). X11'de katmanın içinde mpv'nin kendi penceresidir (mpv'nin `wid`'i: kendi video çıkışı,
  kendi zamanlaması ve donanım çözmesi); Wayland'de katmanın, mpv'nin render API'sinin EGL ile içine çizdiği bir alt
  yüzeyi. Başka yerlerde ya da katman yapılamadığında `Texture`'dır.

Bir durumun videosunu bir anda bir `MpvPlayer` gösterir (mpv'nin bir video çıkışı vardır); hiçbiri göstermezken mpv
resimsiz oynamayı sürdürür (`vo=null`). Donanımla çözme mpv'nindir (varsayılan `hwdec=auto-safe`); mpv'nin kendi klavye
ve fare bağları ile ekran denetimcisi kapalıdır: onu uygulamanın arayüzü sürer. Sesi sistemin ses karıştırıcısında
uygulamanın adıyla görünür (`audio-client-name`; yoksa mpv'nin "mpv"si; uygulamanın bir `audio-client-name`
seçeneği buna üstün gelir). mpv bir masaüstü oynatıcısıdır:
Android'de ve web'de `load` başarısız olur, `isMpvAvailable()` `false`'tur, `mpvUnavailableReason()` nedenini söyler
(orada KompozR'ın kendi motoru oynatır).

## İzlenen klasörler, kullanıcının klasörleri, gösterilen dosyalar, tam ekran

`FolderWatchEffect(path) { events -> … }` (`kompoz-folder-watch` kütüphanesi, `folder-watch` özelliği) kompozisyon
onu tuttukça bir klasörü izler: içinde oluşturulan, silinen, değiştirilen ve adı değiştirilen dosyalar ve klasörler
(`recursive = true`: alt klasörlerinde de), sistemin bildirdiği gibi — Linux'ta ve Android'de inotify, Windows'ta
`ReadDirectoryChangesW`, macOS'ta FSEvents. Bir yığın
olay sessiz bir andan sonra birlikte bildirilir (`debounceMs`, varsayılanı 100), bir dosyanın olayları birleşir
(yapıldı sonra yazıldı: yapıldı; yapıldı sonra silindi: hiçbir şey), bir ad değiştirmenin iki adı eşleşir
(`FolderEvent.Renamed(from, to)`). `FolderEvent.Overflowed` sistemin sayıyı kaçırdığını söyler: klasöre yeniden
bakın. İzlenemeyen bir klasör (yok, izin yok, bu platformda yok: web) `onError`'a gider. `FolderWatcher(folder,
options, onEvents)` kompozisyon dışında aynısıdır, `stop()` ile durur.

`userDirectory(UserDirectory.Pictures)` kullanıcının klasörlerinden birini söyler (`Home`, `Desktop`, `Documents`,
`Downloads`, `Music`, `Pictures`, `Videos`, `Templates`, `Public`), platformda olmayan için null: Linux'ta
`user-dirs.dirs`'ünkiler (kullanıcının dilinde: `~/Resimler`), Windows'ta Known Folders (kullanıcı taşıdıysa yeni
yerleri), macOS'unkiler ve Android'in paylaşılan ortak klasörleri.

`showInFolder(paths)` dosya yöneticisini dosyalar seçili olarak açar — Linux'ta D-Bus'tan
`org.freedesktop.FileManager1` (yoksa klasör açılır), Explorer, Finder —, `openUriForResult(uri)` de bir bağlantıyı ya
da dosyayı sistemin onun için olanıyla açar; ikisi de sistem yanıtlayana dek askıda kalır ve bir `Result` verir:
`ShellError.NotFound`, `NoHandler` (onu açan bir şey yok), `Unsupported` (Android ve web bir dosyayı klasöründe
gösteremez), `Failed`.

`LocalWindowFullscreen.current` pencereyi içeriğinden tam ekrana alır (`isFullscreen = true`, `toggle()`; geri
dönünce önceki yerleşimine), `FullscreenEffect()` de oluşturuldukça tam ekranda tutar (bir videonun sayfası). Webde
Fullscreen API'dir (tarayıcıların istediği gibi bir basıştan), Android'de sistem çubukları gizlenir (sürükleyici
kip: kaydırınca bir anlığına görünürler).

<!-- example: kr/platform/desktop_services.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.folder.watch.*
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// An inbox folder followed as files come and go (the system's own notifications, a burst told at once), its newest
// file shown selected in the file manager, the user's Downloads folder named, and the window taken full screen.
@Kompozable
fun Inbox(folder: String) {
    val scope = rememberCoroutineScope()
    var seen by remember { mutableStateOf(listOf<String>()) }
    var newest by remember { mutableStateOf<String?>(null) }
    var status by remember { mutableStateOf("") }
    val fullscreen: WindowFullscreen = LocalWindowFullscreen.current
    FolderWatchEffect(folder, recursive = true, onError = { e -> status = "Can't watch: $e" }) { events ->
        seen = seen + events.map { event ->
            when (event) {
                is FolderEvent.Created -> {
                    newest = event.path
                    "Added ${event.path}"
                }
                is FolderEvent.Removed -> "Removed ${event.path}"
                is FolderEvent.Modified -> "Changed ${event.path}"
                is FolderEvent.Renamed -> "Renamed ${event.from} to ${event.to}"
                else -> "Too much at once: look again"
            }
        }
    }
    Column {
        Text("Downloads: ${userDirectory(UserDirectory.Downloads) ?: "none"}")
        for (line in seen) Text(line)
        Button(onClick = {
            val file = newest
            if (file != null) {
                scope.launch {
                    val shown = showInFolder(listOf(file))
                    status = if (shown.isSuccess) "Shown" else "Not shown: ${shown.exceptionOrNull()}"
                }
            }
        }) { Text("Show the newest") }
        Button(onClick = { fullscreen.isFullscreen = !fullscreen.isFullscreen }, enabled = fullscreen.isSupported()) {
            Text(if (fullscreen.isFullscreen) "Leave full screen" else "Full screen")
        }
        Text(status)
    }
}
```

<!-- example: rs/platform/desktop_services.rs -->
```rust
use kompoz::prelude::*;
use std::path::PathBuf;

// An inbox folder followed as files come and go (the system's own notifications, a burst told at once), its newest
// file shown selected in the file manager, the user's Downloads folder named, and the window taken full screen.
#[kompozable]
pub fn Inbox(folder: String) {
    let scope = remember_coroutine_scope();
    let mut seen = remember(mutable_state_of(Vec::<String>::new()));
    let mut newest = remember(mutable_state_of(None::<PathBuf>));
    let mut status = remember(mutable_state_of(String::new()));
    let fullscreen = LocalWindowFullscreen.current();
    FolderWatchEffect(
        folder,
        recursive = true,
        on_error = |e: FolderWatchError| status = format!("Can't watch: {e}"),
        on_events = |events: Vec<FolderEvent>| {
            let mut lines = seen.clone();
            for event in events {
                let line = match &event {
                    FolderEvent::Created(path) => {
                        newest = Some(path.clone());
                        format!("Added {}", path.display())
                    }
                    FolderEvent::Removed(path) => format!("Removed {}", path.display()),
                    FolderEvent::Modified(path) => format!("Changed {}", path.display()),
                    FolderEvent::Renamed { from, to } => format!("Renamed {} to {}", from.display(), to.display()),
                    FolderEvent::Overflowed => "Too much at once: look again".to_string(),
                };
                lines.push(line);
            }
            seen = lines;
        },
    );
    Column(
        content = {
            let downloads = user_directory(UserDirectory::Downloads);
            Text(format!("Downloads: {}", downloads.unwrap_or("none".into())));
            for line in seen.iter() {
                Text(line.clone());
            }
            Button(
                on_click = {
                    let newest = newest.clone();
                    scope.launch({
                        if let Some(file) = newest {
                            status = match show_in_folder(vec![file]).await {
                                Ok(()) => "Shown".to_string(),
                                Err(e) => format!("Not shown: {e}"),
                            };
                        }
                    });
                },
                content = { Text("Show the newest") },
            );
            Button(
                on_click = { fullscreen.toggle() },
                enabled = fullscreen.is_supported(),
                content = { Text(if fullscreen.is_fullscreen() { "Leave full screen" } else { "Full screen" }) },
            );
            Text(status);
        },
    );
}
```

Rust'taki adları: `FolderWatchEffect`, `FolderWatcher::start`, `FolderEvent` (türleri `PathBuf` taşır; `path()`,
`from()` ve `to()` Kotlin'in metinleridir), `user_directory` (`user_directory_path`: bir `PathBuf`), `show_in_folder`,
`open_uri_for_result`, `LocalWindowFullscreen`, `FullscreenEffect`. Kendi platformunuz arka uçlarını
`set_folder_watch_backend`, `set_user_dirs_backend` ve `set_shell_backend` ile verir.

## Arşivler

`archive` kütüphanesi (`archive-zip`, `archive-tar`, `archive-gz`, `archive-xz`, `archive-zst` özellikleri ve
yapmak için `archive-write`: her biçim yalnızca uygulama adını verdiyse) bir arşivi açar ve bir klasör gibi listeler,
bir dosyasını okur, bir girdisini, bir seçimini ya da tamamını açar, dosyalardan ve klasörlerden zip'ler ve
(düz ya da sıkıştırılmış) tar'lar yapar. `Archive.open(path)` bir zip'i, bir tar'ı, bir `.tar.gz` / `.tar.xz` / `.tar.zst`'yi ya
da tek sıkıştırılmış bir dosyayı ilk baytlarından tanır; `list(folder)` bir klasörün tuttuklarını (yollarının
gerektirdiği klasörleri de), `readFile(path)` bir dosyanın baytlarını verir. `extract(selection, into, options,
observer)` seçilen her girdiyi, bir dosya yöneticisinin sürükleyip çıkardığı gibi kendi adıyla koyar; alınmış bir
adla (varsayılan ikisini de tutmak: "share (2)") ve başarısız olan bir girdiyle (yeniden dene, atla ya da dur) ne
yapılacağını gözlemciye sorar, ona ilerlemeyi söyler ve iptal edip etmeyeceğini sorar. Her dosya gizli bir parça
adıyla yazılır ve bütün olunca adına çevrilir. `create(sources, target, format, options, observer)` bir arşivi aynı
yolla yapar. Gözlemci işlemin iş parçacığında çağrılır: bir uygulama onu bir işçi iş parçacığında çalıştırır.

<!-- example: kr/platform/archive.kr -->
```kotlin
package guide.platform

import dev.kompozr.archive.*
import dev.kompozr.archive.ops.Observer
import dev.kompozr.archive.ops.Progress

// A folder of an archive as a file manager lists it: each entry's name and size, a folder's with a slash.
fun archiveListing(path: String, folder: String): String {
    val archive = Archive.open(path).getOrThrow()
    return archive.list(folder).map { entry ->
        val name = entry.path.substringAfterLast('/')
        if (archive.list(entry.path).isNotEmpty()) "$name/" else "$name ${entry.size}"
    }.joinToString(", ")
}

// One file of it read.
fun archiveText(path: String, file: String): String =
    Archive.open(path).getOrThrow().readFile(file).getOrThrow().decodeToString()

// What a progress bar shows: the bytes written of all.
class ArchiveProgress : Observer {
    var done = 0UL
    var total = 0UL
    override fun progress(progress: Progress) {
        done = progress.bytesDone
        total = progress.bytesTotal
    }
}

// A folder of it unpacked under its own name, a name taken kept beside ("share (2)").
fun unpackArchiveFolder(path: String, folder: String, into: String): String {
    val archive = Archive.open(path).getOrThrow()
    val bar = ArchiveProgress()
    val report = archive.extract(listOf(folder), into, ExtractOptions(), bar).getOrThrow()
    return "${report.placed.size} placed, ${bar.done} of ${bar.total} bytes"
}

// A folder packed into a .tar.zst where this build writes one.
fun packFolder(folder: String, target: String): String {
    if (!Format.TarZst.canCreate()) return "no .tar.zst here"
    val report = create(listOf(folder), target, Format.TarZst, CreateOptions().withLevel(9u), object : Observer {})
    return "${report.getOrThrow().placed.size} made"
}
```

<!-- example: rs/platform/archive.rs -->
```rust
use kompoz::archive::ops::{Observer, Progress, Silent};
use kompoz::archive::{Archive, CreateOptions, ExtractOptions, Format, create};
use std::cell::Cell;

// A folder of an archive as a file manager lists it: each entry's name and size, a folder's with a slash.
pub fn archive_listing(path: &str, folder: &str) -> String {
    let archive = Archive::open(path).unwrap();
    let names: Vec<String> = archive
        .list(folder)
        .iter()
        .map(|entry| {
            let name = entry.path.rsplit('/').next().unwrap_or_default();
            if archive.list(&entry.path).is_empty() { format!("{name} {}", entry.size) } else { format!("{name}/") }
        })
        .collect();
    names.join(", ")
}

// One file of it read.
pub fn archive_text(path: &str, file: &str) -> String {
    String::from_utf8(Archive::open(path).unwrap().read_file(file).unwrap()).unwrap()
}

// What a progress bar shows: the bytes written of all.
#[derive(Default)]
pub struct ArchiveProgress {
    pub done: Cell<u64>,
    pub total: Cell<u64>,
}

impl Observer for ArchiveProgress {
    fn progress(&self, progress: &Progress) {
        self.done.set(progress.bytes_done);
        self.total.set(progress.bytes_total);
    }
}

// A folder of it unpacked under its own name, a name taken kept beside ("share (2)").
pub fn unpack_archive_folder(path: &str, folder: &str, into: &str) -> String {
    let archive = Archive::open(path).unwrap();
    let bar = ArchiveProgress::default();
    let report = archive.extract(&[folder], into, &ExtractOptions::default(), &bar).unwrap();
    format!("{} placed, {} of {} bytes", report.placed.len(), bar.done.get(), bar.total.get())
}

// A folder packed into a .tar.zst where this build writes one.
pub fn pack_folder(folder: &str, target: &str) -> String {
    if !Format::TarZst.can_create() {
        return "no .tar.zst here".to_string();
    }
    let report = create(&[folder], target, Format::TarZst, &CreateOptions::default().with_level(9), &Silent);
    format!("{} made", report.unwrap().placed.len())
}
```

`Format.TarZst.isAvailable()` ve `canCreate()` bu derlemenin neyi okuyup neyi yazdığını söyler. Klasörden çıkan
yollar, dışını gösteren bağlar ve `Limits`'inden fazlasına açılan arşivler geri çevrilir. Biçimler, Zstandard
kodlayıcısının oranı ve güvenlik kuralları: [arşivler başvurusu](../../reference/tr/archives.md).

## Başka bir uygulamayı açmak

`openApp(packageName)` yüklü başka bir uygulamayı başlatıcının açtığı gibi açar — Android'in
`context.packageManager.getLaunchIntentForPackage(packageName)` ile aldığı niyet `FLAG_ACTIVITY_NEW_TASK` ile ve ek
veri olmadan başlatılır —, böylece çalışan bir uygulama bırakıldığı hâliyle öne gelir (başka bir uygulamaya az önce
ileti gönderen bir uygulama onu öne getirir). Bir tıklamadan ya da bir etkiden çağrılır, hemen yanıt verir:
`OpenAppResult.Opened`; uygulama yüklü değilse, başlatıcı etkinliği yoksa ya da sizinkine görünmüyorsa `NotFound`;
sistemin sözleriyle `Failed` (bir `SecurityException` ya da paket adı olmayan bir ad; `com.example.gallery` bir paket adıdır);
uygulamaları paket adıyla bilmeyen masaüstlerinde ve web'de `Unsupported`. Android 11'den bu yana bir uygulama
yalnızca bildirdiği uygulamaları görür: açtığı her birini `Cargo.toml` dosyasında adlandırın, kompoz aracı onu
manifestin `<queries>` öğesine koyar (manifest standardının `android.queries.packages` anahtarı; asla
`QUERY_ALL_PACKAGES` değil):

```toml
[package.metadata.kompoz.android.queries]
packages = ["com.example.gallery"]
```

<!-- example: kr/platform/open_app.kr -->
```kotlin
package guide.platform

import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A message sent to the gallery app, then the gallery brought to the front, as the launcher opens it (its package
// named in the app's [package.metadata.kompoz.android.queries], so Android 11+ lets the app see it).
@Kompozable
fun ShowInGallery(send: () -> Unit) {
    var status by remember { mutableStateOf("") }
    Button(onClick = {
        send()
        status = when (val opened = openApp("com.example.gallery")) {
            OpenAppResult.Opened -> ""
            OpenAppResult.NotFound -> "Install the gallery to see it there"
            OpenAppResult.Unsupported -> "Open the gallery yourself"
            else -> "The gallery didn't open: $opened"
        }
    }) { Text("Show in the gallery") }
    if (status.isNotEmpty()) Text(status)
}
```

<!-- example: rs/platform/open_app.rs -->
```rust
use kompoz::prelude::*;

// A message sent to the gallery app, then the gallery brought to the front, as the launcher opens it (its package
// named in the app's [package.metadata.kompoz.android.queries], so Android 11+ lets the app see it).
#[kompozable]
pub fn ShowInGallery(send: impl Fn() + Clone + 'static) {
    let mut status = remember(mutable_state_of(String::new()));
    Button(
        on_click = {
            send();
            status = match open_app("com.example.gallery") {
                OpenAppResult::Opened => String::new(),
                OpenAppResult::NotFound => "Install the gallery to see it there".to_string(),
                OpenAppResult::Unsupported => "Open the gallery yourself".to_string(),
                OpenAppResult::Failed(why) => format!("The gallery didn't open: {why}"),
            };
        },
        content = { Text("Show in the gallery") },
    );
    if !status.is_empty() {
        Text(status);
    }
}
```

Rust'taki adları: `open_app` (herhangi bir `AsRef<str>`), `OpenAppResult` (`Failed(String)`). Kendi platformunuz onu
`ShellBackend::open_app` ile yanıtlar (yapamadığı yerde `Unsupported`).

## Başka bir uygulamanın ekranını başlatmak

`kompoz-intent` kütüphanesi (`intent` özelliği; `broadcast` onu da getirir, çünkü onun `Intent`'i budur) başka bir
uygulamanın ekranını Android kodunun başlattığı gibi başlatır: bir `Intent` — eylemi (`Intent.ACTION_VIEW`,
`ACTION_SEND`, `ACTION_DIAL`, bir uygulamanın kendi eylemi), verisinin URI'si ve MIME türü (`Intent(action, uri)`,
`setData…`, `setType`, `setDataAndType`), hangi paket ya da etkinlik için olduğu (`setPackage`,
`setClassName(package, class)`, `setComponent(ComponentName(…))`), kategorileri, bayrakları (`addFlags`) ve ek
verileri (bir metnin, bir `Int`'in, bir `Long`'un, bir `Boolean`'ın, bir `Double`'ın, bir metin dizisinin ya da bir
bundle'ın `putExtra(name, value)`'su; `putStringArrayListExtra`) — `context.startActivity(intent)` ile
(`LocalContext.current`'ınki) ya da `startActivity(intent)` ile başlatılır. Hemen bir `StartActivityResult` ile yanıt
verir: `Started`; hiçbir uygulama onu almıyorsa `NoActivity` (Android'in `ActivityNotFoundException`'ı); sistemin
sözleriyle `Failed` (bir `SecurityException`: dışa açık olmayan bir etkinlik); uygulamaları niyetle bilmeyen
masaüstlerinde ve web'de `Unsupported` (`isStartActivityAvailable()` bunu önceden söyler, uygulama da birini
başlatacak olanı gizler). Etkinlik kendi görevinde başlar (`FLAG_ACTIVITY_NEW_TASK`, `openApp` ile `openUri`'nin
başlattıkları gibi); bir `file:` URI'si, başlatılan uygulamanın okuyabileceği, KompozR'ın dosya sağlayıcısının bir
`content:` URI'si olarak verilir. Örtük bir niyeti birkaç uygulama alıyor ve hiçbiri varsayılan değilse sistem
kullanıcıya hangisi olacağını sorar.

`resolveActivity(intent)` onu başlatmanın ne yapacağını, başlatmadan söyler: etkinliğin `ComponentName`'iyle
`IntentResolution.Package` (onu alan tek uygulama, kullanıcının seçtiği varsayılan ya da açıkça verilen bileşen),
`Chooser` (birkaçı alıyor, hiçbiri varsayılan değil: sistem soracak) ya da `None` (hiçbir şey başlamayacak).
`queryIntentActivities(intent)` onu alan her etkinliği — `component`, `label` ve `isDefault` — varsayılan önde
listeler. Android 11'den bu yana bu ikisi yalnızca uygulamanın bildirdiği uygulamaları görür: örtük bir niyeti
başlatmak hiçbir şey gerektirmez, ama hangi uygulamaların bir niyeti aldığını soran bir uygulama o niyeti
`Cargo.toml` dosyasında adlandırır, kompoz aracı da onu Gradle ile de Gradle'sız da manifestin `<queries>` öğesine
yazar (manifest standardının `packages` ve `providers` yanındaki `android.queries.intents` anahtarı):

```toml
[package.metadata.kompoz.android.queries]
intents = [
    { action = "android.intent.action.VIEW", scheme = "geo" },
    { action = "android.intent.action.SEND", mime_type = "text/plain" },
]
```

<!-- example: kr/platform/start_activity.kr -->
```kotlin
package guide.platform

import dev.kompozr.foundation.*
import dev.kompozr.intent.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A place shown in the user's maps app (whichever views a geo: URI; the button only where one does), and a note
// sent to an app the user picks; the apps that view the place listed.
@Kompozable
fun PlaceActions(place: String, note: String) {
    val context = LocalContext.current
    val view = remember(place) { Intent(Intent.ACTION_VIEW, "geo:0,0?q=$place") }
    val apps = remember(view) { queryIntentActivities(view) }
    var status by remember { mutableStateOf("") }
    Column {
        if (!isStartActivityAvailable()) {
            Text("Open a map yourself")
        } else if (resolveActivity(view) != IntentResolution.None) {
            Button(onClick = {
                status = when (val started = context.startActivity(view)) {
                    StartActivityResult.Started -> ""
                    StartActivityResult.NoActivity -> "No maps app"
                    else -> "The map didn't open: $started"
                }
            }) { Text("Show on the map") }
            Button(onClick = {
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, note)
                context.startActivity(send)
            }) { Text("Send the note") }
        }
        for (app in apps) Text(if (app.isDefault) "${app.label} (default)" else app.label)
        if (status.isNotEmpty()) Text(status)
    }
}
```

<!-- example: rs/platform/start_activity.rs -->
```rust
use kompoz::prelude::*;

// A place shown in the user's maps app (whichever views a geo: URI; the button only where one does), and a note
// sent to an app the user picks; the apps that view the place listed.
#[kompozable]
pub fn PlaceActions(place: String, note: String) {
    let context = LocalContext.current();
    let view = remember_keyed(
        place.clone(),
        Intent::with_action_and_data(Some(Intent::ACTION_VIEW), Some(&format!("geo:0,0?q={place}"))),
    );
    let apps = remember_keyed(view.clone(), query_intent_activities(&view));
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            if !is_start_activity_available() {
                Text("Open a map yourself");
            } else if resolve_activity(&view) != IntentResolution::None {
                let (map_context, map_view) = (context.clone(), view.clone());
                Button(
                    on_click = {
                        status = match map_context.start_activity(&map_view) {
                            StartActivityResult::Started => String::new(),
                            StartActivityResult::NoActivity => "No maps app".to_string(),
                            other => format!("The map didn't open: {other}"),
                        };
                    },
                    content = { Text("Show on the map") },
                );
                let (send_context, note) = (context.clone(), note.clone());
                Button(
                    on_click = {
                        let send = Intent::with_action(Some(Intent::ACTION_SEND))
                            .set_type(Some("text/plain".to_string()))
                            .put_extra(Intent::EXTRA_TEXT, note.clone());
                        send_context.start_activity(&send);
                    },
                    content = { Text("Send the note") },
                );
            }
            for app in apps.iter() {
                Text(if app.is_default { format!("{} (default)", app.label) } else { app.label.clone() });
            }
            if !status.is_empty() {
                Text(status);
            }
        },
    );
}
```

Rust'taki adları: `Intent::with_action(Some(action))` ve `with_action_and_data(Some(action), Some(uri))` (Kotlin'in
iki kurucusu), `set_type(Some(…))`, `get_type()`, `put_extra(name, value)` (herhangi bir `IntentExtra`: `&str`,
`String`, `i32`, `i64`, `bool`, `f64`, `Vec<String>`, `Bundle`), `ContextActivities::start_activity`. Aynı `Intent` ve
`IntentFilter` (veri türleriyle de: `addDataType("image/*")`) kompoz-broadcast'inkilerdir. Kendi platformunuz
`PlatformActivities` ile yanıtlar (`set_activities_backend`); bir test uygulamaları `FakeActivities` ile kurar (her
biri bir `FakeActivity`: bileşeni, etiketi ve `IntentFilter`'ları, dışa açık mı, varsayılan mı, uygulamaya görünür
mü) ve neyin başlatıldığını okur (`started()`).

## Birlikte aç

`kompoz-open-with` kütüphanesi (`open-with` özelliği), bir dosyanın sistemdeki "Birlikte aç" menüsüdür.
`appsFor(path)` sistem yanıtlayana dek bekler ve dosyayı açan uygulamaları verir — her biri bir `AppInfo`: `id`'si
(aşağıdaki çağrıların aldığı), `name`'i (kullanıcının dilinde), `icon`'u (`AppIcon.Named` bir simge temasındaki adı,
`AppIcon.File` bir resim dosyası, `AppIcon.Pixels` RGBA pikseller) ve `isDefault`'u —, varsayılan en başta; tür
dosyanınkidir (`mimeTypeOf(path)`: Linux'ta masaüstünün paylaşılan MIME veritabanı, içeriği de karar verir).
`appsForMimeType(mime)` aynısını dosyasız, bir tür için yapar. `openWith(appId, paths)` dosyaları bunlardan biriyle
açar (uygulama birden çoğunu alıyorsa hepsini birden), `chooseAppFor(path)` sistemin kendi "başka bir uygulama seç"
penceresini gösterir ve dosyayı kullanıcının seçtiği uygulamayla açar (hiçbiri seçilmezse `OpenWithError.Cancelled`),
`setDefaultApp(appId, mime)` bir türün dosyalarını o uygulamanın açmasını sağlar. Her biri bir `Result` verir:
`OpenWithError.NotFound` (dosya yok), `NoSuchApp`, `Unsupported`, sistemin sözleriyle `Failed`.

Her sistem dördünü de yapmaz: `isOpenWithAvailable(OpenWithFeature.ChooseApp)` (`AppsFor`, `OpenWith`, `ChooseApp`,
`SetDefault`) bu sistemin yapıp yapmadığını söyler; böylece bir menü yalnızca çalışanı gösterir. Linux'ta uygulamalar
masaüstünün `.desktop` dosyaları ve `mimeapps.list` ilişkilendirmeleridir (her XDG konumu, masaüstünün kendi listeleri
önce, GIO'nun okuduğu gibi); `Exec` satırlarından (D-Bus ile etkinleştirilebilenler D-Bus üzerinden) başlatılırlar;
korumalı alandaki bir uygulama (Flatpak, Snap) hiç uygulama görmez, yalnızca portalın seçicisi vardır. Windows kabuğun
işleyicilerini listeler ve kendi "Birlikte aç" penceresini gösterir, macOS NSWorkspace'e sorar (seçicisi Uygulamalar
klasöründe açılan bir panel), Android dosyayı gösteren etkinlikleri listeler ve kendi seçicisini gösterir (dosya,
uygulamanın okuyabileceği bir `content://` URI'si olarak verilir); Windows ve Android bir uygulamanın kendini ya da
başkasını varsayılan yapmasına izin vermez (`SetDefault` yoktur). Web'de bunların hiçbiri yoktur.

<!-- example: kr/platform/open_with.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.open.with.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A file's "Open with" list: the apps the system has for it (the default first), the file opened with the one
// pressed, the system's own chooser where it has one, and the app pressed last made the default for its type.
@Kompozable
fun OpenWithList(file: String) {
    val scope = rememberCoroutineScope()
    var apps by remember { mutableStateOf(listOf<AppInfo>()) }
    var chosen by remember { mutableStateOf<AppInfo?>(null) }
    var status by remember { mutableStateOf("") }
    LaunchedEffect(file) {
        val found = appsFor(file)
        apps = found.getOrNull() ?: listOf()
        if (found.isFailure) status = "No apps: ${found.exceptionOrNull()}"
    }
    Column {
        for (app in apps) {
            Button(onClick = {
                chosen = app
                scope.launch {
                    val opened = openWith(app.id, listOf(file))
                    status = if (opened.isSuccess) "Opened with ${app.name}" else "Not opened: ${opened.exceptionOrNull()}"
                }
            }) { Text(if (app.isDefault) "${app.name} (default)" else app.name) }
        }
        if (isOpenWithAvailable(OpenWithFeature.ChooseApp)) {
            Button(onClick = {
                scope.launch { if (chooseAppFor(file).isFailure) status = "No other app chosen" }
            }) { Text("Another app…") }
        }
        val app = chosen
        if (app != null && !app.isDefault && isOpenWithAvailable(OpenWithFeature.SetDefault)) {
            Button(onClick = {
                scope.launch {
                    val made = setDefaultApp(app.id, mimeTypeOf(file))
                    if (made.isSuccess) apps = appsFor(file).getOrNull() ?: apps
                    status = if (made.isSuccess) "${app.name} opens these now" else "Not made default"
                }
            }) { Text("Always use ${app.name}") }
        }
        Text(status)
    }
}
```

<!-- example: rs/platform/open_with.rs -->
```rust
use kompoz::prelude::*;

// A file's "Open with" list: the apps the system has for it (the default first), the file opened with the one
// pressed, the system's own chooser where it has one, and the app pressed last made the default for its type.
#[kompozable]
pub fn OpenWithList(file: String) {
    let scope = remember_coroutine_scope();
    let mut apps = remember(mutable_state_of(Vec::<AppInfo>::new()));
    let mut chosen = remember(mutable_state_of(None::<AppInfo>));
    let mut status = remember(mutable_state_of(String::new()));
    LaunchedEffect(file.clone(), {
        match apps_for(&file).await {
            Ok(found) => apps = found,
            Err(e) => {
                apps = Vec::new();
                status = format!("No apps: {e}");
            }
        }
    });
    Column(
        content = {
            for app in apps.clone() {
                Button(
                    on_click = {
                        chosen = Some(app.clone());
                        let (app, file) = (app.clone(), file.clone());
                        scope.launch({
                            status = match open_with(&app.id, [&file]).await {
                                Ok(()) => format!("Opened with {}", app.name),
                                Err(e) => format!("Not opened: {e}"),
                            };
                        });
                    },
                    content = {
                        Text(if app.is_default { format!("{} (default)", app.name) } else { app.name.clone() });
                    },
                );
            }
            if is_open_with_available(OpenWithFeature::ChooseApp) {
                Button(
                    on_click = {
                        let file = file.clone();
                        scope.launch({
                            if choose_app_for(&file).await.is_err() {
                                status = "No other app chosen".to_string();
                            }
                        });
                    },
                    content = { Text("Another app…") },
                );
            }
            if let Some(app) = chosen.clone()
                && !app.is_default
                && is_open_with_available(OpenWithFeature::SetDefault)
            {
                Button(
                    on_click = {
                        let (app, file) = (app.clone(), file.clone());
                        scope.launch({
                            let made = set_default_app(&app.id, mime_type_of(&file)).await;
                            if made.is_ok()
                                && let Ok(found) = apps_for(&file).await
                            {
                                apps = found;
                            }
                            status = match made {
                                Ok(()) => format!("{} opens these now", app.name),
                                Err(_) => "Not made default".to_string(),
                            };
                        });
                    },
                    content = { Text(format!("Always use {}", app.name)) },
                );
            }
            Text(status);
        },
    );
}
```

Rust'taki adları: `apps_for` (herhangi bir `Into<PathBuf>`), `apps_for_mime_type`, `open_with(app_id, paths)`
(yolların herhangi bir yinelenebiliri), `choose_app_for`, `set_default_app`, `mime_type_of` (herhangi bir `AsRef<Path>`),
`is_open_with_available`, `AppInfo`, `AppIcon`, `OpenWithFeature`, `OpenWithError`. Kendi platformunuz (ya da bir test)
bunları `kompoz::open_with::set_open_with_backend`'e verilen bir `OpenWithBackend` ile yanıtlar; Linux'un arka ucu da
herkese açıktır (`open_with::linux::DesktopApps`, `desktop_entry` ve `mimeapps` okuyucularıyla), kendi başlatıcınız ya
da dosya yöneticiniz için.

## Paylaşmak

`kompoz-share` kütüphanesi (`share` özelliği) dosyaları ve metinleri sistemin paylaşım sayfasına verir; sayfa onları
kullanıcının orada seçtiği uygulamaya, kişiye ya da aygıta gönderir. `share(items, title)` bir `ShareItem.File(path)`
ve `ShareItem.Text(text)` listesini sırasıyla paylaşır (`title` sayfanınkidir, sistemin bir başlık gösterdiği yerde);
`shareFiles(paths)` ve `shareText(text)` onun kısa biçimleridir. Her biri sayfa verileni gösterene dek askıda kalır ve
bir `Result` verir: `ShareError.NotFound` (orada olmayan bir dosya ya da bir klasör), `Unsupported`, sistemin
sözleriyle `Failed`. Kullanıcının sonra sayfada ne yaptığı (hangi uygulama, ya da hiçbiri) bildirilmez: her sistem
söylemez. Sayfa, eşyordamın başlatıldığı kompozisyonun penceresinin üstünde gösterilir (`rememberCoroutineScope`).

`isShareAvailable()` bu sistemin bir paylaşım sayfası olup olmadığını söyler, böylece bir "Paylaş" düğmesi yalnızca
çalıştığı yerde gösterilir. Android'de vardır: dosyalar `ACTION_SEND` (bir tane) ya da `ACTION_SEND_MULTIPLE` (birkaç
tane) olarak gider, her biri KompozR'ın kendi dosya sağlayıcısının seçilen uygulamanın okuyabildiği bir `content://`
URI'si olarak (seçicinin verdiği bir `content://` belgesi olduğu gibi geçer), sistemin seçicisinden. Windows 10 ve
sonrasında pencerenin paylaşım sayfası (`DataTransferManager`), macOS'ta paylaşım seçicisi (`NSSharingServicePicker`,
imlecin olduğu yerde) vardır. Linux'un masaüstlerinde ortak bir paylaşım sayfası yoktur, web'de ve ekransız platformda
da: `isShareAvailable()` orada false'tur.

<!-- example: kr/platform/share.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.share.*

// A photo's "Share" button, there only where the system has a share sheet: the photo and a line about it handed to
// the sheet, which sends them to the app or device the user picks.
@Kompozable
fun SharePhoto(photo: String) {
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf("") }
    Column {
        if (isShareAvailable()) {
            Button(onClick = {
                scope.launch {
                    val shared = share(listOf(ShareItem.File(photo), ShareItem.Text("Our cat")), "Share the photo")
                    status = if (shared.isSuccess) "Shared" else "Not shared: ${shared.exceptionOrNull()}"
                }
            }) { Text("Share") }
        } else {
            Text("No share sheet here")
        }
        Text(status)
    }
}
```

<!-- example: rs/platform/share.rs -->
```rust
use kompoz::prelude::*;

// A photo's "Share" button, there only where the system has a share sheet: the photo and a line about it handed to
// the sheet, which sends them to the app or device the user picks.
#[kompozable]
pub fn SharePhoto(photo: String) {
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            if is_share_available() {
                Button(
                    on_click = {
                        let photo = photo.clone();
                        scope.launch({
                            let items = vec![ShareItem::File(photo.into()), ShareItem::Text("Our cat".into())];
                            status = match share(items, Some("Share the photo".into())).await {
                                Ok(()) => "Shared".to_string(),
                                Err(e) => format!("Not shared: {e}"),
                            };
                        });
                    },
                    content = { Text("Share") },
                );
            } else {
                Text("No share sheet here");
            }
            Text(status);
        },
    );
}
```

Rust'taki adlar: `share(items, title)` (`title` bir `Option<String>`), `share_files` (yolların herhangi bir
yinelenebiliri), `share_text`, `is_share_available`, `ShareItem`, `ShareError`. Kendi platformunuz (ya da bir test)
bunları `kompoz::share::set_share_backend`'e verilen bir `ShareBackend` ile yanıtlar.

## Çöp kutusu

`kompoz-trash` kütüphanesi (`trash` özelliği), bir dosya yöneticisinin kullandığı gibi sistemin çöp kutusudur.
`moveToTrash(paths)` dosyaları ve klasörleri oraya taşır (hepsini, ya da başarısız olan ilkinden sonrakilerin
hiçbirini), `trashedItems()` çöp kutusunda olanları listeler — her biri bir `TrashItem`: `name`'i, `originalPath`'i
(nerede olduğu), `deletedAt`'ı (1970'ten beri milisaniye), `size`'ı (bir klasörün tamamı), `isDirectory`'si ve
sistemin bir `id`'si —, en son atılan en başta. `restoreFromTrash(item)` bir öğeyi olduğu yere geri koyar ve yolunu
verir; orada şimdi başka bir şey varsa `TrashError.AlreadyExists` (dolu yer) ile başarısız olur ve öğeyi çöp kutusunda
bırakır; böylece uygulama kullanıcıya sorar ve `restoreFromTrashTo(item, path)`'i başka bir yerle (ya da öteki dosya
yoldan çekildiyse aynısıyla) çağırır. `deletePermanently(items)` öğeleri temelli siler, `emptyTrash()` hepsini. Her
biri bir `Result` verir: `TrashError.NotFound` (böyle bir dosya yok), `NoTrash` (dosyanın diskinde çöp kutusu yok:
sorduktan sonra temelli silin), `NoSuchItem` (öğe bu arada çöp kutusundan gitmiş), `Cancelled` (kullanıcı sistemin
sorusuna hayır dedi), `Unsupported`, sistemin sözleriyle `Failed`.

`isTrashAvailable(TrashFeature.Restore)` (`MoveToTrash`, `List`, `Restore`, `RestoreTo`, `DeletePermanently`,
`Empty`) bu sistemin ne yaptığını söyler. Linux'ta çöp kutusu, GNOME'un, KDE'nin ve öteki dosya yöneticilerinin
paylaştığı freedesktop.org Çöp Kutusu belirtiminindir: evin diskindeki dosyalar için ev çöp kutusu
(`$XDG_DATA_HOME/Trash`), başka bir diskte o diskin kendisininki (yönetici yapışkan bir `.Trash` yaptıysa
`$topdir/.Trash/$uid`, yoksa `$topdir/.Trash-$uid`); her öğe `files/` içinde bir dosya ve `info/` içinde onun
`.trashinfo`'su (yüzde kodlamalı özgün yol, silinme zamanı), klasörlerin boyutları `directorysizes`'ta tutulur.
Windows Geri Dönüşüm Kutusu'nu (kabuğun kendi taşıması, Gezgin'in geri alması da) kullanır, macOS Finder'ın çöp
kutusunu (bir öğenin nerede olduğunu söylemez: orada `Restore` yoktur, `restoreFromTrashTo` öğeyi uygulamanın
söylediği yere koyar; `~/.Trash`'i listelemek Tam Disk Erişimi ister). Android'de yalnızca medya için bir çöp kutusu
vardır (Android 11 ve sonrası): MediaStore'un çöpe atılmış fotoğrafları, videoları ve sesleri; sistem bunları 30 gün
sonra siler; uygulamanın kendi medyası oraya hemen gider, oradan hemen döner ya da silinir, başka bir uygulamanınki
sistem kullanıcıya sorduktan sonra. Başka türden bir dosyanın orada çöp kutusu yoktur (`NoTrash`). Web'de yoktur.

<!-- example: kr/platform/trash.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.trash.*
import dev.kompozr.ui.*

// A file manager's trash: a file moved there, what the trash holds, an item put back (beside its place, under
// another name, where that is taken now), an item deleted for good, and the trash emptied.
@Kompozable
fun TrashPlace(file: String) {
    val scope = rememberCoroutineScope()
    var items by remember { mutableStateOf(listOf<TrashItem>()) }
    var listed by remember { mutableStateOf(0) }
    var status by remember { mutableStateOf("") }
    LaunchedEffect(listed) { items = trashedItems().getOrNull() ?: listOf() }
    Column {
        if (isTrashAvailable(TrashFeature.MoveToTrash)) {
            Button(onClick = {
                scope.launch {
                    val moved = moveToTrash(listOf(file))
                    status = if (moved.isSuccess) "Moved to the trash" else "Not moved: ${moved.exceptionOrNull()}"
                    listed += 1
                }
            }) { Text("Move to Trash") }
        }
        for (item in items) {
            Button(onClick = {
                scope.launch {
                    val restored = restoreFromTrash(item)
                    status = if (restored.isSuccess) {
                        "Restored ${item.name}"
                    } else {
                        val other = "$file (restored)"
                        if (restoreFromTrashTo(item, other).isSuccess) {
                            "Restored as $other"
                        } else {
                            "Not restored: ${restored.exceptionOrNull()}"
                        }
                    }
                    listed += 1
                }
            }) { Text("Restore ${item.name}") }
            Button(onClick = {
                scope.launch {
                    val deleted = deletePermanently(listOf(item))
                    status = if (deleted.isSuccess) "Deleted ${item.name}" else "Not deleted: ${deleted.exceptionOrNull()}"
                    listed += 1
                }
            }) { Text("Delete ${item.name}") }
        }
        if (items.isNotEmpty() && isTrashAvailable(TrashFeature.Empty)) {
            Button(onClick = {
                scope.launch {
                    status = if (emptyTrash().isSuccess) "Emptied" else "Not emptied"
                    listed += 1
                }
            }) { Text("Empty Trash") }
        }
        Text(status)
    }
}
```

<!-- example: rs/platform/trash.rs -->
```rust
use kompoz::prelude::*;

// A file manager's trash: a file moved there, what the trash holds, an item put back (beside its place, under
// another name, where that is taken now), an item deleted for good, and the trash emptied.
#[kompozable]
pub fn TrashPlace(file: String) {
    let scope = remember_coroutine_scope();
    let mut items = remember(mutable_state_of(Vec::<TrashItem>::new()));
    let mut listed = remember(mutable_state_of(0));
    let mut status = remember(mutable_state_of(String::new()));
    LaunchedEffect(listed, {
        items = trashed_items().await.unwrap_or_default();
    });
    Column(
        content = {
            if is_trash_available(TrashFeature::MoveToTrash) {
                Button(
                    on_click = {
                        let file = file.clone();
                        scope.launch({
                            status = match move_to_trash([&file]).await {
                                Ok(()) => "Moved to the trash".to_string(),
                                Err(e) => format!("Not moved: {e}"),
                            };
                            listed += 1;
                        });
                    },
                    content = { Text("Move to Trash") },
                );
            }
            for item in items.clone() {
                Button(
                    on_click = {
                        let (item, file) = (item.clone(), file.clone());
                        scope.launch({
                            status = match restore_from_trash(item.clone()).await {
                                Ok(_) => format!("Restored {}", item.name),
                                Err(e) => {
                                    let other = format!("{file} (restored)");
                                    match restore_from_trash_to(item, &other).await {
                                        Ok(_) => format!("Restored as {other}"),
                                        Err(_) => format!("Not restored: {e}"),
                                    }
                                }
                            };
                            listed += 1;
                        });
                    },
                    content = { Text(format!("Restore {}", item.name)) },
                );
                Button(
                    on_click = {
                        let item = item.clone();
                        scope.launch({
                            status = match delete_permanently([item.clone()]).await {
                                Ok(()) => format!("Deleted {}", item.name),
                                Err(e) => format!("Not deleted: {e}"),
                            };
                            listed += 1;
                        });
                    },
                    content = { Text(format!("Delete {}", item.name)) },
                );
            }
            if !items.is_empty() && is_trash_available(TrashFeature::Empty) {
                Button(
                    on_click = {
                        scope.launch({
                            status = if empty_trash().await.is_ok() { "Emptied" } else { "Not emptied" }.to_string();
                            listed += 1;
                        });
                    },
                    content = { Text("Empty Trash") },
                );
            }
            Text(status);
        },
    );
}
```

Rust'taki adları: `move_to_trash` (herhangi bir `Into<PathBuf>` yinelenebiliri), `trashed_items`, `restore_from_trash`,
`restore_from_trash_to(item, path)` (herhangi bir `Into<PathBuf>`), `delete_permanently` (öğelerin herhangi bir
yinelenebiliri), `empty_trash`, `is_trash_available`, `TrashItem`, `TrashFeature`, `TrashError`. Kendi platformunuz (ya
da bir test) bunları `kompoz::trash::set_trash_backend`'e verilen bir `TrashBackend` ile yanıtlar; Linux'unki de
herkese açıktır (`trash::freedesktop`: `FreedesktopTrash` ve belirtimin `Trash`, `Trashed`, `trashes`,
`move_to_trash`, `list`, `restore`, `erase`, `empty`'si), bir dosya yöneticisinin kendi çöp kutusu görünümü için.

## Masaüstünün dosya yöneticisi, bir uçbirim, duvar kâğıdı, uyanık tutulan aygıt

Bir dosya yöneticisinin, bir fotoğraf görüntüleyicinin ya da uzun bir işin masaüstünden istediği şeyler için dört
küçük kütüphane; her biri kendi özelliğidir (bir uygulama yalnızca eklediğini derler) ve her biri önce bu sistemde
olup olmadığını söyler, böylece bir menü yalnızca çalışanı gösterir.

`kompoz-file-manager-service` (`file-manager-service` özelliği) uygulamayı masaüstünün dosya yöneticisi yapar:
`FileManagerService(onRequest = …)` oluşturulmuşken (uygulamanın kökünde) uygulama oturum veri yolunda
`org.freedesktop.FileManager1` adını sunar; böylece her uygulamanın "Klasörde göster" isteği — bir tarayıcının
indirmeleri, bir düzenleyicininki, masaüstünün kendisininki — ona arayüz iş parçacığında bir `FileManagerRequest`
olarak gelir: `kind` (`ShowFolders`, `ShowItems`: dosyalar klasörlerinde seçili, `ShowItemProperties`), verildiği
gibi `uris` ve yerel olanları `paths()`, bir de çağıranın `activationToken` değeri (Wayland'de pencerenin odağı
almasını sağlayan). Adı yalnızca bir uygulama sunar: başka bir dosya yöneticisi onu tutuyorsa hizmet nedenini günlüğe
yazar ve bir şey sunmaz (`replaceExisting = true`, o yönetici izin veriyorsa adı alır);
`serveFileManager(replaceExisting, onRequest)` aynısıdır, oluşturulabilir işlev olmadan (istekler hizmetin kendi iş
parçacığında). Uygulama çalışmıyorken veri yolunun onu başlatması için paketleri bir hizmet dosyası taşır:
`org.freedesktop.FileManager1` adını `linux.dbus_services` içinde adlandırın
([manifest](../../reference/tr/manifest.md#veri-yolunun-başlatması-linux)), `kompoz package linux` onu .deb'e, .rpm'e,
AUR paketine ve .tar.gz'ye yazar. Bir Flatpak çalışırken adı sunar (aracınki bunu ister) ama onun için başlatılmaz,
bir AppImage'ın hizmet dosyası yoktur (bkz. sınırlar). Yalnızca Linux:
`isFileManagerServiceAvailable()` başka yerde false'tur (Windows'ta, macOS'ta ve Android'de sunulacak böyle bir ad
yoktur).

`kompoz-terminal` (`terminal` özelliği) "Uçbirimi burada aç"tır: `openTerminal(folder)` kullanıcının uçbirimini
klasörde başlatır, `defaultTerminal()` bunun hangisi olduğunu söyler (bir `TerminalApp`: `name`, `program`),
`isTerminalAvailable()` de hiç olup olmadığını. Linux'ta kuruluysa `xdg-terminal-exec`, yoksa `$TERMINAL`, yoksa
masaüstünün kendi ayarıdır (KDE'nin `TerminalApplication` değeri, GNOME'un, Cinnamon'ın ve MATE'in GSettings'i,
COSMIC'inki, Xfce'nin yardımcıları), yoksa `x-terminal-emulator`; Windows, Windows Terminal'i (`wt -d`), yoksa konsolu
başlatır; macOS Terminal.app'i. Android'de ve webde yoktur (`TerminalError.Unsupported`); bulunamayan uçbirim
`TerminalError.NoTerminal` olur.

`kompoz-wallpaper` (`wallpaper` özelliği) "Duvar kâğıdı yap"tır: `setWallpaper(path, target)` bir resmi
`WallpaperTarget.Desktop`, `LockScreen` ya da `Both` hedefinin duvar kâğıdı yapar ve sistem onu alana dek askıda
kalır (portal kullanıcıya sorabilir: reddederse `WallpaperError.Cancelled`). `isWallpaperTargetSupported(target)`
bu sistemin bir uygulamaya hangi hedefleri ayarlattığını söyler: KDE Plasma (kabuğu, kilit ekranının
`kscreenlockerrc` dosyası), Windows (IDesktopWallpaper, kilit ekranının kişiselleştirme ayarları) ve Android
(WallpaperManager; `SET_WALLPAPER` izni kütüphaneyle gelir) her birini ayarlar; GNOME'un, Cinnamon'ın, MATE'in,
COSMIC'in ve macOS'un kendine ait bir kilit ekranı resmi yoktur (onlarınki masaüstününkidir), bu yüzden tek başına
`LockScreen` sunulmaz ve `Both` masaüstününkidir; başka bir masaüstü ve korumalı alandaki bir uygulama (Flatpak,
Snap) masaüstü portalına sorar.

`kompoz-wake-lock` (`wake-lock` özelliği) uzun bir iş sürerken (bir kopyalama, bir yedekleme, bir dışa aktarma)
aygıtı uyanık tutar: `acquireWakeLock(reason)` bir `WakeLock` verir — sistem uyumaz, ekran yine de kapanabilir,
Android'in kısmi uyanık tutma kilidi gibi — ta ki `release()` çağrılana (ya da bırakılana) dek; `isHeld` hâlâ tutulup
tutulmadığını söyler, neden de sistemin gösterdiğidir (KDE'nin ve GNOME'un güç uygulamacıkları,
`powercfg /requests`, `pmset -g assertions`). Linux logind'e sorar (`Inhibit("sleep")`), korumalı alandaki bir
uygulama portala; Windows bir güç isteği koyar, macOS bir IOKit güç iddiası, Android bir `PARTIAL_WAKE_LOCK`
(`WAKE_LOCK` izni kütüphaneyle gelir). Webde yoktur (`isWakeLockAvailable()` false).

<!-- example: kr/platform/desktop_shell.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.file.manager.service.*
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.terminal.*
import dev.kompozr.ui.*
import dev.kompozr.wake.lock.*
import dev.kompozr.wallpaper.*

// A file manager's desktop pieces: it is the desktop's file manager (another app's "show in folder" shown here),
// opens the user's terminal in the folder, makes a picture the wallpaper where the system lets it, and keeps the
// device awake while a copy runs.
@Kompozable
fun ShellActions(folder: String, picture: String) {
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf("") }
    var lock by remember { mutableStateOf<WakeLock?>(null) }
    FileManagerService(onRequest = { request ->
        status = "Asked to show ${request.paths().joinToString(", ")}"
    })
    Column {
        if (isTerminalAvailable()) {
            Button(onClick = {
                val opened = openTerminal(folder)
                status = if (opened.isSuccess) "Terminal opened" else "No terminal: ${opened.exceptionOrNull()}"
            }) { Text("Open ${defaultTerminal()?.name ?: "terminal"} here") }
        }
        for (target in listOf(WallpaperTarget.Desktop, WallpaperTarget.LockScreen, WallpaperTarget.Both)) {
            if (isWallpaperTargetSupported(target)) {
                Button(onClick = {
                    scope.launch {
                        val set = setWallpaper(picture, target)
                        status = if (set.isSuccess) "Wallpaper set: $target" else "Not set: ${set.exceptionOrNull()}"
                    }
                }) { Text("Set as wallpaper: $target") }
            }
        }
        if (isWakeLockAvailable()) {
            val held = lock
            if (held == null) {
                Button(onClick = {
                    lock = acquireWakeLock("Copying the photos").getOrNull()
                    status = if (lock != null) "Kept awake" else "Not kept awake"
                }) { Text("Keep awake while copying") }
            } else {
                Button(onClick = {
                    held.release()
                    lock = null
                    status = "Copy done"
                }) { Text("Done copying") }
            }
        }
        Text(status)
    }
}
```

<!-- example: rs/platform/desktop_shell.rs -->
```rust
use kompoz::prelude::*;

// A file manager's desktop pieces: it is the desktop's file manager (another app's "show in folder" shown here),
// opens the user's terminal in the folder, makes a picture the wallpaper where the system lets it, and keeps the
// device awake while a copy runs.
#[kompozable]
pub fn ShellActions(folder: String, picture: String) {
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of(String::new()));
    let mut lock = remember(mutable_state_of(None::<WakeLock>));
    FileManagerService(
        on_request = |request: FileManagerRequest| {
            let shown: Vec<String> = request.paths().iter().map(|p| p.display().to_string()).collect();
            status = format!("Asked to show {}", shown.join(", "));
        },
    );
    Column(
        content = {
            if is_terminal_available() {
                let name = default_terminal().map(|t| t.name).unwrap_or_else(|| "terminal".to_string());
                Button(
                    on_click = {
                        status = match open_terminal(&folder) {
                            Ok(()) => "Terminal opened".to_string(),
                            Err(e) => format!("No terminal: {e}"),
                        };
                    },
                    content = { Text(format!("Open {name} here")) },
                );
            }
            for target in [WallpaperTarget::Desktop, WallpaperTarget::LockScreen, WallpaperTarget::Both] {
                if is_wallpaper_target_supported(target) {
                    Button(
                        on_click = {
                            let picture = picture.clone();
                            scope.launch({
                                status = match set_wallpaper(picture, target).await {
                                    Ok(()) => format!("Wallpaper set: {target:?}"),
                                    Err(e) => format!("Not set: {e}"),
                                };
                            });
                        },
                        content = { Text(format!("Set as wallpaper: {target:?}")) },
                    );
                }
            }
            if is_wake_lock_available() {
                match lock.clone() {
                    None => Button(
                        on_click = {
                            lock = acquire_wake_lock("Copying the photos").ok();
                            status = if lock.is_some() { "Kept awake" } else { "Not kept awake" }.to_string();
                        },
                        content = { Text("Keep awake while copying") },
                    ),
                    Some(held) => Button(
                        on_click = {
                            held.release();
                            lock = None;
                            status = "Copy done".to_string();
                        },
                        content = { Text("Done copying") },
                    ),
                }
            }
            Text(status);
        },
    );
}
```

Rust'taki adları: `FileManagerService` (ve `serve_file_manager`, `FileManagerServer`: bırakılınca ad geri verilir),
`FileManagerRequest`, `FileManagerRequestKind`, `is_file_manager_service_available`; `open_terminal` (herhangi bir
`AsRef<Path>`), `default_terminal`, `is_terminal_available`, `TerminalApp`, `TerminalError`; `set_wallpaper`
(herhangi bir `Into<PathBuf>`), `is_wallpaper_target_supported`, `WallpaperTarget`, `WallpaperError`;
`acquire_wake_lock`, `is_wake_lock_available`, `WakeLock` (bir kopyası aynı kilittir), `WakeLockError`. Her kütüphane
kendi platformunuzun (ya da bir testin) koyduğu bir arka uçla yanıtlar: `set_file_manager_service_backend`,
`set_terminal_backend`, `set_wallpaper_backend`, `set_wake_lock_backend` (`kompoz::wake_lock::FakeWakeLocks`
kilitleri not eder); Linux arka uçları da herkese açıktır (`file_manager_service::linux::SessionBus`,
`terminal::linux::DesktopTerminal`, `wallpaper::linux::DesktopWallpaper`, `wake_lock::linux::SleepInhibitor`), her
biri kendi veri yolunuzda ya da klasörlerinizde.

## Son kullanılan dosyalar

`kompoz-recent-files` kütüphanesi (`recent-files` özelliği) bir dosyayı sistemin son kullanılan dosyalar listesine,
dosya yöneticisinin "Son kullanılanlar"ının, görev çubuğunun atlama listelerinin ve Dock'un menülerinin gösterdiği
listeye yazar ve o listeyi okur. `addRecentFile(path)` açılan ya da kaydedilen bir dosyayı yazar (`RecentFileOptions()`
ile `addRecentFile(path, options)`: MIME türü, yoksa adından ve içeriğinden tahmin edilir; uygulamanın adı ve onu
yeniden açan komut, yoksa bu programınki; gruplar; özel, yalnızca bu uygulama için). `recentFiles()` listeyi en son
kullanılan başta verir: her `RecentFile` kendi `path`, `mimeType`, `added`, `modified` ve `visited` değerleriyle
(1970'ten beri milisaniye, sistemin tuttuğu yerde), onu kullanan `applications`, `groups` ve `isPrivate` ile.
`removeRecentFile(path)` bir dosyayı çıkarır, `clearRecentFiles()` listeyi boşaltır. Her biri bir arka plan
iş parçacığında çalışır ve bir `Result` verir: `Unsupported`, `NotFound`, nedeniyle `Failed`.

`isRecentFilesAvailable(feature)` bu platformun ne yaptığını söyler (`RecentFilesFeature.Add`, `List`, `Remove`,
`Clear`). Linux'ta liste freedesktop.org'un `recently-used.xbel` dosyasıdır (`$XDG_DATA_HOME`, yoksa
`~/.local/share`), GLib'in yazdığı gibi yazılır; böylece GNOME'un, KDE'nin ve öbür masaüstlerinin uygulamaları dosyayı
görür ve yazdıklarını korur: her değişiklik dosyanın kilidi altında yapılır ve liste bütün olarak yerine taşınır,
öbür uygulamaların girdileri ve verileri olduğu gibi kalır, en çok 1000 dosya (en eskiler gider). Okunamayan bir
listenin üstüne yazılmaz. Windows'ta `SHAddToRecentDocs` dosyayı yazar ve liste Recent klasörünün kısayollarından
okunur; temizlemek bütün listeyi temizler, Windows'un başkası yoktur. macOS'ta liste uygulamanın kendisinindir
(`NSDocumentController`'ınki, Dock menüsünün ve "Son Kullanılanı Aç"ın): sistemin öbür uygulamaları onu görmez ve bir
dosya tek başına çıkarılamaz. Android'de liste uygulamanın kendisinindir, özel depolamasında bir dosya, aynı XBEL.
Web'de ve ekransız platformda yoktur.

<!-- example: kr/platform/recent_files.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.recent.files.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A note's "Save": the file noted in the system's recent files list (the file manager's "Recent", the taskbar's and
// the dock's lists), the list read back below the button, and a file of it forgotten.
@Kompozable
fun SaveAndRemember(note: String) {
    val scope = rememberCoroutineScope()
    var recent by remember { mutableStateOf(listOf<RecentFile>()) }
    var status by remember { mutableStateOf("") }
    Column {
        if (isRecentFilesAvailable(RecentFilesFeature.Add)) {
            Button(onClick = {
                scope.launch {
                    val noted = addRecentFile(note, RecentFileOptions().withGroups(listOf("notes")))
                    status = if (noted.isSuccess) "Saved" else "Not noted: ${noted.exceptionOrNull()}"
                    recent = recentFiles().getOrNull() ?: listOf()
                }
            }) { Text("Save") }
        }
        for (file in recent) {
            Text("${file.path} (${file.mimeType})")
        }
        if (recent.isNotEmpty() && isRecentFilesAvailable(RecentFilesFeature.Remove)) {
            Button(onClick = {
                scope.launch {
                    val removed = removeRecentFile(note)
                    recent = recentFiles().getOrNull() ?: listOf()
                    status = if (removed.isSuccess) "Forgotten" else "Not forgotten: ${removed.exceptionOrNull()}"
                }
            }) { Text("Forget it") }
        }
        Text(status)
    }
}
```

<!-- example: rs/platform/recent_files.rs -->
```rust
use kompoz::prelude::*;

// A note's "Save": the file noted in the system's recent files list (the file manager's "Recent", the taskbar's and
// the dock's lists), the list read back below the button, and a file of it forgotten.
#[kompozable]
pub fn SaveAndRemember(note: String) {
    let scope = remember_coroutine_scope();
    let mut recent = remember(mutable_state_of(Vec::<RecentFile>::new()));
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            if is_recent_files_available(RecentFilesFeature::Add) {
                Button(
                    on_click = {
                        let note = note.clone();
                        scope.launch({
                            let options = RecentFileOptions().with_groups(vec!["notes".to_string()]);
                            status = match add_recent_file_with(note, options).await {
                                Ok(()) => "Saved".to_string(),
                                Err(e) => format!("Not noted: {e}"),
                            };
                            recent = recent_files().await.unwrap_or_default();
                        });
                    },
                    content = { Text("Save") },
                );
            }
            for file in recent.clone() {
                Text(format!("{} ({})", file.path.display(), file.mime_type));
            }
            if !recent.is_empty() && is_recent_files_available(RecentFilesFeature::Remove) {
                Button(
                    on_click = {
                        let note = note.clone();
                        scope.launch({
                            let _ = remove_recent_file(note).await;
                            recent = recent_files().await.unwrap_or_default();
                            status = "Forgotten".to_string();
                        });
                    },
                    content = { Text("Forget it") },
                );
            }
            Text(status);
        },
    );
}
```

Rust'taki adlar: `add_recent_file(path)`, `add_recent_file_with(path, options)`, `recent_files`,
`remove_recent_file`, `clear_recent_files`, `is_recent_files_available`, `RecentFile`, `RecentFileOptions`,
`RecentFilesError`. Kendi platformunuz (ya da bir test) `kompoz::recent_files::set_recent_files_backend`'e bir
`RecentFilesBackend` verir; bir `XbelFile::at(path)` da öyledir, kendi dosyasında bir liste.

## Dosyaların kipleri ve sahipleri

`kompoz-file-permissions` kütüphanesi (`file-permissions` özelliği) bir dosyayı kimin okuyup yazabileceğini ve
çalıştırabileceğini, ve sahibinin kim olduğunu okur ve değiştirir. `permissionsOf(path)` bir `FilePermissions` verir
(`mode`, Unix izin bitleri; `isReadOnly`, salt okunur mu; `userId` ve `groupId`), `ownerOf(path)` bir `FileOwner`
(sahibin ve grubun adları ve kimlikleri; Windows'ta SID'leri). `modeToString(mode)` bir kipi `ls -l` gibi yazar
(`rwxr-xr-x`). `setMode(path, mode)` bitleri ayarlar, `setReadOnly(path, readOnly)` bir dosyayı salt okunur ya da
yeniden yazılabilir yapar, `setOwner(path, user, group)` onu bir `Account.Id(id)`'ye ya da bir `Account.Name(name)`'e
verir; `userName(id)`, `groupName(id)`, `userId(name)` ve `groupId(name)` hesapları arar. Bir bağlantı izlenir: bunlar
gösterdiği dosyayı okur ve değiştirir.

`ModeEdit.parse(text)` bir değişikliği chmod gibi okur: sekizlik bir kip (`755`) ya da simgesel tümceler (`u+x`,
`go-w`, `a=rX`, `u=rw,go=r`); `X` klasörler ve birinin zaten çalıştırabildiği dosyalar için çalıştırmadır.
`changePermissions(path, change, onProgress)` bir dosyayı, ya da `PermissionChange().withRecursive(true)` ile bir
klasörün bütün ağacını bir arka plan iş parçacığında değiştirir: kipi (`withMode`, ya da ayrı ayrı `withFileMode` ve
`withFolderMode`), sahibi (`withUser`) ve grubu (`withGroup`). `onProgress`'e değiştirilen her girdi bildirilir
(`total`'ın `done`'ı, `path`'i) ve false vererek değişikliği durdurur; `ChangeReport` kaçının değiştirildiğini,
hangilerinin değiştirilemediğini ve nedenini (öbürleri yine değiştirilir, `chmod -R`'nin sürdüğü gibi) ve durdurulup
durdurulmadığını söyler. Ağaçtaki bağlantılar ne izlenir ne değiştirilir, yalnızca kendi sahipleri.

`isPermissionsAvailable(feature)` bu platformda neyin olduğunu söyler. Linux'ta ve macOS'ta hepsi vardır; bir
dosyanın sahibini değiştirmek orada root ister, grubunu değiştirmek kullanıcının gruplarından birini. Windows'ta kip
yoktur: `setMode` bir dosyayı sahibinin yazma biti (`0o200`) ile salt okunur yapar ya da yapmaz, `permissionsOf`
`0o444` ya da `0o666` verir (bir klasör için `0o111` ile); sahip dosyanın güvenlik tanımlayıcısından okunur ve
yalnızca adıyla, izni olan bir süreçle değiştirilir (bir yöneticininki, "geri yükleme" ya da "sahipliği alma"
ayrıcalığıyla). Android'de kip uygulamanın kendi depolamasında ayarlanır, sahibi ve grubu değiştirilemez. Web'de yoktur.

<!-- example: kr/platform/file_permissions.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.file.permissions.*
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A folder's "Properties": its mode as `ls -l` writes it and its owner, and a button that keeps the folder's tree to
// its owner (chmod's `go-rwx` on every file and folder in it), its progress shown as it goes.
@Kompozable
fun FolderProperties(folder: String) {
    val scope = rememberCoroutineScope()
    var mode by remember { mutableStateOf(permissionsOf(folder).getOrNull()?.mode ?: 0u) }
    var progress by remember { mutableStateOf(0f) }
    var status by remember { mutableStateOf("") }
    val owner = ownerOf(folder).getOrNull()
    Column {
        if (isPermissionsAvailable(PermissionsFeature.Mode)) Text(modeToString(mode))
        if (owner != null) Text("Owner: ${owner.user ?: "${owner.userId}"}")
        Button(onClick = {
            scope.launch {
                val change = PermissionChange().withMode(ModeEdit.parse("go-rwx").getOrThrow()).withRecursive(true)
                val changed = changePermissions(folder, change) { p ->
                    progress = p.done.toFloat() / p.total
                    true
                }
                val report = changed.getOrNull()
                status = if (report == null) "Not changed: ${changed.exceptionOrNull()}"
                    else "${report.changed} changed, ${report.failures.size} refused"
                mode = permissionsOf(folder).getOrNull()?.mode ?: 0u
            }
        }) { Text("Only for me") }
        LinearProgressIndicator(progress = { progress })
        Text(status)
    }
}
```

<!-- example: rs/platform/file_permissions.rs -->
```rust
use kompoz::prelude::*;

// A folder's "Properties": its mode as `ls -l` writes it and its owner, and a button that keeps the folder's tree to
// its owner (chmod's `go-rwx` on every file and folder in it), its progress shown as it goes.
#[kompozable]
pub fn FolderProperties(folder: String) {
    let scope = remember_coroutine_scope();
    let mut mode = remember(mutable_state_of(permissions_of(&folder).map_or(0, |p| p.mode)));
    let mut progress = remember(mutable_state_of(0.0f32));
    let mut status = remember(mutable_state_of(String::new()));
    let owner = owner_of(&folder).ok();
    Column(
        content = {
            if is_permissions_available(PermissionsFeature::Mode) {
                Text(mode_to_string(mode));
            }
            if let Some(owner) = &owner {
                let user = owner.user.clone().or_else(|| owner.user_id.map(|id| id.to_string()));
                Text(format!("Owner: {}", user.unwrap_or_default()));
            }
            Button(
                on_click = {
                    let folder = folder.clone();
                    scope.launch({
                        let edit = ModeEdit::parse("go-rwx").expect("a mode's clauses");
                        let change = PermissionChange().with_mode(edit).with_recursive(true);
                        let changed = change_permissions(folder.clone(), change, |p| {
                            progress = p.done as f32 / p.total as f32;
                            true
                        })
                        .await;
                        status = match changed {
                            Ok(report) => format!("{} changed, {} refused", report.changed, report.failures.len()),
                            Err(e) => format!("Not changed: {e}"),
                        };
                        mode = permissions_of(&folder).map_or(0, |p| p.mode);
                    });
                },
                content = { Text("Only for me") },
            );
            LinearProgressIndicator(progress = { progress });
            Text(status);
        },
    );
}
```

Rust'taki adlar: `permissions_of`, `owner_of`, `set_mode` (bir `u32`), `set_read_only`, `set_owner(path, user,
group)` (her biri bir `Option<Account>`), `mode_to_string`, `ModeEdit::parse`, `change_permissions(path, change,
on_progress)` (bir `async fn`; `on_progress` bir `FnMut(ChangeProgress) -> bool`), `PermissionChange()`,
`ChangeReport`, `PermissionsError`.

## Bağlantılar ve kısayollar

`kompoz-file-links` kütüphanesi (`file-links` özelliği) bağlantılar yapar ve okur. `createSymbolicLink(link, target)`
bir dosyaya ya da klasöre simgesel bağlantı yapar, `readLink(link)` birinin nereyi gösterdiğini söyler,
`linkKind(path)` bir yolun ne olduğunu (`LinkKind.SymbolicLink`, `Junction`, `Shortcut`, ya da bir dosya ya da klasör
için null). Windows'ta `createJunction(link, target)` bir bağlantı noktası (junction) yapar (yerel bir sürücüdeki bir
klasör, ayrıcalık istemez), `createShortcut(at, shortcut)` bir Gezgin kısayolu, bir `.lnk` dosyası: `withArguments`,
`withWorkingDirectory`, `withIcon` (`ShortcutIcon(path, index)`) ve `withDescription` ile bir `Shortcut(target)`;
`readShortcut(at)` birini geri okur. Her biri bir `Result` verir: `LinkError.Unsupported`, `NeedsDeveloperMode`,
`NotFound`, `AlreadyExists`, `NotALink`, `PermissionDenied`, `Failed`.

`isLinkAvailable(feature)` bu platformun neyi yaptığını söyler (`LinkFeature.SymbolicLink`, `Junction`, `Shortcut`).
Linux, macOS ve Android simgesel bağlantı yapar (Android'in paylaşılan depolaması onları tutmaz: uygulamanın kendi
depolaması tutar). Windows onları bir yönetici için, ya da Geliştirici Modu açık herkes için yapar (Windows 10
1703 ve sonrasının "ayrıcalıksız" bayrağı); onsuz `createSymbolicLink` `NeedsDeveloperMode` verir ve
`isLinkAvailable` false'tur, böylece bir uygulama onun yerine bir kısayol ya da bir junction gösterir. Junction'lar ve
kısayollar yalnızca Windows'undur; bir `.lnk` dosyası başka yerde sıradan bir dosyadır. Web'de yoktur.

<!-- example: kr/platform/file_links.kr -->
```kotlin
package guide.platform

import dev.kompozr.file.links.*
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A folder put on another place: a symbolic link where the platform makes one (Windows' needs Developer Mode), a
// shortcut on Windows, and where the link made points.
@Kompozable
fun LinkFolder(folder: String, at: String) {
    var status by remember { mutableStateOf("") }
    Column {
        if (isLinkAvailable(LinkFeature.SymbolicLink)) {
            Button(onClick = {
                val made = createSymbolicLink(at, folder)
                status = if (made.isFailure) "Not linked: ${made.exceptionOrNull()}"
                    else if (linkKind(at) == LinkKind.SymbolicLink) "Linked to ${readLink(at).getOrNull()}"
                    else "Not a link"
            }) { Text("Link") }
        } else {
            Text("Links need Developer Mode")
        }
        if (isLinkAvailable(LinkFeature.Shortcut)) {
            Button(onClick = {
                val shortcut = Shortcut(folder).withDescription("My folder")
                val made = createShortcut("$at.lnk", shortcut)
                status = if (made.isSuccess) "Shortcut to ${readShortcut("$at.lnk").getOrNull()?.target}"
                    else "No shortcut: ${made.exceptionOrNull()}"
            }) { Text("Shortcut") }
        }
        Text(status)
    }
}
```

<!-- example: rs/platform/file_links.rs -->
```rust
use kompoz::prelude::*;

// A folder put on another place: a symbolic link where the platform makes one (Windows' needs Developer Mode), a
// shortcut on Windows, and where the link made points.
#[kompozable]
pub fn LinkFolder(folder: String, at: String) {
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            if is_link_available(LinkFeature::SymbolicLink) {
                Button(
                    on_click = {
                        status = match create_symbolic_link(&at, &folder) {
                            Err(e) => format!("Not linked: {e}"),
                            Ok(()) if link_kind(&at) == Some(LinkKind::SymbolicLink) => format!(
                                "Linked to {}",
                                read_link(&at).map(|t| t.display().to_string()).unwrap_or_default(),
                            ),
                            Ok(()) => "Not a link".to_string(),
                        };
                    },
                    content = { Text("Link") },
                );
            } else {
                Text("Links need Developer Mode");
            }
            if is_link_available(LinkFeature::Shortcut) {
                Button(
                    on_click = {
                        let shortcut = Shortcut(&folder).with_description("My folder");
                        let lnk = format!("{at}.lnk");
                        status = match create_shortcut(&lnk, &shortcut) {
                            Ok(()) => format!(
                                "Shortcut to {}",
                                read_shortcut(&lnk).map(|s| s.target.display().to_string()).unwrap_or_default(),
                            ),
                            Err(e) => format!("No shortcut: {e}"),
                        };
                    },
                    content = { Text("Shortcut") },
                );
            }
            Text(status);
        },
    );
}
```

Rust'taki adlar: `create_symbolic_link(link, target)`, `read_link`, `link_kind` (bir `Option<LinkKind>`),
`create_junction`, `create_shortcut(at, &shortcut)`, `read_shortcut`, `Shortcut::new(target)` (ya da
`Shortcut(target)`), `ShortcutIcon`, `is_link_available`, `LinkError`.

## Küçük resimler, simgeler, ayrıcalıklı bir yardımcı, kısayollar

Bir dosya yöneticisi için dört kütüphane daha; her biri kendi özelliğidir ve her birinin "var mı" sorgusu vardır.

`kompoz-thumbnails` (`thumbnails` özelliği) masaüstünün uygulamalarının paylaştığı küçük resim önbelleğidir
(freedesktop.org'un Thumbnail Managing Standard'ı, `~/.cache/thumbnails`): `findThumbnail(path, size)` herhangi bir
uygulamanın bir dosyadan yaptığı küçük resmi bulur (bir `Thumbnail`: `path`, `size`, dosyanın `uri` değeri,
pikselleri `image()`), yalnızca hâlâ dosyanın şimdiki hâlinin küçük resmiyse; `saveThumbnail(path, size, image,
details)` uygulamanın yaptığını yazar (sığması için küçültülür; `ThumbnailDetails` MIME türü, resmin boyutu, bir
belgenin sayfaları, bir videonun uzunluğu), böylece GNOME'un Dosyalar'ı, Dolphin ve ötekiler onu yeniden yapmaz.
`recordThumbnailFailure(path, program)` uygulamanın yapamadığını not eder (`hasThumbnailFailed` dosya değişene dek
bunu söyler); `moveThumbnails` ve `deleteThumbnails` uygulama dosyayı taşıdıkça ya da sildikçe önbelleği ona uydurur.
Boyutlar `ThumbnailSize.Normal` (128), `Large` (256), `XLarge` (512) ve `XxLarge`'dır (1024). Yalnızca Linux:
`isThumbnailCacheAvailable()` başka yerde false'tur (Windows'un ve macOS'un önbellekleri sistemin kendisinindir);
uygulama orada kendi önbelleğini tutar.

`kompoz-icon-theme` (`icon-theme` özelliği) simgeleri masaüstünün simge temasında arar (freedesktop.org'un Icon Theme
Specification'ı): `lookupIcon(name, size, scale)` adı verilen bir simgenin (`folder-documents`, `text-x-script`)
dosyasını kullanıcının temasında, onun üst temalarında ve `hicolor`'da bulur; `lookupFirstIcon(names, …)` birkaçından
bulunan ilkini; `mimeTypeIcon` ve `fileTypeIcon` bir türün ya da bir dosyanın simgesini (bir `IconImage`: temanın bir
`File`'ı ya da Windows'un kabuğunun ve macOS'un NSWorkspace'inin verdiği gibi `Pixels`); `currentIconTheme()` ve
`installedIconThemes()` temaları (bir `IconThemeInfo`); kullanıcı temayı değiştirdikten sonra `reloadIconThemes()`.
Tema masaüstünün seçimidir (KDE'nin `kdeglobals`'ı, GNOME'un ayarı, XSETTINGS, GTK'nin `settings.ini`'si); `open-with` de varsa
`AppIcon.resolved` bir uygulamanın böyle bulunan simgesidir. `isIconThemeAvailable(feature)` bu platformun hangi
aramaları yaptığını söyler: adı verilen simgeler Linux'ta, bir türün simgesi Linux'ta, Windows'ta ve macOS'ta.

`kompoz-privileged` (`privileged` özelliği) uygulamanın bir yardımcısını root olarak çalıştırır; kullanıcıya önce
masaüstünün kendi istemi (polkit) sorar: `runPrivilegedHelper(name, args, input)` uygulamanın paketinin kurduğu
yardımcıyı (`helperPath(name)`: `<önek>/libexec/<uygulama kimliği>/<ad>`, Arch'ta `<önek>/lib/<uygulama kimliği>/<ad>`) çalıştırır ve `HelperOutput` değerini
(`exitCode`, `stdout`, `stderr`) verir; `runPrivileged(program, args, input)` aynısını mutlak bir yol için yapar.
`checkPrivilegedAuthorization(actionId, interactive)` bir şey çalıştırmadan kullanıcının buna izni olup olmadığını
polkit'e sorar (bir `Authorization`: `Authorized`, `AuthenticationRequired`, `NotAuthorized`). Kullanıcının hayır
demesi `PrivilegedError.NotAuthorized`, istem aracısının olmaması `NoAgent`'tır. Her yardımcı
[manifestte](../../reference/tr/manifest.md#ayrıcalıklı-yardımcılar-linux) bildirilir (`linux.privileged_helpers`:
`name`, istemin gösterdiği `message`, kimin çalıştırabileceği) ve paketleri ondan yapılan polkit ilkesini
ve yardımcıyı taşır (`helperActionId(name)` onun eylemidir): `kompoz package linux` ikisini de .deb'e, .rpm'e, AUR
paketine ve .tar.gz'ye koyar; yardımcı uygulamanın paketinin o adlı programıdır (ya da `Cargo.toml`'un yanındaki o
adlı dosya); Flatpak'te ve AppImage'da yoktur (bkz. sınırlar). Yardımcı küçük tek bir iş yapmalı ve argümanlarını denetlemelidir: root
olarak çalışır. Yalnızca Linux'ta ve bir kum havuzunun (Flatpak, Snap) dışında: `isPrivilegedAvailable(feature)`
orada ve başka yerlerde false'tur (yardımcı taşımayan bir AppImage'da `runPrivilegedHelper` `NotFound` verir).

`kompoz-shortcuts` (`shortcuts` özelliği) uygulamanın bir yerine (derin bağlantısına) giden bir kısayolu kullanıcının
uygulamaları başlattığı yere sabitler: `requestPinShortcut(ShortcutInfo(id, shortLabel, link))` (ve `longLabel`'ı,
`icon`'u: bir PNG, Windows'ta bir `.ico`) Android'in başlatıcısından onu sabitlemesini ister (başlatıcı kullanıcıya sorar; aynı `id`'li biri
güncellenir), Linux masaüstüne bir masaüstü girdisi yazar (uygulamanın programı ve bağlantı; uygulama bir AppImage ya
da Flatpak ise onun başlatılışı) ve Windows masaüstüne bir `.lnk`; `removeShortcut(id)` onu kaldırır (Android'de
devre dışı bırakılır: başlatıcı sabitlenmiş bir kısayolu kullanıcı kaldırana dek tutar). Bağlantı, derin bağlantıları
gibi uygulamanın onunla açıldığı şeydir. macOS'ta yoktur: `isRequestPinShortcutSupported()` orada ve web'de
false'tur.

<!-- example: kr/platform/file_extras.kr -->
```kotlin
package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.icon.theme.*
import dev.kompozr.material3.*
import dev.kompozr.privileged.*
import dev.kompozr.runtime.*
import dev.kompozr.shortcuts.*
import dev.kompozr.thumbnails.*
import dev.kompozr.ui.*

// A file manager's row of a file: its thumbnail from the cache the desktop's apps share (else its type's icon from
// the icon theme), its owner changed by the app's helper run as root (the user asked by the desktop first), and its
// folder pinned to the home screen or the desktop.
@Kompozable
fun FileExtras(file: String, helper: String) {
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf("") }
    val thumbnail = remember(file) { findThumbnail(file, ThumbnailSize.Normal) }
    val icon = remember(file) { if (thumbnail == null) fileTypeIcon(file, 48, 1) else null }
    Column {
        Text(if (thumbnail != null) "Thumbnail ${thumbnail.size}" else if (icon != null) "Its type's icon" else "No icon")
        if (isPrivilegedAvailable(PrivilegedFeature.RunHelper)) {
            Button(onClick = {
                scope.launch {
                    val ran = runPrivileged(helper, listOf(file), "".encodeToByteArray())
                    val output = ran.getOrNull()
                    status = if (output != null && output.exitCode == 0) "Owner set" else "Not set: ${ran.exceptionOrNull()}"
                }
            }) { Text("Make it mine") }
        }
        if (isRequestPinShortcutSupported()) {
            Button(onClick = {
                val pinned = requestPinShortcut(ShortcutInfo("downloads", "Downloads", "raf://folder/Downloads"))
                status = if (pinned.isSuccess) "Shortcut added" else "No shortcut: ${pinned.exceptionOrNull()}"
            }) { Text("Add Downloads to the home screen") }
        }
        Text(status)
    }
}
```

<!-- example: rs/platform/file_extras.rs -->
```rust
use kompoz::prelude::*;

// A file manager's row of a file: its thumbnail from the cache the desktop's apps share (else its type's icon from
// the icon theme), its owner changed by the app's helper run as root (the user asked by the desktop first), and its
// folder pinned to the home screen or the desktop.
#[kompozable]
pub fn FileExtras(file: String, helper: String) {
    let scope = remember_coroutine_scope();
    let mut status = remember(mutable_state_of(String::new()));
    let thumbnail = remember_keyed(file.clone(), find_thumbnail(&file, ThumbnailSize::Normal));
    let icon = remember_keyed(file.clone(), if thumbnail.is_none() { file_type_icon(&file, 48, 1) } else { None });
    Column(
        content = {
            Text(match (&thumbnail, &icon) {
                (Some(t), _) => format!("Thumbnail {:?}", t.size),
                (None, Some(_)) => "Its type's icon".to_string(),
                (None, None) => "No icon".to_string(),
            });
            if is_privileged_available(PrivilegedFeature::RunHelper) {
                Button(
                    on_click = {
                        let (helper, file) = (helper.clone(), file.clone());
                        scope.launch({
                            status = match run_privileged(helper, vec![file], Vec::new()).await {
                                Ok(output) if output.exit_code == 0 => "Owner set".to_string(),
                                Ok(output) => format!("Not set: exit code {}", output.exit_code),
                                Err(e) => format!("Not set: {e}"),
                            };
                        });
                    },
                    content = { Text("Make it mine") },
                );
            }
            if is_request_pin_shortcut_supported() {
                Button(
                    on_click = {
                        let shortcut = ShortcutInfo("downloads", "Downloads", "raf://folder/Downloads");
                        status = match request_pin_shortcut(&shortcut) {
                            Ok(()) => "Shortcut added".to_string(),
                            Err(e) => format!("No shortcut: {e}"),
                        };
                    },
                    content = { Text("Add Downloads to the home screen") },
                );
            }
            Text(status);
        },
    );
}
```

Rust'taki adları: `find_thumbnail`, `save_thumbnail`, `record_thumbnail_failure`, `has_thumbnail_failed`,
`move_thumbnails`, `delete_thumbnails`, `is_thumbnail_cache_available`, `Thumbnail`, `ThumbnailSize`,
`ThumbnailImage`, `ThumbnailDetails`, `ThumbnailError` (`thumbnails::freedesktop::ThumbnailCache` kendi klasörünüzdeki
önbellektir, `set_thumbnail_cache` onu çağrıların önbelleği yapar); `lookup_icon`, `lookup_first_icon`,
`file_type_icon`, `mime_type_icon`, `current_icon_theme`, `installed_icon_themes`, `reload_icon_themes`,
`is_icon_theme_available`, `IconImage`, `IconThemeInfo`, `IconThemeFeature`; `run_privileged_helper`,
`run_privileged`, `check_privileged_authorization`, `helper_path`, `helper_action_id`, `is_privileged_available`,
`HelperOutput`, `Authorization`, `PrivilegedFeature`, `PrivilegedError` (`set_privileged_backend`;
`privileged::polkit::Polkit` kendi pkexec'inizde ve veri yolunuzda); `request_pin_shortcut`, `remove_shortcut`,
`is_request_pin_shortcut_supported`, `ShortcutInfo` (Kotlin'in yapıcısı gibi bir işlev ve yapı), `ShortcutError`
(`set_shortcuts_backend`; `shortcuts::desktop_entry::DesktopShortcuts` kendi klasörünüzde).

## APK'lar, başka bir uygulamanın dosya isteği

Android'in üç kütüphanesi; her biri kendi özelliğidir, öteki platformlarda her biri olmadığını söyler.

`kompoz-installer` (`installer` özelliği) bir APK'yı Android'in PackageInstaller oturumuyla kurar:
`installPackage(apk, options, onState)` uygulamada yoksa "bilinmeyen uygulamaları yükle" iznini ister
(`InstallState.RequiresPermission`), APK'yı bir oturuma yazar (`Installing`), sistemin onayını gösterir
(`PendingUserAction`) ve bitene dek askıda kalır; kullanıcı "bilinmeyen uygulamaları yükle"ye izin vermediyse
`InstallError.NotAuthorized`, APK orada değilse `NotFound`, ötekiler sistemin hatalarıdır (kullanıcı hayır derse
`Aborted`, `ConflictingSignature`, `Incompatible`, `Storage`, `Blocked`, `Invalid`, `Failed`). `InstallOptions`
beklenen paketi (`packageName`: sistem başkasını reddeder) ve bir onay sorulup sorulmayacağını
(`requireUserAction`: Android 12 ve sonrasında, uygulama paketin kurucusuysa ve kompoz-updater'ın bildirdiği
`UPDATE_PACKAGES_WITHOUT_USER_ACTION` izni varsa bir güncelleme onaysız olabilir; yoksa kullanıcı yine onaylar)
adlandırır.
`canRequestPackageInstalls()` uygulamanın şu an izni olup olmadığını söyler. Kütüphane uygulamanın manifestine
`REQUEST_INSTALL_PACKAGES`'ı getirir (Google Play buna yalnızca asıl amacı bunu gerektiren uygulamalarda izin verir);
kompoz-updater APK güncellemelerini onunla kurar.

`kompoz-apk` (`apk` özelliği) bir APK dosyasını kurulmadan önce okur: `apkInfo(path, iconSize)` onun PackageManager'ın
okuduğu gibi `ApkInfo` değerini verir (`packageName`, `label`, `versionName`, `versionCode`, `minSdk`, `targetSdk`,
istediği `permissions`, o boyutta bir PNG olarak `icon`). `installer` kütüphanesi de varsa `installApk(path, onState)` onu
paket yükleyiciyle kurar, APK'nın kendi paket adı beklenir. `isApkAvailable()` Android dışında false'tur.

`kompoz-content-picker` (`content-picker` özelliği) uygulamayı, başka uygulamaların "bir dosya seç" isteğinin
(`ACTION_GET_CONTENT`, `ACTION_OPEN_DOCUMENT`) açtığı bir uygulama yapar: Android uygulamayı onların seçicisinde
gösterir ve uygulama kendi penceresinde açılır (kendi sürecinde; böylece kullanıcının açık uygulaması ele geçirilmez).
`contentRequest()` o istektir (bir `ContentRequest`: `kind`, aldığı `mimeTypes`, `allowMultiple`, `localOnly`;
`accepts(mimeType)`); uygulamayı kullanıcı açtıysa yoktur. `finishContentRequest(files)` seçilen dosyaları geri verir
(KompozR'ın dosya sağlayıcısının, yalnızca isteyen uygulamanın okuyabildiği içerik URI'leri olarak),
`cancelContentRequest()` bir şey vermez. `GET_CONTENT` uygulamayı sistemin seçicisinde listeler; sistemden istenen bir
`OPEN_DOCUMENT` sistemin Dosyalar'ınındır (DocumentsUI), uygulamanın süzgeci yalnızca uygulamayı adlandıran birini
yanıtlar.

<!-- example: kr/platform/apk_picker.kr -->
```kotlin
package guide.platform

import dev.kompozr.apk.*
import dev.kompozr.content.picker.*
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// An app keeping APK backups, opened by another app asking for a file (GET_CONTENT): each backup shown with the
// name and version its APK says, the one tapped given back to the asking app; Cancel gives nothing.
@Kompozable
fun ApkPicker(apks: List<String>) {
    val request = remember { contentRequest() }
    var status by remember { mutableStateOf("") }
    Column {
        if (request == null) {
            Text("Opened by the user")
        } else if (request.accepts("application/vnd.android.package-archive")) {
            for (apk in apks) {
                val info = remember(apk) { if (isApkAvailable()) apkInfo(apk, null).getOrNull() else null }
                Button(onClick = {
                    val given = finishContentRequest(listOf(apk))
                    status = if (given.isSuccess) "Given" else "Not given: ${given.exceptionOrNull()}"
                }) { Text(if (info != null) "${info.label} ${info.versionName ?: ""}" else apk) }
            }
            TextButton(onClick = {
                status = if (cancelContentRequest().isSuccess) "Cancelled" else "Not cancelled"
            }) { Text("Cancel") }
        } else {
            Text("It asks for something else")
        }
        Text(status)
    }
}
```

<!-- example: rs/platform/apk_picker.rs -->
```rust
use kompoz::prelude::*;
use std::path::PathBuf;

// An app keeping APK backups, opened by another app asking for a file (GET_CONTENT): each backup shown with the
// name and version its APK says, the one tapped given back to the asking app; Cancel gives nothing.
#[kompozable]
pub fn ApkPicker(apks: Vec<String>) {
    let request = remember(content_request());
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            match &request {
                None => Text("Opened by the user"),
                Some(request) if request.accepts("application/vnd.android.package-archive") => {
                    for apk in apks.clone() {
                        let info = remember_keyed(
                            apk.clone(),
                            if is_apk_available() { apk_info(&apk, None).ok() } else { None },
                        );
                        let label = match &info {
                            Some(info) => format!("{} {}", info.label, info.version_name.clone().unwrap_or_default()),
                            None => apk.clone(),
                        };
                        Button(
                            on_click = {
                                status = match finish_content_request(&[PathBuf::from(&apk)]) {
                                    Ok(()) => "Given".to_string(),
                                    Err(e) => format!("Not given: {e}"),
                                };
                            },
                            content = { Text(label.clone()) },
                        );
                    }
                    TextButton(
                        on_click = {
                            status = if cancel_content_request().is_ok() { "Cancelled" } else { "Not cancelled" }
                                .to_string();
                        },
                        content = { Text("Cancel") },
                    );
                }
                Some(_) => Text("It asks for something else"),
            }
            Text(status);
        },
    );
}
```

Rust'taki adları: `install_package` (herhangi bir `Into<PathBuf>`), `can_request_package_installs`,
`is_package_installer_available`, `InstallOptions`, `InstallState`, `InstallError` (`set_package_installer_backend`);
`apk_info`, `is_apk_available`, `ApkInfo`, `ApkError`, `apk::install_apk` (`set_apk_backend`); `content_request`,
`finish_content_request` (`&[PathBuf]`), `cancel_content_request`, `is_content_picker_available`, `ContentRequest`,
`ContentRequestKind`, `ContentPickerError` (`set_content_picker_backend`).
