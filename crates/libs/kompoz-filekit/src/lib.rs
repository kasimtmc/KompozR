//! Files picked, saved and opened through the system's own dialogs, with the API of FileKit (Compose
//! Multiplatform's file picker: io.github.vinceglb.filekit; Compose has none) — KompozR's port:
//!
//! ```text
//! var text by remember { mutableStateOf("") }
//! val scope = rememberCoroutineScope()
//! val open = rememberFilePickerLauncher(type = FileKitType.File("txt", "md")) { file ->
//!     if (file != null) scope.launch { text = file.readString() }
//! }
//! val save = rememberFileSaverLauncher { file ->
//!     if (file != null) scope.launch { file.writeString(text) }
//! }
//! Button(onClick = { open.launch() }) { Text("Aç") }
//! Button(onClick = { save.launch(suggestedName = "notlar", defaultExtension = "txt") }) { Text("Kaydet") }
//! ```
//!
//! A launcher shows its dialog over the app's window (a sheet of it on macOS) and calls the block back with what was
//! chosen, or none when the dialog was closed without it: one [`PlatformFile`] ([`FileKitMode::Single`]), a list of
//! them ([`FileKitMode::Multiple`]), or the state as files come (the WithState modes: [`FileKitPickerState`]).
//! [`remember_directory_picker_launcher`] picks a folder. In a coroutine, [`FileKit::open_file_picker`],
//! [`FileKit::open_file_saver`] and [`FileKit::open_directory_picker`] give the same back (and throw a
//! [`FileKitDialogException`] where the dialog can't be shown).
//!
//! The dialogs are the platform's own, this library's ([`FileDialogs`], set as the platform starts; a test sets its
//! own with [`set_file_dialogs`]): the desktop portal's on Linux (GNOME's, KDE's; zenity or kdialog where there is no portal; `KOMPOZ_FILE_DIALOG=portal|zenity|kdialog`
//! picks one), the common item dialogs on Windows, NSOpenPanel / NSSavePanel on macOS, the system's document picker
//! on Android (its photo picker for images and videos) and the browser's on the web (its save picker where it has
//! one, else a download). On Android what is picked is a `content://` URI, read and written as a file all the same;
//! the app keeps access to it after a restart once [`PlatformFile::bookmark_data`] was taken. On the web picked
//! files are the page's (read when picked), a saved one written through the browser.
//!
//! **Files' operations** (stage 21). A file is read and written whole ([`PlatformFile::read_bytes`],
//! [`PlatformFile::write`]) or as a stream ([`PlatformFile::source`], [`PlatformFile::sink`]: on Android a document
//! opened by its file descriptor, not all of it in memory); copied ([`PlatformFile::copy_to`],
//! [`PlatformFile::copy_to_with_progress`]), moved ([`PlatformFile::move_to`]) and renamed
//! ([`PlatformFile::rename`]) — on Android by the document's provider where it can
//! (`DocumentsContract.copyDocument`, `moveDocument`, `renameDocument`), else as a stream, the progress told. On
//! Android what is written, copied, moved, renamed or deleted at a path is told to the media scanner
//! (`MediaScannerConnection.scanFile`), so that galleries see it; [`FileKit::scan_files`] tells it of others.
//!
//! **The dialogs.** This library carries each platform's dialogs (stage 20: they left the core platform) and
//! registers itself as it is linked (kompoz-platform-sys's `library!`): its start hook sets the platform's dialogs,
//! its `content://` files (Android's, the web's picked ones) and downloads (the web's) as the platform starts, on the
//! UI thread, before the first window. The umbrella `kompoz` links it with its `filekit` feature; an app on the
//! crates directly names it once: `kompoz_platform::link_libraries!(kompoz_filekit);`.
//!
//! | Platform | Dialogs |
//! |---|---|
//! | Linux (Wayland, X11) | the desktop portal's FileChooser over the window (its `parent_window`: the platform's [`portal_parent_window`](kompoz_ui::platform::PlatformCallbacks::portal_parent_window)), zenity's or kdialog's without a portal ([`linux`]) |
//! | Windows | the common item dialogs, owned by the window, on a thread of their own ([`windows`]) |
//! | macOS | NSOpenPanel / NSSavePanel, a sheet of the window ([`macos`]) |
//! | Web | the browser's pickers (`web`; its JavaScript, filekit.js, the page's as the library is linked) |
//! | Android | the system's document and photo pickers through KompozFiles, a transparent activity (`android`; the `:kompoz-filekit` Gradle module beside this crate) |
//! | headless | none: a dialog fails at once saying so (a test sets its own) |

#![allow(non_snake_case, non_upper_case_globals)]

#[cfg(target_os = "android")]
mod android;
mod dialog;
pub mod file_dialog;
mod filekit;
mod launcher;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
mod mode;
mod platform_file;
// (The web's: on its target, and its picked files' store, plain Rust, in the tests on every host.)
#[cfg(any(all(target_family = "wasm", target_os = "unknown"), test))]
#[cfg_attr(not(all(target_family = "wasm", target_os = "unknown")), allow(dead_code))]
mod web;
#[cfg(windows)]
pub mod windows;

// What Windows' dialogs offer in their type box, worked out without Windows: tested on every host.
#[cfg(all(test, not(windows)))]
#[allow(dead_code)]
#[path = "windows/file_filters.rs"]
mod windows_file_filters_tested_here;

// Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;

pub use dialog::{FileDialogs, file_dialogs, set_file_dialogs};
pub use file_dialog::{FileKitMacOSSettings, FileKitType, FileKitTypeKind};
pub use filekit::{FileKit, set_download};
pub use launcher::{
    PickerResultLauncher, SaverResultLauncher, file_picker_launcher, remember_directory_picker_launcher,
    remember_file_picker_launcher, remember_file_picker_launcher_multiple,
    remember_file_picker_launcher_multiple_with_state, remember_file_picker_launcher_single_with_state,
    remember_file_saver_launcher,
};
pub use mode::{
    FileKitDialogException, FileKitDialogSettings, FileKitMode, FileKitModeMultiple, FileKitModeMultipleWithState,
    FileKitModeSingle, FileKitModeSingleWithState, FileKitPickerState, FileKitPickerStateCancelled,
    FileKitPickerStateCompleted, FileKitPickerStateFailed, FileKitPickerStateProgress, FileKitPickerStateStarted,
    PickerMode, SuspendPickerMode,
};
pub use platform_file::{
    ContentFileInfo, ContentFiles, MediaScanner, PlatformFile, PlatformFileArgs, PlatformFileSink, PlatformFileSource,
    Source, WriteSource, is_content_uri, set_content_files, set_media_scanner,
};

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        FileKit, FileKitDialogException, FileKitDialogSettings, FileKitMacOSSettings, FileKitMode, FileKitModeMultiple,
        FileKitModeMultipleWithState, FileKitModeSingle, FileKitModeSingleWithState, FileKitPickerState,
        FileKitPickerStateCancelled, FileKitPickerStateCompleted, FileKitPickerStateFailed, FileKitPickerStateProgress,
        FileKitPickerStateStarted, FileKitType, PickerResultLauncher, PlatformFile, SaverResultLauncher,
        file_picker_launcher, remember_directory_picker_launcher, remember_file_picker_launcher,
        remember_file_picker_launcher_multiple, remember_file_picker_launcher_multiple_with_state,
        remember_file_picker_launcher_single_with_state, remember_file_saver_launcher,
    };
}

use file_dialog::{FileDialogDone, FileDialogRequest};
use kompoz_platform_sys::library::{Library, PlatformKind, Start, Stop};
use kompoz_ui::platform::PlatformCallbacks;

/// The platform's own dialogs (this library's), over the window the host names.
struct PlatformDialogs;

impl FileDialogs for PlatformDialogs {
    fn show(&self, platform: &dyn PlatformCallbacks, request: &FileDialogRequest, done: FileDialogDone) {
        #[cfg(target_os = "linux")]
        linux::show_file_chooser(platform.portal_parent_window().unwrap_or_default(), request, done);
        #[cfg(windows)]
        {
            let owner = match platform.native_window() {
                Some(kompoz_ui::platform::NativeWindow::Win32 { hwnd }) => hwnd,
                _ => 0,
            };
            windows::show(owner, request.clone(), done);
        }
        #[cfg(target_os = "macos")]
        macos::show_over(platform.native_window(), request, done);
        #[cfg(target_os = "android")]
        {
            let _ = platform;
            android::show(request, done);
        }
        #[cfg(all(target_family = "wasm", target_os = "unknown"))]
        {
            let _ = platform;
            web::show(request, done);
        }
        #[cfg(not(any(
            target_os = "linux",
            windows,
            target_os = "macos",
            target_os = "android",
            all(target_family = "wasm", target_os = "unknown")
        )))]
        {
            let _ = (platform, request);
            done(file_dialog::FileDialogResult::failed("kompoz: there are no file dialogs here"));
        }
    }
}

/// The platform's dialogs set as it starts (its files and downloads with them on the web); none on the headless
/// platform (a test's own left alone).
fn start(start: &Start) {
    if start.platform == PlatformKind::Headless {
        return;
    }
    set_file_dialogs(Some(std::rc::Rc::new(PlatformDialogs)));
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    if start.platform == PlatformKind::Web {
        web::start();
    }
}

/// The platform's dialogs let go of as it stops.
fn stop(stop: &Stop) {
    if stop.platform != PlatformKind::Headless {
        set_file_dialogs(None);
    }
}

/// Android's `JNI_OnLoad`: KompozFiles found, its native registered, the content files set.
#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(Library::new("kompoz-filekit").on_jni_load(jni_load).on_start(start).on_stop(stop));
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(Library::new("kompoz-filekit").on_start(start).on_stop(stop));
