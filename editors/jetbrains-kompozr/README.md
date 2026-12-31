# KompozR for RustRover and CLion

For [KompozR](https://github.com/kasimtmc/kompozr)'s UI code, written in Kotlin's syntax: inside `kompoz! { … }`
blocks of Rust sources, and in whole `.kr` files read by `kompoz_file!("screen.kr")`.

- **kompoz-lsp**, KompozR's language server, is started for `.kr` files and for Rust sources with `kompoz!` (or
  `kompoz_file!`) in them, as `kompoz-lsp --lsp --no-rust-analyzer`: the IDE's own Rust support keeps the Rust, the
  server the Kotlin (the generator's errors on the Kotlin's lines, and rustc's through its shadow-project bridge;
  hovers with an item's documentation and samples, completion that writes the call, signature help (Parameter Info
  after a call's completion), going to definitions). The IDE asks it for its colors (semantic tokens) in these
  files, the Kotlin's.
- **`.kr` files** are highlighted with the plugin's Kotlin grammar, a TextMate bundle (the VS Code extension's
  grammar, `editors/vscode-kompozr/syntaxes/kotlin.tmLanguage.json`): RustRover and CLion have no Kotlin of their
  own. The VS Code extension's injection for `kompoz!` has no counterpart here: a `.rs` file is the Rust plugin's,
  highlighted by its own lexer, not TextMate, so the Kotlin in a `kompoz!` block takes its colors from the server's
  semantic tokens.
- **KompozR's own names**: the Kotlin imports KompozR's names from `dev.kompozr.<crate>` (`kompoz-material3`'s
  from `dev.kompozr.material3`) and annotates with `@Kompozable`. Completing a name of the API (or an annotation
  after `@`) adds its import to a `.kr` file; an `import` line is completed package by package; a name several
  packages have (`Image`: the foundation's, Coil's) is listed once for each, its package beside it, the one the
  name alone means first (`default`, no import), the others adding the import that makes the name theirs, and the
  error of such a name with no default (`MediaInfo`) has a quick fix (Alt+Enter) for each, "Import
  dev.kompozr.ui.MediaInfo"; snippets write a
  `@Kompozable` function and a `@Preview`. Compose's names (`@Composable`, `import androidx.…`) are errors whose
  quick fixes (Alt+Enter) write KompozR's, one by one or the whole file at once.
- **Compatibility, in `Cargo.toml`**: a manifest that names a KompozR package (`kompoz`, `kompoz-camera` …) is the
  server's file too (started for it, told as `toml`). What `kompoz doctor` reports of the app is shown on the
  dependency's line, from `kompoz`: a library for another core than the app's (`other-core`, an error), two cores
  (`two-cores`, an error), a library in two versions (`two-versions`, a warning), a pair never built together
  (`untested`, an information). The quick fixes (Alt+Enter) edit `Cargo.toml` only, its comments and layout kept:
  **Use kompoz-camera 0.3.1, the newest one tested with core 0.3.0** (the version `kompoz add` would write) and,
  where the version is for a newer core, **Use KompozR's core 0.4.0, which kompoz-camera 0.4.0 works with**, `kompoz` set to
  the tested set of that core (from 0.7.0 the umbrella's version is the set's number, not the core's). Nothing
  is fetched: the server reads the lock file and the packages cargo already has (`cargo metadata --offline
  --locked`), so nothing is said before the app's first build; it reads again each time a file is saved.
- **A library the app doesn't have**: a name that needs one ("`Icons.Filled.Add` needs the `icons` library (feature
  `icons` of `kompoz`)", code `missing-library`) has the quick fix (Alt+Enter) **Add the `icons` library**, which edits the
  app's `Cargo.toml` as `kompoz add icons` does: the feature in the `kompoz` dependency's `features`, or the
  library's crates for an app without the umbrella; comments and layout stay.
- **Previews**: the KompozR Previews tool window (on the right; Tools, Show KompozR Previews) shows the selected
  source's previews (`#[preview]` on a `#[kompozable]` function, Kotlin's `@Preview` on a `@Kompozable` one; a
  `@PreviewParameter`'s values each one), each under its name (which goes to its line), as `kompoz-lsp` draws them
  each time the source is saved: it builds the source's package's program (`cargo build -p <package> --bins`, in
  the project's target directory: a package needs a binary to draw its previews with) and runs it headless
  (`KOMPOZ_PREVIEW_RENDER`) into `target/kompoz-previews/`. A build's errors, or why a preview wasn't drawn, are
  shown in its place; Refresh draws them again; the window follows the editor.

## Setting up

Build `kompoz-lsp` (`cargo install --path editors/kompoz-lsp` in KompozR's repository, or `cargo build -p kompoz-lsp`
in it). The plugin finds it for each file, in this order (the VS Code extension's is the same rule:
`editors/server-lookup.json` describes it, with the cases both editors' tests run):

1. Settings, Tools, KompozR (a relative path is the file's Cargo workspace's);
2. `KOMPOZ_LSP` in the environment;
3. the newest `kompoz-lsp` built in the file's own Cargo workspace (the nearest directory above the file whose
   `Cargo.toml` has a `[workspace]` table, else its package's): its `target/` and `CARGO_TARGET_DIR` (or
   `CARGO_BUILD_TARGET_DIR`; a relative one the workspace's). A file opened on its own (LightEdit) is so looked for
   from its own directory, not the IDE's;
4. else the newest built in a target directory of the project, when the file is in it, in a profile's directory
   (`debug/`, `release/`, a custom profile's) or a target triple's (`<triple>/release/`): the project's `target/`,
   the `target/` of the Cargo workspace it is a member of (a crate opened on its own), of a Cargo project directly in
   it (KompozR's repository checked out there), and `CARGO_TARGET_DIR`'s;
5. `kompoz-lsp` on `PATH`, the user's shell's (an IDE started from the desktop has a `PATH` of its own);
6. the directories programs are installed in that such an IDE may not have on its `PATH`: `~/.cargo/bin`
   (`CARGO_INSTALL_ROOT`'s or `CARGO_HOME`'s `bin` where set: `cargo install` puts it there), then `~/.local/bin`,
   `~/.nix-profile/bin`, `/usr/local/bin` and Homebrew's on Linux; `/opt/homebrew/bin`, `/usr/local/bin`,
   `/opt/local/bin` and `~/.local/bin` on macOS; Scoop's shims and WinGet's links on Windows.

A path set in the settings or in `KOMPOZ_LSP` is that one: where it isn't there or isn't a program, nothing else is
started in its place. Where there is no `kompoz-lsp`, a notification says so, with where it looked and how to install
it, and an action to Settings, Tools, KompozR; nothing is started, and the next file opened (after `kompoz-lsp` is
installed) or the settings applied look again.

One server runs for each file's Cargo workspace (else the project, else the file's directory), with the
`kompoz-lsp` found for it and in that directory: a checkout nested in the project (a git worktree in it) has its own,
with its own `kompoz-lsp`, beside the project's.

Settings, Tools, KompozR also has the server's extra arguments, and the shadow-project bridge: on or off
(`--no-shadow`), and its rust-analyzer (`--shadow-rust-analyzer`; empty: `rust-analyzer` on `PATH`,
`rustup component add rust-analyzer`). Applied, they restart the server.

## The kompoz tool's actions

Tools, KompozR runs the `kompoz` tool (KompozR's command line, `cargo install --locked --git
https://github.com/kasimtmc/kompoz-tool kompoz-tool`) in the selected file's app (the nearest folder with a
`Cargo.toml`, else the project's), its output in the Run tool window:

- **New App…**: `kompoz new`, its name, folder, UI syntax, Android project and web page asked; then opened.
- **Add Library…** / **Remove Library…**: `kompoz add|remove` of the names typed (KompozR's libraries, `media
  camera`; a feature; any crate, `name@version`). Adding asks whether to download the prebuilt parts the libraries
  need (`--yes`), else fetches none (`--no-fetch`).
- **Doctor**: `kompoz doctor`, the toolchain's report and whether the app's KompozR packages go together.
- **Package App…**: `kompoz package <platform>`, with `--check` if asked.

The tool is the one in Settings, Tools, KompozR, else `KOMPOZ_TOOL`, else `kompoz` on `PATH`, else in the install
directories above; where it isn't, a notification says how to install it.

## Building

Gradle needs a JDK (the IDE's own, its `jbr/`, will do) and an IDE to build against: a local one (no download) with
`-PidePath`, else RustRover 2026.3 is downloaded.

```sh
JAVA_HOME=/path/to/rustrover/jbr ./gradlew buildPlugin -PidePath=/path/to/rustrover
```

`build/distributions/kompozr-jetbrains-<version>.zip` is then installed from disk (Settings, Plugins). `./gradlew test`
runs the unit tests (where the server is found, its arguments); `./gradlew verifyPlugin` runs JetBrains' Plugin
Verifier against the IDE built with (or RustRover and CLion 2026.3 downloaded).
