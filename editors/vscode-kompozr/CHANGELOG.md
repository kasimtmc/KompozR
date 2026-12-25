# Changes

## Unreleased

- A hover shows an API item as Android Studio does: its declaration with Kotlin's defaults
  (`contentPadding: PaddingValues = PaddingValues(0.dp)`, `state: LazyListState = rememberLazyListState()`), its
  description and its parameters' in Kotlin's names, its import, and `Rust: path` last; completion's documentation
  and signature help carry the description too (kompoz-lsp's). After a call's completion, signature help opens on
  its parameters: the extension says the client runs `editor.action.triggerParameterHints`.
- Choosing a function or a composable in completion writes its call from its signature: a trailing content lambda
  as braces (`LazyColumn { }`), the parameters without a default as named arguments with Tab stops
  (`Button(onClick = { }) { }`), `()` or `Name()` otherwise; one entry for each overload of other required
  parameters, told apart by their parameters (`Button`'s two). A function's name alone as a statement is Kotlin's
  error, "function invocation `LazyColumn(...)` expected"; an unused value a warning. (kompoz-lsp's.)
- `kompoz-lsp` is found for the file that starts it: the newest built in the file's own Cargo workspace first, then
  the workspace folder's target directories (`editors/server-lookup.json`, the rule and cases the JetBrains plugin
  shares), and it runs in that workspace. A checkout nested in the folder opened (a git worktree) had the folder's
  stale one. **KompozR: Restart kompoz-lsp** looks for the active file's.
- A name that needs a library the app doesn't have ("`Icons.Filled.Add` needs the `icons` library (feature `icons`
  of `kompoz`)") has the code `missing-library` and the quick fix **Add the `icons` library**, which edits the app's
  `Cargo.toml` as `kompoz add icons` does (the feature in `kompoz`'s `features`, or the library's crates), comments
  and layout kept; the error goes with the next check after the manifest is saved. (kompoz-lsp's; the extension itself is unchanged)

- An app's `Cargo.toml` says on a dependency's line when a KompozR library doesn't go with the app's core (an error:
  cargo refuses the two cores), when two cores or two versions of a library are in the graph, and when a pair was
  never built together (an information), in `kompoz doctor`'s words; the quick fixes (Ctrl+.) write the version
  `kompoz add` would choose (the preferred one) or raise the core with the libraries that follow it, the file's
  comments and layout kept. A manifest naming a KompozR package starts kompoz-lsp (`Cargo.toml` is among the
  documents it is given, whatever language an extension gives TOML); nothing is fetched: it is read from the lock
  file and the packages cargo already has, so nothing is said before the app's first build.

- A name several of KompozR's packages have is completed as Android Studio completes classes of one name: each
  candidate an entry of its own with its package beside it (`Image`: `dev.kompozr.foundation · default`,
  `dev.kompozr.coil`), the one the name alone means first, choosing another adding its import; one of a library the
  app doesn't have is last and says what it needs. The error of a name with no default (`MediaInfo`) has a quick fix
  for each candidate, "Import dev.kompozr.ui.MediaInfo". (kompoz-lsp's; the extension itself is unchanged.)
- Completion is ranked by relevance: names that start with what is typed, then those whose humps match it (`fMS`:
  `fillMaxSize`), composables first where one can be called, the app's own names and its libraries' before the
  others; its best 150, asked again as more is typed. Hovers and completion details show an API's signature as
  Kotlin declares it, and signature help shows the parameters of the call being written. rustc's warnings are on
  the Kotlin's lines as its errors are, and an error rustc and rust-analyzer both tell at one place is shown once.
  (kompoz-lsp's; the extension itself is unchanged.)

- KompozR's Kotlin files are `.kr` (they were `.kt`), a language of their own, `kompozr`: highlighted, and given to
  kompoz-lsp, as `.kr` files; a `.kt` file is JVM Kotlin (an Android app's own), no longer claimed, and no longer
  meets a Kotlin extension's grammar or server.
- KompozR's imports are under `dev.kompozr.<crate>` (`kompoz-material3`'s names from `dev.kompozr.material3`):
  completion, auto-import and hovers say so. An import of the old root, `plyg.kompozr`, still translates with a
  warning on its line and a quick fix writing the new import; a later release of KompozR removes it.
- The kompoz tool's commands (KompozR's command line, its own repository: kompoz-tool): **KompozR: New App**
  (`kompoz new`, its name, syntax, Android and web asked, then opened), **Add Library** and **Remove Library**
  (`kompoz add|remove` in the active file's app), **Doctor** (`kompoz doctor`: the toolchain and whether the app's
  KompozR packages go together) and **Package App** (`kompoz package <platform> [--check]`), each run as a task in
  the terminal, where the tool asks before it installs or downloads anything. `kompozr.tool.path` names the tool;
  empty: `KOMPOZ_TOOL`, `PATH`, `~/.cargo/bin`.

## 0.2.0

- KompozR's own names in the Kotlin: `@Kompozable` and imports of `plyg.kompozr.<crate>` (`kompoz-material3`'s
  names from `plyg.kompozr.material3`). Completing an API name, or an annotation after `@`, adds its import to a
  `.kt` file (in order among its imports; none when it's imported already, by name or `.*`); `import` lines are
  completed package by package, then the package's names; snippets for a `@Kompozable` function, a `@Preview` and a
  remembered state; a hover names the import. Compose's names (`@Composable`, `import androidx.…`), the generator's
  errors, have quick fixes writing KompozR's (`source.fixAll` for the whole file, `editor.codeActionsOnSave`).
- The grammar scopes `package` and `import` paths (`entity.name.namespace.kotlin`), `.*` and an `as` alias.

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

- `.kt` files as Kotlin, with a grammar of their own (`source.kotlin.kompozr`).
- The Kotlin inside `kompoz! { … }`, `kompoz!( … )` and `kompoz![ … ]` in Rust sources highlighted as Kotlin (a
  grammar injected into Rust's), nested delimiters balanced, the Rust after the block Rust again.
- `kompoz-lsp` started for `.kt` files and Rust sources with `kompoz!`: found in the `kompozr.server.path` setting,
  `KOMPOZ_LSP`, a workspace's `target/` or on `PATH`. It runs the toolchain's rust-analyzer, unless the
  rust-analyzer extension is installed (`kompozr.rustAnalyzer.mode`); `kompozr.rustAnalyzer.path`,
  `kompozr.shadow.enabled` for the shadow-project bridge, `kompozr.server.extraArgs`, `kompozr.trace.server`, and a
  command to restart it.
