# 4. Modifiers

A modifier decorates or changes the element it is given to: its size, padding, background, clicks, semantics, drawing. Modifiers are Compose's node-based ones: a chain of `Modifier.Node`s, kept and updated in place when the chain changes.

## Order

A chain applies from the outside in. Padding before `background` and `clickable` is space outside them; padding after is space inside, colored and clickable.

<!-- example: kt/modifiers/order.kt -->
```kotlin
package guide.modifiers

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

// Modifiers apply in order, from the outside in.
@Composable
fun Tag(label: String, onClick: () -> Unit) {
    Text(
        label,
        modifier = Modifier
            .testTag("tag")
            .padding(4.dp)                       // space outside: not clickable, not colored
            .clip(RoundedCornerShape(16.dp))     // the ripple and the background keep to the shape
            .background(Color(0xFFE8DEF8))
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 6.dp), // space inside: clickable and colored
    )
}
```

<!-- example: rs/modifiers/order.rs -->
```rust
use kompoz::prelude::*;

// Modifiers apply in order, from the outside in.
#[kompozable]
pub fn Tag(label: String, on_click: impl Fn() + 'static) {
    Text(
        label,
        modifier = Modifier
            .test_tag("tag")
            .padding(4.dp()) // space outside: not clickable, not colored
            .clip(RoundedCornerShape(16.dp())) // the ripple and the background keep to the shape
            .background(Color(0xFFE8DEF8_i64))
            .clickable(on_click = on_click)
            .padding_hv(horizontal = 12.dp(), vertical = 6.dp()), // space inside: clickable and colored
    );
}
```

Kotlin's overloads have names of their own in Rust where Rust needs them: `padding(horizontal = …, vertical = …)` is `padding_hv`, `padding(paddingValues)` is `padding_values`. The [components list](../../components.md) lists every modifier by its Kotlin name.

## Modifiers of your own

A modifier of your own is a function that chains others. In Kotlin it is an extension function of `Modifier`; in Rust, a method of a trait of yours, implemented for `Modifier`. `drawBehind` draws under the content in the element's size.

<!-- example: kt/modifiers/custom.kt -->
```kotlin
package guide.modifiers

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

// A modifier of your own is a function of Modifier that chains others.
fun Modifier.outlined(color: Color): Modifier =
    this.border(1.dp, color, RoundedCornerShape(8.dp)).padding(8.dp)

// drawBehind draws under the content, in the element's size.
fun Modifier.unreadDot(unread: Boolean): Modifier =
    this.drawBehind {
        if (unread) drawCircle(Color.Red, radius = 4.dp.toPx(), center = Offset(size.width - 4.dp.toPx(), 4.dp.toPx()))
    }

@Composable
fun Note(text: String, unread: Boolean) {
    Text(text, modifier = Modifier.unreadDot(unread).outlined(Color.Gray))
}
```

<!-- example: rs/modifiers/custom.rs -->
```rust
use kompoz::prelude::*;

// A modifier of your own is a method of Modifier (a trait of yours) that chains others.
pub trait NoteModifiers {
    fn outlined(self, color: Color) -> Modifier;
    fn unread_dot(self, unread: bool) -> Modifier;
}

impl NoteModifiers for Modifier {
    // (plain code takes every argument: a modifier's `_with` form is the one with all of them)
    fn outlined(self, color: Color) -> Modifier {
        self.border_with(1.dp(), color, RoundedCornerShape(8.dp())).padding(8.dp())
    }

    // draw_behind draws under the content, in the element's size.
    fn unread_dot(self, unread: bool) -> Modifier {
        self.draw_behind(move |scope| {
            if unread {
                let r = scope.to_px(4.dp());
                let center = Offset::new(scope.size().width - r, r);
                // (named arguments outside a composable: named_args!)
                named_args!(scope.draw_circle(Color::Red, radius = r, center = center));
            }
        })
    }
}

#[kompozable]
pub fn Note(text: String, unread: bool) {
    Text(text, modifier = Modifier.unread_dot(unread).outlined(Color::Gray));
}
```

A trait's method is plain Rust, not a `#[kompozable]` body: it calls the `_with` form of a modifier (every argument given), or wraps a call with named arguments in `named_args!`.

For a modifier that keeps state between frames or reacts to input, write a `Modifier.Node` with its element (`ModifierNodeElement`), as in Compose: `DrawModifierNode`, `LayoutModifierNode`, `PointerInputModifierNode`, `SemanticsModifierNode` and the others are there.
