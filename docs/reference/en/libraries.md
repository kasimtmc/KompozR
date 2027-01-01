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
core = "0.7"                    # the core releases it is built and tested with

[dependencies]
kompoz = { version = "0.7", default-features = false, features = ["material3"] }

[dev-dependencies]
kompoz = { version = "0.7", features = ["material3", "test"] }
```

- **`core`** is the core releases you built and tested the library with, in Cargo's requirement syntax; your dependency on `kompoz` asks for the tested sets of those cores. Up to 0.6.0 a set's number was its core's; from 0.7.0 `kompoz`'s version is the set's own number, and the catalog's heading and the set (`kompoz-set.txt`) say which core each set has. An app whose core it doesn't take fails at its first macro, saying which version of your library takes its core (the guide's part 1, "Versions and compatibility"). Widen it only for a core you tested.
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

Apps write KompozR in Kotlin's syntax too (`kompoz_file!`, `kompoz! { … }`). What the Kotlin front end knows of a library is its **index fragments**, shipped in the package beside its manifest: `kompoz-index/kotlin.txt` (its items, their Kotlin names, parameters and defaults) and `kompoz-index/macros.txt` (what the macros rewrite). The front end finds them in the app's dependencies as it compiles, from the files cargo reads — `Cargo.lock`, the manifests, cargo's configuration (its `[patch]` paths and `cargo vendor`'s directory sources) and the packages cargo has downloaded —, running nothing (no `cargo metadata` in the compiler's process). A library compiled as a dependency of an app (from cargo's git checkout, the registry or vendored sources) resolves its own dependencies — by their paths, the crates the compiler is given, the build's crates —, never the app's lock file, so it compiles the same in any target directory, from a cold start or not; the macros read the fragments of what the crate being compiled depends on.

- **Declare its Kotlin package in `kotlin.txt`.** One record after the `crate` line (fields separated by a tab, as every record's): `kotlin-package`, the package, and the Rust module it is of, left empty for the crate's own package. A module can be a package of its own: one more record with the module's path (`month`, `month::grid`). A module without a record is imported by its Rust path under the nearest package above it (`com.example.calendar.month.grid`).

  ```text
  kompoz-kotlin-index 1.3
  crate	calendar_kompoz
  kotlin-package	com.example.calendar
  kotlin-package	com.example.calendar.month	month
  ```

  A name in a module that is a package of its own is that package's (`import com.example.calendar.month.MonthHeader`), not the crate's.
- **The package is yours.** Your own reverse domain, lowercase, at least two names (`com.example.calendar`). Never `dev.kompozr.*` (nor `plyg.kompozr.*`, KompozR's old root), `androidx.*`, `kotlin.*`, `kotlinx.*`, `java.*`, `javax.*` or `android.*`: the build refuses a fragment that claims one, with the line. Each package once, each module once. Two libraries of one app that declare the same package, or have the same fully-qualified name, are a build error that names both.
- **Say where each name is.** Every name an app can write alone has a `package` record, and an `outside` record with the public module a path reaches it by (empty for the crate's root): your names aren't in KompozR's prelude, so the generated Rust names them by their paths (`::calendar_kompoz::month::MonthHeader`), and the app depends on your crate by its own name.
- **What an app gets.** Everything KompozR's own packages have:
  - `import com.example.calendar.Calendar` and `import com.example.calendar.*`, checked: a name the package doesn't have is an error that names the import that does.
  - A name only your library has needs no import, as KompozR's own.
  - A name KompozR has too (`Badge`) stays KompozR's when written alone, and is yours in a file that imports it (`import com.example.calendar.Badge`). Where neither is in the prelude, the name alone is an error listing both imports.
  - In a crate of the workspace that doesn't depend on your library, the error says what to add: "`Calendar` needs the `calendar-kompoz` library".
  - kompoz-lsp completes your names with the package beside them and adds the import, offers "Import com.example.calendar.Calendar" as a quick fix, and shows the import in the hover.
- **Public fields.** A public field of a public struct is a `field` record (its Kotlin name, Rust name, module, owner and Rust type): Kotlin reads it as the struct's property (`block.isTight`), a copy of the field's value. It isn't written: the struct is a Rust value Kotlin would share, so an app makes a new one with the value.
- **Exceptions, awaited builders, plugins' types.** A type that is a Kotlin exception (it implements `kompoz_runtime::kt::KtThrowable`) is an `exception` record: its name and the Kotlin classes it is thrown as, space-separated (`exception	HttpException	ClientRequestException ServerResponseException`). A function giving `Result<T, E>` of it is Kotlin's function giving `T` that throws `E`, a lambda whose Rust closure gives such a `Result` Kotlin's giving `T`, and `catch (e: ClientRequestException)` takes the type's value; any other `Result` stays Kotlin's `Result<T>`. A type a call gives that Kotlin awaits (it implements `IntoFuture`; Ktor's request builder) is an `into-future` record with its `Output`: a function giving one suspends in Kotlin, its value the output. A trait's associated type of a type implementing it is an `assoc-type` record (the type, the trait, the associated type's name, what it is): a generic function's `P::Config` is that type where the call gives `P` a value (`install(HttpTimeout) { … }`'s block's receiver).
- **The format has a version.** The first line says it (`kompoz-kotlin-index 1.3`; `1.2` is without `exception`, `into-future` and `assoc-type`, `1.1` is without `field`, `1` is 1.0, KompozR 0.4.0's, without `kotlin-package`). A newer minor adds kinds of record: an older KompozR reads your fragment and leaves those out. A newer major isn't read: the error says to update KompozR.
- **Check it.** kompoz-api-index's `fragment::check` in its strict mode (`fragment::Mode::Strict`) checks the fragment as KompozR's CI checks its own (`cargo xtask kotlin-index` runs it on KompozR's test library): the format, every record, the package rules, and that each name has its `package` and `outside` records. Call it from a test of your library on `kompoz-index/kotlin.txt`; the `kompoz` tool has no command for it. An app's build reads the fragment more leniently (a newer minor's records left out), but refuses a package the rules forbid.
- **Documentation for the editors (optional).** `kompoz-index/docs.txt` (first line `kompoz-docs-index 1.1`, then `crate`; `1.0`, without `sample`, is read too) gives kompoz-lsp what to show of your items in a hover, a completion and signature help, written for a Kotlin reader: `doc` (the item's module, owner, Rust name and its description, one line, Kotlin's names in it), after it `param` (a parameter's Kotlin name and its description) and `default` (the default Kotlin shows for a parameter, where `kotlin.txt`'s Rust one reads badly: `ChartStyle()` for a struct literal) and `sample` (a sample's function name and its Compose code, shown in a `kotlin` block; `\n` and `\t` escaped as in the descriptions), and `type` (a type's module, Rust name and description). KompozR's own samples are `.kr` files of each crate's `samples/` (`@Sample(LazyColumn) @Kompozable fun LazyColumnSample() { … }`), compiled by a test and carried into `docs.txt` by `cargo xtask kotlin-index`. Only the editors read it, never a build; a library without one shows signatures alone. kompoz-api-index's `docs::check` checks it against `kotlin.txt` (each `doc` an item the fragment has, each `param` and `default` one of its parameters), as `cargo xtask kotlin-index` does for KompozR's test library. A newer minor's kinds of record are left out by an older KompozR.
- Ship `kompoz-index/` with the crate (a narrowed `include` in `[package]` lists it).
- KompozR writes its own crates' fragments from their sources (`cargo xtask kotlin-index`); its own crates declare no package, theirs is `dev.kompozr.<crate>` by rule. The `kompoz` tool doesn't write a third party's fragment from its sources: you write the records yourself ([the format](https://github.com/kasimtmc/KompozR/blob/main/crates/core/kompoz-api-index/src/lib.rs); KompozR's own test library is a small example, `crates/core/kompoz/tests/third-party/example-charts`).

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

Publish it on crates.io as usual (`cargo publish`); its `kompoz-index/`, Android module and web JavaScript are in the package. An app adds it with `cargo add calendar-kompoz`. KompozR's [catalog](../../catalog.md) lists KompozR's own libraries only; people find yours on crates.io, by its `kompozr` keyword and its name.
