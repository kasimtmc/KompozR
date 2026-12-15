# 3. Layout

Layout is Compose's: constraints go down, sizes come up, each node is measured once per pass, and measuring is separate from placing. Positions and sizes are in pixels; `Dp` and `Sp` are their own types, converted with the density.

## Rows, columns and boxes

`Row` and `Column` place their children one after the other, `Box` on top of each other. `Arrangement` spaces them along the main axis, `Alignment` places them across it, and `Modifier.weight` shares the space left over.

<!-- example: kt/layout/profile.kt -->
```kotlin
package guide.layout

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.CircleShape
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Alignment
import plyg.kompozr.ui.Modifier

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

<!-- example: kt/layout/list.kt -->
```kotlin
package guide.layout

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier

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

<!-- example: kt/layout/mouse_scroll.kt -->
```kotlin
package guide.layout

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier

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

<!-- example: kt/layout/staircase.kt -->
```kotlin
package guide.layout

import plyg.kompozr.graphics.Dp
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Layout
import plyg.kompozr.ui.Modifier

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

Also there, with Compose's behaviour: `FlowRow`/`FlowColumn`, `FlexBox`, `Grid`, `BoxWithConstraints`, `SubcomposeLayout`, intrinsic measurements, alignment lines, `LookaheadScope`, window insets, right-to-left layouts, scrolling with Android's fling and stretch overscroll, nested scrolling, snapping.
