# Changes

## Unreleased

- Settings, Tools, KompozR applied with another server (its path, its arguments, the shadow bridge or its
  rust-analyzer) restarts the servers of the open projects cleanly: each project's clients stopped, then started
  again for its open files as a load starts them, those outside the project's content too (a nested checkout's),
  which the platform's own restart left without a server. Applied with only the kompoz tool's path changed, the
  servers keep running.
- A hover shows an API item as Android Studio does: its declaration with Kotlin's defaults
  (`contentPadding: PaddingValues = PaddingValues(0.dp)`, `state: LazyListState = rememberLazyListState()`), its
  description and its parameters' in Kotlin's names, its import, and `Rust: path` last; completion's documentation
  and Parameter Info carry the description too (kompoz-lsp's). After a call's completion, Parameter Info opens on
  its parameters (the server's `editor.action.triggerParameterHints`, run by the plugin as the IDE's action).
- Choosing a function or a composable in completion writes its call from its signature: a trailing content lambda
  as braces (`LazyColumn { }`), the parameters without a default as named arguments with Tab stops
  (`Button(onClick = { }) { }`), `()` or `Name()` otherwise; one entry for each overload of other required
  parameters, told apart by their parameters (`Button`'s two). A function's name alone as a statement is Kotlin's
  error, "function invocation `LazyColumn(...)` expected"; an unused value a warning. (kompoz-lsp's; the IDE's
  client takes the snippets.)
- `kompoz-lsp` is found for each file: the newest built in the file's own Cargo workspace first, then the project's
  target directories (`editors/server-lookup.json`, the rule and cases the VS Code extension shares). One server runs
  for each Cargo workspace, in it: a checkout nested in the project (a git worktree) has its own, not the project's
  stale one; a file opened in LightEdit is looked for from its own directory, not the IDE's configuration one.
- Installed, updated or turned on without a restart, the plugin works at once in the files already open: `.kr`
  highlighting (the TextMate plugin reads its bundles again then; it read them once, at startup), and kompoz-lsp
  started for them, with its colors, errors and completion (the platform asks a provider loaded later about no open
  file: they waited for another file to be opened or a restart). Turned off, the highlighting stops and the servers
  are stopped first, none left running.
- A name that needs a library the app doesn't have ("`Icons.Filled.Add` needs the `icons` library (feature `icons`
  of `kompoz`)") has the code `missing-library` and the quick fix **Add the `icons` library**, which edits the app's
  `Cargo.toml` as `kompoz add icons` does (the feature in `kompoz`'s `features`, or the library's crates), comments
  and layout kept; the error goes with the next check after the manifest is saved. (kompoz-lsp's, under Alt+Enter; the plugin itself is unchanged)

- An app's `Cargo.toml` says on a dependency's line when a KompozR library doesn't go with the app's core (an error:
  cargo refuses the two cores), when two cores or two versions of a library are in the graph, and when a pair was
  never built together (an information), in `kompoz doctor`'s words; the quick fixes (Alt+Enter) write the version
  `kompoz add` would choose or raise the core with the libraries that follow it, the file's comments and layout
  kept. A manifest naming a KompozR package starts kompoz-lsp and is among the files it is given (as `toml`);
  nothing is fetched: it is read from the lock file and the packages cargo already has, so nothing is said before
  the app's first build.

- A name several of KompozR's packages have is completed as Android Studio completes classes of one name: each
  candidate an entry of its own with its package beside it (`Image`: `dev.kompozr.foundation · default`,
  `dev.kompozr.coil`), the one the name alone means first, choosing another adding its import; one of a library the
  app doesn't have is last and says what it needs. The error of a name with no default (`MediaInfo`) has a quick fix
  for each candidate, "Import dev.kompozr.ui.MediaInfo". (kompoz-lsp's; the IDE shows the
  package where it shows a completion's type, and the fixes under Alt+Enter: the plugin itself is unchanged.)
- Completion is ranked by relevance: names that start with what is typed, then those whose humps match it (`fMS`:
  `fillMaxSize`), composables first where one can be called, the app's own names and its libraries' before the
  others; its best 150, asked again as more is typed. Hovers and completion details show an API's signature as
  Kotlin declares it, and parameter info shows the parameters of the call being written. rustc's warnings are on
  the Kotlin's lines as its errors are, and an error rustc and rust-analyzer both tell at one place is shown once.
  (kompoz-lsp's; the plugin itself is unchanged.)

- KompozR's Kotlin files are `.kr` (they were `.kt`): the TextMate grammar and kompoz-lsp take `.kr` files; a `.kt`
  file is JVM Kotlin (an Android app's own), no longer given to the server.
- KompozR's imports are under `dev.kompozr.<crate>` (`kompoz-material3`'s names from `dev.kompozr.material3`):
  completion, auto-import and hovers say so. An import of the old root, `plyg.kompozr`, still translates with a
  warning on its line and a quick fix (Alt+Enter) writing the new import; a later release of KompozR removes it.
- Tools, KompozR: the kompoz tool's actions (KompozR's command line, its own repository: kompoz-tool): **New App**
  (`kompoz new`), **Add Library** and **Remove Library** (`kompoz add|remove` in the selected file's app; adding
  downloads prebuilt parts only when the user says so), **Doctor** (`kompoz doctor`) and **Package App** (`kompoz
  package <platform> [--check]`), their output in the Run tool window. Settings, Tools, KompozR names the tool;
  empty: `KOMPOZ_TOOL`, `PATH`, `~/.cargo/bin`.

## 0.2.0

- KompozR's own names in the Kotlin: `@Kompozable` and imports of `plyg.kompozr.<crate>` (`kompoz-material3`'s
  names from `plyg.kompozr.material3`). Completing an API name, or an annotation after `@`, adds its import to a
  `.kt` file (in order among its imports; none when it's imported already, by name or `.*`); `import` lines are
  completed package by package, then the package's names; snippets for a `@Kompozable` function, a `@Preview` and a
  remembered state; a hover names the import. Compose's names (`@Composable`, `import androidx.…`), the generator's
  errors, have quick fixes (Alt+Enter) writing KompozR's, one by one or the whole file.
- The `.kt` grammar scopes `package` and `import` paths, `.*` and an `as` alias.

- The KompozR Previews tool window (Tools, Show KompozR Previews): the selected source's previews (`#[preview]`,
  Kotlin's `@Preview`) as `kompoz-lsp` draws them into PNGs each time it is saved (its `kompoz/previews`
  notification), following the editor from source to source; a preview's name goes to its line, Refresh draws them
  again; a build's errors are shown in their place.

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
