# 3. Layout

Layout is Compose's: constraints go down, sizes come up, each node is measured once per pass, and measuring is separate from placing. Positions and sizes are in pixels; `Dp` and `Sp` are their own types, converted with the density.

## Rows, columns and boxes

`Row` and `Column` place their children one after the other, `Box` on top of each other. `Arrangement` spaces them along the main axis, `Alignment` places them across it, and `Modifier.weight` shares the space left over.

<!-- example: kr/layout/profile.kr -->
```kotlin
package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.CircleShape
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Alignment
import dev.kompozr.ui.Modifier

@Kompozable
fun ProfileRow(name: String, role: String) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // The avatar: a fixed size, its letter in the middle.
        Box(
            modifier = Modifier.size(48.dp).background(MaterialTheme.colorScheme.primaryContainer, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Text(name.take(1))
        }
        // weight(1f): the column takes what the others leave.
        Column(modifier = Modifier.weight(1f)) {
            Text(name, style = MaterialTheme.typography.titleMedium)
            Text(role, style = MaterialTheme.typography.bodySmall)
        }
        Text("›")
    }
}
```

<!-- example: rs/layout/profile.rs -->
```rust
use kompoz::prelude::*;
use std::sync::Arc;

#[kompozable]
pub fn ProfileRow(name: String, role: String) {
    Row(
        modifier = Modifier.fill_max_width().padding(16.dp()),
        vertical_alignment = Alignment::CenterVertically,
        horizontal_arrangement = Arrangement::spaced_by(12.dp()),
        content = {
            // The avatar: a fixed size, its letter in the middle.
            let initial: String = name.chars().take(1).collect();
            Box(
                modifier = Modifier
                    .size(48.dp())
                    .background(MaterialTheme::color_scheme().primary_container, Arc::new(CircleShape)),
                content_alignment = Alignment::Center,
                content = { Text(initial.clone()) },
            );
            // weight(1.0): the column takes what the others leave.
            Column(
                modifier = Modifier.weight(1.0),
                content = {
                    Text(name.clone(), style = MaterialTheme::typography().title_medium);
                    Text(role.clone(), style = MaterialTheme::typography().body_small);
                },
            );
            Text("›");
        },
    );
}
```

In Rust, `Modifier.weight(…)` and `Modifier.align(…)` are written as they are in Kotlin, without the scope receiver.

## Lazy lists

`LazyColumn`, `LazyRow`, the lazy grids and staggered grids, and `HorizontalPager`/`VerticalPager` compose only what is on screen. Give items keys so that their state (scroll position, remembered values, animations) stays with them when the list changes.

<!-- example: kr/layout/list.kr -->
```kotlin
package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

data class Contact(val id: Int, val name: String)

@Kompozable
fun ContactList(contacts: List<Contact>, onOpen: (Contact) -> Unit) {
    // Only the rows on screen are composed; the keys keep each row's state with its contact.
    LazyColumn(modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(vertical = 8.dp)) {
        item { Text("${contacts.size} contacts", modifier = Modifier.padding(16.dp)) }
        items(contacts, key = { it.id }) { contact ->
            Text(
                contact.name,
                modifier = Modifier.fillMaxWidth().clickable { onOpen(contact) }.padding(16.dp),
            )
        }
    }
}
```

In Rust the list's builder takes `&mut LazyListScope`; Kotlin's `items(list, key = { … })` is `items_list(list, key = item_key(|item| …))`.

<!-- example: rs/layout/list.rs -->
```rust
use kompoz::foundation::lazy::item_key;
use kompoz::prelude::*;

#[derive(Clone, PartialEq, Debug)]
pub struct Contact {
    pub id: i32,
    pub name: String,
}

#[kompozable]
pub fn ContactList(contacts: Vec<Contact>, on_open: impl Fn(&Contact) + 'static) {
    // Only the rows on screen are composed; the keys keep each row's state with its contact.
    LazyColumn(
        modifier = Modifier.fill_max_size(),
        content_padding = PaddingValues::hv(0.dp(), 8.dp()),
        content = |list: &mut LazyListScope| {
            let count = contacts.len();
            list.item(content = { Text(format!("{count} contacts"), modifier = Modifier.padding(16.dp())) });
            list.items_list(
                contacts.clone(),
                key = item_key(|c: &Contact| c.id),
                item_content = |contact: &Contact| {
                    let contact = contact.clone();
                    Text(
                        contact.name.clone(),
                        modifier =
                            Modifier.fill_max_width().clickable(on_click = { on_open(&contact) }).padding(16.dp()),
                    );
                },
            );
        },
    );
}
```

## Scrolling with a mouse

A finger, a pen, a trackpad's pans and the keys scroll the same everywhere. A mouse is KompozR's choice, since Compose for desktop gives it the wheel only: `DesktopScrollType` says whether the wheel (`Wheel`), a press-and-drag of the primary button with its fling (`Swipe`), or both (`WheelAndSwipe`) scroll something. By default horizontal scrollables — `LazyRow`, a `Row` with `horizontalScroll`, `HorizontalPager`, the carousels, horizontal lazy grids — take both, and vertical ones the wheel only (Compose for desktop's: a page's mouse drags select text and start drag and drop).

- `LocalDesktopScrollConfig` provides a `DesktopScrollConfig(horizontal, vertical)` for the whole app or a part of it;
- `Modifier.desktopScrollType(type, orientation = null)` sets it for one component and what is inside it, over the local (the nearest one counts).

A mouse's drag starts past the touch slop, as a finger's: a click without a move still clicks an item, a drag cancels the click; a text's selection, a text field and a drag-and-drop source inside keep their own drags. Shift and the wheel scroll sideways. A horizontal scrollable taking the wheel also scrolls by a vertical turn where nothing under the pointer scrolls vertically (in a dialog, a screen that fits); inside a vertical page that scrolls, and over a pager's page that scrolls, the page keeps the wheel. A row inside a drawer's, a sheet's or a pager's content keeps a mouse's drag that goes its way; where it can't scroll that way (at its start), the drawer opens. Material's pull to refresh is pulled by a mouse's drag (the list inside it takes a mouse's drags), never by the wheel.

<!-- example: kr/layout/mouse_scroll.kr -->
```kotlin
package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

// The whole app: vertical lists scroll by a mouse's drag too (a kiosk's touch-like feel); horizontal ones keep
// the default, the wheel and a drag.
@Kompozable
fun KioskScrolling(content: @Kompozable () -> Unit) {
    val config = DesktopScrollConfig(vertical = DesktopScrollType.WheelAndSwipe)
    CompositionLocalProvider(LocalDesktopScrollConfig provides config) {
        content()
    }
}

// One row of its own: only by a drag, the wheel left to the page around it.
@Kompozable
fun PhotoStrip(photos: List<String>) {
    LazyRow(
        modifier = Modifier.fillMaxWidth().desktopScrollType(DesktopScrollType.Swipe),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(photos) { photo ->
            Text(photo, modifier = Modifier.size(120.dp, 80.dp))
        }
    }
}
```

<!-- example: rs/layout/mouse_scroll.rs -->
```rust
use kompoz::prelude::*;

// The whole app: vertical lists scroll by a mouse's drag too (a kiosk's touch-like feel); horizontal ones keep
// the default, the wheel and a drag.
#[kompozable]
pub fn KioskScrolling(content: impl Fn() + 'static) {
    let config = DesktopScrollConfig(vertical = DesktopScrollType::WheelAndSwipe);
    KompozitionLocalProvider(&[LocalDesktopScrollConfig.provides(config)], content);
}

// One row of its own: only by a drag, the wheel left to the page around it.
#[kompozable]
pub fn PhotoStrip(photos: Vec<String>) {
    LazyRow(
        modifier = Modifier.fill_max_width().desktop_scroll_type(DesktopScrollType::Swipe),
        horizontal_arrangement = Arrangement::spaced_by(8.dp()),
        content = |row: &mut LazyListScope| {
            row.items_list(
                photos.clone(),
                item_content = |photo: &String| {
                    Text(photo.clone(), modifier = Modifier.size_wh(120.dp(), 80.dp()));
                },
            );
        },
    );
}
```

## A layout of your own

`Layout` takes a measure policy: measure the children with constraints, then place them. Here each child goes one step to the right of the one above.

<!-- example: kr/layout/staircase.kr -->
```kotlin
package guide.layout

import dev.kompozr.graphics.Dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Layout
import dev.kompozr.ui.Modifier

// A layout of its own: each child one step to the right of the one above it.
@Kompozable
fun Staircase(step: Dp, modifier: Modifier = Modifier, content: @Kompozable () -> Unit) {
    Layout(content = content, modifier = modifier) { measurables, constraints ->
        // Measure each child once, as small as it likes.
        val placeables = measurables.map { it.measure(constraints.copy(minWidth = 0, minHeight = 0)) }
        val stepPx = step.roundToPx()
        val width = (placeables.maxOfOrNull { it.width } ?: 0) + stepPx * (placeables.size - 1).coerceAtLeast(0)
        val height = placeables.sumOf { it.height }
        layout(width, height) {
            var y = 0
            placeables.forEachIndexed { i, placeable ->
                placeable.placeRelative(x = i * stepPx, y = y)
                y += placeable.height
            }
        }
    }
}
```

<!-- example: rs/layout/staircase.rs -->
```rust
use kompoz::prelude::*;

// A layout of its own: each child one step to the right of the one above it.
#[kompozable]
pub fn Staircase(step: Dp, #[default(Modifier)] modifier: Modifier, content: impl Fn() + 'static) {
    Layout(
        content = content,
        modifier = modifier,
        measure_policy = measure_policy(move |scope, measurables, constraints| {
            // Measure each child once, as small as it likes.
            let loose = constraints.copy_max_dimensions();
            let placeables: Vec<Placeable> = measurables.iter().map(|m| m.measure(loose)).collect();
            let step_px = scope.round_to_px(step);
            let widest = placeables.iter().map(|p| p.width()).max().unwrap_or(0);
            let width = widest + step_px * (placeables.len() as i32 - 1).max(0);
            let height = placeables.iter().map(|p| p.height()).sum();
            scope.layout(width, height, move |s| {
                let mut y = 0;
                for (i, placeable) in placeables.iter().enumerate() {
                    s.place_relative(placeable, i as i32 * step_px, y);
                    y += placeable.height();
                }
            })
        }),
    );
}
```

## Smooth scaling

KompozR's own `dev.kompozr.scaling` (`kompoz::scaling` in Rust, in the prelude) makes one layout fit a phone and a
wide desktop window without jumps and without cutting anything off. Compose's own APIs stay as they are; these are
added beside them.

<!-- example: kr/layout/article.kr -->
```kotlin
package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.graphics.sp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.scaling.*
import dev.kompozr.ui.Modifier

// A page that scales with its window: padding and title between a floor and a ceiling, actions hidden by
// priority as the window narrows, lines no wider than reads well.
@Kompozable
fun ArticlePage(body: String, onShare: () -> Unit) {
    SmoothScaling {
        Column(
            modifier = Modifier.padding(fluid(8.dp, 24.dp)),
            verticalArrangement = Arrangement.spacedBy(fluid(8.dp, 16.dp)),
        ) {
            Text("Smooth scaling", fontSize = fluid(20.sp, 32.sp))
            AdaptiveRow(overflow = Overflow.HideByPriority) {
                Button(onClick = onShare, modifier = Modifier.overflowPriority(2)) { Text("Share") }
                OutlinedButton(onClick = {}, modifier = Modifier.overflowPriority(1)) { Text("Print") }
                TextButton(onClick = {}) { Text("Export") }
            }
            Text(body, modifier = Modifier.readableWidth(maxCharacters = 60))
        }
    }
}
```

<!-- example: rs/layout/article.rs -->
```rust
use kompoz::prelude::*;

// A page that scales with its window: padding and title between a floor and a ceiling, actions hidden by
// priority as the window narrows, lines no wider than reads well.
#[kompozable]
pub fn ArticlePage(body: String, on_share: impl Fn() + Clone + 'static) {
    SmoothScaling(
        content = move || {
            Column(
                modifier = Modifier.padding(fluid(8.dp(), 24.dp())),
                vertical_arrangement = Arrangement::spaced_by(fluid(8.dp(), 16.dp())),
                content = || {
                    Text("Smooth scaling", font_size = fluid_sp(20.sp(), 32.sp()));
                    AdaptiveRow(
                        overflow = Overflow::HideByPriority,
                        content = || {
                            Button(
                                on_click = on_share.clone(),
                                modifier = Modifier.overflow_priority(2),
                                content = || {
                                    Text("Share");
                                },
                            );
                            OutlinedButton(
                                on_click = || {},
                                modifier = Modifier.overflow_priority(1),
                                content = || {
                                    Text("Print");
                                },
                            );
                            TextButton(on_click = || {}, content = || Text("Export"));
                        },
                    );
                    Text(body.clone(), modifier = Modifier.readable_width(max_characters = 60));
                },
            );
        },
    );
}
```

- `SmoothScaling(policy) { … }` wraps a screen. It gives what is inside it its policy (`SmoothScalingDefaults.standard()`,
  `.phone()`, `.desktop()`, `.dense()`, or `SmoothScalingPolicy(minWidth = …, …)` for each setting), and it never cuts
  its content off: when the window is smaller than the content needs, the content scrolls inside it.
- `fluid(18.sp, 28.sp)` and `fluid(8.dp, 24.dp)`: a value between a floor and a ceiling, interpolated by the window's
  width between the policy's `minWidth` and `maxWidth`, as CSS's `clamp()`. Text never goes under the policy's
  `minTextSize`, and the user's font scale is applied on top of it. Spacing follows `spacingScale` (0.8 in `dense`).
- `currentSmoothWindowSizeClass()` is Compose's `WindowSizeClass` with hysteresis: a breakpoint crossed one way is only
  crossed back `hysteresis` (24 dp) past it, so a window dragged across 600 dp doesn't flip its layout back and forth.
  `rememberBreakpointIndex(value, breakpoints)` does the same for breakpoints of your own.
- `Modifier.smoothReflow()`: when a layout change (a row becoming a column, a pane appearing) moves an element, it
  glides to its new place (a spring, through `LookaheadScope`) instead of jumping. A move that only follows the
  window's own resizing isn't animated. The policy's `reflow = false` turns it off.
- `AdaptiveRow(overflow = …)`: a row whose items never disappear: `Overflow.Wrap` (onto more lines), `Overflow.Menu`
  (the ones that don't fit move into a "more" menu), `Overflow.Scroll` (it scrolls sideways) or
  `Overflow.HideByPriority` (the lowest `Modifier.overflowPriority(…)` goes first).
- The window's minimum size comes from the screen shown (`windowMinSize = WindowMinSize.FromContent`, the default):
  the smallest width at which none of its labels wraps (a text up to `maxLineLength` characters is a label and stays
  on one line; a longer one is a paragraph and may wrap between words; a stretch of more than 24 characters with no
  break opportunity in it — a file's name, a link — is no word: it breaks inside and asks for no room), and the
  smallest height its content needs —
  nothing in a scroller (`verticalScroll`, a lazy list) needing any of the height it scrolls along, so a screen that
  scrolls can be made as short as what is around it allows. It follows the screen shown, smaller as well as larger. It
  is given to the window on Wayland, X11, Windows and macOS (a window smaller than it grows to it); Android and the
  browser have none, the content scrolls there. `LocalSmoothScaling.current?.minimumSize()` reads it.
  `WindowMinSize.Fixed(DpSize(…))` sets one, `WindowMinSize.Unset` leaves it alone.
- `Modifier.minimumTargetSize()`: at least 48 dp under a finger and 24 dp under a mouse (the last pointer seen decides,
  or the policy's `input`). `Modifier.readableWidth(maxCharacters = 75)`: no wider than that many characters.
- A text that wraps to another line as it changes (a status that grows) makes what is below it jump; `SmoothText { … }`
  makes it glide instead (part 5, "Text that changes smoothly").
- While a window is resized by hand the frames keep up: on Wayland each size's frame is drawn before it is shown, on
  X11 the window manager waits for it (`_NET_WM_SYNC_REQUEST`), on macOS a frame is drawn during the live resize and
  the old one isn't stretched, on Windows a frame is drawn for each size inside the resize loop.

An app's shell scales the same way: `smoothNavigationSuiteType()` gives a `NavigationSuiteScaffold` its form, and the
change from one form to another glides.

<!-- example: kr/layout/smooth_shell.kr -->
```kotlin
package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material.icons.core.Add
import dev.kompozr.material.icons.core.Email
import dev.kompozr.material.icons.core.Icons
import dev.kompozr.material.icons.core.Settings
import dev.kompozr.material.icons.core.Star
import dev.kompozr.material3.*
import dev.kompozr.material3.adaptive.navigation.suite.*
import dev.kompozr.runtime.*
import dev.kompozr.scaling.*
import dev.kompozr.ui.Modifier

// An app's shell that scales smoothly: a bar on a narrow window, a rail on a wider one where the screen fits beside
// it, the change gliding; the window can't be made smaller than the screen needs (its labels on one line, its cards
// whole, the button not over them).
@Kompozable
fun SmoothShell(onAdd: () -> Unit) {
    var tab by remember { mutableStateOf(0) }
    val tabs = listOf("Inbox" to Icons.Filled.Email, "Starred" to Icons.Filled.Star, "Settings" to Icons.Filled.Settings)
    SmoothScaling {
        // (the items take the same type: the suite's bar items or rail items)
        val type = smoothNavigationSuiteType()
        NavigationSuiteScaffold(
            navigationSuiteType = type,
            navigationItems = {
                tabs.forEachIndexed { i, (label, icon) ->
                    NavigationSuiteItem(selected = tab == i, onClick = { tab = i },
                                        icon = { Icon(icon, contentDescription = null) }, label = { Text(label) },
                                        navigationSuiteType = type)
                }
            },
        ) {
            Scaffold(floatingActionButton = { FloatingActionButton(onClick = onAdd) { Icon(Icons.Filled.Add, contentDescription = "Add") } }) { padding ->
                Column(
                    modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Text("Three messages, one of them starred and two unread", style = MaterialTheme.typography.titleMedium)
                    for (n in 1..3) {
                        Card(modifier = Modifier.fillMaxWidth().height(120.dp)) { Text("Message $n", modifier = Modifier.padding(16.dp)) }
                    }
                }
            }
        }
    }
}
```

<!-- example: rs/layout/smooth_shell.rs -->
```rust
use kompoz::Icons;
use kompoz::prelude::*;
use std::rc::Rc;

// An app's shell that scales smoothly: a bar on a narrow window, a rail on a wider one where the screen fits beside
// it, the change gliding; the window can't be made smaller than the screen needs (its labels on one line, its cards
// whole, the button not over them).
#[kompozable]
pub fn SmoothShell(on_add: impl Fn() + Clone + 'static) {
    let mut tab = remember(mutable_state_of(0));
    SmoothScaling(
        content = {
            // (the items take the same type: the suite's bar items or rail items)
            let kind = smooth_navigation_suite_type();
            NavigationSuiteScaffold(
                navigation_suite_type = kind,
                navigation_items = {
                    let tabs = [
                        ("Inbox", Icons::Filled::Email()),
                        ("Starred", Icons::Filled::Star()),
                        ("Settings", Icons::Filled::Settings()),
                    ];
                    for (i, (label, icon)) in tabs.into_iter().enumerate() {
                        NavigationSuiteItem(
                            selected = tab == i,
                            on_click = {
                                tab = i;
                            },
                            icon = { VectorIcon(icon.clone(), None) },
                            label = Some(Rc::new(move || Text(label)) as Rc<dyn Fn()>),
                            navigation_suite_type = kind,
                        );
                    }
                },
                content = {
                    Scaffold(
                        floating_action_button = {
                            FloatingActionButton(
                                on_click = on_add.clone(),
                                content = { VectorIcon(Icons::Filled::Add(), Some("Add".to_string())) },
                            );
                        },
                        content = |padding: PaddingValues| {
                            Column(
                                modifier = Modifier
                                    .fill_max_size()
                                    .vertical_scroll(&remember_scroll_state())
                                    .padding_values(padding)
                                    .padding(16.dp()),
                                vertical_arrangement = Arrangement::spaced_by(16.dp()),
                                content = {
                                    Text(
                                        "Three messages, one of them starred and two unread",
                                        style = MaterialTheme::typography().title_medium,
                                    );
                                    for n in 1..=3 {
                                        Card(
                                            modifier = Modifier.fill_max_width().height(120.dp()),
                                            content =
                                                { Text(format!("Message {n}"), modifier = Modifier.padding(16.dp())) },
                                        );
                                    }
                                },
                            );
                        },
                    );
                },
            );
        },
    );
}
```

- `smoothNavigationSuiteType()`: a short bar on a compact width (its labels beside the icons where the height is
  compact or the device is half-folded), a collapsed wide rail on a medium width, an expanded one from 840 dp — with
  the size classes' hysteresis, and a rail only where the screen fits beside it with its labels whole (else the bar
  stays). The window's least size is worked out for the bar, so a wide window with a rail can still be made as narrow
  as the bar allows.
- Under `SmoothScaling` a `NavigationSuiteScaffold` that changes form eases the room of the old form into the new
  one's (the content's width or height follows) as the new bar or rail slides in from its edge, on Material's
  spatial spring; the animator duration scale (reduced motion: 0) is respected. The window's size class changes
  only past the hysteresis, so a drag across a breakpoint starts one transition, not one per pixel.
- How the least size is found: the min intrinsics (the width with labels unwrapped), worked out again only when the
  window shrinks under it or the content changes; what is in a scroller or a lazy list asks nothing along the axis it
  scrolls (still across it: a wide row in a vertical scroller needs its width). A `NavigationSuiteScaffold` answers
  for its narrowest form (its content's need with the bar's room) whatever form it shows, so what is beside it — a
  modal drawer's sheet — is compared with that.
- The window's posture (`currentWindowAdaptiveInfo().windowPosture`) comes from a foldable's folds on Android
  (`collectFoldingFeaturesAsState()`, from the device's WindowManager extensions, as Compose's): tabletop while a
  fold across the window is half open, each fold or hinge in `hingeList` with its bounds and whether it separates or
  covers the window. Elsewhere, and on a device without folds, it is the default posture.

## Pixels and dp

What you write is in dp (density-independent pixels) and sp (dp that follow the user's font size); what the screen has is pixels. A `Density` says how many pixels a dp is (`density`) and how much bigger sp are (`fontScale`). The window's comes from the platform (its scale factor: 2 on a 200% display, Android's display density) and is `LocalDensity.current`.

- `with(density) { … }` converts: `8.dp.toPx()` (a `Float`), `8.dp.roundToPx()` (a whole `Int`, as layout wants), `px.toDp()`, `16.sp.toPx()`, `dpSize.toSize()`. In Rust they are `Density`'s methods: `density.to_px(8.dp())`, `density.round_to_px(…)`, `density.to_dp(px)`.
- Drawing is in pixels: `Canvas` and `drawBehind` give a `DrawScope`, which is a `Density` itself, so `4.dp.toPx()` works there without `with` (`scope.to_px(4.dp())` in Rust); its `size` is in pixels.
- Layout is in pixels: a `Layout`'s or `layout { }`'s `Constraints`, `measure`, `placeRelative` and the sizes they give are whole pixels; the `MeasureScope` is a `Density` too (`step.roundToPx()` in the staircase above).
- Pointer input is in pixels: `pointerInput`'s positions (`offset`, `change.position`), its `size`. Its scope isn't a `Density` you can call `toDp()` on directly: take `LocalDensity.current` before it (as below), or the scope's `density()` in Rust.
- Modifiers that take lengths (`size`, `padding`, `offset`, `border`) take dp; `Modifier.offset { IntOffset(x, y) }`, the lambda form, takes pixels (for values that change every frame).

<!-- example: kr/layout/density.kr -->
```kotlin
package guide.layout

import kotlin.math.roundToInt
import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.Dp
import dev.kompozr.graphics.Offset
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.LocalDensity
import dev.kompozr.ui.Modifier
import dev.kompozr.ui.pointerInput

// Sizes are written in dp; pointer positions, drawing and layout are in pixels. The density converts.
@Kompozable
fun TapRuler() {
    val density = LocalDensity.current
    var tapped by remember { mutableStateOf("Tap the ruler") }
    Column {
        Text("24 dp = ${with(density) { 24.dp.roundToPx() }} px")
        Canvas(
            modifier = Modifier
                .size(240.dp, 48.dp)
                .pointerInput(Unit) {
                    detectTapGestures(onTap = { offset ->
                        // A tap's position is in pixels: toDp gives it in dp.
                        val x: Dp = with(density) { offset.x.toDp() }
                        tapped = "Tapped at ${x.value.roundToInt()} dp"
                    })
                },
        ) {
            // DrawScope is a Density: toPx gives the ticks' dp in this screen's pixels.
            val step = 24.dp.toPx()
            var x = 0f
            while (x <= size.width) {
                drawLine(Color.Gray, Offset(x, 0f), Offset(x, 12.dp.toPx()))
                x += step
            }
        }
        Text(tapped)
    }
}
```

<!-- example: rs/layout/density.rs -->
```rust
use kompoz::prelude::*;
use kompoz::ui::draw::DrawScope;

// Sizes are written in dp; pointer positions, drawing and layout are in pixels. The density converts.
#[kompozable]
pub fn TapRuler() {
    let density = LocalDensity.current();
    let tapped = remember(mutable_state_of(String::from("Tap the ruler")));
    let shown = tapped.clone();
    let on_tap = move |s: PointerInputScope| {
        let shown = shown.clone();
        async move {
            s.detect_tap_gestures()
                .on_tap(move |offset: Offset| {
                    // A tap's position is in pixels: to_dp gives it in dp.
                    let x = density.to_dp(offset.x);
                    shown.set(format!("Tapped at {} dp", x.value() as i32));
                })
                .await
        }
    };
    Column(
        content = {
            Text(format!("24 dp = {} px", density.round_to_px(24.dp())));
            Canvas(
                Modifier.size_wh(240.dp(), 48.dp()).pointer_input((), on_tap),
                on_draw = |scope: &mut DrawScope| {
                    // DrawScope is a Density: to_px gives the ticks' dp in this screen's pixels.
                    let step = scope.to_px(24.dp());
                    let (width, tick) = (scope.size().width, scope.to_px(12.dp()));
                    let mut x = 0.0;
                    while x <= width {
                        scope.draw_line(Color::Gray, Offset::new(x, 0.0), Offset::new(x, tick));
                        x += step;
                    }
                },
            );
            Text(tapped.get());
        },
    );
}
```

Where it matters: what you compare with a pointer's position or draw at a size you chose must be converted once, with the density of where it is shown; a test can give any density (`LocalDensity provides Density(2f)`), as this example's test does.

Also there, with Compose's behaviour: `FlowRow`/`FlowColumn`, `FlexBox`, `Grid`, `BoxWithConstraints`, `SubcomposeLayout`, intrinsic measurements, alignment lines, `LookaheadScope`, window insets, right-to-left layouts, scrolling with Android's fling and stretch overscroll, nested scrolling, snapping.
