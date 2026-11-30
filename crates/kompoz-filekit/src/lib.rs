//! Files picked, saved and opened through the system's own dialogs, with the API of FileKit (Compose
//! Multiplatform's file picker: io.github.vinceglb.filekit; Compose has none) — the C++ Kompoz's port:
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
//! The dialogs are the platform's (kompoz-platform's, behind `PlatformCallbacks::file_dialog`): the desktop portal's
//! on Linux (GNOME's, KDE's; zenity or kdialog where there is no portal; `KOMPOZ_FILE_DIALOG=portal|zenity|kdialog`
//! picks one), the common item dialogs on Windows, NSOpenPanel / NSSavePanel on macOS, the system's document picker
//! on Android (its photo picker for images and videos) and the browser's on the web (its save picker where it has
//! one, else a download). On Android what is picked is a `content://` URI, read and written as a file all the same;
//! the app keeps access to it after a restart once [`PlatformFile::bookmark_data`] was taken. On the web picked
//! files are the page's (read when picked), a saved one written through the browser.

#![allow(non_snake_case, non_upper_case_globals)]

mod dialog;
mod filekit;
mod launcher;
mod mode;
mod platform_file;

pub use filekit::{FileKit, set_download};
pub use kompoz_ui::file_dialog::{FileKitMacOSSettings, FileKitType, FileKitTypeKind};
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
    ContentFileInfo, ContentFiles, PlatformFile, PlatformFileArgs, Source, WriteSource, is_content_uri,
    set_content_files,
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
