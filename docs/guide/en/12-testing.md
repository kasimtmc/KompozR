# 12. Testing

`kompoz::test` (the `kompoz-test` crate, behind the `kompoz` crate's `test` feature) is Compose's `androidx.compose.ui.test`: a rule that composes your UI headless, finds nodes in its semantics tree, acts on them and checks them. No window and no GPU are needed, so the tests run anywhere `cargo test` does.

```toml
[dev-dependencies]
kompoz = { git = "https://github.com/kasimtmc/KompozR", tag = "v0.7.0", features = ["test"] }
```

(The same source as the app's `[dependencies]` one: KompozR's repository at its tag, or a path to a checkout.)

The UI and its test can be written in either syntax. In Kotlin's, the test is Compose's — `createKompozRule()`, `setContent { … }`, `onNodeWithText(…)` —; the generated Rust calls `createKompozRule()` by its path (`kompoz::test::create_kompoz_rule`, outside the prelude), so the Rust module reading the file needs no `use` of it (part 14):

<!-- example: kr/testing/likes.kr -->
```kotlin
package guide.testing

import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.test.*

@Kompozable
fun Likes() {
    var likes by remember { mutableStateOf(0) }
    Button(onClick = { likes++ }) { Text("Likes: $likes") }
}

// A headless test, as Compose writes one: compose, find nodes by what they show, act on them, check what changed.
fun likesAreCounted() {
    val rule = createKompozRule()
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
    let mut likes = remember(mutable_state_of(0));
    Button(on_click = likes += 1, content = { Text(format!("Likes: {likes}")) });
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
- **Actions**: `perform_click`, `perform_text_input`, `perform_scroll_to`, `perform_touch_input`, `perform_mouse_input`, `perform_key_input`, semantics actions. A mouse's clicks and wheel turns take modifier keys held in its own scope (`key_down(Key::CtrlLeft)`, `with_key_down(Key::ShiftLeft, |m| m.scroll(…))`: a Ctrl+click, a Shift+wheel), and the keys' scope names `=`, `+`, `-` and the other punctuation keys (Ctrl+= and Ctrl+- zooming).
- **Assertions**: `assert_exists`, `assert_is_displayed`, `assert_text_equals`, `assert_is_on`/`assert_is_off`, `assert_is_enabled`, bounds (`get_unclipped_bounds_in_root`).
- **The clock**: every finder waits until the UI is idle, the frame clock advancing on its own. To check an animation half way, turn that off (`main_clock().set_auto_advance(false)`) and step it (`main_clock().advance_time_by(150)`).
- **What was drawn**: `rule.draw()` records the frame without a GPU: its texts, colors, shapes, images.
- **The platform**: `rule.host()` sets the system's dark theme, font scale, language, the clipboard, file dialogs and other platform callbacks your test gives.

Composition runs on one thread, so a test file runs its tests one after the other: give it `harness = false` in `Cargo.toml` and a `main` that hands them to `kompoz::test::run_tests(&[("name", test), …])` (or write `kompoz::test::tests!(name, …);` for that `main`), as this guide's examples do (`docs/guide/examples/src/lib.rs`). It makes the thread the UI thread and runs the tests the command line names (`cargo test --test screens -- counter`; all without a name), each under a deadline: a test still running after five minutes (`KOMPOZ_TEST_DEADLINE=<seconds>` sets another; `kompoz::test::runner::Runner::deadline_of` gives one slow test its own) ends the program with the exit code 124, saying which test it was, the last step it named (`kompoz::test::runner::step("opening the file")`) and, on Linux, Android and macOS, where every thread stood. A test that hangs costs its deadline, not the hours a CI job is given. The UI thread is one: the first to call `set_ui_thread()` (an app's main thread as it starts; a host makes the thread it is made on the UI thread too). Another thread that tries, a host made there, is refused: KompozR warns, naming both threads, and in debug builds panics — which is what Rust's default test harness, running the tests on threads side by side, would do with a host in each. On that harness, give each test's body to `kompoz_test::on_the_ui_thread(|| …)`: one thread of its own, made the UI thread, runs them one after the other.

For whole programs, `KOMPOZ_HEADLESS=1` runs an app without a display, and `KOMPOZ_SCRIPT` drives it (`wait 30; click 70 70; shot after.png; quit`; a mouse's command takes modifier keys first, `click ctrl 70 70`, `wheel shift 70 70 0 -3`, and `key ctrl+=` presses a shortcut): the shots are drawn by the real renderer (lavapipe in CI) and compared with approved pictures. A shot is the window's own pixels, from its first frame on as on the screen; a transparent window's keeps its alpha (straight, as a PNG's is), so what shows through its glass on the screen (the desktop, a blur) is not in it. A script also fills the clipboard as another app would, so what an app does with a copy made elsewhere is tested without touching the system's clipboard: `clipfiles "/tmp/a b.png" /tmp/c.txt` (files copied in a file manager: a `text/uri-list` of their `file://` URIs; a path with blanks in double quotes), `cliptext some text` (the rest of the line), `cliphtml <b>bold</b> text` (`text/html`, and its text as `text/plain`) and `clipclear` (nothing on it); the app is told the change if it follows the clipboard (`ClipboardChangedEffect`). These four are the headless platform's only: with a window each is an error in the log (`'clipfiles' is the headless platform's only`) and the system's clipboard is left as it is.

Every command keeps to its form: a line with too few words, too many, or a word that isn't what it should be (a number where one goes, a name the command knows) is an error in the log naming the command and its form, and is left out (`kompoz: script: 'wheel 70 70 0 -10 5': expected wheel [modifiers] x y notches, or wheel [modifiers] x y dx dy`); a command it doesn't know lists those there are. The forms: `wait [frames]`, `realtime`, `sleep ms`, `click`, `rclick`, `mclick`, `down`, `up`, `move`, `mdown`, `mmove` and `mup` with `[modifiers] x y`, `fdown`, `fmove` and `fup` with `id x y`, `drag` and `mdrag` with `[modifiers] x1 y1 x2 y2`, `swipe x1 y1 x2 y2 [frames]`, `wheel [modifiers] x y notches` (up positive) or `wheel [modifiers] x y dx dy` (sideways, right positive, then up: `wheel 70 70 0 -10` turns it ten notches down, `wheel 70 70 3 0` three to the right), `zoom x y [factor]`, `dropfile x y path`, `droptext x y text`, `window focuslost|focusgained|minimized|restored|close|minimize`, `type text`, `key name`, `resize width height`, `shot path.png` (a path with blanks in double quotes), the four clipboard commands above and `quit`.

`down`, `move` and `up` are a finger's; `mdown`, `mmove` and `mup` are the mouse's primary button pressed (the mouse moved there first), the mouse moved, the button let go, each its own command, so a script waits frames and takes shots in the middle of a mouse's drag: `mdown 40 20; wait 1; mmove 60 60; wait 1; mmove 200 215; wait 2; shot over.png; mup 200 215` shows a drop target's highlight under the drag, which `mdrag` (the whole drag in one step) never lets a shot see. Each takes modifier keys too (`mdown ctrl 40 20`), held for that command alone.

Time is virtual while a script runs (16.7 ms a frame), so animations come out the same each run; after `realtime` it is real, and each command's input is at the time it runs, in an app of windows too (the windows take what the script hands them in real time with it). So `realtime; click 70 70; sleep 100; click 70 70` is a double click on a `combinedClickable` with `onDoubleClick`, and a single click is told once the double tap's timeout has passed: a script waits for it (`sleep 500`, or `wait` frames) before it looks.

What KompozR does on other threads is waited for too while the time is virtual: before each frame the script waits, in real time, for the background work in flight (`background_work_in_flight`: an image read, a font found, a media opened and its first picture decoded, a seek's picture), its virtual time unmoved meanwhile, as a test's `wait_for_idle` waits for it. So what that work brings is there at the same frame each run, however long a loaded machine takes, and a shot of a video player shows its picture and its length. A thread of your own counts the same while a `BackgroundWork` of it lasts (`BackgroundWork::begin()`, done when dropped), for work that ends by itself. The script waits ten seconds at most at a time; past that it goes on, says so in the log, and waits again once the work in flight is all done. After `realtime` nothing is waited for.

A script's `key` takes its names, letters and modifier prefixes in any case: `key F11`, `key Ctrl+S`, `key Escape` are `key f11`, `key ctrl+s`, `key escape` (a capital letter is its key; Shift is named, `key shift+a`); a name it doesn't know is an error in the log that lists the names there are (`unknown key 'F25' (the keys: enter, backspace, …)`). What a key does is the app's, as on a display: an app whose F11 takes its window full screen (`LocalWindowFullscreen.current.toggle()`) does it headless too, and the headless window then fills its screen (`KOMPOZ_HEADLESS_SCREEN=WxH`, 1920x1080 by default), maximized as well, and has its size back as it floats again: the content reads both (`isFullscreen`, its window's size) and a `shot` shows it.

A single instance (part 10) is tested headless by launching the app twice with one group named: `KOMPOZ_HEADLESS=1 KOMPOZ_HEADLESS_SINGLE_INSTANCE=handover`. The later launch hands its command line and directory to the first and ends with 0 before composing anything; the first hears it through its `SecondInstanceHandler`. Without the variable each headless run is its own, and with it a run never reaches the app the user has running (its claim is `<app id>.headless.<group>`), so tests running side by side give each their own group.

Media play in tests too: where no platform engine plays one (headless, a test's rule — on its thread, or in a coroutine of KompozR's), a video or a sound plays on the test's clock (`kompoz_media_engine::clocked`): its length, picture size and tracks read by KompozR, its position moving as the clock does (paused, sought, at another rate, ended as a player is), its frames KompozR's own decoding where the app links the codec library for it (VP8 and VP9 with `media-codecs-vpx`, AV1 with `media-codecs-av1`, Theora with `media-codecs-theora`), else a dark picture of its shape. A test steps the clock and checks the controls; `ClockedEngine::with_media` describes a URL no file is behind. Nothing is fetched: a URL it wasn't given fails as on a device offline, with a `NetworkError` (ExoPlayer's connection failure), so a test of a player's error state needs no server.
