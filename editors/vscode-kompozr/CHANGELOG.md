# Changes

## 0.2.0

- The preview pane: **KompozR: Show Previews** (the editor title bar's button on Rust and Kotlin files) shows the
  source's previews (`#[preview]`, Kotlin's `@Preview`) beside it, as `kompoz-lsp` draws them into PNGs each time it
  is saved (its `kompoz/previews` notification), following the editor from source to source; a preview's name goes
  to its line, **Refresh** draws them again; a build's errors are shown in their place. `kompozr.previews.onSave`
  (on): drawn on each save, else only when the pane asks.

## 0.1.1

- `kompoz-lsp` not found is said in a notification, naming where it was looked for and how to install it
  (`cargo install --path crates/kompoz-lsp`), with a button to the `kompozr.server.path` setting, and nothing is
  started (`kompoz-lsp` was started by its bare name, and VS Code said only that it didn't start); the next file
  opened, after it is installed, a change of the setting or the restart command looks again. One set in the setting
  or in `KOMPOZ_LSP` that isn't there, or isn't a program, is said so, not started (a relative path is the first
  workspace folder's).
- `kompoz-lsp` built in the project is found in more places: any profile's directory (a custom profile's too) and a
  target triple's (`target/<triple>/<profile>`), the `target/` of the Cargo workspace a folder is a member of, of a
  Cargo project directly in a folder (KompozR's repository checked out there), and `CARGO_BUILD_TARGET_DIR`'s.
- `kompoz-lsp` installed is found where VS Code started from the desktop has no `PATH` to it: `~/.cargo/bin`
  (`CARGO_INSTALL_ROOT`'s, `CARGO_HOME`'s), and the platform's install directories (`~/.local/bin`, Nix's profile,
  `/usr/local/bin`, Homebrew's and MacPorts' on Linux and macOS; Scoop's shims and WinGet's links on Windows).

## 0.1.0

- `.kt` files as Kotlin, with a grammar of their own (`source.kotlin.kompozr`, from the C++ Kompoz's).
- The Kotlin inside `kompoz! { … }`, `kompoz!( … )` and `kompoz![ … ]` in Rust sources highlighted as Kotlin (a
  grammar injected into Rust's), nested delimiters balanced, the Rust after the block Rust again.
- `kompoz-lsp` started for `.kt` files and Rust sources with `kompoz!`: found in the `kompozr.server.path` setting,
  `KOMPOZ_LSP`, a workspace's `target/` or on `PATH`. It runs the toolchain's rust-analyzer, unless the
  rust-analyzer extension is installed (`kompozr.rustAnalyzer.mode`); `kompozr.rustAnalyzer.path`,
  `kompozr.shadow.enabled` for the shadow-project bridge, `kompozr.server.extraArgs`, `kompozr.trace.server`, and a
  command to restart it.
