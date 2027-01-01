# 10. Platform services

What an app asks of the system goes through each platform's own interfaces, written in KompozR: no windowing library in between.

## Windows, the tray and notifications

An app of several windows is Compose Desktop's: `application { }` runs it, each `Window` is a window of the system while it is in the composition, `Tray` puts an icon in the system's tray (the StatusNotifierItem on Linux, the notification area on Windows, the menu bar's extras on macOS) and sends notifications through its state.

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

`singleWindowApplication`, `rememberWindowState` (placement, position, size, kept across a hot restart), `MenuBar` (the window's menu bar), `Popup` and `Dialog`, and KompozR's own title bar where the system draws none are there too. A tray icon's `onAction` runs on Windows' double click, as Compose Desktop's does; `Tray(actionOnSingleClick = true)` makes it a single click there (a double click is then still one action, Enter on the icon too; the menu stays the right click's). On Linux a single click already is the action (the StatusNotifierItem's `Activate`, which KDE Plasma and the other hosts send on a left click, as KompozR's item doesn't say it is only a menu; the menu is the right click's) and on macOS clicks are single too, as Compose Desktop has them there (the left click opens the menu, the right click is the action; without a menu the left click is the action as well): the parameter changes nothing on either. On Android and the web the app is one window: `App::new(…).run(Content)` is the program for every platform.

### Frosted glass behind a normal window

`Window(transparent = true, backdrop = …)` (and `singleWindowApplication(backdrop = …)`, `single_window_application(backdrop = …)` in Rust) asks the system to blur what is behind the window, wherever its content draws nothing or draws translucently: KompozR's own — Compose for Desktop has no such parameter. The window keeps the system's title bar and frame: the blur covers its whole content (its client area), the frame round it is the system's own — KWin's decorations on KDE Plasma (Wayland's xdg-decoration, X11's frame), Windows' caption with its buttons, snapping and resizing, macOS's title bar. On Windows 11 the material runs under the title bar too (DWM's frame extended over the client area), as in the system's own apps.

`WindowBackdrop.Blur` is the plain blur every platform that can blur has; `WindowBackdrop.Mica`, `Acrylic` and `MicaAlt` are Windows 11's materials (`Mica` the app's main window's, `Acrylic` a popup's or a panel's, `MicaAlt` a tabbed window's), and `WindowBackdrop(material)` names any of `WindowBackdropMaterial`'s, macOS's NSVisualEffectView materials among them (`Sidebar`, `HudWindow`, `Popover`, `Menu`, `Titlebar`, …). Each platform maps the others to its nearest one. The window must be `transparent`: an opaque one's backdrop is left out (and logged once), as its own background would cover it.

`LocalWindowBackdrop.current` tells the content what it got: `isBlurred` is true while the system blurs behind the window, a state followed live (the compositor's blur turned off or on, Windows' transparency effects, macOS's Reduce transparency), so the content can draw a stronger tint of its own where nothing is blurred. Where the platform can't blur, the window simply stays transparent: GNOME (Mutter), Weston and other compositors without the protocols, Windows 10, the web and Android. How each platform does it: [the limits](../../limits.md#window-backdrops).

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

Rust's names: `WindowBackdrop` (`WindowBackdrop::None`, `Blur`, `Acrylic`, `Mica`, `MicaAlt`; `WindowBackdrop(material = …)`; `.copy(material = …)`), `WindowBackdropMaterial`, `LocalWindowBackdrop` (a `WindowBackdropInfo`: `is_blurred()`, `backdrop()`). A platform of your own blurs through `Platform::set_backdrop` and says whether it does with `Platform::backdrop_shown`. An undecorated window's backdrop follows its shape: its rounded corners, and never the room round it for its shadow (next section). On Windows a transparent window passes the clicks over what it draws nothing to the window behind it, any program's, as a layered window does, told by the shapes drawn (outside a rounded card's corner too; text and images by their boxes); the glass of a backdrop takes its own clicks.

### A window of its own look

`Window(undecorated = true)` has no frame of the system's: the app draws its own title bar, and Compose Desktop's `WindowDraggableArea` (in the window's `FrameWindowScope`) makes an area of it move the window when dragged. In KompozR that area is a whole title bar: a double click does what the desktop says a title bar's double click does (KDE's `kwinrc`, GNOME's `action-double-click-titlebar`, macOS's System Settings; maximizing or restoring the window where nothing says, and on Windows), and the secondary button's press opens the window manager's menu there (Wayland's `show_window_menu`, X11's `_GTK_SHOW_WINDOW_MENU`, Windows' system menu; macOS has none). An undecorated window that is `resizable` (the default) is resized from its edges as any window: KompozR lays a band 8 dp wide inside them over the content, as Compose Desktop's `UndecoratedWindowResizer` does, with the system's resize cursor for each side and corner, the window manager doing the resizing (its snapping and tiling with it); it is there while the window floats (not maximized, nor full screen). `Modifier.windowResizeHandle(edge)` (KompozR's own) makes any layout such a handle: a grip in a corner, a frame drawn inset.

`Modifier.windowCaptionButton(button)` (KompozR's own) marks a button of the app's own title bar: on Windows its place is told to the system as the title bar's minimize, maximize or close button, so that Windows 11 shows its snap layouts as the pointer rests on the app's Maximize; the button's hover, press and click stay the app's. Elsewhere it changes nothing.

On a transparent undecorated window `cornerRadius` rounds its corners and `shadow` (Compose's `Shadow` of `Modifier.dropShadow`) puts a shadow round it, both KompozR's own and read as the window opens. The shadow lies outside the window: on Wayland and X11 KompozR keeps room for it around the window and tells the compositor the window's geometry without it (`xdg_surface.set_window_geometry`, `_GTK_FRAME_EXTENTS`), so that the desktop places, snaps and tiles the window itself; on Windows the room is the window's own and lets the pointer through. The input follows the rounded corners: a click on the shadow or outside a corner goes to the window behind (Wayland's input region, X11's input shape, the pointer let through on Windows), while the resize band reaches 8 dp out into the shadow, as native windows are resized from just outside their edge. macOS draws the window's shadow itself, of what it paints (its rounded corners too): `shadow` there only turns it on or off. Maximized or full screen, the window has no room, no shadow and square corners. Without `shadow` there is none; on an opaque undecorated window `cornerRadius` asks Windows 11 for its rounded corners (and its shadow), the system's radius.

One radius shapes all of it: the content's clip, the shadow, the input and the backdrop's blurred region (and DWM's corners on Windows) all follow the window's `cornerRadius`, square while it is maximized or full screen. The shadow is drawn only outside the window (`Modifier.dropShadowOutside`, KompozR's own, as CSS's `box-shadow` is), so it never darkens translucent content or the glass. With a backdrop the blurred region is the window itself, inside the room for its shadow; on Windows 11, whose backdrop fills the whole window, a window opened with one has DWM's own shadow and rounded corners instead of KompozR's room.

`frameStyle` (KompozR's own) gives all of it as one value: `WindowFrameStyle(cornerRadius = 12.dp, shadow = WindowFrameStyle.defaultShadow(), backdrop = WindowBackdrop.None, resizeBand = true)` rounds the corners, puts a soft shadow round the window (16 dp, a little below it), sets its backdrop and keeps KompozR's resize band (without it, only the app's own `Modifier.windowResizeHandle`s resize the window). Each part it gives goes over the parameter of its own (`cornerRadius`, `shadow`, `backdrop`); a part it leaves out (a `shadow` of `null`, a radius of 0, no backdrop) is the parameter's, and `WindowFrameStyle.None`, the default, gives nothing, so a normal window is unchanged. A glass window of the app's own look:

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

The window with its own title bar and rounded corners, its parts as single parameters:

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

### The desktop's own frame: Yurt

Some desktops want every app to draw its own frame, so that all windows look alike: the Yurt desktop does. `Window(ownFrame = true)` (KompozR's own) asks for that frame in one line, and it is drawn only where the session wants it: where `XDG_CURRENT_DESKTOP` (a list split by `:`) names `Yurt`, or wherever `KOMPOZ_OWN_FRAME=1` forces it, for trying it out (`KOMPOZ_OWN_FRAME=0` forces it off, Yurt's too). Everywhere else the window is exactly what its other parameters say, the system's frame and title bar included; the decision looks at nothing else (not at whether the compositor would decorate the window: an undecorated window asks for no title bar, so two never show). The frame is the window-frame library's (feature `window-frame` of `kompoz`): an app that doesn't add it carries none of it, and its `Window(ownFrame = true)` keeps the frame its other parameters say (the standard error says so once where the desktop wants one).

While the frame is drawn the window is undecorated and transparent, its corners rounded by 12 dp and a soft shadow round it (its own `cornerRadius`, `shadow` or `frameStyle` where they give one), its `backdrop` kept, a thin light line along its edge (the glass's edge, a light tint of the bar's content color, following its corners); maximized its corners are square and it has no shadow or edge line, full screen it has no bar. Its edges resize it as any undecorated window's do. KompozR draws a title bar 40 dp tall at its top, the content starting below it: no name and no icon, only Minimize, Maximize (Restore while maximized) and Close at its end, thin line glyphs in the bar's content color: the app's theme's (its window's outermost `MaterialTheme` tells the frame its `onSurface` and `surface`; a theme of the app's own does it through `WindowFrameTheme(contentColor, background)`), the system theme's where no theme tells them. The app changes nothing but `ownFrame = true`. The bar is part of the window's glass: no color of its own and no divider, only a shade so faint it is seen as one looks closely (black at 4% over the glass in a light theme, 10% in a dark one). A button the pointer is over shows a faint overlay of the content color (Close a soft red); while the window isn't focused the buttons are dimmed. Dragging the bar's empty part moves the window, a double click maximizes or restores it (what the desktop says a title bar's double click does), the secondary button opens the compositor's window menu (Wayland's `xdg_toplevel.show_window_menu`; nothing where it has none). Minimize and Maximize are shown only where the window manager has them (Wayland's `xdg_toplevel.wm_capabilities`, when the compositor sends it) and the window doesn't take them out (`minimizable`, `maximizable`: a dialog's Close alone, below). Close asks for the window's `onCloseRequest`, as the system's Close does: an app that keeps running in the tray when its window is closed keeps doing so. The bar's buttons never take the keyboard's focus; screen readers see them as buttons with their names, in the app's language.

`WindowTitleBar(modifier, contentColor, tint, content)` (the window-frame library's, KompozR's own) is that bar. Placed by the content, at its top, it is the window's bar and KompozR draws none of its own above the content: in its own color where `contentColor` gives one (unspecified, the app's theme's, as for KompozR's own bar; the window's edge line follows it), its shade `tint` (unspecified, `WindowTitleBarDefaults.tint(contentColor)`: `LightTint` or `DarkTint`), and `content` from the bar's start: a tab row, starting where the app's own padding puts it (Raf's tabs line up with its main area, the glass above its side bar left empty); the gaps between its items still move the window. Without `content` the bar is empty glass. Where the window has no frame of its own it is nothing, so the same content runs everywhere. `LocalWindowFrame.current` tells the content what it got: `isActive`, `isTitleBarShown`, `titleBarHeight` (40 dp, 0 while it isn't shown), `isMaximized`, `canMinimize`, `canMaximize`, `isTitleBarPlacedByContent`.

An app that lays a ground of its own over the glass (a half-transparent surface, a gradient) only under its content leaves KompozR's own bar outside that ground: the bar is the bare glass, so it looks lighter (or darker) than the content below it. Such an app places `WindowTitleBar()` at the top of the box that lays the ground, inside it: the bar then shares the content's ground and the window reads as one surface. An app whose ground is the window's `background` (or that lays none) has nothing to do.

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

Rust's names: `Window(own_frame = true)`, `WindowTitleBar(modifier, content_color, tint, content: Option<Rc<dyn Fn()>>)`, `WindowTitleBarDefaults` (`Height`, `LightTint`, `DarkTint`, `tint(content_color)`, `edge_color(content_color)`), `LocalWindowFrame` (a `WindowFrameInfo`: `is_active()`, `is_title_bar_shown()`, `title_bar_height()`, `is_maximized()`, `can_minimize()`, `can_maximize()`, `is_title_bar_placed_by_content()`), `own_frame_wanted(force, desktops)` (the decision, as the environment's values say), `OWN_FRAME_ENV`. `WindowProperties::own_frame` says whether the window draws it. A platform of its own tells the buttons the window manager has through `Platform::window_capabilities`. The library is `kompoz::window_frame` (the crate `kompoz-window-frame`; its names in the prelude); the example `examples/window-frame` shows both forms (`KOMPOZ_OWN_FRAME=1 cargo run -p window-frame`). What each platform does is in docs/limits.md.

### The desktop's own settings: Yurt's dark theme and wallpaper colours

On most desktops an app offers its own theme setting (light, dark, the system's) and its own "use the wallpaper's colours" setting. On the Yurt desktop both are system settings, the same for every app, kept by Yurt's Kilim (the program drawing the wallpaper): an app hides its own settings there and follows the system's. Two small queries tell an app where that is so (KompozR's own; Yurt is the first such desktop):

- `isDarkThemeSystemSetting()` (kompoz-ui's `is_dark_theme_system_setting`, in the prelude): true on Yurt (`XDG_CURRENT_DESKTOP`, a list split by `:`, naming `Yurt`, as Linux's Wayland or X11 platform starts); false on the other Linux desktops, Windows, macOS, Android, the web and the headless platform. The theme itself still comes through `isSystemInDarkTheme()` (on Yurt from the settings portal's colour scheme, which Kilim writes).
- `isWallpaperColorSystemSetting()` (the wallpaper-color-scheme library's `is_wallpaper_color_system_setting`): the same for the wallpaper's colours.

```kotlin
@Composable
fun AppearanceSettings(settings: Settings) {
    if (!isDarkThemeSystemSetting()) ThemeChoice(settings)            // light, dark, the system's
    if (!isWallpaperColorSystemSetting()) WallpaperColorSwitch(settings)
}
```

On Yurt the wallpaper's palette is Kilim's, for every app alike: Kilim is a KompozR app, works the palette out with this library and writes it to a file, `~/.config/yurt/kilim-palet.toml` (`$XDG_CONFIG_HOME` where it is set; `yurtPaletteFile()`, Rust's `linux::yurt_palette_file()`), and on Yurt the library reads that file in every other app (and follows it as Kilim writes it again; deleted, there is no palette) instead of decoding the wallpaper. The file says where the palette comes from too: `PaletteSource.Wallpaper` (the wallpaper's colours), `PaletteSource.Default` (KompozR's default, Google blue's, the wallpaper's colours off) or `PaletteSource.Chosen(color)` (the palette of a colour the user picked). `wallpaperPaletteSource()` reads it beside `LocalWallpaperTonalPalette` (composed again as it changes); elsewhere it is `Wallpaper` wherever there is a palette. Yurt tints its glass with the palette only when it is the wallpaper's.

Kilim's side, in Rust:

```rust
use kompoz_graphics::Color;
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_graphics::material_color::wallpaper::GOOGLE_BLUE;
use kompoz_wallpaper_color_scheme::linux::yurt_palette_file;
use kompoz_wallpaper_color_scheme::palette::{PaletteSource, WallpaperPalette, palette_of, write_palette_file};

fn write_palette(picture: &str, wallpaper_colors_on: bool, chosen: Option<Color>) -> std::io::Result<()> {
    // KompozR's default palette: Google blue's (what Android and this library make where a wallpaper has no colour).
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
    // Written whole (a file beside it renamed over it): a reader never sees half of it.
    write_palette_file(&yurt_palette_file().to_string_lossy(), Some(&palette))
}
```

The file is a small versioned TOML, each key colour's 13 tones from tone 100 to 0, so the palette read is the one written exactly:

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

`source` is `"wallpaper"`, `"default"` or `"chosen"` (with `chosen`). Kilim always writes a palette; the file may still say there is none (the version alone: `write_palette_file(path, None)`), and a file that is not there, unreadable, of another version or not of this form is no palette too. The format's names: `palette::palette_file_text`, `palette_from_file_text`, `write_palette_file`, `read_palette_file`, `PALETTE_FILE_VERSION`; `WallpaperPalette { palette, source }`, `current_wallpaper_palette()`.

### Dialogs over another app's window: a desktop portal

A desktop portal's backend (the file chooser a Linux desktop shows for every app) opens its dialogs over the window of the app that asked, as that window's child: the compositor keeps the dialog above it and centres it there. The portal hands the backend that window as a string, its `parent_window`; `ForeignParent.parse(handle)` (KompozR's own) reads it and `Window(foreignParent = …)` opens the window as its child: on Wayland `wayland:<handle>` is imported through xdg-foreign (`zxdg_importer_v2`) and made the window's parent before it first shows; on X11 `x11:<hex id>` becomes its `WM_TRANSIENT_FOR`. Nothing about it fails: an empty or malformed string is no parent (`parse` gives `null`), and where the parent can't be had (another windowing system's handle, a compositor without the importer, a handle it doesn't know or one whose window has gone) the window opens unparented, the standard error saying why once. On Windows, macOS, Android and the web the parameter does nothing (docs/limits.md). An app that passes none pays nothing for it.

Such a dialog has Close alone: `Window(minimizable = false, maximizable = false)` (KompozR's own) takes Minimize and Maximize out of its title bar, wherever it is drawn: KompozR's own frame (Yurt's, `WindowTitleBar`) and KompozR's own title bar where the compositor draws none show Close only, X11's window manager is told through the Motif hints, Windows drops the buttons (and the system menu's items), macOS leaves the window unminiaturizable and its zoom button disabled. A double click on its title bar then maximizes nothing, and neither does any other minimize or maximize of the user's (the app's own `WindowState.placement` still does).

The backend has no window of its own and opens and closes dialogs as the requests come: each `Window` in the composition is a window, as Compose Desktop's are, and a closed one is taken out. `application { }` ends as Compose Desktop's does: once no window is open and no effect's coroutine is running. So the backend's `LaunchedEffect` reading the requests keeps it running with no dialog open; `exitApplication()` ends it whatever is open.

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

Rust's names: `ForeignParent` (`ForeignParent::Wayland(handle)`, `ForeignParent::X11(id)`; `ForeignParent::parse(&str) -> Option<ForeignParent>`, `handle()` and `Display` writing it as it is read), `Window(foreign_parent, minimizable, maximizable)`, `WindowProperties::{foreign_parent, minimizable, maximizable}`. A platform of its own follows them through `WindowSpec`'s fields of the same names, `Platform::set_foreign_parent` and `Platform::set_window_buttons`. `PlatformCallbacks::portal_parent_window` is the other side: a window's own handle, what an app hands a portal. What each platform does is in docs/limits.md.

## Layer windows: panels and launchers

`Window(layer = WindowLayer(…))` makes a window a layer of the desktop: a panel along an edge of the screen, a launcher or an overlay in the middle of it. It has no title bar and no taskbar button; the platform puts it where `anchor` says, at the `level` in front of or behind the other windows, and with `reserve_space` the other windows keep out of its thickness, as they do of a taskbar. The platform picks the screen (the primary one, or the compositor's choice on Wayland). Kotlin and Rust write the same type, `WindowLayer`.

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

A window can be a layer or a popup (`Window(popup = …)`, the tray icon's panel), not both: `Window` panics given both. Given, taken away or changed, either one makes the window open again (a layer's direction changing only moves it, below); the window is not closed as the focus goes elsewhere (a popup's is). Escape closes a layer only where it asks for that, `close_on_escape = true` (a launcher's, a menu's), and takes the keyboard: when nothing in it used the key, its `on_close_request` runs. Without it (the default: a panel) Escape is its content's alone. A `Window` that isn't `focusable` takes no keyboard as a layer, whatever its `keyboard` says, on every platform.

An undecorated transparent layer (`undecorated = true, transparent = true`) takes the `Window`'s `corner_radius` and `shadow` as a floating window does: its content is clipped to the rounded corners, its backdrop's blur follows them, and the shadow lies outside it, the clicks there going to the window behind. The layer itself stays where `margin` says and reserves only its own thickness; on an edge it is attached to, the shadow reaches no farther than `margin` (a panel flush with the top of the screen has its shadow below it alone).

### Where it goes

`LayerAnchor` has three sets of names, as Compose's `Alignment` and `AbsoluteAlignment` have two:

- On no side: `Top` and `Bottom` stretch along that edge (the window's own size across it, its thickness), `Center` keeps the window's own size in the middle, `Fill` is the whole screen (on macOS its visible frame: below the menu bar, beside the Dock).
- Relative, flipped by the layout direction: `Start` and `End` stretch along the side edge where a line of text starts and ends, and `TopStart`, `TopEnd`, `BottomStart` and `BottomEnd` are the corners. Left to right, `Start` is the left edge and `TopEnd` the top right corner; right to left, `Start` is the right edge and `TopEnd` the top left.
- Physical, never flipped: `Left`, `Right`, `TopLeft`, `TopRight`, `BottomLeft`, `BottomRight`. A panel that must stay on the left of the screen in every language is `Left`; one that follows the reader, such as a sidebar, is `Start`.

The direction is the one at the `Window(…)` call, as Compose Desktop's window takes it: a `LocalLayoutDirection` provided around the window, else the system's language (or `KOMPOZ_LAYOUT_DIRECTION`). In an application a window's direction follows the app root's (the system's language) unless one is provided around `Window(…)`; `LocalConfiguration`'s direction stays the system's even where `LocalLayoutDirection` is provided. One provided inside the window's content does not move the layer. When the direction changes while the window is open, the window moves to the anchor it now names, without opening again.

`margin` applies from every edge the layer is anchored to. A top panel with margin 8dp sits 8dp in from the top, left and right of the screen; a corner is that far in from both its edges; `Fill` from all four; `Center` from none. `reserve_space` is for the edge anchors (`Top`, `Bottom`, `Start`, `End`, `Left`, `Right`): the space the other windows keep out of is the window's thickness plus the margin on its edge (on Wayland KompozR asks for the thickness and the compositor adds the margin, as the protocol says).

### Level and keyboard

`LayerLevel` orders the layers as the desktop's own are: `Background` (a wallpaper) behind the windows' icons, `Bottom` behind the windows, `Top` (a panel) above them and `Overlay` (a launcher) above all of it, full-screen windows too.

`LayerKeyboard` says when the layer takes the keyboard: `None` never (a panel that is only clicked), `OnDemand` as it is clicked (a launcher's search field), `Exclusive` as it opens (a lock screen). Only `Exclusive` takes the keyboard as the window opens (on a Wayland compositor with wlr-layer-shell older than version 4, which has no on demand, an `OnDemand` layer takes none at all rather than all of it: docs/limits.md). Only Wayland's `Top` and `Overlay` layers keep it until the layer closes; on its lower layers, X11, Windows and macOS the user can click another window and take it. A panel that is only clicked is `LayerKeyboard::None` (with the default, `OnDemand`, a click gives it the keys; an unused Escape closes it only with `close_on_escape`).

### What each platform does

- Wayland: a wlr-layer-shell surface, its layer, anchors, margins, exclusive zone and keyboard interactivity as the protocol has them (KDE Plasma, Sway, Hyprland, cosmic-comp). The compositor picks the output, and a size along an edge is the compositor's, configured anew as the output changes (a resolution change gives the panel the new width). When the output goes (a monitor unplugged or turned off), the compositor takes the layer away: KompozR opens the window again on the output the compositor picks next, or as soon as one comes back, its content kept; it is never closed by it (no `on_close_request`). Where the compositor has no layer-shell (GNOME) the window opens as a plain undecorated window of its own size: it cannot reserve space, keep in front or take an edge, but it does not crash.
- X11: an undecorated dock window on an edge, whether or not it reserves space (with `_NET_WM_STRUT_PARTIAL` where it does); a corner, `Center` or `Fill` one is an undecorated utility window. `Top` and `Overlay` are both above the others, `Background` and `Bottom` both below. It is on the primary monitor (RandR), placed against the whole monitor rather than the work area, so it overlaps a desktop's own panel on the same edge; it follows the screen changing, its size asked anew (its window state's) and the desktop's scale (`Xft.dpi`: its margin and size are dp). On an edge between two monitors (the right edge of the left one) it reserves nothing: EWMH's struts are counted from the screen's edge, so one there would take the neighbouring monitor too (docs/limits.md).
- Windows: a `WS_EX_TOOLWINDOW` window, out of the taskbar and Alt+Tab; an AppBar (`SHAppBarMessage`) where it reserves space, so the work area shrinks and a maximized window stops at the panel's edge; it tells the shell as it is activated and moved, and gives its room back as it goes. `Background` and `Bottom` both sit at `HWND_BOTTOM`; `Overlay` is only topmost. A reserving `Top` panel goes behind a full-screen app while one is up; one that doesn't reserve stays above it. A layer that took the keyboard gives the foreground back as it closes to the window it took it from; a `None` layer is never activated, by a click or by Windows. The primary monitor.
- macOS: a borderless window at a window level on every space: `Top` above the app windows but below the Dock and the menu bar, `Overlay` above them; `Fill` is the screen's visible area. It reserves no space: macOS has no way for a window to keep the others away from an edge, so `reserve_space` has no effect there.

`examples/layer-panel` is a panel and a launcher whose anchor, level, keyboard, reserve and margin are set from the environment (its README says how to try each case on each platform).

## The mouse's settings

A double click, a drag's start and the text cursor's blink follow the system's settings, as its own apps do: the double tap's timeout (`LocalViewConfiguration.current.doubleTapTimeoutMillis`, what `combinedClickable`'s `onDoubleClick` and `detectTapGestures`' `onDoubleTap` wait for) is the system's double click time, the touch slop its drag threshold. Windows reads `GetDoubleClickTime`, the drag rectangle and the caret's blink; macOS `NSEvent.doubleClickInterval`; Android its ViewConfiguration. On Linux each desktop's own place is read and followed as it changes: on KDE Plasma kdeglobals' `[KDE]` group (`DoubleClickInterval`, `StartDragDist`, `CursorBlinkRate`, as Qt's KDE theme reads them, its defaults for a key not set), on GNOME and the GTK desktops GSettings' `org.gnome.desktop.peripherals.mouse` (`double-click`, `drag-threshold`) and `org.gnome.desktop.interface` (`cursor-blink`, `cursor-blink-time`) through the settings portal, and on X11 the XSETTINGS manager's `Net/DoubleClickTime`, `Net/DoubleClickDistance`, `Net/DndDragThreshold`, `Net/CursorBlink` and `Net/CursorBlinkTime` first, as GTK reads them. Where none says, the double click time is 400 ms, GTK's, GNOME's, Qt's and KDE's default (Compose for Desktop keeps Android's 300 ms whatever the system says); one under 100 ms, lower than any desktop's setting goes (a value misread), is taken as none told, and one over 5 s is 5 s. The web has no system value: Compose's 300 ms.

Input events carry the window system's own time, as Compose's take an event's own (AWT's `MouseEvent.when`, Android's `eventTime`): on Linux the compositor's or the X server's. A touchpad's tap-to-click is held back by libinput (a tap's release is sent only once its tap-and-drag time is over, with the next tap's press right behind it); at the times the taps were made, a double tap is a double click.

A node can hide the pointer while it is over it: `Modifier.pointerHoverIcon(PointerIcon.Hidden)` (KompozR's own; Compose has no such icon), a full-screen video's controls hiding after a few idle seconds and the pointer with them, the default icon again on the next move. Only that node's area hides it, on that window: Wayland's `wl_pointer.set_cursor` without a surface (cursor-shape-v1 or not), an empty cursor of the window's own on X11 (not XFixes' hiding everywhere), `SetCursor(NULL)` on Windows, an empty `NSCursor` on macOS (not the counted `NSCursor.hide`), CSS's `cursor: none` on the web and `PointerIcon.TYPE_NULL` on Android.

## The app's identity

Each app has an id, reverse DNS (`com.example.notes`): Wayland's `app_id`, X11's `WM_CLASS`, Windows' AppUserModelID (the taskbar's grouping, notifications), the macOS log's subsystem; and the packages' names: the desktop entry with its `StartupWMClass`, macOS's bundle id, Android's application id, Flatpak's. Write it once in the app's `Cargo.toml`:

```toml
[package.metadata.kompoz]
name = "Notes"
id = "com.example.notes"
```

and give it to the app as the getting-started programs (part 1) do: `App::new("Hello").id(kompoz::app_id!())`. The macro reads that id at compile time (without one, the package's name), so the running app and its packages (part 13) say the same id, and the desktop finds the app's name and icon for its windows. At run time `FLATPAK_ID` (in a Flatpak's sandbox), then `KOMPOZ_APP_ID` (a launcher's or a test's), then the app's own id, then the program's name decide it; `kompoz::platform::system::app_id()` reads the result.

## KompozR libraries and their installers

Some KompozR libraries carry their own platform parts — mpv's player; the media engines of every platform
(`kompoz-media`: GStreamer, Media Foundation, AVFoundation, MediaCodec, the web's `<video>` and KompozR's own
player; `kompoz-media-exoplayer`: Media3's ExoPlayer on Android); the system's media controls (`kompoz-media-control`: MPRIS, System Media Transport Controls, Now
Playing); the media sessions of Android and the web (`kompoz-media-session`; Media3's session on Android,
`kompoz-media-session-media3`); HLS, DASH and Smooth Streaming (each
registering its format); the WebView's engines (`kompoz-webview`); FileKit's file dialogs (`kompoz-filekit`); the
previews the app's entry runs instead of the app (`kompoz-preview`); Ktor's HTTP client over each platform's own
(`kompoz-http`); the app updating itself (`kompoz-updater`); the OpenGL ES 3 / WebGL 2 GPU backend (`kompoz-gpu-gles`);
a window's own frame (`kompoz-window-frame`); and the system services (the secret store, the authentication prompt,
the haptics engine, the camera, …: the next section) —
and install them as the platform starts (on Android also registering their natives as the app's library loads). The core platform names none
of them, and an app without them builds none of them: a library is in the program only if the app depends on it. A library registers itself
by being in the program, and every platform runs each library's installers at the same points, in a fixed order (by
the library's rank, then its name), each once.

An app on the umbrella `kompoz` crate writes nothing: the umbrella links the libraries whose features the app enables
(Part 1, "Features"). An app that depends
on the crates directly links the libraries it added once, in `main.rs` (or its Android library's `lib.rs`), by name —
a library the program never names wouldn't be linked, and its installers wouldn't run:

```rust
kompoz_platform::link_libraries!(kompoz_mpv, kompoz_media, kompoz_media_session, kompoz_webview, kompoz_filekit);
```

A library's other halves come with it the same way. On Android it has a Gradle module of its own beside its crate
(`kompoz-media/android` is `:kompoz-media`, `kompoz-media-session/android` `:kompoz-media-session`, with its
manifest's playback service and permissions, `kompoz-media-session-media3/android` `:kompoz-media-session-media3`; `kompoz-webview/android` is `:kompoz-webview`, `kompoz-filekit/android` `:kompoz-filekit`, with FileKit's dialog activity; the app's
settings.gradle.kts finds each crate's folder through `cargo metadata`, as `kompoz new --android` writes it). On
the web it has a JavaScript module of its own, named in its manifest:

```toml
[package.metadata.kompoz.web]
module = "src/web/media.js"            # a part of the page's glue: its `imports(glue)`
files = ["src/web/decoder-worker.js"]  # served beside it
```

`kompoz web build` (and `package web`) walks the app's dependencies for such libraries, puts each module beside
the page as `<crate>.js` and lists them in `libraries.js`, which the page loads after the platform's own part; the
module's imports are those its crate's Rust declares, and what it tells the app comes back as records of its own kind
(`kompoz_platform::backend::web::on_record`).

Where a program can't be linked that way (a static library handed to another linker) or in a test, register one
explicitly: `App::new("Player").library(my_library::KOMPOZ_LIBRARY)`. A library's own crate writes `library!` once at its
root, with the hooks it needs (`kompoz_platform_sys::library`: `on_register` once per process, `on_jni_load` on
Android, `on_start` and `on_stop` per platform start, `on_info` for its line in `KOMPOZ_INFO=1`'s block,
as the media library names its engine); `KOMPOZ_LOG_LIBRARIES=1` logs the libraries a platform starts.
What a library's backend needs of the core beyond kompoz-platform-sys's FFI helpers (the shared `dl` loader, JNI, the
HTTP client …) is the documented `kompoz_platform::backend` module: the display's peak and HDR headroom, the active
media kompoz-pip's picture-in-picture controls show, the web page's records and turns, its picked files and downloads,
the app entry's hook (`set_entry_hook`: what kompoz-preview runs instead of the app), the hosts' lifecycle
(`on_lifecycle_changed`), the provider of a permission a desktop asks for itself (`set_permission_provider`: the
camera's, the notifications'), an icon drawn into pixels (`paint_image`) and a menu's items as the platforms show them
(`menu_item`; on Linux `backend::linux::dbusmenu`, which the window menus share), on Windows the platform's helper
window, whose messages a library hooks (`backend::windows`), and its popup menu (`windows_popup_menu`: a tray icon's),
and on macOS what the Notification Center and the status bar's items need (`backend::macos`: the app's bundle, an
image of several sizes, a menu's item, the primary screen's height). The host's own window is
`PlatformCallbacks::native_window` (and, for the desktop portal, `portal_parent_window`); a library's Android code
reaches the app through the core module's public `KompozRuntime.applicationContext` and `KompozRuntime.activity`
(`KompozActivity.kompozView()` its view), and hears the intents that open the app through
`KompozRuntime.addOpenedHandler` (a notification clicked).

Each Android part has one Kotlin package: the core's (`KompozRuntime`, `KompozActivity`, `KompozService`, …) is
`dev.kompozr`, a library's is `dev.kompozr.<library>` (`dev.kompozr.webview.KompozWebView`,
`dev.kompozr.filekit.KompozFiles`, `dev.kompozr.media.exoplayer.KompozMediaPlayer`), with a dot for each word of a crate's name
(`kompoz-storage-volumes`: `dev.kompozr.storage.volumes`, `kompoz-media-dash`: `dev.kompozr.media.dash`). Its Gradle
module's `namespace` is that package; `cargo xtask android-packages --check` checks both, and that every class the
Rust side names (`find_class`, a JNI signature's `Ldev/kompozr/…;`, a `Java_dev_kompozr_…` symbol) is there.

The WebView, the file dialogs and the previews are such libraries, none of them in the core:

- The WebView's engines are kompoz-webview's, set by its start hook as the platform starts: WPE WebKit on Linux
  (`kompoz_webview::linux`), WebView2, WKWebView, Android's WebView and the web's `<iframe>` inside the crate, and
  what they share in `kompoz_webview::engine`. Its Android class is `dev.kompozr.webview.KompozWebView`, in
  `crates/libs/kompoz-webview/android` (`:kompoz-webview`). The parts of a native view left to show round what the app
  draws over it are `kompoz_ui::platform::visible_parts` (also `kompoz_webview::engine::visible_parts`).
- The file dialogs are kompoz-filekit's: their request and types in `kompoz_filekit::file_dialog` (`FileDialogRequest`,
  `FileKitType` and its kind, those two also at the crate's root; with the umbrella `kompoz::ui::file_dialog` too), the
  desktops' dialogs in `kompoz_filekit::{linux, windows, macos}`, and on Android `dev.kompozr.filekit.KompozFiles` and its
  dialog activity in `crates/libs/kompoz-filekit/android` (`:kompoz-filekit`). The dialogs a UI thread shows are a
  `kompoz_filekit::FileDialogs`, the platform's unless `set_file_dialogs` sets others: a test answers the dialogs by
  giving its own (`set_file_dialogs(Some(…))`). In Kotlin `FileKitType` is `dev.kompozr.filekit.FileKitType`.
- The previews are kompoz-preview's: `kompoz_preview::render` (`KOMPOZ_PREVIEW`), run in place of the app through
  `backend::set_entry_hook`.

### The system services as KompozR libraries

The system services are KompozR libraries too, each carrying its platforms' parts and each with its section in this
part. Each is a feature of the umbrella named as the crate without `kompoz-` (`secrets`, `haptics`, `open-with`, …;
part 1), at the umbrella's path of the same name (`kompoz::secrets`, `kompoz::haptics`, `kompoz::open_with`, …). On
Android those with a side of their own have a Gradle module beside their crate (`crates/libs/<crate>/android`, the
module `:<crate>`), whose manifest declares what the library needs, merged into the app's: the app's manifest
declares none of it.

| Library | What it is | On Android |
|---|---|---|
| `kompoz-secrets` | the secret store: the Secret Service, the keychain, the Credential Manager, the Android Keystore | `:kompoz-secrets` |
| `kompoz-authentication` | the authentication prompt: polkit, Windows Hello, LocalAuthentication, BiometricPrompt | `:kompoz-authentication`, `USE_BIOMETRIC` |
| `kompoz-privileged` | a helper of the app's run as root through polkit (Linux) | — |
| `kompoz-folder-watch` | folders watched: inotify, ReadDirectoryChangesW, FSEvents | — (inotify) |
| `kompoz-storage-volumes` | storage volumes, their mounting, unmounting and ejecting | `:kompoz-storage-volumes` |
| `kompoz-trash` | the trash: files moved to it, listed, restored, deleted for good | `:kompoz-trash` (MediaStore's trash) |
| `kompoz-recent-files` | the system's list of recently used files | — (the app's own list) |
| `kompoz-file-permissions` | files' modes and owners | — |
| `kompoz-file-links` | symbolic links, Windows' junctions and `.lnk` shortcuts | — |
| `kompoz-thumbnails` | the shared thumbnail cache (freedesktop.org's on Linux) | — |
| `kompoz-icon-theme` | the desktop's icon theme, a file type's icon | — |
| `kompoz-open-with` | "Open with": the apps that open a file, the system's chooser, "make default" | `:kompoz-open-with` |
| `kompoz-share` | the system's share sheet (Android, Windows, macOS) | `:kompoz-share` |
| `kompoz-content-picker` | the app answering other apps' `GET_CONTENT` and `OPEN_DOCUMENT` (Android) | `:kompoz-content-picker` |
| `kompoz-pdf` | PDF pages: `PdfRenderer`, PDFium or Poppler on the desktops | `:kompoz-pdf` |
| `kompoz-haptics` | the haptics engine: Android's vibrator, the web's Vibration API, feedbackd, a Force Touch trackpad | `:kompoz-haptics`, `VIBRATE` |
| `kompoz-camera` | the cameras (which `kompoz-qr` uses): Camera2, V4L2, Media Foundation, AVFoundation | `:kompoz-camera`, `CAMERA` |
| `kompoz-audio` | sound played as it is written, the output devices: PulseAudio or PipeWire, WASAPI, Core Audio, AAudio, the web's AudioContext | `:kompoz-audio` |
| `kompoz-wake-lock` | the device kept awake for a long job | `:kompoz-wake-lock`, `WAKE_LOCK` |
| `kompoz-single-instance` | how a desktop app's launches find each other | — |
| `kompoz-notifications` | the app's notifications and long jobs | `:kompoz-notifications`, `POST_NOTIFICATIONS`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC` |
| `kompoz-tray` | the desktops' tray icons, `Tray` and `rememberTrayState`, with their notifications (through `kompoz-notifications`) | — (none there) |
| `kompoz-pip` | the activity's picture-in-picture | `:kompoz-pip` |
| `kompoz-datastore` | settings and data, Jetpack DataStore | — |
| `kompoz-intent` | another app's activity started by an intent, or resolved | `:kompoz-intent` |
| `kompoz-broadcast` | Android's broadcast receivers (on `kompoz-intent`) | `:kompoz-broadcast` |
| `kompoz-shortcuts` | a shortcut to one of the app's places pinned on the home screen or the desktop | `:kompoz-shortcuts` |
| `kompoz-installer` | an APK installed through Android's `PackageInstaller` | `:kompoz-installer`, `REQUEST_INSTALL_PACKAGES` |
| `kompoz-apk` | an APK's details read on Android | `:kompoz-apk` |
| `kompoz-wallpaper-color-scheme` | the wallpaper's own colours, which Material 3's wallpaper colour schemes read | `:kompoz-wallpaper-color-scheme` |
| `kompoz-wallpaper` | "Set as wallpaper" | `:kompoz-wallpaper`, `SET_WALLPAPER` |
| `kompoz-file-manager-service` | the app as the desktop's file manager (`org.freedesktop.FileManager1`) | — |
| `kompoz-terminal` | "Open terminal here" | — |

The umbrella links those the app enables; an app on the crates links those it added:

```rust
kompoz_platform::link_libraries!(kompoz_haptics, kompoz_camera, kompoz_single_instance);
```

With the umbrella, some of these services are reached under `kompoz::ui` too: `kompoz::ui::secret_store`,
`kompoz::ui::authentication`, `kompoz::ui::camera`, `kompoz::ui::folder_watch`, `kompoz::ui::haptics`,
`kompoz::ui::notifications`, `kompoz::ui::storage_volumes`, and in `kompoz::ui::window` the tray's (`Tray`,
`TrayState`, `remember_tray_state`, `is_tray_supported`, …) and a notification's (`Notification`, `NotificationType`,
`remember_notification`).

A test gives a library's backend its own fake in place of the platform's: `set_secret_backend` (with
`MemorySecretBackend`), `set_authentication_backend`, `set_privileged_backend`, `set_folder_watch_backend`,
`set_storage_volumes_backend`, `set_trash_backend`, `set_recent_files_backend`, `set_open_with_backend`,
`set_share_backend`, `set_content_picker_backend`, `set_pdf_backend`, `set_haptics_backend`, `set_camera_backend`,
`set_audio_devices_backend` and `set_output_backend` (kompoz-audio's), `set_wake_lock_backend`,
`set_notifications_backend`, `set_tray_backend`, `set_activities_backend` (kompoz-intent's),
`set_broadcast_receivers_backend`, `set_shortcuts_backend`, `set_package_installer_backend`, `set_apk_backend`,
`set_wallpaper_backend`, `set_file_manager_service_backend`, `set_terminal_backend`; kompoz-thumbnails takes a cache
of the test's own (`set_thumbnail_cache`).

The tray has no Android or web side: there `isTraySupported()` is `false` and a `Tray` shows nothing. Its backends are
the library's own (the StatusNotifierItem and its watcher on Linux, the notification area on Windows, the status bar's
items on macOS); on the headless platform it records what it was given (`kompoz::tray::RecordingTray`), and
`kompoz::tray::trays()` lists the tray icons composed. It draws its icon and menus with what the core's
`kompoz_platform::backend` gives (above), and a tray icon keeps the app running without a window through kompoz-ui's
`WindowRegistry::hold_keep_alive`. The window menus exported over D-Bus for the global menu are the core's; the
Notification Center on macOS, one delegate for the process that the tray icons' notifications share, is
kompoz-notifications'.

The wallpaper's own colours (`kompoz-wallpaper-color-scheme`) are Android's WallpaperManager's, the Linux desktops'
wallpaper's (KDE Plasma's config, the GNOME family's settings, Cinnamon's, MATE's and Xfce's, and Yurt's: the palette
its Kilim writes in `~/.config/yurt/kilim-palet.toml`, no picture decoded; see "The desktop's own settings" above) and
Windows' (each monitor's), followed as they change. The core keeps `LocalWallpaperTonalPalette`, which the library
sets (`kompoz_ui::platform::set_wallpaper_tonal_palette`); without the library it stays `None` and Material 3's
`wallpaperLightColorScheme()` / `wallpaperDarkColorScheme()` fall back to the accent's schemes
(`dynamicLightColorScheme()` / `dynamicDarkColorScheme()`), and to its baseline where the system has no accent
either — as they do while the wallpaper's picture is missing or unreadable (the library logs that once per picture).

Picture-in-picture (`kompoz-pip`) is Android's system window, the desktops' small window with KompozR's controls and
the browser's Document Picture-in-Picture. The library enables kompoz-platform's `picture-in-picture` feature, so an
app without it builds none of the desktops' picture-in-picture, and there `enterPictureInPictureMode` returns `false`
and `maxNumPictureInPictureActions` is 0. It gives the core its backend as it starts
(`kompoz_platform::set_pip_backend`: its controls, Android's and the browser's calls).

The core keeps what its own components and the app's structure need: `LocalHapticFeedback` (the system's feedback a
long press or a text handle asks for), the run-time permissions, secure windows, whether a device has a camera (the
media query's), the single instance's wish and the launches a running app hears (Android's new intents, a macOS
bundle opened again), the system's own colours that `dynamicColorScheme` reads (Android 12's, the accent colour: a part
of the system's appearance, as the dark theme is), `LocalWallpaperTonalPalette`, and the activity's picture-in-picture
API (kompoz-lifecycle's: what the app calls; `kompoz-pip` does it).

## A single instance

An app that should run once — an editor, a player, an app opened by links — asks for it as it starts: `App::new("Editor").single_instance(true)`, or `application(singleInstance = true)` in Kotlin's syntax. Launched again while it runs, the new process hands its command line, the directory it was started in and its activation token to the running one and ends (exit code 0) before it opens a window. The running app brings its window to the front (the launch's token makes that allowed: Wayland's xdg-activation, X11's startup notification, Windows' `AllowSetForegroundWindow`), opens an address among the arguments as a deep link (part 8), and gives the launch to its `SecondInstanceHandler`s: `args` (the program first), `cwd`, `activationToken`.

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

The app is known by its id (above): one instance per user and session. On Linux the id is a name on the session bus, with the desktop's `org.freedesktop.Application` interface (so a desktop entry with `DBusActivatable` can activate it too), else an abstract Unix socket; on Windows a named mutex and a named pipe of the session; on macOS a Unix socket in the user's temporary directory, and the system's own: a bundle opened again (its Dock icon, the Finder, `open`) or with URLs comes to the running app as a later launch, whether or not it asked. Android keeps one activity (the manifest's `launchMode`, `singleTask` or `singleTop`): each new intent is a later launch, its VIEW data among the arguments. The web has none, each tab an app of its own. On the headless platform (`KOMPOZ_HEADLESS=1`) each run is its own, unless `KOMPOZ_HEADLESS_SINGLE_INSTANCE=<group>` names a group: the headless runs of that group are then a single instance among themselves, a later one handing its launch to the first as above, so a test can check the handover (part 12). They claim `<app id>.headless.<group>`, not the id: a test's run never hands its command line to the app the user has running, nor to another group's runs. See [the limits](../../limits.md).

## Choosing the GPU backend on Windows

KompozR's renderer draws with Vulkan or with Direct3D 11 on Windows, the same pictures either way. An app chooses as it starts: `application(gpuBackend = GpuBackend.Direct3D11)` in Kotlin's syntax, or `App::new("Tool").gpu_backend(GpuBackend::Direct3D11, GpuFallback::Auto)` in Rust. The choices:

- `GpuBackend.Auto` (the default): Vulkan where a GPU has a Vulkan driver; else Direct3D 11 on the GPU, or on WARP (Windows' own renderer on the CPU) where there is none that does Direct3D 11 (feature level 11_0 or later; 10_x hardware draws on WARP); then Vulkan on lavapipe where the app ships it.
- `GpuBackend.Vulkan`: Vulkan (the GPU's driver, else the shipped lavapipe).
- `GpuBackend.Direct3D11`: Direct3D 11 (the GPU, else WARP).
- `GpuBackend.Software`: on the CPU: WARP, then lavapipe.

`gpuFallback` says what happens when the chosen backend can't be had: `GpuFallback.Auto` (the default) tries `Auto`'s order next, so the app runs and its log says what drew; `GpuFallback.Fail` doesn't start the app (an error is shown, as when there is no GPU at all). On the other platforms there is one API (Vulkan on Linux and Android, Metal on Apple's systems, WebGPU on the web): a choice it hasn't is never tried: it is `Auto` there, or no start with `Fail`, the log saying why. Which GPU draws where there are two (`App::gpu_priority`, `KOMPOZ_GPU_PRIORITY=auto|integrated|discrete`: the screen's, an integrated one, a discrete one) is its own choice, the same with either backend.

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

`activeGpuName()` (`active_gpu_name()`) names what draws, "Direct3D 11 · AMD Radeon RX 6600, feature level 11_1"; `active_gpu()` gives the API and the device's name as values. The log says it too as the window opens: `kompoz: renderer: KompozR on d3d11 (…)`.

A package can be built for one backend: `kompoz windows-dist --gpu-backend d3d11` (or `vulkan`, `software`, `auto`) builds the program with that choice, which then wins over the app's own. A Direct3D 11 package ships no software Vulkan (no lavapipe, no `vulkan-1.dll`): Direct3D 11 and WARP are part of Windows. The environment overrides both, for users and for debugging: `KOMPOZ_GPU=vulkan`, `d3d11`, `software` or `auto` (a backend named there is the only one tried), `KOMPOZ_GPU_SOFTWARE=1` (on the CPU: WARP for Direct3D 11, lavapipe for Vulkan), `KOMPOZ_GPU_DEVICE=<part of a name>` (which GPU), `KOMPOZ_GPU_VALIDATION=1` (Direct3D's debug layer, where Windows' optional Graphics Tools are installed). KompozR passes over drivers it knows draw wrongly (none are listed yet; `KOMPOZ_GPU_BLOCK=<part of a name>` tries that path).

On Direct3D 11 the app gets everything it gets on Vulkan: paths, clips, layers, effects and shadows, text and colour glyphs, images in their colour spaces, video frames shared with Windows' decoders without a copy (NV12, P010), HDR windows (HDR10 and scRGB while Windows' HDR is on), DirectComposition under native video layers, reading pixels back. A device Windows removes (a driver's reset, update or crash) is made again, and the window drawn again on it. See [the limits](../../limits.md).

## OpenGL ES 3 and WebGL 2 for old hardware

An app that must run where Vulkan or WebGPU can't be had — a GPU without a Vulkan driver, or with one KompozR passes over; a browser without WebGPU (Safari before 26, WebKit on Linux) — adds the `gles` library: `kompoz = { …, features = ["gles"] }` (an app on the crates directly adds `kompoz-gpu-gles` and names it once: `kompoz_platform::link_libraries!(kompoz_gpu_gles);`). It draws through OpenGL ES 3.0 (EGL on Linux — Wayland, X11 — and Android) and WebGL 2 on the web, with the same shaders as the other backends (their GLSL ES, generated from the same sources), the same pictures. An app without it carries none of it: neither the backend nor the shaders' GLSL ES.

With it, the platform's automatic order takes it after its own backends: on Linux Vulkan on a GPU, then OpenGL ES on a GPU, then Vulkan on the CPU (lavapipe), then OpenGL ES on the CPU (llvmpipe: where there is no Vulkan driver at all); on Android Vulkan, then OpenGL ES; on the web WebGPU, then WebGL 2; headless runs (tests, shots) keep the native backend first, so their pictures stay lavapipe's. The app can choose it too: `GpuBackend.Gles` (`GpuBackend::Gles`), with the fallback as above; `KOMPOZ_GPU=gles` overrides both. There is no desktop OpenGL, and nothing on Windows or Apple's systems (the library registers nothing there).

It has less than the other backends: no HDR windows, no video frames shared with the decoders without a copy (they are uploaded; the web copies a `<video>`'s frames), no GPU timing, pipelines compiled from source as the app runs (none kept between runs), 16-bit video planes only where the driver has `EXT_texture_norm16`. See [the limits](../../limits.md).

## The clipboard

`LocalClipboard` is the system's clipboard; reading and writing it suspend, as in Compose, so they run in a coroutine. Text, HTML, images and files go through each platform's formats.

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

### Copying in the background and with no window open

`LocalClipboard` needs no window: `application { }`'s own composition has it too, so an app with only a tray icon,
or one in the background, copies as one in front does — from a global shortcut, say, or as text arrives from
elsewhere. Each platform serves what was copied until another copy replaces it, whether a window is open or not:
Windows through the app's hidden helper window, macOS through the pasteboard, X11 through a hidden window of the
clipboard's own (it owns the selection while the app lives). On Wayland the app copies through ext-data-control or
wlr-data-control wherever the compositor has one (KDE Plasma, Sway, Hyprland and other wlroots compositors), focused
or not: that needs no keyboard focus, no input's serial and no surface, so it is used even when a window has the
focus (one way that doesn't depend on where the focus is or how old the last input is). Without data-control (GNOME's
Mutter, Weston) the copy goes through wl_data_device, which the compositor takes only from the app whose window has
the keyboard; one made without it is logged as likely refused.

Files (`ClipEntry.withFiles`) are offered on Linux as a `text/uri-list` (RFC 2483: percent-encoded `file://` URIs, a
line each, ended by CRLF), as `x-special/gnome-copied-files` (`copy`, then a URI a line: what Nautilus and GTK's apps
paste) and, when the entry has no text of its own, as their paths in text (a terminal's or an editor's paste). An
entry whose `ClipMetadata` is sensitive (`withSensitive(true)`: a password) is also offered as
`x-kde-passwordManagerHint` holding `secret`, on Wayland and X11 alike, focused or not: KDE's Klipper and the clipboard
histories that read the same hint (cliphist on wlroots, for one) leave it out; GNOME keeps no history of its own to
honour it. Windows marks it with `ExcludeClipboardContentFromMonitorProcessing`, macOS with
`org.nspasteboard.ConcealedType`.

A file manager's "Cut" is the same entry marked: `entry.withCut(true)` says the files are to be moved where they are
pasted, `entry.isCut` reads the mark back, the app's own or another app's (an entry is copied, `false`, unless marked).
On Linux the mark is GNOME's `cut` as the first line of `x-special/gnome-copied-files` and KDE's
`application/x-kde-cutselection` holding `1` (what Dolphin writes and reads); Windows writes the Explorer's
`Preferred DropEffect` (a move, `DROPEFFECT_MOVE`, for cut files; copy and link for copied ones) and reads the same
from another app's files. macOS and Android have no system mark for cut files (Finder decides a move when the user
pastes, with ⌥⌘V): there no mark reaches the system's clipboard, and the files are pasted as copied.

### Following the clipboard

`ClipboardChangedEffect` runs its block each time the clipboard changes — another app copied, or this one — while it is composed (KompozR's: Compose has none; Android's `OnPrimaryClipChangedListener` as a composable). `Clipboard`'s `addPrimaryClipChangedListener` and `removePrimaryClipChangedListener` are the same without a composable. The platform is told to follow the clipboard only while someone listens. What it can tell is `watchSupport()`, read from the platform as the content composes:

- `InBackground`: every change, the app in the background too — X11 (XFixes), Wayland with ext-data-control or wlr-data-control (KDE, wlroots compositors; not GNOME's), Windows (`AddClipboardFormatListener`), macOS (the pasteboard's change count read twice a second while someone listens: macOS tells no one), the headless platform;
- `WhileFocused`: only while the app has the keyboard's focus — Wayland without data-control (the selection is told to the focused client alone), Android 10 and later (the system tells only the app in the foreground, or the input method);
- `Unsupported`: never — the web (no event exists, and reading the clipboard without a gesture asks the user's permission).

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

## The system's own context menu

`Modifier.platformContextMenu` (KompozR's own; Compose has none) opens the platform's own context menu for a part
of the app — a file's row, a picture — where the platform opens its menus: a secondary click (the mouse's right
button), a long press of a finger or a stylus, the Menu key or Shift+F10 while the part or something in it has the
focus. Its items are Compose Desktop's menu items, built in a `MenuScope` as a tray icon's are: `Item`,
`CheckboxItem`, `RadioButtonItem`, `Separator` and `Menu` (a submenu), with icons, enabled states and checks. Each
platform shows them its own way:

- Windows: a popup menu (`TrackPopupMenuEx`) at the pointer, in the app's light or dark theme, with submenus,
  checks, disabled items, icons and shortcuts' texts;
- macOS: an `NSMenu` popped up at the pointer in the window;
- Android: the floating toolbar (a floating `ActionMode`) over the place, its items in the row while there is room
  and the others behind its overflow button (`placement = MenuItemPlacement.Overflow` puts one there at once);
  touching elsewhere or pressing back closes it.

Where the platform has no menu of its own — Linux, the web — `fallback` is called with the place the menu was asked
for, in the part's coordinates (the pointer, or the part's bottom left for the keys), and the app shows its own: a
`DropdownMenu`, say. An item picked runs its click, on the UI thread, after the menu closed.

Menus nest: a folder's background can have one and each file in it its own, and the innermost under the pointer
opens — the file's on a file, the folder's beside them; the keys open the focused part's nearest. A click inside a
part doesn't stop its menu (a click takes only the primary button, and a finger's press still opens the menu once
held); a long click inside it (`combinedClickable(onLongClick = …)`) takes the long press, as in Compose, leaving
the menu the secondary click.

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

Without the modifier, `LocalPlatformContextMenu.current.show(anchor, items, onDismiss)` shows a menu of `MenuItem`s
(`menuItems { … }` builds them in a `MenuScope`) at an anchor in the window's pixels, and says whether the platform
showed it. `PlatformContextMenuRepresentation(fallback)` provided to `LocalContextMenuRepresentation` shows every
`ContextMenuArea`'s menu as the platform's own, falling back to KompozR's drawn one where there is none.

A text's touch selection shows its toolbar the same way: on Android every enabled item of the text's context menu
goes into the floating toolbar — the app's own too, added with `appendTextContextMenuComponents` (Compose 1.8's),
separated by groups —, cut, copy, paste, select all and autofill labelled with the system's own strings. An item's
`leadingIcon` is drawn for the toolbar in its text color and shows beside the item's text in its overflow panel.
After the text's own items come other apps' text actions — Translate, a dictionary's: Android's `ACTION_PROCESS_TEXT`
activities, as in Compose's Android menus —, while `KompozFoundationFlags.isSmartSelectionEnabled` is on; one picked
runs on the selection, and in a text field the text it gives back takes the selection's place. Their keys are
`TextContextMenuKey.ProcessText`, for `filterTextContextMenuComponents` to leave them out. On the web the page's
toolbar keeps the five standard items; the app's items show in the right click's dropdown there.

## The app's own light or dark: the night mode

An app with a theme setting of its own — the system's, light, dark — tells KompozR its choice with
`setDefaultNightMode(mode)` (KompozR's own; Compose has none, and it works as AndroidX AppCompat's
`AppCompatDelegate.setDefaultNightMode` does on Android): `NightMode.FollowSystem` (the default), `NightMode.No`
(light) or `NightMode.Yes` (dark). From then on `isSystemInDarkTheme()` answers the app's choice (as Compose's does on
Android under AppCompat's night mode, the configuration's `uiMode` being the app's), so the app's theme picks its
scheme by it as before, and everything the platform draws for the app is light or dark with the app, not with the
system:

- Android: the app's night mode is its configuration's (from Android 12 `UiModeManager.setApplicationNightMode`,
  which the system keeps across launches so the app starts in it; on Android 10 and 11 the activity's), so the
  floating toolbar of the context menus and of the text selection, the system bars' icons and the activity's theme
  (a DayNight one) follow it;
- Windows: the window's frame (DWM's dark mode, the caption's colors) and the popup menus — context menus, the menu
  bar's, the tray icons', the system menu;
- macOS: the app's appearance (Aqua or Dark Aqua), so its windows, menus and panels;
- Linux on X11: the window's frame where the window manager draws it by the window's theme variant (GNOME's,
  Xfce's); the web: the page's `color-scheme` (what the browser draws light or dark) and the text toolbar;
- KompozR's own title bar and menu bar everywhere.

`PlatformContextMenu.contentColor` answers the color of the menus' texts in the app's form, so icons tinted with it
match the toolbar. The night mode is the app's (every window of it); set it from the app's setting as it changes,
in an effect — the theme isn't guessed from `MaterialTheme`'s colors, which can't tell "dark because the system is"
from "dark by choice".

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

## Drag and drop

`Modifier.dragAndDropSource` and `Modifier.dragAndDropTarget` are Compose's, between apps too: text, files and images dragged in from the system's file manager or browser, and out of the app, on Wayland, X11 (XDND), Windows (OLE), macOS, Android and the web. `contentReceiver` takes what is dropped or pasted into a text field.

A source gives what its drag carries as the drag starts; a target says, as each drag starts, whether it wants it (here: one that may carry text), and takes what is dropped on it. `event.dragData()` reads it as Compose for desktop does: the basket below takes the fruits and text dropped from another app alike.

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

A source and a clickable can share a node, as in Compose: the mouse's clicks, double clicks and long clicks are the clickable's whichever comes first in the chain, and only a drag past the touch slop starts a drag. A finger's press goes to the inner of the two, which consumes it (Compose's clickable and the source's long-press detector both want it unconsumed): with the source first (`Modifier.dragAndDropSource { … }.combinedClickable(…)`) a finger clicks, double clicks and long clicks and the mouse drags; with the source last a finger's long press drags and its taps click nothing.

Remember a target (`remember { object : DragAndDropTarget { … } }`, as above): a new one given to `dragAndDropTarget` on a recomposition — one made where the modifier is, when a drag over it changes state that recomposes it, say — replaces the node of the old one, as in Compose, and the drag under way is no longer that node's: no drop, no end.

## File dialogs

FileKit's API (`kompoz-filekit`) opens the system's own dialogs: the XDG portal's file chooser on Linux (zenity's or kdialog's where there is no portal; `KOMPOZ_FILE_DIALOG=portal|zenity|kdialog` picks one), `IFileOpenDialog` on Windows, `NSOpenPanel`/`NSSavePanel` on macOS, the Storage Access Framework on Android, the browser's pickers on the web. A `PlatformFile` reads and writes what was chosen.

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

`rememberFileSaverLauncher`, `rememberDirectoryPickerLauncher`, several files at once (`FileKitMode.Multiple`) and images and videos (`FileKitType.ImageAndVideo`) are there as in FileKit.

### Copying, moving and renaming files

A `PlatformFile` — a path, or on Android a `content://` document the picker gave, a picked folder's children
included — is copied, moved and renamed the same way everywhere. `copyTo(destination) { copied, total -> }` copies
it into a folder (under its own name) or as another file on a worker thread, telling its progress on the coroutine's
thread as it goes (a folder with all it holds); `moveTo(destination)` moves it (a rename where it stays on the same
disk, else a copy and a delete) and `rename(newName)` renames it in its folder (a name taken throws an
`IOException`); each gives back the file where it is now. `source()` and `sink(append)` read and write it as a
stream instead of all of it in memory. On Android a document is opened by its file descriptor, and its provider
copies, moves or renames it itself where it can (`DocumentsContract.copyDocument`, `moveDocument`,
`renameDocument`); elsewhere the bytes are streamed. What is written, copied, moved, renamed or deleted at a path on
Android is told to the media scanner (`MediaScannerConnection.scanFile`), so that the gallery shows a picture as soon
as it is there; `FileKit.scanFiles(files)` tells it of files written otherwise (`FileKit.isMediaScannerAvailable()`:
Android's only, the desktops' galleries read their folders).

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

Rust's names: `copy_to_with_progress`, `move_to`, `move_to_with_progress`, `rename` (each `async`), `copy_to` (done
where it is called), `source()` (`std::io::Read`), `sink(append)` (`std::io::Write`, flushed as it is dropped),
`FileKit::scan_files`, `FileKit::is_media_scanner_available`.

## The authentication prompt and secure windows

`LocalAuthenticator` asks the user to prove it is them with what unlocks the device, in the system's own prompt: Android's `BiometricPrompt` (a fingerprint, a face, the PIN, pattern or password), Windows Hello, Touch ID or the password on macOS, polkit's on Linux; the web has none. `authenticate` suspends until the prompt is done and gives `Succeeded`, `Cancelled` or `Failed` with a reason; cancelling its coroutine takes the prompt away. `availability` says beforehand whether there is such a prompt (`isAvailable()`) and whether anything is enrolled (`NoneEnrolled`: no screen lock, no fingerprint). Its answer is the system's word to the app; it unlocks no key and decrypts nothing.

`Modifier.secureWindow()` keeps the window out of screenshots, screen recordings and shares, and its picture off Android's recents screen, while the layout is in the tree, as `keepScreenOn` holds: in a dialog or a popup too, and for the `Window`s a secure window opens. Android, Windows and macOS have it; Linux and the web don't let a window leave itself out of captures.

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

The prompt is the KompozR library `kompoz-authentication` (the umbrella has it as `kompoz::authentication`). On Android its Gradle module, `:kompoz-authentication`, declares the prompt's permission (the user isn't asked for it), merged into the app's manifest. An app that takes it out of its merged manifest gets `MissingPermission` from `availability` and `authenticate`, and the log names the permission:

```xml
<uses-permission android:name="android.permission.USE_BIOMETRIC" />
```

On Linux the prompt is the app's own polkit action, which its package installs. Write what the prompt says in the app's `Cargo.toml`, and `kompoz package linux` (part 13) adds the action; polkit reads it from `/usr/share/polkit-1/actions`, so a program run from its build folder has no prompt:

```toml
[package.metadata.kompoz]
authentication = "Authenticate to show your notes"
```

On Android, `rememberIsTopResumedActivity()` is false as soon as another app or the recents screen takes over, before the activity is paused: some systems take the recents picture late, and the UI can cover itself by then. In a split screen it is false while the other app has the focus, though the window is still seen: `LocalActivity.current?.isInMultiWindowMode` tells the two apart. `addOnTopResumedActivityChangedListener` is told at once, and `setRecentsScreenshotEnabled(false)` (Android 13) leaves the app out of the recents screen's pictures while screenshots still work. Off Android the activity is always the top one.

## The secret store

`SecretStore` keeps small secrets (a token, an API key, a key of the app's own encryption) in the system's secret store, under the app's id: the login keychain on macOS, the Credential Manager on Windows, the Secret Service on Linux (GNOME Keyring, KWallet, KeePassXC), and on Android a file of the app's sealed by a key the Android Keystore holds and never lets out. `set` and `setString` keep a secret as a key's (replacing what was there), `get` and `getString` read it back (null when nothing is kept), `delete` says whether there was one. They suspend while the system works, on a thread of KompozR's, and may show the system's own prompt: Linux's keyring unlocked with its password, macOS asking whether the program may use its keychain item. Cancelling the coroutine takes Linux's prompt away.

Each call gives a `Result`: in Kotlin `getOrThrow()`, `getOrNull()`, `isSuccess` and `exceptionOrNull()` read it; in Rust it is a `Result<_, SecretStoreError>` whose error says why: `Locked`, `UserCanceled`, `Unavailable` (no Secret Service running, the web), `TooLarge` (Windows keeps at most 2560 bytes a secret), `InvalidKey`, or `Platform` with the system's words. `SecretStore("dev.example.other")` is another service's secrets than the app's.

The values are kept as they are given: an app that wants its own encryption on top does it before `set`, with what it likes.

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

The web has no secret store: whatever a page keeps, any script of its origin reads, so `isSupported()` is false there and every call answers `Unavailable`; keep a web app's tokens in the server's session (an `HttpOnly` cookie). A Flatpak reaches the Secret Service with `--talk-name=org.freedesktop.secrets` in its manifest. A test sets a `MemorySecretBackend` (`setSecretBackend`) in place of the system's.

## Settings and data: DataStore

`kompoz-datastore` (the umbrella's feature `datastore`) is Jetpack DataStore: an app's small data kept in a file of its own (its settings, its state, a few structures), read as a flow and changed by transactions. Each change is a read-modify-write that runs alone: transactions wait for the ones before them, a transform gets the data as the last one left it, and what it gives is written atomically (a scratch file synced, then renamed over the file), off the UI thread on the coroutines' workers (`Dispatchers.IO`). A failed write leaves the data as it was. It is not a database: a store keeps one value, written whole each time; data that grows without bound or needs queries belongs elsewhere.

**Preferences DataStore** keeps typed keys and their values, with no schema: `booleanPreferencesKey`, `intPreferencesKey`, `longPreferencesKey`, `floatPreferencesKey`, `doublePreferencesKey`, `stringPreferencesKey`, `stringSetPreferencesKey` and `byteArrayPreferencesKey` make the keys; `preferencesDataStore("settings")` is the app's store of `settings.preferences_pb`, the same store every time it is asked for (in any composable or thread). `data` is a `Flow<Preferences>`: the data now, then each new value written; `prefs[KEY]` reads a key (null when it has no value, or one of another type). `edit { it[KEY] = value }` changes them (`it -= KEY` removes one, `it.clear()` all) and gives the preferences once they are on the disk; a transform that changes nothing writes nothing. `updateData { … }` is the general form: the whole value in, the new one out, and the transform may suspend.

In a composable, `data.collectAsState(initial)` is the pattern; DataStore has no composable API of its own, and needs none. The flow is the same each time `data` is read, so collecting it in the composable's body is right; a flow made from it there (`data.map { it[KEY] }`) is a new one at each recomposition, so `remember` it or read the key from the collected preferences, as below. For one value outside a composition, `data.first()` reads the data now.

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

**A typed DataStore** keeps one value of the app's own type: `DataStoreFactory.create(serializer, produceFile = { dataStoreFile("places.json") })`, or `dataStore("places.json", serializer)` for the app's singleton. Its `Serializer<T>` gives the value without a file (`defaultValue`) and reads and writes it (`readFrom`, `writeTo`). With the feature `datastore-serde`, `JsonSerializer` writes any serde type (`#[derive(Serialize, Deserialize)]`) as JSON; a field added later with `#[serde(default)]` reads the older files.

Bytes a serializer can't read are a `CorruptionException`: the store's reads and writes fail with it (the flow throws it; a `catch { }` on the flow takes it), unless the store has a `ReplaceFileCorruptionHandler { emptyPreferences() }`, whose data replaces the file's. `DataMigration`s (`shouldMigrate`, `migrate`, `cleanUp`) run before the first read gives its data, in order, their result written once. A failure throws, as Kotlin's: `edit`, `updateData` and the flow throw `IOException`, `CorruptionException` or `IllegalStateException`, their object the `DataStoreError` (`Io`, `Corruption`, `IllegalState`); in Rust `try_edit` and `try_update_data` give it as a `Result` instead.

**One store per file.** A second store active on a file makes its reads and writes fail (`IllegalStateException`, as DataStore's), so keep a store as a singleton: what `preferencesDataStore` and `dataStore` give. A store stays active until its last copy is dropped. **One process:** a store doesn't see another process's writes to its file (DataStore's `MultiProcessDataStoreFactory` isn't there); a desktop app that may be launched twice makes itself a single instance (`App::single_instance`, above).

The files are in `dataStoreDirectory()`: on Android the app's `filesDir/datastore`, DataStore's own folder, so a file androidx DataStore wrote is read as it is and the other way round (the preferences file is DataStore's protocol buffer, byte for byte); on Linux `$XDG_CONFIG_HOME/<app id>/datastore` (`~/.config/…`), on Windows `%APPDATA%\<app id>\datastore`, on macOS `~/Library/Application Support/<app id>/datastore`; on the web the page's `localStorage` (kept per origin, a few megabytes in all). `dataStoreFile(name)` and `preferencesDataStoreFile(name)` give a file there.

## Haptics

`LocalHapticFeedback` asks for the system's own feedback by its meaning, as in Compose. `LocalHapticEngine` goes further, as Apple's Core Haptics: `perform` gives ready-made effects (impacts from light to rigid, a selection, success, warning, error), and a `HapticPattern` is the app's own: taps (`HapticTransient`) and vibrations (`HapticContinuous`) with a time, an intensity (0 to 1) and a sharpness (from a dull thump, 0, to a crisp click, 1), and curves that move both over time. A pattern is checked as it is made; `HapticPattern::checked` gives what is wrong as an error, `HapticPattern(…)` throws it.

`rememberHapticPlayer` (or the engine's `prepare`) makes a pattern ready ahead, so that `start` has only to tell the system. A looping player starts again after the pattern's `durationMillis`; its `intensity` and `sharpness` can be changed while it plays. One thing is felt at a time: what starts stops the rest, and everything stops when the app is hidden.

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

`capabilities()` says what the device can do: whether there is a vibrator, whether it vibrates stronger and weaker, which of Android's primitives it has. On Android the taps are the vibrator's own primitives where it has them, vibrations follow their sharpness on Android 16 hardware that can, and everything else is made of amplitudes, or of on and off; the user's touch feedback setting decides whether any of it is felt. On the web a phone's browser switches the motor on and off (Chrome on Android), on Linux phones feedbackd vibrates, a Mac's trackpad performs the ready-made effects; elsewhere the calls do nothing and give `false`.

The engine is the KompozR library `kompoz-haptics` (the umbrella has it as `kompoz::haptics`); `LocalHapticFeedback`, the system's own feedback that the components ask for, stays the core's. On Android the library's Gradle module, `:kompoz-haptics`, declares the permission (a normal one: the user isn't asked), merged into the app's manifest. An app that takes it out of its merged manifest plays nothing, the log names the permission, and `capabilities().isPermissionMissing` is true:

```xml
<uses-permission android:name="android.permission.VIBRATE" />
```

## Sound played as it is written

`AudioTrack` is Android's streaming sound output: an app that makes or receives its sound itself (a synthesizer, a
call, a phone's media sound arriving over the network) writes raw PCM to it, and it plays what it is given in order.
`AudioFormat.Builder` says the samples (`setSampleRate`, `setChannelMask` with `CHANNEL_OUT_MONO`, `CHANNEL_OUT_STEREO`
and the others, `setEncoding`: 8-, 16-, 24- and 32-bit integers or floats), `AudioAttributes.Builder` what the sound is
(`setUsage`, `setContentType`, `FLAG_LOW_LATENCY`), and `AudioTrack.Builder` makes the track with a buffer
(`setBufferSizeInBytes`, at least `AudioTrack.getMinBufferSize(…)`) in `MODE_STREAM`.

`play` starts it, `write` (a `ByteArray`, a `ShortArray` or a `FloatArray`, with an offset and a size) puts samples in
its buffer — `WRITE_BLOCKING` waits for room, `WRITE_NON_BLOCKING` takes what fits and says how much —, `pause` holds
what is written, `flush` drops it, `stop` plays it out first, `release` closes the output. When the buffer runs dry the
output plays silence and goes on (`getUnderrunCount` counts the times); `getPlaybackHeadPosition` and `getTimestamp`
say which frame is being heard. A track can be used from any thread.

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

Each platform plays it on its own output: PulseAudio's (PipeWire's too) on Linux, loaded as the app runs, with the
stream named for the app or by `setStreamName` and its role from the attributes (`media.role`: video, music, game,
phone); WASAPI's shared mode on Windows, its stream category from the attributes and the session named; Core Audio's
default output on macOS; AAudio on Android, with the attributes' usage and content type and the performance mode
(low latency through MMAP where the device has it); an `AudioContext` on the web; on the headless platform a recorder
that pulls the samples in real time (`kompoz::audio::device::RecordingOutput`, which a test gives its own time with
`set_output_backend`). Without PulseAudio on Linux `build()` fails with `AudioTrackError.NoOutput`. The media engine's
own sound plays through the same outputs. `MODE_STATIC`, `ByteBuffer` writes, markers and loop points are not
there (see the limits).

The output is the KompozR library `kompoz-audio` (the umbrella's `audio` feature, `kompoz::audio`; `media` builds on
it). It needs no Android permission. Its output on each platform is tested on a real stream
(`crates/libs/kompoz-audio/tests/audio_device.rs`, skipped without an output unless `KOMPOZ_AUDIO_REQUIRED=1`; on
Linux it plays only to the null sink `KOMPOZ_AUDIO_SINK` names, never the desktop's speakers); on an
Android emulator `cargo xtask android audio-check --wav <file>` runs that test on AAudio and finds its tone in the
emulator's sound, written to the file by QEMU's wav driver (`QEMU_AUDIO_DRV=wav QEMU_WAV_PATH=<file>` set as the
emulator starts, without `-noaudio`).

### Output devices and hi-res output

`AudioManager` lists the outputs as Android names them: `getDevices(GET_DEVICES_OUTPUTS)` gives an `AudioDeviceInfo`
for each — its `id`, `productName`, `type` (`TYPE_BUILTIN_SPEAKER`, `TYPE_WIRED_HEADPHONES`, `TYPE_BLUETOOTH_A2DP`,
`TYPE_USB_DEVICE`, `TYPE_HDMI` …), `address`, `sampleRates`, `channelCounts` and `encodings` — the system's default
first (`isDefault`, KompozR's). An `AudioDeviceCallback` registered with `registerAudioDeviceCallback` is told the
outputs that come and go (headphones plugged in, a Bluetooth speaker, a USB DAC) on the UI thread, first all of them
as Android does, and KompozR's `onDefaultAudioDeviceChanged` as the default changes; `rememberAudioOutputDevices()` is
the list as a state, and `LocalAudioManager` the manager a composable reads. `AudioTrack.setPreferredDevice(device)`
sends a track to an output (`null`: the default, followed as it changes; `getRoutedDevice` says where it plays), and a
media player's `setPreferredAudioDevice` (Media3's name, on `MediaPlaybackState` and `AudioPlayer`) does the same for
its sound — a gapless playlist's next item and a crossfade's included, and a device chosen mid-playlist keeps the item
queued joined to the one playing.

Hi-res playback is Android 14's preferred mixer attributes: `setPreferredMixerAttributes(attributes, device,
AudioMixerAttributes)` with `USAGE_MEDIA` asks the device to run at a format — its rate and encoding (16, 24, 32-bit
integers or floats) — and, with `MIXER_BEHAVIOR_BIT_PERFECT`, to play the samples unchanged by any mixer;
`getSupportedMixerAttributes(device)` lists what it takes. A format with no rate set (KompozR's) means each stream's
own: every file plays at its rate, unresampled. `supports(AudioOutputFeature)` says, per platform, what an app can
offer (`DeviceList`, `DeviceSelection`, `DeviceChanges`, `NativeSampleRate`, `HighBitDepth`, `ExclusiveMode`,
`BitPerfect`, `OutputPicker`): a settings page shows a "bit-perfect" switch only where it means something.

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

On each platform:

- **Linux** (PulseAudio, PipeWire's pulse server): the sinks, their changes (the server's subscription) and the
  default; a track or a player sent to a sink by name (GStreamer's `pulsesink`, moved as the device changes). On
  PipeWire a stream asks for its own rate (`node.rate`): the graph runs at the file's rate where
  `default.clock.allowed-rates` has it (`NativeSampleRate`). PulseAudio and PipeWire's pulse server mix in floats:
  no exclusive or bit-perfect stream there.
- **Windows** (WASAPI): the active render endpoints, their notifications (`IMMNotificationClient`) and the default;
  a track sent to an endpoint by its id. The exclusive mode (`ExclusiveMode`, `BitPerfect`) opens the endpoint at the
  stream's rate and bit depth (16, 24 or 32-bit integers, the first it takes), Windows' mixer and volume out of the
  way: a 16 or 24-bit file's samples reach the DAC unchanged. Windows' Media Foundation player can't choose a device
  (its sound stays on the default: `isAudioDeviceRouted` false); KompozR's own engine, which plays what Media
  Foundation doesn't, can.
- **macOS** (Core Audio): the output devices (their UIDs), the device list's and the default's listeners; a track
  sent to a device by a HAL output unit, AVPlayer's sound by `audioOutputDeviceUniqueID`. A device rate asked for is
  set as the device's nominal rate while the track plays (the former one given back); the exclusive mode takes the
  device in hog mode and sets its physical format to the stream's integers: bit-perfect at the device's own volume.
- **Android**: AudioManager's own devices and callback (the `:kompoz-audio` Gradle module); AAudio's stream on the
  device chosen (`setDeviceId`), in the stream's encoding (24 and 32-bit from Android 12), exclusive (MMAP) where the
  device has it; `setPreferredMixerAttributes` (Android 14) for the mixer at the file's rate and bit-perfect playback
  to a USB DAC; ExoPlayer's `setPreferredAudioDevice`.
- **Web**: `enumerateDevices`' audio outputs and their `devicechange`; a track's or a media element's sound sent to
  one by `setSinkId` where the browser has it (Chromium-based browsers; Firefox for media elements); `selectAudioOutput`,
  the browser's own picker (`AudioManager.selectAudioOutput`, KompozR's: Firefox), which also gives the devices their
  names. The page's context runs at the browser's rate: no hi-res or bit-perfect output.

The devices' tests: `crates/libs/kompoz-audio/tests/audio_devices.rs` on a sound server of the test's own (a private
PipeWire with null sinks: `KOMPOZ_PRIVATE_PULSE=1`; never the user's default or rates), the unit tests with
`FakeAudioDevices`.

## QR codes and the camera

`kompoz-qr` draws QR codes as alexzhirkevich's qrose does (Compose has none of its own): `rememberQrCodePainter(data) { … }` is a `Painter` of the code, its options built as qrose builds them — `shapes { }` (the dark and light pixels, the eyes' balls and frames, the code's own outline), `colors { }` (solid, built, random and image brushes), `logo { }` (a painter in the middle, its padding cleared or left out), `background { }`, the error correction level (`Auto` raises it for a logo) and four eyes. KompozR adds a quiet zone around it (`quietZone`: that many light modules around the code; none by default, as qrose has none): the standard asks for 4, which a scanner needs where what is around the code isn't light.

`QrScanner(onResult, onCancel)` reads codes from the device's camera: it fills its space with the camera's picture under a viewfinder, reads each frame off the UI thread as it comes, and gives `onResult` each code read once while it stays in view. It asks for the camera's permission itself: at once where the user wasn't asked, after a no it says why with a button to ask again, after a no for good a button to the system's settings (and looks again when the app comes back); where there is no camera it says so. Its close button and the system's back call `onCancel`; the camera runs only while the app is in front. The encoder and the decoder are KompozR's own, in pure Rust, with no Play services or ML Kit: `decodeQrCode(bitmap)` reads a picture too.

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

The camera is `LocalCamera`'s (`isAvailable()`, `permission()`, `requestPermission()`, `start(request, sink)`): Camera2 on Android, AVFoundation on macOS, Media Foundation on Windows, V4L2 on Linux; the web and headless runs have none. The camera is the KompozR library `kompoz-camera` (the umbrella has it as `kompoz::camera`; `kompoz-qr` uses it). On Android its Gradle module, `:kompoz-camera`, declares the permission (a dangerous one: the scanner asks the user at run time) and that the app runs without a camera, merged into the app's manifest; on macOS its Info.plist says why it uses one (`NSCameraUsageDescription`): without it the system would end the app as it asked, so KompozR doesn't ask, the camera is unavailable and the log says why:

```xml
<uses-permission android:name="android.permission.CAMERA" />
<uses-feature android:name="android.hardware.camera.any" android:required="false" />
```

## The app's notifications and long jobs

`LocalNotificationManager` is the app's own notifications, as Android's `NotificationManager` (a tray icon's `sendNotification` is there too, for the desktops' tray). They are the KompozR library `kompoz-notifications` (`kompoz::notifications`, also reached as `kompoz::ui::notifications`), its Android module `:kompoz-notifications`. `notify(id, Notification(…))` shows one, or replaces the one shown under the same id in place (its text, its progress) without alerting again; `cancel(id)` takes it away. A `Notification` has, besides its title, text and type, up to a few buttons (`actions = listOf(NotificationAction(id, title))`), a `progress` (`NotificationProgress(progress, max = 100, indeterminate = false)`), a `channelId`, `ongoing` (the user can't swipe it away) and a `largeIcon` (an `ImageBitmap`: its own picture beside its text, as Android's `setLargeIcon`: a contact's photo, an album's cover). `createNotificationChannel(NotificationChannel(id, name, importance))` makes an Android channel (elsewhere a quiet channel's notifications are silent). `requestPermission()` asks the user (it suspends until they answer; `true` where they allowed it), `areNotificationsEnabled()` says whether they did.

What the user does with a notification comes to the `NotificationActionHandler` composed last, as a `NotificationActionEvent`: its notification's id and the button's `actionId` (empty, `isDefault()`, where the notification itself was clicked). Events that come while none is composed wait for one; they come from any thread the platform tells them on.

`startForegroundJob(id, notification, cancelTitle = …, serviceType = …) { … }` runs long work (a copy, an upload) on a thread of its own, shown by an ongoing notification with a Cancel button. In its lambda `setProgress(progress, max)`, `setIndeterminate()`, `setMessage(…)` and `setTitle(…)` update the notification (a few times a second at most), `isCancelled()` says whether the user (or the app: `job.cancel()`) cancelled it, and `sleep(ms)` waits, waking early when it is cancelled. The `ForegroundJob` it gives says its `state()` and `join()`s it (`Completed`, `Cancelled` or `Failed`: the lambda panicked); the notification is taken away as it ends.

`launchForegroundJob(id, notification, cancelTitle = …, serviceType = …) { … }` is the same long job as a coroutine of the UI thread's: its lambda suspends, waiting with `delay(ms)` (not `sleep`, which would hold the UI thread) and handing heavy work to `withBackground`, the UI going on meanwhile; the notification, the Cancel button, Android's foreground service and the `ForegroundJob` are as above. Cancelled, it stops at its next suspension, as a cancelled coroutine does. It is the way to a job whose progress is seen on the web, where the page has no thread to give a job (below); elsewhere either does.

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

On Android the job runs in KompozR's foreground service, so that the system lets the app's process run while the user is elsewhere: `ForegroundServiceType.DataSync` (the default: for transfers; Android 15 gives such services six hours a day) or `ShortService` (a few minutes, for work that has to end soon; no permission of its own). Where the system stops the service (its time is up), the jobs are cancelled. Notifications need `POST_NOTIFICATIONS` on Android 13+, which `requestPermission()` asks for (on older ones it is granted). The `:kompoz-notifications` module's manifest declares the permissions, the service and its broadcasts' receiver, merged into the app's (the permission's activity is the core's); the app's manifest declares none of them:

```xml
<uses-permission android:name="android.permission.POST_NOTIFICATIONS" />
<!-- For startForegroundJob: -->
<uses-permission android:name="android.permission.FOREGROUND_SERVICE" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE_DATA_SYNC" />
```

Google Play asks apps that declare a foreground service why (the Play Console's foreground service declaration). An app that runs no long job can leave the service and its two permissions out of its merged manifest:

```xml
<service android:name="dev.kompozr.notifications.KompozNotifications$JobService" tools:node="remove" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE" tools:node="remove" />
<uses-permission android:name="android.permission.FOREGROUND_SERVICE_DATA_SYNC" tools:node="remove" />
```

The notifications' small icon is a white bell; an app names its own with the `dev.kompozr.notification_icon` meta-data of its `<application>` (a drawable: a white silhouette of the app's mark, as the status bar draws only its alpha, which is why the launcher icon isn't taken). A click on a notification opens the app and is told to the handler; its buttons are told without opening it.

A notification shows the app's own icon on every platform, with nothing to set. On Linux it is the icon the app is installed under: its id from `[package.metadata.kompoz]`, which `kompoz package linux` gives its desktop entry (`<id>.desktop`, `Icon=<id>`) and its hicolor icons, is the notification's `app_icon` and its `desktop-entry` hint, so the server ties it to the app; a package not installed (a .tar.gz unpacked, an AppImage) has the icon beside its program sent as a file. An app run from its build folder (`cargo run`) has no icon installed: the app's icon (below) is sent as the notification's picture, and its type's icon (`dialog-information`, `dialog-warning`, `dialog-error`) as its icon. With its icon installed, a warning or an error has its type's icon as the picture beside its text. Inside Flatpak the portal shows the Flatpak's icon. On Windows a packaged app's toasts show its package's logo, an unpackaged one's the icon registered with its AppUserModelID (the app's icon, below, written as a PNG to its cache folder). On macOS the Notification Center shows the bundle's icon (a bare program's notifications, shown through `osascript`, are Script Editor's). On Android the small icon above; on the web the page's icon (its `<link rel="icon">`). A notification's `largeIcon` is shown beside its text: Linux's `image-data` hint (the portal's `icon`), Windows' `appLogoOverride`, a macOS attachment (from a bundle only: `osascript` shows none), Android's `setLargeIcon`, the web's `icon`; it is sent at most 256 pixels each way.

The app's icon, where the system knows none of its own for it (Linux run from the build folder, an unpackaged Windows app), is the first of three: the app's own, given to `application(icon = …)` (as `singleWindowApplication`'s `icon`, a `Painter`) or `App::new(…).icon(painter)`; else the `icon` of its first `Window` that has one; else the `icon` of its first `Tray`, so that an app started with no window (in the background, its tray icon only) has one too. Each counts as soon as it is given — the app's own from its start, a window's as the window is composed (hidden too), not as it is drawn — so a notification sent at once, in the composition that asks for the window, already has it. Compose has no such parameter (an Android app's icon is its manifest's `android:icon`, a desktop app's its packaging's): KompozR's comes from the same place where the app wants it, its manifest. `kompoz::app_icon!()` embeds, at build time, one of the PNGs `[package.metadata.kompoz]` `icons` names for its packages (by default `icons/*.png`: the smallest at least 128 pixels wide, else the biggest; empty where there is none), and `App::new(…).icon_bytes(kompoz::app_icon!())` makes it the app's own: decoded at once, before any renderer, so that even a windowless `cargo run` has its packages' icon from its first moment. Only an app that writes the macro carries the picture.

On Linux the desktop's notification server shows them (`org.freedesktop.Notifications`: buttons where it has actions, its progress bar where it draws the `value` hint, else the percent in the text); inside Flatpak the portal's (`org.freedesktop.portal.Notification`). On Windows they are toasts with the app's AppUserModelID (an unpackaged app's is registered for the user as it first notifies), their progress bar updated in place. On macOS the Notification Center's, from the app's bundle (buttons through categories; the progress in the text); a bare program shows them through `osascript`, without buttons or updates. On the web the Notification API's, where the user allowed them: no buttons and no progress bar. The first showing under an id pops up (a quiet channel's silently); an update is the notification shown again under the same tag, replacing it silently (`renotify: false`) with the progress written in its text — Chrome and Edge on Windows put such an update in the notification center without popping it up, as the web asks: the toast that popped up keeps its first state while the notification center shows the progress going on (KompozR shows no progress in pop-ups on the web, by design). The page shows an id's notification at most once a second, the last state always. While the page is hidden (its tab in the background, its window minimized or covered: when one looks at the notifications) the app's coroutines go on — the browser draws no frames then, but their delays run out on time, a worker's timer waking the page — so a progress goes on being shown. A job of `launchForegroundJob` shows its progress over time, as on the desktops, and its last state four seconds as it ends. One of `startForegroundJob` runs on the page's thread, its `sleep` not waiting: its work runs to its end in one turn of the page's, so its notification pops up once with where the work ended (its last progress and text) and is taken away four seconds later; its progress in between isn't seen. See [what KompozR doesn't do](../../limits.md).

## Run-time permissions and all files access

`LocalPermissions` is the app's permissions, as Android has them. A permission is named as Android's manifest names it: `Manifest.permission.CAMERA`, `RECORD_AUDIO`, `ACCESS_FINE_LOCATION`, `POST_NOTIFICATIONS`, `READ_MEDIA_IMAGES`… (any other name is taken too: an app's own, a newer Android's). `status(permission)` is a `PermissionStatus`: `Granted`, `NotDetermined` (not asked yet), `Denied` (the user said no and may be asked again: say why first), `DeniedPermanently` (only the system's settings can grant it now), `Unavailable` (the manifest doesn't declare it, or there is nothing it is for). `request(permissions)` asks for several at once and suspends until the user has answered; `openAppSettings()` opens the app's page of the system's settings.

In a composable, Accompanist's way: `rememberPermissionState(permission) { granted -> … }` gives a state whose `status` is read (`isGranted`, `shouldShowRationale`, `isPermanentlyDenied`, `canRequest`) and whose `launchPermissionRequest()` is called from an event handler; `rememberMultiplePermissionsState(permissions) { result -> … }` the same for several (`permissions`, `allPermissionsGranted`, `revokedPermissions`, `shouldShowRationale`, `launchMultiplePermissionRequest()`, the result a map of each permission asked to whether it was granted). Both read their statuses again as the app comes back to the foreground: the user may have changed them in the settings meanwhile.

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

On Android a request is the system's dialog, shown by a transparent activity of KompozR's (the camera's and the notifications' requests go through it too); the app's manifest declares each permission it asks for. On the desktops and the web only the camera's and the notifications' permissions are the platform's: the camera's is the `kompoz-camera` library's (AVFoundation's authorization on macOS, the privacy setting on Windows, the device file's permission on Linux; `Unavailable` on the web, which has no camera), the notifications' the `kompoz-notifications` library's (macOS, the web). Every other one reads granted there: a desktop app has its user's rights.

All files access (`MANAGE_EXTERNAL_STORAGE`, Android 11 and later) is asked differently: no dialog, the system's settings page where the user switches it on for the app. `requestAllFilesAccess()` opens it and suspends until the user is back, whether the app has it then; `isExternalStorageManager()` says it at any time. On Android 10 it asks the storage permissions; on macOS it is Full Disk Access (its pane of the System Settings); on Linux and Windows the user's own rights, granted. The app's manifest declares it:

```xml
<uses-permission android:name="android.permission.MANAGE_EXTERNAL_STORAGE" />
```

Google Play lets only apps whose core use needs it (file managers, backup, antivirus, document managers) declare `MANAGE_EXTERNAL_STORAGE`, through the Play Console's permission declaration; others are rejected. An app that only reads its own files, or the user's media, doesn't need it.

## Storage volumes

`LocalStorageManager` (as Android's `StorageManager`; the `kompoz-storage-volumes` library, feature `storage-volumes`) lists the system's storage volumes: `storageVolumes`, `primaryStorageVolume` and `storageVolumeOf(path)`. A `StorageVolume` has its `id`, `uuid`, `description` (as the system shows it: "Internal storage", "SanDisk", a drive's label), `directory`, whether it `isPrimary`, `isRemovable`, `isEmulated`, its `state` (`Mounted`, `MountedReadOnly`, `Unmounted`, `Checking`, `Ejecting`, `Removed`, `BadRemoval`, `Unmountable`, `Locked` (encrypted, its key not given), `Unknown`), its `kind` (`Internal`, `SdCard`, `Usb`, `Network`, `Optical`, `Other`), `fileSystem`, `totalBytes` and `freeBytes`. `rememberStorageVolumes()` is the list as a state, kept up to date as a card or a drive comes and goes; `StorageVolumeChangeHandler { change -> … }` is told each change (`StorageVolumeChange.Mounted`, `Unmounted`, `Changed`).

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

On Android these are StorageManager's volumes (a card or a USB drive's path needs all files access to be read by path), told again by its `StorageVolumeCallback` on Android 11 and later (the media broadcasts before). On Linux they are the mounts a file manager shows (GIO's rules: the root, what is mounted under `/media`, `/run/media`, `/mnt` and the home folder, removable media and network shares), followed through `/proc/self/mountinfo`; on Windows the drives with letters, followed by `WM_DEVICECHANGE`; on macOS NSFileManager's mounted volumes, followed by NSWorkspace's notifications. The web has none (`isAvailable()` is false). See [what KompozR doesn't do](../../limits.md).

### Mounting, unmounting and ejecting

A file manager does more than list them: `storage.mount(volume)` mounts a volume (giving where its files are now),
`unmount(volume)` unmounts it and leaves the drive in, `eject(volume)` makes its drive safe to take out ("safely
remove": every volume on the drive unmounted, an encrypted one locked, then the medium ejected or the drive powered
off), and `unlock(volume, passphrase)` opens a `Locked` (encrypted) volume with the passphrase the app asked the
user for, giving the volume it opens, to mount next. Each suspends until it is done (the system may ask the user to
authenticate meanwhile) and gives a `Result` whose error says why it failed: `StorageVolumeError.Busy` (with the
processes keeping it so, where the platform can tell: a `StorageVolumeProcess`'s `pid`, `name` and `commandLine`),
`NotAuthorized`, `Cancelled` (the prompt dismissed), `NotSupported`, `Locked`, `WrongPassphrase`, `NotFound` or
`Failed`. What can be done to a volume now is its `actions` (`volume.can(StorageVolumeAction.Eject)`: nothing for
the system's own volumes); what the platform can do at all, `storage.supports(StorageVolumeAction.Mount)`.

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

Linux does it through UDisks2 on the system bus (as GNOME's and KDE's file managers do): the drives plugged in and not
mounted and the encrypted volumes locked are listed too (`Unmounted`, `Locked`), polkit asks the user where the
system's policy wants it, and a busy volume's processes are the user's own that have files open under it. Windows
mounts every volume itself: a removable drive's volume is unmounted as Explorer's "Eject" does it (its medium
ejected) and its drive ejected as "Safely Remove Hardware" does; nothing is mounted or unlocked. macOS unmounts and
ejects as the Finder does (NSFileManager: the process that keeps a volume busy named) and mounts the disks
DiskArbitration has that aren't mounted; an encrypted volume isn't unlocked. Android mounts its volumes itself:
`supports` is false for every action there, as on the web.

## Answering a broadcast while on screen

Another app may ask yours something while yours is on screen, by an ordered broadcast it expects answered there and then: a sharing app asking a file manager for the files selected, say. The `kompoz-broadcast` library (feature `broadcast`) has Android's receivers as Compose code registers them: `object : BroadcastReceiver() { override fun onReceive(context: Context, intent: Intent) { … } }` registered with `ContextCompat.registerReceiver(context, receiver, IntentFilter(action), permission, null, ContextCompat.RECEIVER_EXPORTED)` (or `context.registerReceiver(receiver, filter, flags)`) inside a `LifecycleResumeEffect`, unregistered in its `onPauseOrDispose { context.unregisterReceiver(receiver) }`, with `LocalContext.current` the context. In `onReceive` the receiver reads the `Intent` (`action`, `getStringExtra`, `getStringArrayListExtra`, `extras` …) and sets the result as Android's receivers do: `resultCode = Activity.RESULT_OK`, `resultData`, `setResultExtras(bundleOf(key to value, …))`, `getResultExtras(true)`, `setResult(code, data, extras)`, `abortBroadcast()`. An `IntentFilter` has its actions, categories, data schemes and `priority`; the permission given is the one a sender must hold to reach the receiver.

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

`onReceive` runs on the UI thread (Android's main thread, where the receiver is registered), so it reads the app's state as it is at that moment and its answer is the broadcast's result as soon as it returns: no thread is waited for. `rememberUpdatedState` gives the receiver, registered once while resumed, the latest value. On Android each receiver is a `BroadcastReceiver` registered with the application's context (before Android 13 a receiver not exported is given androidx's `DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION`, as `ContextCompat` does); the permission a sender holds is the app's to declare in its manifest (`<uses-permission>`), and for a signature permission the app must be signed by the permission's owner. A result's extras cross as a `Bundle` of Android's own types. On desktops and the web there are no broadcasts: registering does nothing and no receiver is ever called. Tests set a `FakeBroadcasts` (`set_broadcast_receivers_backend`) and send broadcasts to the app themselves. The `Intent` and `IntentFilter` are kompoz-intent's, which `broadcast` brings and re-exports (`kompoz_broadcast::Intent` is the same type): an intent crosses with its data's type and its component, a filter with its data types ("Another app's screen started" below). See [what KompozR doesn't do](../../limits.md).

## JSON

The `kompoz-json` library (feature `json`) is kotlinx.serialization.json's element API, so Kotlin code that reads and writes JSON as elements is ported as it is, with `import kotlinx.serialization.json.*`: `Json.parseToJsonElement(text)` reads a document (strict RFC 8259: no comments, no trailing commas, no unquoted keys or values, nothing after the document) into a `JsonElement` — a `JsonObject` (its keys in their order, read with `object["key"]`, `keys`, `entries`, `containsKey` …), a `JsonArray` (a list: `array[0]`, `map { … }` …), a `JsonPrimitive` or `JsonNull`. Each value is read as the type it should be: `element.jsonObject`, `.jsonArray`, `.jsonPrimitive` (an `IllegalArgumentException` if it isn't), `primitive.content`, `contentOrNull`, `int`, `long`, `double`, `boolean` and their `…OrNull`, `isString`. `buildJsonObject { put(key, value); putJsonObject(key) { … }; putJsonArray(key) { … } }` and `buildJsonArray { add(value) … }` build one, and `toString()` writes it on one line, escaped as kotlinx escapes. `Json { prettyPrint = true }.encodeToString(JsonElement.serializer(), element)` writes it for people (`prettyPrintIndent` too).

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

A number keeps its text (`12345678901234567890`, `1e2`): nothing is lost until it is read as a number, and it is written back as it was read. A document that isn't JSON throws kotlinx's `SerializationException` (in Rust `try_parse_to_json_element` gives a `JsonDecodingException`): its message says what was wrong and where — the byte offset, the path (`$.result[2].name`), the line and column — with the text around it. Arrays and objects may nest 512 deep; a deeper document is refused rather than read. With the `json-serde` feature the elements are serde's `Serialize` and `Deserialize`, for a Rust app that has its own serde types.

A Rust app's own types are kotlinx's `@Serializable` classes with `#[derive(Serializable)]`: `Json.encode_to_string(&value)` writes one, `Json.decode_from_string::<T>(text)` reads it back, and `Json::new(|j| { j.ignore_unknown_keys = true; j.encode_defaults = true; })` configures them as `Json { … }` does — a struct is an object of its properties, an enum of unit variants its entry's name, an enum with fields a sealed class (`{"type":"file_offer",…}`), with kotlinx's `@SerialName`, `@Transient`, default values, `@EncodeDefault` and `@JsonClassDiscriminator` as attributes. For the shapes an app moving from serde has, the text is byte for byte serde_json's, so it keeps talking to its builds that used serde: the [typed JSON reference](../../reference/en/json-serialization.md) has each attribute, the configuration, serde's attributes beside them and where the texts differ. The Kotlin syntax's `@Serializable` classes are savedstate's, and its lenient mode isn't KompozR's: see [what KompozR doesn't do](../../limits.md).

### Rust's own forms, and moving from serde_json's `Value`

Kotlin builds elements with builders and reads them with safe calls because its syntax has nothing else; Rust has a literal, indexing and borrowing, and kompoz-json has their forms beside kotlinx's, so a Rust app that holds its JSON as serde_json's `Value` moves to elements without its code changing shape:

- `json_of!` writes an element as JSON: `json_of!({ "id": id, "method": "devices.list", "params": { "online": true, "name": name }, "fields": ["name", "address"] })` is what `buildJsonObject { put("id", id); … putJsonObject("params") { … }; putJsonArray("fields") { … } }` builds (its members in the order written). A value is `null`, a nested object or array, or any Rust expression whose value becomes an element — a string (`&str`, `String`, `Cow<str>`), any integer or float, a `bool`, an `Option` (none is `null`), a `Vec`, a slice or an array, a `HashMap` or `BTreeMap` with text keys, a `JsonElement`, `JsonObject` or `JsonArray`, or a reference to any of these. A key is a string or any expression of text (`name: 1`, `format!("k{i}"): 2`); a trailing comma is allowed. It is named `json_of!` (Kotlin's `listOf`, `mapOf`), not `json!`, so an app that has both while it moves never mistakes one for the other, and `kompoz::json` stays the library's module.
- Changing: kotlinx's `JsonObject` is a read-only map, shared and never changed in place, and Kotlin changes one by copying it — `JsonObject(obj.toMutableMap().apply { put("k", v) })` — so Rust's is `obj.to_mutable_map()`: a `MutableJsonObject` (`put`, `put_all`, `remove`, `get`, `get_mut`, `m["k"] = v`, which puts a missing member), made an object again with `into_json_object()` (no copy). `into_mutable_map()` takes an object nothing else shares (one just read) without copying it. A changed copy at once is Kotlin's `obj + ("k" to v)` and `obj - "k"`: `obj.plus("k", v)`, `obj.minus("k")`; an array's are `array.to_mutable_list()` (a `Vec`) and back with `JsonArray::from(list)`, and `array.plus(e)`.
- Reading without a panic: `element["result"]["devices"][0]` is `JsonNull` where there is nothing — a missing member, an index out of range, a step into a string, a number or null — as serde_json's indexing is, and the element has the readers that give none where the value isn't there or isn't the type asked for: kotlinx's `jsonPrimitive.…OrNull` on the element itself (`content_or_null`, `int_or_null`, `long_or_null`, `double_or_null`, `float_or_null`, `boolean_or_null`: a primitive's content read as kotlinx reads it, the string `"12"` an `Int` too) and the JSON type's (`as_str`, `as_i64`, `as_u64`, `as_f64`, `as_bool`: a string only from a string, a number only from a number, as serde_json's). `e["a"]["b"].int_or_null()` is Kotlin's `e.jsonObject["a"]?.jsonObject?.get("b")?.jsonPrimitive?.intOrNull`.

Each of serde_json's calls, and its kompoz-json form:

| serde_json | kompoz-json |
|---|---|
| `Value`, `Value::Null` | `JsonElement`, `JsonNull` |
| `Value::Object(map)`, `Value::Array(vec)` | `JsonElement::Object(object)`, `JsonElement::Array(array)` |
| `Value::String`, `Value::Number`, `Value::Bool` | `JsonElement::Primitive(p)`: `e.is_string()`, `e.is_number()`, `e.is_boolean()` |
| `json!({ "a": x, "b": [1, null] })` | `json_of!({ "a": x, "b": [1, null] })` |
| `serde_json::from_str::<Value>(text)` | `Json.try_parse_to_json_element(text)` (a `JsonDecodingException` that says where); `.unwrap_or_default()` is `JsonNull` as serde_json's is `Value::Null` |
| `value.to_string()`, `serde_json::to_string(&value)` | `element.to_string()` |
| `serde_json::to_string_pretty(&value)` | `Json::new(\|j\| j.pretty_print = true).encode_to_string(&element)` (four spaces a level, as kotlinx) |
| `v["a"]["b"]`, `v[0]`, `v.get("a")` | the same: `e["a"]["b"]`, `e[0]` (`JsonNull` where there is nothing), `e.get("a")` (`Option<&JsonElement>`) |
| `v.as_str()`, `as_i64()`, `as_u64()`, `as_f64()`, `as_bool()` | the same names; an integer written with an exponent (`1e3`) is one, as kotlinx reads it |
| `v.is_null()`, `is_object()`, `is_array()`, `is_string()`, `is_number()`, `is_boolean()` | the same names |
| `v.as_object()`, `v.as_array()` | the same names: `Option<&JsonObject>` (`get`, `iter`, `keys`, `len`), `Option<&JsonArray>` (a slice: `iter`, `len`, `first`) |
| `v.as_object_mut()`, `let Value::Object(mut m) = v` | `let JsonElement::Object(o) = e else { … }; let mut m = o.into_mutable_map()` (no copy where nothing else shares it), or `object.to_mutable_map()` for a copy |
| `v["k"] = x.into()`, `m.insert("k".into(), x)`, `m.remove("k")` | `m["k"] = x.into()`, `m.put("k", x)`, `m.remove("k")` (the others keep their order) |
| the changed object as a value: `v` | `m.into_json_object()`, `JsonElement::from(m)` |
| `Value::from(vec)`, `Value::Array(vec)` | `JsonElement::from(vec)`, `JsonArray::from(vec)` |
| `Value::from(map)` (a map with `String` keys) | `JsonElement::from(map)`, `JsonObject::from(map)` (a `HashMap` or `BTreeMap` with text keys) |
| `serde_json::to_string(&my_struct)`, `from_str::<MyStruct>(text)` (a `#[derive(Serialize, Deserialize)]` type) | `#[derive(Serializable)]`: `json.encode_to_string(&v)`, `json.try_decode_from_string::<MyStruct>(text)`, the same text (the [typed JSON reference](../../reference/en/json-serialization.md) has each serde attribute's) |
| `serde_json::to_value(&v)`, `from_value::<T>(value)` | `json.encode_to_json_element(&v)`, `json.try_decode_from_json_element::<T>(&element)` |

What differs: an element is shared and immutable — a clone is a reference count's step, so a document read on a worker thread goes to the UI thread whole — and is changed only through its copy; an object keeps its members in the order they came (serde_json's does only with its `preserve_order` feature); a number keeps its text, so `as_u64` of `18446744073709551615` is exact and an integer is written back as it was read.

## Talking to another app's local API

An app that offers others a local API usually speaks one JSON object per line over a channel of the platform's: a Unix socket on Linux and macOS, a named pipe on Windows, a content provider on Android. Konrul's, for instance: a request `{"id":1,"method":"status"}` written as one line, its answer `{"id":1,"result":"ready"}` read as one line.

On Android a provider's method is called with `context.contentResolver.call(Uri.parse("content://<authority>"), method, arg, extras)`, as on Android: the request line goes in `arg`, the answer comes back in the `Bundle` (Konrul's in `"response"`). `ContentResolver` and `Uri` (`android.net.Uri`: `Uri.parse`, `getAuthority()`, `getPathSegments()`, `getQueryParameter(key)`, `Uri.encode` …) are KompozR's own, and the `Bundle` is the lifecycle library's (`getString`, `bundleOf` …). The call blocks until the provider answers, which may take seconds, so it is made off the UI thread (`withContext(Dispatchers.IO)`); made on the UI thread it works, as on Android, and holds the frame until it returns. It throws as Android's does: an `IllegalArgumentException` when no installed app has the authority, a `SecurityException` when the provider doesn't let this app call it, the provider's own exception otherwise (in Rust `try_call` gives each as a `ContentResolverError`).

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

From Android 11 an app sees only the apps it names: one calling another's provider names it in its manifest's `<queries>` (`<provider android:authorities="com.plyg.airlink.api" />`), and holds whatever permission the provider asks for (`<uses-permission>`). On desktops and the web there are no content providers: the call throws `UnsupportedOperationException`. Tests set a `FakeContentProviders` (`set_content_resolver_backend`), whose providers answer as the test says.

On Linux and macOS the same lines go over a Unix socket and on Windows over a named pipe, with Rust's standard library: `std::os::unix::net::UnixStream::connect(path)` and `std::fs::OpenOptions::new().read(true).write(true).open(r"\\.\pipe\<name>")`; each line written with `write_all` and read back with a `std::io::BufReader`'s `read_line`, then parsed with `Json.parseToJsonElement`. KompozR has no line-protocol helper of its own for them: from the Kotlin syntax they are reached through a Rust function of the app's.

## Files' types and icons

The `mime` library (crate kompoz-mime) is Android's `MimeTypeMap` and `URLConnection`'s guesses, the same table on every platform: `MimeTypeMap.getSingleton().getMimeTypeFromExtension("pdf")` is `"application/pdf"`, `getExtensionFromMimeType`, `hasMimeType`, `hasExtension` and `MimeTypeMap.getFileExtensionFromUrl(url)` as Android's; `guessContentTypeFromName(name)` reads a name (its extension, `.tar.gz` and such, and names like `Makefile`, `Dockerfile` or `.bashrc`); `guessContentTypeFromBytes(bytes)` reads a file's first bytes — images, audio and video containers, PDF, ZIP and the formats made of one (an APK, a JAR, OpenDocument and Office files, EPUB), archives, executables, fonts, SQLite, and text (a script's `#!`, HTML, SVG, XML, a calendar, a contact, other text as `text/plain`) —; `guessContentTypeFromFile(path)` does both, a folder's type `MIME_TYPE_DIR` (`inode/directory`; Android's own `vnd.android.document/directory` is `ANDROID_MIME_TYPE_DIR`). FileKit's `PlatformFile.mimeType()` reads the same table.

On Linux the `mime-shared-mime-info` feature of `kompoz` (kompoz-mime's `shared-mime-info`) makes the desktop's own MIME database answer first, so that a file's type is the one the desktop's file managers show: the shared MIME info of the XDG data directories (`~/.local/share/mime`, then each `$XDG_DATA_DIRS` one's `mime`; each one's `mime.cache`, else its `globs2`, `magic`, `aliases` and `subclasses`), read once, the way GLib reads it. A name's type is its globs' (a literal name, then the longest `*.ext` suffix, then the other patterns; the most weighted first; case-insensitive unless a glob says otherwise), bytes' type the magic's of the highest priority, and `guessContentTypeFromFile(path)` decides as GIO does: a name one type matches is that type; where several match (a text named `x.doc`), its bytes choose among them; a strong magic match (priority 80 or more) wins over the name. `canonicalMimeType` and `compareMimeTypes` take the database's other names, `mimeTypeParents(type)` gives a type's parents (`text/x-csrc`: `text/plain`) and `isMimeTypeA(type, supertype)` whether a type is a kind of another (`isMimeTypeA("image/svg+xml", "application/xml")`, a pattern such as `image/*` too); `usesSharedMimeInfo()` tells whether the database is in use. What the database says nothing of, the other platforms and an app without the feature have the table's answers; `mimeTypeParents` and `isMimeTypeA` then know the specification's rules alone (a text is a kind of `text/plain`, every file's type of `application/octet-stream`).

The `file-icons` library (crate kompoz-file-icons) turns a file into a `FileType` — `Folder`, `Image`, `Video`, `Audio`, `Pdf`, `Archive`, `Code`, `Text`, `Document`, `Spreadsheet`, `Presentation`, `Ebook`, `Apk`, `Font`, `Executable`, `DiskImage`, `Calendar`, `Contact`, `Email`, `Subtitles`, `Database`, `Model`, `Key` or `Unknown` — by its MIME type (`FileType.ofMimeType`), its name (`ofFileName`, `ofExtension`), both (`FileType.of(name, mimeType, isDirectory)`) or its bytes (`ofFile(path)`), and gives its Material icon in each theme: `filledIcon()`, `outlinedIcon()`, `roundedIcon()`, `sharpIcon()`, `twoToneIcon()` (each with the `icons-<theme>` feature of that theme; the extended set's icons, a document's, a book's and a plain file's the auto-mirrored ones). The system's own icon of a file or a type — the desktop's icon theme on Linux, the shell's on Windows, NSWorkspace's on macOS — is `kompoz-icon-theme`'s (`fileTypeIcon`, `mimeTypeIcon`: "Thumbnails, icons, a privileged helper, shortcuts" below).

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

## Viewing huge text files

The `textviewer` library (crate kompoz-textviewer) shows a text or code file however big it is: `TextViewer(state)` with `rememberTextViewerState(path)` (or `rememberTextViewerState(document)` for a `TextDocument` of bytes in memory or of an app's own `TextDocumentSource`). The file is never read whole: its rows are found off the UI thread in pieces (shown as they come, `isLoading()` and `loadProgress()` saying how far), a row read when it is shown (a few blocks kept), a line longer than 4 KiB cut into rows of its own. The viewer has line numbers in a gutter that stays as the text scrolls sideways (`lineNumbers`), long lines wrapped or not (`softWrap`), selection and copy (`selectable`), a scrollbar on the desktops (`scrollbar`), a monospace style (`TextViewerDefaults.textStyle()`) and colors from the theme (`TextViewerDefaults.colors()`, a `TextViewerColors` of your own).

Its syntax highlighting is simple and line by line (keywords, types, strings, comments, numbers, annotations; a block comment or a string going on to the next rows): `SyntaxLanguage` has Rust, Kotlin, Java, C, C++, C#, JavaScript, TypeScript, Python, Go, Swift, Dart, shell, Ruby, PHP, Lua, SQL, JSON, YAML, TOML, XML/HTML, CSS and makefiles, picked by the file's name (`SyntaxLanguage.forFileName`) or its first line (a `#!`); `state.setLanguage(…)` sets another, and a language of your own is a `SyntaxLanguage(name)` given its keywords, comments and strings. `state.search(query, ignoreCase)` finds every match off the UI thread (`matchCount()`, `matches()`; at most a million), marks them, scrolls to the first; `nextMatch()`, `previousMatch()`, `selectMatch(i)`, `scrollToLine(n)` move it.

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

## PDF pages

The `pdf` library (crate kompoz-pdf) renders a PDF document's pages to bitmaps with the API of Android's `android.graphics.pdf.PdfRenderer`: `PdfRenderer.open(path)` (a path; on Android a `content://` URI too; `openWithPassword` for an encrypted one), `pageCount()`, `openPage(i)` a `PdfPage` with its `width` and `height` in points (1/72 inch), `page.render(width, height, mode)` an `ImageBitmap` (white behind the page; `PdfRenderMode.ForDisplay` or `ForPrint`), `renderScaled(scale)` at a number of pixels a point. Rendering blocks: in a composition `rememberPdfDocument(path)` opens the document off the UI thread (its `error()`, `isLoading()`, `pageCount()`, `pageSize(i)`), `rememberPdfPage(document, pageIndex, width)` is a page's bitmap as a state, and `PdfPageImage(document, pageIndex)` shows a page at the width it is laid out at, its height the page's aspect ratio's.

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

The engine is the platform's: on Android its own `PdfRenderer` (the library's Gradle module, `:kompoz-pdf`; a password needs Android 15); on Linux, Windows and macOS a PDF engine loaded as the app runs, never linked — PDFium (`libpdfium.so`, `pdfium.dll`, `libpdfium.dylib`, the system's or the app's own beside its program; `KOMPOZ_PDFIUM_LIBRARY` names a file), else Poppler's GLib API (`libpoppler-glib.so.8` with cairo: Debian's and Ubuntu's `libpoppler-glib8`, Fedora's and Arch's `poppler-glib`). `currentPdfEngine()` says which renders; where there is none `PdfRenderer.open` fails with `PdfError.Unsupported` and `pdfUnavailableReason()` says why. `KOMPOZ_PDF_ENGINE=pdfium|poppler|none` picks one. The web has none: pdf.js would be the browser's, and it isn't there offline. An engine of your own (MuPDF, a test's) is a `PdfBackend` given to `setPdfBackend`. See [what KompozR doesn't do](../../limits.md).

## Audio tags

The `audio-tags` library (crate kompoz-audio-tags, KompozR's own, written in Rust with no system library) reads and writes a music file's tags: FLAC (Vorbis comment, PICTURE blocks), MP3 (ID3v2.2, 2.3 and 2.4 — unsynchronisation, extended headers, compressed frames —, ID3v1 and v1.1, APEv2), MP4 (M4A, M4B: AAC, ALAC; `ilst` items, `covr`, freeform `----` items), Ogg Vorbis and Opus (their comment headers, `METADATA_BLOCK_PICTURE`), WAV (an `id3 ` chunk, LIST INFO), AIFF/AIFF-C (an `ID3 ` chunk, its text chunks), WavPack and Monkey's Audio (APEv2), DSF and DSDIFF (ID3v2), and CAF (its `info` chunk, read only). `AudioTags.read(path)` (`readBytes(bytes)`, `readFd(fd)`; a `Result`) gives the fields as properties — `title`, `artist`, `album`, `albumArtist`, `trackNumber`, `trackTotal`, `discNumber`, `discTotal`, `date`, `year`, `genre`, `comment`, `composer` —, `replayGain` (track and album gain and peak; an Opus file's R128 gains as ReplayGain's), `pictures()` (each a `Picture`: its `pictureType`, `mimeType`, `description` and `data`) and `frontCover()`, `format`, and `rawTags()`: every tag as the file has it. `get(key)` and `getAll(key)` read a field by its `TagKey`, several values (two artists) as several. A track or disc number (or total) of 0 is none, read or set: a total without its number (`0/12` as some taggers write it) reads as `trackNumber == null`, `trackTotal == 12`, and is saved in each format's own way, never as a number 0 (Vorbis comments' `TRACKTOTAL` alone, MP4's `trkn` with iTunes' "no number", ID3v2's and APEv2's `TRACKTOTAL` field of its own).

A music library's lossless and DSD files have their tags where each format keeps them: WavPack's (`.wv`) and Monkey's Audio's (`.ape`) APEv2 tag at the file's end (a new one written where the file has none; an ID3v1 after it updated, a Monkey's Audio file's ID3v2 before it read and kept as it is), a DSF file's ID3v2 tag (at its end, where its header points; the header's size and pointer set as it is saved) and a DSDIFF (`.dff`) file's `ID3 ` chunk (its `DIIN` chunk's title and artist read). A CAF file's `info` chunk (Apple's names: title, artist, album, track number, year, genre, composer, …; `TagFormat.CafInfo` in `rawTags()`) is read only: saving it gives `TagError.Unsupported`. `format` is the file's `AudioFormat`: `Flac`, `Mp3`, `Mp4`, `OggVorbis`, `OggOpus`, `Wav`, `Aiff`, `WavPack`, `MonkeysAudio`, `Dsf`, `Dff` or `Caf`, each with the properties below (a DSD file's rate the 1-bit stream's, its `bitsPerSample` 1).

The audio's properties are read from its headers, nothing decoded, where the file says them (each `null` where it doesn't): `durationMs`; `sampleRate` in Hz (an Opus stream's 48000, the rate it is decoded at; HE-AAC's the rate its SBR extension says); `bitsPerSample` of lossless or uncompressed audio only — FLAC, ALAC, a PCM or floating-point WAV (its valid bits where it is `WAVE_FORMAT_EXTENSIBLE`), an AIFF or an uncompressed AIFF-C — and `null` for MP3, AAC, Vorbis and Opus, which have no such depth; `bitrate` in bits per second — an MP3's average from its Xing or VBRI header, its constant bitrate from its frames otherwise (a LAME `Info` header's file too), AAC's average from its `esds` where it says one, a WAV's byte rate, and otherwise the audio's bytes over its length (FLAC's frames, an MP4's samples, an Ogg stream's audio pages, an AIFF's `SSND`; the tags, pictures and padding left out) —; and `channels`. A desktop player's "WAV · 44.1 kHz · 16-bit · 1411 kbps" is those four. They're read-only: a save never changes them.

A field's setter (`tags.title = "…"`, `null` to remove it), `setAll(key, values)`, `setReplayGain(gain)`, `setPicture(picture)` (replacing the pictures of its type), `removePictures(type)`, `removeAllPictures()`, `setRaw(key, values)` and `removeRaw(key)` change the tags in memory; `save(path)` writes them (`SaveOutcome.Unchanged` where nothing differs: nothing written). A save writes only what changed since the file was read: every other tag, frame, atom and comment — those this doesn't know too — and the audio stay byte for byte. Where the new tags fit the file's padding (FLAC's PADDING block, ID3v2's padding, MP4's `free` atoms, an Ogg comment header's padding) they're written in place (`SaveOutcome.InPlace`): only those bytes. Where they don't, `save(path)` writes the whole new file beside the old one, syncs it, gives it the old one's permissions and renames it over it (`SaveOutcome.Replaced`): an interruption leaves the old file whole. A file that grows gets new padding, so its next edits are made in place.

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

Reading and saving do the file's I/O where they're called: a player calls them off the UI thread (`withContext(Dispatchers.IO)`), as the example doesn't for brevity. Kotlin's `Picture` is the tags' by the import of `dev.kompozr.audio.tags`; the prelude's is Compose's (Rust: `kompoz::audio_tags::Picture`).

On Android a document picked with the Storage Access Framework can't be replaced by a new file: open it with `contentResolver.openFileDescriptor(uri, "rw")` and pass its `fd` to `readFd(fd)` and `saveFd(fd)` (Rust: `save_to` over any file open to read and write, `save_fd`); the descriptor stays open and yours. Over an open file nothing is renamed, so a save that grows the tags does the safest thing each format allows. Where the tags are, or can be put, after the audio (an MP3's APEv2 and ID3v1, a WAV's or an AIFF's chunk, an MP4's `moov` — a new one appended and the old one made a `free` atom by one 4-byte write) the audio's bytes are never written (`SaveOutcome.Resized`): an interruption leaves an MP4, a WAV or an AIFF whole and playable with its old or its new tags. Where the tags must stay before the audio (a FLAC's metadata, an MP3's ID3v2 tag, an Ogg file's comment header) the audio is moved toward the end in pieces of 1 MiB from its end backwards, synced, and only then the new tags written (`SaveOutcome.Shifted`): an interruption while it moves leaves the old tags and every byte of the audio in the file, a stretch as long as the growth twice — recoverable by saving again, but it may not play cleanly past that point until then. An MP4 saved over a descriptor keeps its old `moov` as a `free` atom and its new one at the end; a save over a path writes it compactly, the chunk offsets (`stco`, `co64`) moved with it. See [what KompozR doesn't do](../../limits.md).

## The spectrum of the sound playing

The `audio-spectrum` library (crate kompoz-audio-spectrum, KompozR's own, built on `media`) analyses the sound a `MediaPlaybackState` plays, frame by frame: a music player's bars, or a seek bar whose strings vibrate with their band. `rememberAudioSpectrum(player, bands = 32, minHz = 20f, maxHz = 20000f, smoothing = SpectrumSmoothing(), fftSize = 2048)` gives an `AudioSpectrumState` whose `bands` are the energy of `bands` log-spaced bands between `minHz` and `maxHz` (1 to 256 bands; `fftSize` 256 to 32768, a power of two), each 0..1 (-60 dBFS to 0 dBFS: a full-scale sine in a band reads 1); `level` is the RMS level on the same scale, `rms` and `peak` the linear ones; `beat` is 1 at an onset (a jump in the bands' energy well above the last second's, spectral flux) and falls to 0, `beats` counts them; `fft` is the magnitude of every FFT bin (`fftSize / 2 + 1`, each a sine's amplitude) and `waveform` the window of samples analysed (mono, -1..1). `SpectrumSmoothing(attackMs = 20f, releaseMs = 250f, beatReleaseMs = 150f)` sets how fast the bands and the level rise and fall (`SpectrumSmoothing.NONE`: as they are).

The state changes once a display frame. Read in a `Canvas`'s drawing (or a `drawBehind`, a `graphicsLayer`), it draws that again each frame without composing anything again, as an animation does; read in a composable it would compose it again every frame. It is the analysis of what is *heard*: each engine hands the sound it plays, after the audio effects, to the player's tap stamped with the media time it's heard at, and the spectrum reads it at the position the listener hears now (the output's latency counted, as the engine's position counts it). Paused, stopped, between items or while seeking, nothing is heard and the bars fall back to 0 at the release speed; at rest and not playing, it stops asking for frames.

It costs nothing unless it's used: the tap keeps nothing until a spectrum observes it (a buffer of about 5.5 s of mono samples then, released when the last spectrum leaves the composition), and only an app that adds the library builds it. The analysis — a Hann window and KompozR's own radix-2 FFT, the bands integrated over the bins they span — runs once a frame on the UI thread.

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

A video player's `playerState.playback` is its `MediaPlaybackState`; an audio player is `createMediaPlaybackState(audioOnly = true)`. Without Compose, `AudioSpectrum::new(&player, SpectrumConfig { .. })` observes the tap and `update(frame_time_nanos)` analyses what is heard at that frame, its `frame()` the same `SpectrumFrame`; `SpectrumAnalyzer` analyses any samples (`analyze(samples, rate, dt_s)`), and `player.heard_audio(&mut window)` gives the samples heard now.

Every engine KompozR plays through feeds the tap: its own (the software engine, every platform), GStreamer on Linux, Media Foundation on Windows, AVFoundation on macOS (the media's audio mix put in once a spectrum observes it), KompozR's MediaCodec engine and ExoPlayer on Android (their audio chain: no `Visualizer`, no record permission), and on the web the element's WebAudio graph (made for it the first time, as for the audio effects) or the sound KompozR plays there. mpv's client API gives no samples, so an `MpvPlayer` has no spectrum; nor has a web media of another origin served without CORS (the page may not read its sound), nor an AVFoundation HLS stream (its audio mix doesn't apply). See [what KompozR doesn't do](../../limits.md).

## Android: without an activity, and an activity made again

KompozR's native side starts with the app's process, not with its activity: `KompozRuntime.ensureStarted(context)` loads the app's library and gives it its assets, files and cache, the media engines' context and a queue on the main thread. `KompozActivity` calls it, and so do `KompozApplication` (an app's `android:name` for its `<application>`, to start it with the process), `KompozService` and the notifications' receiver and job service: a notification's button pressed while the app's UI is closed runs Rust code without an activity. `android_app!(App, Content, process = on_start)` runs `on_start` once as the process starts (a place for `set_background_notification_action_handler`, `register_service`); `android::runtime::run_on_main_thread` and `spawn_on_main_thread` run work on the main thread, an activity there or not.

A service of the app's own is a subclass of `dev.kompozr.KompozService` declared in its manifest, whose life is a Rust `BackgroundService` registered under the class's name with `register_service`: `on_create`, `on_start_command` (the intent's action, data and plain extras; its result `StartMode::NotSticky`, `Sticky` or `RedeliverIntent`), `on_timeout` (a foreground service's time is up) and `on_destroy`; its `ServiceHandle` stops it.

An activity destroyed while the process lives — a configuration change the manifest doesn't take, "Don't keep activities", the system reclaiming the activity — doesn't end the app: the next activity is given the same composition, so all its state survives (remembered values, view models, coroutines, the back stack, what is typed in a text field); the input method is told again. Only the activity's own objects are new. A process the system kills is started from nothing, `rememberSaveable`'s saved state aside.

Each popup and dialog has its own `LocalWindowInfo` on Android, as Compose's own windows: `isWindowFocused` is true only in the topmost focusable one, so the content under a dialog reads it false. On the desktops popups are layers of their window, which their content reads.

## WebView

`kompoz-webview` is compose-webview-multiplatform's API over each platform's own engine: WPE WebKit on Linux and Android's `WebView` (both drawn into KompozR's own content), WebView2 on Windows (drawn into the content too, so other content can be drawn over it), WKWebView on macOS and an `iframe` on the web (both placed over the window, cut to the part of them that shows and where the app draws over them, but not rotated, scaled or shaped).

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

HTML of your own (`rememberWebViewStateWithHTMLData`), a JavaScript bridge (`WebViewJsBridge`), cookies, request interception and the page's saved state are there too. `loadHtml` with a `baseUrl` shows the HTML at that address (its relative links resolve against it, and everywhere but the web its origin, and so its cookies, are that site's; the state's `lastLoadedUrl` is the `historyUrl`, else the `baseUrl`), and `postUrl` posts its body as a form. The cookie manager works before any WebView is shown.

On the web the WebView keeps its own history: every load, and every move a page of the app's own origin makes (a link, a form, `location`, `pushState`, `history.back()`), goes into the iframe without adding an entry to the tab's history, so the browser's back button stays the app's and `navigateBack` follows the page; those moves are asked of the request interceptor. `PlatformWebSettings.WasmJSWebSettings` sets the iframe's background, border, sandbox, fullscreen, its container's style and the engine's console logging; the cookies are the app's origin's. The saved state (`rememberSaveableWebViewState`) is the whole history and the page's scroll on the web, WKWebView's interaction state on macOS, and on Windows the page and its scroll alone (WebView2 has no history to give).

## A video's window on Android

A video drawn by a player of the app's own (libmpv, MediaCodec, a renderer of its own) goes straight into Android's surface: `AndroidExternalSurface` (Compose's, a `SurfaceView`) lays one out where it is and gives it to the app (`onInit { onSurface { surface, width, height -> … } }`) as its `ANativeWindow*` (`surface.nativeWindow()`) and its `android.view.Surface` (`surface.javaSurface()`: libmpv's `wid`), with `surface.onChanged` and `surface.onDestroyed` as it changes and goes. Behind the app's content by default (`zOrder`): what the app draws over it — the player's controls — shows over the picture. `AndroidEmbeddedExternalSurface` (a `TextureView` in Compose) is drawn as the app's own content instead: clipped, faded and transformed, each frame copied.

Picture-in-picture is the activity's (`LocalActivity.current`): `enterPictureInPictureMode` and `setPictureInPictureParams` with Android's `PictureInPictureParams.Builder()` (aspect ratio, auto-enter, seamless resize, actions as `RemoteAction`s that run a lambda), `Modifier.pictureInPictureSourceRectHint()` for where its window grows from, `rememberIsInPipMode()` for the UI to show the picture alone there. To enter it by itself as the user leaves the app only while a video plays (Android's recommended pattern), keep `setAutoEnterEnabled(isPlaying)` in the params as playback changes (an effect keyed on it) and set it back to `false` as the player's screen leaves the composition (`DisposableEffect`'s `onDispose`); KompozR's activity enters it on older Androids too (`onUserLeaveHint`). Where the app's root shows only the video in it, keep the player outside the screen that leaves the composition meanwhile (a ViewModel), so it plays on and the screen finds it again. Closing the window with its X stops the activity (`ON_STOP`) while it is in picture-in-picture or just out of it, before any `ON_RESUME`: pause the video then, as Android's guidance does, but not when it goes back to full screen (resumed). The activity needs `android:supportsPictureInPicture="true"` in the app's manifest. `Modifier.screenBrightness`, `Modifier.screenOrientation` and `Modifier.hideSystemBars` hold while the layout is in the tree, as `keepScreenOn` does.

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

The surfaces and the window controls are Android's: elsewhere the surfaces lay out and show nothing and the window controls do nothing (a desktop's full screen is `WindowState.placement`). Picture-in-picture isn't: the next section. See [what KompozR doesn't do](../../limits.md).

KompozR's activity is edge to edge from the start, as androidx.activity's `enableEdgeToEdge()` makes it: the content under transparent system bars, their icons following the night mode. An app with a dark theme of its own (a switch) makes the bars follow it as Compose's apps do: `activity?.enableEdgeToEdge(statusBarStyle = SystemBarStyle.auto(0, 0) { darkTheme }, navigationBarStyle = SystemBarStyle.auto(DefaultLightScrim, DefaultDarkScrim) { darkTheme })` in a `DisposableEffect(activity, darkTheme)` (the showcase's `ShowcaseApp` does). `SystemBarStyle.dark(scrim)` and `SystemBarStyle.light(scrim, darkScrim)` fix a bar's look and draw its scrim. The styles are looked at again as the configuration changes. Elsewhere the call changes nothing.

## Picture-in-picture on a desktop and the web

Picture-in-picture is the `kompoz-pip` library's (the umbrella's `pip` feature, `full` has it; on the crates:
`kompoz_platform::link_libraries!(kompoz_pip);`), on Android too. The same API puts a desktop's or the web's window in picture-in-picture: the activity's `enterPictureInPictureMode(params)` and `setPictureInPictureParams(params)`, `rememberIsInPipMode()`, `isInPictureInPictureMode`, `LocalActivity.current?.maxNumPictureInPictureActions` (more than 0 where the platform has it: the place to ask before showing a button), the lifecycle `STARTED` (paused) while in it and `ON_STOP` when its window is closed, `framesPaused` and `lifecycleState` as on Android. The app's own window becomes the small one, above the others, out of the taskbar, at the params' aspect ratio, a quarter of the screen's width (240 to 560 dp) in its bottom right corner; what the app composes there is the same as on Android (`rememberIsInPipMode()`: the video alone). As the pointer comes over it, KompozR draws its controls on it: close (the window goes back and is minimized, the activity stopped), back to the app (the window as it was, in front), and the params' `RemoteAction`s (the first three, as their icons: a resource's encoded picture, or the system's `ic_media_play`, `ic_media_pause`, `ic_media_next`, `ic_media_previous` drawn by KompozR); it moves by a drag and is resized from its edges and corners, keeping its aspect ratio. With `setAutoEnterEnabled(true)` it enters by itself as the window is minimized (as Android's does as the user leaves the app); once closed it isn't entered again until the window is restored.

- Windows: a frameless `WS_EX_TOPMOST` tool window (out of the taskbar and Alt+Tab); Windows' own sizing keeps the aspect ratio.
- macOS: a borderless window at the floating level, on every Space and over full-screen apps, its content's aspect ratio set; out of a full-screen window first.
- Linux X11: `_NET_WM_STATE_ABOVE`, asked to be on every desktop (sticky, `_NET_WM_DESKTOP` all), out of the taskbar and the pager, no decorations, the aspect ratio in its size hints; moved and resized by the window manager (`_NET_WM_MOVERESIZE`).
- Linux Wayland: a client can't put a window above the others nor place it. Where the compositor has wlr-layer-shell (KDE Plasma, Sway, Hyprland) the window is opened again as an overlay layer surface in the output's bottom right corner (moved and resized by KompozR, within that output); elsewhere (GNOME) it is a small frameless toplevel the compositor places. A picture-in-picture protocol (`xx_pip_v1`) is in the works; KWin has an experimental one behind a switch, not used yet.
- The web: the Document Picture-in-Picture API (Chromium 116+): the app's canvas goes into the browser's own picture-in-picture window and comes back as it closes. The browser asks for a user's gesture: enter from a click (a button); auto-enter is the media session's `enterpictureinpicture` (Chromium, when a video plays and the tab is hidden). Firefox and Safari have no Document Picture-in-Picture: `maxNumPictureInPictureActions` is 0 there. Safari offers a video's own picture-in-picture (below); Firefox gives a page no way to open one at all (its picture-in-picture is the user's toggle on a `<video>` the page shows, and KompozR draws its videos in its canvas), so there both are unsupported and the app should show neither button — the video plays on in its tab.

A video player has its own: the media player's `isPipSupported`, `isPipEnabled` (the app's yes, off at first), `isPipActive` and `enterPip()` (Nucleus's, a `PipResult`). It is the video element's where the platform has one — AVKit's `AVPictureInPictureController` on macOS, the browser's `<video>` picture-in-picture (Chromium's, Safari's; not Firefox's, which no page can open) — the system's window showing the video alone with its own controls; elsewhere (Windows, Linux, Android) the activity's, with the video's aspect ratio.

A minimized window keeps composing (frames paused, its effects and lifecycle `STARTED`) as on every desktop; on Wayland too, where a compositor stops a hidden window's frame callbacks.

## Video and HDR

`VideoPlayerSurface` draws the decoder's frames on the GPU as they come: the decoder's own buffers where the platform
gives them (a VA-API dmabuf on Linux, an IOSurface on macOS, a shared Direct3D 11 texture on Windows, an
ImageReader's AHardwareBuffer on Android), converted from YCbCr there with the stream's colors. An HDR video (HDR10, HLG) is tone mapped to the display's SDR white, or shown as
HDR where the display is: `LocalHdrCapabilities.current` says what the window's display shows (its HDR types, peak and
SDR white luminances, `is_hdr()`, `headroom()`), as Android's `Display.getHdrCapabilities()` does, and the window
turns to an HDR color space on its own while an HDR video shows. A player's `VideoOutput::video_color()` (and
`is_hdr()`) tells the video's colors, as media3's `Format.colorInfo`. `KOMPOZ_HDR=0` keeps windows SDR;
`KOMPOZ_HDR=1` takes the display as HDR where the system doesn't say (a Wayland compositor managing HDR);
`KOMPOZ_HDR=extended` tries extended-range output in place of HDR10 on Android 14+ (see the limits).
On the web an HDR video's canvas becomes half floats with WebGPU's extended tone mapping (SDR where the browser has
none).

`VideoPlayerSurface(state, surface_type = VideoSurfaceType::NativeLayer)` (media3's `SURFACE_TYPE_SURFACE_VIEW`;
`Texture`, the default, is `SURFACE_TYPE_TEXTURE_VIEW`) shows the video in a surface of the system's own instead —
Android's SurfaceView behind the window, a Wayland subsurface, the web's `<video>` under the canvas, an AVPlayerLayer
under the macOS view's Metal layer, a DirectComposition visual under the Windows window's UI (the window shown through
DirectComposition while it has one); on X11 a child window over the content cut where the app draws — the decoder's
buffers composited by the system: the least power and copies, but KompozR's clips, transforms, alpha and effects don't
reach the picture. What the app draws over it (the subtitles, the overlay, translucent controls and their shadows)
blends with the picture, except on X11, where a translucent part shows the app's frame there instead. The picture is
scaled as `content_scale` says, as frames drawn as content are: the surface is as big as the picture, centred and cut
by the box where it goes past (Crop), with no black bars of its own (letterboxing shows what is drawn under the
surface). A video stored turned (a phone's portrait clip) shows upright there too, the surface the turned picture's
shape. Where the platform has no such surface the frames are drawn as content.
See [the limits](../../limits.md#video-player) for each platform.

KompozR's own software decoders for VP8 and VP9 (`kompoz-vpx`, for where a platform has no decoder of its own), their
speed and their licence and patent situation: [software video decoders](../../reference/en/software-video-decoders.md);
for AV1 (`kompoz-av1`): [the AV1 decoder](../../reference/en/av1-decoder.md). The renderer draws every frame layout
they give (4:2:0, 4:2:2, 4:4:0 and 4:4:4 at 8, 10 and 12 bits, RGB in planes, monochrome), their planes handed over
as the decoder wrote them.

## Videos KompozR decodes itself

AV1, VP9, VP8 and Theora play on every platform, whatever decoders the device has: where the platform has none for a
video — none for its codec, or none for its profile or depth (a 10-bit AV1 on a phone whose AV1 decoder is 8-bit, a
VP9 profile 2) — KompozR decodes the picture with its own decoders (`kompoz-av1`, `kompoz-vpx`, `kompoz-theora`), on
the CPU, off the UI thread, and hands its frames to the renderer as the decoder wrote them. The player behaves as it
does with the platform's decoder: the sound in sync, exact and key-frame seeks, frames dropped when decoding falls
behind, statistics, thumbnails, and the video track `playable`. `create_media_playback_state(extension_renderer_mode = …)`
(Media3's `EXTENSION_RENDERER_MODE_*`) chooses for each player: `ON`, the default, uses KompozR's decoders only where
the platform can't decode the video; `PREFER` uses them for every video they decode, the same pictures on every
device; `OFF` never (such a video's track is then reported not playable). Each codec family is a KompozR library the
app adds only where it plays that codec itself: `media-codecs-av1` (AV1; its assembly needs nasm to build),
`media-codecs-vpx` (VP8 and VP9) and `media-codecs-theora` (`media-codecs` all of them, the sound ones too). `media`
alone has none: a codec no library is added for plays only where the platform decodes it.

- **Linux**: KompozR's decoders are GStreamer elements of the app's process (`kompozav1dec`, `kompozvp9dec`,
  `kompozvp8dec`, `kompoztheoradec`), so GStreamer plays the rest of the media as ever — the sound, the subtitles,
  adaptive streams.
- **Android**: ExoPlayer gets them as a Media3 extension renderer; the MediaCodec engine shows them against the sound's
  clock. Theora (in Ogg or Matroska), which Android's extractors don't read, plays with its sound. In a native
  SurfaceView (`VideoSurfaceType::NativeLayer`) their frames are shown in a layer of KompozR's in the view's window, HDR
  included: as decoded where the compositor can take them, else drawn into the layer by KompozR's renderer on the GPU
  (with the colour transform and the look, each HDR scene tone mapped to its own peak).
- **Windows**: a Media Foundation decoder of KompozR's, registered in the process, so the codecs play without the
  Store's video extensions. Each player's mode is its own, even with players of different modes open at once, and its
  frames are shown as KompozR decoded them, not as Media Foundation converts them — in a native layer too (drawn there
  by KompozR's renderer), and in thumbnails.
- **macOS**: in MP4 and QuickTime files AVFoundation keeps playing the sound while KompozR decodes the picture
  VideoToolbox can't (VP8; VP9 and AV1 without the Mac's hardware decoder).
- **Web**: the browser's WebCodecs decoder where it has one for the codec, else KompozR's decoders compiled into the
  app's module (Theora on Chrome, AV1 or Ogg on Safari, IVF anywhere), in a decoding worker off the page's thread
  (the file read there by HTTP range requests, so a seek far into a large file downloads only around it); the
  `<video>` (an `<audio>` once KompozR shows the picture) still plays the sound where the browser can, the picture
  following it. HDR frames keep their colours (PQ, HLG, BT.2020 and HDR10's metadata), from WebCodecs too. HLS and
  DASH renditions the browser can't decode (AV1 or VP9 its Media Source Extensions don't take) play through the same
  decoders, and stored downloads play offline from Cache Storage. On a cross-origin isolated page (served with
  `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`, the app built with
  `kompoz web build --threads`) AV1 and VP9 decode on several threads, so 1080p keeps up; elsewhere on the
  worker's one thread. See [the reference](../../reference/en/software-video-decoders.md) for hosting it.
- **Headless**: KompozR's own engine plays these codecs, the same on every machine.

On every platform these frames keep what the decoder says of them: every colour H.273 names (YCgCo, ICtCp, ST 2085, the
chromaticity-derived matrices, film primaries, BT.1361's curve and the others, where the platform's own pipeline has no
name for them), every layout and depth, HDR10's static metadata and each frame's dynamic HDR metadata — HDR10+ and a
Dolby Vision RPU's level 1 in AV1's metadata OBUs, VP9's HDR10+ in WebM's BlockAdditional — so the tone mapping follows
each scene's peak. A Dolby Vision profile 10 video plays its AV1 base in its colours (10.1 as HDR10, 10.4 as HLG).

Where a platform can't read the file's container (WebM, Matroska, Ogg and IVF on macOS; IVF on Windows; an Ogg
Windows doesn't read; IVF or Ogg the browser can't play), KompozR's own engine plays it — its picture and its sound,
the sound decoded by KompozR too (below). See [the limits](../../limits.md#video-player).

## Sounds KompozR decodes itself

Opus, Vorbis, FLAC, MPEG audio (MP3, and Layers I and II) and PCM (WAV's, Matroska's, QuickTime's and MP4's, A-law and
μ-law too) are decoded by KompozR's own decoders (`kompoz-opus`, `kompoz-vorbis`, `kompoz-flac`, `kompoz-mp3`), in
Rust, where the platform can't: the platform's decoder plays first, KompozR's otherwise, under the same
`extension_renderer_mode` as videos (`ON` where the platform has none, `PREFER` always, `OFF` never). They give the
samples the reference decoders give (FLAC and PCM the same samples; Opus checked against libopus with RFC 8251's
`opus_compare`, Vorbis to within a float's rounding of libvorbis, MPEG audio with ISO/IEC 11172-4's full accuracy against mpg123), with each
container's start and end trimming (Ogg's pre-skip and last granule position, Matroska's `CodecDelay` and
`DiscardPadding`, MP4's edit list, LAME's and Xing's gapless headers). What they decode, how they are checked and
their licences: [software sound decoders](../../reference/en/software-sound-decoders.md). Each is a library of its own,
as the video ones are: `media-codecs-opus`, `media-codecs-vorbis`, `media-codecs-flac`, `media-codecs-mp3`.

The lossless and DSD formats of a music library have decoders of KompozR's own too, each a library of its
own: ALAC (`media-codecs-alac`), WavPack (`media-codecs-wavpack`: lossless, and a hybrid file's lossy part), Monkey's
Audio (`media-codecs-ape`: versions 3.95 to 3.99) and DSD (`media-codecs-dsd`: DSF and DSDIFF, DSD64 to DSD512,
converted to PCM of 176.4 kHz, or 192 kHz for DSD of 48 kHz's multiples — half that with
`kompoz::media_codec_dsd::set_pcm_rate(PcmRate::Standard)` — through a linear-phase Kaiser-windowed FIR of 120 dB). KompozR's demuxer reads AIFF and AIFF-C, CAF, `.wv`, `.ape`, `.dsf` and `.dff`
files, and ALAC in MP4 and Matroska; wherever the platform's engine can't play one, KompozR's own engine does (on
Linux too, its sound on PulseAudio or PipeWire). The lossless ones give the samples ffmpeg and `wvunpack` give, bit
for bit. What each decodes and leaves out, the filter's measures:
[lossless and DSD sound](../../reference/en/lossless-sound-decoders.md).

KompozR's own engine reads the sound of Matroska and WebM, Ogg, MP4 and QuickTime, FLAC, MP3, WAV, AIFF, CAF,
WavPack, Monkey's Audio, DSF and DSDIFF files, and plays it on the platform's sound output — Core Audio on macOS,
WASAPI on Windows, PulseAudio (or PipeWire's) on Linux, AAudio on Android, an `AudioContext` on the web —; the picture
follows the sound heard, as ExoPlayer's does. Its sessions have what other engines' have: exact seeks, the volume, the
speed with the pitch kept or following it, the equalizer and loudness, silences skipped, its sound tracks chosen
(`select_track`), audio-only players. Where it plays:

- **macOS**: WebM, Matroska, Ogg and IVF files (AVFoundation reads none), with or without a picture; and a local
  file AVFoundation opens whose sound AudioToolbox doesn't decode (a Vorbis in an MP4; Opus, FLAC or MPEG audio on a
  Mac without their decoders; any of them with `PREFER`), when the engine plays all of it: no picture, an audio-only
  player, or a picture KompozR decodes; and WavPack, Monkey's Audio, DSF and DSDIFF files.
- **Windows**: IVF files, Ogg files where Windows can't read Ogg (no Web Media Extensions), and AIFF, CAF, WavPack,
  Monkey's Audio, DSF and DSDIFF files.
- **Linux**: AIFF, CAF, WavPack, Monkey's Audio, DSF and DSDIFF files, their sound on PulseAudio (or PipeWire's pulse
  server) rather than through GStreamer.
- **Android**: in the MediaCodec engine, the AIFF, CAF, WavPack, Monkey's Audio, DSF and DSDIFF files MediaExtractor
  doesn't read.
- **Web**: a media whose picture KompozR decodes and whose sound the browser can't play (an Ogg on Safari), and a
  sound-only file the browser can't play (these lossless and DSD files among them); decoded in the decoding worker off
  the page's thread, the file read there by HTTP range requests (a seek far into a long recording downloads only
  around it).
- **Headless**: its sound files and videos, the sound decoded and not heard (no output), on a clock at real time.

The platforms' own engines use KompozR's sound decoders inside them, the rest of the media theirs as ever:

- **Linux**: GStreamer elements (`kompozopusdec`, `kompozvorbisdec`, `kompozflacdec`, `kompozmpadec`), ranked above
  GStreamer's decoders with `PREFER`, below them with `ON`, not registered with `OFF`.
- **Windows**: a Media Foundation audio decoder transform (Opus, Vorbis, FLAC, MP3, MPEG audio) registered in the
  process: with `ON` for the codecs Windows has no decoder of, with `PREFER` for all; each player's mode decides for
  its own media.
- **Android**: ExoPlayer's `KompozAudioRenderer`, a Media3 extension renderer placed as the player's mode says (after
  MediaCodec's with `ON`, before it with `PREFER`); the MediaCodec engine decodes with them directly.

AAC, AC-3, E-AC-3, DTS, TrueHD and the other sounds KompozR has no decoder of are left to the platform: where it has
none, their tracks are listed with `playable` false.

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

## Android's media engines

Android has two engines behind the same player. KompozR's own MediaCodec engine is the `media` library's: it uses
only the NDK's MediaExtractor, MediaCodec and AAudio, and its Java side (`:kompoz-media`) carries no AndroidX and no
Media3 — an app that must carry no Google or AndroidX library adds `media` alone and plays files, `content://` and
`fd:` sources (what an "open with" passes, a gallery's MediaStore videos), assets and http(s) media, with the
decoder's hardware buffers on the GPU, HDR10/HLG/HDR10+, Dolby Vision (its decoder, or its compatible base layer),
its tracks and in-stream subtitles, the speed with the pitch kept, loops, seeks, the native layer and thumbnails.
ExoPlayer (Media3) is a library of its own, `media-exoplayer` (kompoz-media-exoplayer, its Gradle module
`:kompoz-media-exoplayer` with Media3's ExoPlayer): it plays adaptive streams (HLS, DASH, Smooth Streaming; the
`media-streaming` feature brings it), downloads media for offline playback and keeps a disk cache. Added, it
registers itself as it is linked and `AndroidEngine::Auto` (the default) picks it; without it `Auto` is MediaCodec,
asking for ExoPlayer fails saying what to add, an adaptive stream opened on the MediaCodec engine fails with a source
error saying it is ExoPlayer's, and a download is refused, saying so in the log. `set_default_android_engine` says the
engine for the whole app and `create_media_playback_state(android_engine = …)` for one player. The system's media
session is `media-control`'s and shows either engine's playback: the framework's own
`android.media.session.MediaSession` with a MediaStyle notification and a `mediaPlayback` foreground service
(`:kompoz-media-session`, no AndroidX: the lock screen, the quick settings, headsets' and Bluetooth's buttons), or
Media3's session with the browsable library for Android Auto, Wear OS and the playback resumption
(`:kompoz-media-session-media3`: `media-session-media3`, which `media-exoplayer` turns on with `media-control`).
`is_media_session_available()` and `is_media_library_available()` say what the platform shows.

Neither engine holds the UI thread while a player opens or goes: a video section scrolled into view and out of it
again keeps the scroll smooth. ExoPlayer's player is built on a thread of its own and handed over to the UI thread
when it is next idle (what the app asks of it meanwhile is done to it then, in order); a player released is stopped
at once, its decoders let go on its playback thread, and released once that thread is done. The MediaCodec engine's
player is a thread of its own from the start.

Both list a media's sound tracks alike, AC-3, E-AC-3 and DTS ones too, each with its codec's MIME type
(`sample_mime_type`, Kotlin's `sampleMimeType`, in Media3's names: `audio/ac3`, `audio/eac3`, `audio/vnd.dts`,
`video/hevc`, …; every platform's engine fills it where it can tell). One the device has no decoder for (DTS on most
phones) has `playable` false in `tracks`: selecting it does nothing, and a video with no other sound plays silent, so
an app can say why. A media whose only sound is such a track and that shows no picture fails alike in both engines:
`VideoPlayerError.CodecError`, its message "format not supported: …" naming the formats (GStreamer's engine does the
same where it has no decoder).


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

## Gapless playlists and crossfades

A playlist's sound items play back to back with nothing between them: the next one is opened ahead and
its sound follows the last one's sample for sample, each file's encoder delay and padding left out — the silence an
MP3 encoder puts before the first sample and after the last (LAME's or Xing's header says how much), an MP4's edit
list or iTunSMPB, Ogg's pre-skip and last granule —, so an album recorded as one plays as one. KompozR's own engine
does so for every format its demuxers read, Android's MediaCodec engine for local items in the same AAudio stream
(MediaExtractor's `encoder-delay` and `encoder-padding`), ExoPlayer as Media3 does, GStreamer's playbin3 on Linux
with its own trimming, and macOS's queue player goes on into the next item without a gap; Windows' Media Foundation
swaps the next item in at the end (opened ahead, not gapless). An item with a picture is opened on its own, never
joined ([the limits](../../limits.md#video-player) say what each engine trims).

`MediaPlaybackState.crossfade` overlaps the items instead: a `MediaCrossfade` of `duration_ms` (at most
`MAX_CROSSFADE_MS`, 12 s) and a `CrossfadeCurve` — `EQUAL_POWER` (the default: the loudness stays even, as music
players do) or `LINEAR`. None, the default, is gapless. KompozR's own engine mixes the two items' samples along the
curve; elsewhere the player plays the next item in a session of its own over the end of the current one, their
volumes faded. The item changes (`current_index`, `on_item_changed`) as the next one starts to be heard.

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

## A live stream served as one file

A live encoder's server often sends its stream as one progressive file over plain HTTP — a fragmented MP4 (CMAF:
H.264 or HEVC and AAC, say) written as it is encoded — with no `Content-Length` (or sent in chunks), its end unknown,
and no byte ranges served. KompozR plays it as Media3 does: the first request asks for no range, and a server that
tells no length or serves no ranges (`Accept-Ranges: none`) is read on that one connection as the stream arrives, its
fragments played as they come; nothing asks for a range or looks for the file's end, and the media's header needs no
sample tables. Such a media is ready with no duration (`duration_ms` 0, Media3's `C.TIME_UNSET`) and isn't seekable:
`is_seekable` (Kotlin's `isSeekable`) is false, as Media3's `isCurrentMediaItemSeekable`, so an app hides its seek bar,
and `seek_to`/`seek_to_millis` leave it where it is. While its bytes are awaited the player is buffering; where the
server closes the connection it ends. Played again after its end, or looped, it is asked of its server anew from its
start. `stop()` releases it, as Media3's `ExoPlayer.stop()` releases the media and its loading: its connection closes
at once (the server's producer sees the client gone and can stop: a phone streaming to a desktop that encodes as it
is read, say), nothing more is read ahead, and the item stays current, at position 0, not playing (`has_media` stays
true, the tracks empty); `play()` then asks its server anew, from its start (a live stream's live edge), loading
meanwhile, as Media3's `prepare()` after `stop()`. A media still opening is released by `stop()` the same way. A
seekable media keeps its session on `stop()` (paused at its start, its first frame shown, played again at once).
An app that seeks in such a stream opens its URL again with the start its server takes (Konrul's `?start_ms=…`,
say).

Every engine that reads the media itself plays it this way: KompozR's MediaCodec engine on Android (the NDK's
MediaExtractor reading the stream as it arrives, Java's connection asking for no range), and KompozR's own software
engine on every platform (its MP4 demuxer reading fragment by fragment, the HTTP client of the platform — libcurl,
WinHTTP, NSURLSession — handing the body over as it arrives). ExoPlayer, GStreamer, Media Foundation and AVFoundation
read such a stream with their own HTTP sources. A media read as it arrives has no thumbnails, and KompozR's demuxer
reads only an MP4 so (see [what KompozR doesn't do](../../limits.md)).

## What a media is

`probeMedia` (Rust's `probe_media`) says what a media is without playing it — what a gallery shows of each video, or an
app needs to know before it opens one. It takes what a player opens (a path, a `file:` URI, an http(s) URL with its
headers; on Android `content://`, `fd:N` and `asset:///` too) and gives a `MediaProbe`, or null when the media can't be
read:

- `durationMs` and the container's `mimeType`;
- `video`: its `width` and `height` as shown (turned, its pixels' shape applied), `rotation`, `frameRate`, `mimeType` and
  RFC 6381 `codecs`, `bitrate`, `bitDepth`, `dynamicRange` (`Sdr`, `Hlg`, `Hdr10`, `Hdr10Plus`, `DolbyVision` with its
  profile and its base layer's compatibility id), `color` and a camera's `logCurve`;
- `audioTracks` (`mimeType`, `channels`, `sampleRate`, `language`, `label`, `isDefault`) and `subtitleTracks`.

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

The UI thread never waits for it. KompozR reads MP4/QuickTime, Matroska/WebM and MPEG-TS files itself, the same on every
platform and their headers alone (a transport stream's start and end; a few range requests over HTTP); other media are asked of the platform, which may tell less:
see [the limits](../../limits.md#video-player).

## A video's cover

`loadVideoThumbnail` (Rust's `load_video_thumbnail`, Nucleus's) gives one frame of a video as an `ImageBitmap`, decoded
apart from any player: a gallery's cover, a seek bar's preview, a chapter's picture. It takes what a player opens (a
path, a `file:` URI, an http(s) URL with its `headers`; on Android `content://`, `fd:N` and `asset:///` too), the
time in milliseconds and `maxSize`, the longer side's bound (320 by default): the frame is scaled down to fit, its shape
kept, never up. It is null when the media can't be read or has no video. A decoder's panic gives null too: a corrupt
video that trips a decoder doesn't take the app down (the standard error warns of it, with the URI and the panic's
message: a decoder panicking is still a bug to report).

`seekMode` says which frame: `SeekMode.EXACT` (the default) is the one a paused player shows at the time, decoded from
the key frame before it; `SeekMode.CLOSEST_SYNC` is the key frame nearest the time, that frame alone decoded — what a
gallery's covers want, much faster where key frames are seconds apart (Android's `MediaMetadataRetriever` calls it
`OPTION_CLOSEST_SYNC`). The frame is as a player shows it: an anamorphic video's pixels stretched to their shape, a
phone's upright clip turned upright, HDR tone mapped for an SDR picture.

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

It suspends while the frame is decoded on a background thread (the UI thread never waits); many covers at once each
decode on their own. The engine that would play the media decodes it, choosing its decoder as it would to play it:
on Linux a GStreamer pipeline of its own (KompozR's AV1, VP9, VP8 and Theora decoders where GStreamer has none for the
stream), on Windows a Media Foundation source reader (KompozR's demuxer and decoders for IVF and Ogg), on macOS
`AVAssetImageGenerator` (KompozR's decoders for what AVFoundation doesn't open), on Android the device's decoder
through MediaCodec (or ExoPlayer's `MediaMetadataRetriever`), on the headless platform KompozR's decoders, on the web a
`<video>` of its own (a media of another origin needs CORS). What a video is without decoding it — its size, length,
HDR — is [`probeMedia`'s](#what-a-media-is).

Both may be called from any thread, as Android's `MediaMetadataRetriever` may: from a coroutine, or from a thread of the
app's own that waits for them with an executor of its own (`block_on`). The platform's engine is the process's, set as
the platform starts, so such a thread decodes and probes exactly as the UI thread would (`probeMedia`'s time limits are
then the wall clock's, and a session it opens runs where its engine's sessions live: ExoPlayer's on Java's main
thread). On such a thread before the platform started there is no engine yet: `loadVideoThumbnail` is null, `probeMedia`
tells only what KompozR reads itself, and that is logged once.

## Log footage and LUTs

A video's colours can be changed beyond what its tags say, on every platform (the web's SDR video too), by the
renderer as it draws the frame:
`state.playback().set_color_transform(…)`. Camera log footage (S-Log3, V-Log, Canon Log 3, LogC3, Apple Log, F-Log)
shows flat, as log, until it is made viewable — `ColorTransform::ToDisplay { curve: None, view: LogView::Sdr }`
takes the curve the media's metadata names (`detected_log_curve()`; say it with `curve: Some(LogCurve::SLog3)` where
the camera doesn't), `LogView::Hdr` gives an HDR view. A grading LUT is a `.cube` file read by `Lut3d::parse_cube`
and applied with `ColorTransform::Lut { lut, stage: LutStage::Display }` (on what the frame shows) or
`LutStage::Input` (on the decoded values, a camera LUT); `ColorTransform::ToDisplayThenLut` does both in one table.

```rust
let lut = Arc::new(Lut3d::parse_cube(&std::fs::read_to_string(path)?)?);
state.playback().set_color_transform(ColorTransform::ToDisplayThenLut { curve: None, lut });
```

Every engine reads what the media's container says the same way: the log curve its camera metadata
names (MP4/MOV boxes, Matroska tags; Apple Log as AVFoundation tags it), the HDR10+ metadata of each frame (its
scene's peak steers the tone mapping; read from the file's own samples where the platform's decoder doesn't hand it
over — not on the web, whose browsers give no frame's metadata) and Dolby Vision, played by the platform's Dolby
Vision decoder, else by its compatible base layer; a profile 5 stream on a device without a Dolby Vision decoder is a
`VideoPlayerError::CodecError` saying so, never a picture in wrong colours. `kompoz_video::container::probe`
gives an app the same reading of a file (`ContainerColor { log, dolby_vision, hdr10plus }`), to say what a library's
videos are before they play.

## Editing and exporting video

`kompoz::media_transformer` is Media3's Transformer (`androidx.media3.transformer`), with Media3's names: a
`Composition` of `EditedMediaItemSequence`s of `EditedMediaItem`s, exported to an MP4 file on a thread of its own.
`kompoz::media_effect` has its effects (`androidx.media3.effect`); a player draws the same effects while it plays.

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
    on_completed: Some(Box::new(|_, result| println!("{} bytes", result.file_size_bytes))),
    on_error: Some(Box::new(|_, _, e| println!("{e}"))),
    ..ListenerFns::default()
})).build();
transformer.start(composition, "/sdcard/Movies/out.mp4");
// transformer.get_progress(&mut holder) == ProgressState::Available: holder.progress is 0..100
// transformer.cancel(): stopped, the file deleted, no listener told
```

- **Timeline.** The items of a sequence follow one another, each clipped (`ClippingConfiguration`) and at its speed
  (`ConstantSpeedProvider`, or a `SpeedProvider` changing it over time: 0.25× to 4×, the sound stretched with its
  pitch kept). Every sequence with video is a layer of the picture (below); every sequence's sound is mixed. A
  looping sequence (background music) repeats until the longest one that doesn't loop ends;
  `set_audio_fade_out_at_end(duration_us, DefaultGainProvider::FADE_OUT_LINEAR)` fades it out over the
  composition's end. `set_remove_audio` / `set_remove_video` leave a track out.
- **Gaps and a timeline's starts.** `EditedMediaItemSequence::Builder(…).add_gap(duration_us)` (Media3's `addGap`)
  leaves its layer empty (black where nothing is under it) and its sound silent for that long.
  `EditedMediaItemSequence::from_timeline(vec![(start_us, item), …])` (KompozR's) places each item at its start in
  the output's time (after its speed): a gap where it starts after the item before ends, within about one output
  frame taken as touching it; starting before it ends is the export's error (`ERROR_CODE_FAILED_RUNTIME_CHECK`)
  unless the item comes in with a transition at least that long.
- **Several tracks.** The video sequences are layers: sequence 0 on top, each later one under the ones before
  (Media3's `DefaultVideoCompositor` order), on black. `Composition::Builder(…).set_video_compositor_settings(s)`
  (Media3's `VideoCompositorSettings`: `output_size(input_sizes)`, `overlay_settings(input_id, t)` giving a
  `StaticOverlaySettings` — anchors, scale, rotation, alpha) places them; the default is Media3's (the first input's
  size, every input centred at its own size). `TrackLayout::new(output_size, vec![TrackPlacement::new(rect)…])`
  (KompozR's) is the usual editor's: each track in a rectangle of fractions of the picture (`0..1`), its frame fitted
  (`ContentScale::Fit`, `Crop`…) after the item's own effects (crop, rotation), clipped to it, with an alpha;
  `TrackPlacement::hidden()` hides one. `input_id` and `TrackLayout`'s `tracks[i]` count the video sequences only
  (a sequence with no video item — music — is no input); a track without a placement is full screen, an extra
  placement unused. A hidden track (or one of alpha 0) opens no video decoder: its sound still plays.
- **Transitions.** `EditedMediaItem::Builder(…).set_transition_in(Transition::new(kind, duration_us)?)` (and
  `set_transition_out`; KompozR's, Media3 has none) with `TransitionKind::Crossfade`, `FadeToBlack`, `SlideLeft` or
  `SlideRight`, 0.2 s to 2 s. Between two items of a sequence the incoming one starts that long before the other
  ends: a crossfade dissolves (the sound crossfaded with equal power, over each item's own volume), a fade to black
  takes the first to black over the first half and the second from it over the second (the sound out, then in), a
  slide pushes the first out as the second comes in, both clipped to the track. An item coming in after a gap or
  going out before one transitions against the layers under it (a crossfade fades it in over them, a fade to black
  touches that layer only, a picture in picture slides inside its rectangle).
- **Frame rate.** One video sequence without gaps or transitions keeps its source's frames and their times.
  Otherwise the export draws on its own clock: `Composition::Builder(…).set_frame_rate(fps)`, by default the
  first video's rate (at most 60), each layer showing its frame at or before each tick. Only the items on screen
  have a decoder open.
- **Composition effects.** `Composition::Builder(…).set_effects(effects)` are drawn once over the composited
  picture (a `Presentation` there sizes the output, a colour effect or an overlay covers every layer); an item's own
  effects are drawn on its layer before it is placed.
- **Video effects.** `ScaleAndRotateTransformation`, `Presentation` (a size, an aspect ratio, fit, crop or stretch),
  `Crop`, `MatrixTransformation`, `RgbMatrix` (`RgbAdjustment`, `RgbFilter`, `Contrast`, `Brightness`),
  `HslAdjustment`, `SingleColorLut` (a `.cube` file, 33³ or any size) and `OverlayEffect` with `TextOverlay` and
  `BitmapOverlay`, static or changing with the time, placed by `StaticOverlaySettings` and shown in a time range
  (`TextureOverlay::with_time_range`). The colour effects are baked into one table the renderer applies; geometry
  and overlays are drawn by KompozR's GPU renderer. In Kotlin's syntax each effect class is an `Effect` where one
  is taken, and `TextOverlay` and `BitmapOverlay` are `TextureOverlay`s, as in Kotlin
  (`setVideoEffects(listOf(HslAdjustment.Builder().adjustSaturation(-100f).build(), Presentation.createForHeight(720)))`,
  Guava's `ImmutableList.of(…)` too); the umbrella crate's prelude has the effect and transformer classes.
- **HDR.** `Composition::HDR_MODE_KEEP_HDR` (the default) keeps PQ and HLG video HDR: the output is HEVC Main 10 in
  the input's transfer with its HDR10 metadata, and a `.cube` look made for SDR is applied to the light in SDR's
  range and back (highlights past SDR white keep their brightness). `HDR_MODE_TONE_MAP_HDR_TO_SDR_USING_OPEN_GL`
  (or `…_USING_MEDIACODEC`) tone maps to SDR. Where the device can't encode HEVC Main 10 the export tone maps and
  says so in `Listener::on_fallback_applied`.
- **Audio.** `Effects`' audio processors run on each item's sound (`ChannelMixingAudioProcessor` with a
  `ChannelMixingMatrix`, `SonicAudioProcessor`, `GainProcessor` with a `DefaultGainProvider` — Media3's, fades in
  and out at given times, `FADE_IN_LINEAR`, `FADE_OUT_EQUAL_POWER`… or the app's own `FadeProvider` —, or one of the
  app's own `AudioProcessor`); the composition's on the mix. The output is AAC at the first item's rate, mono or
  stereo.
- **Shared looks.** A `SingleColorLut` is shared, not copied: its clones (one look on many items) are one table and
  one texture on the GPU. `SingleColorLut::from_values(size, values)` (KompozR's) makes one from its colours
  (`r, g, b` each, red fastest) without writing `.cube` text.

```rust
use kompoz::graphics::Rect;
use kompoz::media_transformer::*;

// A face in the top right corner over two clips crossfading, a pause between them and the next, music faded out.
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
- **Output.** MP4 with H.264 (`VIDEO_H264`, the default) or HEVC (`set_video_mime_type(VIDEO_H265)`), by the
  device's encoders (hardware ones where it has them; another format when the one asked for has none, said in
  `on_fallback_applied`). The listeners are told on the UI thread; without one (a tool, a test)
  `wait_for_completion()` waits and tells them on the calling thread.
- **Fragmented MP4, as it is made.** `set_muxer_factory(InAppFragmentedMp4Muxer::Factory(fragment_duration_ms))`
  (Media3's `Muxer.Factory`; `InAppMp4Muxer::Factory()` is the default, an MP4 file) writes fragmented MP4: the
  initialization segment (`ftyp`, `moov`), then fragments (`moof`, `mdat`) of about that duration, each starting at
  a key frame (the video is encoded with one each fragment duration; 2 s where none is given). `start` writes them
  into the file as they are made; `start_to_stream(composition, stream)` hands them to an `impl Write + Send` of the
  app's — a socket, an HTTP response's body, a channel's sender — and `start_to_file_and_stream` to both. Each piece
  (the initialization segment, then each fragment) is written whole in one `write_all` and flushed, on the export's
  thread, as soon as it is made, so a server sends it at once and a player starts before the export ends. The stream
  refusing a piece (the client gone) ends the export with `ERROR_CODE_MUXING_FAILED`; `cancel()` stops it.
- **Starting far into a video.** A clip's start (`ClippingConfiguration::set_start_position_ms`) is reached by
  seeking to the key frame before it, on every platform: the export decodes only the pictures from that key frame on,
  never the media from its beginning. A player seeking in a stream it is being sent (fragmented MP4 carries no index
  of its fragments) is the app starting another export from the new position.

```rust
use kompoz::media_effect::*;
use kompoz::media_transformer::*;

// A desktop video shrunk to 720p H.264 and AAC, streamed from where the phone asks, as it is made.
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
    transformer // (the client gone, or a seek: transformer.cancel())
}
```
- **Preview.** `VideoPlayerState::set_video_effects(effects)` (ExoPlayer's `setVideoEffects`) draws a playing video
  through the same effects, HDR kept HDR — in `VideoPlayerSurface`'s texture mode (the default), and in its native
  layer where KompozR draws into it (Windows; on Android the frames of KompozR's decoders), not where the platform's
  decoder shows its frames itself.
- **Previewing a composition.** `CompositionPlayer` (Media3's) plays a `Composition` as the export draws it — every
  track a layer, the transitions, gaps, the items' and the composition's effects, every sequence's sound mixed with
  its gains and fades — through the export's own pipeline (the platform's decoders, KompozR's GPU renderer). It is a
  `VideoPlayerState`: `VideoPlayerSurface` shows it, and its position, play, pause, seeks, loop and volume are the
  state's. `remember_composition_player(|| CompositionPlayer::Builder())` makes one for as long as the composition
  holds it (`CompositionPlayer::Builder()…build()` and `release()` outside one).
  - `set_composition(c)` opens the composition, paused on its first frame; set again with each edit, it keeps the
    position and every decoder of the items whose media and clipping stayed the same: an item's effects, speed,
    volume, place or transitions changed reopen none (a colour slider's drag draws the paused frame again, nothing
    decoded). The sound is mixed again from the position only where it changed. `set_composition_from(c, ms)`
    starts at a position.
  - Paused, the last frame stays shown. A seek decodes forward where it lands a little after the frame showing,
    else seeks the decoder. `set_scrubbing_mode_enabled(true)` (Media3's) while a slider is dragged: playback held,
    each seek showing the key frame at or before it; `false` shows the exact frame and plays again if it played.
  - `Builder().set_max_height(720)` (the default; the composition laid out at its size and drawn smaller) and
    `set_frame_rate(30.0)` (15 on a weak device): the pictures are always SDR (HDR video tone mapped — the export
    keeps it HDR). A picture drawn too late for its time is dropped, counted in `stats().dropped_frames` and told by
    `CompositionPlayerListener::on_dropped_video_frames(count, elapsed_ms)` (Media3's `AnalyticsListener`'s) about
    each second while it drops: the app can lower the rate or the layers.
  - A media whose decoder can't be opened (a file gone, a device out of hardware decoders) is left out — its items
    show nothing and are silent — and told by `on_media_left_out(uri, message)`; the preview goes on. A composition
    that can't be previewed at all (its timeline wrong) is `on_player_error`, the one before it kept.

```rust
use kompoz::media_player::{VideoPlayerState, VideoPlayerSurface};
use kompoz::media_transformer::*;
use kompoz::prelude::*;
use std::rc::Rc;

// An editor's preview: the composition set again at each edit (a brightness slider's drag redraws the paused frame,
// no decoder reopened), a scrub bar seeking key frames while it is dragged.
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

The export runs on Android (MediaCodec and MediaMuxer), Linux (GStreamer), Windows (Media Foundation's source reader,
encoders and sink writer) and macOS (AVFoundation's AVAssetReader and AVAssetWriter, VideoToolbox's and AudioToolbox's
encoders); other platforms tell the listener's `on_error` it isn't supported there yet (see the limits). Fragmented
MP4 is KompozR's own muxer's on Android and Linux (MediaMuxer and GStreamer's `mp4mux` write no fragments an app
can have as they are made), Media Foundation's fragmented MP4 sink on Windows and AVAssetWriter's segments on macOS
11 and later; the [fragmented MP4 reference](../../reference/en/fragmented-mp4.md) says what each writes. The
composition player previews on the same platforms, through the same decoders.

## mpv in the window

`kompoz::mpv` plays with [mpv](https://mpv.io) instead of KompozR's own media engine: every format, filter, subtitle
renderer and option mpv has, its picture inside the app's window. libmpv isn't linked: it is loaded as the app runs
(`libmpv.so.2`; `libmpv-2.dll` on Windows; `libmpv.2.dylib` on macOS, Homebrew's places too), so an app builds and
runs where it isn't installed, and says so there. On Linux an app's AppImage and Flatpak ship their own libmpv
beside the program (`kompoz package linux`; built without chosen codecs with the manifest's
`mpv = { codecs_left_out = ["hevc", "vvc"] }`), loaded first; on Windows its folder and zip ship `libmpv-2.dll`
beside the program (`kompoz windows-dist` and `package windows` with `--mpv`: see the tools chapter's
packaging), which Windows loads first. `KOMPOZ_MPV_LIBRARY=<file>` loads another file, `KOMPOZ_NO_MPV=1` none.

`rememberMpvPlayerState(options)` makes an mpv instance for as long as the composition holds it (its options set
before it starts, over KompozR's defaults), `MpvPlayer(state)` shows its video. The state follows mpv's properties as
states a composition reads (`timePos`, `duration`, `progress`, `isPaused`, `isPlaying`, `eofReached`, `isIdle`,
`isBuffering`, `isSeekable`, `volume`, `isMuted`, `speed`, `videoWidth`, `videoHeight`, `mediaTitle`, `path`), and
`property(name)` any other one, observed from its first read. Its controls are mpv's commands: `load`, `append`,
`play`, `pause`, `togglePause`, `stop`, `seekTo`, `seekBy`, `seekToPercent`, `next`, `previous`, and setting `volume`,
`isMuted`, `speed`, `isPaused`. For the rest, mpv's own API: `command(listOf(…))` and `setProperty(name, value)`
(values are `MpvNode`s: strings, flags, numbers, lists and maps), `commandAsync` awaiting a command's result,
`events` (a flow of mpv's events: file loaded, end of file and why, seeks, log messages…), and `state.mpv` for the
instance itself. A command mpv refuses, or a file it can't play, is the state's `error`.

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

How the picture is shown is `surfaceType`, as `VideoPlayerSurface`'s:

- **`MpvSurfaceType.Texture`** (the default): mpv's render API draws each frame at the size it is shown at, into a
  picture KompozR draws as its content — clipped, faded, transformed and drawn over like anything else. On Linux it
  draws with OpenGL into dmabufs KompozR's Vulkan renderer imports (no copy; on the renderer's GPU), else into a
  texture read back into memory; on Windows and macOS mpv's software renderer draws it (the CPU's: fine for small
  videos, slow for large ones). `state.videoOutput` says which.
- **`MpvSurfaceType.NativeLayer`**: the picture in a native layer of the window's, composited by the system, the
  composable a hole over it (what the app draws over it shows over the picture; KompozR's clips, transforms and alpha
  don't reach it). On X11 it is mpv's own window inside the layer (mpv's `wid`: its own video output, its own
  timing and hardware decoding); on Wayland a subsurface of the layer's that mpv's render API draws into through EGL.
  Elsewhere, or where the layer can't be made, it is `Texture`.

One `MpvPlayer` shows a state's video at a time (mpv has one video output); while none shows it, mpv plays on
without a picture (`vo=null`). Hardware decoding is mpv's (`hwdec=auto-safe` by default); mpv's own keyboard and mouse
bindings and on-screen controller are off: the app's UI drives it. Its sound is listed in the system's mixer under
the app's name (`audio-client-name`, mpv's "mpv" otherwise; an `audio-client-name` option of the app's wins). mpv is a desktop player: on Android and the web
`load` fails, `isMpvAvailable()` is `false` and `mpvUnavailableReason()` says why (KompozR's own engine plays there).

## Folders watched, the user's folders, files shown, full screen

`FolderWatchEffect(path) { events -> … }` (the `kompoz-folder-watch` library, feature `folder-watch`) follows a folder
while the composition holds it: files and folders created, removed, modified and renamed in it (`recursive = true`: in
its subfolders too), as the system tells them — inotify on Linux and Android, `ReadDirectoryChangesW` on Windows,
FSEvents on macOS. A burst is told at once after a quiet moment
(`debounceMs`, 100 by default), a file's events joined (made then written: made; made then removed: nothing), a
rename's two names paired (`FolderEvent.Renamed(from, to)`). `FolderEvent.Overflowed` says the system lost count: look
at the folder again. A folder that can't be watched (not there, not allowed, not on this platform: the web) is
`onError`'s. `FolderWatcher(folder, options, onEvents)` is the same outside a composition, stopped by `stop()`.

`userDirectory(UserDirectory.Pictures)` names one of the user's folders (`Home`, `Desktop`, `Documents`, `Downloads`,
`Music`, `Pictures`, `Videos`, `Templates`, `Public`), null where the platform has none: on Linux `user-dirs.dirs`'s
(in the user's language: `~/Resimler`), on Windows the Known Folders (where the user moved them), macOS's, and
Android's shared public folders.

`showInFolder(paths)` opens the file manager with the files selected — `org.freedesktop.FileManager1` over D-Bus on
Linux (else the folder opened), Explorer, Finder — and `openUriForResult(uri)` opens a link or a file with what the
system has for it; both suspend until the system answers and give a `Result`: `ShellError.NotFound`, `NoHandler`
(nothing opens it), `Unsupported` (Android and the web can't show a file in its folder), `Failed`.

`LocalWindowFullscreen.current` takes the window full screen from its content (`isFullscreen = true`, `toggle()`;
back as it was placed before), and `FullscreenEffect()` holds it full screen while it is composed (a video's page). On
the web it is the Fullscreen API (from a press, as browsers ask), on Android the system bars hidden (immersive: a
swipe shows them a moment).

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

Rust's names: `FolderWatchEffect`, `FolderWatcher::start`, `FolderEvent` (its variants hold `PathBuf`s; `path()`,
`from()` and `to()` are Kotlin's text), `user_directory` (`user_directory_path`: a `PathBuf`), `show_in_folder`,
`open_uri_for_result`, `LocalWindowFullscreen`, `FullscreenEffect`. A platform of your own gives its backends with
`set_folder_watch_backend`, `set_user_dirs_backend` and `set_shell_backend`.

## Archives

The `archive` library (features `archive-zip`, `archive-tar`, `archive-gz`, `archive-xz`, `archive-zst`, and
`archive-write` for making them: each format only where the app names it) opens an archive and lists it like a
folder, reads a file of it, unpacks one entry, a selection or all of it, and makes zips and tars (plain or
compressed) of files and folders. `Archive.open(path)` takes a zip, a tar, a `.tar.gz` / `.tar.xz` / `.tar.zst` or a single compressed
file by its first bytes; `list(folder)` gives what a folder holds (the folders its paths imply too), `readFile(path)`
a file's bytes. `extract(selection, into, options, observer)` puts each selected entry under its own name, as a file
manager drags it out, and asks the observer what to do with a name taken (keep both by default: "share (2)") and with
an entry that fails (retry, skip or abort), telling it the progress and asking it whether to cancel. Each file is
written under a hidden part name and renamed when whole. `create(sources, target, format, options, observer)` makes
an archive the same way. The observer is called on the operation's thread: an app runs it on a worker thread.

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

`Format.TarZst.isAvailable()` and `canCreate()` say what this build reads and writes. Paths leaving the folder, links
pointing out of it and archives unpacking to more than their `Limits` are refused. The formats, the Zstandard
encoder's ratio and the safety rules: [the archives reference](../../reference/en/archives.md).

## Another app opened

`openApp(packageName)` opens another installed app the way the launcher does — Android's
`context.packageManager.getLaunchIntentForPackage(packageName)` started with `FLAG_ACTIVITY_NEW_TASK` and no extras —,
so an app that is running comes to the front as it was left (an app that has just sent another one a message brings
it forward). It answers at once, called from a click or an effect: `OpenAppResult.Opened`; `NotFound` when the app
isn't installed, has no launcher activity, or isn't visible to yours; `Failed` with the system's words (a
`SecurityException`, or a name that isn't a package name; `com.example.gallery` is one); `Unsupported` on the desktops and
the web, which have no apps by package name. From Android 11 on an app sees only the apps it declares: name each one
it opens in its `Cargo.toml`, and the kompoz tool puts it in the manifest's `<queries>` (the manifest standard's
`android.queries.packages`; never `QUERY_ALL_PACKAGES`):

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

Rust's names: `open_app` (any `AsRef<str>`), `OpenAppResult` (`Failed(String)`). A platform of your own answers it
with `ShellBackend::open_app` (`Unsupported` where it doesn't).

## Another app's screen started

The `kompoz-intent` library (feature `intent`; `broadcast` brings it too, its `Intent` being this one) starts another
app's screen the way Android code does: an `Intent` — its action (`Intent.ACTION_VIEW`, `ACTION_SEND`, `ACTION_DIAL`,
an app's own), its data's URI and MIME type (`Intent(action, uri)`, `setData…`, `setType`, `setDataAndType`), the
package or the activity it is for (`setPackage`, `setClassName(package, class)`, `setComponent(ComponentName(…))`),
its categories, flags (`addFlags`) and extras (`putExtra(name, value)` of a string, an `Int`, a `Long`, a `Boolean`, a
`Double`, an array of strings or a bundle; `putStringArrayListExtra`) — started with `context.startActivity(intent)`
(`LocalContext.current`'s) or `startActivity(intent)`. It answers at once with a `StartActivityResult`: `Started`;
`NoActivity` when no app takes it (Android's `ActivityNotFoundException`); `Failed` with the system's words (a
`SecurityException`: an activity that isn't exported); `Unsupported` on the desktops and the web, which have no apps
by intent (`isStartActivityAvailable()` says so beforehand, so the app hides what would start one). The activity
starts in a task of its own (`FLAG_ACTIVITY_NEW_TASK`, as `openApp` and `openUri` start theirs); a `file:` URI is
given as a `content:` URI of KompozR's file provider that the app started may read. Where several apps take an
implicit intent and none is the default, the system asks the user which.

`resolveActivity(intent)` says what starting it would do, without starting it: `IntentResolution.Package` with the
activity's `ComponentName` (the only app that takes it, the default the user chose, or the explicit component),
`Chooser` (several, none the default: the system would ask) or `None` (nothing would start). `queryIntentActivities(intent)`
lists every activity that takes it — its `component`, `label` and `isDefault` —, the default first. From Android 11
on, these two see only the apps the app declares: starting an implicit intent needs nothing, but an app that asks
which apps take one names the intent in its `Cargo.toml`, and the kompoz tool writes it into the manifest's
`<queries>` with Gradle and without it (the manifest standard's `android.queries.intents`, beside `packages` and
`providers`):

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

Rust's names: `Intent::with_action(Some(action))` and `with_action_and_data(Some(action), Some(uri))` (Kotlin's two
constructors), `set_type(Some(…))`, `get_type()`, `put_extra(name, value)` (any `IntentExtra`: `&str`, `String`,
`i32`, `i64`, `bool`, `f64`, `Vec<String>`, `Bundle`), `ContextActivities::start_activity`. The same `Intent` and
`IntentFilter` (data types too: `addDataType("image/*")`) are kompoz-broadcast's. A platform of your own answers
through `PlatformActivities` (`set_activities_backend`); a test installs apps with `FakeActivities` (each a
`FakeActivity`: its component, label and `IntentFilter`s, whether it is exported, the default, visible to the app)
and reads what was started (`started()`).

## Open with

The `kompoz-open-with` library (feature `open-with`) is a file's "Open with" menu as the system has it.
`appsFor(path)` suspends until the system answers with the apps that open the file — each an `AppInfo`: its `id`
(what the calls below take), `name` (in the user's language), `icon` (`AppIcon.Named` an icon theme's name,
`AppIcon.File` an image file, `AppIcon.Pixels` RGBA pixels) and `isDefault` —, the default first; the type is the
file's (`mimeTypeOf(path)`: on Linux the desktop's shared MIME database, its contents deciding). `appsForMimeType(mime)`
is the same for a type, without a file. `openWith(appId, paths)` opens files with one of them (several at once where
the app takes several), `chooseAppFor(path)` shows the system's own "choose another app" dialog, which opens the file
with the app the user picks (`OpenWithError.Cancelled` if none is), and `setDefaultApp(appId, mime)` makes an app the
one files of a type open with. Each gives a `Result`: `OpenWithError.NotFound` (the file isn't there), `NoSuchApp`,
`Unsupported`, `Failed` with the system's words.

Not every system does all four: `isOpenWithAvailable(OpenWithFeature.ChooseApp)` (`AppsFor`, `OpenWith`, `ChooseApp`,
`SetDefault`) says whether this one does, so a menu shows only what works. On Linux the apps are the desktop's
`.desktop` files and `mimeapps.list` associations (every XDG location, the desktop's own lists first, as GIO reads
them), started from their `Exec` lines (or over D-Bus where they are D-Bus activatable); a sandboxed app (Flatpak,
Snap) sees no apps and has the portal's chooser alone. Windows lists the shell's handlers and shows its "Open with"
dialog, macOS asks NSWorkspace (its chooser an open panel of the Applications folder), Android lists the activities
that view the file and shows its chooser (the file given as a `content://` URI the app may read); Windows and Android
don't let an app make itself or another the default (`SetDefault` unavailable). The web has none of them.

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

Rust's names: `apps_for` (any `Into<PathBuf>`), `apps_for_mime_type`, `open_with(app_id, paths)` (any iterable of
paths), `choose_app_for`, `set_default_app`, `mime_type_of` (any `AsRef<Path>`), `is_open_with_available`,
`AppInfo`, `AppIcon`, `OpenWithFeature`, `OpenWithError`. A platform of your own (or a test) answers them with an
`OpenWithBackend` given to `kompoz::open_with::set_open_with_backend`; Linux's backend is public too
(`open_with::linux::DesktopApps`, with the `desktop_entry` and `mimeapps` readers), for a launcher or file manager of
your own.

## Sharing

The `kompoz-share` library (feature `share`) hands files and texts to the system's share sheet, which sends them to
the app, contact or device the user picks there. `share(items, title)` shares a list of `ShareItem.File(path)` and
`ShareItem.Text(text)` in their order (`title` the sheet's, where the system shows one); `shareFiles(paths)` and
`shareText(text)` are its short forms. Each suspends until the sheet shows what was given and gives a `Result`:
`ShareError.NotFound` (a file that isn't there, or a folder), `Unsupported`, `Failed` with the system's words. What the
user does in the sheet then (which app, or none) isn't told: not every system says. The sheet is shown over the window
of the composition the coroutine was launched from (`rememberCoroutineScope`).

`isShareAvailable()` says whether this system has a share sheet, so that a "Share" button is shown only where it
works. Android has one: the files go as `ACTION_SEND` (one) or `ACTION_SEND_MULTIPLE` (several), each a `content://`
URI of KompozR's own file provider that the app chosen may read (a `content://` document the picker gave is passed as
it is), through the system's chooser. Windows 10 and later have the window's share sheet (`DataTransferManager`), macOS
its sharing picker (`NSSharingServicePicker`, where the pointer is). Linux has no share sheet common to its desktops,
nor have the web and the headless platform: `isShareAvailable()` is false there.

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

Rust's names: `share(items, title)` (`title` an `Option<String>`), `share_files` (any iterable of paths),
`share_text`, `is_share_available`, `ShareItem`, `ShareError`. A platform of your own (or a test) answers them with a
`ShareBackend` given to `kompoz::share::set_share_backend`.

## The trash

The `kompoz-trash` library (feature `trash`) is the system's trash, as a file manager uses it.
`moveToTrash(paths)` moves files and folders there (all of them, or none past the first that fails),
`trashedItems()` lists what the trash holds — each a `TrashItem`: its `name`, `originalPath` (where it was),
`deletedAt` (milliseconds since 1970), `size` (a folder's whole), `isDirectory` and an `id` of the system's —, the
latest first. `restoreFromTrash(item)` puts an item back where it was and gives the path; where something is there now
it fails with `TrashError.AlreadyExists` (the place taken) and leaves the item in the trash, so the app asks the user
and calls `restoreFromTrashTo(item, path)` with another place (or with the same, once the other file is out of the
way). `deletePermanently(items)` deletes items for good, `emptyTrash()` all of them. Each gives a `Result`:
`TrashError.NotFound` (no such file), `NoTrash` (the file's disk has no trash: delete it for good instead, after
asking), `NoSuchItem` (the item is gone from the trash meanwhile), `Cancelled` (the user said no to the system's
question), `Unsupported`, `Failed` with the system's words.

`isTrashAvailable(TrashFeature.Restore)` (`MoveToTrash`, `List`, `Restore`, `RestoreTo`, `DeletePermanently`,
`Empty`) says what this system does. On Linux the trash is the freedesktop.org Trash specification's, as GNOME's,
KDE's and other file managers share it: the home trash (`$XDG_DATA_HOME/Trash`) for the files of the home's disk, and
on another disk the disk's own (`$topdir/.Trash/$uid` where the administrator made a sticky `.Trash`, else
`$topdir/.Trash-$uid`), each item a file in `files/` and its `.trashinfo` in `info/` (the original path
percent-encoded, the deletion time), folders' sizes kept in `directorysizes`. Windows uses the Recycle Bin (the shell's
own move, the Explorer's undo included), macOS the Finder's trash (which doesn't tell where an item was: there
`Restore` is unavailable and `restoreFromTrashTo` puts an item where the app says; listing `~/.Trash` needs Full Disk
Access). Android has a trash for media alone (Android 11 and later): MediaStore's trashed photos, videos and sounds,
which the system deletes after 30 days; the app's own media go there, back and away at once, another app's after the
system asked the user. Another kind of file has no trash there (`NoTrash`). The web has none.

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

Rust's names: `move_to_trash` (any iterable of `Into<PathBuf>`), `trashed_items`, `restore_from_trash`,
`restore_from_trash_to(item, path)` (any `Into<PathBuf>`), `delete_permanently` (any iterable of items),
`empty_trash`, `is_trash_available`, `TrashItem`, `TrashFeature`, `TrashError`. A platform of your own (or a test)
answers them with a `TrashBackend` given to `kompoz::trash::set_trash_backend`; Linux's is public too
(`trash::freedesktop`: `FreedesktopTrash`, and the specification's `Trash`, `Trashed`, `trashes`, `move_to_trash`,
`list`, `restore`, `erase`, `empty`), for a file manager's own trash view.

## The desktop's file manager, a terminal, the wallpaper, the device kept awake

Four small libraries for what a file manager, a photo viewer or a long job asks of the desktop, each its own feature
(an app builds only what it adds) and each saying first whether this system has it, so a menu shows only what works.

`kompoz-file-manager-service` (feature `file-manager-service`) makes the app the desktop's file manager: while
`FileManagerService(onRequest = …)` is composed (at the app's root) the app serves `org.freedesktop.FileManager1`
on the session bus, so every app's "Show in folder" — a browser's downloads, an editor's, the desktop's own — comes
to it as a `FileManagerRequest` on the UI thread: its `kind` (`ShowFolders`, `ShowItems`: the files selected in
their folders, `ShowItemProperties`), its `uris` as given and `paths()` the local ones, and the caller's
`activationToken` (what lets the window take the focus on Wayland). Only one app serves the name: where another file
manager has it the service logs why and serves nothing (`replaceExisting = true` takes it where that manager allows
it); `serveFileManager(replaceExisting, onRequest)` is the same without a composable (the requests on the service's
own thread). For the bus to start the app when it isn't running, its packages carry a service file: name
`org.freedesktop.FileManager1` in `linux.dbus_services` ([manifest](../../reference/en/manifest.md#started-by-the-bus-linux))
and `kompoz package linux` writes it into the .deb, the .rpm, the AUR package and the .tar.gz. A Flatpak serves the
name while it runs (the tool's asks for it) but isn't started for it, an AppImage has no service file (see the
limits). Linux only:
`isFileManagerServiceAvailable()` is false elsewhere (Windows, macOS and Android have no such name to serve).

`kompoz-terminal` (feature `terminal`) is "Open terminal here": `openTerminal(folder)` starts the user's terminal in
the folder, `defaultTerminal()` says which one that is (a `TerminalApp`: its `name`, `program`), and
`isTerminalAvailable()` whether there is one at all. On Linux it is `xdg-terminal-exec` where installed, else
`$TERMINAL`, else the desktop's own setting (KDE's `TerminalApplication`, GNOME's, Cinnamon's and MATE's GSettings,
COSMIC's, Xfce's helpers), else `x-terminal-emulator`; Windows starts Windows Terminal (`wt -d`), else the console;
macOS Terminal.app. Android and the web have none (`TerminalError.Unsupported`); no terminal found is
`TerminalError.NoTerminal`.

`kompoz-wallpaper` (feature `wallpaper`) is "Set as wallpaper": `setWallpaper(path, target)` makes a picture the
wallpaper of `WallpaperTarget.Desktop`, `LockScreen` or `Both`, suspending until the system has it (the portal may
ask the user: `WallpaperError.Cancelled` if they refuse). `isWallpaperTargetSupported(target)` says which targets
this system lets an app set: KDE Plasma (its shell, the lock screen's `kscreenlockerrc`), Windows
(IDesktopWallpaper, the lock screen's personalization settings) and Android (WallpaperManager; the
`SET_WALLPAPER` permission comes with the library) set each; GNOME, Cinnamon, MATE, COSMIC and macOS have no lock
screen picture of its own (theirs is the desktop's), so `LockScreen` alone isn't offered and `Both` is the desktop's;
another desktop, and a sandboxed app (Flatpak, Snap), asks the desktop portal.

`kompoz-wake-lock` (feature `wake-lock`) keeps the device awake while a long job runs (a copy, a backup, an export):
`acquireWakeLock(reason)` gives a `WakeLock` — the system doesn't sleep, the screen may still turn off, as Android's
partial wake lock — until `release()` (or until it is dropped); `isHeld` says whether it still is, and the reason
is what the system shows (KDE's and GNOME's power applets, `powercfg /requests`, `pmset -g assertions`). Linux asks
logind (`Inhibit("sleep")`), a sandboxed app the portal; Windows sets a power request, macOS an IOKit power
assertion, Android a `PARTIAL_WAKE_LOCK` (the `WAKE_LOCK` permission comes with the library). The web has none
(`isWakeLockAvailable()` false).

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

Rust's names: `FileManagerService` (and `serve_file_manager`, `FileManagerServer`: dropped, the name given back),
`FileManagerRequest`, `FileManagerRequestKind`, `is_file_manager_service_available`; `open_terminal` (any
`AsRef<Path>`), `default_terminal`, `is_terminal_available`, `TerminalApp`, `TerminalError`; `set_wallpaper` (any
`Into<PathBuf>`), `is_wallpaper_target_supported`, `WallpaperTarget`, `WallpaperError`; `acquire_wake_lock`,
`is_wake_lock_available`, `WakeLock` (a clone is the same lock), `WakeLockError`. Each library answers through a
backend a platform of your own (or a test) sets: `set_file_manager_service_backend`, `set_terminal_backend`,
`set_wallpaper_backend`, `set_wake_lock_backend` (`kompoz::wake_lock::FakeWakeLocks` writes the locks down); the
Linux backends are public too (`file_manager_service::linux::SessionBus`, `terminal::linux::DesktopTerminal`,
`wallpaper::linux::DesktopWallpaper`, `wake_lock::linux::SleepInhibitor`), each at a bus or folders of your own.

## Recent files

The `kompoz-recent-files` library (feature `recent-files`) notes a file in the system's list of recently used files,
the one the file manager's "Recent", the taskbar's jump lists and the dock's menus show, and reads that list.
`addRecentFile(path)` notes a file opened or saved (`addRecentFile(path, options)` with a `RecentFileOptions()`: its
MIME type, otherwise guessed from its name and content; the app's name and the command that opens it again, otherwise
this program's; groups; private, for this app alone). `recentFiles()` gives the list, the most recently used first:
each `RecentFile` its `path`, `mimeType`, `added`, `modified` and `visited` (milliseconds since 1970, where the system
keeps them), the `applications` that used it, its `groups`, `isPrivate`. `removeRecentFile(path)` takes a file out,
`clearRecentFiles()` empties the list. Each runs on a background thread and gives a `Result`: `Unsupported`,
`NotFound`, `Failed` with the reason.

`isRecentFilesAvailable(feature)` says what this platform does (`RecentFilesFeature.Add`, `List`, `Remove`,
`Clear`). On Linux the list is freedesktop.org's `recently-used.xbel` (`$XDG_DATA_HOME`, else
`~/.local/share`), written as GLib writes it, so GNOME's, KDE's and the other desktops' apps see the file and keep
what they wrote: each change is made under the file's lock and the list renamed into place whole, other apps'
entries and data kept as they were, at most 1000 files (the oldest go). A list that can't be read isn't written over.
On Windows `SHAddToRecentDocs` notes the file and the list is read from the Recent folder's shortcuts; clearing
clears the whole list, Windows has no other. On macOS the list is the app's own (`NSDocumentController`'s, its Dock
menu's and its "Open Recent"): the system's other apps don't see it, and a file can't be taken out of it alone. On
Android the list is the app's own, a file in its private storage, the same XBEL. The web and the headless platform
have none.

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

Rust's names: `add_recent_file(path)`, `add_recent_file_with(path, options)`, `recent_files`, `remove_recent_file`,
`clear_recent_files`, `is_recent_files_available`, `RecentFile`, `RecentFileOptions`, `RecentFilesError`. A platform
of your own (or a test) gives a `RecentFilesBackend` to `kompoz::recent_files::set_recent_files_backend`; an
`XbelFile::at(path)` is one, a list in a file of its own.

## Files' modes and owners

The `kompoz-file-permissions` library (feature `file-permissions`) reads and changes who may read, write and run a
file, and who owns it. `permissionsOf(path)` gives a `FilePermissions` (its `mode`, the Unix permission bits; whether
it `isReadOnly`; its `userId` and `groupId`), `ownerOf(path)` a `FileOwner` (the owner's and the group's names and
ids; on Windows their SIDs). `modeToString(mode)` writes a mode as `ls -l` does (`rwxr-xr-x`). `setMode(path, mode)`
sets the bits, `setReadOnly(path, readOnly)` makes a file read-only or writable again, `setOwner(path, user, group)`
gives it to an `Account.Id(id)` or an `Account.Name(name)`; `userName(id)`, `groupName(id)`, `userId(name)` and
`groupId(name)` look accounts up. A link is followed: these read and change the file it points to.

`ModeEdit.parse(text)` reads a change as chmod does: an octal mode (`755`) or symbolic clauses (`u+x`, `go-w`,
`a=rX`, `u=rw,go=r`), `X` execute for folders and for files someone may already run. `changePermissions(path,
change, onProgress)` changes a file, or with `PermissionChange().withRecursive(true)` a folder's whole tree, on a
background thread: the mode (`withMode`, or `withFileMode` and `withFolderMode` apart), the owner (`withUser`) and the
group (`withGroup`). `onProgress` is told each entry changed (`done` of `total`, its `path`) and stops the change by
giving false; the `ChangeReport` says how many were changed, which couldn't be and why (the others are changed still,
as `chmod -R` goes on) and whether it was stopped. Links in the tree are neither followed nor changed, only their own
owner.

`isPermissionsAvailable(feature)` says what this platform has. Linux and macOS have all of it; changing a file's owner
needs root there, its group one of the user's groups. Windows has no mode: `setMode` makes a file read-only or not by
its owner's write bit (`0o200`), and `permissionsOf` gives `0o444` or `0o666` (with `0o111` for a folder); the owner
is read from the file's security descriptor and changed only by name, by a process that may (an administrator's, with
the "restore" or "take ownership" privilege). On Android a mode is set in the app's own storage, its owner and group
can't be changed. The web has none.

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

Rust's names: `permissions_of`, `owner_of`, `set_mode` (a `u32`), `set_read_only`, `set_owner(path, user, group)`
(each an `Option<Account>`), `mode_to_string`, `ModeEdit::parse`, `change_permissions(path, change, on_progress)` (an
`async fn`; `on_progress` an `FnMut(ChangeProgress) -> bool`), `PermissionChange()`, `ChangeReport`,
`PermissionsError`.

## Links and shortcuts

The `kompoz-file-links` library (feature `file-links`) makes and reads links. `createSymbolicLink(link, target)` makes
a symbolic link to a file or a folder, `readLink(link)` says where one points, `linkKind(path)` what a path is
(`LinkKind.SymbolicLink`, `Junction`, `Shortcut`, or null for a file or a folder). On Windows `createJunction(link,
target)` makes a junction (a folder on a local drive, which needs no privilege), and `createShortcut(at, shortcut)`
an Explorer shortcut, a `.lnk` file: a `Shortcut(target)` with `withArguments`, `withWorkingDirectory`, `withIcon`
(`ShortcutIcon(path, index)`) and `withDescription`; `readShortcut(at)` reads one back. Each gives a `Result`:
`LinkError.Unsupported`, `NeedsDeveloperMode`, `NotFound`, `AlreadyExists`, `NotALink`, `PermissionDenied`, `Failed`.

`isLinkAvailable(feature)` says what this platform makes (`LinkFeature.SymbolicLink`, `Junction`, `Shortcut`). Linux,
macOS and Android make symbolic links (Android's shared storage doesn't keep them: the app's own does). Windows makes
them for an administrator, or for anyone with Developer Mode on (the "unprivileged" flag of Windows 10 1703 and
later); without it `createSymbolicLink` gives `NeedsDeveloperMode` and `isLinkAvailable` is false, so that an app
shows a shortcut or a junction instead. Junctions and shortcuts are Windows' alone; a `.lnk` file is a plain file
elsewhere. The web has none.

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

Rust's names: `create_symbolic_link(link, target)`, `read_link`, `link_kind` (an `Option<LinkKind>`),
`create_junction`, `create_shortcut(at, &shortcut)`, `read_shortcut`, `Shortcut::new(target)` (or `Shortcut(target)`),
`ShortcutIcon`, `is_link_available`, `LinkError`.

## Thumbnails, icons, a privileged helper, shortcuts

Four more libraries for a file manager, each its own feature with its own "is it there" query.

`kompoz-thumbnails` (feature `thumbnails`) is the thumbnail cache the desktop's apps share (freedesktop.org's
Thumbnail Managing Standard, `~/.cache/thumbnails`): `findThumbnail(path, size)` finds the thumbnail any app made of a
file (a `Thumbnail`: its `path`, `size`, the file's `uri`, `image()` its pixels), and only while it is still of the
file as it is; `saveThumbnail(path, size, image, details)` writes one the app made (made smaller to fit,
`ThumbnailDetails` its MIME type, the image's size, a document's pages, a video's length), so that GNOME's Files,
Dolphin and the others needn't make it again. `recordThumbnailFailure(path, program)` notes that the app couldn't
(`hasThumbnailFailed` says so until the file changes), and `moveThumbnails` and `deleteThumbnails` keep the cache in
step as the app moves or deletes the file. The sizes are `ThumbnailSize.Normal` (128), `Large` (256), `XLarge`
(512) and `XxLarge` (1024). Linux only: `isThumbnailCacheAvailable()` is false elsewhere (Windows' and macOS's caches are the
system's own); an app keeps its own there.

`kompoz-icon-theme` (feature `icon-theme`) looks icons up in the desktop's icon theme (freedesktop.org's Icon Theme
Specification): `lookupIcon(name, size, scale)` gives the file of a named icon (`folder-documents`, `text-x-script`)
in the user's theme, its parents and `hicolor`; `lookupFirstIcon(names, …)` the first of several found;
`mimeTypeIcon` and `fileTypeIcon` a type's or a file's icon (an `IconImage`: `File` of the theme, or `Pixels`, as
Windows' shell and macOS's NSWorkspace give it); `currentIconTheme()` and `installedIconThemes()` the themes (an
`IconThemeInfo`); `reloadIconThemes()` after the user changed it. The theme is the desktop's choice (KDE's
`kdeglobals`, GNOME's setting, XSETTINGS, GTK's `settings.ini`); with `open-with` too, `AppIcon.resolved` is an app's icon found this way.
`isIconThemeAvailable(feature)` says which lookups this platform has: named icons on Linux, a type's icon on Linux,
Windows and macOS.

`kompoz-privileged` (feature `privileged`) runs a helper of the app's as root, the user asked first by the desktop's
own prompt (polkit): `runPrivilegedHelper(name, args, input)` runs the helper the app's package installed
(`helperPath(name)`: `<prefix>/libexec/<app id>/<name>`, Arch's `<prefix>/lib/<app id>/<name>`) and gives its `HelperOutput` (`exitCode`, `stdout`,
`stderr`); `runPrivileged(program, args, input)` the same for an absolute path. `checkPrivilegedAuthorization(actionId,
interactive)` asks polkit whether the user may (an `Authorization`: `Authorized`, `AuthenticationRequired`,
`NotAuthorized`) without running anything. The user saying no is `PrivilegedError.NotAuthorized`, no prompt agent
`NoAgent`. Each helper is declared in the [manifest](../../reference/en/manifest.md#privileged-helpers-linux)
(`linux.privileged_helpers`: its `name`, the `message` the prompt shows, who may run it) and its packages carry
the polkit policy made from it and the helper (`helperActionId(name)` is its action): `kompoz package linux` puts
both in the .deb, the .rpm, the AUR package and the .tar.gz, the helper being the app's package's program of that
name (or a file of that name beside its `Cargo.toml`); the Flatpak and the AppImage have none (see the limits). The helper should do one small job and check its
arguments: it runs as root. Linux only, and not inside a sandbox (Flatpak, Snap): `isPrivilegedAvailable(feature)` is
false there and elsewhere (in an AppImage, which carries no helper, `runPrivilegedHelper` gives `NotFound`).

`kompoz-shortcuts` (feature `shortcuts`) pins a shortcut to one of the app's places (its deep link) where the user
starts apps: `requestPinShortcut(ShortcutInfo(id, shortLabel, link))` (and its `longLabel`, an `icon`: a PNG, on Windows an `.ico`) asks
Android's launcher to pin it (the launcher asks the user; one of the same `id` is updated), writes a desktop entry on
the Linux desktop (the app's program and the link, an AppImage's or a Flatpak's start where it is one) and a `.lnk` on
the Windows desktop; `removeShortcut(id)` takes it away (on Android it is disabled: a launcher keeps a pinned
shortcut until the user removes it). The link is what the app is opened with, as its deep links are. macOS has none:
`isRequestPinShortcutSupported()` is false there and on the web.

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

Rust's names: `find_thumbnail`, `save_thumbnail`, `record_thumbnail_failure`, `has_thumbnail_failed`,
`move_thumbnails`, `delete_thumbnails`, `is_thumbnail_cache_available`, `Thumbnail`, `ThumbnailSize`,
`ThumbnailImage`, `ThumbnailDetails`, `ThumbnailError` (`thumbnails::freedesktop::ThumbnailCache` is the cache over a
folder of your own, and `set_thumbnail_cache` makes one the calls'); `lookup_icon`, `lookup_first_icon`,
`file_type_icon`, `mime_type_icon`, `current_icon_theme`, `installed_icon_themes`, `reload_icon_themes`,
`is_icon_theme_available`, `IconImage`, `IconThemeInfo`, `IconThemeFeature`; `run_privileged_helper`,
`run_privileged`, `check_privileged_authorization`, `helper_path`, `helper_action_id`, `is_privileged_available`,
`HelperOutput`, `Authorization`, `PrivilegedFeature`, `PrivilegedError` (`set_privileged_backend`;
`privileged::polkit::Polkit` at a pkexec and a bus of your own); `request_pin_shortcut`, `remove_shortcut`,
`is_request_pin_shortcut_supported`, `ShortcutInfo` (a function as Kotlin's constructor, and the struct),
`ShortcutError` (`set_shortcuts_backend`; `shortcuts::desktop_entry::DesktopShortcuts` over a folder of your own).

## APKs, another app's request for a file

Three libraries of Android's, each its own feature; on the other platforms each says it isn't there.

`kompoz-installer` (feature `installer`) installs an APK through Android's PackageInstaller session:
`installPackage(apk, options, onState)` asks for the "install unknown apps" permission where the app hasn't it
(`InstallState.RequiresPermission`), writes the APK into a session (`Installing`), shows the system's confirmation
(`PendingUserAction`) and suspends until it ended; `InstallError.NotAuthorized` where the user didn't allow "install
unknown apps", `NotFound` where the APK isn't there, the others the system's (`Aborted` where the user said no,
`ConflictingSignature`, `Incompatible`, `Storage`, `Blocked`, `Invalid`, `Failed`). `InstallOptions` names the package
expected (`packageName`: the system refuses another) and whether a confirmation is asked (`requireUserAction`: on
Android 12 and later an update may go without where the app is the package's installer and has
`UPDATE_PACKAGES_WITHOUT_USER_ACTION`, as kompoz-updater declares; otherwise the user still confirms). `canRequestPackageInstalls()` says whether the app
has the permission now. The library brings `REQUEST_INSTALL_PACKAGES` into the app's manifest (Google Play allows it
only for apps whose main purpose needs it); kompoz-updater installs its APK updates through it.

`kompoz-apk` (feature `apk`) reads an APK file before it is installed: `apkInfo(path, iconSize)` gives its
`ApkInfo` (`packageName`, `label`, `versionName`, `versionCode`, `minSdk`, `targetSdk`, the `permissions` it asks for,
its `icon` as a PNG of that size) as PackageManager reads it. With the `installer` library too, `installApk(path,
onState)` installs it through the package installer, the APK's own package name expected. `isApkAvailable()` is
false off Android.

`kompoz-content-picker` (feature `content-picker`) makes the app one that other apps' "pick a file" opens
(`ACTION_GET_CONTENT`, `ACTION_OPEN_DOCUMENT`): Android shows the app in their chooser, and it opens in a window of
its own (its own process, so the app the user has open isn't taken over). `contentRequest()` is that request (a
`ContentRequest`: its `kind`, the `mimeTypes` it takes, `allowMultiple`, `localOnly`; `accepts(mimeType)`), none when
the user opened the app; `finishContentRequest(files)` gives the chosen files back (as KompozR's file provider's
content URIs, readable by the asking app alone) and `cancelContentRequest()` gives nothing. `GET_CONTENT` lists the
app in the system's chooser; an `OPEN_DOCUMENT` asked of the system is the system's Files' (DocumentsUI), the app's
filter answering only one that names the app.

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

Rust's names: `install_package` (any `Into<PathBuf>`), `can_request_package_installs`,
`is_package_installer_available`, `InstallOptions`, `InstallState`, `InstallError` (`set_package_installer_backend`);
`apk_info`, `is_apk_available`, `ApkInfo`, `ApkError`, `apk::install_apk` (`set_apk_backend`); `content_request`,
`finish_content_request` (`&[PathBuf]`), `cancel_content_request`, `is_content_picker_available`, `ContentRequest`,
`ContentRequestKind`, `ContentPickerError` (`set_content_picker_backend`).
