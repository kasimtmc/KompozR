# Previews

A preview shows one composable on its own, with the size, theme, font scale and locale you give it, without running the whole app. `#[preview]` in Rust and `@Preview` in Kotlin's syntax are Compose's `@Preview`:

```kotlin
@Preview(name = "Dark", uiMode = Configuration.UI_MODE_NIGHT_YES, showBackground = true)
@Preview(widthDp = 200, fontScale = 1.5f, locale = "tr")
@Kompozable
fun CounterPreview() {
    Counter()
}
```

```rust
#[preview(name = "Dark", ui_mode = Configuration::UI_MODE_NIGHT_YES, show_background = true)]
#[preview(width_dp = 200, font_scale = 1.5, locale = "tr")]
#[kompozable]
fn CounterPreview() {
    Counter();
}
```

A preview is a composable that takes nothing (or only parameters with defaults, but one whose values a provider gives: below) and isn't generic. In Kotlin, `@Preview` on another function is left alone, as Kotlin's compiler leaves it; in Rust it is an error.

## A provider's values

Compose's `@PreviewParameter`: one parameter of a preview gets its values from a `PreviewParameterProvider`, and each value is a preview of its own.

```kotlin
class UserProvider : PreviewParameterProvider<User> {
    override val values = listOf(User("Ada"), User("Linus"), User("Grace"))
    override fun getDisplayName(index: Int): String? = if (index == 0) "First" else null
}

@Preview
@Kompozable
fun UserPreview(@PreviewParameter(UserProvider::class, limit = 2) user: User) {
    UserCard(user)
}
```

```rust
#[derive(Default)]
struct UserProvider;

impl PreviewParameterProvider<User> for UserProvider {
    fn values(&self) -> Vec<User> {
        vec![User::new("Ada"), User::new("Linus"), User::new("Grace")]
    }

    fn get_display_name(&self, index: i32) -> Option<String> {
        (index == 0).then(|| "First".to_string())
    }
}

#[preview]
#[kompozable]
fn UserPreview(#[preview_parameter(UserProvider, limit = 2)] user: User) {
    UserCard(user);
}
```

- The provider is made as Compose makes it, with no arguments: in Rust with `Default` (or `constructor = expr` for one made otherwise), in Kotlin with its constructor (an `object` as it is). `values` is a `List` in KompozR (Kotlin's is a `Sequence`).
- `limit` shows the first values only. A provider with no values gives no previews.
- Each value's preview is named as Android Studio names it: the preview's name and the provider's `getDisplayName(index)` in parentheses (`UserPreview (First)`), else the parameter's name and the index (`UserPreview (user 1)`, its digits as many as the last index's). Its id is the preview's with the index: `module::UserPreview[1]`, `module::UserPreview#1[0]` for a function's second preview; its PNG `module.UserPreview.0.1.png`.
- Only one parameter may have it; the function's other parameters need defaults. Each of a function's previews (`@Preview` repeated, a multipreview) is shown for each value.

## Parameters

| Rust | Kotlin | |
| --- | --- | --- |
| `name` | `name` | Its name ("Function - name" where it is shown). |
| `group` | `group` | A group name. |
| `width_dp`, `height_dp` | `widthDp`, `heightDp` | Its size; without one, its content's own size, up to the device's screen. |
| `show_background` | `showBackground` | Drawn on a background: white, or `background_color`. Without it, on nothing (transparent in a PNG). |
| `background_color` | `backgroundColor` | ARGB, Kotlin's `Long`: `0xFF202020`. |
| `ui_mode` | `uiMode` | Android's `Configuration.UI_MODE_*` bits: `UI_MODE_NIGHT_YES` shows the dark theme (`is_system_in_dark_theme`), `UI_MODE_NIGHT_NO` the light one. |
| `font_scale` | `fontScale` | The text size (`LocalDensity`'s font scale). |
| `locale` | `locale` | A BCP 47 tag (`"tr-TR"`) or Android's form (`"fr-rCA"`, `"b+sr+Latn"`): the configuration's locales, KompozR's texts, the layout direction, the resources' language. |
| `device` | `device` | `Devices.PIXEL_5`, `Devices.TABLET`, an `"id:…"` or a `"spec:width=…dp,height=…dp,dpi=…"` (with `parent=` and `orientation=`): the screen's size and density. |
| `show_system_ui` | `showSystemUi` | The device's whole screen (KompozR draws no status bar). |
| `wallpaper` | `wallpaper` | `Wallpapers.*`: the dynamic color scheme of Compose's example wallpapers. |
| `api_level` | `apiLevel` | Kept for code that reads it; there are no API levels outside Android. |

`@Preview` can be repeated. Compose's multipreview annotations are there too: `#[preview_light_dark]` / `@PreviewLightDark`, `#[preview_font_scale]` / `@PreviewFontScale`, `#[preview_screen_sizes]` / `@PreviewScreenSizes`, `#[preview_dynamic_colors]` / `@PreviewDynamicColors`. In Kotlin's syntax the arguments must be constants: literals, `Configuration.UI_MODE_*` (joined with `or`), `Devices.*`, `Wallpapers.*`.

Previews are the `preview` library's: the `kompoz` crate's feature `preview` (`kompoz add preview`). Rust: `#[preview]` comes from `kompoz::preview` (also in `kompoz::prelude`), or from the `kompoz-preview` crate where you don't use the `kompoz` crate. It may be written before or after `#[kompozable]`.

## Seeing them

**In a window.** Any KompozR program shows a preview instead of the app when `KOMPOZ_PREVIEW` names it, by its function's name, its `name`, "Function - name" or its id (`module::Function`, `module::Function#1` for a function's second preview, `module::Function[2]` for a provider's third value; a name of several previews shows the first):

```bash
KOMPOZ_PREVIEW=CounterPreview cargo run -p counter
kompoz preview                             # in the app's folder: lists them; type a number to open one
kompoz preview list
kompoz preview "CounterPreview - Dark"
kompoz preview render out/ --file src/counter.rs
kompoz preview -p counter                  # a package of the workspace you are in (or --manifest-path <Cargo.toml>)
```

`KOMPOZ_PREVIEW_LIST=1` lists the program's previews; `KOMPOZ_PREVIEW_RENDER=<dir>` draws them headless into PNGs (those of `KOMPOZ_PREVIEW_FILE`, or the one `KOMPOZ_PREVIEW` names, or all) with an index, `previews.tsv`, and ends. A PNG is the preview's own size (its content's, cut to it, or the size it asks), at its device's density (a phone's 420 dpi without one; `KOMPOZ_PREVIEW_SCALE` instead).

**In the editor.** kompoz-lsp draws a source's previews each time you save it, with your package's program: it builds it (`cargo build -p <package> --bins`, in your target directory, so the build is the one you already have) and runs it with `KOMPOZ_PREVIEW_RENDER` into `target/kompoz-previews/`. A package needs a binary to draw its previews with; a library's previews are drawn by a binary that uses it.

- **VS Code**: *KompozR: Show Previews* (the button in the editor's title bar) opens the pane beside the editor. It follows the editor from file to file; a preview's name takes you to its line; *Refresh* draws them again. `kompozr.previews.onSave` turns drawing on save off.
- **RustRover and CLion**: the *KompozR Previews* tool window (Tools, Show KompozR Previews), the same.
- **Kate**: `kompoz-lsp --kate` adds an external tool, *KompozR Preview* (Tools, External Tools, KompozR): it draws the document's previews and opens the one the cursor is in, in your image viewer. On the command line: `kompoz-lsp --preview src/counter.rs --line 42`.

While previews are drawn the last ones stay; a build's errors, or why a preview couldn't be drawn, are shown in their place.

## How they are found

`#[preview]` puts a small entry into a section of the program that the linker gathers from every crate it links: `kompoz_previews` on Linux and Android (ELF, read between `__start_` and `__stop_`), `__DATA,__kompozprev` on macOS, `.kpzprev$m` between `.kpzprev$a` and `.kpzprev$z` on Windows. Nothing runs before `main`, and nothing is registered by hand. On the web, which has no such sections, each entry is exported from the module and the page lists them. A crate that the program doesn't use isn't linked, so its previews aren't there either.
