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

## Smooth scaling

KompozR's own `plyg.kompozr.scaling` (`kompoz::scaling` in Rust, in the prelude) makes one layout fit a phone and a
wide desktop window without jumps and without cutting anything off. Compose's own APIs stay as they are; these are
added beside them.

<!-- example: kt/layout/article.kt -->
```kotlin
package guide.layout

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.graphics.sp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.scaling.*
import plyg.kompozr.ui.Modifier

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
  crossed back `hysteresis` (8 dp) past it, so a window dragged across 600 dp doesn't flip its layout back and forth.
  `rememberBreakpointIndex(value, breakpoints)` does the same for breakpoints of your own.
- `Modifier.smoothReflow()`: when a layout change (a row becoming a column, a pane appearing) moves an element, it
  glides to its new place (a spring, through `LookaheadScope`) instead of jumping. A move that only follows the
  window's own resizing isn't animated. The policy's `reflow = false` turns it off.
- `AdaptiveRow(overflow = …)`: a row whose items never disappear: `Overflow.Wrap` (onto more lines), `Overflow.Menu`
  (the ones that don't fit move into a "more" menu), `Overflow.Scroll` (it scrolls sideways) or
  `Overflow.HideByPriority` (the lowest `Modifier.overflowPriority(…)` goes first).
- The window's minimum size comes from the content: the smallest width its min intrinsics allow, and the height that
  needs at that width, are given to the window (on Wayland, X11, Windows, macOS; the browser has none).
  `windowMinSize = WindowMinSize.Fixed(DpSize(…))` sets one, `WindowMinSize.Unset` leaves it alone.
- `Modifier.minimumTargetSize()`: at least 48 dp under a finger and 24 dp under a mouse (the last pointer seen decides,
  or the policy's `input`). `Modifier.readableWidth(maxCharacters = 75)`: no wider than that many characters.
- While a window is resized by hand the frames keep up: on Wayland each size's frame is drawn before it is shown, on
  X11 the window manager waits for it (`_NET_WM_SYNC_REQUEST`), on macOS a frame is drawn during the live resize and
  the old one isn't stretched, on Windows a frame is drawn for each size inside the resize loop.

Also there, with Compose's behaviour: `FlowRow`/`FlowColumn`, `FlexBox`, `Grid`, `BoxWithConstraints`, `SubcomposeLayout`, intrinsic measurements, alignment lines, `LookaheadScope`, window insets, right-to-left layouts, scrolling with Android's fling and stretch overscroll, nested scrolling, snapping.
