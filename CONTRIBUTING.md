# Contributing to KompozR

Thank you for helping. This file says how the project is built and tested, what CI checks, and how code and commits are written here. Türkçesi: [CONTRIBUTING.tr.md](CONTRIBUTING.tr.md).

## Building

```bash
scripts/install.sh --check     # what your system has and lacks for each platform (Windows: scripts\install.ps1 -Check)
cargo build                    # the workspace, for this computer
cargo test                     # its tests
cargo run -p counter           # a small example; cargo run -p showcase --release for all the components
```

- One workspace: `crates/core/*` is the core every app gets (the runtime, UI, foundation, graphics, text, animation, lifecycle, navigation events, the platform and its `-sys` crate, the GPU renderer, the macros and the Kotlin syntax, the test support, and the `kompoz` umbrella); `crates/libs/*` are the add-on libraries (Material 3, the icons, navigation, resources, media and its codecs, WebView, FileKit, the system services, the components' libraries …), each enabled by its feature of `kompoz`; `editors/` holds the language server (`kompoz-lsp`) and the editors' plugins, `examples/` the apps, `xtask/` the development commands.
- Rust's stable toolchain, Rust 1.95 or newer (the MSRV, see "The stable API"), builds everything but the web, which uses a nightly with `rust-src`: `cargo +nightly check-web --workspace` (an alias in `.cargo/config.toml`).
- Cross-checks for other targets: `cargo clippy --target x86_64-pc-windows-gnu`, `aarch64-linux-android`, `aarch64-apple-darwin` (see the `cross` job in `.github/workflows/ci.yml` for the packages each covers).
- The workspace is large. Use as many jobs as your machine affords; the project's own notes about limiting `cargo -j` are for its maintainers' shared machine, not for you.

## Tests

`cargo test --workspace` runs everything that needs no display or GPU: the runtime, layout, text, Material, the Kotlin syntax (compile-pass and compile-fail tests included), the guide's examples, the headless UI tests (`kompoz::test`). Tests that need more of the system say so, and are skipped without it unless their variable asks for them:

| Variable | What the tests then require |
| --- | --- |
| `KOMPOZ_GPU_REQUIRED=1` | a Vulkan device (Mesa's lavapipe, a software driver, is enough); the renderer's tests against `crates/core/kompoz-gpu/tests/golden` |
| `KOMPOZ_DISPLAY_TESTS=1` | a real display: Wayland (Weston), X11 (Xvfb), Windows' and macOS's windows |
| `KOMPOZ_XKB_REQUIRED=1`, `KOMPOZ_DBUS_REQUIRED=1`, `KOMPOZ_CURL_REQUIRED=1` | libxkbcommon, a D-Bus daemon, libcurl on Linux |
| `KOMPOZ_WPE_REQUIRED=1` | WPE WebKit (the Linux WebView) |
| `KOMPOZ_GSTREAMER_REQUIRED=1`, `KOMPOZ_MEDIA_FOUNDATION_REQUIRED=1`, `KOMPOZ_SMTC_REQUIRED=1` | GStreamer (the Linux media engine), Media Foundation and the System Media Transport Controls (Windows) |
| `KOMPOZ_RUST_ANALYZER_REQUIRED=1`, `KOMPOZ_KATE_REQUIRED=1` | rust-analyzer and Kate for the language server's tests |

Per platform:

- **Linux**: all of the above; the display tests on Weston and Xvfb as CI's `linux-display` job runs them.
- **Windows**: `cargo test` on Windows (MSVC), the display tests with `KOMPOZ_DISPLAY_TESTS=1`; the Windows target is also checked from Linux with MinGW.
- **macOS**: `cargo test` and the display tests on a Mac.
- **Android**: `cargo xtask android build|install|shots|compare|a11y` with the SDK and NDK, on a device or an emulator; `cargo xtask android ci-emulator` runs CI's emulator checks, and `webview-check`, `filekit-check`, `window-check` and `media-check` the examples' and the media engines' checks.
- **Web**: `cargo +nightly check-web --workspace`; `cargo xtask web test` (the Counter's and the showcase's shots in a headless browser), `cargo xtask web webview-check` and `web media-check` (the WebView and the media player in the browser) and `cargo xtask web-gpu-test` (the renderer on WebGPU).
- **Unsafe code** in the pure crates runs under Miri, which finds out-of-bounds and uninitialized reads, aliasing violations and data races. Install it once with `rustup +nightly component add miri rust-src`, then run one crate at a time, e.g. `cargo +nightly miri test -p kompoz-runtime --lib --test runtime --test macros` or `cargo +nightly miri test -p kompoz-av1 --lib`. Miri is thousands of times slower: tests that are too slow under it take smaller inputs under `cfg(miri)` (or `#[cfg_attr(miri, ignore)]` when they hold no unsafe code), and tests that read their files from `tests/data` need `MIRIFLAGS=-Zmiri-disable-isolation`. CI's `miri` job runs the quick set on every push (the runtime, the decoders' own tests, the JPEG decoder's SSE2 code, the core count); `.github/workflows/miri-weekly.yml` runs the slower one weekly (AV1 and VP8/VP9 on real streams on one and two threads, the GPU crate's pure parts, Opus and Theora). Code behind FFI, inline assembly or NEON cannot run under Miri.
- **Fuzzing**: what reads untrusted input has a fuzz target in `fuzz/` (cargo-fuzz, libFuzzer, with AddressSanitizer and debug assertions): the Kotlin front end (`kotlin_parse`, `kotlin_translate`), the D-Bus and Wayland decoders (`dbus_message`, `wayland_events`), XML, vector drawables, SVG, path data and images (`xml`, `vector_drawable`, `svg`, `path_data`, `image`), the codecs (`av1`, `vp8`, `vp9`, `theora`, `opus`, `vorbis`, `mp3`, `flac`), the containers and streaming manifests (`media_probe`, `media_demux`, `manifests`). `fuzz/` is a workspace of its own, which no other build builds. Install cargo-fuzz once with `cargo install cargo-fuzz --locked` (it runs on a nightly), then `cargo xtask fuzz list` shows the targets and their groups, and `cargo xtask fuzz run <target>… | --group <group> | --all [--time <seconds>]` runs them one at a time, each for 60 seconds by default, their corpora seeded from the test fixtures (`fuzz/corpus/`, `fuzz/seeds/`); a crash's input lands in `fuzz/artifacts/<target>/`, and the command prints how to run it again. Under cargo-fuzz (`cfg(fuzzing)`) the FLAC and Ogg checksums let a wrong value through, so the fuzzer's changes reach the code they guard. A bug a fuzzer finds is fixed with a regression test in its crate. `.github/workflows/fuzz-weekly.yml` runs every group weekly (and by hand, with a time and a group), each target for ten minutes, keeping the crashes' inputs as an artifact for seven days.

## CI

`.github/workflows/ci.yml` runs on every push to main, pull request and run by hand: formatting, clippy with warnings as errors, the workspace's tests, the generated files' checks (below), the MSRV's build and the API-break checks ("The stable API"), the GPU tests on lavapipe, the display tests, Miri, the language server and the editor plugins, cross-checks, the Android build and emulator, Windows, macOS, the web, and the packages. A pull request is merged when CI is green.

**Which jobs run.** CI tests what a change touches. Its first job, `changes`, runs `cargo xtask affected`, and every other job runs only if that job's answer names it:

- The changed files map to the packages whose folders hold them (or that read them from another package's folder through `#[path]`, `include_str!`, `include_bytes!`). The affected packages are those whose build has a changed package: the package with all its features and dev-dependencies, and its dependencies with the features they are asked for. A library's change affects the library, the umbrella and the apps that enable it, not the others.
- A change to the core (the umbrella's build without features: the runtime, UI, foundation, platform, GPU and macro crates), to xtask, or to how everything is built (`ci.yml`, `.github/actions/`, the root `Cargo.toml` and `Cargo.lock`, the toolchain, `.cargo/`) runs everything. So does a file outside the packages that no rule names.
- Every job declares what it tests or builds, taken from its steps: every `-p`, every example, every xtask command that builds an app. A job runs when one of those packages is affected, in its build for the job's platform (with that target's dependencies). The gpu and web-gpu jobs compare the showcase's pages with approved pictures, on lavapipe and in the browsers, and the showcase shows every library. So a change to any library, kompoz-sonner for instance, runs them, and they catch the library's broken look. A crate only the web builds runs web-gpu, not gpu.
- The OS jobs (Windows, macOS, Android and its emulator, cross, the Linux display, and the packages) are the exception: they run only when a changed package carries that OS's code, or when one of their own files changes. A package carries an OS's code if it has `cfg(target_os = …)`- or `cfg(unix)`-gated code or dependencies, an `android/` module, JavaScript for the web, or Windows resources. The core carries every platform. Their tested sets are still declared and checked, but they don't select these jobs. The reason: a library without an OS's code compiles to the same code on every OS. The linux job tests it, and gpu and web-gpu render it. What differs by OS (fonts, the GPU backend, windowing) lives in the core or in the platform libraries, and changing those runs these jobs.
- The linux job builds and tests only the affected packages (`cargo clippy`/`cargo test -p …`), and so do the cross, Android, Windows, macOS and web-check jobs' workspace steps when their jobs run. A change that reaches no app gpu or web-gpu render and carries no OS's code, a guide example for instance, runs only the Linux jobs. The features job runs when the umbrella or an example is affected; Miri, the language server, the shaders and the WPE WebView when their crates are; the language server's job also when the Kotlin Counter is, which it checks through its shadow project (`cargo xtask check -p counter-kotlin`).
- Docs-only changes (`docs/`, the root's Markdown, LICENSE, NOTICE) run the `docs` job only (`cargo xtask docs --check`, `components-list --check`, `catalog --check`). A guide example is a package (`docs/guide/examples`), so its change runs the docs checks and its tests.
- The editors' extensions run their own jobs (`editors/vscode-kompozr`, `editors/jetbrains-kompozr`), and so do the scripts the jobs call.

The table of what each job tests or builds is in one place, `JOBS` in `xtask/src/affected.rs`, and the platforms each package carries are its `PLATFORMS`. `cargo xtask affected --check` (the linux job runs it) fails when a job of `ci.yml` is missing from the table, when a job doesn't ask the `changes` job, when a step names a package (`-p`, an xtask command's app, a Gradle build's crate) that its job's entry doesn't list or the entry lists one no step names, when a step over the affected packages isn't declared, or when the code gates a platform its package doesn't declare. A new job, or a new step, goes into `ci.yml` and into `JOBS` together.

To see what a change would run: `cargo xtask affected` (against `origin/main`, the working tree included), `--base <ref>`, or `--files <path>…`. The output lists the changed and affected packages, each job with its reason, and an estimate of the time.

**Everything runs** on a push to main, on a tag, and on a run by hand by default. To force a full run on a branch, use `gh workflow run ci.yml --ref <branch>` (or "Run workflow" on GitHub). To run only the branch's change against main, add `-f selection=affected`; against another base, the branch it was made from, add `-f base=<branch or commit>` too (a branch made from a stage's branch: against main, the stage's own change to `ci.yml` runs everything). A pull request always runs its change against its base.

**Required checks.** A job that a change doesn't need is skipped, and a skipped job would hold a merge if branch protection required it. So branch protection should require one check, `ci-ok`: it runs last, needs every job, and passes when none failed or was cancelled (skipped ones pass). It fails when the selection itself failed. Don't list the other jobs as required.

**Times.** `xtask/ci-times.txt` keeps each job's time on the full runs before the selection, and a target for each kind of change: `full`, `platform` (an OS job runs: a package carrying an OS's code changed), `packages` (a library without an OS's code: the Linux jobs, gpu and web-gpu), `docs`, and `other`. The last job, `ci-times`, measures the run's wall-clock and runner minutes and writes them to the summary. Over its kind's target is a warning, never a failure. As with the budgets, a target goes down by a commit, or up with its reason in the commit message. `.github/workflows/release.yml` makes the packages and, on a `v*` tag, the GitHub release, its notes taken from [CHANGELOG.md](CHANGELOG.md)'s entry for the version.

## The xtask commands

`cargo xtask <task>` (`xtask/src/main.rs` lists them all). Those that write committed files have a `--check` (CI runs them all; the Compose sources the Material generators read are fetched there at the versions and checksums of `.github/compose-sources.sha256`, which a generator moved to another version updates); run the writing form when you change what they read:

| Command | Writes | From |
| --- | --- | --- |
| `cargo xtask kotlin-index` | the API index: each package's fragments (`kompoz-index/macros.txt`, `kompoz-index/kotlin.txt`), the umbrella's `kompoz-index/umbrella.txt`, `src/prelude_picks.rs` and `src/libraries.rs` (from `crates/core/kompoz/libraries.txt`) | the public API's sources: run it after changing any public function, method or type |
| `cargo xtask docs` | the guide's and the READMEs' quoted examples | `docs/guide/examples` |
| `cargo xtask components-list` | `docs/components.md`, `docs/components.tr.md` | the API index |
| `cargo xtask catalog` | `docs/catalog.md`, `docs/catalog.tr.md` | the crates' manifests (`cargo metadata`, their Android manifests), `crates/core/kompoz/libraries.txt`, the umbrella's and the crates' `src/lib.rs`, the API index, the guide's headings: run it after adding a library, a feature, a public submodule or a guide section a library's entry links to |
| `cargo xtask shaders` | the compiled shaders (SPIR-V, MSL, WGSL) | `crates/core/kompoz-gpu/shaders/*.slang` (needs Slang) |
| `cargo xtask wayland` | the Wayland protocols' Rust | their XML |
| `cargo xtask material3-tokens`, `material3-strings`, `adaptive-strings`, `compose-ui-strings`, `material-icons` | Material's tokens, texts and icons | the libraries' sources jars and aars |
| `cargo xtask tzdata` | the web's time zone database | `/usr/share/zoneinfo` |
| `cargo xtask versions` | each package's `[package.metadata.kompoz]` (its part, the core it works with, its Android module from its `build.gradle.kts`), the libraries' own versions, the version of every dependency on another KompozR package, the umbrella's `kompoz-set.txt` and `compat-matrix.txt`, kompoz-macros' copy of kompoz-resources' XML reader | the manifests: run it after changing a version, a dependency or an Android module |

Others: `showcase-shots`, `android …`, `web …`, `web-gpu-test`, `windows-dist`, `package …`, `new …`, `dev …`, `preview …`, `compat`, `publish …`, `api`, `semver`, `msrv`, `manifests` ("The stable API").

## Versions and publishing

KompozR follows semantic versioning (PLAN.md section 1): the core and each library are released with their own versions, a patch fixes, a minor version adds what is compatible, a major one (in 0.x a minor one) breaks.

- **The core** is `crates/core/*`: one version, the workspace's (`[workspace.package] version`). `kompoz-runtime` `links` to `kompozr-core`, so an app's graph has one core.
- **A library** (`crates/libs/*`) has its own `version` in its manifest; the crates of one library (`crates/core/kompoz/libraries.txt`) have one version. Its `[package.metadata.kompoz]` says `part = "library"` and `core = "<requirement>"`, the core versions it works with; its dependencies on the core's crates ask for that requirement, those on other libraries for their versions (dev-dependencies have no version: Cargo leaves them out of a published manifest). The tool (`editors/kompoz-lsp`) is the same with `part = "tool"`.
- **What Cargo doesn't see** is declared beside it: `[package.metadata.kompoz.android]` (written from the Android module's `build.gradle.kts`: its namespace, SDK levels and Maven artifacts; one SDK level and one version of a Maven group in every module), `[package.metadata.kompoz.web]` (its JavaScript), `[[package.metadata.kompoz.system]]` (each system library it loads at run time: its name, the versions that work, the platforms, the files, whether it fails without it).
- **The tested set** (`crates/core/kompoz/kompoz-set.txt`, published with the umbrella) has every package's version and declaration; **the matrix** (`crates/core/kompoz/compat-matrix.txt`) every (package version, core version) pair CI has built: the workspace's, and those crossed with each release (a `v*` tag whose tree has a set). `cargo xtask compat` builds the crossed ones (the linux job, after fetching the tags; `--list` shows them, `--all` builds the workspace's too); a pair that fails fails CI, and the fix is the package narrowing its `core` or the code fixed. kompoz-api-index's `compat` module reads both, for the `kompoz` tool (`kompoz add`, `kompoz doctor`).

`cargo xtask versions` writes all of it from the manifests, `--check` (the linux job) fails where something differs. To change a version: `cargo xtask versions --set core 0.4.0` (the core; a library whose `core` doesn't take the new one gets it, said, to be built and tested), `--set media 0.3.1` (a library's crates), `--set kompoz-qr 0.3.1` (one crate).

**Deprecation.** A public API is marked `#[deprecated(note = "use X")]` for at least one minor version before it is removed (Kotlin's `@Deprecated` in a Kotlin file); `#[kompozable]` and `#[named]` put the mark on what callers name, so each use warns, in Rust and in the Kotlin syntax. Removal is a breaking change, in the CHANGELOG.

**Publishing** is a maintainer's decision, never CI's. `cargo xtask publish --list` prints the packages in dependency order; `--dry-run` (the linux job) checks each package's files (its index fragments, Android module, web JavaScript; the umbrella's set and matrix), its description and licence, and makes every `.crate` (under crates.io's 10 MiB) without publishing; `--dry-run --verify` also builds each from its `.crate`, as `cargo publish` does first. `cargo xtask publish --yes` publishes from a clean tree in that order, passing over a version crates.io already has (crates.io limits how fast new crates are published: when it stops, run it again, or `--from <crate>`). A source two packages both compile is copied into each (`#[path]` out of a package isn't in it once published); `cargo xtask versions` keeps the copies the same.

## The stable API

What a release has is a promise, kept by CI:

- **The MSRV.** KompozR builds with Rust 1.95 or newer: the workspace's `rust-version` (`[workspace.package]`, every package inherits it). It is the newest `rust-version` among the dependencies (`cargo xtask msrv` says which one); clippy's `incompatible_msrv` lint, part of every clippy run, catches a standard library API newer than it, and CI's `msrv` job builds the workspace with that very compiler (the language's features). It is raised only by a minor release (0.x: a minor one), never by a patch, and said in the CHANGELOG. `cargo xtask msrv --check` (the linux job) checks that every package inherits it, that no dependency needs a newer Rust, that `ci.yml`'s `MSRV` is the same, and that the docs say it.
- **The public API.** What a release has stays until a breaking release (0.x: the next minor one), and goes only after a release marked it `#[deprecated]` (see "Deprecation" above). `cargo xtask api` (CI's `api` job) compares the public API of every package with the last release's (the newest `v*` tag), under each feature set of the umbrella's matrix (the core alone, each feature alone, the key combinations, `full`): rustdoc's JSON on the web's pinned nightly, every public path with its signature, the re-exports followed across the crates. A path removed (or put behind a feature it didn't need: "gated"), or whose signature changed, is a break: one deprecated in the release may go; any other must be written in `xtask/api-breaks.txt` with why (`<removed|gated|changed|any> <path pattern> <why>`, reviewed with the change; the file is started anew after each release). A package with breaks must take a breaking version when it is released: while its version is still the release's, the task says which (`its next release is a breaking one (0.4.0)`); a version compatible with the release's (0.3.1 after 0.3.0) fails it. `--list` prints the feature sets, `--base <tag>` compares with another release; the full report is `target/api/report.txt`. The API checked is the host's (Linux's in CI).
- **cargo-semver-checks.** `cargo xtask semver` (the `api` job's next step) runs [cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks)' lints on the same rustdoc JSON, both trees, each package's configuration under each feature set (`--current-rustdoc`, `--baseline-rustdoc`: the release's tree is its tag's, nothing is built again). They see what a path's signature doesn't: an auto trait (`Send`, `Sync` …) or a trait impl a type lost, a field or variant added to an exhaustive struct or enum, a trait's new required item or its sealing, `#[must_use]`, `#[repr]`, a function's `const` or `unsafe` (`cargo semver-checks --list`). Each failure is a break, judged as the api check's are: a path gone (`*_missing`) is `removed` (or `gated`; one deprecated in the release may go), any other `changed`, acknowledged by an entry of that class in `xtask/api-breaks.txt`, `any`, or one for the lint alone: `semver:<lint> <path pattern> <why>` (the api check leaves those to this task); `cargo semver-checks --explain <lint>` says what a lint means. A package new since the release has nothing to compare. It needs the tool: `cargo install cargo-semver-checks --version 0.52.0 --locked` (CI's, `ci.yml`'s `CARGO_SEMVER_CHECKS_VERSION`: one that reads the pinned nightly's JSON). The report is `target/api/semver-report.txt`.
- **The manifests.** `cargo xtask manifests --check` (the linux job) checks every package's `[package.metadata.kompoz]` against the manifest standard ([docs/reference/en/manifest.md](docs/reference/en/manifest.md): its keys, types and values, the files an app names), and that its page in both languages names every key; `--keys` lists them. Third parties' libraries keep [the libraries' rules](docs/reference/en/libraries.md).

## Budgets

What an app built on KompozR costs is held to the numbers of `xtask/budgets.txt`, checked by CI's `linux` job:

- **Crates** (`crates` lines): the most crates the counter example and the umbrella's core build (`cargo tree -e normal,build`). `cargo xtask budgets --check` fails above them, and says when a package is under its number.
- **Binary size** (`size` lines, per target): the counter's release binary, stripped, may be at most the recorded bytes plus the line's tolerance (3%). `cargo xtask budgets --size` builds it in release for the host, strips a copy, prints the size and the delta, and fails above the tolerance. Each line says where it was measured (`ci-rustc-<version>` or `local-rustc-<version>`): a different toolchain or linker gives a different size, so the check fails only where its number was measured (CI against CI's number) and only warns elsewhere. CI puts the numbers in the job's summary, with the lines it would record.
- **Build time** (`build-seconds` lines): the release build's time `--size` measured, a warning above the recorded seconds times the line's factor (1.5), never a failure.

A budget goes down by a commit whenever it can. Raising one is a decision: make it on purpose, in a commit of its own whose message says why (a library the core needs now, a feature worth its bytes). To update the numbers: `cargo xtask budgets` writes the `crates` lines from what `cargo tree` says; `cargo xtask budgets --size --update` writes the host's `size` and `build-seconds` lines from what it measured where it runs. For CI's numbers (the ones the check holds CI to), copy the lines the `linux` job's summary prints into `xtask/budgets.txt`. A toolchain update that moves the size past the tolerance is updated the same way, saying so in the message.

## Code

- **Compose's names and behaviour.** Composables, constants and types keep Compose's names (`Column`, `Arrangement.spacedBy`); Rust's methods and parameters are their snake case (`spaced_by`, `vertical_arrangement`). Compose and the original libraries are the reference for API and behaviour; where KompozR does something differently, the code says why.
- **Every public API works from plain Rust** as well as from `#[kompozable]` bodies and Kotlin: `#[named]` gives Compose's named and default parameters, and a plain entry point (a `_with` form, a builder) takes every argument.
- **Comments explain why**: what something is and does, and why it is done this way, in English, tersely, in the voice of the crate around them. Don't narrate what the next line obviously does.
- **No stubs.** No `todo!()`, `unimplemented!()`, TODO comments or placeholder behaviour in what you submit: finish what you start, or leave it out and say what is missing in the pull request.
- **Both syntaxes.** A new component gets tests in Rust and in Kotlin's syntax (`crates/core/kompoz/tests/kotlin_*.rs`); a new public API needs `cargo xtask kotlin-index`.
- **Android's Kotlin packages.** A library's Android classes are in `dev.kompozr.<library>` (a dot for each word of its crate's name: `kompoz-storage-volumes` is `dev.kompozr.storage.volumes`), its Gradle module's namespace the same; only the core's are in `dev.kompozr`. `cargo xtask android-packages --check` checks that and that every class the Rust side names (`find_class`, JNI signatures, `Java_dev_kompozr_…` symbols) is there.
- **Tests come with the change**: a bug fix with a test that failed before it.
- `cargo fmt --all` (the repository's `rustfmt.toml`) and `cargo clippy --workspace --all-targets -- -D warnings` clean.

## Commits

- One logical change per commit, its message saying what changed and why, in English: a summary line, then as much as the reader needs.
- No attribution trailers (`Co-Authored-By:`, "Generated with …") and no tool signatures in messages.
- Stage files by name; don't commit build output, local settings or secrets.

## Reference pictures

Some tests compare what is drawn with approved pictures: the renderer's goldens (`crates/core/kompoz-gpu/tests/golden`), the showcase's (`examples/showcase/reference`, light and dark, 1× and 2×; `REVISION` says when and from what they were made), the Counter's and the platforms' shots. A picture is approved by a maintainer, never by the change that alters it:

1. Make the change; run `cargo xtask showcase-shots compare` (or the test that compares). The differing pictures and their differences are written beside the run (CI uploads them as artifacts).
2. If the new pictures are right, say so in the pull request with the differences attached; don't replace the references in it.
3. A maintainer, having looked, writes them anew (`cargo xtask showcase-shots reference --note "<why>"`) and commits them on their own.
