# 12. Testing

`kompoz::test` (the `kompoz-test` crate, behind the `kompoz` crate's `test` feature) is Compose's `androidx.compose.ui.test`: a rule that composes your UI headless, finds nodes in its semantics tree, acts on them and checks them. No window and no GPU are needed, so the tests run anywhere `cargo test` does.

```toml
[dev-dependencies]
kompoz = { git = "https://github.com/kasimtmc/KompozR", tag = "v0.1.0", features = ["test"] }
```

(The same source as the app's `[dependencies]` one: KompozR's repository at its tag, or a path to a checkout.)

The UI and its test can be written in either syntax. In Kotlin's, the test is Compose's — `createComposeRule()`, `setContent { … }`, `onNodeWithText(…)` —; the Rust module reading the file brings `kompoz::test::create_compose_rule` into scope, as Kotlin's imports aren't translated (part 14):

<!-- example: kt/testing/likes.kt -->
```kotlin
package guide.testing

import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule

@Composable
fun Likes() {
    var likes by remember { mutableStateOf(0) }
    Button(onClick = { likes++ }) { Text("Likes: $likes") }
}

// A headless test, as Compose writes one: compose, find nodes by what they show, act on them, check what changed.
fun likesAreCounted() {
    val rule = createComposeRule()
    rule.setContent { Likes() }
    rule.onNodeWithText("Likes: 0").assertExists()
    rule.onNodeWithText("Likes: 0").performClick()
    rule.onNodeWithText("Likes: 1").assertExists()
}
```

<!-- example: rs/testing/likes.rs -->
```rust
use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

#[kompozable]
pub fn Likes() {
    let likes = remember(|| mutable_state_of(0));
    Button(on_click = || likes.set(likes.get() + 1), content = || Text(format!("Likes: {}", likes.get())));
}

// A headless test: compose, find nodes by what they show, act on them, check what changed.
pub fn likes_are_counted() {
    let rule = KompozTestRule::new(Likes);
    rule.on_node_with_text("Likes: 0").assert_exists();
    rule.on_node_with_text("Likes: 0").perform_click();
    rule.on_node_with_text("Likes: 1").assert_exists();
    // (what was drawn, without a GPU: the texts, colors and shapes of the frame)
    assert!(rule.draw().texts.contains(&"Likes: 1".to_string()));
}
```

What the rule gives:

- **Finders**: `on_node_with_text`, `on_node_with_tag` (`Modifier.testTag`), `on_node_with_content_description`, `on_node(matcher)` with matchers (`has_text`, `is_toggleable`, `is_heading`, `has_click_action`…), `on_all_nodes_…`.
- **Actions**: `perform_click`, `perform_text_input`, `perform_scroll_to`, `perform_touch_input`, `perform_mouse_input`, `perform_key_input`, semantics actions.
- **Assertions**: `assert_exists`, `assert_is_displayed`, `assert_text_equals`, `assert_is_on`/`assert_is_off`, `assert_is_enabled`, bounds (`get_unclipped_bounds_in_root`).
- **The clock**: every finder waits until the UI is idle, the frame clock advancing on its own. To check an animation half way, turn that off (`main_clock().set_auto_advance(false)`) and step it (`main_clock().advance_time_by(150)`).
- **What was drawn**: `rule.draw()` records the frame without a GPU: its texts, colors, shapes, images.
- **The platform**: `rule.host()` sets the system's dark theme, font scale, language, the clipboard, file dialogs and other platform callbacks your test gives.

Composition runs on one thread, so a test file runs its tests one after the other: give it `harness = false` in `Cargo.toml` and a `main` that calls them (`set_ui_thread()` first), as this guide's examples do (`docs/guide/examples/src/lib.rs`).

For whole programs, `KOMPOZ_HEADLESS=1` runs an app without a display, and `KOMPOZ_SCRIPT` drives it (`wait 30; click 70 70; shot after.png; quit`): the shots are drawn by the real renderer (lavapipe in CI) and compared with approved pictures.
