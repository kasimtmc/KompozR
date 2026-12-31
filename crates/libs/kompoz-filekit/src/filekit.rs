//! FileKit's coroutine API (`FileKit.openFilePicker(…)`, `openFileSaver(…)`, `openDirectoryPicker(…)`): the dialog
//! shown over the window of the composition the coroutine was launched from (`remember_coroutine_scope`,
//! `LaunchedEffect`: their context carries the host's platform), the coroutine resumed with what it gave; a
//! [`FileKitDialogException`] thrown where the dialog can't be shown. And the web's `FileKit.download`.
//!
//! In Rust each takes all its parameters (an object's functions take no named arguments; Kotlin's calls get FileKit's
//! defaults): `FileKit::open_directory_picker(None, FileKitDialogSettings::default()).await`.

use crate::dialog::show_dialog;
use crate::file_dialog::{FileDialogRequest, FileDialogResult, FileKitType};
use crate::launcher::{directory_request, picker_request, saver_request};
use crate::mode::{
    FileKitDialogException, FileKitDialogSettings, FileKitModeMultiple, FileKitModeSingle, SuspendPickerMode, limit,
};
use crate::platform_file::{PlatformFile, media_scanner};
use kompoz_coroutines::current_coroutine_context;
use kompoz_runtime::kt::throw;
use kompoz_ui::platform::PlatformHandle;
use std::sync::Mutex;

/// FileKit's object: its dialogs in a coroutine.
///
/// Kotlin: `FileKit`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileKit;

/// The dialog shown on the running coroutine's host; what it gave, or the exception it throws.
async fn shown(request: FileDialogRequest) -> FileDialogResult {
    let Some(platform) = current_coroutine_context().get::<PlatformHandle>() else {
        throw(FileKitDialogException::new("kompoz: a file dialog needs a coroutine of a composition's"))
    };
    let result = show_dialog(&*platform.get(), &request).await;
    if let Some(e) = result.error {
        throw(FileKitDialogException::new(e));
    }
    result
}

impl FileKit {
    /// The file picker, of a mode FileKit's coroutine API takes ([`FileKitMode::Single`](crate::FileKitMode::Single)
    /// or [`FileKitMode::Multiple(…)`](crate::FileKitMode::Multiple)): what the launcher's block would be given, one
    /// file or a list, none if closed without a choice. Kotlin's `openFilePicker` is one of the two below, by its
    /// mode.
    pub async fn pick_files<M: SuspendPickerMode>(
        r#type: FileKitType,
        mode: M,
        directory: Option<PlatformFile>,
        dialog_settings: FileKitDialogSettings,
    ) -> M::Result {
        let result = shown(picker_request(r#type, &mode, directory, &dialog_settings)).await;
        mode.picked(limit(mode.multiple(), result.files))
    }

    /// The file picker for one file (FileKit's `FileKit.openFilePicker`): it, none if closed without a choice.
    ///
    /// Kotlin: `FileKit.openFilePicker(type: FileKitType = FileKitType.File(), mode: FileKitMode.Single = FileKitMode.Single, directory: PlatformFile? = null, dialogSettings: FileKitDialogSettings = FileKitDialogSettings.createDefault()): PlatformFile?`
    pub async fn open_file_picker(
        r#type: FileKitType,
        mode: FileKitModeSingle,
        directory: Option<PlatformFile>,
        dialog_settings: FileKitDialogSettings,
    ) -> Option<PlatformFile> {
        FileKit::pick_files(r#type, mode, directory, dialog_settings).await
    }

    /// The file picker for several files (`FileKitMode.Multiple(maxItems)`): the list, none if closed without a
    /// choice.
    ///
    /// Kotlin: `FileKit.openFilePicker(type: FileKitType = FileKitType.File(), mode: FileKitMode.Multiple, directory: PlatformFile? = null, dialogSettings: FileKitDialogSettings = FileKitDialogSettings.createDefault()): List<PlatformFile>?`
    pub async fn open_file_picker_multiple(
        r#type: FileKitType,
        mode: FileKitModeMultiple,
        directory: Option<PlatformFile>,
        dialog_settings: FileKitDialogSettings,
    ) -> Option<Vec<PlatformFile>> {
        FileKit::pick_files(r#type, mode, directory, dialog_settings).await
    }

    /// The save dialog: `suggested_name` (without its extension) with `default_extension`, the filter's
    /// `allowed_extensions`, opened in `directory`; the file to write, none if closed without a choice.
    ///
    /// Kotlin: `FileKit.openFileSaver(suggestedName: String = "", defaultExtension: String? = null, allowedExtensions: List<String> = emptyList(), directory: PlatformFile? = null, dialogSettings: FileKitDialogSettings = FileKitDialogSettings.createDefault()): PlatformFile?`
    pub async fn open_file_saver(
        suggested_name: impl Into<String>,
        default_extension: Option<String>,
        allowed_extensions: Vec<String>,
        directory: Option<PlatformFile>,
        dialog_settings: FileKitDialogSettings,
    ) -> Option<PlatformFile> {
        let request =
            saver_request(&dialog_settings, suggested_name.into(), default_extension, allowed_extensions, directory);
        shown(request).await.files.into_iter().next().map(PlatformFile::new)
    }

    /// The folder picker: the folder, none if closed without a choice.
    ///
    /// Kotlin: `FileKit.openDirectoryPicker(directory: PlatformFile? = null, dialogSettings: FileKitDialogSettings = FileKitDialogSettings.createDefault()): PlatformFile?`
    pub async fn open_directory_picker(
        directory: Option<PlatformFile>,
        dialog_settings: FileKitDialogSettings,
    ) -> Option<PlatformFile> {
        shown(directory_request(directory, &dialog_settings)).await.files.into_iter().next().map(PlatformFile::new)
    }

    /// The web's way of saving without a dialog (FileKit's `FileKit.download`): `bytes` downloaded under
    /// `file_name`, as the browser does (its downloads folder, or where it asks). Nothing where the platform has no
    /// downloads (the web's platform sets them as it starts: [`set_download`]).
    ///
    /// Kotlin: `FileKit.download(bytes: ByteArray, fileName: String)`
    pub fn download(bytes: &[u8], file_name: &str) {
        let download = *DOWNLOAD.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(download) = download {
            download(bytes, file_name);
        }
    }

    /// (stage 21) Files (paths) told to the system's media index, Android's `MediaScannerConnection.scanFile` —
    /// what a gallery or a music player lists —, on a worker thread: each one's `content://` URI in the index, in
    /// their order, none for one that isn't media or isn't there (a deleted file's entry removed). `PlatformFile`'s
    /// own writes, copies, moves, renames and deletes tell it already; this is for files written otherwise (another
    /// library's, `std::fs`). Elsewhere there is no media index to tell (the desktops' galleries read the folders):
    /// none for each ([`is_media_scanner_available`](FileKit::is_media_scanner_available)).
    ///
    /// Kotlin: `FileKit.scanFiles(files: List<PlatformFile>): List<String?>`
    pub async fn scan_files(files: Vec<PlatformFile>) -> Vec<Option<String>> {
        let paths: Vec<String> = files.iter().map(|f| f.path()).collect();
        let Some(scanner) = media_scanner() else { return vec![None; paths.len()] };
        let count = paths.len();
        let mut found = kompoz_coroutines::with_background(move || scanner(&paths)).await;
        found.resize(count, None);
        found
    }

    /// (stage 21) Whether this platform has a media index files are told to ([`scan_files`](FileKit::scan_files)):
    /// Android's.
    ///
    /// Kotlin: `FileKit.isMediaScannerAvailable(): Boolean`
    pub fn is_media_scanner_available() -> bool {
        media_scanner().is_some()
    }
}

static DOWNLOAD: Mutex<Option<fn(&[u8], &str)>> = Mutex::new(None);

/// The platform's downloads ([`FileKit::download`]): the web's, as it starts.
pub fn set_download(download: Option<fn(&[u8], &str)>) {
    *DOWNLOAD.lock().unwrap_or_else(|e| e.into_inner()) = download;
}
