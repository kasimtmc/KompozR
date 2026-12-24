# Libraries on top of KompozR

KompozR's own add-ons (Material 3, media, the WebView …) are libraries on top of its core, and anyone can write one the same way: a component package (a rating bar, a calendar, a chart kind), or a service with its platform parts (a sensor, a payment sheet). This page is the rules such a library keeps, so that an app adds it like KompozR's own, with the same checks and the same promise. Türkçesi: [libraries.md](../tr/libraries.md).

`kompoz new --library <name>` writes one that keeps them: its manifest, a composable with its `prelude`, a headless test, a README.

```bash
kompoz new --library calendar-kompoz
cd calendar-kompoz && cargo test
```

## Name

- `kompoz`, `kompoz-*` and `kompozr*` are the framework's own crates' names: a third party's library takes another (crates.io would let you, KompozR's catalog and tools won't: they take a `kompoz-` crate for one of KompozR's).
- A name that says it is for KompozR helps people find it: `calendar-kompoz`, `<your-brand>-kompoz-charts`.
- A port of a Compose library keeps the original's name in its description and README ("KompozR's port of …'s compose-ratingbar"), as KompozR's own ports do.

## The manifest

The [manifest standard](manifest.md)'s package keys, `part = "library"` and the core it works with:

```toml
[package]
name = "calendar-kompoz"
version = "0.1.0"
edition = "2024"
rust-version = "1.95"           # KompozR's MSRV, or newer
license = "Apache-2.0"          # SPDX: the licence your files are under
description = "A month calendar for KompozR apps"
repository = "https://github.com/example/calendar-kompoz"
keywords = ["kompozr", "compose", "gui"]

[package.metadata.kompoz]
part = "library"
core = "0.4"                    # the core releases it is built and tested with

[dependencies]
kompoz = { version = "0.4", default-features = false, features = ["material3"] }

[dev-dependencies]
kompoz = { version = "0.4", features = ["material3", "test"] }
```

- **`core`** is the core releases you built and tested the library with, in Cargo's requirement syntax; your dependency on `kompoz` asks for the same. An app whose core it doesn't take fails at its first macro, saying which version of your library takes its core (the guide's part 1, "Versions and compatibility"). Widen it only for a core you tested.
- **Depend on `kompoz`** with `default-features = false` and the features you use (`material3`, `icons`, `media` …), no more: an app that adds your library builds what you need, nothing else. Never enable another library's default features. KompozR's own crates (`kompoz-ui`, `kompoz-material3` …) may be named directly too, each with the same requirement; their `#[doc(hidden)]` items are not API and change without notice.
- **`rust-version`** is KompozR's minimum Rust (Rust 1.95), or a newer one if you need it.
- What Cargo doesn't see is declared beside it, as KompozR's libraries do: the Android module (`[package.metadata.kompoz.android]`), the JavaScript for the web (`[package.metadata.kompoz.web]`), the system libraries loaded at run time (`[[package.metadata.kompoz.system]]`, with the versions that work).

`kompoz doctor` reports whether the app's packages, yours among them, take its core; the standard's own check (`manifest::check` of kompoz-api-index) says what is wrong with a manifest.

## The API

- **Compose's shape.** A composable is a `#[kompozable] pub fn` named as Compose names it (`Calendar`, `MonthHeader`), its parameters Rust's (`selected_date`, `on_date_click`), `modifier: Modifier` the first one with a default. Defaults are `#[default(…)]`; a state holder is `remember…State()`; slots are `#[kompozable]` closures. Write the Kotlin signature in the doc comment (`Kotlin: Calendar(selectedDate: LocalDate, …)`), as KompozR's crates do.
- **A `prelude`.** `pub mod prelude` re-exports what an app writes with (the composables, their states, styles and defaults), and nothing whose name another library's prelude has: an app globs several preludes.
- **The stable API promise, as KompozR's.** Semantic versioning: a patch fixes, a minor version adds, a major one (0.x: a minor one) breaks. What a release has stays until a breaking release, and goes only after a release marked it `#[deprecated(note = "use …")]` (`#[kompozable]` puts the mark on what callers name). KompozR checks its own with `cargo xtask api` and cargo-semver-checks' lints (`cargo xtask semver`); a library of its own repository can run the same comparison of rustdoc's JSON, or `cargo-semver-checks`.
- **No `unsafe` without need.** Where you must, say why at each block (`// SAFETY:`) and run the tests under Miri.

## The Kotlin syntax

Apps write KompozR in Kotlin's syntax too (`kompoz_file!`, `kompoz! { … }`). What the Kotlin front end knows of a library is its **index fragments**, shipped in the package beside its manifest: `kompoz-index/kotlin.txt` (its items, their Kotlin names, parameters and defaults) and `kompoz-index/macros.txt` (what the macros rewrite). The front end finds them in the app's dependencies as it compiles.

- Its Kotlin package is your own reverse domain (`com.example.calendar`), never `androidx.*` or `dev.kompozr.*` (nor `plyg.kompozr.*`, KompozR's old root, whose imports still translate as `dev.kompozr`'s until a later release removes them).
- Ship `kompoz-index/` with the crate (a narrowed `include` in `[package]` lists it).
- KompozR writes its own crates' fragments with `cargo xtask kotlin-index`. The `kompoz` tool doesn't yet write a third party's (planned as `kompoz index`, with its Kotlin package taken from the manifest): until it does, a third party's library is called from Rust's syntax, and a Kotlin file names it through a Rust block. [The known limits](../../limits.md) say where this stands.

## Platform parts

A library with code for a platform (a service, a native view) carries it itself, never in the app:

- **Registration.** `kompoz_platform_sys::library!(Library::new("calendar-kompoz").on_start(start))`: the platform runs each library's installers as it starts, once, in a fixed order; an app that depends on the crate links it (the umbrella's features do it for KompozR's own; an app naming crates directly writes `kompoz_platform::link_libraries!(calendar_kompoz)` once).
- **Android.** A Gradle module beside the crate (`android/`), its namespace your Kotlin package, declared in `[package.metadata.kompoz.android]`; its manifest declares the permissions and components it needs, merged into an app's only when the app has your library. Its JNI natives are registered by the library's installer, as KompozR's libraries register theirs.
- **The web.** A JavaScript module of its own (`[package.metadata.kompoz.web] module`), loaded after the platform's part.
- **System libraries** are loaded at run time (dlopen), declared with the versions that work, and their absence is said, not a crash (unless `required = true`).
- **Permissions** only in your module's manifest and only those you use; say in the README why each is needed.
- **GPU drawing.** Content a bitmap holds that your library draws on the GPU goes through the renderer's plug-in path: a `kompoz_gpu::renderer::ContentDrawer` registered for its type (`register_content_drawer`), which makes the bitmap's texture with passes of its own. Its shaders are yours: Slang sources in `shaders/*.slang` beside your `Cargo.toml`, compiled for every backend (SPIR-V, MSL, WGSL, HLSL, GLSL ES) by KompozR's `cargo xtask shaders <your crate's directory>` into `src/shaders/generated/`, which you commit — building your library needs no shader compiler. The generated `kompoz_gpu::shaders::ShaderSource` consts become a device's code through `code()`, which keeps only the target's forms, so an app carries your shaders only when it has your library; your pipelines live on your drawer's state. `kompoz_gpu::shaders`' documentation has the conventions and the checks your tests run (kompoz-video is the example).

## Licences

- `license` is an SPDX expression for your files, and the licence texts ship with the crate (`LICENSE`, or `LICENSE-APACHE` and `LICENSE-MIT`).
- A port keeps the original's licence and copyright lines (in the files and a `NOTICE`), and says what it ported from.
- Code under another licence inside the crate (a decoder, a font) says so in its folder and in the README; a patent licence (AV1's) or a copyleft one (GPL) is said in the description: an app that links your library is bound by it, and `kompoz licenses` lists it in the app's notices.

## Tests

- Headless tests through `kompoz::test` (`kompoz` with the `test` feature as a dev-dependency): compose with `KompozTestRule`, find nodes by what they show or their test tags, act on them, check what changed and what was drawn. KompozR's own tests run on one thread, as a program of their own (`[[test]] harness = false`): the template's do too.
- Every composable has a test; a port compares with the original's behaviour (its tests, ported).
- Build and test it in your CI with the oldest core its `core` takes and the newest, each of its features alone and all of them, on every platform it has code for.

## Publishing

Publish it on crates.io as usual (`cargo publish`); its `kompoz-index/`, Android module and web JavaScript are in the package. An app adds it with `cargo add calendar-kompoz`; KompozR's catalog (stage 22) lists libraries that keep these rules, with the cores they work with.
