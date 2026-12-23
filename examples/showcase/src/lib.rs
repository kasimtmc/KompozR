//! KompozR's showcase: every component KompozR has, in an app as Compose apps are written — its shell (main.kr: the
//! window's menu bar, the drawer, the navigation suite, the app bar that scrolls away, the snackbars, the NavHost of
//! its screens), the home screen (home/), the list with its item screen and their ViewModel (list/), the components
//! screen in groups (components/: state, layout, scrolling, graphics, drawing, input, text, platform, the libraries
//! KompozR brings with their Compose originals' APIs, charts), the Material screen (material/) and the places screen
//! (places/) — in Kotlin's syntax: `.kr` files read by `kompoz_file!`, a module each.
//!
//! Rust here: `onAndroid`, `clipExtension()` (the bundled clips' container on this platform), the program's title and window size, the window's and the phone's entries
//! ([`ShowcaseWindow`], [`ShowcaseOnPhone`]), the media engine's check ([`media_check`]), and what Kotlin's syntax
//! doesn't translate yet (each says why).

#![allow(non_snake_case, non_upper_case_globals)]
// (the showcase shows Compose's components as Compose apps write them, deprecated overloads too — the value-based
// text fields, value sliders, the older list item, rememberModalBottomSheetState: their uses warn since
// `#[deprecated]` reaches callers)
#![allow(deprecated)]

use kompoz::foundation::interaction::{
    DragInteraction, FocusInteraction, HoverInteraction, InteractionSource, PressInteraction,
};
pub mod media_check;
pub mod shots;

// The showcase's images and vectors (kompozResources/), as Compose Multiplatform's `Res`.
kompoz::prelude::kompoz_resources!();

use kompoz::graphics::Color;
use kompoz::graphics::vector::ImageVector;

// Each `.kr` file in a module of its own, as Kotlin scopes a file's private declarations to it; what they declare
// otherwise is the crate's, seen from every file (Kotlin's package).
mod common {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/common.kr");
}
mod main {
    use super::*;
    use kompoz::prelude::*;
    use kompoz::ui::input::NestedScrollConnection;
    use kompoz::ui::strings::{LocalStrings, Strings};
    kompoz::kompoz_file!("src/main.kr");
}
mod material {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/material/material.kr");
}
mod sections {
    use super::*;
    use kompoz::foundation::indication::{Indication, IndicationNodeFactory};
    use kompoz::prelude::*;
    use kompoz::ui::draw::{ContentDrawScope, DrawModifierNode};
    use kompoz::ui::focus::FocusDirection;
    use kompoz::ui::focus::FocusRequester;
    use kompoz::ui::modifier::CompositionLocalConsumerModifierNode;
    use kompoz::ui::platform::FrameRateCategory;
    use kompoz::ui::semantics::CustomAccessibilityAction;
    use kompoz::ui::semantics::LiveRegionMode;
    use kompoz::ui::window::PopupPositionProvider;
    use kompoz::ui::{ModifierNode, ModifierNodeBase, ModifierNodeImpl};
    kompoz::kompoz_file!("src/material/sections.kr");
}
mod text_fields {
    use super::*;
    use kompoz::foundation::text::selection::TextSelectionColors;
    use kompoz::prelude::*;
    use kompoz::text::intl::Locale;
    use kompoz::ui::focus::FocusRequester;
    kompoz::kompoz_file!("src/material/text_fields.kr");
}
mod controls {
    use super::*;
    use kompoz::prelude::*;
    use kompoz::ui::semantics::ToggleableState;
    kompoz::kompoz_file!("src/material/controls.kr");
}
mod containers {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/material/containers.kr");
}
mod navigation {
    use super::*;
    use kompoz::prelude::*;
    use kompoz::ui::back::BackHandler;
    use kompoz::ui::input::NestedScrollConnection;
    kompoz::kompoz_file!("src/material/navigation.kr");
}
mod places {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/places/places.kr");
}
mod home {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/home/home.kr");
}
mod list {
    use super::*;
    use kompoz::prelude::*;
    use kompoz::ui::media_query::*;
    use kompoz::ui::platform::HapticFeedbackType;
    kompoz::kompoz_file!("src/list/list.kr");
}
mod components {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/components/components.kr");
}
mod charts {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/components/charts.kr");
}
// (stage 19: the app's notifications and long jobs)
mod notifications {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/components/notifications.kr");
}
// (stage 19: how a mouse scrolls, by the wheel or by a drag)
mod mouse_scroll {
    use super::*;
    use kompoz::prelude::*;
    use kompoz::ui::window::Dialog;
    kompoz::kompoz_file!("src/components/mouse_scroll.kr");
}
// (stage 19: the run-time permissions, all files access and the storage volumes)
mod storage {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/components/storage.kr");
}
// (stage 19 WP-N: smooth scaling)
mod scaling {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/components/scaling.kr");
}
// (stage 19: the desktop's services from content: a folder watched, the user's folders, a file shown in its folder,
// a link opened with its answer, the window full screen)
mod desktop_services {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/components/desktop_services.kr");
}
mod libraries {
    use super::*;
    use kompoz::prelude::*;
    use kompoz::ui::focus::FocusRequester;
    use kompoz::ui::window::{Dialog, DialogProperties};
    kompoz::kompoz_file!("src/components/libraries.kr");
}
mod media {
    use super::*;
    // (stage 17 V6a: the adaptive streams' row shows where the platform has an engine to play them)
    use kompoz::media_engine::has_playback_engine;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/components/media.kr");
}
// (stage 19: mpv in the window)
mod mpv {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/components/mpv.kr");
}
// (stage 19: KompozR's own motion components, dev.kompozr.motion)
mod motion {
    use super::*;
    use kompoz::prelude::*;
    kompoz::kompoz_file!("src/components/motion.kr");
}
mod state {
    use super::*;
    use kompoz::prelude::*;
    use kompoz::ui::autofill::LocalAutofillManager;
    use kompoz::ui::platform::HapticFeedbackType;
    use kompoz::ui::semantics::ContentType;
    kompoz::kompoz_file!("src/components/state.kr");
}
mod layout {
    use super::*;
    use kompoz::prelude::*;
    use kompoz::ui::text::remember_text_measurer;
    kompoz::kompoz_file!("src/components/layout.kr");
}
mod text {
    use super::*;
    use kompoz::foundation::text::InlineTextContent;
    use kompoz::prelude::*;
    use kompoz::text::{Placeholder, PlaceholderVerticalAlign};
    use kompoz::ui::text::remember_text_measurer;
    kompoz::kompoz_file!("src/components/text.kr");
}
mod drawing {
    use super::*;
    use kompoz::prelude::*;
    use kompoz::ui::draw::{PointMode, remember_graphics_layer};
    use kompoz::ui::platform::PointerIcon;
    use kompoz::ui::text::remember_text_measurer;
    kompoz::kompoz_file!("src/components/drawing.kr");
}
mod graphics {
    use super::*;
    use kompoz::animation_graphics::{animated_vector_resource, remember_animated_vector_painter};
    use kompoz::graphics::colorspace::ColorSpaces;
    use kompoz::prelude::*;
    use kompoz::ui::draw::vector::RenderVectorGroup;
    use kompoz::ui::draw::{BlurType, BlurredEdgeTreatment};
    use kompoz::ui::graphics_context::ClipOp;
    use kompoz::ui::layout::CompositingStrategy;
    kompoz::kompoz_file!("src/components/graphics.kr");
}
mod scroll {
    use super::*;
    use kompoz::foundation::gestures::BringIntoViewSpec;
    use kompoz::foundation::relocation::BringIntoViewRequester;
    use kompoz::prelude::*;
    use kompoz::ui::back::SwipeEdge;
    use kompoz::ui::input::{PointerEvent, PointerEventPass, PointerEventType, PointerInputChange};
    use kompoz::ui::platform::no_system_insets;
    use kompoz::ui::text::remember_text_measurer;
    kompoz::kompoz_file!("src/components/scroll.kr");
}
mod input {
    use super::*;
    use kompoz::prelude::*;
    use kompoz::ui::draganddrop::{DragAndDropEvent, DragAndDropTarget};
    use kompoz::ui::draw::{ContentDrawScope, DrawModifierNode};
    use kompoz::ui::input::{PointerButton, PointerEventType, PointerKeyboardModifiers};
    use kompoz::ui::platform::{TextToolbar, TextToolbarStatus};
    use kompoz::ui::window::{Popup, PopupPositionProvider, PopupProperties};
    use std::any::Any;
    use std::rc::Rc;
    kompoz::kompoz_file!("src/components/input.kr");
}
pub use charts::*;
pub use common::*;
pub use components::*;
pub use containers::*;
pub use controls::*;
pub use desktop_services::*;
pub use drawing::*;
pub use graphics::*;
pub use home::*;
pub use input::*;
pub use layout::*;
pub use libraries::*;
pub use list::*;
pub use main::*;
pub use material::*;
pub use media::*;
pub use motion::*;
pub use mouse_scroll::*;
pub use mpv::*;
pub use navigation::*;
pub use notifications::*;
pub use places::*;
pub use scaling::*;
pub use scroll::*;
pub use sections::*;
pub use state::*;
pub use storage::*;
pub use text::*;
pub use text_fields::*;

/// The images section's Painter of its own (an `object : Painter()`): four rings in the wheel's
/// colors, 56 × 56 px by itself. Rust: Compose's `override fun DrawScope.onDraw()` has no alpha and color filter, which
/// KompozR's `Painter::on_draw` is given.
#[derive(Clone, Default)]
pub struct RingsPainter {}

#[allow(non_snake_case)]
pub fn RingsPainter() -> RingsPainter {
    RingsPainter {}
}

impl kompoz::ui::draw::Painter for RingsPainter {
    fn intrinsic_size(&self) -> kompoz::graphics::Size {
        kompoz::graphics::Size::new(56.0, 56.0)
    }
    fn on_draw(
        &self,
        scope: &mut kompoz::ui::draw::DrawScope<'_>,
        _alpha: f32,
        _color_filter: Option<&kompoz::graphics::ColorFilter>,
    ) {
        let size = scope.size();
        for i in 0..4 {
            scope.draw_circle_with(
                hue_color(i * 5),
                size.width / 2.0 - i as f32 * 7.0,
                kompoz::graphics::Offset::new(size.width / 2.0, size.height / 2.0),
                1.0,
                kompoz::ui::draw::Fill,
                None,
                kompoz::ui::draw::DefaultBlendMode,
            );
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// A VectorConfig that turns a group (`Turn`): its rotation `degrees`, every other value the
/// group's own.
pub struct Turn {
    pub degrees: f32,
}

impl kompoz::ui::draw::vector::VectorConfig for Turn {
    fn get_float(&self, property: kompoz::ui::draw::vector::VectorProperty, default_value: f32) -> f32 {
        if property == kompoz::ui::draw::vector::VectorProperty::Rotation { self.degrees } else { default_value }
    }
}

/// The configs RenderVectorGroup draws the ball's stripes with: "çizgiler" turned to `degrees`. Rust: Kotlin's
/// `mapOf("çizgiler" to Turn(…))` isn't the `HashMap<String, Rc<dyn VectorConfig>>` RenderVectorGroup takes.
pub fn turn_configs(
    degrees: f32,
) -> std::collections::HashMap<String, std::rc::Rc<dyn kompoz::ui::draw::vector::VectorConfig>> {
    let turn: std::rc::Rc<dyn kompoz::ui::draw::vector::VectorConfig> = std::rc::Rc::new(Turn { degrees });
    std::collections::HashMap::from([("çizgiler".to_string(), turn)])
}

/// The overscroll section's effect of its own (Compose's OffsetOverscrollEffect sample:
/// OffsetOverscroll): past an end the content follows the finger a tenth of the way, and springs back once let go
/// (sideways). Rust: Kotlin's `override suspend fun applyToFling(velocity, performFling: suspend (Velocity) ->
/// Velocity)` doesn't translate.
pub struct OffsetOverscroll {
    scope: kompoz::coroutines::CoroutineScope,
    offset: kompoz::animation::Animatable<f32, kompoz::animation::AnimationVector1D>,
}

impl PartialEq for OffsetOverscroll {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

/// An [`OffsetOverscroll`] whose snaps run in `scope`.
pub fn offset_overscroll(
    scope: kompoz::coroutines::CoroutineScope,
) -> std::rc::Rc<dyn kompoz::foundation::overscroll::OverscrollEffect> {
    std::rc::Rc::new(OffsetOverscroll { scope, offset: kompoz::animation::Animatable(0.0_f32) })
}

impl OffsetOverscroll {
    fn snap(&self, to: f32) {
        let offset = self.offset.clone();
        self.scope.launch(async move { offset.snap_to(to).await });
    }
}

impl kompoz::foundation::overscroll::OverscrollEffect for OffsetOverscroll {
    fn apply_to_scroll(
        &self,
        delta: kompoz::graphics::Offset,
        source: kompoz::ui::input::NestedScrollSource,
        perform_scroll: &dyn Fn(kompoz::graphics::Offset) -> kompoz::graphics::Offset,
    ) -> kompoz::graphics::Offset {
        // The finger takes the offset back first.
        let current = self.offset.peek();
        let mut pre = 0.0;
        if current.abs() > 0.5 && (delta.x > 0.0) != (current > 0.0) {
            let next = current + delta.x;
            let crosses = (next > 0.0) != (current > 0.0);
            pre = if crosses { -current } else { delta.x };
            self.snap(if crosses { 0.0 } else { next });
        }
        let used = perform_scroll(kompoz::graphics::Offset::new(delta.x - pre, delta.y));
        let left = delta.x - pre - used.x;
        if left.abs() > 0.5 && source == kompoz::ui::input::NestedScrollSource::UserInput {
            self.snap(current + pre + left * 0.1);
        }
        kompoz::graphics::Offset::new(pre + used.x, used.y)
    }

    fn apply_to_fling(
        &self,
        velocity: kompoz::ui::unit::Velocity,
        perform_fling: kompoz::foundation::overscroll::PerformFling,
    ) -> kompoz::foundation::gestures::LocalFuture<'_, ()> {
        let offset = self.offset.clone();
        Box::pin(async move {
            let used = perform_fling(velocity).await;
            let spec = std::sync::Arc::new(kompoz::animation::SpringSpec::new(0.5, 400.0, None));
            kompoz::runtime::named_args!(offset.animate_to(
                0.0,
                animation_spec = spec,
                initial_velocity = (velocity.x - used.x) * 0.1
            ))
            .await;
        })
    }

    fn is_in_progress(&self) -> bool {
        self.offset.value() != 0.0
    }

    fn node(&self) -> kompoz::ui::modifier::DelegatableNode {
        kompoz::ui::modifier::DelegatableNode::new(OffsetOverscrollNode(self.offset.clone()))
    }
}

/// What [`OffsetOverscroll`] draws: its content moved by the offset.
struct OffsetOverscrollNode(kompoz::animation::Animatable<f32, kompoz::animation::AnimationVector1D>);

impl kompoz::ui::ModifierNode for OffsetOverscrollNode {
    kompoz::ui::node_capabilities!(draw);
}

impl kompoz::ui::draw::DrawModifierNode for OffsetOverscrollNode {
    fn draw(&mut self, scope: &mut kompoz::ui::draw::ContentDrawScope) {
        let left = self.0.value();
        scope.translate_with(left, 0.0, |s| s.draw_content());
    }
}

/// A VelocityTracker shared by whoever holds it (Kotlin's object: the fling section's drag callbacks each add to
/// the one tracker). Rust: KompozR's VelocityTracker is a value whose methods take `&mut self`, which a lambda's
/// captured copy can't call.
#[derive(Clone, Default)]
pub struct SharedVelocityTracker {
    tracker: std::rc::Rc<std::cell::RefCell<kompoz::ui::input::VelocityTracker>>,
}

#[allow(non_snake_case)]
pub fn SharedVelocityTracker() -> SharedVelocityTracker {
    SharedVelocityTracker::default()
}

impl SharedVelocityTracker {
    pub fn add_position(&self, time_millis: i64, position: kompoz::graphics::Offset) {
        self.tracker.borrow_mut().add_position(time_millis, position);
    }
    pub fn reset_tracking(&self) {
        self.tracker.borrow_mut().reset_tracking();
    }
    pub fn calculate_velocity(&self) -> kompoz::ui::unit::Velocity {
        self.tracker.borrow().calculate_velocity()
    }
}

/// Where the app runs, for what differs (a phone has no hardware keyboard, nor a mouse to right-click with).
pub const on_android: bool = cfg!(target_os = "android");

/// Whether the app runs on Windows' or macOS's own media engine, which play the bundled media's MP4 copies: not
/// headless (`KOMPOZ_HEADLESS=1`), whose engine is KompozR's own on every machine — it plays the VP8/Vorbis ones and
/// not H.264 or AAC, and the headless pictures are the same everywhere.
fn plays_mp4() -> bool {
    cfg!(any(windows, target_os = "macos")) && !kompoz::platform::headless::headless_requested()
}

/// The bundled clips' container where the app runs (files/video/ornek-*.{mkv,mp4}): Windows' Media Foundation (without
/// the Web Media Extensions) can't decode VP8/Vorbis and macOS's AVFoundation can't open Matroska, so they play the
/// H.264/AAC MP4 copies; Linux's GStreamer (base and good plugins alone have no H.264), Android, the browsers and the
/// headless platform play the VP8/Vorbis Matroska ones.
pub fn clip_extension() -> &'static str {
    if plays_mp4() { "mp4" } else { "mkv" }
}

/// (stage 19) The folder the desktop services section watches: `kompozr-vitrin` in the temporary folder, made.
pub fn watched_folder() -> String {
    let dir = kompoz::runtime::environment::temp_dir().join("kompozr-vitrin");
    let _ = std::fs::create_dir_all(&dir);
    dir.to_string_lossy().into_owned()
}

/// The section's `n`th file, as it is now (renamed or not).
pub fn watched_file_path(n: i32) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(watched_folder());
    let renamed = dir.join(format!("not-{n}-yeni.txt"));
    if renamed.exists() { renamed } else { dir.join(format!("not-{n}.txt")) }
}

/// Writes the section's `n`th file.
pub fn make_watched_file(n: i32) {
    let _ = std::fs::write(watched_file_path(n), format!("KompozR vitrini, {n}. not\n"));
}

/// Renames the section's `n`th file (`not-n.txt` → `not-n-yeni.txt`).
pub fn rename_watched_file(n: i32) {
    let from = watched_file_path(n);
    let _ = std::fs::rename(&from, from.with_file_name(format!("not-{n}-yeni.txt")));
}

/// Removes the section's files.
pub fn remove_watched_files() {
    if let Ok(entries) = std::fs::read_dir(watched_folder()) {
        for e in entries.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// What a folder's events say, a line each (the files' names: the folder is the section's).
pub fn describe_folder_events(events: Vec<kompoz::folder_watch::FolderEvent>) -> Vec<String> {
    use kompoz::folder_watch::FolderEvent;
    let name = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    events
        .iter()
        .map(|e| match e {
            FolderEvent::Created(p) => format!("Yapıldı: {}", name(p)),
            FolderEvent::Removed(p) => format!("Silindi: {}", name(p)),
            FolderEvent::Modified(p) => format!("Değişti: {}", name(p)),
            FolderEvent::Renamed { from, to } => format!("Adı değişti: {} → {}", name(from), name(to)),
            FolderEvent::Overflowed => "Çok şey oldu: klasöre yeniden bakın".to_string(),
        })
        .collect()
}

/// The user's folders, a line each (`Resimler: /home/…`; those the platform hasn't left out).
pub fn user_folder_lines() -> Vec<String> {
    use kompoz::ui::user_dirs::{UserDirectory, user_directory};
    let names = [
        (UserDirectory::Home, "Ev"),
        (UserDirectory::Desktop, "Masaüstü"),
        (UserDirectory::Documents, "Belgeler"),
        (UserDirectory::Downloads, "İndirilenler"),
        (UserDirectory::Music, "Müzik"),
        (UserDirectory::Pictures, "Resimler"),
        (UserDirectory::Videos, "Videolar"),
        (UserDirectory::Templates, "Şablonlar"),
        (UserDirectory::Public, "Ortak"),
    ];
    let lines: Vec<String> =
        names.iter().filter_map(|(dir, name)| user_directory(*dir).map(|p| format!("{name}: {p}"))).collect();
    if lines.is_empty() { vec!["Bu platform kullanıcı klasörlerini söylemiyor".to_string()] } else { lines }
}

static LAUNCH_ARGUMENTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

/// (stage 19) The showcase program's own arguments (its name and `--gpu-backend <name>` left out), set by its main
/// before the app starts: the files and links a file manager's "Open with" or `xdg-open kompoz://…` gives it (the
/// manifest's `mime_types`). Only the program's: the shots, the headless test and the phone see none.
pub fn set_launch_arguments(args: &[String]) {
    let mut kept = Vec::new();
    let mut args = args.iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--gpu-backend" {
            args.next();
        } else {
            kept.push(arg.clone());
        }
    }
    let _ = LAUNCH_ARGUMENTS.set(kept);
}

/// What [`set_launch_arguments`] kept (none where it wasn't called).
pub fn launch_arguments() -> Vec<String> {
    LAUNCH_ARGUMENTS.get().cloned().unwrap_or_default()
}

/// (stage 17 V6b) The bundled tune's container where the app runs (files/audio/ezgi.{ogg,m4a}, made with ffmpeg): AAC
/// in MP4 on Windows and macOS (no Vorbis there), Vorbis in Ogg elsewhere (GStreamer's base plugins, Android, the
/// browsers, the headless platform).
pub fn audio_extension() -> &'static str {
    if plays_mp4() { "m4a" } else { "ogg" }
}

// The showcase on Android: this library built as the app's `libshowcase.so` (a cdylib, by cargo-ndk from the Gradle
// project in android/: `cargo xtask android`), its activity showing what the desktop program's window does.
/// The app's title (its window's; its caches' and window class's name).
pub const TITLE: &str = "KompozR Showcase";
/// Its window's first size, dp.
pub const WINDOW_WIDTH: f32 = 440.0;
pub const WINDOW_HEIGHT: f32 = 900.0;

/// The showcase in a desktop window (`singleWindowApplication`'s content): its menu bar the window's.
#[kompoz::kompozable]
pub fn ShowcaseWindow(window: kompoz::ui::window::FrameWindowScope) {
    // (`KOMPOZ_MEDIA_CHECK=1`: the media engine's check instead, media_check.rs)
    if media_check::asked() {
        media_check::MediaCheck();
    } else {
        ShowcaseApp(window = Some(window));
    }
}

/// The showcase where the app is the screen's (a phone: no window of its own, no menu bar).
#[kompoz::kompozable]
pub fn ShowcaseOnPhone() {
    // (a file `kompoz-media-check` in the app's files: the media engine's check instead, media_check.rs)
    if media_check::asked() {
        media_check::MediaCheck();
    } else {
        ShowcaseApp();
    }
}

kompoz::android_app!(kompoz::platform::App::new(TITLE), ShowcaseOnPhone);
