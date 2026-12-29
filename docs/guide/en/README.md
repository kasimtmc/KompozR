# The KompozR guide

KompozR is a cross-platform application framework for Rust that brings Jetpack Compose's runtime, Material 3, navigation, lifecycle and tooling. You write a UI as Compose does, in Kotlin's syntax (translated at build time) or in Rust, and it runs on Linux (Wayland and X11), Windows, macOS, Android and the web, with KompozR's own platform layers and its own GPU renderer (Vulkan, Metal, WebGPU, Direct3D 11).

Every example in this guide is shown twice: in Kotlin's syntax first, then in Rust. Both are real code: they live in [`docs/guide/examples`](../examples), CI compiles and runs each of them headless, and `cargo xtask docs --check` fails if a page's copy differs from the compiled file.

Türkçesi: [../tr/README.md](../tr/README.md).

## Parts

1. [Getting started](01-getting-started.md): installing, a new app, features (the core and the libraries), bringing names in, the two syntaxes, running.
2. [Composables and state](02-composables-and-state.md): `remember`, state hoisting, saved state, effects, derived state; how Rust's closures capture.
3. [Layout](03-layout.md): rows, columns, boxes, weights, lazy lists, a layout of your own, pixels and dp.
4. [Modifiers](04-modifiers.md): their order, modifiers of your own, drawing behind content.
5. [Text and input](05-text-and-input.md): styled text, text fields, how typed text arrives (key events and text input sessions).
6. [Graphics and animation](06-graphics-and-animation.md): `Canvas`, images (decoding, their colors and Ultra HDR, animated GIFs and WebPs, drawing offscreen, saving), animated values, `AnimatedVisibility`.
7. [Material 3](07-material3.md): `Scaffold`, bars, snackbars, themes.
8. [Navigation, lifecycle and ViewModel](08-navigation-lifecycle-viewmodel.md): typed routes, ViewModels and their state flows.
9. [Resources](09-resources.md): `kompozResources/`, strings in the UI's language, plurals, images.
10. [Platform services](10-platform-services.md): windows, the tray, notifications, the clipboard, drag and drop, file dialogs, the authentication prompt and secure windows, the secret store, haptics, QR codes and the camera, run-time permissions and all files access, storage volumes, running without an activity on Android, the WebView, the app's identity, a video's window on Android (external surfaces, picture-in-picture, brightness, orientation, the system bars), video and HDR, Android's media engines, what a media is, log footage and LUTs, mpv in the window.
11. [Accessibility](11-accessibility.md): semantics, screen readers on each platform.
12. [Testing](12-testing.md): `kompoz::test`, headless UI tests.
13. [Tools](13-tools.md): hot restart, previews, the editors, packaging, profiling and scripts.
14. [The Kotlin syntax](14-kotlin-syntax.md): what is supported, how it maps to Rust, its limits.
15. [Charts](15-charts.md): lines and columns, their data, axes and colors.
16. [HTTP](16-http.md): Ktor's client, its plugins, cookies and authentication, WebSockets, server-sent events, tests with `MockEngine`.
17. [App updates](17-updates.md): the manifest's updates, the manager and its card, each kind of install, restarts, signed releases.

See also: [the catalog of the core and the libraries](../../catalog.md), [the components list](../../components.md), [the known limits](../../limits.md), [CONTRIBUTING](../../../CONTRIBUTING.md).
