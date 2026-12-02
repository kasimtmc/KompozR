# 3. Layout

Layout is Compose's: constraints go down, sizes come up, each node is measured once per pass, and measuring is separate from placing. Positions and sizes are in pixels; `Dp` and `Sp` are their own types, converted with the density.

## Rows, columns and boxes

`Row` and `Column` place their children one after the other, `Box` on top of each other. `Arrangement` spaces them along the main axis, `Alignment` places them across it, and `Modifier.weight` shares the space left over.

<!-- example: kt/layout/profile.kt -->
```kotlin
package guide.layout

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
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
        content = move || {
            // The avatar: a fixed size, its letter in the middle.
            let initial: String = name.chars().take(1).collect();
            Box(
                modifier = Modifier
                    .size(48.dp())
                    .background(MaterialTheme::color_scheme().primary_container, Arc::new(CircleShape)),
                content_alignment = Alignment::Center,
                content = move || Text(initial.clone()),
            );
            // weight(1.0): the column takes what the others leave.
            let (name, role) = (name.clone(), role.clone());
            Column(
                modifier = Modifier.weight(1.0),
                content = move || {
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

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

data class Contact(val id: Int, val name: String)

@Composable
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
        content = move |this: &mut LazyListScope| {
            let count = contacts.len();
            this.item(content = move || Text(format!("{count} contacts"), modifier = Modifier.padding(16.dp())));
            let on_open = on_open.clone();
            this.items_list(
                contacts.clone(),
                key = item_key(|c: &Contact| c.id),
                item_content = move |contact: &Contact| {
                    let (open, contact) = (on_open.clone(), contact.clone());
                    Text(
                        contact.name.clone(),
                        modifier =
                            Modifier.fill_max_width().clickable(on_click = move || open(&contact)).padding(16.dp()),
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

import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Dp

// A layout of its own: each child one step to the right of the one above it.
@Composable
fun Staircase(step: Dp, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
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
