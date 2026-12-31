# KompozR's core and libraries

<!-- Written by `cargo xtask catalog` from the crates' manifests and sources: don't edit by hand. -->

`kompoz`, the umbrella crate, is KompozR's core alone; each KompozR library is one of its features, which an app turns on in its manifest (`kompoz = { …, features = ["material3", "navigation"] }`) or with `kompoz add material3 navigation`. Nothing an app hasn't turned on is built, linked or packaged. Each library below says its feature, its crates, where its names are in Rust (through the umbrella: `kompoz::material3`) and in Kotlin (its package: `dev.kompozr.material3`), what it follows in Compose or AndroidX, what else it turns on, whether `use kompoz::prelude::*` brings its names, its public submodules, its Android module and permissions, the system libraries it loads, and the guide's chapter on it. How to bring a library's names, a submodule's or one item into a file: the guide's [Bringing names in](guide/en/01-getting-started.md#bringing-names-in). Each composable, modifier and state function of every crate: [the components list](components.md).

This file is written by `cargo xtask catalog` from the crates' manifests, the umbrella's table of libraries and its prelude, the crates' sources and the API index (CI checks it), so it is what the crates have; what a crate doesn't record isn't here. Türkçesi: [catalog.tr.md](catalog.tr.md).

## The libraries at a glance

| Feature | Version | Crates | Rust | Kotlin | Turns on |
|---|---|---|---|---|---|
| [`test`](#test) | 0.6.0 | `kompoz-test` | `kompoz::test` | `dev.kompozr.test` |  |
| [`material3`](#material3) | 0.6.0 | `kompoz-material3`, `kompoz-material3-ripple` | `kompoz::material3`, `kompoz::material3_ripple` | `dev.kompozr.material3`, `dev.kompozr.material3.ripple` | `material-ripple` |
| [`material-ripple`](#material-ripple) | 0.6.0 | `kompoz-material-ripple` | `kompoz::material_ripple` | `dev.kompozr.material.ripple` |  |
| [`icons`](#icons) | 0.6.0 | `kompoz-material-icons-core`, `kompoz-material-icons-extended` | `kompoz::material_icons_core`, `kompoz::material_icons_extended` | `dev.kompozr.material.icons.core`, `dev.kompozr.material.icons.extended` |  |
| [`material3-adaptive`](#material3-adaptive) | 0.6.0 | `kompoz-material3-adaptive`, `kompoz-material3-adaptive-navigation-suite` | `kompoz::material3_adaptive`, `kompoz::material3_adaptive_navigation_suite` | `dev.kompozr.material3.adaptive`, `dev.kompozr.material3.adaptive.navigation.suite` | `material3` |
| [`navigation`](#navigation) | 0.6.0 | `kompoz-navigation` | `kompoz::navigation` | `dev.kompozr.navigation` |  |
| [`navigation3`](#navigation3) | 0.6.0 | `kompoz-navigation3` | `kompoz::navigation3` | `dev.kompozr.navigation3` |  |
| [`resources`](#resources) | 0.6.0 | `kompoz-resources`, `kompoz-animation-graphics` | `kompoz::resources`, `kompoz::animation_graphics` | `dev.kompozr.resources`, `dev.kompozr.animation.graphics` |  |
| [`coil`](#coil) | 0.6.0 | `kompoz-coil` | `kompoz::coil` | `dev.kompozr.coil` |  |
| [`vico`](#vico) | 0.6.0 | `kompoz-vico` | `kompoz::vico` | `dev.kompozr.vico` | `material3` |
| [`markdown`](#markdown) | 0.6.0 | `kompoz-markdown` | `kompoz::markdown` | `dev.kompozr.markdown` | `coil`, `material3` |
| [`richtext`](#richtext) | 0.6.0 | `kompoz-richtext` | `kompoz::richtext` | `dev.kompozr.richtext` | `markdown`, `material3` |
| [`chiptextfield`](#chiptextfield) | 0.6.0 | `kompoz-chiptextfield` | `kompoz::chiptextfield` | `dev.kompozr.chiptextfield` | `material3`, `icons` |
| [`placeholder`](#placeholder) | 0.6.0 | `kompoz-placeholder` | `kompoz::placeholder` | `dev.kompozr.placeholder` | `material3` |
| [`shimmer`](#shimmer) | 0.6.0 | `kompoz-shimmer` | `kompoz::shimmer` | `dev.kompozr.shimmer` |  |
| [`sonner`](#sonner) | 0.6.0 | `kompoz-sonner` | `kompoz::sonner` | `dev.kompozr.sonner` | `material3`, `icons` |
| [`unstyled`](#unstyled) | 0.6.0 | `kompoz-unstyled` | `kompoz::unstyled` | `dev.kompozr.unstyled` |  |
| [`reorderable`](#reorderable) | 0.6.0 | `kompoz-reorderable` | `kompoz::reorderable` | `dev.kompozr.reorderable` |  |
| [`splitpane`](#splitpane) | 0.6.0 | `kompoz-splitpane` | `kompoz::splitpane` | `dev.kompozr.splitpane` | `material3` |
| [`jewel`](#jewel) | 0.6.0 | `kompoz-jewel` | `kompoz::jewel` | `dev.kompozr.jewel` | `material3`, `icons` |
| [`datatable`](#datatable) | 0.6.0 | `kompoz-datatable` | `kompoz::datatable` | `dev.kompozr.datatable` | `material3`, `icons` |
| [`zoomable`](#zoomable) | 0.6.0 | `kompoz-zoomable` | `kompoz::zoomable` | `dev.kompozr.zoomable` |  |
| [`ratingbar`](#ratingbar) | 0.6.0 | `kompoz-ratingbar` | `kompoz::ratingbar` | `dev.kompozr.ratingbar` |  |
| [`kotstep`](#kotstep) | 0.6.0 | `kompoz-kotstep` | `kompoz::kotstep` | `dev.kompozr.kotstep` | `material3`, `icons` |
| [`fluent`](#fluent) | 0.6.0 | `kompoz-fluent` | `kompoz::fluent` | `dev.kompozr.fluent` | `material3`, `icons` |
| [`colorpicker`](#colorpicker) | 0.6.0 | `kompoz-colorpicker` | `kompoz::colorpicker` | `dev.kompozr.colorpicker` |  |
| [`qr`](#qr) | 0.6.0 | `kompoz-qr` | `kompoz::qr` | `dev.kompozr.qr` | `camera`, `material3`, `icons` |
| [`scaling`](#scaling) | 0.6.0 | `kompoz-scaling` | `kompoz::scaling` | `dev.kompozr.scaling` | `material3`, `material3-adaptive`, `icons` |
| [`motion`](#motion) | 0.6.0 | `kompoz-motion` | `kompoz::motion` | `dev.kompozr.motion` | `material3` |
| [`webview`](#webview) | 0.6.0 | `kompoz-webview` | `kompoz::webview` | `dev.kompozr.webview` | `json` |
| [`filekit`](#filekit) | 0.6.0 | `kompoz-filekit` | `kompoz::filekit` | `dev.kompozr.filekit` | `mime` |
| [`mime`](#mime) | 0.6.0 | `kompoz-mime` | `kompoz::mime` | `dev.kompozr.mime` |  |
| [`file-icons`](#file-icons) | 0.6.0 | `kompoz-file-icons` | `kompoz::file_icons` | `dev.kompozr.file.icons` | `mime`, `icons` |
| [`textviewer`](#textviewer) | 0.6.0 | `kompoz-textviewer` | `kompoz::textviewer` | `dev.kompozr.textviewer` | `material3` |
| [`pdf`](#pdf) | 0.6.0 | `kompoz-pdf` | `kompoz::pdf` | `dev.kompozr.pdf` |  |
| [`audio-tags`](#audio-tags) | 0.6.0 | `kompoz-audio-tags` | `kompoz::audio_tags` | `dev.kompozr.audio.tags` |  |
| [`audio-spectrum`](#audio-spectrum) | 0.6.0 | `kompoz-audio-spectrum` | `kompoz::audio_spectrum` | `dev.kompozr.audio.spectrum` | `media` |
| [`hyphenation-patterns`](#hyphenation-patterns) | 0.6.0 | `kompoz-hyphenation-patterns` | `kompoz::hyphenation_patterns` |  |  |
| [`preview`](#preview) | 0.6.0 | `kompoz-preview` | `kompoz::preview` | `dev.kompozr.preview` |  |
| [`mpv`](#mpv) | 0.6.0 | `kompoz-mpv` | `kompoz::mpv` | `dev.kompozr.mpv` | `video` |
| [`video`](#video) | 0.6.0 | `kompoz-video` | `kompoz::video` | `dev.kompozr.video` |  |
| [`media`](#media) | 0.6.0 | `kompoz-media`, `kompoz-media-engine`, `kompoz-media-codec`, `kompoz-media-player`, `kompoz-audio-player`, `kompoz-media-effect`, `kompoz-media-transformer` | `kompoz::media`, `kompoz::media_engine`, `kompoz::media_codec`, `kompoz::media_player`, `kompoz::audio_player`, `kompoz::media_effect`, `kompoz::media_transformer` | `dev.kompozr.media.engine`, `dev.kompozr.media.codec`, `dev.kompozr.media.player`, `dev.kompozr.audio.player`, `dev.kompozr.media.effect`, `dev.kompozr.media.transformer` | `video`, `audio` |
| [`media-codecs-av1`](#media-codecs-av1) | 0.6.0 | `kompoz-media-codec-av1` | `kompoz::media_codec_av1` |  | `media` |
| [`media-codecs-vpx`](#media-codecs-vpx) | 0.6.0 | `kompoz-media-codec-vpx` | `kompoz::media_codec_vpx` |  | `media` |
| [`media-codecs-theora`](#media-codecs-theora) | 0.6.0 | `kompoz-media-codec-theora` | `kompoz::media_codec_theora` |  | `media` |
| [`media-codecs-opus`](#media-codecs-opus) | 0.6.0 | `kompoz-media-codec-opus` | `kompoz::media_codec_opus` |  | `media` |
| [`media-codecs-vorbis`](#media-codecs-vorbis) | 0.6.0 | `kompoz-media-codec-vorbis` | `kompoz::media_codec_vorbis` |  | `media` |
| [`media-codecs-flac`](#media-codecs-flac) | 0.6.0 | `kompoz-media-codec-flac` | `kompoz::media_codec_flac` |  | `media` |
| [`media-codecs-mp3`](#media-codecs-mp3) | 0.6.0 | `kompoz-media-codec-mp3` | `kompoz::media_codec_mp3` |  | `media` |
| [`media-codecs-alac`](#media-codecs-alac) | 0.6.0 | `kompoz-media-codec-alac` | `kompoz::media_codec_alac` |  | `media` |
| [`media-codecs-wavpack`](#media-codecs-wavpack) | 0.6.0 | `kompoz-media-codec-wavpack` | `kompoz::media_codec_wavpack` |  | `media` |
| [`media-codecs-ape`](#media-codecs-ape) | 0.6.0 | `kompoz-media-codec-ape` | `kompoz::media_codec_ape` |  | `media` |
| [`media-codecs-dsd`](#media-codecs-dsd) | 0.6.0 | `kompoz-media-codec-dsd` | `kompoz::media_codec_dsd` |  | `media` |
| [`media-exoplayer`](#media-exoplayer) | 0.6.0 | `kompoz-media-exoplayer` | `kompoz::media_exoplayer` |  | `media` |
| [`media-streaming`](#media-streaming) | 0.6.0 | `kompoz-media-hls`, `kompoz-media-dash`, `kompoz-media-smoothstreaming` | `kompoz::media_hls`, `kompoz::media_dash`, `kompoz::media_smoothstreaming` | `dev.kompozr.media.hls`, `dev.kompozr.media.dash`, `dev.kompozr.media.smoothstreaming` | `media`, `media-exoplayer` |
| [`media-control`](#media-control) | 0.6.0 | `kompoz-media-control`, `kompoz-media-session` | `kompoz::media_control`, `kompoz::media_session` | `dev.kompozr.media.control`, `dev.kompozr.media.session` | `media` |
| [`media-session-media3`](#media-session-media3) | 0.6.0 | `kompoz-media-session-media3` |  |  | `media-control` |
| [`secrets`](#secrets) | 0.6.0 | `kompoz-secrets` | `kompoz::secrets` | `dev.kompozr.secrets` |  |
| [`datastore`](#datastore) | 0.6.0 | `kompoz-datastore` | `kompoz::datastore` | `dev.kompozr.datastore` |  |
| [`json`](#json) | 0.6.0 | `kompoz-json` | `kompoz::json` | `dev.kompozr.json` |  |
| [`http`](#http) | 0.6.0 | `kompoz-http` | `kompoz::http` | `dev.kompozr.http` | `json` |
| [`updater`](#updater) | 0.6.0 | `kompoz-updater` | `kompoz::updater` | `dev.kompozr.updater` | `installer`, `http`, `json`, `datastore`, `archive` |
| [`folder-watch`](#folder-watch) | 0.6.0 | `kompoz-folder-watch` | `kompoz::folder_watch` | `dev.kompozr.folder.watch` |  |
| [`archive`](#archive) | 0.6.0 | `kompoz-archive` | `kompoz::archive` | `dev.kompozr.archive` |  |
| [`storage-volumes`](#storage-volumes) | 0.6.0 | `kompoz-storage-volumes` | `kompoz::storage_volumes` | `dev.kompozr.storage.volumes` |  |
| [`open-with`](#open-with) | 0.6.0 | `kompoz-open-with` | `kompoz::open_with` | `dev.kompozr.open.with` | `mime` |
| [`share`](#share) | 0.6.0 | `kompoz-share` | `kompoz::share` | `dev.kompozr.share` | `mime` |
| [`trash`](#trash) | 0.6.0 | `kompoz-trash` | `kompoz::trash` | `dev.kompozr.trash` |  |
| [`icon-theme`](#icon-theme) | 0.6.0 | `kompoz-icon-theme` | `kompoz::icon_theme` | `dev.kompozr.icon.theme` | `mime` |
| [`thumbnails`](#thumbnails) | 0.6.0 | `kompoz-thumbnails` | `kompoz::thumbnails` | `dev.kompozr.thumbnails` |  |
| [`privileged`](#privileged) | 0.6.0 | `kompoz-privileged` | `kompoz::privileged` | `dev.kompozr.privileged` |  |
| [`installer`](#installer) | 0.6.0 | `kompoz-installer` | `kompoz::installer` | `dev.kompozr.installer` |  |
| [`apk`](#apk) | 0.6.0 | `kompoz-apk` | `kompoz::apk` | `dev.kompozr.apk` |  |
| [`content-picker`](#content-picker) | 0.6.0 | `kompoz-content-picker` | `kompoz::content_picker` | `dev.kompozr.content.picker` |  |
| [`shortcuts`](#shortcuts) | 0.6.0 | `kompoz-shortcuts` | `kompoz::shortcuts` | `dev.kompozr.shortcuts` | `file-links` |
| [`file-manager-service`](#file-manager-service) | 0.6.0 | `kompoz-file-manager-service` | `kompoz::file_manager_service` | `dev.kompozr.file.manager.service` |  |
| [`terminal`](#terminal) | 0.6.0 | `kompoz-terminal` | `kompoz::terminal` | `dev.kompozr.terminal` |  |
| [`wallpaper`](#wallpaper) | 0.6.0 | `kompoz-wallpaper` | `kompoz::wallpaper` | `dev.kompozr.wallpaper` |  |
| [`wake-lock`](#wake-lock) | 0.6.0 | `kompoz-wake-lock` | `kompoz::wake_lock` | `dev.kompozr.wake.lock` |  |
| [`recent-files`](#recent-files) | 0.6.0 | `kompoz-recent-files` | `kompoz::recent_files` | `dev.kompozr.recent.files` | `mime` |
| [`file-permissions`](#file-permissions) | 0.6.0 | `kompoz-file-permissions` | `kompoz::file_permissions` | `dev.kompozr.file.permissions` |  |
| [`file-links`](#file-links) | 0.6.0 | `kompoz-file-links` | `kompoz::file_links` | `dev.kompozr.file.links` |  |
| [`broadcast`](#broadcast) | 0.6.0 | `kompoz-broadcast` | `kompoz::broadcast` | `dev.kompozr.broadcast` | `intent` |
| [`intent`](#intent) | 0.6.0 | `kompoz-intent` | `kompoz::intent` | `dev.kompozr.intent` |  |
| [`authentication`](#authentication) | 0.6.0 | `kompoz-authentication` | `kompoz::authentication` | `dev.kompozr.authentication` |  |
| [`haptics`](#haptics) | 0.6.0 | `kompoz-haptics` | `kompoz::haptics` | `dev.kompozr.haptics` |  |
| [`audio`](#audio) | 0.6.0 | `kompoz-audio` | `kompoz::audio` | `dev.kompozr.audio` |  |
| [`camera`](#camera) | 0.6.0 | `kompoz-camera` | `kompoz::camera` | `dev.kompozr.camera` |  |
| [`single-instance`](#single-instance) | 0.6.0 | `kompoz-single-instance` | `kompoz::single_instance` | `dev.kompozr.single.instance` |  |
| [`notifications`](#notifications) | 0.6.0 | `kompoz-notifications` | `kompoz::notifications` | `dev.kompozr.notifications` |  |
| [`tray`](#tray) | 0.6.0 | `kompoz-tray` | `kompoz::tray` | `dev.kompozr.tray` | `notifications` |
| [`wallpaper-color-scheme`](#wallpaper-color-scheme) | 0.6.0 | `kompoz-wallpaper-color-scheme` | `kompoz::wallpaper_color_scheme` | `dev.kompozr.wallpaper.color.scheme` |  |
| [`pip`](#pip) | 0.6.0 | `kompoz-pip` | `kompoz::pip` | `dev.kompozr.pip` |  |
| [`gles`](#gles) | 0.6.0 | `kompoz-gpu-gles` | `kompoz::gles` |  |  |
| [`window-frame`](#window-frame) | 0.6.0 | `kompoz-window-frame` | `kompoz::window_frame` | `dev.kompozr.window.frame` |  |

## The core

`kompoz` with no feature: these crates, always there (in KompozR's repository under `crates/core/`). The macros' crates have no module of the umbrella: an app uses their attributes and macros (`#[kompozable]`, `kompoz!`, `kompoz_file!`, `app_id!`) from `kompoz` and its prelude.

The core's version, every crate's of it: `0.6.0`. The set's, `kompoz`'s: `0.6.0` — the release's, its tag `v<version>`; like Compose's BOM it moves with every release, by the largest step of what the release changed. A library has a version of its own (the table above, its crates' one), and the core its own, each given anew only by a release that changed it; the tested set, `crates/core/kompoz/kompoz-set.txt` (published with `kompoz`), has every package's version of the release.

### kompoz-runtime

*KompozR's composition runtime: snapshots, the group tree, scopes and smart recomposition, remember, effects, composition locals; Kotlin's standard library for the Kotlin syntax, the environment, clocks and thread-locals every crate shares*

- Rust `kompoz::runtime` · Kotlin `dev.kompozr.runtime`
- **Counterpart:** androidx.compose.runtime (+ runtime-saveable, runtime-retain)
- **In `kompoz::prelude`:** every name of its root
- **Public submodules:** `clock` (`kompoz::runtime::clock`, `dev.kompozr.runtime.clock`); `environment` (`kompoz::runtime::environment`, `dev.kompozr.runtime.environment`); `kt` (`kompoz::runtime::kt`, `dev.kompozr.runtime.kt`); `linked` (`kompoz::runtime::linked`, `dev.kompozr.runtime.linked`); `timing` (`kompoz::runtime::timing`, `dev.kompozr.runtime.timing`); `tls` (`kompoz::runtime::tls`, `dev.kompozr.runtime.tls`)

### kompoz-coroutines

*KompozR's coroutines on the UI thread: a frame-clock dispatcher, jobs and structured concurrency, LaunchedEffect, flows, channels*

- Rust `kompoz::coroutines` · Kotlin `dev.kompozr.coroutines`
- **Counterpart:** kotlinx.coroutines (Flow, Job, delay)
- **In `kompoz::prelude`:** every name of its root
- **Public submodules:** `sync` (`kompoz::coroutines::sync`, `dev.kompozr.coroutines.sync`)

### kompoz-graphics

*KompozR's graphics foundations: units and geometry, colors and color spaces, HCT and dynamic color, paths and their effects, brushes, shapes, vector images, bitmaps, image files decoded and written (ICC profiles, Ultra HDR gain maps, animated GIF and WebP), the colorimetry shared with video, other APIs' buffers a GPU device imports*

- Rust `kompoz::graphics` · Kotlin `dev.kompozr.graphics`
- **Counterpart:** androidx.compose.ui.graphics, ui.geometry, ui.unit
- **In `kompoz::prelude`:** every name of its root
- **Public submodules:** `brush` (`kompoz::graphics::brush`, `dev.kompozr.graphics.brush`); `color` (`kompoz::graphics::color`, `dev.kompozr.graphics.color`); `colorimetry` (`kompoz::graphics::colorimetry`, `dev.kompozr.graphics.colorimetry`); `colorspace` (`kompoz::graphics::colorspace`, `dev.kompozr.graphics.colorspace`); `constraints` (`kompoz::graphics::constraints`, `dev.kompozr.graphics.constraints`); `draw_style` (`kompoz::graphics::draw_style`, `dev.kompozr.graphics.draw_style`); `external` (`kompoz::graphics::external`, `dev.kompozr.graphics.external`); `geometry` (`kompoz::graphics::geometry`, `dev.kompozr.graphics.geometry`); `image` (`kompoz::graphics::image`, `dev.kompozr.graphics.image`); `material_color` (`kompoz::graphics::material_color`, in Kotlin its names are the package's); `material_shapes` (`kompoz::graphics::material_shapes`, `dev.kompozr.graphics.material_shapes`); `matrix` (`kompoz::graphics::matrix`, `dev.kompozr.graphics.matrix`); `path` (`kompoz::graphics::path`, `dev.kompozr.graphics.path`); `projective` (`kompoz::graphics::projective`, `dev.kompozr.graphics.projective`); `shadow` (`kompoz::graphics::shadow`, `dev.kompozr.graphics.shadow`); `shape` (`kompoz::graphics::shape`, `dev.kompozr.graphics.shape`); `stretch` (`kompoz::graphics::stretch`, `dev.kompozr.graphics.stretch`); `unit` (`kompoz::graphics::unit`, `dev.kompozr.graphics.unit`); `vector` (`kompoz::graphics::vector`, `dev.kompozr.graphics.vector`)

### kompoz-text

*KompozR's text (androidx.compose.ui.text): fonts, shaping, bidirectional text, line breaking, paragraphs, AnnotatedString, TextMeasurer*

- Rust `kompoz::text` · Kotlin `dev.kompozr.text`
- **Counterpart:** androidx.compose.ui.text
- **In `kompoz::prelude`:** every name of its root
- **Public submodules:** `annotated_string` (`kompoz::text::annotated_string`, `dev.kompozr.text.annotated_string`); `bidi` (`kompoz::text::bidi`, `dev.kompozr.text.bidi`); `bullet` (`kompoz::text::bullet`, `dev.kompozr.text.bullet`); `draw` (`kompoz::text::draw`, `dev.kompozr.text.draw`); `font` (`kompoz::text::font`, `dev.kompozr.text.font`); `input` (`kompoz::text::input`, `dev.kompozr.text.input`); `intl` (`kompoz::text::intl`, `dev.kompozr.text.intl`); `line_break` (`kompoz::text::line_break`, `dev.kompozr.text.line_break`); `link` (`kompoz::text::link`, `dev.kompozr.text.link`); `multi_paragraph` (`kompoz::text::multi_paragraph`, `dev.kompozr.text.multi_paragraph`); `normalize` (`kompoz::text::normalize`, `dev.kompozr.text.normalize`); `paragraph` (`kompoz::text::paragraph`, `dev.kompozr.text.paragraph`); `paragraph_style` (`kompoz::text::paragraph_style`, `dev.kompozr.text.paragraph_style`); `placeholder` (`kompoz::text::placeholder`, `dev.kompozr.text.placeholder`); `platform_style` (`kompoz::text::platform_style`, `dev.kompozr.text.platform_style`); `range` (`kompoz::text::range`, `dev.kompozr.text.range`); `segment` (`kompoz::text::segment`, `dev.kompozr.text.segment`); `shape` (`kompoz::text::shape`, `dev.kompozr.text.shape`); `span_style` (`kompoz::text::span_style`, `dev.kompozr.text.span_style`); `style` (`kompoz::text::style`, `dev.kompozr.text.style`); `text_granularity` (`kompoz::text::text_granularity`, `dev.kompozr.text.text_granularity`); `text_layout_result` (`kompoz::text::text_layout_result`, `dev.kompozr.text.text_layout_result`); `text_measurer` (`kompoz::text::text_measurer`, `dev.kompozr.text.text_measurer`); `text_style` (`kompoz::text::text_style`, `dev.kompozr.text.text_style`); `word_boundary` (`kompoz::text::word_boundary`, `dev.kompozr.text.word_boundary`)

### kompoz-ui

*KompozR's UI core (androidx.compose.ui): layout nodes, modifier node chains, measure and layout, intrinsics, alignment lines, drawing, semantics, the host, and what an app asks of its platform (focus and input, clipboard, drag and drop, autofill, back, windows, haptics, the authentication prompt)*

- Rust `kompoz::ui` · Kotlin `dev.kompozr.ui`
- **Counterpart:** androidx.compose.ui
- **In `kompoz::prelude`:** every name of its root
- **Public submodules:** `activity_window` (`kompoz::ui::activity_window`, `dev.kompozr.ui.activity_window`); `alignment` (`kompoz::ui::alignment`, `dev.kompozr.ui.alignment`); `autofill` (`kompoz::ui::autofill`, `dev.kompozr.ui.autofill`); `back` (`kompoz::ui::back`, `dev.kompozr.ui.back`); `clipboard` (`kompoz::ui::clipboard`, `dev.kompozr.ui.clipboard`); `clipboard_watch` (`kompoz::ui::clipboard_watch`, `dev.kompozr.ui.clipboard_watch`); `configuration` (`kompoz::ui::configuration`, `dev.kompozr.ui.configuration`); `content_resolver` (`kompoz::ui::content_resolver`, `dev.kompozr.ui.content_resolver`); `context_menu` (`kompoz::ui::context_menu`, `dev.kompozr.ui.context_menu`); `display_list` (`kompoz::ui::display_list`, `dev.kompozr.ui.display_list`); `draganddrop` (`kompoz::ui::draganddrop`, `dev.kompozr.ui.draganddrop`); `draw` (`kompoz::ui::draw`, `dev.kompozr.ui.draw`); `edge_to_edge` (`kompoz::ui::edge_to_edge`, `dev.kompozr.ui.edge_to_edge`); `focus` (`kompoz::ui::focus`, `dev.kompozr.ui.focus`); `graphics_context` (`kompoz::ui::graphics_context`, `dev.kompozr.ui.graphics_context`); `host` (`kompoz::ui::host`, `dev.kompozr.ui.host`); `idle` (`kompoz::ui::idle`, `dev.kompozr.ui.idle`); `infinite_animation_policy` (`kompoz::ui::infinite_animation_policy`, `dev.kompozr.ui.infinite_animation_policy`); `input` (`kompoz::ui::input`, `dev.kompozr.ui.input`); `layout` (`kompoz::ui::layout`, `dev.kompozr.ui.layout`); `media_query` (`kompoz::ui::media_query`, `dev.kompozr.ui.media_query`); `modifier` (`kompoz::ui::modifier`, `dev.kompozr.ui.modifier`); `motion_duration_scale` (`kompoz::ui::motion_duration_scale`, `dev.kompozr.ui.motion_duration_scale`); `night_mode` (`kompoz::ui::night_mode`, `dev.kompozr.ui.night_mode`); `node` (`kompoz::ui::node`, `dev.kompozr.ui.node`); `permissions` (`kompoz::ui::permissions`, `dev.kompozr.ui.permissions`); `platform` (`kompoz::ui::platform`, `dev.kompozr.ui.platform`); `platform_text_input` (`kompoz::ui::platform_text_input`, `dev.kompozr.ui.platform_text_input`); `platform_text_layout` (`kompoz::ui::platform_text_layout`, `dev.kompozr.ui.platform_text_layout`); `semantics` (`kompoz::ui::semantics`, `dev.kompozr.ui.semantics`); `shell` (`kompoz::ui::shell`, `dev.kompozr.ui.shell`); `single_instance` (`kompoz::ui::single_instance`, `dev.kompozr.ui.single_instance`); `spatial` (`kompoz::ui::spatial`, `dev.kompozr.ui.spatial`); `state` (`kompoz::ui::state`, `dev.kompozr.ui.state`); `strings` (`kompoz::ui::strings`, `dev.kompozr.ui.strings`); `text` (`kompoz::ui::text`, `dev.kompozr.ui.text`); `text_format` (`kompoz::ui::text_format`, `dev.kompozr.ui.text_format`); `text_input` (`kompoz::ui::text_input`, `dev.kompozr.ui.text_input`); `tooling` (`kompoz::ui::tooling`, in Kotlin its names are the package's); `unit` (`kompoz::ui::unit`, `dev.kompozr.ui.unit`); `uri` (`kompoz::ui::uri`, `dev.kompozr.ui.uri`); `user_dirs` (`kompoz::ui::user_dirs`, `dev.kompozr.ui.user_dirs`); `util` (`kompoz::ui::util`, `dev.kompozr.ui.util`); `window` (`kompoz::ui::window`, `dev.kompozr.ui.window`); `window_layout` (`kompoz::ui::window_layout`, `dev.kompozr.ui.window_layout`)

### kompoz-foundation

*KompozR's foundation (androidx.compose.foundation and foundation.layout): Box, Row, Column, Spacer, arrangements, padding and size modifiers, clickables, focusables, interactions and indications, BasicText with its links, inline content and auto size*

- Rust `kompoz::foundation` · Kotlin `dev.kompozr.foundation`
- **Counterpart:** androidx.compose.foundation
- **In `kompoz::prelude`:** its prelude, `kompoz_foundation::prelude`
- **Public submodules:** `basic_marquee` (`kompoz::foundation::basic_marquee`, `dev.kompozr.foundation.basic_marquee`); `basic_tooltip` (`kompoz::foundation::basic_tooltip`, `dev.kompozr.foundation.basic_tooltip`); `clickable` (`kompoz::foundation::clickable`, `dev.kompozr.foundation.clickable`); `clip_scrollable_container` (`kompoz::foundation::clip_scrollable_container`, `dev.kompozr.foundation.clip_scrollable_container`); `content` (`kompoz::foundation::content`, `dev.kompozr.foundation.content`); `context_menu` (`kompoz::foundation::context_menu`, `dev.kompozr.foundation.context_menu`); `draganddrop` (`kompoz::foundation::draganddrop`, `dev.kompozr.foundation.draganddrop`); `external_surface` (`kompoz::foundation::external_surface`, `dev.kompozr.foundation.external_surface`); `focusable` (`kompoz::foundation::focusable`, `dev.kompozr.foundation.focusable`); `focused_bounds` (`kompoz::foundation::focused_bounds`, `dev.kompozr.foundation.focused_bounds`); `gesture_node` (`kompoz::foundation::gesture_node`, `dev.kompozr.foundation.gesture_node`); `gestures` (`kompoz::foundation::gestures`, `dev.kompozr.foundation.gestures`); `hoverable` (`kompoz::foundation::hoverable`, `dev.kompozr.foundation.hoverable`); `indication` (`kompoz::foundation::indication`, `dev.kompozr.foundation.indication`); `interaction` (`kompoz::foundation::interaction`, `dev.kompozr.foundation.interaction`); `layout` (`kompoz::foundation::layout`, `dev.kompozr.foundation.layout`); `lazy` (`kompoz::foundation::lazy`, `dev.kompozr.foundation.lazy`); `magnifier` (`kompoz::foundation::magnifier`, `dev.kompozr.foundation.magnifier`); `on_click` (`kompoz::foundation::on_click`, `dev.kompozr.foundation.on_click`); `overscroll` (`kompoz::foundation::overscroll`, `dev.kompozr.foundation.overscroll`); `overscroll_android` (`kompoz::foundation::overscroll_android`, `dev.kompozr.foundation.overscroll_android`); `pager` (`kompoz::foundation::pager`, `dev.kompozr.foundation.pager`); `platform_context_menu` (`kompoz::foundation::platform_context_menu`, `dev.kompozr.foundation.platform_context_menu`); `pointer_matcher` (`kompoz::foundation::pointer_matcher`, `dev.kompozr.foundation.pointer_matcher`); `progress_semantics` (`kompoz::foundation::progress_semantics`, in Kotlin its names are the package's); `relocation` (`kompoz::foundation::relocation`, `dev.kompozr.foundation.relocation`); `scroll` (`kompoz::foundation::scroll`, `dev.kompozr.foundation.scroll`); `scrollable_area` (`kompoz::foundation::scrollable_area`, `dev.kompozr.foundation.scrollable_area`); `scrollbar` (`kompoz::foundation::scrollbar`, `dev.kompozr.foundation.scrollbar`); `selection` (`kompoz::foundation::selection`, in Kotlin its names are the package's); `style` (`kompoz::foundation::style`, `dev.kompozr.foundation.style`); `text` (`kompoz::foundation::text`, `dev.kompozr.foundation.text`); `tooltip_area` (`kompoz::foundation::tooltip_area`, `dev.kompozr.foundation.tooltip_area`); `v2` (`kompoz::foundation::v2`, `dev.kompozr.foundation.v2`); `window` (`kompoz::foundation::window`, `dev.kompozr.foundation.window`)

### kompoz-animation

*KompozR's animation value layer (androidx.compose.animation.core and animation's decay): Animatable, AnimationState, animate, specs (spring, tween, snap, keyframes, repeatable), easings, vector converters, decays and Android's fling spline*

- Rust `kompoz::animation` · Kotlin `dev.kompozr.animation`
- **Counterpart:** androidx.compose.animation, animation-core
- **In `kompoz::prelude`:** every name of its root

### kompoz-lifecycle

*KompozR's lifecycles, saved state and ViewModels (androidx.lifecycle 2.11: lifecycle-common, lifecycle-runtime, lifecycle-runtime-compose, lifecycle-viewmodel, lifecycle-viewmodel-savedstate, lifecycle-viewmodel-compose; androidx.savedstate 1.4): Lifecycle and its states and events, observers, LifecycleRegistry, repeatOnLifecycle, LocalLifecycleOwner and the lifecycle effects; SavedState, SavedStateRegistry and its owner; ViewModel, ViewModelStore, ViewModelProvider, SavedStateHandle, viewModel()*

- Rust `kompoz::lifecycle` · Kotlin `dev.kompozr.lifecycle`
- **Counterpart:** androidx.lifecycle (+ viewmodel, savedstate)
- **In `kompoz::prelude`:** every name of its root

### kompoz-navigationevent

*KompozR's navigation events (androidx.navigationevent 1.1: navigationevent and navigationevent-compose): NavigationEvent, NavigationEventDispatcher and its owner, NavigationEventHandler, NavigationEventInput, the transition state and history, the NavigationEventHandler / NavigationBackHandler composables*

- Rust `kompoz::navigationevent` · Kotlin `dev.kompozr.navigationevent`
- **Counterpart:** androidx.navigationevent, activity-compose's BackHandler
- **In `kompoz::prelude`:** every name of its root

### kompoz-platform

*KompozR's platforms: the app core (frames, events, the kept frame drawn by the GPU renderer, scripts, its own title bar), the app entry, the headless platform, on Linux the event loop, keyboards, desktop services and the Wayland (with its own decorations) and X11 platforms, the Windows, macOS and Android platforms, and the web platform (the page's canvas through our own JavaScript glue)*

- Rust `kompoz::platform` · Kotlin `dev.kompozr.platform`
- **Counterpart:** Compose for Desktop's application, Window
- **In `kompoz::prelude`:** these names: `App`, `GpuApi`, `GpuBackend`, `GpuFallback`, `active_gpu`, `active_gpu_name`, `application`, `single_window_application`
- **Public submodules:** `accessibility` (`kompoz::platform::accessibility`, in Kotlin its names are the package's; only where `feature = "platform"`); `android` (`kompoz::platform::android`, in Kotlin its names are the package's; only where `feature = "platform"`); `app` (`kompoz::platform::app`, in Kotlin its names are the package's; only where `feature = "platform"`); `backend` (`kompoz::platform::backend`, in Kotlin its names are the package's); `build` (`kompoz::platform::build`, in Kotlin its names are the package's); `headless` (`kompoz::platform::headless`, in Kotlin its names are the package's; only where `feature = "platform"`, `feature = "platform"`); `image_loader` (`kompoz::platform::image_loader`, in Kotlin its names are the package's; only where `feature = "platform"`); `linux` (`kompoz::platform::linux`, in Kotlin its names are the package's; only where `all(feature = "platform", target_os = "linux")`); `macos` (`kompoz::platform::macos`, in Kotlin its names are the package's; only where `all(feature = "platform", target_os = "macos")`); `single_instance` (`kompoz::platform::single_instance`, in Kotlin its names are the package's; only where `feature = "platform"`); `system` (`kompoz::platform::system`, in Kotlin its names are the package's; only where `feature = "platform"`); `transfer` (`kompoz::platform::transfer`, in Kotlin its names are the package's); `unix` (`kompoz::platform::unix`, in Kotlin its names are the package's; only where `all(feature = "platform", any(target_os = "linux", target_os = "android"))`); `web` (`kompoz::platform::web`, in Kotlin its names are the package's); `windows` (`kompoz::platform::windows`, in Kotlin its names are the package's; only where `all(feature = "platform", windows)`)
- **Android:** Gradle module `:kompoz` (`android/`); namespace `dev.kompozr`; lowest SDK 29; compiled against SDK 36
- **System libraries:**
  - Wayland (Linux; optional): the Wayland session's window system; X11 where there is none
  - X11 (Linux; optional): the X11 session's window system (Xlib, XInput 2, RandR); one of Wayland and X11 is needed

### kompoz-gpu

*KompozR's GPU renderer: the device layer (Vulkan, Metal, WebGPU) and the renderer core that draws a frame's display list*

- Rust `kompoz::gpu` · Kotlin `dev.kompozr.gpu`
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `device` (`kompoz::gpu::device`, in Kotlin its names are the package's); `glyph` (`kompoz::gpu::glyph`, in Kotlin its names are the package's); `golden` (`kompoz::gpu::golden`, in Kotlin its names are the package's); `path` (`kompoz::gpu::path`, in Kotlin its names are the package's); `renderer` (`kompoz::gpu::renderer`, in Kotlin its names are the package's); `shaders` (`kompoz::gpu::shaders`, in Kotlin its names are the package's)
- **System libraries:**
  - Vulkan loader (Linux, Android; required): Vulkan 1.1; on Linux without a GPU driver Mesa's lavapipe
  - Vulkan loader (Windows; optional): Vulkan 1.1, else Direct3D 11 (WARP); cargo xtask windows-dist ships the loader and lavapipe
  - Mesa's lavapipe (Windows; optional): Vulkan on the CPU where the computer has no Vulkan driver (with LLVM, zlib, Zstandard); kompoz windows-dist ships it

### kompoz-macros

*KompozR's #[kompozable] and #[named]: what Compose's compiler plugin does — identity, restarting and skipping, named and defaulted arguments*

- Rust `kompoz_macros` (no module of the umbrella)
- **In `kompoz::prelude`:** these names: `app_icon`, `app_id`, `app_updates`

### kompoz-kotlin-macro

*KompozR's kompoz! { … } and kompoz_file!("ui.kr"): Kotlin's syntax in Rust sources, translated by kompoz-kotlin*

- Rust `kompoz_kotlin_macro` (no module of the umbrella)
- **In `kompoz::prelude`:** these names: `kompoz`, `kompoz_file`

## `full`

`full` is a group, not a library: it turns on every library but `test`, and these extra features: `archive-gz`, `archive-tar`, `archive-write`, `archive-xz`, `archive-zip`, `archive-zst`, `datastore-serde`, `icons-filled`, `icons-outlined`, `icons-rounded`, `icons-sharp`, `icons-twotone`, `json-serde`, `media-codecs`, `mime-shared-mime-info`.

## The libraries

In the order of the umbrella's table (`crates/core/kompoz/libraries.txt`), each under its feature (in KompozR's repository under `crates/libs/`).

### `test`

- **Guide:** [12. Testing](guide/en/12-testing.md)

#### kompoz-test

*KompozR's headless UI testing (androidx.compose.ui.test): KompozTestRule, finders and assertions over the semantics tree, a virtual clock, a recording canvas, a test Text*

- Rust `kompoz::test` · Kotlin `dev.kompozr.test`
- **Counterpart:** androidx.compose.ui.test
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `material3`

- **Turns on:** `material-ripple`
- **Guide:** [7. Material 3](guide/en/07-material3.md)

#### kompoz-material3

*KompozR's Material 3 (androidx.compose.material3 1.6): the theme — color schemes (dynamic and from the wallpaper too), typography, shapes, motion —, Text, Surface, Icon, the ripple, dividers, scrims, the design tokens and texts in some 80 languages, and the components*

- Rust `kompoz::material3` · Kotlin `dev.kompozr.material3`
- **Counterpart:** androidx.compose.material3
- **In `kompoz::prelude`:** its prelude, `kompoz_material3::prelude`
- **Public submodules:** `pulltorefresh` (`kompoz::material3::pulltorefresh`, `dev.kompozr.material3.pulltorefresh`); `carousel` (`kompoz::material3::carousel`, `dev.kompozr.material3.carousel`)

#### kompoz-material3-ripple

*KompozR's Material 3 ripple node (androidx.compose.material3:material3-ripple 1.6.0-alpha01): ripples spreading from presses, opacity state layers for hovers, focuses and drags, or an inset focus ring, each as a configuration says*

- Rust `kompoz::material3_ripple` · Kotlin `dev.kompozr.material3.ripple`
- **Counterpart:** androidx.compose.material3 (ripple)
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `material-ripple`

- **Guide:** [4. Modifiers: Order](guide/en/04-modifiers.md#order)

#### kompoz-material-ripple

*KompozR's ripple (androidx.compose.material.ripple): the ripple node design systems make their ripple indications of, spreading from a press and fading, with its hover, focus and drag state layer*

- Rust `kompoz::material_ripple` · Kotlin `dev.kompozr.material.ripple`
- **Counterpart:** androidx.compose.material.ripple
- **In `kompoz::prelude`:** its prelude, `kompoz_material_ripple::prelude`

### `icons`

- **Its extra features:**
  - `icons-filled`: adds `kompoz-material-icons-extended`; turns on `kompoz-file-icons?`'s feature `filled`; turns on `kompoz-material-icons-extended`'s features `filled`, `auto-mirrored`; turns on `icons`
  - `icons-outlined`: adds `kompoz-material-icons-extended`; turns on `kompoz-file-icons?`'s feature `outlined`; turns on `kompoz-material-icons-extended`'s features `outlined`, `auto-mirrored`; turns on `icons`
  - `icons-rounded`: adds `kompoz-material-icons-extended`; turns on `kompoz-file-icons?`'s feature `rounded`; turns on `kompoz-material-icons-extended`'s features `rounded`, `auto-mirrored`; turns on `icons`
  - `icons-sharp`: adds `kompoz-material-icons-extended`; turns on `kompoz-file-icons?`'s feature `sharp`; turns on `kompoz-material-icons-extended`'s features `sharp`, `auto-mirrored`; turns on `icons`
  - `icons-twotone`: adds `kompoz-material-icons-extended`; turns on `kompoz-file-icons?`'s feature `two-tone`; turns on `kompoz-material-icons-extended`'s features `two-tone`, `auto-mirrored`; turns on `icons`
- **Guide:** [7. Material 3: A screen](guide/en/07-material3.md#a-screen)
- **Modules of the umbrella:** `kompoz::Icons`
- **In `kompoz::prelude`:** the umbrella's `Icons`

#### kompoz-material-icons-core

*KompozR's core Material icons (androidx.compose.material:material-icons-core 1.7.8): Icons.Filled, Outlined, Rounded, Sharp, TwoTone and AutoMirrored, each built once when first asked for*

- Rust `kompoz::material_icons_core` · Kotlin `dev.kompozr.material.icons.core`
- **Counterpart:** androidx.compose.material.icons
- **In `kompoz::prelude`:** these names: `MaterialPathBuilder`, `material_icon`
- **Public submodules:** `Icons` (`kompoz::material_icons_core::Icons`, in Kotlin its names are the package's)

#### kompoz-material-icons-extended

*KompozR's extended Material icons (androidx.compose.material:material-icons-extended 1.7.8): the rest of Material's icons, in Icons.Filled, Outlined, Rounded, Sharp, TwoTone and AutoMirrored, each built once when first asked for*

- Rust `kompoz::material_icons_extended` · Kotlin `dev.kompozr.material.icons.extended`
- **Counterpart:** androidx.compose.material.icons (material-icons-extended)
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `Icons` (`kompoz::material_icons_extended::Icons`, in Kotlin its names are the package's)

### `material3-adaptive`

- **Turns on:** `material3`
- **Guide:** [7. Material 3](guide/en/07-material3.md)

#### kompoz-material3-adaptive

*KompozR's Material 3 adaptive layouts (androidx.compose.material3.adaptive 1.4.0-alpha03 and androidx.window's window-core 1.5.0 size classes): the window's size class and posture, the three-pane scaffolds (list-detail, supporting pane) with their directives, values, motion and draggable pane expansion, and their navigators*

- Rust `kompoz::material3_adaptive` · Kotlin `dev.kompozr.material3.adaptive`
- **Counterpart:** androidx.compose.material3.adaptive
- **In `kompoz::prelude`:** its prelude, `kompoz_material3_adaptive::prelude`
- **Public submodules:** `layout` (`kompoz::material3_adaptive::layout`, `dev.kompozr.material3.adaptive.layout`); `navigation` (`kompoz::material3_adaptive::navigation`, `dev.kompozr.material3.adaptive.navigation`); `window_core` (`kompoz::material3_adaptive::window_core`, `dev.kompozr.material3.adaptive.window_core`)

#### kompoz-material3-adaptive-navigation-suite

*KompozR's Material 3 navigation suite (androidx.compose.material3:material3-adaptive-navigation-suite 1.6.0-alpha01): a scaffold whose navigation is a bar, a rail or a drawer to suit the window*

- Rust `kompoz::material3_adaptive_navigation_suite` · Kotlin `dev.kompozr.material3.adaptive.navigation.suite`
- **Counterpart:** androidx.compose.material3.adaptive.navigationsuite
- **In `kompoz::prelude`:** its prelude, `kompoz_material3_adaptive_navigation_suite::prelude`

### `navigation`

- **Guide:** [8. Navigation, lifecycle and ViewModel: Navigation](guide/en/08-navigation-lifecycle-viewmodel.md#navigation)

#### kompoz-navigation

*KompozR's navigation (androidx.navigation 2.10: navigation-common, navigation-runtime, navigation-compose): NavHost, NavController, the navigation graph and its builders, typed routes (#[derive(Route)]), NavType, deep links, NavOptions, back stack entries with their lifecycles, ViewModels and saved state (Navigation 3 is kompoz-navigation3)*

- Rust `kompoz::navigation` · Kotlin `dev.kompozr.navigation`
- **Counterpart:** androidx.navigation (navigation-compose)
- **In `kompoz::prelude`:** every name of its root

### `navigation3`

- **Guide:** [8. Navigation, lifecycle and ViewModel: Navigation](guide/en/08-navigation-lifecycle-viewmodel.md#navigation)

#### kompoz-navigation3

*KompozR's Navigation 3 (navigation3-runtime 1.2 and navigation3-ui 1.2, lifecycle-viewmodel-navigation3 2.11): NavKey, NavEntry, the entryProvider DSL, NavBackStack and rememberNavBackStack, entry decorators, deep links, results; scenes, scene strategies, overlays and dialogs, NavDisplay with its transitions and predictive back*

- Rust `kompoz::navigation3` · Kotlin `dev.kompozr.navigation3`
- **Counterpart:** androidx.navigation3
- **In `kompoz::prelude`:** every name of its root
- **Public submodules:** `runtime` (`kompoz::navigation3::runtime`, `dev.kompozr.navigation3.runtime`); `scene` (`kompoz::navigation3::scene`, `dev.kompozr.navigation3.scene`); `ui` (`kompoz::navigation3::ui`, `dev.kompozr.navigation3.ui`); `viewmodel` (`kompoz::navigation3::viewmodel`, `dev.kompozr.navigation3.viewmodel`)

### `resources`

- **Guide:** [9. Resources](guide/en/09-resources.md)

#### kompoz-resources

*KompozR's resources (Compose Multiplatform's components-resources): a kompozResources/ directory's drawables (bitmaps, vector drawables, SVGs), fonts, strings, quantity strings and string arrays, picked by language, region, theme and density, read through the Res the kompoz_resources! macro generates*

- Rust `kompoz::resources` · Kotlin `dev.kompozr.resources`
- **Counterpart:** Compose Multiplatform's resources
- **In `kompoz::prelude`:** its prelude, `kompoz_resources::prelude`
- **Public submodules:** `environment` (`kompoz::resources::environment`, `dev.kompozr.resources.environment`); `font` (`kompoz::resources::font`, `dev.kompozr.resources.font`); `ids` (`kompoz::resources::ids`, `dev.kompozr.resources.ids`); `image` (`kompoz::resources::image`, `dev.kompozr.resources.image`); `plural` (`kompoz::resources::plural`, `dev.kompozr.resources.plural`); `qualifier` (`kompoz::resources::qualifier`, `dev.kompozr.resources.qualifier`); `reader` (`kompoz::resources::reader`, `dev.kompozr.resources.reader`); `resource` (`kompoz::resources::resource`, `dev.kompozr.resources.resource`); `strings` (`kompoz::resources::strings`, `dev.kompozr.resources.strings`); `svg` (`kompoz::resources::svg`, `dev.kompozr.resources.svg`); `vector` (`kompoz::resources::vector`, `dev.kompozr.resources.vector`)

#### kompoz-animation-graphics

*KompozR's animated vector graphics (androidx.compose.animation.graphics): AnimatedImageVector, its animators (object animators, sets, property values holders, keyframes) played by a Transition in rememberAnimatedVectorPainter, and Android's animated-vector, animator and interpolator XML read*

- Rust `kompoz::animation_graphics` · Kotlin `dev.kompozr.animation.graphics`
- **Counterpart:** androidx.compose.animation.graphics
- **In `kompoz::prelude`:** these names: `AnimatedImageVector`, `NoXmlResources`, `ResourceReference`, `XmlResourceError`, `XmlResources`, `remember_animated_vector_painter`
- **Public submodules:** `res` (`kompoz::animation_graphics::res`, `dev.kompozr.animation.graphics.res`); `vector` (`kompoz::animation_graphics::vector`, `dev.kompozr.animation.graphics.vector`)

### `coil`

- **Guide:** [6. Graphics and animation: Images: decoding, drawing offscreen, saving](guide/en/06-graphics-and-animation.md#images-decoding-drawing-offscreen-saving)

#### kompoz-coil

*KompozR's AsyncImage (Coil 3's compose layer: AsyncImage, rememberAsyncImagePainter, SubcomposeAsyncImage, the painter's states, cross-fades) on the platform's image loader, with a memory cache of what it loaded*

- Rust `kompoz::coil` · Kotlin `dev.kompozr.coil`
- **Counterpart:** Coil 3 (coil-compose)
- **In `kompoz::prelude`:** its prelude, `kompoz_coil::prelude`
- **Public submodules:** `animated` (`kompoz::coil::animated`, `dev.kompozr.coil.animated`); `compose` (`kompoz::coil::compose`, `dev.kompozr.coil.compose`); `loader` (`kompoz::coil::loader`, `dev.kompozr.coil.loader`); `request` (`kompoz::coil::request`, `dev.kompozr.coil.request`)

### `vico`

- **Turns on:** `material3`
- **Guide:** [15. Charts](guide/en/15-charts.md)

#### kompoz-vico

*Charts with Vico's API (patrykandpatrick/vico 3.4, com.patrykandpatrick.vico.compose): CartesianChartHost, line and column layers, axes, components, VicoTheme*

- Rust `kompoz::vico` · Kotlin `dev.kompozr.vico`
- **Counterpart:** Vico
- **In `kompoz::prelude`:** its prelude, `kompoz_vico::prelude`

### `markdown`

- **Turns on:** `coil`, `material3`

#### kompoz-markdown

*KompozR's Markdown renderer (mikepenz's multiplatform-markdown-renderer, Material 3: Markdown, markdownColor, markdownTypography, markdownPadding, markdownComponents) and its CommonMark + GitHub Markdown parser*

- Rust `kompoz::markdown` · Kotlin `dev.kompozr.markdown`
- **Counterpart:** multiplatform-markdown-renderer
- **In `kompoz::prelude`:** its prelude, `kompoz_markdown::prelude`
- **Public submodules:** `parser` (`kompoz::markdown::parser`, `dev.kompozr.markdown.parser`)

### `richtext`

- **Turns on:** `markdown`, `material3`

#### kompoz-richtext

*KompozR's rich text editor (Compose Rich Editor, com.mohamedrejeb.richeditor: RichTextState, RichTextEditor, OutlinedRichTextEditor, BasicRichTextEditor, RichText): styles, links, code spans, headings, lists, history, HTML and Markdown in and out*

- Rust `kompoz::richtext` · Kotlin `dev.kompozr.richtext`
- **Counterpart:** Compose Rich Editor
- **In `kompoz::prelude`:** its prelude, `kompoz_richtext::prelude`

### `chiptextfield`

- **Turns on:** `material3`, `icons`

#### kompoz-chiptextfield

*KompozR's port of dokar3's ChipTextField (Material 3): ChipTextField, OutlinedChipTextField, BasicChipTextField, Chip, ChipTextFieldState*

- Rust `kompoz::chiptextfield` · Kotlin `dev.kompozr.chiptextfield`
- **Counterpart:** ChipTextField
- **In `kompoz::prelude`:** its prelude, `kompoz_chiptextfield::prelude`

### `placeholder`

- **Turns on:** `material3`

#### kompoz-placeholder

*KompozR's port of eygraber's compose-placeholder (Accompanist's placeholder, Material 3's defaults): Modifier.placeholder, PlaceholderHighlight.fade and .shimmer*

- Rust `kompoz::placeholder` · Kotlin `dev.kompozr.placeholder`
- **Counterpart:** compose-placeholder
- **In `kompoz::prelude`:** its prelude, `kompoz_placeholder::prelude`

### `shimmer`

#### kompoz-shimmer

*KompozR's port of valentinilk's compose-shimmer: Modifier.shimmer, rememberShimmer, ShimmerTheme, ShimmerBounds*

- Rust `kompoz::shimmer` · Kotlin `dev.kompozr.shimmer`
- **Counterpart:** compose-shimmer
- **In `kompoz::prelude`:** its prelude, `kompoz_shimmer::prelude`

### `sonner`

- **Turns on:** `material3`, `icons`

#### kompoz-sonner

*KompozR's port of dokar3's compose-sonner (Sonner's toasts in Compose): Toaster, ToasterState, Toast, TextToastAction*

- Rust `kompoz::sonner` · Kotlin `dev.kompozr.sonner`
- **Counterpart:** compose-sonner
- **In `kompoz::prelude`:** its prelude, `kompoz_sonner::prelude`

### `unstyled`

#### kompoz-unstyled

*KompozR's port of Compose Unstyled (com.composables.core): components that leave the look to the app — Disclosure*

- Rust `kompoz::unstyled` · Kotlin `dev.kompozr.unstyled`
- **Counterpart:** Compose Unstyled
- **In `kompoz::prelude`:** its prelude, `kompoz_unstyled::prelude`

### `reorderable`

#### kompoz-reorderable

*KompozR's port of Calvin-LL's Reorderable (sh.calvin.reorderable): lazy lists and grids, and ReorderableColumn/Row, whose items the user reorders by dragging*

- Rust `kompoz::reorderable` · Kotlin `dev.kompozr.reorderable`
- **Counterpart:** Reorderable
- **In `kompoz::prelude`:** its prelude, `kompoz_reorderable::prelude`

### `splitpane`

- **Turns on:** `material3`

#### kompoz-splitpane

*KompozR's port of Compose Multiplatform's SplitPane (org.jetbrains.compose.splitpane): HorizontalSplitPane, VerticalSplitPane, SplitPaneState*

- Rust `kompoz::splitpane` · Kotlin `dev.kompozr.splitpane`
- **Counterpart:** Compose Multiplatform's SplitPane
- **In `kompoz::prelude`:** its prelude, `kompoz_splitpane::prelude`

### `jewel`

- **Turns on:** `material3`, `icons`

#### kompoz-jewel

*KompozR's port of JetBrains Jewel's lazy tree (org.jetbrains.jewel.foundation.lazy.tree): LazyTree, buildTree, TreeState*

- Rust `kompoz::jewel` · Kotlin `dev.kompozr.jewel`
- **Counterpart:** Jewel's LazyTree
- **In `kompoz::prelude`:** its prelude, `kompoz_jewel::prelude`

### `datatable`

- **Turns on:** `material3`, `icons`

#### kompoz-datatable

*KompozR's port of compose-data-table (com.seanproctor.datatable): DataTable, DataColumn, TableColumnWidth, with what big tables need (lazy rows, a sticky header, frozen and resizable columns)*

- Rust `kompoz::datatable` · Kotlin `dev.kompozr.datatable`
- **Counterpart:** compose-data-table
- **In `kompoz::prelude`:** its prelude, `kompoz_datatable::prelude`

### `zoomable`

#### kompoz-zoomable

*KompozR's port of saket's telephoto (its zoomable module): Modifier.zoomable, rememberZoomableState, ZoomableState, ZoomSpec, ZoomableContentLocation, DoubleClickToZoomListener*

- Rust `kompoz::zoomable` · Kotlin `dev.kompozr.zoomable`
- **Counterpart:** telephoto (zoomable)
- **In `kompoz::prelude`:** its prelude, `kompoz_zoomable::prelude`

### `ratingbar`

#### kompoz-ratingbar

*KompozR's port of a914-gowtham's compose-ratingbar: RatingBar, RatingBarStyle, StepSize*

- Rust `kompoz::ratingbar` · Kotlin `dev.kompozr.ratingbar`
- **Counterpart:** compose-ratingbar
- **In `kompoz::prelude`:** its prelude, `kompoz_ratingbar::prelude`

### `kotstep`

- **Turns on:** `material3`, `icons`

#### kompoz-kotstep

*KompozR's port of binayshaw7777's KotStep 3 (steppers): KotStep, KotStepScope.step, KotStepStyle, StepStyle(s), LineStyle(s), LineType*

- Rust `kompoz::kotstep` · Kotlin `dev.kompozr.kotstep`
- **Counterpart:** KotStep
- **In `kompoz::prelude`:** its prelude, `kompoz_kotstep::prelude`

### `fluent`

- **Turns on:** `material3`, `icons`

#### kompoz-fluent

*KompozR's port of compose-fluent-ui's BreadcrumbBar (in Material's look): BreadcrumbBar, BreadcrumbBarItem, OverflowRow scopes, BreadcrumbBarDefaults, VisualState*

- Rust `kompoz::fluent` · Kotlin `dev.kompozr.fluent`
- **Counterpart:** compose-fluent-ui's BreadcrumbBar
- **In `kompoz::prelude`:** its prelude, `kompoz_fluent::prelude`

### `colorpicker`

#### kompoz-colorpicker

*KompozR's port of skydoves' colorpicker-compose: HsvColorPicker, ImageColorPicker, AlphaSlider, BrightnessSlider, SaturationSlider, HueSlider, AlphaTile, ColorPickerController*

- Rust `kompoz::colorpicker` · Kotlin `dev.kompozr.colorpicker`
- **Counterpart:** colorpicker-compose
- **In `kompoz::prelude`:** its prelude, `kompoz_colorpicker::prelude`
- **Public submodules:** `detail` (`kompoz::colorpicker::detail`, `dev.kompozr.colorpicker.detail`)

### `qr`

- **Turns on:** `camera`, `material3`, `icons`
- **Guide:** [10. Platform services: QR codes and the camera](guide/en/10-platform-services.md#qr-codes-and-the-camera)

#### kompoz-qr

*KompozR's QR codes: qrose's rememberQrCodePainter (shapes, brushes, logo, background), a QR encoder and decoder of its own in pure Rust (versions 1–40, every level and mode, Reed–Solomon), and QrScanner — the camera's preview read continuously, the camera's permission asked inside*

- Rust `kompoz::qr` · Kotlin `dev.kompozr.qr`
- **Counterpart:** qrose
- **In `kompoz::prelude`:** its prelude, `kompoz_qr::prelude`

### `scaling`

- **Turns on:** `material3`, `material3-adaptive`, `icons`
- **Guide:** [3. Layout: Smooth scaling](guide/en/03-layout.md#smooth-scaling)

#### kompoz-scaling

*KompozR's smooth scaling (its own; Compose has none): values that follow the window's width between floors and ceilings (fluid sizes, spacing and type, the system's font scale on top), size classes with hysteresis, layouts that glide to their new places when they reflow, the window's least size from what its content needs, rows that wrap, scroll, fold into a menu or hide by priority, and readable line lengths and target sizes*

- Rust `kompoz::scaling` · Kotlin `dev.kompozr.scaling`
- **Counterpart:** KompozR's own smooth scaling
- **In `kompoz::prelude`:** its prelude, `kompoz_scaling::prelude`

### `motion`

- **Turns on:** `material3`
- **Guide:** [7. Material 3: KompozR's own motion components](guide/en/07-material3.md#kompozrs-own-motion-components)

#### kompoz-motion

*KompozR's own animated progress indicators (striped, segmented, pulsing, gradient ring, dots), animated slider thumbs (a sun with rays, a halo, a morphing shape) and marks on a slider's track without steps*

- Rust `kompoz::motion` · Kotlin `dev.kompozr.motion`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** its prelude, `kompoz_motion::prelude`
- **Public submodules:** `indicators` (`kompoz::motion::indicators`, `dev.kompozr.motion.indicators`); `marks` (`kompoz::motion::marks`, `dev.kompozr.motion.marks`); `thumbs` (`kompoz::motion::thumbs`, `dev.kompozr.motion.thumbs`)

### `webview`

- **Turns on:** `json`
- **Guide:** [10. Platform services: WebView](guide/en/10-platform-services.md#webview)

#### kompoz-webview

*KompozR's WebView library (KevinnZou's compose-webview-multiplatform: WebView, its state and navigator, the JS bridge, the console, cookies, request interception) and each platform's own engine it carries: WPE WebKit on Linux, android.webkit.WebView, WebView2, WKWebView, an <iframe> on the web, installed as the platform starts*

- Rust `kompoz::webview` · Kotlin `dev.kompozr.webview`
- **Counterpart:** compose-webview-multiplatform
- **In `kompoz::prelude`:** its prelude, `kompoz_webview::prelude`
- **Public submodules:** `linux` (`kompoz::webview::linux`, in Kotlin its names are the package's; only where `target_os = "linux"`); `engine` (`kompoz::webview::engine`, `dev.kompozr.webview.engine`); `json` (`kompoz::webview::json`, `dev.kompozr.webview.json`)
- **Android:** Gradle module `:kompoz-webview` (`android/`); namespace `dev.kompozr.webview`; lowest SDK 29; compiled against SDK 36
- **Web:** its JavaScript module `src/web/webview.js`
- **System libraries:**
  - WPE WebKit `>=2.50, <3` (Linux; optional): its platform API (2.5x's class sizes, checked as it loads)
  - WebView2 runtime (Windows; optional): Edge's WebView2 runtime, installed or the app's fixed version; WebView2Loader.dll beside the app optional

### `filekit`

- **Turns on:** `mime`
- **Guide:** [10. Platform services: File dialogs](guide/en/10-platform-services.md#file-dialogs)

#### kompoz-filekit

*KompozR's file dialogs and files library (vinceglb's FileKit: rememberFilePickerLauncher, rememberFileSaverLauncher, rememberDirectoryPickerLauncher, FileKit's coroutine API, PlatformFile) and each platform's own dialogs it carries: the desktop portal, zenity or kdialog on Linux, the common item dialogs on Windows, NSOpenPanel/NSSavePanel, Android's document and photo pickers, the browser's; installed as the platform starts*

- Rust `kompoz::filekit` · Kotlin `dev.kompozr.filekit`
- **Counterpart:** FileKit
- **In `kompoz::prelude`:** its prelude, `kompoz_filekit::prelude`
- **Public submodules:** `file_dialog` (`kompoz::filekit::file_dialog`, `dev.kompozr.filekit.file_dialog`); `linux` (`kompoz::filekit::linux`, in Kotlin its names are the package's; only where `target_os = "linux"`); `macos` (`kompoz::filekit::macos`, in Kotlin its names are the package's; only where `target_os = "macos"`); `windows` (`kompoz::filekit::windows`, in Kotlin its names are the package's; only where `windows`)
- **Android:** Gradle module `:kompoz-filekit` (`android/`); namespace `dev.kompozr.filekit`; lowest SDK 29; compiled against SDK 36
- **Web:** its JavaScript module `src/web/filekit.js`

### `mime`

- **Its extra features:**
  - `mime-shared-mime-info`: turns on `kompoz-mime`'s feature `shared-mime-info`; turns on `mime`
- **Guide:** [10. Platform services: Files' types and icons](guide/en/10-platform-services.md#files-types-and-icons)

#### kompoz-mime

*KompozR's MIME types: Android's MimeTypeMap (a type from a file's extension and back) and URLConnection's guesses (from a name, from a file's first bytes: its magic numbers), the same table on every platform, with no dependency*

- Rust `kompoz::mime` · Kotlin `dev.kompozr.mime`
- **Counterpart:** Android's MimeTypeMap
- **In `kompoz::prelude`:** these names: `MimeTypeMap`

### `file-icons`

- **Turns on:** `mime`, `icons`
- **Guide:** [10. Platform services: Files' types and icons](guide/en/10-platform-services.md#files-types-and-icons)

#### kompoz-file-icons

*KompozR's file icons: what kind of file a MIME type, a name or a file's bytes are (FileType: a folder, an image, a video, a PDF, an archive, code, a spreadsheet, an APK, a font…) and its Material icon in each of Material's themes, over the extended Material icons*

- Rust `kompoz::file_icons` · Kotlin `dev.kompozr.file.icons`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `FileType`

### `textviewer`

- **Turns on:** `material3`
- **Guide:** [10. Platform services: Viewing huge text files](guide/en/10-platform-services.md#viewing-huge-text-files)

#### kompoz-textviewer

*KompozR's text viewer: huge text and code files shown as they are read (TextViewer, TextViewerState, TextDocument: rows found off the UI thread, a block read as it is shown, never the whole file in memory), with line numbers, simple syntax highlighting (SyntaxLanguage, extensible), search and selection, in a monospace font*

- Rust `kompoz::textviewer` · Kotlin `dev.kompozr.textviewer`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `SyntaxLanguage`, `TextDocument`, `TextMatch`, `TextViewer`, `TextViewerColors`, `TextViewerDefaults`, `TextViewerState`, `remember_text_viewer_state`, `remember_text_viewer_state_of`

### `pdf`

- **Guide:** [10. Platform services: PDF pages](guide/en/10-platform-services.md#pdf-pages)

#### kompoz-pdf

*KompozR's PDF pages: a PDF document's pages rendered to bitmaps with Android's PdfRenderer API (PdfRenderer, PdfPage, render at a size or a scale) and composables (rememberPdfDocument, rememberPdfPage, PdfPageImage) — Android's own PdfRenderer there, PDFium or Poppler's GLib API loaded at run time on the desktops, none on the web*

- Rust `kompoz::pdf` · Kotlin `dev.kompozr.pdf`
- **Counterpart:** Android's PdfRenderer
- **In `kompoz::prelude`:** these names: `PdfDocumentState`, `PdfError`, `PdfPage`, `PdfPageImage`, `PdfRenderMode`, `PdfRenderer`, `remember_pdf_document`, `remember_pdf_page`
- **Android:** Gradle module `:kompoz-pdf` (`android/`); namespace `dev.kompozr.pdf`; lowest SDK 29; compiled against SDK 36
- **System libraries:**
  - PDFium (Linux, Windows, macOS; optional): Chrome's PDF engine (its C API, fpdfview.h): the system's, the app's own beside its program, or KOMPOZ_PDFIUM_LIBRARY's; without it or Poppler, PdfRenderer::open says PDF rendering is unavailable
  - Poppler GLib `>=0.18` (Linux, Windows, macOS; optional): Poppler's GLib API drawing into cairo (Debian/Ubuntu: libpoppler-glib8; Fedora: poppler-glib; Arch: poppler-glib): used where PDFium isn't there

### `audio-tags`

- **Guide:** [10. Platform services: Audio tags](guide/en/10-platform-services.md#audio-tags)

#### kompoz-audio-tags

*KompozR's audio tags: a music file's tags read and written (title, artist, album, track and disc, date, genre, comment, composer, ReplayGain, embedded cover pictures, every other tag raw) in FLAC, MP3 (ID3v2.2/2.3/2.4, ID3v1, APEv2), MP4/M4A, Ogg Vorbis and Opus, WAV and AIFF; only the changed fields written, the rest and the audio kept byte for byte, in place within the file's padding or by a safe rewrite; over a path, a file descriptor or any Read + Write + Seek*

- Rust `kompoz::audio_tags` · Kotlin `dev.kompozr.audio.tags`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `AudioTags`, `PictureType`, `ReplayGain`, `SaveOutcome`, `TagError`, `TagKey`

### `audio-spectrum`

- **Turns on:** `media`
- **Guide:** [10. Platform services: The spectrum of the sound playing](guide/en/10-platform-services.md#the-spectrum-of-the-sound-playing)

#### kompoz-audio-spectrum

*KompozR's audio spectrum: the spectrum of the sound a player plays, frame by frame and in time with what is heard — log-spaced band magnitudes, the level, a beat's accent, the raw FFT and waveform — for seek bars drawn of the music and visualisers (rememberAudioSpectrum), the same numbers on every engine (one analysis of KompozR's own, a radix-2 real FFT); nothing analysed or kept unless observed*

- Rust `kompoz::audio_spectrum` · Kotlin `dev.kompozr.audio.spectrum`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** its prelude, `kompoz_audio_spectrum::prelude`

### `hyphenation-patterns`

- **Guide:** [5. Text and input: Hyphenation patterns](guide/en/05-text-and-input.md#hyphenation-patterns)

#### kompoz-hyphenation-patterns

*KompozR's hyphenation patterns (stage 20): each language's TeX patterns as the minikin .hyb file Hyphens.Auto reads, Android's languages from Android's own files and the other languages of hyph-utf8 whose licences are permissive, a feature a language*

- Rust `kompoz::hyphenation_patterns`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `preview`

- **Guide:** [13. Tools: Previews](guide/en/13-tools.md#previews)

#### kompoz-preview

*KompozR's previews (Compose's @Preview): #[preview] composables gathered by the linker into a section of their own (ELF, Mach-O, PE; exports on the web), shown with their configuration (size, background, dark theme, font scale, locale, device), run by the app's entry instead of the app (KOMPOZ_PREVIEW, KOMPOZ_PREVIEW_LIST, KOMPOZ_PREVIEW_RENDER's PNGs)*

- Rust `kompoz::preview` · Kotlin `dev.kompozr.preview`
- **Counterpart:** androidx.compose.ui.tooling.preview (@Preview)
- **In `kompoz::prelude`:** these names: `preview`, `preview_dynamic_colors`, `preview_font_scale`, `preview_light_dark`, `preview_screen_sizes`
- **Public submodules:** `registry` (`kompoz::preview::registry`, in Kotlin its names are the package's); `Wallpapers` (`kompoz::preview::Wallpapers`, in Kotlin its names are the package's)

### `mpv`

- **Turns on:** `video`
- **Guide:** [10. Platform services: mpv in the window](guide/en/10-platform-services.md#mpv-in-the-window)

#### kompoz-mpv

*KompozR's mpv player: libmpv (loaded at run time, never linked) in a composable — MpvPlayer and MpvPlayerState (load, play, pause, seek, volume, observed properties, mpv's own commands and properties) — its video drawn by mpv's render API into frames KompozR composites (Linux: OpenGL into dmabufs, no copy), or in a native layer (X11: mpv's own window, `wid`; Wayland: mpv's render API into an EGL surface of a subsurface)*

- Rust `kompoz::mpv` · Kotlin `dev.kompozr.mpv`
- **Counterpart:** libmpv (mpv's client and render API)
- **In `kompoz::prelude`:** its prelude, `kompoz_mpv::prelude`
- **System libraries:**
  - libmpv `>=0.35` (Linux, Windows, macOS; optional): mpv's client API 2.x; without it MpvPlayerState says why it is unavailable

### `video`

- **Guide:** [10. Platform services: Video and HDR](guide/en/10-platform-services.md#video-and-hdr)

#### kompoz-video

*KompozR's video library: decoded video frames (a decoder's own buffer or a software decoder's planes, their colours, HDR metadata, colour transforms and LUTs, containers' colour tags, HDR10+ and Dolby Vision metadata) drawn by KompozR's GPU renderer through its plug-in (YCbCr made RGB, HDR tone mapped), into native video layers' buffers, or made RGBA on the CPU*

- Rust `kompoz::video` · Kotlin `dev.kompozr.video`
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `container` (`kompoz::video::container`, `dev.kompozr.video.container`); `cpu` (`kompoz::video::cpu`, `dev.kompozr.video.cpu`); `draw` (`kompoz::video::draw`, `dev.kompozr.video.draw`); `dynamic` (`kompoz::video::dynamic`, `dev.kompozr.video.dynamic`); `grading` (`kompoz::video::grading`, `dev.kompozr.video.grading`); `layer` (`kompoz::video::layer`, `dev.kompozr.video.layer`); `software` (`kompoz::video::software`, `dev.kompozr.video.software`)

### `media`

- **Turns on:** `video`, `audio`
- **Guide:** [10. Platform services: Video and HDR](guide/en/10-platform-services.md#video-and-hdr), [10. Platform services: Editing and exporting video](guide/en/10-platform-services.md#editing-and-exporting-video)

#### kompoz-media

*KompozR's media library: each platform's own media engine behind kompoz-media-engine's contract — GStreamer on Linux, Media Foundation on Windows, AVFoundation on macOS, KompozR's own engine on the NDK's MediaCodec on Android (Media3's ExoPlayer is kompoz-media-exoplayer's), the page's <video> and WebCodecs on the web, KompozR's own engine on the headless platform —, thumbnails, exports and the desktop's downloads (the own engine's sound through kompoz-audio's outputs), installed as the platform starts*

- Rust `kompoz::media`
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `android` (`kompoz::media::android`); `color` (`kompoz::media::color`); `downloads` (`kompoz::media::downloads`); `headless` (`kompoz::media::headless`); `linux` (`kompoz::media::linux`; only where `target_os = "linux"`); `macos` (`kompoz::media::macos`; only where `target_os = "macos"`); `windows` (`kompoz::media::windows`; only where `windows`); `text` (`kompoz::media::text`; only where `any(windows, target_os = "android", test)`); `web` (`kompoz::media::web`; only where `any(all(target_family = "wasm", target_os = "unknown"), all(test, any(target_os = "linux", windows)))`)
- **Android:** Gradle module `:kompoz-media` (`android/`); namespace `dev.kompozr.media`; lowest SDK 29; compiled against SDK 36
- **Web:** its JavaScript module `src/web/media.js`; served beside it `src/web/decoder-worker.js`
- **System libraries:**
  - GStreamer `>=1.22` (Linux; optional): playbin3; gst-plugins-base and -good for the common formats; 1.24 for waylandsink's rotation; the media transformer's exports: an H.264 or HEVC encoder (x264 of -ugly, x265, or a hardware one) and an AAC or Opus encoder (gst-libav's avenc_aac, fdk-aac)
  - CUDA (Linux; optional): NVIDIA's driver's CUDA and gst-plugins-bad's CUDA library: NVIDIA's decoders' frames copied inside the GPU where the renderer draws on that GPU; without them they come in memory

#### kompoz-media-engine

*KompozR's media playback without UI (Nucleus's media-engine: MediaPlaybackState, playlists, tracks, seeks, live windows, errors, metadata) over each platform's own engine (kompoz-platform's: GStreamer, Media Foundation, AVFoundation, ExoPlayer or MediaCodec, the web's <video>), and the engine contract a platform implements*

- Rust `kompoz::media_engine` · Kotlin `dev.kompozr.media.engine`
- **Counterpart:** Nucleus's media-engine
- **In `kompoz::prelude`:** these names: `MediaItem`, `MediaPlaybackState`
- **Public submodules:** `audio` (`kompoz::media_engine::audio`, `dev.kompozr.media.engine.audio`); `bridge` (`kompoz::media_engine::bridge`, `dev.kompozr.media.engine.bridge`; only where `not(target_family = "wasm")`); `clocked` (`kompoz::media_engine::clocked`, `dev.kompozr.media.engine.clocked`); `codec_mime` (`kompoz::media_engine::codec_mime`, `dev.kompozr.media.engine.codec_mime`); `downloads` (`kompoz::media_engine::downloads`, `dev.kompozr.media.engine.downloads`); `engine` (`kompoz::media_engine::engine`, `dev.kompozr.media.engine.engine`); `export` (`kompoz::media_engine::export`, `dev.kompozr.media.engine.export`); `fragmented_mp4` (`kompoz::media_engine::fragmented_mp4`, `dev.kompozr.media.engine.fragmented_mp4`); `http` (`kompoz::media_engine::http`, `dev.kompozr.media.engine.http`); `loopback` (`kompoz::media_engine::loopback`, `dev.kompozr.media.engine.loopback`; only where `not(target_family = "wasm")`); `mp4` (`kompoz::media_engine::mp4`, `dev.kompozr.media.engine.mp4`); `offline` (`kompoz::media_engine::offline`, `dev.kompozr.media.engine.offline`; only where `not(target_family = "wasm")`); `probe` (`kompoz::media_engine::probe`, `dev.kompozr.media.engine.probe`); `progressive` (`kompoz::media_engine::progressive`, `dev.kompozr.media.engine.progressive`); `software_video` (`kompoz::media_engine::software_video`, `dev.kompozr.media.engine.software_video`); `streaming` (`kompoz::media_engine::streaming`, `dev.kompozr.media.engine.streaming`); `test_engine` (`kompoz::media_engine::test_engine`, `dev.kompozr.media.engine.test_engine`); `time_stretch` (`kompoz::media_engine::time_stretch`, `dev.kompozr.media.engine.time_stretch`)

#### kompoz-media-codec

*KompozR's media codecs' contract (stage 20, the media-codecs unit): the video and sound codecs KompozR decodes itself, the decoder a codec library gives the media engine, and the codec libraries a program links (kompoz-media-codec-av1, -vpx, -theora, -opus, -vorbis, -flac, -mp3, -alac, -wavpack, -ape, -dsd: each adds its codecs by being linked)*

- Rust `kompoz::media_codec` · Kotlin `dev.kompozr.media.codec`
- **In `kompoz::prelude`:** none of its names (named by their paths)

#### kompoz-media-player

*KompozR's video player (Nucleus's media-player, ComposeMediaPlayer's successor: VideoPlayerState, VideoPlayerSurface, playlists, tracks, SRT and WebVTT subtitles drawn over the picture, fullscreen, thumbnails) over kompoz-media-engine's playback*

- Rust `kompoz::media_player` · Kotlin `dev.kompozr.media.player`
- **Counterpart:** Nucleus's media-player
- **In `kompoz::prelude`:** its prelude, `kompoz_media_player::prelude`

#### kompoz-audio-player

*KompozR's audio player (Nucleus's audio-player: AudioPlayer, its state, playlists, an error listener, rememberAudioPlayerLiveState) over kompoz-media-engine's playback with the sound only*

- Rust `kompoz::audio_player` · Kotlin `dev.kompozr.audio.player`
- **Counterpart:** Nucleus's audio-player
- **In `kompoz::prelude`:** its prelude, `kompoz_audio_player::prelude`

#### kompoz-media-effect

*KompozR's video effects with Media3's API (androidx.media3.effect 1.11): ScaleAndRotateTransformation, Presentation, Crop, matrix transformations, RgbMatrix, HslAdjustment, SingleColorLut (.cube files), OverlayEffect with text and bitmap overlays; drawn by KompozR's renderer, the same for a player's preview and the media transformer's export, HDR kept*

- Rust `kompoz::media_effect` · Kotlin `dev.kompozr.media.effect`
- **Counterpart:** Media3's effect
- **In `kompoz::prelude`:** its prelude, `kompoz_media_effect::prelude`
- **Public submodules:** `color` (`kompoz::media_effect::color`, `dev.kompozr.media.effect.color`); `geometry` (`kompoz::media_effect::geometry`, `dev.kompozr.media.effect.geometry`); `overlay` (`kompoz::media_effect::overlay`, `dev.kompozr.media.effect.overlay`)

#### kompoz-media-transformer

*KompozR's media transformer with Media3's API (androidx.media3.transformer 1.11): Transformer, Composition, EditedMediaItemSequence, EditedMediaItem, clipping, speed, effects, audio processors and mixing; exported to MP4 (H.264/HEVC, AAC) off the UI thread, its video drawn by KompozR's GPU renderer, HDR kept or tone mapped; CompositionPlayer previewing a composition as it is exported*

- Rust `kompoz::media_transformer` · Kotlin `dev.kompozr.media.transformer`
- **Counterpart:** Media3's transformer
- **In `kompoz::prelude`:** its prelude, `kompoz_media_transformer::prelude`
- **Public submodules:** `audio` (`kompoz::media_transformer::audio`, `dev.kompozr.media.transformer.audio`); `composition` (`kompoz::media_transformer::composition`, `dev.kompozr.media.transformer.composition`); `compositor` (`kompoz::media_transformer::compositor`, `dev.kompozr.media.transformer.compositor`); `gain` (`kompoz::media_transformer::gain`, `dev.kompozr.media.transformer.gain`); `gpu` (`kompoz::media_transformer::gpu`, `dev.kompozr.media.transformer.gpu`); `muxer` (`kompoz::media_transformer::muxer`, `dev.kompozr.media.transformer.muxer`); `pipeline` (`kompoz::media_transformer::pipeline`, `dev.kompozr.media.transformer.pipeline`); `player` (`kompoz::media_transformer::player`, `dev.kompozr.media.transformer.player`); `speed` (`kompoz::media_transformer::speed`, `dev.kompozr.media.transformer.speed`); `transformer` (`kompoz::media_transformer::transformer`, `dev.kompozr.media.transformer.transformer`); `yuv` (`kompoz::media_transformer::yuv`, `dev.kompozr.media.transformer.yuv`)

### `media-codecs-av1`

- **Turns on:** `media`
- **Its extra features:**
  - `media-codecs`: turns on `media-codecs-av1`, `media-codecs-vpx`, `media-codecs-theora`, `media-codecs-opus`, `media-codecs-vorbis`, `media-codecs-flac`, `media-codecs-mp3`, `media-codecs-alac`, `media-codecs-wavpack`, `media-codecs-ape`, `media-codecs-dsd`

#### kompoz-media-codec-av1

*KompozR's AV1 (kompoz-av1, dav1d's decoder in Rust: its assembly built with nasm on x86) as a codec library of the media engine (stage 20, the media-codecs unit): linked into a program, its players decode AV1 themselves where the platform doesn't*

- Rust `kompoz::media_codec_av1`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-codecs-vpx`

- **Turns on:** `media`

#### kompoz-media-codec-vpx

*KompozR's VP8 and VP9 (kompoz-vpx, profiles 0-3) as a codec library of the media engine (stage 20, the media-codecs unit): linked into a program, its players decode VP8 and VP9 themselves where the platform doesn't*

- Rust `kompoz::media_codec_vpx`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-codecs-theora`

- **Turns on:** `media`

#### kompoz-media-codec-theora

*KompozR's Theora (kompoz-theora) as a codec library of the media engine (stage 20, the media-codecs unit): linked into a program, its players decode Theora themselves where the platform doesn't*

- Rust `kompoz::media_codec_theora`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-codecs-opus`

- **Turns on:** `media`

#### kompoz-media-codec-opus

*KompozR's Opus (kompoz-opus) as a codec library of the media engine (stage 20, the media-codecs unit): linked into a program, its players decode Opus themselves where the platform doesn't*

- Rust `kompoz::media_codec_opus`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-codecs-vorbis`

- **Turns on:** `media`

#### kompoz-media-codec-vorbis

*KompozR's Vorbis (kompoz-vorbis) as a codec library of the media engine (stage 20, the media-codecs unit): linked into a program, its players decode Vorbis themselves where the platform doesn't*

- Rust `kompoz::media_codec_vorbis`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-codecs-flac`

- **Turns on:** `media`

#### kompoz-media-codec-flac

*KompozR's FLAC (kompoz-flac) as a codec library of the media engine (stage 20, the media-codecs unit): linked into a program, its players decode FLAC themselves where the platform doesn't*

- Rust `kompoz::media_codec_flac`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-codecs-mp3`

- **Turns on:** `media`

#### kompoz-media-codec-mp3

*KompozR's MPEG audio Layers I, II and III (kompoz-mp3) as a codec library of the media engine (stage 20, the media-codecs unit): linked into a program, its players decode MPEG audio themselves where the platform doesn't*

- Rust `kompoz::media_codec_mp3`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-codecs-alac`

- **Turns on:** `media`

#### kompoz-media-codec-alac

*KompozR's ALAC (kompoz-alac) as a codec library of the media engine (stage 21): linked into a program, its players decode Apple Lossless themselves where the platform doesn't (or reads no container of the file)*

- Rust `kompoz::media_codec_alac`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-codecs-wavpack`

- **Turns on:** `media`

#### kompoz-media-codec-wavpack

*KompozR's WavPack (kompoz-wavpack) as a codec library of the media engine (stage 21): linked into a program, its players decode WavPack themselves on every platform*

- Rust `kompoz::media_codec_wavpack`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-codecs-ape`

- **Turns on:** `media`

#### kompoz-media-codec-ape

*KompozR's Monkey's Audio (kompoz-ape) as a codec library of the media engine (stage 21): linked into a program, its players decode APE themselves on every platform*

- Rust `kompoz::media_codec_ape`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-codecs-dsd`

- **Turns on:** `media`

#### kompoz-media-codec-dsd

*KompozR's DSD to PCM conversion (kompoz-dsd) as a codec library of the media engine (stage 21): linked into a program, its players play DSF and DSDIFF themselves on every platform, as PCM of 176.4 / 192 kHz (or 88.2 / 96 kHz)*

- Rust `kompoz::media_codec_dsd`
- **In `kompoz::prelude`:** none of its names (named by their paths)

### `media-exoplayer`

- **Turns on:** `media`
- **Guide:** [10. Platform services: Android's media engines](guide/en/10-platform-services.md#androids-media-engines)

#### kompoz-media-exoplayer

*KompozR's ExoPlayer engine on Android (stage 20, out of kompoz-media): Media3's ExoPlayer behind kompoz-media-engine's contract — progressive media, the adaptive streams' modules beside it (HLS, DASH, Smooth Streaming), KompozR's own decoders as its renderers, a disk cache and the offline downloads —, registered with kompoz-media as it is linked; without it Android plays through KompozR's own MediaCodec engine, with no AndroidX and no Media3 in the app*

- Rust `kompoz::media_exoplayer`
- **Counterpart:** Media3's ExoPlayer
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `media3` (`kompoz::media_exoplayer::media3`)
- **Android:** Gradle module `:kompoz-media-exoplayer` (`android/`); namespace `dev.kompozr.media.exoplayer`; lowest SDK 29; compiled against SDK 36; Maven artifacts `androidx.media3:media3-database:1.11.1`, `androidx.media3:media3-datasource:1.11.1`, `androidx.media3:media3-exoplayer:1.11.1`

### `media-streaming`

- **Turns on:** `media`, `media-exoplayer`
- **Guide:** [10. Platform services: Android's media engines](guide/en/10-platform-services.md#androids-media-engines)

#### kompoz-media-hls

*KompozR's HLS (Nucleus's media-hls): m3u8 master and media playlists read into kompoz-media-engine's adaptive stream description, transport streams remuxed and AES-128 segments decrypted for Media Source Extensions, playlists stored for offline playback; Android's half is Media3's HLS module (the :kompoz-media-hls Gradle module)*

- Rust `kompoz::media_hls` · Kotlin `dev.kompozr.media.hls`
- **Counterpart:** Nucleus's media-hls
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `aes` (`kompoz::media_hls::aes`, `dev.kompozr.media.hls.aes`); `playlist` (`kompoz::media_hls::playlist`, `dev.kompozr.media.hls.playlist`); `ts` (`kompoz::media_hls::ts`, `dev.kompozr.media.hls.ts`)
- **Android:** Gradle module `:kompoz-media-hls` (`android/`); namespace `dev.kompozr.media.hls`; lowest SDK 29; compiled against SDK 36; Maven artifacts `androidx.media3:media3-exoplayer-hls:1.11.1`

#### kompoz-media-dash

*KompozR's MPEG-DASH (Nucleus's media-dash): MPD manifests (SegmentTemplate with $Number$, $Time$ and SegmentTimeline, SegmentList, SegmentBase, static and dynamic, several periods, EventStreams) read into kompoz-media-engine's adaptive stream description, stored for offline playback; Android's half is Media3's DASH module (the :kompoz-media-dash Gradle module)*

- Rust `kompoz::media_dash` · Kotlin `dev.kompozr.media.dash`
- **Counterpart:** Nucleus's media-dash
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `mpd` (`kompoz::media_dash::mpd`, `dev.kompozr.media.dash.mpd`)
- **Android:** Gradle module `:kompoz-media-dash` (`android/`); namespace `dev.kompozr.media.dash`; lowest SDK 29; compiled against SDK 36; Maven artifacts `androidx.media3:media3-exoplayer-dash:1.11.1`

#### kompoz-media-smoothstreaming

*KompozR's Microsoft Smooth Streaming (Nucleus's media-smoothstreaming): the client manifest read into kompoz-media-engine's adaptive stream description, its tracks' initialization segments made from their codec data and its fragments given their decode times (what Media Source Extensions and HLS need), stored for offline playback; Android's half is Media3's Smooth Streaming module (the :kompoz-media-smoothstreaming Gradle module)*

- Rust `kompoz::media_smoothstreaming` · Kotlin `dev.kompozr.media.smoothstreaming`
- **Counterpart:** Nucleus's media-smoothstreaming
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Android:** Gradle module `:kompoz-media-smoothstreaming` (`android/`); namespace `dev.kompozr.media.smoothstreaming`; lowest SDK 29; compiled against SDK 36; Maven artifacts `androidx.media3:media3-exoplayer-smoothstreaming:1.11.1`

### `media-control`

- **Turns on:** `media`
- **Guide:** [10. Platform services: Android's media engines](guide/en/10-platform-services.md#androids-media-engines)

#### kompoz-media-control

*KompozR's desktop media controls (Nucleus's media-control: the system's media center told what plays — MPRIS on Linux, System Media Transport Controls on Windows, Now Playing on macOS — and its commands heard), a KompozR library installing its own backends*

- Rust `kompoz::media_control` · Kotlin `dev.kompozr.media.control`
- **Counterpart:** Nucleus's media-control
- **In `kompoz::prelude`:** these names: `MediaControlEvent`, `MediaControlService`, `MediaMetadata`, `MediaPlaybackStatus`
- **Public submodules:** `mpris` (`kompoz::media_control::mpris`, `dev.kompozr.media.control.mpris`; only where `target_os = "linux"`); `now_playing` (`kompoz::media_control::now_playing`, `dev.kompozr.media.control.now_playing`; only where `target_os = "macos"`); `smtc` (`kompoz::media_control::smtc`, `dev.kompozr.media.control.smtc`; only where `windows`)

#### kompoz-media-session

*KompozR's media session of a player (Nucleus's media-session: a MediaPlaybackState shown in the system's media controls — MPRIS, SMTC and Now Playing through kompoz-media-control on the desktop, Android's MediaSession, the web's navigator.mediaSession — and their commands sent back to it)*

- Rust `kompoz::media_session` · Kotlin `dev.kompozr.media.session`
- **Counterpart:** Nucleus's media-session
- **In `kompoz::prelude`:** its prelude, `kompoz_media_session::prelude`
- **Public submodules:** `android` (`kompoz::media_session::android`, `dev.kompozr.media.session.android`); `library` (`kompoz::media_session::library`, `dev.kompozr.media.session.library`); `web` (`kompoz::media_session::web`, `dev.kompozr.media.session.web`; only where `all(target_family = "wasm", target_os = "unknown")`)
- **Android:** Gradle module `:kompoz-media-session` (`android/`); namespace `dev.kompozr.media.session`; lowest SDK 29; compiled against SDK 36; permissions `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_MEDIA_PLAYBACK`
- **Web:** its JavaScript module `src/web/session.js`

### `media-session-media3`

- **Turns on:** `media-control`

#### kompoz-media-session-media3

*KompozR's media session on Android through Media3 (kompoz-media-session's `media3` feature: the :kompoz-media-session-media3 Gradle module — Media3's MediaLibrarySession and its notification, the app's browsable library for Android Auto, Wear OS and the system's playback resumption, its artwork provider); without it the session is the framework's own, AndroidX-free*

- Rust `kompoz_media_session_media3` (no module of the umbrella)
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Android:** Gradle module `:kompoz-media-session-media3` (`android/`); namespace `dev.kompozr.media.session.media3`; lowest SDK 29; compiled against SDK 36; permissions `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_MEDIA_PLAYBACK`; Maven artifacts `androidx.media3:media3-exoplayer:1.11.1`, `androidx.media3:media3-session:1.11.1`

### `secrets`

- **Guide:** [10. Platform services: The secret store](guide/en/10-platform-services.md#the-secret-store)

#### kompoz-secrets

*KompozR's secret store (SecretStore: small secrets kept by the system for the app), a KompozR library installing its own backends: the Secret Service on Linux, the keychain on macOS, the Credential Manager on Windows, the Android Keystore's key on Android*

- Rust `kompoz::secrets` (also `kompoz::ui::secret_store`) · Kotlin `dev.kompozr.secrets`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `SecretStore`, `SecretStoreError`
- **Public submodules:** `linux` (`kompoz::secrets::linux`, `dev.kompozr.secrets.linux`; only where `target_os = "linux"`)
- **Android:** Gradle module `:kompoz-secrets` (`android/`); namespace `dev.kompozr.secrets`; lowest SDK 29; compiled against SDK 36

### `datastore`

- **Its extra features:**
  - `datastore-serde`: turns on `kompoz-datastore`'s feature `serde`; turns on `datastore`
- **Guide:** [10. Platform services: Settings and data: DataStore](guide/en/10-platform-services.md#settings-and-data-datastore)

#### kompoz-datastore

*KompozR's app settings and data store (Jetpack DataStore's counterpart: Preferences DataStore, a typed DataStore<T> with its Serializer), a KompozR library: atomic writes off the UI thread, DataStore's own preferences file format, the app's files by its id on every platform*

- Rust `kompoz::datastore` · Kotlin `dev.kompozr.datastore`
- **Counterpart:** Jetpack DataStore
- **In `kompoz::prelude`:** these names: `DataStore`, `DataStoreFactory`, `MutablePreferences`, `PreferenceDataStoreFactory`, `Preferences`, `PreferencesKey`, `boolean_preferences_key`, `byte_array_preferences_key`, `double_preferences_key`, `empty_preferences`, `float_preferences_key`, `int_preferences_key`, `long_preferences_key`, `mutable_preferences_of`, `preferences_data_store`, `preferences_of`, `string_preferences_key`, `string_set_preferences_key`
- **Web:** its JavaScript module `src/web/datastore.js`

### `json`

- **Its extra features:**
  - `json-serde`: turns on `kompoz-json`'s feature `serde`; turns on `json`
- **Guide:** [10. Platform services: JSON](guide/en/10-platform-services.md#json)

#### kompoz-json

*KompozR's JSON: kotlinx.serialization.json's element API (Json.parseToJsonElement, JsonElement, JsonObject, JsonArray, JsonPrimitive, JsonNull, buildJsonObject and buildJsonArray, the readers' helpers) and its typed serialization (#[derive(Serializable)], Json.encodeToString and decodeFromString, Json { encodeDefaults, ignoreUnknownKeys, classDiscriminator … }, serde_json's text for the shapes a serde app has), Rust's own forms beside them (json_of! for an element written as JSON, an object changed through its copy, reads that never panic: element["a"][0] and the readers giving none), strict RFC 8259 reading with each error's place, numbers kept as written, writing compact or indented, with no dependency but KompozR's runtime and macros*

- Rust `kompoz::json` · Kotlin `dev.kompozr.json`
- **Counterpart:** kotlinx.serialization.json
- **In `kompoz::prelude`:** these names: `Json`, `JsonArray`, `JsonArrayBuilder`, `JsonBuilder`, `JsonDecodingException`, `JsonElement`, `JsonNull`, `JsonObject`, `JsonObjectBuilder`, `JsonPrimitive`, `MutableJsonObject`, `Serializable`, `SerializationException`, `build_json_array`, `build_json_object`, `json_of`

### `http`

- **Turns on:** `json`

#### kompoz-http

*KompozR's HTTP client, Ktor's client API for KompozR apps, a KompozR library: HttpClient and its config, the plugins (HttpTimeout, ContentNegotiation with kompoz-json, UserAgent, DefaultRequest, HttpRequestRetry, HttpRedirect, Logging, HttpCookies with RFC 6265 and its storages, Auth with bearer tokens and their refresh, basic and digest, SSE: server-sent events by the WHATWG rules with reconnection, WebSockets), request builders, HttpResponse and HttpStatement for streaming, ByteReadChannel, forms and multipart, Ktor's exceptions; engines: the platform's own client (the core HTTP layer: libcurl, WinHTTP, NSURLSession, Cronet's HttpEngine or HttpURLConnection), the web's fetch, and MockEngine for tests; HTTPS only unless asked*

- Rust `kompoz::http` · Kotlin `dev.kompozr.http`
- **Counterpart:** Ktor's client
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `engine` (`kompoz::http::engine`, `dev.kompozr.http.engine`); `plugins` (`kompoz::http::plugins`, in Kotlin its names are the package's); `sse` (`kompoz::http::sse`, `dev.kompozr.http.sse`); `websocket` (`kompoz::http::websocket`, `dev.kompozr.http.websocket`)
- **Web:** its JavaScript module `src/web/http.js`

### `updater`

- **Turns on:** `installer`, `http`, `json`, `datastore`, `archive`

#### kompoz-updater

*KompozR's app updater, a KompozR library: an app updating itself from its GitHub releases (AppUpdateManager, Play's in-app update API in its names): the release checked against the app's version by SemVer precedence, its SHA256SUMS required and its signify (Ed25519) signature checked when the manifest names a key, the file for this install (AppImage, Flatpak, pacman, deb, rpm, tar, the Windows zip, the macOS app, the APK) found by its name, downloaded with progress and hashed as it comes; restarts are the app's decision*

- Rust `kompoz::updater` · Kotlin `dev.kompozr.updater`
- **Counterpart:** Play's in-app updates
- **In `kompoz::prelude`:** these names: `AppUpdateCardState`, `AppUpdateConfig`, `AppUpdateInfo`, `AppUpdateManager`, `AppUpdateManagerFactory`, `AppUpdateResult`, `AppUpdateState`, `InstallKind`, `LocalAppUpdateManager`, `ReleaseAsset`, `UpdateAvailability`, `UpdateError`, `remember_app_update_state`
- **Android:** Gradle module `:kompoz-updater` (`android/`); namespace `dev.kompozr.updater`; lowest SDK 29; compiled against SDK 36; permissions `UPDATE_PACKAGES_WITHOUT_USER_ACTION`

### `folder-watch`

- **Guide:** [10. Platform services: Folders watched, the user's folders, files shown, full screen](guide/en/10-platform-services.md#folders-watched-the-users-folders-files-shown-full-screen)

#### kompoz-folder-watch

*KompozR's folder watching (FolderWatchEffect, FolderWatcher: a folder's files created, removed, renamed and changed told to the app), a KompozR library installing its own backends: inotify on Linux and Android, ReadDirectoryChangesW on Windows, FSEvents on macOS*

- Rust `kompoz::folder_watch` (also `kompoz::ui::folder_watch`) · Kotlin `dev.kompozr.folder.watch`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `FolderEvent`, `FolderWatchEffect`, `FolderWatchError`, `FolderWatchOptions`, `FolderWatcher`

### `archive`

- **Its extra features:**
  - `archive-gz`: turns on `kompoz-archive`'s feature `gz`; turns on `archive`
  - `archive-tar`: turns on `kompoz-archive`'s feature `tar`; turns on `archive`
  - `archive-write`: turns on `kompoz-archive`'s feature `write`; turns on `archive`
  - `archive-xz`: turns on `kompoz-archive`'s feature `xz`; turns on `archive`
  - `archive-zip`: turns on `kompoz-archive`'s feature `zip`; turns on `archive`
  - `archive-zst`: turns on `kompoz-archive`'s feature `zst`; turns on `archive`

#### kompoz-archive

*KompozR's archives, each format a feature of its own: zip (Unix modes, symbolic links, zip64), tar (ustar, GNU, pax), gzip, xz and Zstandard (KompozR's own decoder and encoder); an archive listed like a folder, entries unpacked (one, a selection, all) and archives made from files and folders with progress, cancelling, retry/skip/abort on an entry's error, a part file renamed when whole and a free "name (2)"; every path kept under its target, links that would leave it and zip bombs refused; and the reproducible zip and tar.gz writers of the kompoz tool's packages*

- Rust `kompoz::archive` · Kotlin `dev.kompozr.archive`
- **In `kompoz::prelude`:** these names: `Archive`
- **Public submodules:** `gzip` (`kompoz::archive::gzip`, `dev.kompozr.archive.gzip`; only where `feature = "gz"`); `ops` (`kompoz::archive::ops`, `dev.kompozr.archive.ops`); `tar` (`kompoz::archive::tar`, `dev.kompozr.archive.tar`; only where `feature = "tar"`); `write` (`kompoz::archive::write`, `dev.kompozr.archive.write`; only where `all(feature = "write", any(feature = "zip", feature = "tar"))`); `xz` (`kompoz::archive::xz`, `dev.kompozr.archive.xz`; only where `feature = "xz"`); `zip` (`kompoz::archive::zip`, `dev.kompozr.archive.zip`; only where `feature = "zip"`); `zstd` (`kompoz::archive::zstd`, `dev.kompozr.archive.zstd`; only where `feature = "zst"`)

### `storage-volumes`

- **Guide:** [10. Platform services: Storage volumes](guide/en/10-platform-services.md#storage-volumes)

#### kompoz-storage-volumes

*KompozR's storage volumes (StorageManager: the internal storage, SD cards, USB drives, a desktop's disks and network shares, their changes, and their mount, unmount, eject and unlock), a KompozR library installing its own backends: the mount table and UDisks2 on Linux, the logical drives and the eject of removable ones on Windows, the volumes and DiskArbitration on macOS, StorageManager's volumes on Android*

- Rust `kompoz::storage_volumes` (also `kompoz::ui::storage_volumes`) · Kotlin `dev.kompozr.storage.volumes`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `LocalStorageManager`, `StorageManager`, `StorageVolume`, `StorageVolumeAction`, `StorageVolumeChange`, `StorageVolumeChangeHandler`, `StorageVolumeError`, `StorageVolumeKind`, `StorageVolumeProcess`, `StorageVolumeState`, `remember_storage_volumes`
- **Android:** Gradle module `:kompoz-storage-volumes` (`android/`); namespace `dev.kompozr.storage.volumes`; lowest SDK 29; compiled against SDK 36

### `open-with`

- **Turns on:** `mime`

#### kompoz-open-with

*KompozR's "open with": the apps that open a file or a MIME type (name, icon, id, the default), a file opened with the app chosen, the system's "choose another app" dialog and "make default", a KompozR library installing its own backends: mimeapps.list and the .desktop files (the desktop portal's OpenURI when sandboxed) on Linux, SHAssocEnumHandlers and SHOpenWithDialog on Windows, NSWorkspace on macOS, queryIntentActivities and createChooser on Android*

- Rust `kompoz::open_with` · Kotlin `dev.kompozr.open.with`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `AppIcon`, `AppInfo`, `OpenWithError`, `OpenWithFeature`, `apps_for`, `apps_for_mime_type`, `choose_app_for`, `is_open_with_available`, `mime_type_of`, `open_with`, `set_default_app`
- **Public submodules:** `desktop_entry` (`kompoz::open_with::desktop_entry`, `dev.kompozr.open.with.desktop_entry`; only where `any(target_os = "linux", test)`); `linux` (`kompoz::open_with::linux`, `dev.kompozr.open.with.linux`; only where `target_os = "linux"`); `mimeapps` (`kompoz::open_with::mimeapps`, `dev.kompozr.open.with.mimeapps`; only where `any(target_os = "linux", test)`)
- **Android:** Gradle module `:kompoz-open-with` (`android/`); namespace `dev.kompozr.open.with`; lowest SDK 29; compiled against SDK 36

### `share`

- **Turns on:** `mime`

#### kompoz-share

*KompozR's "share": one or several files and texts handed to the system's share sheet, with a query of whether the platform has one, a KompozR library installing its own backends: ACTION_SEND and ACTION_SEND_MULTIPLE through KompozR's file provider (read permission granted) and the chooser on Android, DataTransferManager's share sheet on Windows, NSSharingServicePicker on macOS; Linux has no common share sheet*

- Rust `kompoz::share` · Kotlin `dev.kompozr.share`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `ShareError`, `ShareItem`, `is_share_available`, `share`, `share_files`, `share_text`
- **Android:** Gradle module `:kompoz-share` (`android/`); namespace `dev.kompozr.share`; lowest SDK 29; compiled against SDK 36

### `trash`

#### kompoz-trash

*KompozR's trash: files moved to the system's trash, what it holds listed (where each was, when, its size), an item restored (another name asked for where its place is taken), deleted for good, the trash emptied, a KompozR library installing its own backends: the freedesktop.org Trash specification on Linux, the Recycle Bin (IFileOperation) on Windows, NSFileManager's trash on macOS, MediaStore's trash on Android*

- Rust `kompoz::trash` · Kotlin `dev.kompozr.trash`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `TrashError`, `TrashFeature`, `TrashItem`, `delete_permanently`, `empty_trash`, `is_trash_available`, `move_to_trash`, `restore_from_trash`, `restore_from_trash_to`, `trashed_items`
- **Public submodules:** `freedesktop` (`kompoz::trash::freedesktop`, `dev.kompozr.trash.freedesktop`; only where `target_os = "linux"`)
- **Android:** Gradle module `:kompoz-trash` (`android/`); namespace `dev.kompozr.trash`; lowest SDK 29; compiled against SDK 36

### `icon-theme`

- **Turns on:** `mime`

#### kompoz-icon-theme

*KompozR's icon themes: a named icon looked up in the desktop's icon theme at the size and scale wanted (the freedesktop.org Icon Theme specification: index.theme, Inherits, sizes, scales, Fixed, Scalable and Threshold directories, the hicolor fallback, cached), the current theme read from KDE's kdeglobals, GNOME's settings, XSETTINGS or GTK's settings.ini, and a file type's icon on every desktop (the MIME type's icon names on Linux, SHGetFileInfo on Windows, NSWorkspace on macOS), a KompozR library*

- Rust `kompoz::icon_theme` · Kotlin `dev.kompozr.icon.theme`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `IconImage`, `IconThemeFeature`, `IconThemeInfo`, `current_icon_theme`, `file_type_icon`, `installed_icon_themes`, `is_icon_theme_available`, `lookup_first_icon`, `lookup_icon`, `mime_type_icon`, `reload_icon_themes`
- **Public submodules:** `current` (`kompoz::icon_theme::current`, `dev.kompozr.icon.theme.current`; only where `target_os = "linux"`); `freedesktop` (`kompoz::icon_theme::freedesktop`, `dev.kompozr.icon.theme.freedesktop`; only where `any(target_os = "linux", test)`)

### `thumbnails`

#### kompoz-thumbnails

*KompozR's shared thumbnail cache: the freedesktop.org Thumbnail Managing Standard on Linux — a file's thumbnail found in ~/.cache/thumbnails (normal, large, x-large, xx-large; the MD5 of its URI; valid while its Thumb::URI, Thumb::MTime and Thumb::Size say so; a removable disk's shared .sh_thumbnails read too), the thumbnails other apps made read, one written as a PNG with its tEXt keys atomically and privately, a failure noted under fail/, the thumbnails of a file moved or deleted kept in step, a KompozR library*

- Rust `kompoz::thumbnails` · Kotlin `dev.kompozr.thumbnails`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `Thumbnail`, `ThumbnailDetails`, `ThumbnailError`, `ThumbnailImage`, `ThumbnailSize`, `delete_thumbnails`, `find_thumbnail`, `has_thumbnail_failed`, `is_thumbnail_cache_available`, `move_thumbnails`, `record_thumbnail_failure`, `save_thumbnail`
- **Public submodules:** `freedesktop` (`kompoz::thumbnails::freedesktop`, `dev.kompozr.thumbnails.freedesktop`)

### `privileged`

#### kompoz-privileged

*KompozR's privileged helper on Linux: one program the app's package installs run as the administrator through polkit's pkexec (the app's own polkit action asking the user in the desktop's prompt, its output given back), and polkit asked beforehand whether the user may (CheckAuthorization), with a query of whether this platform can; the action file made from the app's manifest (`linux.privileged_helpers`), a KompozR library*

- Rust `kompoz::privileged` · Kotlin `dev.kompozr.privileged`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `Authorization`, `HelperOutput`, `PrivilegedError`, `PrivilegedFeature`, `check_privileged_authorization`, `helper_action_id`, `helper_path`, `is_privileged_available`, `run_privileged`, `run_privileged_helper`
- **Public submodules:** `polkit` (`kompoz::privileged::polkit`, `dev.kompozr.privileged.polkit`; only where `target_os = "linux"`)

### `installer`

#### kompoz-installer

*KompozR's package installer on Android: an APK installed through the system's PackageInstaller session ("install unknown apps" asked for first where the app may not, the system's confirmation shown where it asks, its statuses as the install's states and errors), with a query of whether this platform can; shared by the updater (the app's own update) and kompoz-apk (any APK), a KompozR library*

- Rust `kompoz::installer` · Kotlin `dev.kompozr.installer`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `InstallError`, `InstallOptions`, `InstallState`, `can_request_package_installs`, `install_package`, `is_package_installer_available`
- **Public submodules:** `session` (`kompoz::installer::session`, `dev.kompozr.installer.session`)
- **Android:** Gradle module `:kompoz-installer` (`android/`); namespace `dev.kompozr.installer`; lowest SDK 29; compiled against SDK 36; permissions `REQUEST_INSTALL_PACKAGES`

### `apk`

#### kompoz-apk

*KompozR's APK files on Android: an APK's package name, label, version, SDK levels, permissions and icon read before it is installed (PackageManager's getPackageArchiveInfo), and with the feature `install` the APK installed (kompoz-installer's session), with a query of whether this platform can, a KompozR library*

- Rust `kompoz::apk` · Kotlin `dev.kompozr.apk`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `ApkError`, `ApkInfo`, `apk_info`, `is_apk_available`
- **Android:** Gradle module `:kompoz-apk` (`android/`); namespace `dev.kompozr.apk`; lowest SDK 29; compiled against SDK 36

### `content-picker`

#### kompoz-content-picker

*KompozR's content picker on Android: the app offered to other apps as a place to pick files from (their GET_CONTENT and OPEN_DOCUMENT requests: an activity of the library's in a process of its own), the request read (its MIME types, one file or several, local ones only), the files the user chose given back as content URIs readable by the asking app, or the request cancelled; with a query of whether this platform can, a KompozR library*

- Rust `kompoz::content_picker` · Kotlin `dev.kompozr.content.picker`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `ContentPickerError`, `ContentRequest`, `ContentRequestKind`, `cancel_content_request`, `content_request`, `finish_content_request`, `is_content_picker_available`
- **Android:** Gradle module `:kompoz-content-picker` (`android/`); namespace `dev.kompozr.content.picker`; lowest SDK 29; compiled against SDK 36

### `shortcuts`

- **Turns on:** `file-links`

#### kompoz-shortcuts

*KompozR's pinned shortcuts: a shortcut to one of the app's places (a deep link) put on the home screen or the desktop — Android's ShortcutManager.requestPinShortcut (the launcher asking the user), a desktop entry on the Linux desktop, a .lnk on the Windows desktop — and taken away again, with a query of whether this platform can, a KompozR library*

- Rust `kompoz::shortcuts` · Kotlin `dev.kompozr.shortcuts`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `ShortcutError`, `ShortcutInfo`, `is_request_pin_shortcut_supported`, `remove_shortcut`, `request_pin_shortcut`
- **Public submodules:** `desktop_entry` (`kompoz::shortcuts::desktop_entry`, `dev.kompozr.shortcuts.desktop_entry`)
- **Android:** Gradle module `:kompoz-shortcuts` (`android/`); namespace `dev.kompozr.shortcuts`; lowest SDK 29; compiled against SDK 36

### `file-manager-service`

#### kompoz-file-manager-service

*KompozR's file manager service: an app serving org.freedesktop.FileManager1 (ShowFolders, ShowItems, ShowItemProperties) so that it is the desktop's file manager — every app's "show in folder" opens it —, the requests heard on the UI thread, a KompozR library on the session bus of Linux's desktops*

- Rust `kompoz::file_manager_service` · Kotlin `dev.kompozr.file.manager.service`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `FileManagerRequest`, `FileManagerRequestKind`, `FileManagerServer`, `FileManagerService`, `FileManagerServiceError`, `is_file_manager_service_available`, `serve_file_manager`
- **Public submodules:** `linux` (`kompoz::file_manager_service::linux`, in Kotlin its names are the package's; only where `target_os = "linux"`)

### `terminal`

#### kompoz-terminal

*KompozR's "open terminal here": the user's terminal opened in a folder, and which one that is, a KompozR library installing its own backends: xdg-terminal-exec, $TERMINAL or the desktop's own (KDE's, GNOME's, COSMIC's, Xfce's …) on Linux, Windows Terminal or the console on Windows, Terminal.app on macOS*

- Rust `kompoz::terminal` · Kotlin `dev.kompozr.terminal`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `TerminalApp`, `TerminalError`, `default_terminal`, `is_terminal_available`, `open_terminal`
- **Public submodules:** `linux` (`kompoz::terminal::linux`, in Kotlin its names are the package's; only where `target_os = "linux"`)

### `wallpaper`

#### kompoz-wallpaper

*KompozR's "set as wallpaper": a picture made the desktop's wallpaper, the lock screen's or both, and which of those this system lets an app set, a KompozR library installing its own backends: the desktop portal, KDE Plasma, GNOME, Cinnamon, MATE and COSMIC on Linux, IDesktopWallpaper and the lock screen's personalization settings on Windows, NSWorkspace on macOS, WallpaperManager on Android*

- Rust `kompoz::wallpaper` · Kotlin `dev.kompozr.wallpaper`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `WallpaperError`, `WallpaperTarget`, `is_wallpaper_target_supported`, `set_wallpaper`
- **Public submodules:** `linux` (`kompoz::wallpaper::linux`, in Kotlin its names are the package's; only where `target_os = "linux"`)
- **Android:** Gradle module `:kompoz-wallpaper` (`android/`); namespace `dev.kompozr.wallpaper`; lowest SDK 29; compiled against SDK 36; permissions `SET_WALLPAPER`

### `wake-lock`

#### kompoz-wake-lock

*KompozR's wake lock: the device kept awake (not asleep, its screen free to turn off) while a long job runs, as Android's PARTIAL_WAKE_LOCK, released by its guard, a KompozR library installing its own backends: logind's or the desktop portal's inhibitor on Linux, a power request on Windows, an IOKit power assertion on macOS, PowerManager on Android*

- Rust `kompoz::wake_lock` · Kotlin `dev.kompozr.wake.lock`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `WakeLock`, `WakeLockError`, `acquire_wake_lock`, `is_wake_lock_available`
- **Public submodules:** `linux` (`kompoz::wake_lock::linux`, in Kotlin its names are the package's; only where `target_os = "linux"`)
- **Android:** Gradle module `:kompoz-wake-lock` (`android/`); namespace `dev.kompozr.wake.lock`; lowest SDK 29; compiled against SDK 36; permissions `WAKE_LOCK`

### `recent-files`

- **Turns on:** `mime`

#### kompoz-recent-files

*KompozR's recent files: a file noted in the system's list of recently used files, the list read (the latest first), a file taken out and the list cleared, with a query of what this platform can do, a KompozR library installing its own backends: freedesktop.org's recently-used.xbel on Linux (GTK's and KDE's, written as GLib does under a lock), SHAddToRecentDocs and the Recent folder on Windows, NSDocumentController's app list on macOS, the app's own list on Android*

- Rust `kompoz::recent_files` · Kotlin `dev.kompozr.recent.files`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `RecentApplication`, `RecentFile`, `RecentFileOptions`, `RecentFilesError`, `RecentFilesFeature`, `add_recent_file`, `add_recent_file_with`, `clear_recent_files`, `is_recent_files_available`, `recent_files`, `recently_used_xbel_path`, `remove_recent_file`

### `file-permissions`

#### kompoz-file-permissions

*KompozR's file permissions and owners: mode bits read and changed (octal or chmod's symbolic u+x,go-w), a folder's whole tree changed with its progress and a cancel, the owner and group read (their names too) and changed by id or by name, with a query of what this platform can do: Unix's modes and owners on Linux and macOS, the app's own storage on Android, the read-only attribute and the security descriptor's owner on Windows*

- Rust `kompoz::file_permissions` · Kotlin `dev.kompozr.file.permissions`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `Account`, `ChangeFailure`, `ChangeProgress`, `ChangeReport`, `FileOwner`, `FilePermissions`, `ModeEdit`, `PermissionChange`, `PermissionsError`, `PermissionsFeature`, `change_permissions`, `group_id`, `group_name`, `is_permissions_available`, `mode_to_string`, `owner_of`, `permissions_of`, `set_mode`, `set_owner`, `set_read_only`, `user_id`, `user_name`

### `file-links`

#### kompoz-file-links

*KompozR's file links: symbolic links made and read on every platform (Windows' without administrator rights where Developer Mode allows it, a clear error where it doesn't), Windows' folder junctions, and Windows' .lnk shortcuts made and read (target, arguments, working folder, icon, description), with a query of what this platform can make*

- Rust `kompoz::file_links` · Kotlin `dev.kompozr.file.links`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `LinkError`, `LinkFeature`, `LinkKind`, `Shortcut`, `ShortcutIcon`, `create_junction`, `create_shortcut`, `create_symbolic_link`, `is_link_available`, `link_kind`, `read_link`, `read_shortcut`

### `broadcast`

- **Turns on:** `intent`
- **Guide:** [10. Platform services: Answering a broadcast while on screen](guide/en/10-platform-services.md#answering-a-broadcast-while-on-screen)

#### kompoz-broadcast

*Android's broadcast receivers (BroadcastReceiver, IntentFilter, Intent, ContextCompat.registerReceiver, an ordered broadcast's result) for KompozR apps, a KompozR library installing its own backend: Context.registerReceiver on Android, its receiver answering synchronously from the app's state on the UI thread; nothing is delivered on the desktops and the web*

- Rust `kompoz::broadcast` · Kotlin `dev.kompozr.broadcast`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `BroadcastReceiver`, `BroadcastReceiverCallbacks`, `ContextCompat`, `ContextReceivers`, `Handler`, `Looper`
- **Android:** Gradle module `:kompoz-broadcast` (`android/`); namespace `dev.kompozr.broadcast`; lowest SDK 29; compiled against SDK 36; permissions `${applicationId}.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION`

### `intent`

#### kompoz-intent

*Android's Intent, ComponentName and IntentFilter for KompozR apps, and another app's activity started by an intent or resolved without starting it (Context.startActivity, PackageManager.resolveActivity and queryIntentActivities), a KompozR library installing its own backend on Android; the desktops and the web say they have none*

- Rust `kompoz::intent` · Kotlin `dev.kompozr.intent`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `ComponentName`, `ContextActivities`, `Intent`, `IntentFilter`, `IntentResolution`, `ResolvedActivity`, `StartActivityResult`, `is_start_activity_available`, `query_intent_activities`, `resolve_activity`, `start_activity`
- **Android:** Gradle module `:kompoz-intent` (`android/`); namespace `dev.kompozr.intent`; lowest SDK 29; compiled against SDK 36

### `authentication`

- **Guide:** [10. Platform services: The authentication prompt and secure windows](guide/en/10-platform-services.md#the-authentication-prompt-and-secure-windows)

#### kompoz-authentication

*KompozR's authentication prompt (Authenticator, LocalAuthenticator: the user asked to prove it is them by the system's own dialog), a KompozR library installing its own backends: polkit on Linux, Windows Hello on Windows, LocalAuthentication on macOS, BiometricPrompt on Android*

- Rust `kompoz::authentication` (also `kompoz::ui::authentication`) · Kotlin `dev.kompozr.authentication`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `AllowedAuthenticators`, `AuthenticationAvailability`, `AuthenticationFailure`, `AuthenticationRequest`, `AuthenticationResult`, `AuthenticationResultFailed`, `Authenticator`, `LocalAuthenticator`
- **Public submodules:** `linux` (`kompoz::authentication::linux`, `dev.kompozr.authentication.linux`; only where `target_os = "linux"`)
- **Android:** Gradle module `:kompoz-authentication` (`android/`); namespace `dev.kompozr.authentication`; lowest SDK 29; compiled against SDK 36; permissions `USE_BIOMETRIC`

### `haptics`

- **Guide:** [10. Platform services: Haptics](guide/en/10-platform-services.md#haptics)

#### kompoz-haptics

*KompozR's haptics engine (HapticEngine, LocalHapticEngine: ready-made effects and patterns of taps and vibrations, as Core Haptics has them), a KompozR library installing its own backends: Android's vibrator, the web's Vibration API, feedbackd on Linux, a Force Touch trackpad on macOS*

- Rust `kompoz::haptics` (also `kompoz::ui::haptics`) · Kotlin `dev.kompozr.haptics`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `HapticCapabilities`, `HapticContinuous`, `HapticCurvePoint`, `HapticEffect`, `HapticEngine`, `HapticEvent`, `HapticParameter`, `HapticParameterCurve`, `HapticPattern`, `HapticPatternError`, `HapticPlayer`, `HapticPrimitive`, `HapticTransient`, `LocalHapticEngine`, `remember_haptic_player`
- **Public submodules:** `linux` (`kompoz::haptics::linux`, `dev.kompozr.haptics.linux`; only where `target_os = "linux"`)
- **Android:** Gradle module `:kompoz-haptics` (`android/`); namespace `dev.kompozr.haptics`; lowest SDK 29; compiled against SDK 36; permissions `VIBRATE`
- **Web:** its JavaScript module `src/web/haptics.js`

### `audio`

#### kompoz-audio

*KompozR's sound output (Android's AudioTrack in streaming mode, AudioFormat, AudioAttributes: PCM played as it is written, from any thread; AudioManager's output devices, their changes and Android 14's mixer attributes for hi-res and bit-perfect output), a KompozR library with each platform's output and devices: PulseAudio or PipeWire through libpulse (loaded at run time) on Linux, WASAPI on Windows, Core Audio on macOS, AAudio on Android, an AudioContext on the web, a recorder headless*

- Rust `kompoz::audio` · Kotlin `dev.kompozr.audio`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `AudioAttributes`, `AudioAttributesBuilder`, `AudioData`, `AudioDeviceCallback`, `AudioDeviceCallbackImpl`, `AudioDeviceInfo`, `AudioFormat`, `AudioFormatBuilder`, `AudioManager`, `AudioMixerAttributes`, `AudioMixerAttributesBuilder`, `AudioOutputFeature`, `AudioTimestamp`, `AudioTrack`, `AudioTrackBuilder`, `AudioTrackError`, `LocalAudioManager`, `remember_audio_output_devices`
- **Public submodules:** `device` (`kompoz::audio::device`, in Kotlin its names are the package's)
- **Android:** Gradle module `:kompoz-audio` (`android/`); namespace `dev.kompozr.audio`; lowest SDK 29; compiled against SDK 36
- **Web:** its JavaScript module `src/device/web/audio.js`
- **System libraries:**
  - libpulse (Linux; optional): PulseAudio's client library, the sound server's (PulseAudio, or PipeWire's pulse server): without it, or without a server, no AudioTrack can be made there

### `camera`

- **Guide:** [10. Platform services: QR codes and the camera](guide/en/10-platform-services.md#qr-codes-and-the-camera)

#### kompoz-camera

*KompozR's cameras (Camera, LocalCamera: frames for the app's own use, the permission to use them), a KompozR library installing its own backends: Camera2 on Android, V4L2 on Linux, Media Foundation on Windows, AVFoundation on macOS*

- Rust `kompoz::camera` (also `kompoz::ui::camera`) · Kotlin `dev.kompozr.camera`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Android:** Gradle module `:kompoz-camera` (`android/`); namespace `dev.kompozr.camera`; lowest SDK 29; compiled against SDK 36; permissions `CAMERA`

### `single-instance`

- **Guide:** [10. Platform services: A single instance](guide/en/10-platform-services.md#a-single-instance)

#### kompoz-single-instance

*How a KompozR app's launches find each other (App::single_instance's claim), a KompozR library: the session bus or an abstract socket on Linux, a Unix socket on macOS, a named mutex and pipe on Windows*

- Rust `kompoz::single_instance` · Kotlin `dev.kompozr.single.instance`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `linux` (`kompoz::single_instance::linux`, `dev.kompozr.single.instance.linux`; only where `target_os = "linux"`)

### `notifications`

- **Guide:** [10. Platform services: The app's notifications and long jobs](guide/en/10-platform-services.md#the-apps-notifications-and-long-jobs)

#### kompoz-notifications

*KompozR's notifications (NotificationManager, LocalNotificationManager: the app's own notifications, their channels, buttons and progress, and long jobs with Android's foreground service), a KompozR library installing its own backends: the desktop's notification server or the portal on Linux, toasts on Windows, the Notification Center on macOS, NotificationManager on Android, the Notification API on the web*

- Rust `kompoz::notifications` (also `kompoz::ui::notifications`) · Kotlin `dev.kompozr.notifications`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `ForegroundJob`, `ForegroundJobScope`, `ForegroundJobState`, `ForegroundServiceType`, `LocalNotificationManager`, `Notification`, `NotificationAction`, `NotificationActionEvent`, `NotificationActionHandler`, `NotificationChannel`, `NotificationImportance`, `NotificationManager`, `NotificationProgress`, `NotificationType`, `remember_notification`
- **Public submodules:** `linux` (`kompoz::notifications::linux`, `dev.kompozr.notifications.linux`; only where `target_os = "linux"`); `macos_center` (`kompoz::notifications::macos_center`, `dev.kompozr.notifications.macos_center`; only where `target_os = "macos"`)
- **Android:** Gradle module `:kompoz-notifications` (`android/`); namespace `dev.kompozr.notifications`; lowest SDK 29; compiled against SDK 36; permissions `POST_NOTIFICATIONS`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC`
- **Web:** its JavaScript module `src/web/notifications.js`

### `tray`

- **Turns on:** `notifications`
- **Guide:** [10. Platform services: Windows, the tray and notifications](guide/en/10-platform-services.md#windows-the-tray-and-notifications)

#### kompoz-tray

*KompozR's tray icons (Compose Desktop's Tray, TrayState, rememberTrayState, isTraySupported: an icon in the system tray, its menu, its notifications), a KompozR library installing its own backends: a StatusNotifierItem on Linux, the notification area on Windows, an NSStatusItem on macOS*

- Rust `kompoz::tray` (also `kompoz::ui::window::tray`) · Kotlin `dev.kompozr.tray`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** these names: `Tray`, `TrayAction`, `TrayState`, `is_tray_supported`, `remember_tray_state`
- **Public submodules:** `linux` (`kompoz::tray::linux`, `dev.kompozr.tray.linux`; only where `target_os = "linux"`)

### `wallpaper-color-scheme`

#### kompoz-wallpaper-color-scheme

*The wallpaper's own colors as Material palettes (what Material 3's wallpaper color schemes read), a KompozR library installing its own backends: Android's WallpaperManager, the Linux desktops' wallpaper (KDE Plasma, GNOME, Cinnamon, MATE, Xfce, Yurt) and Windows' (each monitor's), followed as they change*

- Rust `kompoz::wallpaper_color_scheme` · Kotlin `dev.kompozr.wallpaper.color.scheme`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `linux` (`kompoz::wallpaper_color_scheme::linux`, `dev.kompozr.wallpaper.color.scheme.linux`; only where `target_os = "linux"`); `palette` (`kompoz::wallpaper_color_scheme::palette`, `dev.kompozr.wallpaper.color.scheme.palette`)
- **Android:** Gradle module `:kompoz-wallpaper-color-scheme` (`android/`); namespace `dev.kompozr.wallpaper.color.scheme`; lowest SDK 29; compiled against SDK 36

### `pip`

#### kompoz-pip

*The activity's picture-in-picture (Android's API: enter_picture_in_picture_mode, its parameters and actions) on every platform, a KompozR library installing its own backends: Android's system window, the desktops' window made small in a corner of the screen (Windows, macOS, X11, Wayland) with KompozR's controls over the content, the browser's Document Picture-in-Picture*

- Rust `kompoz::pip` · Kotlin `dev.kompozr.pip`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Public submodules:** `encoding` (`kompoz::pip::encoding`, `dev.kompozr.pip.encoding`)
- **Android:** Gradle module `:kompoz-pip` (`android/`); namespace `dev.kompozr.pip`; lowest SDK 29; compiled against SDK 36
- **Web:** its JavaScript module `src/web/pip.js`

### `gles`

- **Guide:** [10. Platform services: OpenGL ES 3 and WebGL 2 for old hardware](guide/en/10-platform-services.md#opengl-es-3-and-webgl-2-for-old-hardware)

#### kompoz-gpu-gles

*KompozR's OpenGL ES 3 / WebGL 2 GPU backend, a KompozR library for old and limited hardware: OpenGL ES 3.0 through EGL on Linux and Android, WebGL 2 on the web, drawing what the core's Vulkan, Metal and WebGPU backends draw with the same shaders (their GLSL ES), chosen by the app or after the platform's own backends*

- Rust `kompoz::gles`
- **In `kompoz::prelude`:** none of its names (named by their paths)
- **Web:** its JavaScript module `src/web/webgl.js`
- **System libraries:**
  - OpenGL ES (Linux, Android; required): OpenGL ES 3.0 through EGL

### `window-frame`

- **Guide:** [10. Platform services: The desktop's own frame: Yurt](guide/en/10-platform-services.md#the-desktops-own-frame-yurt)

#### kompoz-window-frame

*A window's own frame where the desktop asks apps for one (`Window(ownFrame = true)`, the Yurt desktop's): KompozR's title bar above the content or `WindowTitleBar` placed by it (part of the window's glass, Minimize, Maximize and Close), the window's edge, a KompozR library giving the core its drawing*

- Rust `kompoz::window_frame` · Kotlin `dev.kompozr.window.frame`
- **Counterpart:** none, KompozR's own
- **In `kompoz::prelude`:** its prelude, `kompoz_window_frame::prelude`

## The crates under them

KompozR's crates the core and the libraries build on, which an app doesn't name itself:

- `kompoz-alac`: KompozR's own pure-Rust ALAC (Apple Lossless) decoder: 16, 20, 24 and 32 bits, 1 to 8 channels in WAVE's order, every element, predictor and escape the format has, bit-exact with ffmpeg's, from MP4's, CAF's and Matroska's magic cookies
- `kompoz-ape`: KompozR's own pure-Rust Monkey's Audio (APE) decoder: file versions 3.95 to 3.99 (3950 to 3990, the one every Monkey's Audio since 3.99 writes), every compression level from fast to insane, 8, 16 and 24 bits, mono and stereo, each frame's CRC checked; bit-exact
- `kompoz-api-index`: KompozR's per-library API index: the format of the index fragment each library ships (kompoz-index/), how the macros and the Kotlin front end find the fragments of the crates a crate depends on; and the versions each package declares (the core it works with), the tested version set and the compatibility matrix (`compat`); and the one model and parser of the files of KompozR other programs read: the umbrella's table of libraries (`libraries`), the crates of an app's build (`linked`), the prebuilt Android bridges' index (`bridges`), each with its format's version (`format`); and the readers KompozR's programs share: JSON (`json`), XML (`xml`), and with the `archives` feature PNG pictures (`png`; zip archives are kompoz-archive's, its `jar` deprecated)
- `kompoz-av1`: KompozR's AV1 software decoder: a port of rav1d (itself a Rust port of dav1d) kept and maintained in KompozR, with a Rust API whose frames are planar YUV for the GPU
- `kompoz-cpus`: KompozR's count of the cores a process may run on: all of them, and the fast ones of a big.LITTLE / hybrid CPU (Linux and Android sysfs, Apple's performance levels, Windows' efficiency classes), for the threads of work that waits on itself, such as a video decoder's
- `kompoz-crypto`: KompozR's own cryptography, with no dependency: SHA-256 and SHA-512 (FIPS 180-4), Ed25519 (RFC 8032) with strict verification, and OpenBSD signify's key and signature formats, what an app's updater checks its releases with; SHA-1 and MD5 for the protocols that name them (the WebSocket handshake, HTTP Digest); with the `sign` feature, signing and key generation in constant time
- `kompoz-dsd`: KompozR's own pure-Rust DSD to PCM conversion: DSD64 to DSD512 (of 44.1 and 48 kHz) decimated to 176.4 / 192 kHz or 88.2 / 96 kHz by a linear-phase multistage FIR filter (Kaiser-windowed, flat to 40 or 30 kHz, 120 dB down wherever anything would fold into what is kept)
- `kompoz-flac`: KompozR's own pure-Rust FLAC decoder (RFC 9639): every subframe type, channel assignment, block size, sample rate and 4 to 32 bits per sample, bit-exact with libFLAC, plus the metadata of native, Ogg, Matroska and MP4 FLAC
- `kompoz-kotlin`: KompozR's Kotlin front end: Kotlin's syntax read into a syntax tree and turned into the Rust that #[kompozable] takes (what kompoz! and kompoz_file! expand to)
- `kompoz-mp3`: KompozR's own pure-Rust MPEG audio decoder: MPEG-1, MPEG-2 and MPEG-2.5 Layer I, II and III (MP3), with the Xing/LAME and VBRI headers' duration, seek table and gapless delays
- `kompoz-net`: KompozR's core HTTP layer and WebSockets over each platform's own client — libcurl (Linux), WinHTTP (Windows), NSURLSession (macOS), Cronet's HttpEngine or HttpURLConnection and an SSLSocket (Android: KompozHttp, and kompoz-net-websocket's KompozWebSocket) —, redirects by KompozR's own rules, RFC 6455's framing where a platform has none, and the image loader's client: built only into an app that fetches (kompoz-http, network images, the media libraries)
- `kompoz-net-websocket`: The Kotlin half of KompozR's core WebSockets on Android (KompozWebSocket, an SSLSocket): kompoz-net's `websocket` feature brings it, so that an app that fetches without WebSockets ships none of it; no Rust of its own
- `kompoz-opus`: KompozR's own pure-Rust Opus decoder (RFC 6716 with RFC 8251): SILK, CELT and hybrid frames, mode transitions, in-band FEC, packet-loss concealment and the multistream layer of Ogg/Matroska/MP4 Opus streams, at 48 kHz
- `kompoz-platform-sys`: KompozR's platform internals shared by the core platform and the KompozR libraries that carry their own platform backends: the libraries' link-time registry (what a library's installers are, gathered by the linker), the log and the app's identity, files and directories, the image loader's HTTP client (kompoz-net's where the app has it), and per system the kernel's and C library's facilities and dlopen (Linux, Android), KompozR's own D-Bus client (Linux), Win32 helpers (Windows), the catch of Objective-C exceptions (macOS), JNI, the NDK's log and the process's VM (Android)
- `kompoz-test-runner`: KompozR's runner of `harness = false` test programs: the tests one after the other on the thread it is called on, those the arguments name, each under a deadline — a test still running past it ends the program with its name, its last step and every thread's stack
- `kompoz-theora`: KompozR's own Theora video decoder in safe Rust (written from the Theora I specification): the three headers, intra and inter frames, 4:2:0 / 4:2:2 / 4:4:4, the loop filter, picture regions; planar YUV frames for the video renderer's planes path, and a minimal Ogg reader
- `kompoz-thread`: KompozR's decoders' threads: std's, and on the web's threaded module (wasm32 with shared memory) threads of workers the page started, behind the same API
- `kompoz-vorbis`: KompozR's own Vorbis I audio decoder in safe Rust (written from the Vorbis I specification): the three headers, every codebook lookup type, floors 0 and 1, residues 0, 1 and 2, coupling, both block sizes and a fast inverse MDCT; interleaved f32 samples in WAVE channel order
- `kompoz-vpx`: KompozR's own pure-Rust software decoders for VP8 (RFC 6386) and VP9 (profiles 0-3): planar YUV frames a GPU video frame takes as they are
- `kompoz-wavpack`: KompozR's own pure-Rust WavPack decoder (WavPack 4 and 5 streams): lossless and hybrid (lossy) blocks, every decorrelation term, joint and false stereo, 8 to 32-bit integers and 32-bit floats, multichannel and any sample rate, each block's checksums checked, bit-exact with libwavpack
- `kompoz-web`: KompozR's JavaScript glue on the web: the page's objects as handles, strings and bytes through the wasm memory, the loader every web part's imports join (the WebGPU device's, the web platform's)
