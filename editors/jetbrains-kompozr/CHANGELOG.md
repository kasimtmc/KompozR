# Changes

## 0.1.1

- `kompoz-lsp` not found is said in a notification, naming where it was looked for and how to install it
  (`cargo install --path crates/kompoz-lsp`), with an action to Settings, Tools, KompozR, and nothing is started (it
  was started by its bare name, which the IDE looked for on its own `PATH` and reported as an IDE error); the next
  file opened, after it is installed, or the settings applied, looks again. One set in the settings or in
  `KOMPOZ_LSP` that isn't there, or isn't a program, is said so, not started (a relative path is the project's).
- `kompoz-lsp` built in the project is found in more places: any profile's directory (a custom profile's too) and a
  target triple's (`target/<triple>/<profile>`), the `target/` of the Cargo workspace the project is a member of, of
  a Cargo project directly in it (KompozR's repository checked out there), and `CARGO_BUILD_TARGET_DIR`'s.
- `kompoz-lsp` on `PATH` is looked for on the user's shell's `PATH`, which an IDE started from the desktop doesn't
  have; then in `~/.cargo/bin` (`CARGO_INSTALL_ROOT`'s, `CARGO_HOME`'s) and the platform's install directories
  (`~/.local/bin`, Nix's profile, `/usr/local/bin`, Homebrew's and MacPorts' on Linux and macOS; Scoop's shims and
  WinGet's links on Windows).

## 0.1.0

- `kompoz-lsp`, KompozR's language server, for `.kt` files and Rust sources with `kompoz!` (or `kompoz_file!`) in
  them, in RustRover and CLion (2026.3 and later): `kompoz-lsp --lsp --no-rust-analyzer`, the IDE's own Rust support
  keeping the Rust; its colors (semantic tokens) for the Kotlin asked for in these files.
- `kompoz-lsp` found in Settings, Tools, KompozR, in `KOMPOZ_LSP`, built in the project's `target/` (or
  `CARGO_TARGET_DIR`), on `PATH` or in `~/.cargo/bin`; extra arguments, and the shadow-project bridge turned off
  (`--no-shadow`) or given its rust-analyzer (`--shadow-rust-analyzer`) there. Applied, the settings restart it.
- `.kt` files highlighted with the plugin's Kotlin grammar (a TextMate bundle: the VS Code extension's grammar).
