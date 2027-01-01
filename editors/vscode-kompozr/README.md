# KompozR for VS Code

For [KompozR](https://github.com/kasimtmc/kompozr)'s UI code, written in Kotlin's syntax: inside `kompoz! { … }`
blocks of Rust sources, and in whole `.kr` files read by `kompoz_file!("screen.kr")`.

- **Highlighting**: `.kr` files (language `kompozr`) are Kotlin, with a grammar of their own
  (`source.kotlin.kompozr`). In Rust sources the Kotlin inside `kompoz! { … }`, `kompoz!( … )` and `kompoz![ … ]`
  is highlighted as Kotlin (a grammar injected into VS Code's Rust one), up to the delimiter that closes the
  macro's; the Rust after it is Rust again. `kompoz_file!` is an ordinary macro call.
- **kompoz-lsp**, KompozR's language server: the generator's errors on the Kotlin's own lines, and rustc's through
  its shadow-project bridge (a second rust-analyzer over the Rust the Kotlin translates to, for type errors and
  type-accurate hovers); hovers (an item's declaration, documentation and samples), completion that writes the
  call, signature help and going to definitions in the Kotlin. It stands in front of the
  toolchain's rust-analyzer, which answers for the Rust around the Kotlin: no rust-analyzer extension is needed.
- **KompozR's own names**: the Kotlin imports KompozR's names from `dev.kompozr.<crate>` (`kompoz-material3`'s
  from `dev.kompozr.material3`) and annotates with `@Kompozable`. Completing a name of the API (or an annotation
  after `@`) adds its import to a `.kr` file; an `import` line is completed package by package; a name several
  packages have (`Image`: the foundation's, Coil's) is listed once for each, its package beside it, the one the
  name alone means first (`default`, no import), the others adding the import that makes the name theirs, and the
  error of such a name with no default (`MediaInfo`) has a quick fix for each, "Import
  dev.kompozr.ui.MediaInfo"; snippets write a
  `@Kompozable` function and a `@Preview`. Compose's names (`@Composable`, `import androidx.…`) are errors whose
  quick fixes write KompozR's, one by one or the whole file at once (`source.fixAll`, also on save).
- **Compatibility, in `Cargo.toml`**: a KompozR library that doesn't go with the app's core is marked on its
  dependency's line (the version, where it has one), in `kompoz doctor`'s words, with quick fixes (see below).
- **A library the app doesn't have**: a name that needs one ("`Icons.Filled.Add` needs the `icons` library (feature
  `icons` of `kompoz`)", code `missing-library`) has the quick fix **Add the `icons` library**, which edits the
  app's `Cargo.toml` as `kompoz add icons` does: the feature in the `kompoz` dependency's `features`, or the
  library's crates for an app without the umbrella; comments and layout stay.
- **Previews**: the previews of a source (`#[preview]` on a `#[kompozable]` function, Kotlin's `@Preview` on a
  `@Kompozable` one) beside it, drawn by `kompoz-lsp` each time it is saved (see below).

## Setting up

Install the toolchain's rust-analyzer (`rustup component add rust-analyzer`) and build `kompoz-lsp`
(`cargo install --path editors/kompoz-lsp` in KompozR's repository, or `cargo build -p kompoz-lsp` in it). The
extension finds `kompoz-lsp` for the file that starts it, in this order (the JetBrains plugin's is the same rule:
`editors/server-lookup.json` describes it, with the cases both editors' tests run):

1. the `kompozr.server.path` setting (a relative path is the file's Cargo workspace's);
2. `KOMPOZ_LSP` in the environment;
3. the newest `kompoz-lsp` built in the file's own Cargo workspace (the nearest directory above the file whose
   `Cargo.toml` has a `[workspace]` table, else its package's): its `target/` and `CARGO_TARGET_DIR` (or
   `CARGO_BUILD_TARGET_DIR`; a relative one the workspace's). A checkout nested in the folder opened, a git worktree
   in it, so has its own `kompoz-lsp`, not the folder's;
4. else the newest built in a target directory of the workspace folder the file is in, in a profile's directory
   (`debug/`, `release/`, a custom profile's) or a target triple's (`<triple>/release/`): the folder's `target/`, the
   `target/` of the Cargo workspace it is a member of (a crate opened on its own), of a Cargo project directly in it
   (KompozR's repository checked out there), and `CARGO_TARGET_DIR`'s;
5. `kompoz-lsp` on `PATH`;
6. the directories programs are installed in that VS Code started from the desktop may not have on its `PATH`:
   `~/.cargo/bin` (`CARGO_INSTALL_ROOT`'s or `CARGO_HOME`'s `bin` where set: `cargo install` puts it there), then
   `~/.local/bin`, `~/.nix-profile/bin`, `/usr/local/bin` and Homebrew's on Linux; `/opt/homebrew/bin`,
   `/usr/local/bin`, `/opt/local/bin` and `~/.local/bin` on macOS; Scoop's shims and WinGet's links on Windows.

A path set in `kompozr.server.path` or `KOMPOZ_LSP` is that one: where it isn't there or isn't a program, nothing
else is started in its place. Where there is no `kompoz-lsp`, a notification says so, with where it looked and how
to install it, and a **Settings** button to `kompozr.server.path`; nothing is started, and the next file opened
(after `kompoz-lsp` is installed), a change of the setting or **KompozR: Restart kompoz-lsp** looks again.

The server starts when a `.kr` file or a Rust source with `kompoz!` (or `kompoz_file!`) in it is opened, or any Rust
source while it is the one in front of rust-analyzer. One serves the window (the Rust it may answer for, in front of
rust-analyzer, is the whole window's), found for the file that started it, and run in that file's Cargo workspace.
**KompozR: Restart kompoz-lsp** starts it again (after a rebuild of `kompoz-lsp`, say), found for the active file.

## Previews

**KompozR: Show Previews** (the button in the editor's title bar of a Rust or `.kr` file) opens the preview pane
beside the editor. It shows the source's previews (a `@PreviewParameter`'s values each one), each under its name:
the PNGs `kompoz-lsp` draws each time the source is saved (with `kompozr.previews.onSave`), building the source's
package's program (`cargo build -p <package> --bins`, in the project's own target directory: a package needs a
binary to draw its previews with) and running it headless with `KOMPOZ_PREVIEW_RENDER` (into
`target/kompoz-previews/`). While they are drawn the last
ones stay; a build's errors, or why a preview wasn't drawn, are shown in their place. A preview's name goes to its
line; **Refresh** draws them again. The pane follows the editor from source to source.

## Compatibility warnings in Cargo.toml

A `Cargo.toml` that names a KompozR package (`kompoz`, `kompoz-camera` …) is kompoz-lsp's document too. What
`kompoz doctor` reports of the app is shown where it is written, from `kompoz` (the diagnostics' source):

| Code | Severity | What |
| --- | --- | --- |
| `other-core` | error | the library works with another core than the app's (cargo refuses to build two cores) |
| `two-cores` | error | the app's graph has two versions of KompozR's core |
| `two-versions` | warning | a library is in the graph in two versions |
| `untested` | information | this version and the app's core were never built together by KompozR's CI |

The quick fixes (Ctrl+.) edit `Cargo.toml` only, its comments and layout kept: **Use kompoz-camera 0.3.1, the newest
one tested with core 0.3.0** (preferred: the version `kompoz add` would write) and, where the library's version is
for a newer core, **Use KompozR's core 0.4.0, which kompoz-camera 0.4.0 works with**, which names the app's other
libraries it moves with it and sets `kompoz` to the tested set of that core (the umbrella's version is the
set's number, not the core's: the server reads which core a `kompoz` version has from the set and the matrix). A dependency by `workspace = true` is marked on its line and fixed where the version is
(the workspace's root manifest); one by `path` or `git` is reported from the resolved graph only and has no version
to fix.

Nothing is fetched for this. The server reads the app as cargo has resolved it (`cargo metadata --offline --locked`:
the lock file, the packages already on the disk) and, where cargo can't answer offline, the lock file itself with
the tested set and the matrix of the `kompoz` package beside it. Before the app's first build there is no lock file:
nothing is said of the manifest (the **KompozR** output channel says why), and it is checked again each time a file
is saved.

## The kompoz tool's commands

The app commands run the `kompoz` tool (KompozR's command line, `cargo install --locked --git
https://github.com/kasimtmc/kompoz-tool kompoz-tool`) as a task in the terminal, in the active file's app (the
nearest folder with a `Cargo.toml`), where the tool asks before it installs or downloads anything:

- **KompozR: New App**: `kompoz new`, asking the app's name, its UI's syntax (Kotlin or Rust), whether it has an
  Android project and a web page, and the folder; then opens it.
- **KompozR: Add Library** / **Remove Library**: `kompoz add|remove` of the names typed (KompozR's libraries,
  `media camera`; a feature; any crate, `name@version`): Cargo.toml, the Android modules and permissions, the
  prebuilt parts.
- **KompozR: Doctor**: `kompoz doctor`, the toolchain's report and whether the app's KompozR packages go together.
- **KompozR: Package App**: `kompoz package <platform>`, with `--check` if asked.

The tool is `kompozr.tool.path`, else `KOMPOZ_TOOL`, else `kompoz` on `PATH`, else in the install directories above (`~/.cargo/bin`
first); where it isn't, a notification says how to install it.

## Settings

| Setting | Default | |
| --- | --- | --- |
| `kompozr.server.path` | `""` | The `kompoz-lsp` to run (see above). |
| `kompozr.tool.path` | `""` | The `kompoz` tool the app commands run (see above). |
| `kompozr.server.extraArgs` | `[]` | Arguments after `kompoz-lsp`'s own: rust-analyzer's, passed on to it. |
| `kompozr.rustAnalyzer.path` | `""` | The rust-analyzer `kompoz-lsp` runs (`--rust-analyzer`), and its shadow bridge (`--shadow-rust-analyzer`). Empty: `rust-analyzer` on `PATH`. |
| `kompozr.rustAnalyzer.mode` | `auto` | `auto`: `kompoz-lsp` runs rust-analyzer unless the rust-analyzer extension (`rust-lang.rust-analyzer`) is installed, which then has the Rust to itself (`--no-rust-analyzer`). `kompozr`: always (turn the extension off then). `off`: never. |
| `kompozr.shadow.enabled` | `true` | The shadow-project bridge; off: `--no-shadow`. |
| `kompozr.previews.onSave` | `true` | A source's previews drawn each time it is saved, for the preview pane; off: only when the pane asks. |
| `kompozr.trace.server` | `off` | The messages between VS Code and the server, in the KompozR output channel. |

With the rust-analyzer extension installed and no rust-analyzer set or on `PATH`, the shadow bridge runs the
extension's own server.

## With other extensions

- **A Kotlin extension** keeps `.kt` files, JVM Kotlin (an Android app's own Kotlin among them): KompozR's files are
  `.kr`, a language of their own (`kompozr`), so the two don't meet.
- **rust-analyzer's extension**: in the `auto` mode it keeps the Rust, `kompoz-lsp` the Kotlin. Its semantic
  highlighting may cover the Kotlin's in `kompoz!` blocks; `"editor.semanticHighlighting.enabled": false` for Rust
  (`"[rust]"`) leaves them to the grammar.

## Building

```sh
npm ci --offline     # or npm ci
npm run build        # dist/extension.js (esbuild)
npm test             # unit tests (node --test) and grammar tests (vscode-tmgrammar-test)
npm run package      # kompozr-<version>.vsix (vsce)
```

`test/grammar/rust.tmLanguage.json` is VS Code's own Rust grammar (MIT, from `extensions/rust`), for the grammar
tests of the injection.
