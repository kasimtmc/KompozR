//! The launchers (FileKit's `rememberFilePickerLauncher`, `rememberFileSaverLauncher`,
//! `rememberDirectoryPickerLauncher`): `launch()` shows the platform's dialog over the window they are composed in;
//! their block is called back on the UI thread with what was chosen (the latest composition's block), never once the
//! launcher left the composition.

use crate::dialog::show_dialog;
use crate::mode::{
    FileKitDialogException, FileKitDialogSettings, FileKitMode, FileKitModeMultiple, FileKitModeMultipleWithState,
    FileKitModeSingle, FileKitModeSingleWithState, FileKitPickerState, PickerMode,
};
use crate::platform_file::PlatformFile;
use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope};
use kompoz_runtime::{DisposableEffect, kompozable, on_dispose, remember};
use kompoz_ui::file_dialog::{FileDialogKind, FileDialogRequest, FileDialogResult, FileKitType};
use kompoz_ui::platform::{LocalPlatform, PlatformHandle};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A launcher's own: its host's platform, the scope its dialogs wait in, what its block is now.
pub(crate) struct LauncherData {
    platform: RefCell<PlatformHandle>,
    scope: RefCell<Option<CoroutineScope>>,
    deliver: RefCell<Option<Rc<dyn Fn(FileDialogResult)>>>,
    /// False once it left the composition.
    active: Cell<bool>,
}

/// The launcher's data, kept across compositions, its block set anew each time.
#[kompozable]
fn remember_file_launcher(deliver: Rc<dyn Fn(FileDialogResult)>) -> Rc<LauncherData> {
    let platform = LocalPlatform.current();
    let scope = remember_coroutine_scope();
    let data = remember(|| {
        Rc::new(LauncherData {
            platform: RefCell::new(PlatformHandle::default()),
            scope: RefCell::new(None),
            deliver: RefCell::new(None),
            active: Cell::new(true),
        })
    });
    *data.platform.borrow_mut() = platform;
    *data.scope.borrow_mut() = Some(scope);
    *data.deliver.borrow_mut() = Some(deliver);
    let d = data.clone();
    DisposableEffect((), move || {
        d.active.set(true);
        let d = d.clone();
        on_dispose(move || d.active.set(false))
    });
    data
}

fn launch_dialog(data: &Rc<LauncherData>, request: FileDialogRequest) {
    let Some(scope) = data.scope.borrow().clone() else { return };
    // (shown now, as the launch asks; its answer waited for in the launcher's scope)
    let answer = show_dialog(&*data.platform.borrow().get(), &request);
    let data = data.clone();
    scope.launch(async move {
        let result = answer.await;
        let deliver = data.deliver.borrow().clone();
        if data.active.get()
            && let Some(deliver) = deliver
        {
            deliver(result);
        }
    });
}

/// What [`remember_file_picker_launcher`] and [`remember_directory_picker_launcher`] give (FileKit's
/// `PickerResultLauncher`): [`launch`](Self::launch) shows the dialog.
///
/// Kotlin: `PickerResultLauncher`
#[derive(Clone)]
pub struct PickerResultLauncher {
    data: Rc<LauncherData>,
    request: FileDialogRequest,
}

impl PickerResultLauncher {
    /// Shows the dialog; its answer goes to the launcher's block.
    pub fn launch(&self) {
        launch_dialog(&self.data, self.request.clone());
    }
}

/// What [`remember_file_saver_launcher`] gives (FileKit's `SaverResultLauncher`): [`launch`](Self::launch) shows the
/// save dialog.
///
/// Kotlin: `SaverResultLauncher`
#[derive(Clone)]
pub struct SaverResultLauncher {
    data: Rc<LauncherData>,
    settings: FileKitDialogSettings,
}

/// A save dialog's request.
pub(crate) fn saver_request(
    settings: &FileKitDialogSettings,
    suggested_name: String,
    default_extension: Option<String>,
    allowed_extensions: Vec<String>,
    directory: Option<PlatformFile>,
) -> FileDialogRequest {
    FileDialogRequest {
        kind: FileDialogKind::SaveFile,
        title: settings.title.clone(),
        mac_os: settings.mac_os.clone(),
        suggested_name,
        default_extension,
        allowed_extensions,
        directory: directory.map(|d| d.path()).unwrap_or_default(),
        ..FileDialogRequest::default()
    }
}

/// An open dialog's request for `mode`.
pub(crate) fn picker_request(
    r#type: FileKitType,
    mode: &impl PickerMode,
    directory: Option<PlatformFile>,
    settings: &FileKitDialogSettings,
) -> FileDialogRequest {
    FileDialogRequest {
        kind: FileDialogKind::OpenFiles,
        r#type,
        multiple: mode.multiple().is_some(),
        max_items: mode.multiple().flatten(),
        title: settings.title.clone(),
        mac_os: settings.mac_os.clone(),
        directory: directory.map(|d| d.path()).unwrap_or_default(),
        ..FileDialogRequest::default()
    }
}

/// A folder picker's request.
pub(crate) fn directory_request(
    directory: Option<PlatformFile>,
    settings: &FileKitDialogSettings,
) -> FileDialogRequest {
    FileDialogRequest {
        kind: FileDialogKind::OpenDirectory,
        title: settings.title.clone(),
        mac_os: settings.mac_os.clone(),
        directory: directory.map(|d| d.path()).unwrap_or_default(),
        ..FileDialogRequest::default()
    }
}

impl SaverResultLauncher {
    /// Shows the save dialog: `suggested_name` (without its extension) with `default_extension`, the filter's
    /// `allowed_extensions`, opened in `directory`; its answer goes to the launcher's block. (All given in Rust: a
    /// `launch` of defaulted parameters would be taken for a coroutine scope's by the named calls; Kotlin's
    /// defaults are FileKit's.)
    ///
    /// Kotlin: `launch(suggestedName: String = "", defaultExtension: String? = null, allowedExtensions: List<String> = emptyList(), directory: PlatformFile? = null)`
    pub fn launch(
        &self,
        suggested_name: impl Into<String>,
        default_extension: Option<String>,
        allowed_extensions: Vec<String>,
        directory: Option<PlatformFile>,
    ) {
        let request =
            saver_request(&self.settings, suggested_name.into(), default_extension, allowed_extensions, directory);
        launch_dialog(&self.data, request);
    }
}

fn error_handler(on_error: Option<Rc<dyn Fn(&FileKitDialogException)>>) -> Rc<dyn Fn(&FileKitDialogException)> {
    on_error.unwrap_or_else(|| Rc::new(|_: &FileKitDialogException| {}))
}

/// A launcher of the file picker, of any mode (what FileKit's `rememberFilePickerLauncher` is, its block given what
/// the mode's result is): files of `type`, as many as `mode` says, opened in `directory`; `on_result` given what was
/// chosen (none: closed without a choice), `on_error` why the dialog couldn't be shown (then `on_result` none, or a
/// WithState mode's `Failed`). Kotlin's `rememberFilePickerLauncher` is one of the four below, by its mode.
#[kompozable]
pub fn file_picker_launcher<M: PickerMode<Result = R>, R: 'static>(
    r#type: FileKitType,
    mode: M,
    directory: Option<PlatformFile>,
    dialog_settings: FileKitDialogSettings,
    on_error: Option<Rc<dyn Fn(&FileKitDialogException)>>,
    on_result: impl Fn(R) + 'static,
) -> PickerResultLauncher {
    let request = picker_request(r#type, &mode, directory, &dialog_settings);
    let on_error = error_handler(on_error);
    let on_result: Rc<dyn Fn(R)> = Rc::new(on_result);
    let deliver: Rc<dyn Fn(FileDialogResult)> =
        Rc::new(move |result| mode.deliver(result, &*on_result, &|e| on_error(e)));
    PickerResultLauncher { data: remember_file_launcher(deliver), request }
}

/// A launcher of the file picker for one file (FileKit's `rememberFilePickerLauncher`, `FileKitMode.Single`): one of
/// `type`, opened in `directory`; `on_result` given it (none: closed without a choice, or the dialog couldn't be
/// shown: `on_error` told why first).
///
/// Kotlin: `rememberFilePickerLauncher(type: FileKitType = FileKitType.File(), mode: FileKitMode.Single = FileKitMode.Single, directory: PlatformFile? = null, dialogSettings: FileKitDialogSettings = FileKitDialogSettings.createDefault(), onError: ((FileKitDialogException) -> Unit)? = null, onResult: (PlatformFile?) -> Unit): PickerResultLauncher)`
#[kompozable]
pub fn remember_file_picker_launcher(
    #[default(FileKitType::File(Vec::<String>::new()))] r#type: FileKitType,
    #[default(FileKitMode::Single)] mode: FileKitModeSingle,
    #[default(None)] directory: Option<PlatformFile>,
    #[default(FileKitDialogSettings::createDefault())] dialog_settings: FileKitDialogSettings,
    #[default(None)] on_error: Option<Rc<dyn Fn(&FileKitDialogException)>>,
    on_result: impl Fn(Option<PlatformFile>) + 'static,
) -> PickerResultLauncher {
    file_picker_launcher(r#type, mode, directory, dialog_settings, on_error, on_result)
}

/// A launcher of the file picker for several files (`FileKitMode.Multiple(maxItems)`): at most `max_items` of them
/// where it is given; `on_result` given the list (none: closed without a choice, or `on_error`).
///
/// Kotlin: `rememberFilePickerLauncher(type: FileKitType = FileKitType.File(), mode: FileKitMode.Multiple, directory: PlatformFile? = null, dialogSettings: FileKitDialogSettings = FileKitDialogSettings.createDefault(), onError: ((FileKitDialogException) -> Unit)? = null, onResult: (List<PlatformFile>?) -> Unit): PickerResultLauncher)`
#[kompozable]
pub fn remember_file_picker_launcher_multiple(
    #[default(FileKitType::File(Vec::<String>::new()))] r#type: FileKitType,
    mode: FileKitModeMultiple,
    #[default(None)] directory: Option<PlatformFile>,
    #[default(FileKitDialogSettings::createDefault())] dialog_settings: FileKitDialogSettings,
    #[default(None)] on_error: Option<Rc<dyn Fn(&FileKitDialogException)>>,
    on_result: impl Fn(Option<Vec<PlatformFile>>) + 'static,
) -> PickerResultLauncher {
    file_picker_launcher(r#type, mode, directory, dialog_settings, on_error, on_result)
}

/// A launcher of the file picker for one file, its states as it is taken (`FileKitMode.SingleWithState`):
/// `on_result` given `Started`, `Progress`, then `Completed` (or `Cancelled`, `Failed`).
///
/// Kotlin: `rememberFilePickerLauncher(type: FileKitType = FileKitType.File(), mode: FileKitMode.SingleWithState, directory: PlatformFile? = null, dialogSettings: FileKitDialogSettings = FileKitDialogSettings.createDefault(), onError: ((FileKitDialogException) -> Unit)? = null, onResult: (FileKitPickerState<PlatformFile>) -> Unit): PickerResultLauncher)`
#[kompozable]
pub fn remember_file_picker_launcher_single_with_state(
    #[default(FileKitType::File(Vec::<String>::new()))] r#type: FileKitType,
    mode: FileKitModeSingleWithState,
    #[default(None)] directory: Option<PlatformFile>,
    #[default(FileKitDialogSettings::createDefault())] dialog_settings: FileKitDialogSettings,
    #[default(None)] on_error: Option<Rc<dyn Fn(&FileKitDialogException)>>,
    on_result: impl Fn(FileKitPickerState<PlatformFile>) + 'static,
) -> PickerResultLauncher {
    file_picker_launcher(r#type, mode, directory, dialog_settings, on_error, on_result)
}

/// A launcher of the file picker for several files, their states as they are taken
/// (`FileKitMode.MultipleWithState(maxItems)`).
///
/// Kotlin: `rememberFilePickerLauncher(type: FileKitType = FileKitType.File(), mode: FileKitMode.MultipleWithState, directory: PlatformFile? = null, dialogSettings: FileKitDialogSettings = FileKitDialogSettings.createDefault(), onError: ((FileKitDialogException) -> Unit)? = null, onResult: (FileKitPickerState<List<PlatformFile>>) -> Unit): PickerResultLauncher)`
#[kompozable]
pub fn remember_file_picker_launcher_multiple_with_state(
    #[default(FileKitType::File(Vec::<String>::new()))] r#type: FileKitType,
    mode: FileKitModeMultipleWithState,
    #[default(None)] directory: Option<PlatformFile>,
    #[default(FileKitDialogSettings::createDefault())] dialog_settings: FileKitDialogSettings,
    #[default(None)] on_error: Option<Rc<dyn Fn(&FileKitDialogException)>>,
    on_result: impl Fn(FileKitPickerState<Vec<PlatformFile>>) + 'static,
) -> PickerResultLauncher {
    file_picker_launcher(r#type, mode, directory, dialog_settings, on_error, on_result)
}

/// A launcher of the save dialog (FileKit's `rememberFileSaverLauncher`): `on_result` given the file to write
/// (none: closed without a choice); [`SaverResultLauncher::launch`] says the name.
///
/// Kotlin: `rememberFileSaverLauncher(dialogSettings: FileKitDialogSettings = FileKitDialogSettings.createDefault(), onError: ((FileKitDialogException) -> Unit)? = null, onResult: (PlatformFile?) -> Unit): SaverResultLauncher`
#[kompozable]
pub fn remember_file_saver_launcher(
    #[default(FileKitDialogSettings::createDefault())] dialog_settings: FileKitDialogSettings,
    #[default(None)] on_error: Option<Rc<dyn Fn(&FileKitDialogException)>>,
    on_result: impl Fn(Option<PlatformFile>) + 'static,
) -> SaverResultLauncher {
    let on_error = error_handler(on_error);
    let deliver: Rc<dyn Fn(FileDialogResult)> =
        Rc::new(move |result| FileKitModeSingle.deliver(result, &on_result, &|e| on_error(e)));
    SaverResultLauncher { data: remember_file_launcher(deliver), settings: dialog_settings }
}

/// A launcher of the folder picker (FileKit's `rememberDirectoryPickerLauncher`): opened in `directory`;
/// `on_result` given the folder (none: closed without a choice).
///
/// Kotlin: `rememberDirectoryPickerLauncher(directory: PlatformFile? = null, dialogSettings: FileKitDialogSettings = FileKitDialogSettings.createDefault(), onError: ((FileKitDialogException) -> Unit)? = null, onResult: (PlatformFile?) -> Unit): PickerResultLauncher`
#[kompozable]
pub fn remember_directory_picker_launcher(
    #[default(None)] directory: Option<PlatformFile>,
    #[default(FileKitDialogSettings::createDefault())] dialog_settings: FileKitDialogSettings,
    #[default(None)] on_error: Option<Rc<dyn Fn(&FileKitDialogException)>>,
    on_result: impl Fn(Option<PlatformFile>) + 'static,
) -> PickerResultLauncher {
    let request = directory_request(directory, &dialog_settings);
    let on_error = error_handler(on_error);
    let deliver: Rc<dyn Fn(FileDialogResult)> =
        Rc::new(move |result| FileKitModeSingle.deliver(result, &on_result, &|e| on_error(e)));
    PickerResultLauncher { data: remember_file_launcher(deliver), request }
}
