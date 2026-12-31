//! The platform-services part: windows, a tray icon and a notification; a window's backdrop; the clipboard, its changes followed; a single
//! instance's later launches; drag and drop; the file dialog; the authentication prompt; the secret store (a memory
//! backend of the test's); haptics; a sound output (a recorder of the test's); QR codes and their scanner; the app's notifications and a long job; run-time permissions and storage volumes, a drive
//! mounted and ejected (the test's own); an ordered broadcast answered; JSON lines built and read; another app's content provider called (a
//! fake of the test's); a music file's tags (a sample copied into the test's folder); the spectrum of the sound a player
//! plays (the test engine's); the WebView;
//! a video's window on Android; a video's cover; another app opened by its package name (a platform of the
//! test's); another app's activity started by an intent (the test's apps); a file's thumbnail (a cache folder of the test's), a privileged helper and a shortcut (backends of the test's); another app's request for an APK answered (the test's). Each in Kotlin's syntax and in Rust, composed headless: the
//! windows as the platform sees them (the host's window registry) and the tray (kompoz-tray's), the clipboard the test host's, a drag
//! the mouse's and one from another app the host's, the file dialog, the page engine and the external surfaces the
//! test's own, picture-in-picture a platform of the test's, the notifications written down by the test's own.

#![allow(non_snake_case)]

use kompoz::filekit::file_dialog::{FileDialogDone, FileDialogRequest, FileDialogResult};
use kompoz::filekit::{FileDialogs, set_file_dialogs};
use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::input::PointerType;
use kompoz::ui::platform::PlatformCallbacks;
use kompoz::ui::window::WindowAction;
use kompoz::webview::engine::{EngineContext, EngineEvents, PointerKind, WebEngine, set_web_engine_factory};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

// (the Kotlin file's `fun main` is the program's in an app; here a function the test doesn't call)
#[allow(dead_code)]
mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kr/platform/windows.kr");
    kompoz_file!("kr/platform/backdrop.kr");
    kompoz_file!("kr/platform/glass_window.kr");
    kompoz_file!("kr/platform/own_frame.kr");
    kompoz_file!("kr/platform/portal_dialogs.kr");
    kompoz_file!("kr/platform/layer_window.kr");
    kompoz_file!("kr/platform/title_bar.kr");
    kompoz_file!("kr/platform/clipboard.kr");
    kompoz_file!("kr/platform/clipboard_watch.kr");
    kompoz_file!("kr/platform/context_menu.kr");
    kompoz_file!("kr/platform/night_mode.kr");
    kompoz_file!("kr/platform/single_instance.kr");
    kompoz_file!("kr/platform/gpu_backend.kr");
    kompoz_file!("kr/platform/dragdrop.kr");
    kompoz_file!("kr/platform/files.kr");
    kompoz_file!("kr/platform/authentication.kr");
    kompoz_file!("kr/platform/secrets.kr");
    kompoz_file!("kr/platform/datastore.kr");
    kompoz_file!("kr/platform/haptics.kr");
    kompoz_file!("kr/platform/audio_track.kr");
    kompoz_file!("kr/platform/audio_devices.kr");
    kompoz_file!("kr/platform/qr.kr");
    kompoz_file!("kr/platform/notifications.kr");
    kompoz_file!("kr/platform/permissions.kr");
    kompoz_file!("kr/platform/storage_volumes.kr");
    kompoz_file!("kr/platform/storage_drives.kr");
    kompoz_file!("kr/platform/broadcast.kr");
    kompoz_file!("kr/platform/json.kr");
    kompoz_file!("kr/platform/provider_call.kr");
    kompoz_file!("kr/platform/file_types.kr");
    kompoz_file!("kr/platform/text_viewer.kr");
    kompoz_file!("kr/platform/pdf_pages.kr");
    kompoz_file!("kr/platform/audio_tags.kr");
    kompoz_file!("kr/platform/audio_spectrum.kr");
    kompoz_file!("kr/platform/webview.kr");
    kompoz_file!("kr/platform/video.kr");
    kompoz_file!("kr/platform/media_engine.kr");
    kompoz_file!("kr/platform/crossfade.kr");
    kompoz_file!("kr/platform/media_probe.kr");
    kompoz_file!("kr/platform/video_cover.kr");
    kompoz_file!("kr/platform/software_decoders.kr");
    kompoz_file!("kr/platform/mpv.kr");
    kompoz_file!("kr/platform/desktop_services.kr");
    kompoz_file!("kr/platform/open_app.kr");
    kompoz_file!("kr/platform/open_with.kr");
    kompoz_file!("kr/platform/desktop_shell.kr");
    kompoz_file!("kr/platform/start_activity.kr");
    kompoz_file!("kr/platform/archive.kr");
    kompoz_file!("kr/platform/share.kr");
    kompoz_file!("kr/platform/file_operations.kr");
    kompoz_file!("kr/platform/trash.kr");
    kompoz_file!("kr/platform/file_extras.kr");
    kompoz_file!("kr/platform/apk_picker.kr");
    kompoz_file!("kr/platform/recent_files.kr");
    kompoz_file!("kr/platform/file_permissions.kr");
    kompoz_file!("kr/platform/file_links.kr");
}

#[path = "../rs/platform/apk_picker.rs"]
mod apk_picker;
#[path = "../rs/platform/archive.rs"]
mod archive;
#[path = "../rs/platform/audio_devices.rs"]
mod audio_devices;
#[path = "../rs/platform/audio_spectrum.rs"]
mod audio_spectrum;
#[path = "../rs/platform/audio_tags.rs"]
mod audio_tags;
#[path = "../rs/platform/audio_track.rs"]
mod audio_track;
#[path = "../rs/platform/authentication.rs"]
mod authentication;
#[path = "../rs/platform/backdrop.rs"]
mod backdrop;
#[path = "../rs/platform/broadcast.rs"]
mod broadcast;
#[path = "../rs/platform/clipboard.rs"]
mod clipboard;
#[path = "../rs/platform/clipboard_watch.rs"]
mod clipboard_watch;
#[path = "../rs/platform/context_menu.rs"]
mod context_menu;
#[path = "../rs/platform/crossfade.rs"]
mod crossfade;
#[path = "../rs/platform/datastore.rs"]
mod datastore;
#[path = "../rs/platform/desktop_services.rs"]
mod desktop_services;
#[path = "../rs/platform/desktop_shell.rs"]
mod desktop_shell;
#[path = "../rs/platform/dragdrop.rs"]
mod dragdrop;
#[path = "../rs/platform/file_extras.rs"]
mod file_extras;
#[path = "../rs/platform/file_links.rs"]
mod file_links;
#[path = "../rs/platform/file_operations.rs"]
mod file_operations;
#[path = "../rs/platform/file_permissions.rs"]
mod file_permissions;
#[path = "../rs/platform/file_types.rs"]
mod file_types;
#[path = "../rs/platform/files.rs"]
mod files;
#[path = "../rs/platform/glass_window.rs"]
mod glass_window;
#[path = "../rs/platform/gpu_backend.rs"]
mod gpu_backend;
#[path = "../rs/platform/haptics.rs"]
mod haptics;
#[path = "../rs/platform/json.rs"]
mod json;
#[path = "../rs/platform/layer_window.rs"]
mod layer_window;
#[path = "../rs/platform/media_engine.rs"]
mod media_engine;
#[path = "../rs/platform/media_probe.rs"]
mod media_probe;
#[path = "../rs/platform/mpv.rs"]
mod mpv;
#[path = "../rs/platform/night_mode.rs"]
mod night_mode;
#[path = "../rs/platform/notifications.rs"]
mod notifications;
#[path = "../rs/platform/open_app.rs"]
mod open_app;
#[path = "../rs/platform/open_with.rs"]
mod open_with;
#[path = "../rs/platform/own_frame.rs"]
mod own_frame;
#[path = "../rs/platform/pdf_pages.rs"]
mod pdf_pages;
#[path = "../rs/platform/permissions.rs"]
mod permissions;
#[path = "../rs/platform/portal_dialogs.rs"]
mod portal_dialogs;
#[path = "../rs/platform/provider_call.rs"]
mod provider_call;
#[path = "../rs/platform/qr.rs"]
mod qr;
#[path = "../rs/platform/recent_files.rs"]
mod recent_files;
#[path = "../rs/platform/secrets.rs"]
mod secrets;
#[path = "../rs/platform/share.rs"]
mod share;
#[path = "../rs/platform/single_instance.rs"]
mod single_instance;
#[path = "../rs/platform/software_decoders.rs"]
mod software_decoders;
#[path = "../rs/platform/start_activity.rs"]
mod start_activity;
#[path = "../rs/platform/storage_drives.rs"]
mod storage_drives;
#[path = "../rs/platform/storage_volumes.rs"]
mod storage_volumes;
#[path = "../rs/platform/text_viewer.rs"]
mod text_viewer;
#[path = "../rs/platform/title_bar.rs"]
mod title_bar;
#[path = "../rs/platform/trash.rs"]
mod trash;
#[path = "../rs/platform/video.rs"]
mod video;
#[path = "../rs/platform/video_cover.rs"]
mod video_cover;
#[path = "../rs/platform/webview.rs"]
mod webview;
#[path = "../rs/platform/windows.rs"]
mod windows;

// ---- windows and the tray -------------------------------------------------------------------------------------------

fn messenger(kotlin: bool) {
    // (Kotlin's extension of ApplicationScope: a trait of the translation's)
    use kotlin::ApplicationScopeMessengerExt;
    let exited = Rc::new(Cell::new(false));
    let app = {
        let exited = exited.clone();
        ApplicationScope::new(Rc::new(move || exited.set(true)))
    };
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            if kotlin {
                app.Messenger();
            } else {
                windows::Messenger(app.clone());
            }
        }),
        IntSize::new(400, 400),
    );
    let registry = rule.host().window_registry().clone();
    let window = registry.windows()[0].clone();
    assert_eq!(window.title(), "Messenger");
    assert_eq!(window.state().size(), DpSize(400.dp(), 300.dp()));
    let tray = kompoz::tray::trays()[0].clone();
    assert_eq!(tray.tooltip().as_deref(), Some("Messenger"));
    // Closed by the user, opened again from the tray's menu.
    window.close_requested();
    rule.wait_for_idle();
    assert!(registry.windows().is_empty());
    tray.menu()[0].click();
    rule.wait_for_idle();
    assert_eq!(registry.windows().len(), 1);
    // The tray's Quit ends the app.
    kompoz::tray::trays()[0].menu()[1].click();
    assert!(exited.get());
    // (the programs' mains are compiled with the rest: the Kotlin file's and the Rust one)
    let _: fn() -> std::process::ExitCode = windows::main;
}

/// A platform of the test's: the window actions asked of it.
#[derive(Default)]
struct WindowActions(RefCell<Vec<WindowAction>>);

impl PlatformCallbacks for WindowActions {
    fn window_action(&self, action: WindowAction, _: Offset) {
        self.0.borrow_mut().push(action);
    }
}

fn studio(kotlin: bool) {
    use kotlin::ApplicationScopeStudioExt;
    let exited = Rc::new(Cell::new(false));
    let app = {
        let exited = exited.clone();
        ApplicationScope::new(Rc::new(move || exited.set(true)))
    };
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            if kotlin {
                app.Studio();
            } else {
                title_bar::Studio(app.clone());
            }
        }),
        IntSize::new(640, 420),
    );
    let window = rule.host().window_registry().windows()[0].clone();
    let p = window.properties();
    assert!(p.undecorated && p.transparent && p.resizable);
    assert_eq!(p.corner_radius, 12.dp());
    assert_eq!(p.shadow.as_ref().map(|s| (s.radius, s.alpha)), Some((16.dp(), 0.35)));
    // Its content in a host of its own, the window's platform the test's.
    let content = window.content();
    let scope = FrameWindowScope::new(KompozWindow::new(&window));
    let inside = KompozTestRule::with_viewport(kompozable_lambda!(move || content(&scope)), IntSize::new(640, 420));
    let actions = Rc::new(WindowActions::default());
    inside.host().set_callbacks(actions.clone());
    inside.wait_for_idle();
    inside.on_node_with_text("Studio").assert_exists();
    // The bar double-clicked: the title bar's double click; its Maximize: the window maximized; Close: the app ends.
    inside.on_node_with_text("Studio").perform_mouse_input(|m| m.double_click());
    inside.wait_for_idle();
    assert_eq!(actions.0.take(), [WindowAction::CaptionDoubleClick]);
    inside.main_clock().advance_time_by(500);
    inside.on_node_with_text("□").perform_click();
    inside.wait_for_idle();
    assert_eq!(window.state().placement(), WindowPlacement::Maximized);
    inside.on_node_with_text("×").perform_click();
    inside.wait_for_idle();
    assert!(exited.get());
    let _: fn() -> std::process::ExitCode = title_bar::main;
}

fn title_bar_kotlin() {
    studio(true);
}
fn title_bar_rust() {
    studio(false);
}

fn windows_kotlin() {
    messenger(true);
}
fn windows_rust() {
    messenger(false);
}

/// (stage 20) The glass notes' window: decorated (the system's title bar kept), transparent, its backdrop Mica, no
/// shape of its own; closing it ends the app.
fn glass_notes(kotlin: bool) {
    use kotlin::ApplicationScopeGlassNotesExt;
    let exited = Rc::new(Cell::new(false));
    let app = {
        let exited = exited.clone();
        ApplicationScope::new(Rc::new(move || exited.set(true)))
    };
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            if kotlin {
                app.GlassNotes();
            } else {
                backdrop::GlassNotes(app.clone());
            }
        }),
        IntSize::new(500, 400),
    );
    let registry = rule.host().window_registry().clone();
    let window = registry.windows()[0].clone();
    assert_eq!(window.title(), "Notes");
    let properties = window.properties();
    assert!(properties.transparent && !properties.undecorated, "transparent, the system's frame kept");
    assert_eq!(properties.backdrop, WindowBackdrop::Mica);
    assert_eq!((properties.corner_radius, properties.shadow.is_none()), (0.dp(), true));
    window.close_requested();
    assert!(exited.get());
}

/// (stage 20) The glass window: undecorated, transparent, its frame style giving its 14 dp corners, the default soft
/// shadow, a blur behind it and KompozR's resize band; its own title bar (a draggable area); closing it ends the app.
fn glass_window(kotlin: bool) {
    use kotlin::ApplicationScopeGlassWindowExt;
    let exited = Rc::new(Cell::new(false));
    let app = {
        let exited = exited.clone();
        ApplicationScope::new(Rc::new(move || exited.set(true)))
    };
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            if kotlin {
                app.GlassWindow();
            } else {
                glass_window::GlassWindow(app.clone());
            }
        }),
        IntSize::new(500, 400),
    );
    let registry = rule.host().window_registry().clone();
    let window = registry.windows()[0].clone();
    assert_eq!(window.title(), "Glass");
    let properties = window.properties();
    assert!(properties.transparent && properties.undecorated);
    assert_eq!(properties.corner_radius, 14.dp());
    assert_eq!(properties.backdrop, WindowBackdrop::Blur);
    assert_eq!(properties.shadow, Some(WindowFrameStyle::default_shadow()));
    assert!(properties.resize_band);
    window.close_requested();
    assert!(exited.get());
}

/// (stage 21) The panel and the launcher: the panel a layer along the top reserving its 36 dp, 8 dp from the edges,
/// never taking the keyboard; the launcher, opened by the panel's button, a layer in the middle at the overlay level
/// taking the keyboard as it is clicked; closing the launcher takes it away, closing the panel ends the app.
fn layer_window(kotlin: bool) {
    use kotlin::ApplicationScopeShellExt;
    let exited = Rc::new(Cell::new(false));
    let app = {
        let exited = exited.clone();
        ApplicationScope::new(Rc::new(move || exited.set(true)))
    };
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            if kotlin {
                app.Shell();
            } else {
                layer_window::Shell(app.clone());
            }
        }),
        IntSize::new(800, 36),
    );
    let registry = rule.host().window_registry().clone();
    assert_eq!(registry.windows().len(), 1);
    let panel = registry.windows()[0].clone();
    assert_eq!(panel.title(), "Panel");
    let layer = panel.properties().layer.expect("the panel is a layer");
    assert_eq!(
        (layer.anchor, layer.level, layer.keyboard, layer.reserve_space, layer.margin),
        (LayerAnchor::Top, LayerLevel::Top, LayerKeyboard::None, true, 8.dp())
    );
    assert_eq!(panel.state().size(), DpSize(800.dp(), 36.dp()));
    // Its button opens the launcher.
    let content = panel.content();
    let scope = FrameWindowScope::new(KompozWindow::new(&panel));
    let inside = KompozTestRule::with_viewport(kompozable_lambda!(move || content(&scope)), IntSize::new(800, 36));
    inside.wait_for_idle();
    inside.on_node_with_text("Apps").perform_click();
    rule.wait_for_idle();
    assert_eq!(registry.windows().len(), 2);
    let launcher = registry.windows()[1].clone();
    assert_eq!(launcher.title(), "Launcher");
    let layer = launcher.properties().layer.expect("the launcher is a layer");
    assert_eq!(
        (layer.anchor, layer.level, layer.keyboard, layer.reserve_space),
        (LayerAnchor::Center, LayerLevel::Overlay, LayerKeyboard::OnDemand, false)
    );
    launcher.close_requested();
    rule.wait_for_idle();
    assert_eq!(registry.windows().len(), 1);
    assert!(!exited.get());
    panel.close_requested();
    assert!(exited.get());
}

fn layer_window_kotlin() {
    layer_window(true);
}
fn layer_window_rust() {
    layer_window(false);
}

fn backdrop_kotlin() {
    glass_notes(true);
}
fn backdrop_rust() {
    glass_notes(false);
}
fn glass_window_kotlin() {
    glass_window(true);
}

/// (stage 20) The windows of their own frame: forced on (`KOMPOZ_OWN_FRAME=1`, as in the Yurt desktop's sessions)
/// undecorated, transparent, rounded by 12 dp with the default shadow, their blur kept; forced off as they say
/// otherwise (decorated, transparent, square); the file manager's tabs in its own bar, or above the content.
fn own_frame(kotlin: bool) {
    use kotlin::{ApplicationScopeFilesExt, ApplicationScopePlayerExt};
    // (the window-frame library's drawing, as its start gives it to the core where a platform starts the app: none
    // here, a test rule's composition)
    kompoz::window_frame::install();
    for (force, own) in [("1", true), ("0", false)] {
        // SAFETY: the tests run one after another on this thread; nothing else reads the environment meanwhile.
        unsafe { std::env::set_var("KOMPOZ_OWN_FRAME", force) };
        let app = ApplicationScope::new(Rc::new(|| {}));
        let rule = KompozTestRule::with_viewport(
            kompozable_lambda!(move || {
                if kotlin {
                    app.Player();
                    app.Files();
                } else {
                    own_frame::Player(app.clone());
                    own_frame::Files(app.clone());
                }
            }),
            IntSize::new(500, 400),
        );
        rule.wait_for_idle();
        unsafe { std::env::remove_var("KOMPOZ_OWN_FRAME") };
        let windows = rule.host().window_registry().windows();
        assert_eq!(windows.iter().map(|w| w.title()).collect::<Vec<_>>(), ["Player", "Files"]);
        for window in &windows {
            let p = window.properties();
            assert_eq!((p.own_frame, p.undecorated, p.transparent), (own, own, true), "{}", window.title());
            assert_eq!(p.backdrop, WindowBackdrop::Blur);
            assert_eq!(p.corner_radius, if own { 12.dp() } else { 0.dp() });
            assert_eq!(p.shadow, own.then(WindowFrameStyle::default_shadow));
        }
        // The file manager's content: its tabs (above the content here, no frame of its own outside a platform's
        // window).
        let content = windows[1].content();
        let scope = FrameWindowScope::new(KompozWindow::new(&windows[1]));
        let inside = KompozTestRule::with_viewport(kompozable_lambda!(move || content(&scope)), IntSize::new(800, 560));
        inside.wait_for_idle();
        inside.on_node_with_text("Downloads").perform_click();
        inside.wait_for_idle();
        inside.on_all_nodes_with_text("Downloads").assert_count_equals(2);
    }
}

fn own_frame_kotlin() {
    own_frame(true);
}
fn own_frame_rust() {
    own_frame(false);
}

/// (stage 20) The portal's file chooser: no window as it starts; a dialog for each request, over the window that
/// asked, Close alone (neither minimizable nor maximizable); a closed one gone, the others open; the effect reading
/// the requests still running with none open.
fn portal_dialogs(kotlin: bool) {
    let requests = Channel::<String>::unlimited();
    let r = requests.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            if kotlin {
                kotlin::FileChooserPortal(r.clone());
            } else {
                portal_dialogs::FileChooserPortal(r.clone());
            }
        }),
        IntSize::new(400, 300),
    );
    rule.wait_for_idle();
    let registry = rule.host().window_registry().clone();
    assert!(registry.windows().is_empty(), "no window of its own");
    for parent in ["wayland:a1b2-c3", "x11:4a0001f"] {
        assert!(requests.try_send(parent.to_string()).is_success());
    }
    rule.wait_for_idle();
    let windows = registry.windows();
    assert_eq!(windows.len(), 2, "a dialog for each request");
    let parents: Vec<_> = windows.iter().map(|w| w.properties().foreign_parent).collect();
    assert_eq!(
        parents,
        [Some(ForeignParent::Wayland("a1b2-c3".into())), Some(ForeignParent::X11(0x4a0001f))],
        "over the window that asked"
    );
    for window in &windows {
        let p = window.properties();
        assert_eq!((window.title().as_str(), p.minimizable, p.maximizable), ("Open a file", false, false));
        assert_eq!(window.state().size(), DpSize(640.dp(), 420.dp()));
    }
    windows[0].close_requested();
    rule.wait_for_idle();
    let left: Vec<_> = registry.windows().iter().map(|w| w.properties().foreign_parent).collect();
    assert_eq!(left, [Some(ForeignParent::X11(0x4a0001f))], "the closed one gone");
    registry.windows()[0].close_requested();
    rule.wait_for_idle();
    assert!(registry.windows().is_empty(), "none open");
    // (still reading the requests: a later one opens a dialog again)
    assert!(requests.try_send("x11:5".to_string()).is_success());
    rule.wait_for_idle();
    assert_eq!(registry.windows().len(), 1, "a later request's dialog");
}

fn portal_dialogs_kotlin() {
    portal_dialogs(true);
}
fn portal_dialogs_rust() {
    portal_dialogs(false);
}
fn glass_window_rust() {
    glass_window(false);
}

// ---- haptics --------------------------------------------------------------------------------------------------------

/// A vibrator of the test's: what it was asked.
#[derive(Default)]
struct FakeVibrator(Rc<RefCell<Vec<String>>>);

impl kompoz::haptics::PlatformHaptics for FakeVibrator {
    fn capabilities(&self) -> HapticCapabilities {
        HapticCapabilities { has_vibrator: true, has_effects: true, ..HapticCapabilities::default() }
    }
    fn perform(&self, effect: HapticEffect, _: f32) -> bool {
        self.0.borrow_mut().push(format!("{effect:?}"));
        true
    }
    fn prepare(&self, s: &kompoz::haptics::HapticStretch) -> kompoz::haptics::PreparedHaptic {
        let (log, taps) = (self.0.clone(), s.pattern.events().len());
        let play = move || {
            log.borrow_mut().push(format!("{taps} taps"));
            true
        };
        kompoz::haptics::PreparedHaptic { play: Box::new(play), until_millis: None }
    }
    fn cancel(&self) {
        self.0.borrow_mut().push("stop".into());
    }
}

fn heart(content: impl Content + 'static) {
    kompoz::haptics::set_haptics_backend(None);
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("No vibrator here").assert_exists();
    let vibrator = Rc::new(FakeVibrator::default());
    kompoz::haptics::set_haptics_backend(Some(vibrator.clone()));
    rule.host().invalidate();
    for button in ["Beat", "Stop", "Save"] {
        rule.on_node_with_text(button).perform_click();
        rule.wait_for_idle();
    }
    assert_eq!(vibrator.0.take(), ["2 taps", "stop", "Success"]);
    kompoz::haptics::set_haptics_backend(None);
}

fn haptics_kotlin() {
    heart(kompozable_lambda!(|| kotlin::Heart()));
}
fn haptics_rust() {
    heart(kompozable_lambda!(|| haptics::Heart()));
}

// ---- a sound output ------------------------------------------------------------------------------------------------

/// The track the example builds, on a recorder of the test's (its time moved by the test): what it played.
fn phone_sound(open: fn() -> AudioTrack, beep: fn(&AudioTrack) -> i32) {
    use kompoz::audio::device::{RecordingOutput, set_output_backend};
    let rec = RecordingOutput::new();
    set_output_backend(Some(std::sync::Arc::new(rec.clone())));
    let track = open();
    assert_eq!((track.sample_rate(), track.channel_count()), (48_000, 1));
    assert_eq!(beep(&track), 4800);
    assert_eq!(track.play_state(), AudioTrack::PLAYSTATE_PLAYING);
    rec.advance(4800);
    let out = rec.last().expect("an output");
    assert!(out.running);
    assert_eq!(out.samples.len(), 4800);
    assert_eq!((out.samples[0], out.samples[55]), (1000.0 / 32768.0, -1000.0 / 32768.0));
    assert_eq!(track.playback_head_position(), 4800);
    track.release();
    assert!(rec.last().expect("an output").closed);
    set_output_backend(None);
}

fn audio_track_kotlin() {
    phone_sound(kotlin::phone_sound, |t| kotlin::beep(t.clone()));
}
fn audio_track_rust() {
    phone_sound(audio_track::phone_sound, audio_track::beep);
}

/// A platform with a USB DAC beside the speaker (bit-perfect where `bit_perfect`), a track sent to it.
fn on_dac(usb_dac: fn(&AudioManager) -> Option<AudioDeviceInfo>, play: fn(&AudioManager, &AudioTrack) -> bool) {
    use kompoz::audio::FakeAudioDevices;
    use kompoz::audio::device::{RecordingOutput, set_output_backend};
    let speaker =
        AudioDeviceInfo::output("speaker", "Speaker", AudioDeviceInfo::TYPE_BUILTIN_SPEAKER).with_default(true);
    let dac = AudioDeviceInfo::output("usb-dac", "USB DAC", AudioDeviceInfo::TYPE_USB_DEVICE)
        .with_sample_rates(vec![44_100, 96_000, 192_000])
        .with_encodings(vec![AudioFormat::ENCODING_PCM_16BIT, AudioFormat::ENCODING_PCM_24BIT_PACKED]);
    let rec = RecordingOutput::new();
    set_output_backend(Some(std::sync::Arc::new(rec.clone())));
    let mixed =
        AudioManager::with_backend(std::sync::Arc::new(FakeAudioDevices::new(vec![speaker.clone(), dac.clone()])));
    assert_eq!(usb_dac(&mixed), Some(dac.clone()));
    let track = audio_track::phone_sound();
    assert!(!play(&mixed, &track), "no bit-perfect playback there: mixed");
    assert_eq!(track.preferred_device(), Some(dac.clone()));
    let bit_perfect = AudioManager::with_backend(std::sync::Arc::new(
        FakeAudioDevices::new(vec![speaker.clone(), dac.clone()]).with_features(&[
            AudioOutputFeature::DeviceList,
            AudioOutputFeature::DeviceSelection,
            AudioOutputFeature::NativeSampleRate,
            AudioOutputFeature::HighBitDepth,
            AudioOutputFeature::BitPerfect,
        ]),
    ));
    let media = AudioAttributesBuilder().set_usage(AudioAttributes::USAGE_MEDIA).build();
    assert!(play(&bit_perfect, &track));
    let preferred = bit_perfect.get_preferred_mixer_attributes(media, dac.clone()).expect("preferred");
    assert!(preferred.is_bit_perfect());
    assert!(bit_perfect.clear_preferred_mixer_attributes(media, dac));
    let without = AudioManager::with_backend(std::sync::Arc::new(FakeAudioDevices::new(vec![speaker])));
    assert_eq!(usb_dac(&without), None);
    track.release();
    set_output_backend(None);
}

fn audio_devices_kotlin() {
    on_dac(|m| kotlin::usb_dac(m.clone()), |m, t| kotlin::play_on_dac(m.clone(), t.clone()));
}
fn audio_devices_rust() {
    on_dac(audio_devices::usb_dac, audio_devices::play_on_dac);
}

// ---- QR codes -------------------------------------------------------------------------------------------------------

/// A camera the user allows when asked, its frames the test's.
#[derive(Default)]
struct FakeCamera(RefCell<Option<kompoz::camera::CameraSink>>);

impl kompoz::camera::PlatformCamera for FakeCamera {
    fn permission(&self) -> kompoz::camera::CameraPermission {
        kompoz::camera::CameraPermission::Granted
    }
    fn start(
        &self,
        _: &kompoz::camera::CameraRequest,
        sink: kompoz::camera::CameraSink,
    ) -> Result<Box<dyn kompoz::camera::CameraSession>, kompoz::camera::CameraError> {
        *self.0.borrow_mut() = Some(sink.clone());
        Ok(Box::new(kompoz::camera::CameraFeed::new(sink)))
    }
}

// ---- notifications ---------------------------------------------------------------------------------------------------
// (the test's notifications written down, not shown: kompoz-notifications' set_notifications_backend)

/// A camera's frame of `text`'s QR code, 4 px a module on white.
fn frame_of(text: &str) -> kompoz::camera::CameraEvent {
    let code = kompoz::qr::QrCode::encode_text(text, kompoz::qr::QrErrorCorrection::M).expect("a code");
    let (n, side) = (code.size(), 240usize);
    let mut luminance = vec![255u8; side * side];
    let offset = (side - n * 4) / 2;
    for y in 0..n * 4 {
        for x in 0..n * 4 {
            if code.get(x / 4, y / 4) {
                luminance[(offset + y) * side + offset + x] = 0;
            }
        }
    }
    kompoz::camera::CameraEvent::Frame(kompoz::camera::CameraFrame {
        width: side as i32,
        height: side as i32,
        rotation_degrees: 0,
        mirrored: false,
        luminance: luminance.into(),
        image: None,
        timestamp_nanos: 0,
    })
}

fn pairs(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let camera = Rc::new(FakeCamera::default());
    kompoz::camera::set_camera_backend(Some(camera.clone()));
    // The link's code is shown.
    rule.on_node_with_content_description("Pairing code").assert_exists();
    // Scanning: the camera's frame of the other device's code.
    rule.on_node_with_text("Scan").perform_click();
    rule.wait_for_idle();
    let sink = camera.0.borrow().clone().expect("the camera started");
    sink(frame_of("kompoz://pair/9"));
    rule.wait_for_idle();
    rule.wait_for_idle();
    rule.on_node_with_text("Paired with kompoz://pair/9").assert_exists();
    rule.on_node_with_text("Scan").assert_exists();
    kompoz::camera::set_camera_backend(None);
}

fn qr_kotlin() {
    pairs(kompozable_lambda!(|| kotlin::Pairing("kompoz://pair/7".to_string())));
}
fn qr_rust() {
    pairs(kompozable_lambda!(|| qr::Pairing("kompoz://pair/7".to_string())));
}

fn copier(content: impl Content + 'static) {
    let device = std::sync::Arc::new(kompoz::notifications::RecordingNotifications::new());
    kompoz::notifications::set_notifications_backend(Some(device.clone()));
    let rule = KompozTestRule::new(content);
    rule.host().invalidate();
    rule.wait_for_idle();
    rule.on_node_with_text("Copy").perform_click();
    // (the job's thread copies meanwhile)
    let start = std::time::Instant::now();
    while rule.on_all_nodes_with_text("Copied").fetch_semantics_nodes().is_empty() {
        assert!(start.elapsed() < std::time::Duration::from_secs(60), "{:?}", device.take_log());
        std::thread::sleep(std::time::Duration::from_millis(5));
        rule.wait_for_idle();
    }
    let log = device.take_log();
    assert_eq!(log[..2], ["permission", "start 1 DataSync"]);
    assert_eq!(log[log.len() - 2..], ["stop 1", "notify 2 Copied"]);
    let done = device.shown()[&2].clone();
    assert_eq!(done.actions.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Open", "Undo"]);
    // The user presses Undo: the app is told.
    kompoz::ui::notifications::deliver_notification_action(NotificationActionEvent {
        notification_id: 2,
        action_id: "undo".into(),
    });
    rule.wait_for_idle();
    rule.on_node_with_text("Pressed undo").assert_exists();
}

fn notifications_kotlin() {
    copier(kompozable_lambda!(|| kotlin::Copier(300)));
}
fn notifications_rust() {
    copier(kompozable_lambda!(|| notifications::Copier(300)));
}

// ---- run-time permissions and storage volumes ----------------------------------------------------------------------

/// The camera asked, refused, refused for good, then granted in the settings as the app comes back; the permissions a
/// test's own.
fn photo_button(content: impl Content + 'static) {
    use kompoz::ui::permissions::{FakePermissions, set_permissions_backend};
    let fake = std::sync::Arc::new(FakePermissions::new());
    set_permissions_backend(Some(fake.clone()));
    fake.answer(ManifestPermission::CAMERA, false);
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Take a photo").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("The camera takes the photo").assert_exists();
    rule.on_node_with_text("Ask again").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("Open settings").perform_click();
    rule.wait_for_idle();
    assert_eq!(fake.settings_opened(), 1);
    fake.set_status(ManifestPermission::CAMERA, PermissionStatus::Granted);
    rule.host().set_lifecycle_state(kompoz::lifecycle::LifecycleState::Started);
    rule.host().set_lifecycle_state(kompoz::lifecycle::LifecycleState::Resumed);
    rule.wait_for_idle();
    rule.on_node_with_text("Camera ready").assert_exists();
    set_permissions_backend(None);
}

fn permissions_kotlin() {
    photo_button(kompozable_lambda!(|| kotlin::PhotoButton()));
}
fn permissions_rust() {
    photo_button(kompozable_lambda!(|| permissions::PhotoButton()));
}

fn drive(id: &str, description: &str, removable: bool) -> StorageVolume {
    StorageVolume {
        id: id.into(),
        uuid: None,
        description: description.into(),
        directory: Some(format!("/media/{id}")),
        is_primary: !removable,
        is_removable: removable,
        is_emulated: false,
        state: StorageVolumeState::Mounted,
        kind: if removable { StorageVolumeKind::Usb } else { StorageVolumeKind::Internal },
        file_system: "exfat".into(),
        total_bytes: 64_000_000_000,
        free_bytes: 12_000_000,
        actions: Vec::new(),
    }
}

/// A USB drive plugged in and taken out; the volumes a test's own.
fn backup_targets(content: impl Content + 'static) {
    use kompoz::storage_volumes::{FakeStorageVolumes, set_storage_volumes_backend};
    let disk = drive("disk", "System", false);
    let fake = std::sync::Arc::new(FakeStorageVolumes::new(vec![disk.clone()]));
    set_storage_volumes_backend(Some(fake.clone()));
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Plug in a drive").assert_exists();
    fake.set(vec![disk.clone(), drive("stick", "Stick", true)]);
    rule.wait_for_idle();
    rule.on_node_with_text("Stick: 12 MB free").assert_exists();
    rule.on_node_with_text("Stick plugged in").assert_exists();
    fake.set(vec![disk]);
    rule.wait_for_idle();
    rule.on_node_with_text("Stick taken out").assert_exists();
    rule.on_node_with_text("Plug in a drive").assert_exists();
    drop(rule);
    set_storage_volumes_backend(None);
}

/// A drive mounted, then made safe to remove (busy the first time); the volumes a test's own.
fn drives(content: impl Content + 'static) {
    use kompoz::storage_volumes::{
        FakeStorageVolumes, StorageVolumeAction, StorageVolumeError, StorageVolumeProcess, set_storage_volumes_backend,
    };
    let mut stick = drive("stick", "Stick", true);
    (stick.state, stick.directory) = (StorageVolumeState::Unmounted, None);
    stick.actions = vec![StorageVolumeAction::Mount, StorageVolumeAction::Eject];
    let fake = std::sync::Arc::new(FakeStorageVolumes::new(vec![drive("disk", "System", false), stick]));
    set_storage_volumes_backend(Some(fake.clone()));
    let rule = KompozTestRule::new(content);
    let step = |button: &str, then: &str| {
        rule.on_node_with_text(button).perform_click();
        rule.wait_until(|| rule.drawn_texts().iter().any(|t| t == then));
    };
    rule.on_node_with_text("Stick").assert_exists();
    rule.on_node_with_text("System").assert_does_not_exist();
    step("Mount", "Mounted at /media/stick");
    rule.on_node_with_text("Mount").assert_does_not_exist();
    let player = StorageVolumeProcess { pid: 7, name: "player".into(), command_line: "player song.ogg".into() };
    fake.fail_next(StorageVolumeError::Busy(vec![player]));
    step("Eject", "Not ejected: the volume is in use by player (7)");
    step("Eject", "Safe to remove");
    rule.on_node_with_text("Stick").assert_does_not_exist();
    assert_eq!(fake.actions_done().len(), 2);
    set_storage_volumes_backend(None);
}

fn storage_drives_kotlin() {
    drives(kompozable_lambda!(|| kotlin::Drives()));
}
fn storage_drives_rust() {
    drives(kompozable_lambda!(|| storage_drives::Drives()));
}

fn storage_volumes_kotlin() {
    backup_targets(kompozable_lambda!(|| kotlin::BackupTargets()));
}
fn storage_volumes_rust() {
    backup_targets(kompozable_lambda!(|| storage_volumes::BackupTargets()));
}

// ---- an ordered broadcast answered while on screen ------------------------------------------------------------------

/// Konrul's fling, as another app sends it (a fake platform of the test's): answered with the selection while the
/// screen is resumed, the answer following the selection; not at all once paused, nor to a sender without the
/// permission.
fn fling_answer(kotlin: bool) {
    use kompoz::broadcast::{BroadcastResult, FakeBroadcasts, set_broadcast_receivers_backend};
    let fake = FakeBroadcasts::new();
    set_broadcast_receivers_backend(Some(fake.clone()));
    let selection = mutable_state_of(vec!["file:///sdcard/a.txt".to_string()]);
    let s = selection.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if kotlin { kotlin::FlingAnswer(s.get()) } else { broadcast::FlingAnswer(s.get()) }
    }));
    let fling = |permissions: &[&str]| {
        fake.send_ordered_broadcast(
            &Intent::with_action(Some("com.plyg.airlink.action.FLUNG")),
            permissions,
            0,
            None,
            None,
        )
    };
    let uris =
        |r: &BroadcastResult| r.extras.as_ref().and_then(|e| e.get_string_array_list("com.plyg.airlink.extra.URIS"));
    rule.on_node_with_text("1 selected").assert_exists();
    let answer = fling(&["com.plyg.permission.AIRLINK_API"]);
    assert_eq!(answer.code, Activity::RESULT_OK);
    assert_eq!(uris(&answer), Some(vec!["file:///sdcard/a.txt".to_string()]));
    selection.set(Vec::new());
    rule.wait_for_idle();
    assert_eq!(uris(&fling(&["com.plyg.permission.AIRLINK_API"])), Some(Vec::new()));
    assert_eq!(fling(&[]), BroadcastResult::default());
    rule.host().set_lifecycle_state(kompoz::lifecycle::LifecycleState::Started);
    assert_eq!(fling(&["com.plyg.permission.AIRLINK_API"]), BroadcastResult::default());
    drop(rule);
    set_broadcast_receivers_backend(None);
}

fn broadcast_kotlin() {
    fling_answer(true);
}
fn broadcast_rust() {
    fling_answer(false);
}

// ---- files: their types and icons, huge text files, PDF pages -------------------------------------------------------

/// A row of a PDF and one of a file of no known type: their MIME types shown.
fn file_row(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("report.pdf").assert_exists();
    rule.on_node_with_text("application/pdf").assert_exists();
    rule.on_node_with_text("unknown").assert_exists();
}

fn file_types_kotlin() {
    file_row(kompozable_lambda!(|| {
        kotlin::FileRow("report.pdf".to_string());
        kotlin::FileRow("data.zzz".to_string());
    }));
}
fn file_types_rust() {
    file_row(kompozable_lambda!(|| {
        file_types::FileRow("report.pdf".to_string());
        file_types::FileRow("data.zzz".to_string());
    }));
}

/// Waits (the clock and the background work going) until `done` holds.
fn wait_until(rule: &KompozTestRule, done: impl Fn(&KompozTestRule) -> bool) {
    for _ in 0..500 {
        rule.wait_for_idle();
        if done(rule) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("never came");
}

/// A log of 10 000 lines: its first rows shown, a search's matches counted; a file that isn't there says why.
fn log_viewer<C: Content + 'static>(content: impl Fn(String) -> C) {
    let path = std::env::temp_dir().join(format!("guide-log-{}.txt", std::process::id()));
    let log: String =
        (1..=10_000).map(|i| format!("{i}: {}\n", if i % 1000 == 0 { "ERROR disk" } else { "ok" })).collect();
    std::fs::write(&path, log).unwrap();
    let rule = KompozTestRule::new(content(path.to_string_lossy().into_owned()));
    wait_until(&rule, |r| named_args!(r.on_node_with_text("1: ok", use_unmerged_tree = true)).exists());
    let field = rule.on_node(kompoz::test::has_set_text_action());
    field.perform_text_input("error");
    wait_until(&rule, |r| r.on_node_with_text("10 found").exists());
    drop(rule);
    std::fs::remove_file(&path).unwrap();
    let rule = KompozTestRule::new(content("/nonexistent/guide.log".into()));
    wait_until(&rule, |r| named_args!(r.on_node_with_text("Can't open it", substring = true)).exists());
}

fn text_viewer_kotlin() {
    log_viewer(|path| kompozable_lambda!(move || kotlin::LogViewer(path.clone())));
}
fn text_viewer_rust() {
    log_viewer(|path| kompozable_lambda!(move || text_viewer::LogViewer(path.clone())));
}

/// A PDF document of the test's engine: its three pages counted and shown; a damaged one says why.
fn pdf_pages<C: Content + 'static>(content: impl Fn(String) -> C) {
    use kompoz::pdf::{PdfBackend, PdfBackendDocument, PdfEngine, PdfError, PdfRenderMode, set_pdf_backend};
    struct Engine;
    struct Document;
    impl PdfBackend for Engine {
        fn engine(&self) -> PdfEngine {
            PdfEngine::Other
        }
        fn open(&self, source: &str, _: Option<&str>) -> Result<Box<dyn PdfBackendDocument>, PdfError> {
            if source == "damaged.pdf" {
                return Err(PdfError::NotPdf("no trailer".into()));
            }
            Ok(Box::new(Document))
        }
    }
    impl PdfBackendDocument for Document {
        fn page_count(&self) -> i32 {
            3
        }
        fn page_size(&self, _: i32) -> Result<(f32, f32), PdfError> {
            Ok((595.0, 842.0))
        }
        fn render(&self, _: i32, w: i32, h: i32, _: PdfRenderMode) -> Result<Vec<u8>, PdfError> {
            Ok(vec![255; (w * h * 4) as usize])
        }
    }
    set_pdf_backend(Some(std::sync::Arc::new(Engine)));
    let rule = KompozTestRule::new(content("manual.pdf".into()));
    wait_until(&rule, |r| r.on_node_with_text("3 pages").exists());
    drop(rule);
    let rule = KompozTestRule::new(content("damaged.pdf".into()));
    wait_until(&rule, |r| named_args!(r.on_node_with_text("Can't show it: not a PDF", substring = true)).exists());
    drop(rule);
    set_pdf_backend(None);
}

fn pdf_pages_kotlin() {
    pdf_pages(|path| kompozable_lambda!(move || kotlin::PdfPages(path.clone())));
}
fn pdf_pages_rust() {
    pdf_pages(|path| kompozable_lambda!(move || pdf_pages::PdfPages(path.clone())));
}

// ---- a music file's tags ---------------------------------------------------------------------------------------------

/// A FLAC file of the tag library's samples (copied into a folder of the test's own) shown, retitled with a cover,
/// shown again; its audio frames the same bytes; a file that isn't music says why.
fn track_row<C: Content + 'static>(name: &str, content: impl Fn(String, Vec<u8>) -> C) {
    let samples =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../crates/libs/kompoz-audio-tags/tests/data");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("guide-audio-tags").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tone.flac");
    let original = std::fs::read(samples.join("tone.flac")).unwrap();
    std::fs::write(&path, &original).unwrap();
    let cover = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4];
    let rule = KompozTestRule::new(content(path.to_string_lossy().into_owned(), cover.clone()));
    rule.on_node_with_text("Şarkı Türkçe — Işıl Ğüneş (300 ms)").assert_exists();
    // (its audio's properties: 8 kHz 16-bit FLAC, its frames' 26.8 kbps)
    rule.on_node_with_text("Flac · 8.0 kHz · 16-bit · 27 kbps").assert_exists();
    rule.on_node_with_text("Retitle").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("Yeni başlık — Işıl Ğüneş (300 ms)").assert_exists();
    rule.on_node_with_text("Flac · 8.0 kHz · 16-bit · 27 kbps").assert_exists();
    let tags = AudioTags::read(&path).unwrap();
    assert_eq!(tags.front_cover().unwrap().data, cover);
    assert_eq!(tags.album().as_deref(), Some("Çağ"));
    // (the FLAC frames: after the metadata blocks, the same bytes at the end of the file)
    let saved = std::fs::read(&path).unwrap();
    assert!(saved.ends_with(&original[original.len() - 4000..]));
    drop(rule);
    let not_music = dir.join("notes.txt");
    std::fs::write(&not_music, "not music").unwrap();
    let rule = KompozTestRule::new(content(not_music.to_string_lossy().into_owned(), cover));
    named_args!(rule.on_node_with_text("Can't read it:", substring = true)).assert_exists();
}

fn audio_tags_kotlin() {
    track_row("kotlin", |path, cover| kompozable_lambda!(move || kotlin::TrackRow(path.clone(), cover.clone())));
}
fn audio_tags_rust() {
    track_row("rust", |path, cover| kompozable_lambda!(move || audio_tags::TrackRow(path.clone(), cover.clone())));
}

// ---- the spectrum of the sound playing ------------------------------------------------------------------------------

/// A player (the test engine's) playing a 1.5 kHz tone: the bar of its band (1 to 1.78 kHz, the fifth) the tallest,
/// drawn again frame by frame as the sound heard moves on; past the tone, the bars fall to nothing.
fn spectrum_bars<C: Content + 'static>(content: impl Fn(MediaPlaybackState) -> C) {
    use kompoz::media_engine::engine::{EngineConfig, PlaybackEngine, set_playback_engine_factory};
    use kompoz::media_engine::test_engine::TestEngine;
    const RATE: u32 = 48_000;
    let engine = TestEngine::new();
    let e = engine.clone();
    set_playback_engine_factory(Some(Rc::new(move |_: &EngineConfig| e.clone() as Rc<dyn PlaybackEngine>)));
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    let player = rule.run_on_idle(create_media_playback_state);
    rule.set_content(content(player.clone()));
    rule.main_clock().set_auto_advance(false);
    player.open_uri("https://example.org/song.flac");
    rule.wait_for_idle();
    let session = engine.last();
    session.ready(10_000, 0, 0);
    player.play();
    rule.wait_for_idle();
    // Two seconds of the tone, decoded ahead (as an engine does), heard as the position moves.
    let tone: Vec<f32> =
        (0..2 * RATE as usize).map(|i| 0.5 * (std::f32::consts::TAU * 1500.0 * i as f32 / RATE as f32).sin()).collect();
    assert!(session.feed_audio(0, RATE, 1, &tone));
    let mut heights = Vec::new();
    for frame in 1..=20 {
        session.set_position_ms(500 + frame * 16);
        rule.main_clock().advance_time_by_frame();
        heights = rule.draw().rects.iter().map(|r| r.height()).collect::<Vec<_>>();
    }
    assert_eq!(heights.len(), 8, "a bar a band: {heights:?}");
    let tallest = (0..8).max_by(|a, b| heights[*a].total_cmp(&heights[*b])).unwrap();
    assert_eq!(tallest, 4, "{heights:?}");
    assert!(heights[4] > 20.0, "{heights:?}");
    // Past the tone: nothing heard, the bars fall back (250 ms to fall by two thirds: at rest in about 2.5 s).
    for frame in 1..=180 {
        session.set_position_ms(2_500 + frame * 16);
        rule.main_clock().advance_time_by_frame();
        heights = rule.draw().rects.iter().map(|r| r.height()).collect::<Vec<_>>();
    }
    assert!(heights.iter().all(|h| *h == 0.0), "{heights:?}");
    drop(rule);
    set_playback_engine_factory(None);
}

fn audio_spectrum_kotlin() {
    spectrum_bars(|player| kompozable_lambda!(move || kotlin::SpectrumBars(player.clone())));
}
fn audio_spectrum_rust() {
    spectrum_bars(|player| kompozable_lambda!(move || audio_spectrum::SpectrumBars(player.clone())));
}

// ---- the clipboard --------------------------------------------------------------------------------------------------

/// The system's clipboard, as the test gives it: one entry.
#[derive(Default)]
struct Clipboard(RefCell<Option<ClipEntry>>);

impl PlatformCallbacks for Clipboard {
    fn get_clip_entry(&self) -> Option<ClipEntry> {
        self.0.borrow().clone()
    }
    fn set_clip_entry(&self, entry: Option<ClipEntry>) {
        *self.0.borrow_mut() = entry;
    }
}

fn copies(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let system = Rc::new(Clipboard::default());
    rule.host().set_callbacks(system.clone());
    rule.on_node_with_text("Copy 4711").perform_click();
    rule.wait_for_idle();
    assert_eq!(system.0.borrow().as_ref().and_then(|e| e.read_plain_text()).as_deref(), Some("4711"));
    rule.on_node_with_text("Paste").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("Pasted: 4711").assert_exists();
}

/// The clipboard followed: the test's platform says it tells changes in the background; another app's copy (the
/// test's clipboard set behind the app's back), then the app's own, each told.
#[derive(Default)]
struct WatchedClipboard(Clipboard);

impl PlatformCallbacks for WatchedClipboard {
    fn get_clip_entry(&self) -> Option<ClipEntry> {
        self.0.get_clip_entry()
    }
    fn set_clip_entry(&self, entry: Option<ClipEntry>) {
        self.0.set_clip_entry(entry);
        kompoz::ui::clipboard_watch::primary_clip_changed();
    }
    fn clipboard_watch_support(&self) -> ClipboardWatchSupport {
        ClipboardWatchSupport::InBackground
    }
}

fn copied(content: impl Content + 'static) {
    let rule = KompozTestRule::empty();
    let system = Rc::new(WatchedClipboard::default());
    rule.host().set_callbacks(system.clone()); // (the platform's, before the content: as an app's host has it)
    rule.set_content(content);
    rule.wait_for_idle();
    rule.on_node_with_text("This platform doesn't tell").assert_does_not_exist();
    *system.0.0.borrow_mut() = Some(ClipEntry::with_plain_text("from another app"));
    kompoz::ui::clipboard_watch::primary_clip_changed();
    rule.wait_for_idle();
    rule.on_node_with_text("Copied: from another app").assert_exists();
    // (the app's own copy, as its clipboard sets it through the platform)
    system.set_clip_entry(Some(ClipEntry::with_plain_text("ours")));
    rule.wait_for_idle();
    rule.on_node_with_text("Copied: ours").assert_exists();
}

// ---- the platform's own context menu --------------------------------------------------------------------------------

/// A platform with context menus of its own (or none), the items' texts of the last one shown.
struct ContextMenus {
    shows: Cell<bool>,
    shown: RefCell<Option<(u64, Vec<String>)>>,
}

impl PlatformCallbacks for ContextMenus {
    fn show_context_menu(&self, menu: &kompoz::ui::context_menu::PlatformContextMenuRequest<'_>) -> bool {
        if self.shows.get() {
            *self.shown.borrow_mut() = Some((menu.id, menu.items.iter().map(|i| i.text.clone()).collect()));
        }
        self.shows.get()
    }
}

fn context_menu(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let platform = Rc::new(ContextMenus { shows: Cell::new(true), shown: RefCell::new(None) });
    rule.host().set_callbacks(platform.clone());
    rule.wait_for_idle();
    let row = rule.on_node_with_text("notes.txt: nothing yet").fetch_semantics_node().bounds_in_root().center();
    let right_click = |p: Offset| {
        rule.host().mouse_button(p, -1, kompoz::ui::input::PointerButton::Secondary, true);
        rule.host().mouse_button(p, -1, kompoz::ui::input::PointerButton::Secondary, false);
        rule.wait_for_idle();
    };
    // The system's menu, its items as built; Open picked.
    right_click(row);
    let (id, texts) = platform.shown.borrow().clone().expect("the platform's menu");
    assert_eq!(texts, ["Open", "Hidden", "Sort", "", "Delete"]);
    rule.host().platform_context_menu_closed(id, Some(&[0]));
    rule.wait_for_idle();
    rule.on_node_with_text("notes.txt: opened").assert_exists();
    // No menus of the platform's own: the app's dropdown.
    platform.shows.set(false);
    right_click(row);
    rule.on_node_with_text("Delete").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("notes.txt: deleted").assert_exists();
}

// ---- the app's night mode ------------------------------------------------------------------------------------------

/// A platform hearing the app's night mode.
#[derive(Default)]
struct NightModes(RefCell<Vec<NightMode>>);

impl PlatformCallbacks for NightModes {
    fn night_mode_changed(&self, mode: NightMode) {
        self.0.borrow_mut().push(mode);
    }
}

fn night_mode(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let platform = Rc::new(NightModes::default());
    rule.host().set_callbacks(platform.clone());
    // The system dark, the app following it: dark.
    rule.host().set_system_dark_theme(true);
    rule.wait_for_idle();
    rule.on_node_with_text("The app is dark").assert_exists();
    // Light by the app's choice, the system still dark; then dark by it with the system light.
    rule.on_node_with_text("Light").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("The app is light").assert_exists();
    rule.host().set_system_dark_theme(false);
    rule.on_node_with_text("Dark").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("The app is dark").assert_exists();
    rule.on_node_with_text("System").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("The app is light").assert_exists();
    assert_eq!(platform.0.borrow().last(), Some(&NightMode::FollowSystem));
    assert!(platform.0.borrow().ends_with(&[NightMode::No, NightMode::Yes, NightMode::FollowSystem]));
}

fn night_mode_kotlin() {
    night_mode(kompozable_lambda!(|| kotlin::ThemeSetting()));
}
fn night_mode_rust() {
    night_mode(kompozable_lambda!(|| night_mode::ThemeSetting()));
}

fn context_menu_kotlin() {
    context_menu(kompozable_lambda!(|| kotlin::FileActions("notes.txt".to_string())));
}
fn context_menu_rust() {
    context_menu(kompozable_lambda!(|| context_menu::FileActions("notes.txt".to_string())));
}

fn clipboard_watch_kotlin() {
    copied(kompozable_lambda!(|| kotlin::CopiedTexts()));
}
fn clipboard_watch_rust() {
    copied(kompozable_lambda!(|| clipboard_watch::CopiedTexts()));
}

// ---- a single instance ----------------------------------------------------------------------------------------------

fn launched_again(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.wait_for_idle();
    let launch = SecondInstance {
        args: vec!["editor".into(), "notes.txt".into(), "todo.md".into()],
        cwd: "/home/user".into(),
        activation_token: None,
    };
    assert!(rule.host().second_instance(&launch));
    rule.wait_for_idle();
    rule.on_node_with_text("Opened: notes.txt").assert_exists();
    rule.on_node_with_text("Opened: todo.md").assert_exists();
}

fn single_instance_kotlin() {
    launched_again(kompozable_lambda!(|| kotlin::OpenedFiles()));
}
fn single_instance_rust() {
    launched_again(kompozable_lambda!(|| single_instance::OpenedFiles()));
}

/// What draws the app, named (in a test: nothing has started a window's renderer, so the name is empty).
fn drawn_with(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.wait_for_idle();
    rule.on_node_with(kompoz::test::has_text("Drawn with:", true, false), false).assert_exists();
}

fn gpu_backend_kotlin() {
    drawn_with(kompozable_lambda!(|| kotlin::DrawnWith()));
}
fn gpu_backend_rust() {
    drawn_with(kompozable_lambda!(|| gpu_backend::DrawnWith()));
}

fn clipboard_kotlin() {
    copies(kompozable_lambda!(|| kotlin::ShareCode("4711".to_string())));
}
fn clipboard_rust() {
    copies(kompozable_lambda!(|| clipboard::ShareCode("4711".to_string())));
}

// ---- drag and drop --------------------------------------------------------------------------------------------------

fn drops(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let h = rule.host();
    let apple = rule.on_node_with_text("Apple").fetch_semantics_node().bounds_in_root().center();
    let basket = rule.on_node_with_text("Basket: ").fetch_semantics_node().bounds_in_root().center();
    // The mouse drags the apple into the basket (it comes over the apple first, then presses and moves).
    h.pointer_move(apple, -1, 0);
    rule.main_clock().run_current();
    h.pointer_down(apple, -1, 0, PointerType::Mouse);
    for i in 1..=8 {
        rule.advance_frame();
        h.pointer_move(apple + (basket - apple) * (i as f32 / 8.0), -1, 0);
    }
    h.pointer_up(basket, -1, 0);
    rule.wait_for_idle();
    rule.on_node_with_text("Basket: Apple").assert_exists();
    // Text dropped from another app: the platform tells the host what it may carry, then drops it.
    assert!(h.external_drag_entered(vec!["text/plain".into()]));
    let plum = DragAndDropTransferData { clip_entry: ClipEntry::with_plain_text("Plum"), ..Default::default() };
    assert!(h.external_drop(plum, basket));
    rule.wait_for_idle();
    rule.on_node_with_text("Basket: Apple, Plum").assert_exists();
}

fn dragdrop_kotlin() {
    drops(kotlin::FruitBasket);
}
fn dragdrop_rust() {
    drops(dragdrop::FruitBasket);
}

// ---- the file dialog ------------------------------------------------------------------------------------------------

/// FileKit's file dialogs, as the test gives them (in place of the platform's): what they were asked, the file they
/// answer with.
struct ChosenFile {
    asked: RefCell<Vec<FileDialogRequest>>,
    path: String,
}

impl FileDialogs for ChosenFile {
    fn show(&self, _: &dyn PlatformCallbacks, request: &FileDialogRequest, done: FileDialogDone) {
        self.asked.borrow_mut().push(request.clone());
        done(FileDialogResult::chosen(vec![self.path.clone()]));
    }
}

fn opens(name: &str, content: impl Content + 'static) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("guide-files-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("todo.md");
    std::fs::write(&path, "- write the guide").unwrap();
    let rule = KompozTestRule::new(content);
    let dialog = Rc::new(ChosenFile { asked: RefCell::default(), path: path.to_string_lossy().into_owned() });
    set_file_dialogs(Some(dialog.clone()));
    rule.on_node_with_text("Open a note").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("File: todo.md").assert_exists();
    rule.on_node_with_text("- write the guide").assert_exists();
    assert_eq!(dialog.asked.borrow()[0].r#type.extensions, ["txt", "md"]);
}

fn files_kotlin() {
    opens("kotlin", kotlin::OpenNote);
}
fn files_rust() {
    opens("rust", files::OpenNote);
}

// ---- the WebView ----------------------------------------------------------------------------------------------------

/// A page engine of the test's: the URLs it is asked to load.
struct Pages(Rc<RefCell<Vec<String>>>);

impl WebEngine for Pages {
    fn resize(&mut self, _: i32, _: i32, _: f32) {}
    fn load(&mut self, content: &kompoz::webview::WebContent) {
        if let kompoz::webview::WebContent::Url { url, .. } = content {
            self.0.borrow_mut().push(url.clone());
        }
    }
    fn go_back(&mut self) {}
    fn go_forward(&mut self) {}
    fn reload(&mut self) {}
    fn stop_loading(&mut self) {}
    fn evaluate_javascript(&mut self, _: &str, _: Option<u64>) {}
    fn apply_settings(&mut self, _: &kompoz::webview::WebSettings) {}
    fn pointer(&mut self, _: PointerKind, _: f32, _: f32, _: i32, _: kompoz::ui::input::KeyModifiers, _: i32) {}
    fn scroll(&mut self, _: f32, _: f32, _: f32, _: f32, _: kompoz::ui::input::KeyModifiers) {}
    fn key(&mut self, _: &kompoz::ui::input::KeyEvent) {}
    fn focus(&mut self, _: bool) {}
}

fn browses(content: impl Content + 'static) {
    let loaded = Rc::new(RefCell::new(Vec::new()));
    let events: Rc<RefCell<Option<EngineEvents>>> = Rc::default();
    let (l, e) = (loaded.clone(), events.clone());
    set_web_engine_factory(Some(Rc::new(move |ev: EngineEvents, _: &EngineContext| {
        *e.borrow_mut() = Some(ev);
        Some(Box::new(Pages(l.clone())) as Box<dyn WebEngine>)
    })));
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Loading…").assert_exists();
    assert_eq!(*loaded.borrow(), ["https://example.org"]);
    events.borrow().as_ref().expect("the engine's events").title_changed("Example Domain");
    rule.wait_for_idle();
    rule.on_node_with_text("Example Domain").assert_exists();
    set_web_engine_factory(None);
}

fn webview_kotlin() {
    browses(kotlin::Browser);
}
fn webview_rust() {
    browses(webview::Browser);
}

// ---- a video's window -----------------------------------------------------------------------------------------------

/// An external surface engine of the test's: its composable's events.
struct Surfaces;

impl kompoz::foundation::external_surface::ExternalSurfaceEngine for Surfaces {
    fn configure(&mut self, _: &kompoz::foundation::external_surface::ExternalSurfaceConfig) {}
    fn place(&mut self, _: IntRect, _: Option<IntRect>) {}
}

/// A platform of picture-in-picture (Android's): the parameters it entered with.
struct Pip(Rc<RefCell<Vec<PictureInPictureParams>>>);

impl PlatformCallbacks for Pip {
    fn enter_picture_in_picture(&self, params: &PictureInPictureParams) -> bool {
        self.0.borrow_mut().push(params.clone());
        true
    }
}

/// What the player was told.
type Told = Rc<RefCell<Vec<String>>>;

struct Recorder(Told);

impl video::VideoRenderer for Recorder {
    fn attach(&self, _: &AndroidSurface, width: i32, height: i32) {
        self.0.borrow_mut().push(format!("attach {width}x{height}"));
    }
    fn resize(&self, width: i32, height: i32) {
        self.0.borrow_mut().push(format!("resize {width}x{height}"));
    }
    fn detach(&self) {
        self.0.borrow_mut().push("detach".into());
    }
}

impl kotlin::VideoRenderer for Recorder {
    fn attach(&self, _: AndroidSurface, width: i32, height: i32) {
        self.0.borrow_mut().push(format!("attach {width}x{height}"));
    }
    fn resize(&self, width: i32, height: i32) {
        self.0.borrow_mut().push(format!("resize {width}x{height}"));
    }
    fn detach(&self) {
        self.0.borrow_mut().push("detach".into());
    }
}

fn plays_in_a_window(content: impl Content + 'static, told: Told) {
    use kompoz::foundation::external_surface::{
        ExternalSurfaceEngine, ExternalSurfaceEvents, set_external_surface_factory,
    };
    let events: Rc<RefCell<Option<ExternalSurfaceEvents>>> = Rc::default();
    let e = events.clone();
    set_external_surface_factory(Some(Rc::new(move |_, ev: ExternalSurfaceEvents| {
        *e.borrow_mut() = Some(ev);
        Some(Box::new(Surfaces) as Box<dyn ExternalSurfaceEngine>)
    })));
    let rule = KompozTestRule::with_viewport(content, IntSize::new(1280, 720));
    let entered = Rc::new(RefCell::new(Vec::new()));
    rule.host().set_callbacks(Rc::new(Pip(entered.clone())));
    rule.wait_for_idle();
    // The window while it is shown: brighter, landscape, immersive; its picture-in-picture's parameters the app's,
    // its source the surface's bounds.
    let h = rule.host();
    assert_eq!(h.screen_brightness(), Some(0.8));
    assert_eq!(h.requested_orientation(), ActivityInfo::SCREEN_ORIENTATION_SENSOR_LANDSCAPE);
    assert!(h.hidden_system_bars().is_some());
    let params = h.picture_in_picture_params().expect("its parameters");
    assert_eq!(params.aspect_ratio(), Some(Rational(16, 9)));
    assert!(params.is_auto_enter_enabled());
    assert_eq!(params.source_rect_hint(), Some(IntRect::new(0, 0, 1280, 720)));
    // The player given the surface as it comes, changes and goes.
    let e = events.borrow().clone().expect("the engine's events");
    rule.run_on_idle(|| e.created(AndroidSurface::new(0x1, 0x2, 0x3), 1280, 720));
    rule.run_on_idle(|| e.changed(720, 1280));
    // Picture-in-picture: asked for by the button, the controls hidden in it.
    rule.on_node_with_text("Picture in picture").perform_click();
    assert_eq!(entered.borrow().len(), 1);
    h.set_in_picture_in_picture_mode(true);
    rule.wait_for_idle();
    rule.on_node_with_text("Picture in picture").assert_does_not_exist();
    h.set_in_picture_in_picture_mode(false);
    rule.wait_for_idle();
    rule.on_node_with_text("Picture in picture").assert_exists();
    rule.run_on_idle(|| e.destroyed());
    assert_eq!(*told.borrow(), ["attach 1280x720", "resize 720x1280", "detach"]);
    drop(rule);
    set_external_surface_factory(None);
}

fn video_kotlin() {
    let told: Told = Rc::default();
    let player: Rc<dyn kotlin::VideoRenderer> = Rc::new(Recorder(told.clone()));
    plays_in_a_window(kompozable_lambda!(move || kotlin::VideoScreen(player.clone())), told);
}
fn video_rust() {
    let told: Told = Rc::default();
    let player: Rc<dyn video::VideoRenderer> = Rc::new(Recorder(told.clone()));
    plays_in_a_window(kompozable_lambda!(move || video::VideoScreen(player.clone())), told);
}

/// (stage 17 V8) The app's Android engine said once for all its players; one player made on another.
fn engine_choice(use_own: fn(), stream_player: fn() -> kompoz::media_engine::MediaPlaybackState) {
    use kompoz::media_engine::{AndroidEngine, default_android_engine, set_default_android_engine};
    use_own();
    assert_eq!(default_android_engine(), AndroidEngine::MediaCodec);
    set_default_android_engine(AndroidEngine::Auto);
    // (no engine here: the state opens nothing; made and dropped as an app's would be)
    let _ = stream_player;
}

fn media_engine_kotlin() {
    engine_choice(kotlin::use_own_engine, kotlin::stream_player);
}
fn media_engine_rust() {
    engine_choice(media_engine::use_own_engine, media_engine::stream_player);
}

/// (stage 21) A playlist's crossfade set from a setting's seconds, and taken off (0: gapless, back to back).
fn crossfade_setting(set: fn(kompoz::media_engine::MediaPlaybackState, i64)) {
    use kompoz::media_engine::{CrossfadeCurve, create_media_playback_state};
    let player = kompoz::named_args!(create_media_playback_state());
    set(player.clone(), 4);
    let crossfade = player.crossfade().expect("a crossfade");
    assert_eq!((crossfade.duration_ms, crossfade.curve), (4000, CrossfadeCurve::EQUAL_POWER));
    set(player.clone(), 0);
    assert_eq!(player.crossfade(), None);
}

fn crossfade_kotlin() {
    crossfade_setting(kotlin::set_crossfade);
}
fn crossfade_rust() {
    crossfade_setting(crossfade::set_crossfade);
}

/// (stage 18) A player that asks for KompozR's own decoders: the engine is made with that mode.
fn decoder_choice(library_player: fn() -> kompoz::media_engine::MediaPlaybackState) {
    use kompoz::media_engine::ExtensionRendererMode;
    use kompoz::media_engine::engine::{EngineConfig, PlaybackEngine, UnavailableEngine, set_playback_engine_factory};
    let asked = Rc::new(Cell::new(None));
    let seen = asked.clone();
    set_playback_engine_factory(Some(Rc::new(move |config: &EngineConfig| {
        seen.set(Some(config.extension_renderer_mode));
        Rc::new(UnavailableEngine::new("none here")) as Rc<dyn PlaybackEngine>
    })));
    // (a host's UI thread, whose dispatcher the player runs on)
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    let player = library_player();
    assert_eq!(asked.get(), Some(ExtensionRendererMode::PREFER));
    player.dispose();
    drop(rule);
    set_playback_engine_factory(None);
}

fn software_decoders_kotlin() {
    decoder_choice(kotlin::library_player);
}
fn software_decoders_rust() {
    decoder_choice(software_decoders::library_player);
}

/// (stage 17 P1) A gallery's caption of a video, from the file itself.
fn captions<C: Content + 'static>(caption: fn(String) -> C) {
    let media =
        |name: &str| format!("{}/../../../crates/libs/kompoz-media/tests/media/{name}", env!("CARGO_MANIFEST_DIR"));
    for (name, text) in [
        ("hdr10plus.mp4", "128 × 96, 1 s, HDR10+"),
        ("dv-p81.mkv", "128 × 96, 1 s, Dolby Vision 8"),
        ("rotated.mp4", "48 × 64, 1 s, SDR"),
        ("no-such-file.mp4", "Not a media file"),
    ] {
        let rule = KompozTestRule::new(caption(media(name)));
        // (read off the UI thread)
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while rule.on_all_nodes_with_text(text).fetch_semantics_nodes().is_empty() {
            assert!(std::time::Instant::now() < end, "{name}: no caption {text}");
            std::thread::sleep(std::time::Duration::from_millis(10));
            rule.wait_for_idle();
        }
    }
}

fn media_probe_kotlin() {
    captions(|uri| kompozable_lambda!(move || kotlin::VideoCaption(uri.clone())));
    drop(kotlin::is_hdr_online(String::new(), String::new()));
}
fn media_probe_rust() {
    captions(|uri| kompozable_lambda!(move || media_probe::VideoCaption(uri.clone())));
    let _ = media_probe::is_hdr_online;
}

/// (stage 20) A gallery's cover of a video (the key frame nearest its first second, KompozR's decoders on the
/// headless platform), "No video" for a file that isn't there; a seek bar's preview, fitted.
fn covers<C: Content + 'static, F: std::future::Future<Output = Option<ImageBitmap>> + 'static>(
    cover: fn(String) -> C,
    preview: fn(String, i64) -> F,
) {
    kompoz::media_engine::engine::set_playback_engine_factory(None);
    let media =
        |name: &str| format!("{}/../../../crates/libs/kompoz-media/tests/media/{name}", env!("CARGO_MANIFEST_DIR"));
    let wait = |rule: &KompozTestRule, what: &str, found: &dyn Fn(&KompozTestRule) -> bool| {
        // (decoded off the UI thread)
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !found(rule) {
            assert!(std::time::Instant::now() < end, "no {what}");
            std::thread::sleep(std::time::Duration::from_millis(10));
            rule.wait_for_idle();
        }
    };
    let rule = KompozTestRule::new(cover(media("sw-vp9.webm")));
    wait(&rule, "cover", &|r| !r.on_all_nodes_with_content_description("Cover").fetch_semantics_nodes().is_empty());
    drop(rule);
    let rule = KompozTestRule::new(cover(media("no-such-file.mp4")));
    wait(&rule, "\"No video\"", &|r| !r.on_all_nodes_with_text("No video").fetch_semantics_nodes().is_empty());
    rule.on_node_with_content_description("Cover").assert_does_not_exist();
    drop(rule);
    let got: Rc<RefCell<Option<Option<ImageBitmap>>>> = Rc::default();
    let g = got.clone();
    let uri = media("sw-vp9.webm");
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (g, uri) = (g.clone(), uri.clone());
        LaunchedEffect((), async move {
            *g.borrow_mut() = Some(preview(uri, 1_250).await);
        });
    }));
    wait(&rule, "preview", &|_| got.borrow().is_some());
    let frame = got.borrow().clone().flatten().expect("a preview");
    assert_eq!((frame.width(), frame.height()), (160, 96), "160 px wide: as it is");
    drop(rule);
}

fn video_cover_kotlin() {
    covers(|uri| kompozable_lambda!(move || kotlin::VideoCover(uri.clone())), kotlin::seek_preview);
}
fn video_cover_rust() {
    covers(|uri| kompozable_lambda!(move || video_cover::VideoCover(uri.clone())), video_cover::seek_preview);
}

// ---- JSON: a local API's line built and its answer read ------------------------------------------------------------

/// Konrul's request on one line, and its answer's devices read; the answer written for people.
fn konrul_lines(
    request_line: impl Fn(i32, &str, bool) -> String,
    device_names: impl Fn(&str) -> Vec<String>,
    pretty: impl Fn(&str) -> String,
) {
    assert_eq!(request_line(7, "devices", true), r#"{"id":7,"method":"devices","params":{"visibleOnly":true}}"#);
    let answer = r#"{"id":7,"result":[{"name":"Kasım's phone","id":"a1"},{"id":"b2"}]}"#;
    assert_eq!(device_names(answer), ["Kasım's phone", "?"]);
    assert!(device_names(r#"{"id":7,"error":{"code":-32601}}"#).is_empty());
    assert_eq!(
        pretty(r#"{"a":[1,{}],"b":null}"#),
        "{\n    \"a\": [\n        1,\n        {}\n    ],\n    \"b\": null\n}"
    );
}

fn json_kotlin() {
    konrul_lines(
        |id, method, visible| kotlin::request_line(id, method.to_string(), visible),
        |answer| kotlin::device_names(answer.to_string()),
        |answer| kotlin::pretty(answer.to_string()),
    );
}
fn json_rust() {
    konrul_lines(json::request_line, json::device_names, json::pretty);
}

// ---- another app's content provider called ---------------------------------------------------------------------------

/// Konrul's provider, a fake of the test's: its status asked off the UI thread and shown; with no Konrul (no
/// provider of the authority), what the screen says then.
fn konrul_status(kotlin: bool) {
    use kompoz::ui::content_resolver::{FakeContentProviders, set_content_resolver_backend};
    let fake = FakeContentProviders::new();
    fake.add_provider("com.plyg.airlink.api", |method, arg, _| {
        assert_eq!(method, "request");
        assert!(arg.is_some_and(|a| a.contains(r#""method":"status""#)), "{arg:?}");
        let answer = Bundle::new();
        answer.put_string("response", Some(r#"{"id":1,"result":"ready"}"#.to_string()));
        Ok(Some(answer))
    });
    let wait_for = |rule: &KompozTestRule, text: &str| {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while rule.on_all_nodes_with_text(text).fetch_semantics_nodes().is_empty() {
            assert!(std::time::Instant::now() < end, "no {text}");
            std::thread::sleep(std::time::Duration::from_millis(10));
            rule.wait_for_idle();
        }
    };
    let status = move || {
        KompozTestRule::new(kompozable_lambda!(move || {
            if kotlin { kotlin::KonrulStatus() } else { provider_call::KonrulStatus() }
        }))
    };
    set_content_resolver_backend(Some(fake.clone()));
    let rule = status();
    wait_for(&rule, "ready");
    assert_eq!(fake.calls().len(), 1);
    drop(rule);
    set_content_resolver_backend(Some(FakeContentProviders::new()));
    let rule = status();
    wait_for(&rule, "Konrul isn't there");
    drop(rule);
    set_content_resolver_backend(None);
}

fn provider_call_kotlin() {
    konrul_status(true);
}
fn provider_call_rust() {
    konrul_status(false);
}

// ---- the authentication prompt --------------------------------------------------------------------------------------

/// The platform's prompt: what comes of it, the test's (kompoz-authentication's backend).
struct Prompt(std::sync::Mutex<AuthenticationResult>);

impl kompoz::authentication::PlatformAuthentication for Prompt {
    fn availability(
        &self,
        _: AllowedAuthenticators,
        answer: kompoz::authentication::AuthenticationAnswer<AuthenticationAvailability>,
    ) {
        answer.give(AuthenticationAvailability::Available);
    }
    fn authenticate(
        &self,
        request: &AuthenticationRequest,
        answer: kompoz::authentication::AuthenticationAnswer<AuthenticationResult>,
    ) -> Option<kompoz::authentication::AuthenticationCancel> {
        assert_eq!(request.title, "Show the note");
        answer.give(self.0.lock().unwrap().clone());
        None
    }
}

fn locked_note(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let lockout = AuthenticationResult::failed(AuthenticationFailure::Lockout, "");
    let prompt = std::sync::Arc::new(Prompt(std::sync::Mutex::new(lockout)));
    kompoz::authentication::set_authentication_backend(Some(prompt.clone()));
    let click = |text: &str| {
        rule.on_node_with_text(text).perform_click();
        rule.wait_for_idle();
    };
    click("Unlock");
    rule.on_node_with_text("Not unlocked: Lockout").assert_exists();
    *prompt.0.lock().unwrap() = AuthenticationResult::Succeeded;
    click("Unlock");
    rule.on_node_with_text("the secret").assert_exists();
    assert!(rule.host().secure_window());
    rule.host().set_top_resumed_activity(false, false);
    rule.wait_for_idle();
    rule.on_node_with_text("•••").assert_exists();
    click("Lock");
    assert!(!rule.host().secure_window());
    kompoz::authentication::set_authentication_backend(None);
}

fn authentication_kotlin() {
    locked_note(kompozable_lambda!(|| kotlin::LockedNote("the secret".to_string())));
}
fn authentication_rust() {
    locked_note(kompozable_lambda!(|| authentication::LockedNote("the secret".to_string())));
}

// ---- the secret store -----------------------------------------------------------------------------------------------

/// The token saved, read, deleted, read again, in the test's memory backend (the worker thread answers: waited for).
fn token_box(content: impl Content + 'static) {
    let backend = std::sync::Arc::new(kompoz::secrets::MemorySecretBackend::new());
    kompoz::secrets::set_secret_backend(Some(backend.clone()));
    let rule = KompozTestRule::new(content);
    let step = |button: &str, then: &str| {
        rule.on_node_with_text(button).perform_click();
        rule.wait_until(|| rule.drawn_texts().iter().any(|t| t == then));
    };
    step("Read", "Token: none");
    step("Save", "Saved");
    assert_eq!(backend.len(), 1);
    step("Read", "Token: abc123");
    step("Delete", "Deleted");
    step("Delete", "Nothing to delete");
    assert!(backend.is_empty());
    kompoz::secrets::set_secret_backend(None);
}

fn secrets_kotlin() {
    token_box(kompozable_lambda!(|| kotlin::TokenBox()));
}
fn secrets_rust() {
    token_box(kompozable_lambda!(|| secrets::TokenBox()));
}

// ---- the app's settings: DataStore ----------------------------------------------------------------------------------

/// The settings shown from a file written before (a store of the test's in a folder of its own), changed by the
/// buttons (a key set, one incremented, one removed), each change in the file.
fn settings_screen<C: Content + 'static>(name: &str, content: impl FnOnce(DataStore<Preferences>) -> C) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("guide-datastore").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.preferences_pb");
    let store = |file: &std::path::Path| {
        let file = file.to_path_buf();
        PreferenceDataStoreFactory::create(None, Vec::new(), move || file.clone())
    };
    {
        let first = store(&file);
        kompoz::resources::run_blocking(first.edit(|p| p.set(&int_preferences_key("grid_columns"), 4)));
    }
    let settings = store(&file);
    let rule = KompozTestRule::new(content(settings.clone()));
    let shown = |text: &str| rule.wait_until(|| rule.drawn_texts().iter().any(|t| t == text));
    shown("4 columns");
    shown("Dark theme: off");
    rule.on_node_with_text("Dark theme: off").perform_click();
    shown("Dark theme: on");
    rule.on_node_with_text("4 columns").perform_click();
    shown("5 columns");
    rule.on_node_with_text("Reset the columns").perform_click();
    shown("3 columns");
    let prefs = kompoz::resources::run_blocking(settings.data().first());
    assert_eq!(prefs.get(&boolean_preferences_key("dark_theme")), Some(true));
    assert_eq!(prefs.get(&int_preferences_key("grid_columns")), None);
    // (in the file, in DataStore's format: the one preference left)
    assert_eq!(std::fs::read(&file).unwrap(), b"\x0a\x10\x0a\x0adark_theme\x12\x02\x08\x01");
}

fn datastore_kotlin() {
    settings_screen("kotlin", |s| kompozable_lambda!(move || kotlin::SettingsScreen(s.clone())));
}
fn datastore_rust() {
    settings_screen("rust", |s| kompozable_lambda!(move || datastore::SettingsScreen(s.clone())));
}

/// (stage 19) mpv's player: its controls there; where libmpv loads, a test source played (no sound: lavfi's
/// pattern), its length shown as mpv tells it; where it doesn't, the player saying why in its place.
fn mpv_plays(content: impl kompoz::runtime::Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Subtitles").assert_exists();
    match kompoz::mpv::mpv_unavailable_reason() {
        Some(why) => {
            rule.on_node_with_text(&why).assert_exists();
        }
        None => {
            // (mpv's events read on the UI thread, the length shown as they come; lavfi's 3 s are 2.96: shown as 2)
            let shown = || named_args!(rule.on_all_nodes_with_text("/ 2 s", substring = true)).len() == 1;
            let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while !shown() && std::time::Instant::now() < end {
                rule.wait_for_idle();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(shown(), "the length isn't shown: {:?}", rule.drawn_texts());
        }
    }
}

const TEST_SOURCE: &str = "av://lavfi:testsrc2=size=320x180:rate=25:duration=3";

fn mpv_kotlin() {
    mpv_plays(kompozable_lambda!(|| kotlin::MpvScreen(TEST_SOURCE.to_string())));
}
fn mpv_rust() {
    mpv_plays(kompozable_lambda!(|| mpv::MpvScreen(TEST_SOURCE.to_string())));
}

/// (stage 19) A folder's events, a file shown in its folder, the user's Downloads: the test's own backends (what a
/// platform gives); the window's full screen: a window state of the test's.
mod desktop {
    use kompoz::ui::folder_watch::{FolderEventSink, FolderWatchBackend, FolderWatchError, FolderWatchHandle};
    use kompoz::ui::shell::{ShellAnswer, ShellBackend};
    use kompoz::ui::user_dirs::{UserDirectory, UserDirsBackend};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    #[derive(Default)]
    pub struct Folders(pub Mutex<Vec<FolderEventSink>>);
    struct Watch;
    impl FolderWatchHandle for Watch {}
    impl FolderWatchBackend for Folders {
        fn watch(
            &self,
            _: &Path,
            _: bool,
            sink: FolderEventSink,
        ) -> Result<Box<dyn FolderWatchHandle>, FolderWatchError> {
            self.0.lock().unwrap().push(sink);
            Ok(Box::new(Watch))
        }
    }

    pub struct Dirs;
    impl UserDirsBackend for Dirs {
        fn directory(&self, dir: UserDirectory) -> Option<PathBuf> {
            (dir == UserDirectory::Downloads).then(|| PathBuf::from("/home/test/Downloads"))
        }
    }

    #[derive(Default)]
    pub struct Shell(pub std::cell::RefCell<Vec<PathBuf>>);
    impl ShellBackend for Shell {
        fn show_in_folder(&self, paths: &[PathBuf], answer: ShellAnswer) {
            self.0.borrow_mut().extend(paths.iter().cloned());
            answer.give(Ok(()));
        }
        fn open(&self, _: &str, answer: ShellAnswer) {
            answer.give(Ok(()));
        }
    }
}

fn inbox(kotlin: bool) {
    use kompoz::ui::folder_watch::{FolderEvent, set_folder_watch_backend};
    use kompoz::ui::window::{WindowFullscreen, WindowPlacement, WindowState};
    let folders = std::sync::Arc::new(desktop::Folders::default());
    set_folder_watch_backend(Some(folders.clone()));
    kompoz::ui::user_dirs::set_user_dirs_backend(Some(std::sync::Arc::new(desktop::Dirs)));
    let shell = Rc::new(desktop::Shell::default());
    kompoz::ui::shell::set_shell_backend(Some(shell.clone()));
    let state = WindowState::default();
    let fullscreen = WindowFullscreen::new(state.clone(), true);
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        KompozitionLocalProvider(&[LocalWindowFullscreen.provides(fullscreen.clone())], move || {
            if kotlin {
                kotlin::Inbox("/inbox".to_string());
            } else {
                desktop_services::Inbox("/inbox".to_string());
            }
        });
    }));
    // (a text drawn on several lines (a long temporary path: Windows') read whole, spaces aside; a slow machine given
    // five of the rule's waits; what was drawn told if it never shows)
    let squeezed = |t: &str| t.split_whitespace().collect::<String>();
    let drawn = || squeezed(&rule.drawn_texts().concat());
    let shows = |text: &str| {
        for _ in 0..5 {
            let waited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                rule.wait_until(|| drawn().contains(&squeezed(text)))
            }));
            if waited.is_ok() {
                return;
            }
        }
        panic!("{text:?} isn't shown; drawn: {:?}", rule.drawn_texts());
    };
    shows("Downloads: /home/test/Downloads");
    let sink = folders.0.lock().unwrap().first().cloned().expect("the folder watched");
    // (a file that is there: one shown in its folder must be)
    let dir = std::env::temp_dir().join(format!("kompozr-guide-inbox-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.txt");
    std::fs::write(&file, "a").unwrap();
    sink.send(FolderEvent::Created(file.clone()));
    sink.send(FolderEvent::Modified(file.clone()));
    shows(&format!("Added {}", file.display()));
    assert!(!rule.drawn_texts().iter().any(|t| t.starts_with("Changed")), "a burst's events joined");
    rule.on_node_with_text("Show the newest").perform_click();
    shows("Shown");
    assert_eq!(*shell.0.borrow(), [file]);
    rule.on_node_with_text("Full screen").perform_click();
    shows("Leave full screen");
    assert_eq!(state.placement(), WindowPlacement::Fullscreen);
    rule.on_node_with_text("Leave full screen").perform_click();
    shows("Full screen");
    assert_eq!(state.placement(), WindowPlacement::Floating);
    drop(rule);
    let _ = std::fs::remove_dir_all(&dir);
    set_folder_watch_backend(None);
    kompoz::ui::user_dirs::set_user_dirs_backend(None);
    kompoz::ui::shell::set_shell_backend(None);
}

fn desktop_services_kotlin() {
    inbox(true);
}
fn desktop_services_rust() {
    inbox(false);
}

/// Android's apps, as its backend answers (the test's): the gallery installed while `installed` says so.
struct Apps {
    installed: Cell<bool>,
    sent: Rc<Cell<u32>>,
}

impl kompoz::ui::shell::ShellBackend for Apps {
    fn show_in_folder(&self, _: &[std::path::PathBuf], answer: kompoz::ui::shell::ShellAnswer) {
        answer.give(Err(ShellError::Unsupported));
    }
    fn open(&self, _: &str, answer: kompoz::ui::shell::ShellAnswer) {
        answer.give(Err(ShellError::Unsupported));
    }
    fn open_app(&self, package_name: &str) -> OpenAppResult {
        assert_eq!(package_name, "com.example.gallery");
        assert!(self.sent.get() > 0, "the message sent first");
        if self.installed.get() { OpenAppResult::Opened } else { OpenAppResult::NotFound }
    }
}

fn show_in_gallery(kotlin: bool) {
    let sent = Rc::new(Cell::new(0));
    let apps = Rc::new(Apps { installed: Cell::new(false), sent: sent.clone() });
    let counter = sent.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let counter = counter.clone();
        let send = move || counter.set(counter.get() + 1);
        if kotlin {
            kotlin::ShowInGallery(send);
        } else {
            open_app::ShowInGallery(send);
        }
    }));
    // A platform without apps by package name (the desktop's: no backend): the user told to open it.
    kompoz::ui::shell::set_shell_backend(None);
    rule.on_node_with_text("Show in the gallery").perform_click();
    rule.on_node_with_text("Open the gallery yourself").assert_exists();
    // Android, the gallery not installed (or not visible to the app), then installed: brought to the front.
    kompoz::ui::shell::set_shell_backend(Some(apps.clone()));
    rule.on_node_with_text("Show in the gallery").perform_click();
    rule.on_node_with_text("Install the gallery to see it there").assert_exists();
    apps.installed.set(true);
    rule.on_node_with_text("Show in the gallery").perform_click();
    rule.wait_for_idle();
    assert!(!rule.drawn_texts().iter().any(|t| t.contains("gallery") && t != "Show in the gallery"));
    assert_eq!(sent.get(), 3);
    drop(rule);
    kompoz::ui::shell::set_shell_backend(None);
}

fn open_app_kotlin() {
    show_in_gallery(true);
}
fn open_app_rust() {
    show_in_gallery(false);
}

/// The system's apps for a file, as a backend of the test's answers: a viewer the default, a painter beside it.
#[derive(Default)]
struct OpenWithApps {
    default: std::sync::Mutex<String>,
    opened: std::sync::Mutex<Vec<(String, Vec<std::path::PathBuf>)>>,
    chooser: std::sync::atomic::AtomicBool,
}

impl kompoz::open_with::OpenWithBackend for OpenWithApps {
    fn is_available(&self, _: OpenWithFeature) -> bool {
        true
    }
    fn apps_for(&self, path: Option<&std::path::Path>, mime_type: &str) -> Result<Vec<AppInfo>, OpenWithError> {
        assert!(path.is_some_and(|p| p.is_absolute()));
        assert_eq!(mime_type, "image/png");
        let default = self.default.lock().unwrap().clone();
        let app =
            |id: &str, name: &str| AppInfo { id: id.into(), name: name.into(), icon: None, is_default: id == default };
        let mut apps = vec![app("org.example.Viewer", "Viewer"), app("org.example.Painter", "Painter")];
        apps.sort_by_key(|a| !a.is_default);
        Ok(apps)
    }
    fn open_with(&self, app_id: &str, paths: &[std::path::PathBuf], _: &[String]) -> Result<(), OpenWithError> {
        self.opened.lock().unwrap().push((app_id.to_string(), paths.to_vec()));
        Ok(())
    }
    fn choose_app_for(&self, _: &std::path::Path, _: &str) -> Result<(), OpenWithError> {
        self.chooser.store(true, std::sync::atomic::Ordering::SeqCst);
        Err(OpenWithError::Cancelled)
    }
    fn set_default_app(&self, app_id: &str, mime_type: &str) -> Result<(), OpenWithError> {
        assert_eq!(mime_type, "image/png");
        *self.default.lock().unwrap() = app_id.to_string();
        Ok(())
    }
}

fn open_with_list(kotlin: bool) {
    let apps = std::sync::Arc::new(OpenWithApps::default());
    *apps.default.lock().unwrap() = "org.example.Viewer".to_string();
    kompoz::open_with::set_open_with_backend(Some(apps.clone()));
    let dir = std::env::temp_dir().join(format!("kompozr-guide-open-with-{}-{kotlin}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cat.png");
    std::fs::write(&file, b"\x89PNG\r\n\x1a\n").unwrap();
    let path = file.to_string_lossy().into_owned();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if kotlin {
            kotlin::OpenWithList(path.clone());
        } else {
            open_with::OpenWithList(path.clone());
        }
    }));
    let shows = |text: &str| {
        for _ in 0..5 {
            let waited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                rule.wait_until(|| rule.drawn_texts().iter().any(|t| t == text))
            }));
            if waited.is_ok() {
                return;
            }
        }
        panic!("{text:?} isn't shown; drawn: {:?}", rule.drawn_texts());
    };
    shows("Viewer (default)");
    shows("Painter");
    rule.on_node_with_text("Painter").perform_click();
    shows("Opened with Painter");
    assert_eq!(*apps.opened.lock().unwrap(), [("org.example.Painter".to_string(), vec![file.clone()])]);
    rule.on_node_with_text("Always use Painter").perform_click();
    shows("Painter opens these now");
    shows("Painter (default)");
    assert_eq!(*apps.default.lock().unwrap(), "org.example.Painter");
    // (the system's chooser closed without a choice)
    rule.on_node_with_text("Another app…").perform_click();
    shows("No other app chosen");
    assert!(apps.chooser.load(std::sync::atomic::Ordering::SeqCst), "the system's chooser shown");
    drop(rule);
    kompoz::open_with::set_open_with_backend(None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// (stage 21) The system's trash, as a backend of the test's keeps it: the files it is given moved into a folder of
/// its own, put back (or refused where their place is taken), deleted, emptied.
#[derive(Default)]
struct TestTrash {
    /// Each item, and its file in the test's trash folder.
    items: std::sync::Mutex<Vec<(TrashItem, std::path::PathBuf)>>,
    folder: std::path::PathBuf,
}

impl kompoz::trash::TrashBackend for TestTrash {
    fn is_available(&self, _: TrashFeature) -> bool {
        true
    }
    fn move_to_trash(&self, paths: &[std::path::PathBuf]) -> Result<(), TrashError> {
        let mut items = self.items.lock().unwrap();
        for path in paths {
            let kept = self.folder.join(items.len().to_string());
            std::fs::rename(path, &kept).map_err(|e| TrashError::Failed(e.to_string()))?;
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let item = TrashItem {
                id: kept.to_string_lossy().into_owned(),
                name,
                original_path: Some(path.clone()),
                deleted_at: Some(items.len() as i64),
                size: None,
                is_directory: false,
            };
            items.insert(0, (item, kept));
        }
        Ok(())
    }
    fn items(&self) -> Result<Vec<TrashItem>, TrashError> {
        Ok(self.items.lock().unwrap().iter().map(|(i, _)| i.clone()).collect())
    }
    fn restore(&self, item: &TrashItem, to: Option<&std::path::Path>) -> Result<std::path::PathBuf, TrashError> {
        let mut items = self.items.lock().unwrap();
        let at = items.iter().position(|(i, _)| i.id == item.id).ok_or(TrashError::NoSuchItem(item.id.clone()))?;
        let to = to.map(|p| p.to_path_buf()).or_else(|| item.original_path.clone()).unwrap();
        if to.exists() {
            return Err(TrashError::AlreadyExists(to));
        }
        let (_, kept) = items.remove(at);
        std::fs::rename(kept, &to).unwrap();
        Ok(to)
    }
    fn delete_permanently(&self, gone: &[TrashItem]) -> Result<(), TrashError> {
        let mut items = self.items.lock().unwrap();
        for item in gone {
            let at = items.iter().position(|(i, _)| i.id == item.id).ok_or(TrashError::NoSuchItem(item.id.clone()))?;
            std::fs::remove_file(items.remove(at).1).unwrap();
        }
        Ok(())
    }
    fn empty(&self) -> Result<(), TrashError> {
        for (_, kept) in self.items.lock().unwrap().drain(..) {
            std::fs::remove_file(kept).unwrap();
        }
        Ok(())
    }
}

fn trash_place(kotlin: bool) {
    let dir = std::env::temp_dir().join(format!("kompozr-guide-trash-{}-{kotlin}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("trash")).unwrap();
    let trash = std::sync::Arc::new(TestTrash { folder: dir.join("trash"), ..TestTrash::default() });
    kompoz::trash::set_trash_backend(Some(trash.clone()));
    let file = dir.join("notes.txt");
    std::fs::write(&file, "first").unwrap();
    let path = file.to_string_lossy().into_owned();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if kotlin {
            kotlin::TrashPlace(path.clone());
        } else {
            trash::TrashPlace(path.clone());
        }
    }));
    // (a long status wraps — where depends on the temporary path's length — and a line broken at a space drops it:
    // its lines joined, the spaces left out of the comparison)
    let bare = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let shows = |text: &str| {
        let want = bare(text);
        for _ in 0..5 {
            let waited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                rule.wait_until(|| {
                    let drawn = rule.drawn_texts();
                    (0..drawn.len()).any(|i| (i + 1..=drawn.len()).any(|j| bare(&drawn[i..j].concat()) == want))
                })
            }));
            if waited.is_ok() {
                return;
            }
        }
        panic!("{text:?} isn't shown; drawn: {:?}", rule.drawn_texts());
    };
    rule.on_node_with_text("Move to Trash").perform_click();
    shows("Moved to the trash");
    shows("Restore notes.txt");
    assert!(!file.exists());
    // Its place taken meanwhile: put back beside it, under another name.
    std::fs::write(&file, "second").unwrap();
    rule.on_node_with_text("Restore notes.txt").perform_click();
    let other = format!("{} (restored)", file.display());
    shows(&format!("Restored as {other}"));
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "first");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "second");
    // Deleted for good; then emptied.
    rule.on_node_with_text("Move to Trash").perform_click();
    shows("Delete notes.txt");
    rule.on_node_with_text("Delete notes.txt").perform_click();
    shows("Deleted notes.txt");
    assert!(trash.items.lock().unwrap().is_empty());
    std::fs::rename(&other, &file).unwrap();
    rule.on_node_with_text("Move to Trash").perform_click();
    shows("Empty Trash");
    rule.on_node_with_text("Empty Trash").perform_click();
    shows("Emptied");
    assert!(trash.items.lock().unwrap().is_empty());
    assert_eq!(std::fs::read_dir(dir.join("trash")).unwrap().count(), 0);
    drop(rule);
    kompoz::trash::set_trash_backend(None);
    let _ = std::fs::remove_dir_all(&dir);
}

fn trash_kotlin() {
    trash_place(true);
}
fn trash_rust() {
    trash_place(false);
}

fn open_with_kotlin() {
    open_with_list(true);
}
fn open_with_rust() {
    open_with_list(false);
}

/// The desktop's pieces, as backends of the test's answer: Konsole the terminal, the desktop's wallpaper settable
/// (not the lock screen's alone), the wake locks written down, the file manager's requests sent by the test.
#[derive(Default)]
struct Shell {
    opened: std::sync::Mutex<Vec<std::path::PathBuf>>,
    wallpapers: std::sync::Mutex<Vec<(std::path::PathBuf, WallpaperTarget)>>,
    on_request: std::sync::Mutex<Option<kompoz::file_manager_service::FileManagerRequestHandler>>,
}

impl kompoz::terminal::TerminalBackend for Shell {
    fn is_available(&self) -> bool {
        true
    }
    fn terminal(&self) -> Option<TerminalApp> {
        Some(TerminalApp { name: "Konsole".into(), program: "konsole".into() })
    }
    fn open(&self, directory: &std::path::Path) -> Result<(), TerminalError> {
        self.opened.lock().unwrap().push(directory.to_path_buf());
        Ok(())
    }
}

impl kompoz::wallpaper::WallpaperBackend for Shell {
    fn supports(&self, target: WallpaperTarget) -> bool {
        target != WallpaperTarget::LockScreen
    }
    fn set(&self, path: &std::path::Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
        self.wallpapers.lock().unwrap().push((path.to_path_buf(), target));
        Ok(())
    }
}

/// The file manager's name held while the service is (the test's: nothing on a bus).
struct Served;

impl kompoz::file_manager_service::ServedFileManager for Served {
    fn is_serving(&self) -> bool {
        true
    }
}

impl kompoz::file_manager_service::FileManagerServiceBackend for Shell {
    fn is_available(&self) -> bool {
        true
    }
    fn serve(
        &self,
        _: bool,
        on_request: kompoz::file_manager_service::FileManagerRequestHandler,
    ) -> Result<Box<dyn kompoz::file_manager_service::ServedFileManager>, FileManagerServiceError> {
        *self.on_request.lock().unwrap() = Some(on_request);
        Ok(Box::new(Served))
    }
}

fn shell_actions(kotlin: bool) {
    let shell = std::sync::Arc::new(Shell::default());
    let locks = std::sync::Arc::new(kompoz::wake_lock::FakeWakeLocks::new());
    kompoz::terminal::set_terminal_backend(Some(shell.clone()));
    kompoz::wallpaper::set_wallpaper_backend(Some(shell.clone()));
    kompoz::wake_lock::set_wake_lock_backend(Some(locks.clone()));
    kompoz::file_manager_service::set_file_manager_service_backend(Some(shell.clone()));
    let dir = std::env::temp_dir().join(format!("kompozr-guide-shell-{}-{kotlin}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let picture = dir.join("dune.jpg");
    std::fs::write(&picture, b"\xff\xd8\xff").unwrap();
    let (folder, file) = (dir.to_string_lossy().into_owned(), picture.to_string_lossy().into_owned());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if kotlin {
            kotlin::ShellActions(folder.clone(), file.clone());
        } else {
            desktop_shell::ShellActions(folder.clone(), file.clone());
        }
    }));
    let shows = |text: &str| {
        for _ in 0..5 {
            let waited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                rule.wait_until(|| rule.drawn_texts().iter().any(|t| t == text))
            }));
            if waited.is_ok() {
                return;
            }
        }
        panic!("{text:?} isn't shown; drawn: {:?}", rule.drawn_texts());
    };
    rule.on_node_with_text("Open Konsole here").perform_click();
    shows("Terminal opened");
    assert_eq!(*shell.opened.lock().unwrap(), std::slice::from_ref(&dir));
    // (the lock screen alone not offered: this desktop doesn't let an app set it)
    rule.on_node_with_text("Set as wallpaper: Desktop").assert_exists();
    assert!(!rule.drawn_texts().iter().any(|t| t == "Set as wallpaper: LockScreen"));
    rule.on_node_with_text("Set as wallpaper: Both").perform_click();
    shows("Wallpaper set: Both");
    assert_eq!(*shell.wallpapers.lock().unwrap(), [(picture.clone(), WallpaperTarget::Both)]);
    rule.on_node_with_text("Keep awake while copying").perform_click();
    shows("Kept awake");
    assert_eq!(locks.held(), ["Copying the photos"]);
    rule.on_node_with_text("Done copying").perform_click();
    shows("Copy done");
    assert!(locks.held().is_empty());
    // (another app's "show in folder", as the desktop's bus would give it)
    let request = FileManagerRequest {
        kind: FileManagerRequestKind::ShowItems,
        uris: vec!["file:///home/me/My%20Photos/dune.jpg".into()],
        activation_token: None,
    };
    (shell.on_request.lock().unwrap().as_ref().expect("served"))(request);
    shows("Asked to show /home/me/My Photos/dune.jpg");
    drop(rule);
    kompoz::terminal::set_terminal_backend(None);
    kompoz::wallpaper::set_wallpaper_backend(None);
    kompoz::wake_lock::set_wake_lock_backend(None);
    kompoz::file_manager_service::set_file_manager_service_backend(None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// (stage 21) A file's extras: the thumbnail cache a folder of the test's (never the user's), the privileged helper
/// and the shortcuts backends of the test's writing down what they are asked.
#[derive(Default)]
struct Extras {
    ran: std::sync::Mutex<Vec<(std::path::PathBuf, Vec<String>)>>,
    pinned: std::sync::Mutex<Vec<ShortcutInfo>>,
}

impl kompoz::privileged::PrivilegedBackend for Extras {
    fn is_available(&self, _: PrivilegedFeature) -> bool {
        true
    }
    fn run(&self, program: &std::path::Path, args: &[String], _: &[u8]) -> Result<HelperOutput, PrivilegedError> {
        self.ran.lock().unwrap().push((program.to_path_buf(), args.to_vec()));
        Ok(HelperOutput { exit_code: 0, stdout: Vec::new(), stderr: Vec::new() })
    }
    fn check(&self, _: &str, _: bool) -> Result<Authorization, PrivilegedError> {
        Ok(Authorization::Authorized)
    }
}

impl kompoz::shortcuts::ShortcutsBackend for Extras {
    fn is_supported(&self) -> bool {
        true
    }
    fn request_pin(&self, shortcut: &ShortcutInfo) -> Result<(), ShortcutError> {
        self.pinned.lock().unwrap().push(shortcut.clone());
        Ok(())
    }
    fn remove(&self, id: &str) -> Result<(), ShortcutError> {
        Err(ShortcutError::NotFound(id.to_string()))
    }
}

fn waits_for(rule: &KompozTestRule, text: &str) {
    for _ in 0..5 {
        let waited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            rule.wait_until(|| rule.drawn_texts().iter().any(|t| t == text))
        }));
        if waited.is_ok() {
            return;
        }
    }
    panic!("{text:?} isn't shown; drawn: {:?}", rule.drawn_texts());
}

fn file_extras_row(kotlin: bool) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("guide-file-extras-{kotlin}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (photo, helper) = (dir.join("dune.jpg"), dir.join("set-owner"));
    std::fs::write(&photo, b"\xff\xd8\xff").unwrap();
    std::fs::write(&helper, b"#!/bin/sh\n").unwrap();
    let cache = kompoz::thumbnails::freedesktop::ThumbnailCache::at(dir.join("thumbnails"));
    let picture = ThumbnailImage { width: 2, height: 2, rgba: vec![255; 16] };
    cache.save(&photo, ThumbnailSize::Normal, &picture, &ThumbnailDetails::default()).unwrap();
    kompoz::thumbnails::set_thumbnail_cache(Some(cache));
    let extras = std::sync::Arc::new(Extras::default());
    kompoz::privileged::set_privileged_backend(Some(extras.clone()));
    kompoz::shortcuts::set_shortcuts_backend(Some(extras.clone()));
    let (file, program) = (photo.to_string_lossy().into_owned(), helper.to_string_lossy().into_owned());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if kotlin {
            kotlin::FileExtras(file.clone(), program.clone());
        } else {
            file_extras::FileExtras(file.clone(), program.clone());
        }
    }));
    rule.on_node_with_text("Thumbnail Normal").assert_exists();
    rule.on_node_with_text("Make it mine").perform_click();
    waits_for(&rule, "Owner set");
    assert_eq!(*extras.ran.lock().unwrap(), [(helper.clone(), vec![photo.to_string_lossy().into_owned()])]);
    rule.on_node_with_text("Add Downloads to the home screen").perform_click();
    waits_for(&rule, "Shortcut added");
    let pinned = extras.pinned.lock().unwrap().clone();
    assert_eq!(pinned.len(), 1);
    assert_eq!((pinned[0].id.as_str(), pinned[0].link.as_str()), ("downloads", "raf://folder/Downloads"));
    drop(rule);
    kompoz::thumbnails::set_thumbnail_cache(None);
    kompoz::privileged::set_privileged_backend(None);
    kompoz::shortcuts::set_shortcuts_backend(None);
    let _ = std::fs::remove_dir_all(&dir);
}

fn file_extras_kotlin() {
    file_extras_row(true);
}
fn file_extras_rust() {
    file_extras_row(false);
}

/// (stage 21) Another app's request for an APK, as Android's would come (a backend of the test's), and the APKs'
/// details as PackageManager would read them.
#[derive(Default)]
struct Picker {
    given: std::sync::Mutex<Vec<std::path::PathBuf>>,
}

impl kompoz::content_picker::ContentPickerBackend for Picker {
    fn request(&self) -> Option<ContentRequest> {
        Some(ContentRequest {
            kind: ContentRequestKind::GetContent,
            mime_types: vec!["application/*".into()],
            allow_multiple: false,
            local_only: true,
        })
    }
    fn finish(&self, files: &[std::path::PathBuf]) -> Result<(), ContentPickerError> {
        self.given.lock().unwrap().extend_from_slice(files);
        Ok(())
    }
    fn cancel(&self) -> Result<(), ContentPickerError> {
        Ok(())
    }
}

impl kompoz::apk::ApkBackend for Picker {
    fn info(&self, path: &std::path::Path, _: Option<u32>) -> Result<ApkInfo, ApkError> {
        Ok(ApkInfo {
            package_name: "com.example.notes".into(),
            label: if path.ends_with("notes-2.apk") { "Notes".into() } else { "Other".into() },
            version_name: Some("2.0".into()),
            version_code: 20,
            min_sdk: 29,
            target_sdk: 36,
            permissions: Vec::new(),
            icon: None,
        })
    }
}

fn apk_picker_list(kotlin: bool) {
    let picker = std::sync::Arc::new(Picker::default());
    kompoz::content_picker::set_content_picker_backend(Some(picker.clone()));
    kompoz::apk::set_apk_backend(Some(picker.clone()));
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("guide-apk-picker-{kotlin}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (notes, other) = (dir.join("notes-2.apk"), dir.join("other.apk"));
    std::fs::write(&notes, b"PK").unwrap();
    std::fs::write(&other, b"PK").unwrap();
    let apks = vec![notes.to_string_lossy().into_owned(), other.to_string_lossy().into_owned()];
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if kotlin {
            kotlin::ApkPicker(apks.clone());
        } else {
            apk_picker::ApkPicker(apks.clone());
        }
    }));
    rule.on_node_with_text("Other 2.0").assert_exists();
    rule.on_node_with_text("Notes 2.0").perform_click();
    waits_for(&rule, "Given");
    assert_eq!(*picker.given.lock().unwrap(), [notes]);
    drop(rule);
    kompoz::content_picker::set_content_picker_backend(None);
    kompoz::apk::set_apk_backend(None);
    let _ = std::fs::remove_dir_all(&dir);
}

fn apk_picker_kotlin() {
    apk_picker_list(true);
}
fn apk_picker_rust() {
    apk_picker_list(false);
}

fn desktop_shell_kotlin() {
    shell_actions(true);
}
fn desktop_shell_rust() {
    shell_actions(false);
}

/// The archives: kompoz-archive's fixtures (made by GNU tar, bsdtar and the system's xz and zstd) listed, a file of
/// each read, a folder of each unpacked twice (the second beside the first), a folder packed and read back.
fn archives(kotlin: bool) {
    let fixtures =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../crates/core/kompoz-archive/tests/fixtures");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("guide-archive-{kotlin}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("notes")).unwrap();
    for name in ["gnu.tar.gz", "gnu.tar.xz", "gnu.tar.zst", "bsdtar.zip"] {
        let path = fixtures.join(name).to_string_lossy().into_owned();
        let into = dir.join(name).to_string_lossy().into_owned();
        let (listed, text, first, second) = if kotlin {
            (
                kotlin::archive_listing(path.clone(), "app/share/doc"),
                kotlin::archive_text(path.clone(), "app/share/doc/README.txt"),
                kotlin::unpack_archive_folder(path.clone(), "app/share", into.clone()),
                kotlin::unpack_archive_folder(path.clone(), "app/share", into.clone()),
            )
        } else {
            (
                archive::archive_listing(&path, "app/share/doc"),
                archive::archive_text(&path, "app/share/doc/README.txt"),
                archive::unpack_archive_folder(&path, "app/share", &into),
                archive::unpack_archive_folder(&path, "app/share", &into),
            )
        };
        assert_eq!(listed, "README.txt 6", "{name}");
        assert_eq!(text, "hello\n", "{name}");
        assert!(first.starts_with("1 placed, ") && second.starts_with("1 placed, "), "{first} {second}");
        assert_eq!(std::fs::read(dir.join(name).join("share/doc/README.txt")).unwrap(), b"hello\n");
        assert_eq!(std::fs::read(dir.join(name).join("share (2)/doc/README.txt")).unwrap(), b"hello\n");
    }
    std::fs::write(dir.join("notes/a.txt"), "a").unwrap();
    let (folder, target) = (dir.join("notes").to_string_lossy().into_owned(), dir.join("notes.tar.zst"));
    let target_text = target.to_string_lossy().into_owned();
    let made =
        if kotlin { kotlin::pack_folder(folder, target_text) } else { archive::pack_folder(&folder, &target_text) };
    assert_eq!(made, "1 made");
    assert_eq!(kompoz::archive::Archive::open(&target).unwrap().read_file("notes/a.txt").unwrap(), b"a");
    let _ = std::fs::remove_dir_all(&dir);
}

fn archive_kotlin() {
    archives(true);
}
fn archive_rust() {
    archives(false);
}

/// The system's share sheet, as a backend of the test's: what it was asked.
#[derive(Default)]
struct ShareSheet {
    asked: std::sync::Mutex<Vec<kompoz::share::ShareRequest>>,
}

impl kompoz::share::ShareBackend for ShareSheet {
    fn is_available(&self) -> bool {
        true
    }
    fn share(&self, request: kompoz::share::ShareRequest, done: kompoz::share::ShareDone) {
        self.asked.lock().unwrap().push(request);
        done(Ok(()));
    }
}

fn share_photo(kotlin: bool) {
    let dir = std::env::temp_dir().join(format!("kompozr-guide-share-{}-{kotlin}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cat.png");
    std::fs::write(&file, b"\x89PNG\r\n\x1a\n").unwrap();
    let path = file.to_string_lossy().into_owned();
    let composed = move || {
        let path = path.clone();
        kompozable_lambda!(move || {
            if kotlin {
                kotlin::SharePhoto(path.clone());
            } else {
                share::SharePhoto(path.clone());
            }
        })
    };
    // No share sheet (Linux's case): the button isn't there.
    kompoz::share::set_share_backend(None);
    let rule = KompozTestRule::new(composed());
    rule.on_node_with_text("No share sheet here").assert_exists();
    drop(rule);
    let sheet = std::sync::Arc::new(ShareSheet::default());
    kompoz::share::set_share_backend(Some(sheet.clone()));
    let rule = KompozTestRule::new(composed());
    rule.on_node_with_text("Share").perform_click();
    rule.wait_until(|| rule.drawn_texts().iter().any(|t| t == "Shared"));
    let asked = sheet.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].files[0].path, file);
    assert_eq!(asked[0].files[0].mime_type, "image/png");
    assert_eq!(asked[0].texts, ["Our cat"]);
    assert_eq!(asked[0].title.as_deref(), Some("Share the photo"));
    drop(asked);
    drop(rule);
    kompoz::share::set_share_backend(None);
    let _ = std::fs::remove_dir_all(&dir);
}

fn share_kotlin() {
    share_photo(true);
}
fn share_rust() {
    share_photo(false);
}

fn copy_with_progress(kotlin: bool) {
    let dir = std::env::temp_dir().join(format!("kompozr-guide-copy-{}-{kotlin}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("into")).unwrap();
    std::fs::write(dir.join("notes.txt"), "a note".repeat(100_000)).unwrap();
    let (file, folder) = (PlatformFile(dir.join("notes.txt")), PlatformFile(dir.join("into")));
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if kotlin {
            kotlin::CopyWithProgress(file.clone(), folder.clone());
        } else {
            file_operations::CopyWithProgress(file.clone(), folder.clone());
        }
    }));
    rule.on_node_with_text("Copy").perform_click();
    rule.wait_until(|| rule.drawn_texts().iter().any(|t| t == "Copied as copy of notes.txt"));
    assert_eq!(std::fs::read(dir.join("into/copy of notes.txt")).unwrap().len(), 600_000);
    assert!(!dir.join("into/notes.txt").exists() && dir.join("notes.txt").exists());
    drop(rule);
    let _ = std::fs::remove_dir_all(&dir);
}

fn file_operations_kotlin() {
    copy_with_progress(true);
}
fn file_operations_rust() {
    copy_with_progress(false);
}

/// Android's apps by intent, as a backend of the test's has them: two maps apps that view a `geo:` URI (neither the
/// default), a notes app that takes text sent to it.
fn place_actions(kotlin: bool) {
    use kompoz::intent::{FakeActivities, FakeActivity, set_activities_backend};
    let compose = || {
        KompozTestRule::new(kompozable_lambda!(move || {
            if kotlin {
                kotlin::PlaceActions("Galata Kulesi".to_string(), "Meet at six".to_string());
            } else {
                start_activity::PlaceActions("Galata Kulesi".to_string(), "Meet at six".to_string());
            }
        }))
    };
    // The desktops and the web: no apps by intent.
    set_activities_backend(None);
    let rule = compose();
    rule.on_node_with_text("Open a map yourself").assert_exists();
    drop(rule);
    // Android with no app that views a place: no button.
    let apps = FakeActivities::new();
    set_activities_backend(Some(apps.clone()));
    let rule = compose();
    rule.on_node_with_text("Show on the map").assert_does_not_exist();
    drop(rule);
    let filter = |action: &str, scheme: Option<&str>, mime_type: Option<&str>| {
        let f = IntentFilter::with_action(action);
        f.add_category(Intent::CATEGORY_DEFAULT);
        if let Some(s) = scheme {
            f.add_data_scheme(s);
        }
        if let Some(t) = mime_type {
            f.add_data_type(t);
        }
        f.to_data()
    };
    for (package, label) in [("com.example.maps", "Maps"), ("org.osmand", "OsmAnd")] {
        let viewer = FakeActivity::new(
            ComponentName::new(package, ".MapActivity"),
            label,
            vec![filter(Intent::ACTION_VIEW, Some("geo"), None)],
        );
        apps.install(viewer);
    }
    apps.install(FakeActivity::new(
        ComponentName::new("com.example.notes", ".ShareActivity"),
        "Notes",
        vec![filter(Intent::ACTION_SEND, None, Some("text/*"))],
    ));
    let rule = compose();
    rule.on_node_with_text("Maps").assert_exists();
    rule.on_node_with_text("OsmAnd").assert_exists();
    rule.on_node_with_text("Show on the map").perform_click();
    rule.on_node_with_text("Send the note").perform_click();
    rule.wait_for_idle();
    let started = apps.started();
    assert_eq!(started.len(), 2, "{started:?}");
    assert_eq!(started[0].action().as_deref(), Some(Intent::ACTION_VIEW));
    assert_eq!(started[0].data_string().as_deref(), Some("geo:0,0?q=Galata Kulesi"));
    assert_eq!(started[0].flags() & Intent::FLAG_ACTIVITY_NEW_TASK, Intent::FLAG_ACTIVITY_NEW_TASK);
    assert_eq!(started[1].get_type().as_deref(), Some("text/plain"));
    assert_eq!(started[1].get_string_extra(Intent::EXTRA_TEXT).as_deref(), Some("Meet at six"));
    assert_eq!(
        resolve_activity(&started[0]),
        IntentResolution::Chooser,
        "two maps apps, neither the default: the system asks"
    );
    // The user's default maps app: marked, and the one the place opens in.
    let mut maps = FakeActivity::new(
        ComponentName::new("com.example.maps", ".MapActivity"),
        "Maps",
        vec![filter(Intent::ACTION_VIEW, Some("geo"), None)],
    );
    maps.is_default = true;
    apps.install(maps);
    drop(rule);
    let rule = compose();
    rule.on_node_with_text("Maps (default)").assert_exists();
    assert_eq!(
        resolve_activity(&started[0]),
        IntentResolution::Package(ComponentName::new("com.example.maps", "com.example.maps.MapActivity"))
    );
    // Both maps apps gone: the place's button gone, a start answering NoActivity.
    apps.uninstall("com.example.maps");
    apps.uninstall("org.osmand");
    assert_eq!(start_activity(&started[0]), StartActivityResult::NoActivity);
    drop(rule);
    set_activities_backend(None);
}

fn start_activity_kotlin() {
    place_actions(true);
}
fn start_activity_rust() {
    place_actions(false);
}

/// A note saved and noted in the recent files list: the list a file of the test's own (an XBEL list as Linux's
/// desktops keep theirs), never the user's.
fn save_and_remember(kotlin: bool) {
    use kompoz::recent_files::{XbelFile, set_recent_files_backend};
    let dir = std::env::temp_dir().join(format!("kompozr-guide-recent-{}-{kotlin}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let note = dir.join("note.txt");
    std::fs::write(&note, "milk, eggs").unwrap();
    let path = note.to_string_lossy().into_owned();
    let composed = move || {
        let path = path.clone();
        kompozable_lambda!(move || {
            if kotlin {
                kotlin::SaveAndRemember(path.clone());
            } else {
                recent_files::SaveAndRemember(path.clone());
            }
        })
    };
    // No list (the headless platform's): no button.
    set_recent_files_backend(None);
    let rule = KompozTestRule::new(composed());
    assert!(!rule.drawn_texts().iter().any(|t| t == "Save"));
    drop(rule);
    set_recent_files_backend(Some(std::sync::Arc::new(XbelFile::at(dir.join("recently-used.xbel")))));
    let rule = KompozTestRule::new(composed());
    // (a long line is drawn wrapped, in pieces: the texts read together)
    let drawn = || rule.drawn_texts().concat();
    let shows = |text: &str| {
        for _ in 0..10 {
            let waited =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rule.wait_until(|| drawn().contains(text))));
            if waited.is_ok() {
                return;
            }
        }
        panic!("{text:?} isn't shown; drawn: {:?}", rule.drawn_texts());
    };
    rule.on_node_with_text("Save").perform_click();
    let line = format!("{} (text/plain)", note.display());
    shows(&line);
    shows("Saved");
    let xbel = std::fs::read_to_string(dir.join("recently-used.xbel")).unwrap();
    assert!(xbel.contains("<bookmark:group>notes</bookmark:group>"), "{xbel}");
    rule.on_node_with_text("Forget it").perform_click();
    shows("Forgotten");
    assert!(!drawn().contains(&line));
    drop(rule);
    set_recent_files_backend(None);
    let _ = std::fs::remove_dir_all(&dir);
}

fn recent_files_kotlin() {
    save_and_remember(true);
}
fn recent_files_rust() {
    save_and_remember(false);
}

/// A folder of the test's own: its mode and owner shown, its tree kept to its owner.
fn folder_properties(kotlin: bool) {
    let dir = std::env::temp_dir().join(format!("kompozr-guide-modes-{}-{kotlin}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("photos")).unwrap();
    std::fs::write(dir.join("photos/a.jpg"), "a").unwrap();
    std::fs::write(dir.join("photos/b.jpg"), "b").unwrap();
    let folder = dir.join("photos");
    let path = folder.to_string_lossy().into_owned();
    if !cfg!(unix) {
        // (Windows has no mode: the example shows its owner only, the button changes nothing a mode would)
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    kompoz::file_permissions::set_mode(&folder, 0o755).unwrap();
    kompoz::file_permissions::set_mode(folder.join("a.jpg"), 0o644).unwrap();
    kompoz::file_permissions::set_mode(folder.join("b.jpg"), 0o644).unwrap();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if kotlin {
            kotlin::FolderProperties(path.clone());
        } else {
            file_permissions::FolderProperties(path.clone());
        }
    }));
    rule.on_node_with_text("rwxr-xr-x").assert_exists();
    let owner = kompoz::file_permissions::owner_of(&folder).unwrap();
    let user = owner.user.clone().unwrap_or_else(|| owner.user_id.unwrap().to_string());
    rule.on_node_with_text(&format!("Owner: {user}")).assert_exists();
    rule.on_node_with_text("Only for me").perform_click();
    rule.wait_until(|| rule.drawn_texts().iter().any(|t| t == "3 changed, 0 refused"));
    rule.wait_until(|| rule.drawn_texts().iter().any(|t| t == "rwx------"));
    let mode_of = |p: std::path::PathBuf| kompoz::file_permissions::permissions_of(p).unwrap().mode & 0o7777;
    assert_eq!(mode_of(folder.join("a.jpg")), 0o600);
    assert_eq!(mode_of(folder.join("b.jpg")), 0o600);
    drop(rule);
    let _ = std::fs::remove_dir_all(&dir);
}

fn file_permissions_kotlin() {
    folder_properties(true);
}
fn file_permissions_rust() {
    folder_properties(false);
}

/// A folder of the test's own linked beside it (a symbolic link on Linux and macOS; Windows' wants Developer Mode,
/// or a shortcut).
fn link_folder(kotlin: bool) {
    let dir = std::env::temp_dir().join(format!("kompozr-guide-links-{}-{kotlin}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("music")).unwrap();
    let (folder, at) = (dir.join("music"), dir.join("Music link"));
    let (folder_text, at_text) = (folder.to_string_lossy().into_owned(), at.to_string_lossy().into_owned());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if kotlin {
            kotlin::LinkFolder(folder_text.clone(), at_text.clone());
        } else {
            file_links::LinkFolder(folder_text.clone(), at_text.clone());
        }
    }));
    if kompoz::file_links::is_link_available(kompoz::file_links::LinkFeature::SymbolicLink) {
        rule.on_node_with_text("Link").perform_click();
        let linked = format!("Linked to {}", folder.display());
        // (a long line is drawn wrapped, in pieces — a temporary folder's path on macOS and Windows: the texts read
        // together, a space it was wrapped at left out)
        let unspaced = |s: &str| s.split_whitespace().collect::<String>();
        let waited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            rule.wait_until(|| unspaced(&rule.drawn_texts().concat()).contains(&unspaced(&linked)))
        }));
        assert!(waited.is_ok(), "{linked:?} isn't shown; drawn: {:?}", rule.drawn_texts());
        assert!(at.join(".").is_dir(), "the link leads to the folder");
    } else {
        rule.on_node_with_text("Links need Developer Mode").assert_exists();
    }
    assert_eq!(
        rule.drawn_texts().iter().any(|t| t == "Shortcut"),
        kompoz::file_links::is_link_available(kompoz::file_links::LinkFeature::Shortcut)
    );
    drop(rule);
    let _ = std::fs::remove_dir_all(&dir);
}

fn file_links_kotlin() {
    link_folder(true);
}
fn file_links_rust() {
    link_folder(false);
}

guide_examples::checks!(
    windows_kotlin,
    windows_rust,
    backdrop_kotlin,
    backdrop_rust,
    glass_window_kotlin,
    own_frame_kotlin,
    own_frame_rust,
    portal_dialogs_kotlin,
    portal_dialogs_rust,
    glass_window_rust,
    layer_window_kotlin,
    layer_window_rust,
    title_bar_kotlin,
    title_bar_rust,
    clipboard_kotlin,
    clipboard_rust,
    clipboard_watch_kotlin,
    clipboard_watch_rust,
    context_menu_kotlin,
    context_menu_rust,
    night_mode_kotlin,
    night_mode_rust,
    single_instance_kotlin,
    single_instance_rust,
    gpu_backend_kotlin,
    gpu_backend_rust,
    haptics_kotlin,
    haptics_rust,
    audio_track_kotlin,
    audio_track_rust,
    audio_devices_kotlin,
    audio_devices_rust,
    qr_kotlin,
    qr_rust,
    notifications_kotlin,
    notifications_rust,
    permissions_kotlin,
    permissions_rust,
    storage_volumes_kotlin,
    storage_volumes_rust,
    storage_drives_kotlin,
    storage_drives_rust,
    broadcast_kotlin,
    broadcast_rust,
    json_kotlin,
    json_rust,
    provider_call_kotlin,
    provider_call_rust,
    file_types_kotlin,
    file_types_rust,
    text_viewer_kotlin,
    text_viewer_rust,
    pdf_pages_kotlin,
    pdf_pages_rust,
    audio_tags_kotlin,
    audio_tags_rust,
    audio_spectrum_kotlin,
    audio_spectrum_rust,
    dragdrop_kotlin,
    dragdrop_rust,
    files_kotlin,
    files_rust,
    authentication_kotlin,
    authentication_rust,
    secrets_kotlin,
    secrets_rust,
    datastore_kotlin,
    datastore_rust,
    webview_kotlin,
    webview_rust,
    video_kotlin,
    video_rust,
    media_engine_kotlin,
    media_engine_rust,
    crossfade_kotlin,
    crossfade_rust,
    media_probe_kotlin,
    media_probe_rust,
    video_cover_kotlin,
    video_cover_rust,
    software_decoders_kotlin,
    software_decoders_rust,
    mpv_kotlin,
    mpv_rust,
    desktop_services_kotlin,
    desktop_services_rust,
    open_app_kotlin,
    open_app_rust,
    open_with_kotlin,
    open_with_rust,
    desktop_shell_kotlin,
    desktop_shell_rust,
    archive_kotlin,
    archive_rust,
    share_kotlin,
    share_rust,
    file_operations_kotlin,
    file_operations_rust,
    trash_kotlin,
    trash_rust,
    file_extras_kotlin,
    file_extras_rust,
    apk_picker_kotlin,
    apk_picker_rust,
    start_activity_kotlin,
    start_activity_rust,
    recent_files_kotlin,
    recent_files_rust,
    file_permissions_kotlin,
    file_permissions_rust,
    file_links_kotlin,
    file_links_rust,
);
