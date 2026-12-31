# 5. Text and input

Text is KompozR's own and pure Rust: fonts are read with `skrifa`, shaped with HarfRust, the system's fonts and fallbacks found with fontique, emoji included; symbols such as ↕ come from the system's own fallback fonts, in the order the system gives them. Paragraphs follow the full Unicode bidirectional algorithm and line breaking.

## Styled text

An `AnnotatedString` gives parts of one text their own styles; `maxLines` and `overflow` cut a text that doesn't fit.

<!-- example: kr/text_input/styled.kr -->
```kotlin
package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.text.FontWeight
import dev.kompozr.text.SpanStyle
import dev.kompozr.text.TextOverflow
import dev.kompozr.text.buildAnnotatedString
import dev.kompozr.text.withStyle
import dev.kompozr.ui.Modifier

@Kompozable
fun Headline(author: String, title: String) {
    Column(modifier = Modifier.width(200.dp)) {
        // One text, several styles: the spans of an AnnotatedString.
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(author) }
                append(" wrote")
            },
        )
        // Cut to one line, an ellipsis at the end.
        Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleLarge)
    }
}
```

<!-- example: rs/text_input/styled.rs -->
```rust
use kompoz::prelude::*;

#[kompozable]
pub fn Headline(author: String, title: String) {
    Column(
        modifier = Modifier.width(200.dp()),
        content = {
            // One text, several styles: the spans of an AnnotatedString.
            Text(build_annotated_string(|b| {
                let bold = SpanStyle { font_weight: Some(FontWeight::Bold), ..SpanStyle::Default };
                b.with_style(bold, |b| b.append(&author));
                b.append(" wrote");
            }));
            // Cut to one line, an ellipsis at the end.
            Text(
                title.clone(),
                max_lines = 1,
                overflow = TextOverflow::Ellipsis,
                style = MaterialTheme::typography().title_large,
            );
        },
    );
}
```

Links (`withLink`, `LinkAnnotation`), inline content, `TextMeasurer` for drawing text yourself, auto-sized text and `SelectionContainer` are there too.

Bulleted lists are paragraphs of an AnnotatedString (`withBulletList`, `withBulletListItem`, a `Bullet`'s shape, size and brush), drawn as Android draws them. `Hyphens.Auto` hyphenates words with the Knuth–Liang patterns of the text's locale, as Android's Minikin does (see [Hyphenation patterns](#hyphenation-patterns)).

## Hyphenation patterns

`Hyphens.Auto` (with `LineBreak.Paragraph` or `Heading`) breaks a word that doesn't fit at the points the Knuth–Liang patterns of the text's locale give, as Android's Minikin does, with Android's table of languages: the fewest letters each keeps before and after a point (two and three in English), its aliases (`en` hyphenates as British English, `de` as the 1996 orthography, `no` as Bokmål, a script's languages as its main one's), a locale looked up from its most specific tag down. Where its patterns come from, first found first:

1. **What the app gives**: `HyphenatorMap::system().add("tr", hyphenator)`, a `PatternHyphenator` read from a minikin `.hyb` file (`from_hyb`), TeX's patterns (`from_tex`) or a libhyphen dictionary (`from_libhyphen`); `add_alias("la", "la-x-classic")` makes a language hyphenate as another.
2. **The `hyphenation-patterns` library** (crate kompoz-hyphenation-patterns), if the app has it: 71 languages' patterns carried in the program, the same everywhere — Android's languages from the very files Android ships (AOSP's `external/hyphenation-patterns`), and the other languages of TeX's hyph-utf8 whose licences allow it: Turkish, Russian, Swedish, Esperanto, Icelandic, Kazakh, Serbo-Croatian (Serbian in both scripts and Bosnian), Upper Sorbian, Occitan, Romansh, Ancient and polytonic Greek, Pinyin and more. Each language is a feature named by its tag (`en-us`, `de-1996`, `tr`, …): the umbrella's feature `hyphenation-patterns` brings them all; to carry only some, add the crate yourself with `default-features = false` and those languages, and anchor it once in `main.rs` with `kompoz::text::link_hyphenation_patterns!(kompoz_hyphenation_patterns);`. Together they are 1.6 MB; most languages are a few kilobytes (Turkish 1.1 KB, French 8 KB, American English 58 KB, German 118 KB).
3. **The platform's**: Android's own (`/system/usr/hyphen-data`); on Linux and the BSDs the hyphenation dictionaries of the languages installed (libhyphen's, the `hyphen-*` packages); on macOS and iOS CoreFoundation's hyphenation. Windows and the web have none: there only the first two hyphenate.

A locale with none of them is broken after its hyphens and soft hyphens only.

```toml
[dependencies]
kompoz = { version = "0.7", features = ["material3"] }
# Turkish and American English only (the umbrella's `hyphenation-patterns` would bring every language)
kompoz-hyphenation-patterns = { version = "0.6", default-features = false, features = ["tr", "en-us"] }
```

**Licences.** The library carries only patterns whose licences are compatible with KompozR's: MIT, BSD, the LaTeX Project Public License, the Unicode data licence, the FSF's all-permissive licence, the Unlicense, and permissive terms of their authors'. Hungarian, Armenian and Latvian are left out (GPL, LGPL or MPL only), as are Romanian (no licence given) and the Finnish of hyph-utf8 (distribution only; its MIT "school" Finnish, `fi-x-school`, is there); Android's Russian (LGPL) and Swedish (MPL) are hyph-utf8's instead. Catalan stays as Android hyphenates it, by rule. Each language's notice is in the crate's `THIRD-PARTY-NOTICES.txt`: an app that ships the patterns ships that file with its other notices. `cargo xtask hyphen-patterns` makes the data from the patterns' sources, the way AOSP makes Android's (`--check` makes it again and compares).

## Text that changes smoothly

A text that keeps changing can wrap to another line and back, and then everything below it jumps. `SmoothText { … }` (KompozR's own; Compose has none) makes every text inside it glide to its new height instead, and what is below it moves with it: around the app's content for the whole app, around a screen or a single text for just those. `SmoothText(TextTransitionDefaults.crossfade())` also fades the old words out as the new ones come in; it suits a text that changes now and then (a status), not one that changes every frame (a count following a scroll), which a fade would keep half shown.

<!-- example: kr/text_input/smooth.kr -->
```kotlin
package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

@Kompozable
fun SyncStatus(sent: Int, total: Int, slow: Boolean) {
    // Every text in SmoothText glides to its new height when it wraps to more lines or back; what is below it
    // moves with it instead of jumping.
    SmoothText {
        Column(modifier = Modifier.width(200.dp)) {
            Text("Sent $sent of $total${if (slow) " · the connection is slow, this may take a while" else ""}")
            // This one crossfades its words too: for a text that changes now and then.
            SmoothText(TextTransitionDefaults.crossfade()) {
                Text(if (sent == total) "Done" else "Syncing")
            }
        }
    }
}
```

<!-- example: rs/text_input/smooth.rs -->
```rust
use kompoz::prelude::*;

#[kompozable]
pub fn SyncStatus(sent: i32, total: i32, slow: bool) {
    // Every text in SmoothText glides to its new height when it wraps to more lines or back; what is below it
    // moves with it instead of jumping.
    SmoothText(
        content = {
            Column(
                modifier = Modifier.width(200.dp()),
                content = {
                    let note = if slow { " · the connection is slow, this may take a while" } else { "" };
                    Text(format!("Sent {sent} of {total}{note}"));
                    // This one crossfades its words too: for a text that changes now and then.
                    SmoothText(
                        transition = TextTransitionDefaults::crossfade(),
                        content = {
                            Text(if sent == total { "Done" } else { "Syncing" });
                        },
                    );
                },
            );
        },
    );
}
```

- It works for every design system's `Text` (and `BasicText`), since they read the transition from `LocalTextTransition`. `TextTransitionDefaults.standard()` (the default) glides the height; `crossfade()` fades too; `none()` turns it off in a part of the UI. `TextTransition(sizeAnimationSpec = …, fadeAnimationSpec = …)` sets your own specs. The defaults are Material 3's standard motion: a spatial spring for the height (damping 0.9, stiffness 700), an effects spring for the fade (stiffness 1600).
- Only a change of the text glides: when the room the text has changes (the window resized or turned), it follows at once, so dragging a window's edge stays direct. Its first layout isn't animated, it is clipped only while it glides, and with animations off (the system's reduced motion, the animator duration scale at 0) a text changes at once.
- The height comes from `Modifier.animateContentHeight()` (also KompozR's own), which you can put on any layout: only its height animates, as `animateContentSize` would.
- The animations run on the frame clock, as all others do, so a test steps them (part 12).

## Text fields

A text field keeps what the user types in a `TextFieldState` (`rememberTextFieldState()`), its text read as `state.text`. An `InputTransformation` filters what comes in (`InputTransformation.maxLength(20)` refuses an edit that would make the text longer), `lineLimits` says how many lines it has. The value-based `OutlinedTextField(value, onValueChange)` (`StringOutlinedTextField` in Rust) is deprecated, as in Compose's Material 3 1.6: use the state-based fields, as below.

<!-- example: kr/text_input/field.kr -->
```kotlin
package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

@Kompozable
fun NameField() {
    val name = rememberTextFieldState()
    Column {
        // The field keeps what the user types in `name`; an edit that would make it longer than 20 is refused.
        OutlinedTextField(
            state = name,
            label = { Text("Name") },
            inputTransformation = InputTransformation.maxLength(20),
            lineLimits = TextFieldLineLimits.SingleLine,
        )
        Text("${name.text.length} / 20")
        if (name.text.isNotBlank()) Text("Hello, ${name.text}")
    }
}
```

<!-- example: rs/text_input/field.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

#[kompozable]
pub fn NameField() {
    let name = remember_text_field_state();
    Column(
        content = {
            // The field keeps what the user types in `name`; an edit that would make it longer than 20 is refused.
            OutlinedTextField(
                name.clone(),
                label = Some(Rc::new(|_: &dyn TextFieldLabelScope| Text("Name"))),
                input_transformation = Some(InputTransformation.max_length(20)),
                line_limits = TextFieldLineLimits::SingleLine,
            );
            let text = name.text();
            Text(format!("{} / 20", text.chars().count()));
            if !text.trim().is_empty() {
                Text(format!("Hello, {text}"));
            }
        },
    );
}
```

Input goes through each platform's own input method: Wayland's text-input, X11's XIM, Windows' TSF and IMM, macOS's NSTextInputClient, Android's InputConnection, the web's composition events; Android's software keyboard and its IME actions, `KeyboardOptions` and `KeyboardActions`, `BasicSecureTextField` for passwords, input transformations and output transformations.

A right click in a text field or a `SelectionContainer` opens its text context menu (cut, copy, paste, select all). With `KompozFoundationFlags::set_is_new_context_menu_enabled(true)` it is Compose 1.12's new text context menu: an app adds its own items with `Modifier.appendTextContextMenuComponents { item(...) }`, takes items away with `Modifier.filterTextContextMenuComponents`, and can show the menu itself by providing `LocalTextContextMenuDropdownProvider` or `LocalTextContextMenuToolbarProvider`. A double click or a long press on a URL, an email address or a phone number selects all of it (smart selection, `KompozFoundationFlags::is_smart_selection_enabled`). On Android a touch selection shows every item of the menu, the app's own too, in the floating toolbar, and other apps' text actions (Translate, a dictionary's) come after the text's own items while smart selection is on (part 10).

## How typed text arrives

Text reaches an app two ways, and which one depends on what is typing.

- **Key events**: a hardware key pressed and let go. The focused element's `Modifier.onKeyEvent` (and `onPreviewKeyEvent`, before its children) gets a `KeyEvent`: its `key`, `type` (`KeyDown`, `KeyUp`), the modifiers (`isCtrlPressed`, `isShiftPressed`…) and `utf16CodePoint`, the character the key types with the layout and Shift as they are. Despite its name it is the whole Unicode character, and 0 when the key types nothing: arrows, Shift, F-keys, a dead key (its accent waits for the next key).
- **The text input session**: what an input method makes (accents composed, Chinese, Japanese and Korean input, dictation, the phone's software keyboard, a pasted emoji from the system's picker). It never comes as key events: it comes as edit commands, text committed and text still being composed (shown under the caret, not final yet), deletions around the caret, a selection, to the one session that is open. A text field opens one while it is focused; nothing else gets this text.

So a text field is what you want for text. A view without one, a game or a terminal-like view, picks by what it needs:

- Keys only (a game's WASD, shortcuts, a terminal's Ctrl+C and arrows, plain typing on a hardware keyboard): make it focusable, ask for the focus, read `onKeyEvent`. Key events go only to the focused element, so `focusRequester` + `focusable()` + `requestFocus()` are needed; the window's own `onPreviewKeyEvent` (desktop's `Window` and `singleWindowApplication`) sees every key before the focused element, its `onKeyEvent` every key the focused path didn't take.

<!-- example: kr/text_input/keys.kr -->
```kotlin
package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

// A game's or a terminal's keys, no text field: the focused element gets each key event, with the character the
// key types (0 for none: arrows, Shift, a dead key).
@Kompozable
fun KeyPad() {
    var typed by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    Box(
        modifier = Modifier
            .size(240.dp, 80.dp)
            .focusRequester(focus)
            .onKeyEvent { e ->
                when {
                    e.type != KeyEventType.KeyDown -> false
                    e.key == Key.Backspace -> {
                        typed = typed.dropLast(1)
                        true
                    }
                    e.utf16CodePoint > 0 && !e.isCtrlPressed -> {
                        typed += e.utf16CodePoint.toChar()
                        true
                    }
                    else -> false
                }
            }
            .focusable(),
    ) {
        Text("Typed: $typed")
    }
    // Key events go to the focused element: this one asks for the focus.
    LaunchedEffect(Unit) { focus.requestFocus() }
}
```

<!-- example: rs/text_input/keys.rs -->
```rust
use kompoz::prelude::*;

// A game's or a terminal's keys, no text field: the focused element gets each key event, with the character the
// key types (0 for none: arrows, Shift, a dead key).
#[kompozable]
pub fn KeyPad() {
    let typed = remember(mutable_state_of(String::new()));
    let focus = remember(FocusRequester::new());
    let on_key = {
        let typed = typed.clone();
        move |e: &KeyEvent| {
            if e.r#type != KeyEventType::KeyDown {
                return false;
            }
            if e.key == Key::Backspace {
                typed.update(|t| {
                    t.pop();
                });
                return true;
            }
            match char::from_u32(e.utf16_code_point as u32) {
                Some(c) if e.utf16_code_point > 0 && !e.is_ctrl_pressed() => {
                    typed.update(|t| t.push(c));
                    true
                }
                _ => false,
            }
        }
    };
    Box(
        modifier = Modifier.size_wh(240.dp(), 80.dp()).focus_requester(&focus).on_key_event(on_key).focusable(),
        content = { Text(format!("Typed: {}", typed.get())) },
    );
    // Key events go to the focused element: this one asks for the focus.
    LaunchedEffect((), {
        focus.request_focus();
    });
}
```

- All typed text (an input method's, a phone's software keyboard's): open a text input session yourself, with `LocalTextInputService.current.startInput(…)`. While it is open the input method is on, the software keyboard is asked for (`ImeOptions`' keyboard type and action say which), and every edit comes to your callback; `dispose()` it when the view leaves (a `DisposableEffect`). An `EditProcessor` applies the commands as a field does; in Rust you can also match them yourself (`EditCommand::CommitText { text, .. }`, `SetComposingText`, `Backspace`…). `notifyFocusedRect` tells the input method where your caret is, for its candidate window. Only one session is open at a time: a text field focused later takes over, and yours ends.

<!-- example: kr/text_input/console.kr -->
```kotlin
package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.text.EditProcessor
import dev.kompozr.ui.*

// Typed text with the input method (accents, Chinese, Japanese, the phone's keyboard) and no text field: a text
// input session of its own. The input method sends edit commands (text committed, text still being composed,
// a backspace…); an EditProcessor applies them as a text field would.
@Kompozable
fun Console() {
    var line by remember { mutableStateOf("") }
    val input = LocalTextInputService.current
    DisposableEffect(Unit) {
        val processor = EditProcessor()
        val session = input.startInput(
            TextEditState(),
            ImeOptions(),
            { commands -> line = processor.apply(commands).text },
            { action -> },
        )
        onDispose { session.dispose() }
    }
    Text("> $line")
}
```

<!-- example: rs/text_input/console.rs -->
```rust
use kompoz::prelude::*;
use std::cell::RefCell;

// Typed text with the input method (accents, Chinese, Japanese, the phone's keyboard) and no text field: a text
// input session of its own. The input method sends edit commands (text committed, text still being composed,
// a backspace…); an EditProcessor applies them as a text field would.
#[kompozable]
pub fn Console() {
    let line = remember(mutable_state_of(String::new()));
    let input = LocalTextInputService.current();
    let shown = line.clone();
    DisposableEffect((), move || {
        let processor = RefCell::new(EditProcessor::new());
        let shown = shown.clone();
        let session = input.start_input(
            TextEditState::default(),
            ImeOptions::default(),
            move |commands: &[EditCommand]| shown.set(processor.borrow_mut().apply(commands).text().to_string()),
            |_: ImeAction| {},
        );
        on_dispose(move || session.dispose())
    });
    Text(format!("> {}", line.get()));
}
```

A terminal usually wants both: key events for Enter, arrows, Ctrl and the function keys, the session for the text itself. With a session open, a key that types arrives both ways, as a key event and as the session's text: take the characters from the session and the other keys from `onKeyEvent`.

On each platform:

- The input method is on only while a session is open, everywhere: with none, typing gives key events alone, without composition.
- Windows: characters from `WM_CHAR`, the input methods through TSF (`KOMPOZ_WIN_IME=imm32` uses IMM32 instead). macOS: `NSTextInputClient`. Linux: Wayland's text-input-v3, X11's XIM.
- Android: a hardware keyboard's keys are key events with their characters; the software keyboard doesn't send keys: it edits through the session's `InputConnection` (commits, compositions, deleting around the caret), so a view reading only key events gets almost nothing from it.
- Web: the browser's keys while nothing is being composed; input methods type into a hidden text area, and the session gets its composition events; the keys pressed during a composition are not passed on.
