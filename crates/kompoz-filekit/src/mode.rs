//! How many files a picker picks and how they come (FileKit's `FileKitMode`), the states its WithState modes give
//! (`FileKitPickerState`), a dialog's settings and what a dialog that couldn't be shown says.

use crate::platform_file::PlatformFile;
use kompoz_runtime::kt::{KtAs, KtThrowable, Throwable};
use kompoz_ui::file_dialog::{FileDialogResult, FileKitMacOSSettings};

/// What a dialog that couldn't be shown says (FileKit's `FileKitDialogException`: no dialogs on this platform, the
/// desktop's portal failing). A Kotlin exception: FileKit's coroutine API throws it.
///
/// Kotlin: `FileKitDialogException`
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileKitDialogException {
    message: String,
}

impl FileKitDialogException {
    pub fn new(message: impl Into<String>) -> FileKitDialogException {
        FileKitDialogException { message: message.into() }
    }

    /// Why (Kotlin's `Throwable.message`).
    pub fn message(&self) -> Option<String> {
        Some(self.message.clone())
    }
}

impl std::fmt::Display for FileKitDialogException {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FileKitDialogException {}

/// Thrown as Kotlin's `FileKitDialogException` (a `catch (e: FileKitDialogException)` takes it).
impl KtThrowable for FileKitDialogException {
    fn to_throwable(&self) -> Throwable {
        Throwable::new("FileKitDialogException", Some(self.message.clone()), None)
    }
}

/// The dialog's title (where the platform shows one: its message on macOS) and macOS's settings (FileKit's
/// `FileKitDialogSettings`). The dialog is the app window's own: over it, modal to it.
///
/// Kotlin: `FileKitDialogSettings(title: String? = null, macOS: FileKitMacOSSettings = FileKitMacOSSettings())`
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FileKitDialogSettings {
    pub title: Option<String>,
    pub mac_os: FileKitMacOSSettings,
}

impl FileKitDialogSettings {
    /// No title, macOS's defaults.
    ///
    /// Kotlin: `FileKitDialogSettings.createDefault()`
    pub fn createDefault() -> FileKitDialogSettings {
        FileKitDialogSettings::default()
    }
}

/// Kotlin's constructor: `FileKitDialogSettings(title = "Kaydet")`.
#[kompoz_runtime::named(type)]
pub fn FileKitDialogSettings(
    #[default(None)] title: Option<String>,
    #[default(FileKitMacOSSettings::default())] mac_os: FileKitMacOSSettings,
) -> FileKitDialogSettings {
    FileKitDialogSettings { title, mac_os }
}

// ---- the modes ------------------------------------------------------------------------------------------------

/// How many files are picked, and how they come (FileKit's `FileKitMode`): one ([`Single`](FileKitMode::Single): a
/// `PlatformFile`, or none), several ([`Multiple`](FileKitMode::Multiple)`(max_items)`: a list, or none; at most
/// `max_items` where it is given, 1 to 50), or as they are taken (the WithState modes: [`FileKitPickerState`]'s
/// `Started`, `Progress`, then `Completed`).
///
/// Kotlin: `FileKitMode`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileKitMode;

/// One file (FileKit's `FileKitMode.Single`).
///
/// Kotlin: `FileKitMode.Single`
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FileKitModeSingle;

/// One file, its states as it is taken.
///
/// Kotlin: `FileKitMode.SingleWithState`
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FileKitModeSingleWithState;

/// Several files, at most `max_items` where it is given.
///
/// Kotlin: `FileKitMode.Multiple`
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FileKitModeMultiple {
    pub max_items: Option<i32>,
}

/// Several files, their states as they are taken.
///
/// Kotlin: `FileKitMode.MultipleWithState`
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FileKitModeMultipleWithState {
    pub max_items: Option<i32>,
}

impl FileKitMode {
    /// Kotlin: `FileKitMode.Single`
    pub const Single: FileKitModeSingle = FileKitModeSingle;
    /// Kotlin: `FileKitMode.SingleWithState`
    pub const SingleWithState: FileKitModeSingleWithState = FileKitModeSingleWithState;

    /// Several files, at most `max_items` where it is given (`FileKitMode::Multiple(Some(2))`).
    ///
    /// Kotlin: `FileKitMode.Multiple(maxItems: Int? = null)`
    pub fn Multiple(max_items: Option<i32>) -> FileKitModeMultiple {
        FileKitModeMultiple { max_items }
    }

    /// Several files, their states as they are taken.
    ///
    /// Kotlin: `FileKitMode.MultipleWithState(maxItems: Int? = null)`
    pub fn MultipleWithState(max_items: Option<i32>) -> FileKitModeMultipleWithState {
        FileKitModeMultipleWithState { max_items }
    }
}

/// A mode, as a launcher uses it: whether it picks several (and how many at most), and what its block is given of
/// what the dialog chose (once, or its states as they come).
pub trait PickerMode: Clone + 'static {
    /// What the launcher's block is given.
    type Result: 'static;
    /// None: one file; else several, at most this many where it is given.
    fn multiple(&self) -> Option<Option<i32>>;
    /// What the dialog gave, to `on_result` (errors to `on_error` first, or as a WithState mode's `Failed`).
    fn deliver(
        &self,
        result: FileDialogResult,
        on_result: &dyn Fn(Self::Result),
        on_error: &dyn Fn(&FileKitDialogException),
    );
}

/// A mode FileKit's coroutine API takes ([`FileKit::open_file_picker`](crate::FileKit::open_file_picker)):
/// [`FileKitMode::Single`] or [`FileKitMode::Multiple`] (a launcher takes the WithState modes).
pub trait SuspendPickerMode: PickerMode {
    /// What was picked as the call's result (none: closed without a choice).
    fn picked(&self, files: Vec<PlatformFile>) -> Self::Result;
}

/// The paths the dialog gave, at most as many as `multiple` says (one for a single file's mode), as files.
pub(crate) fn limit(multiple: Option<Option<i32>>, files: Vec<String>) -> Vec<PlatformFile> {
    let most = match multiple {
        None => 1,
        Some(Some(n)) if n > 0 => n as usize,
        Some(_) => usize::MAX,
    };
    files.into_iter().take(most).map(PlatformFile::new).collect()
}

/// A WithState mode's states: Failed, Cancelled, or Started, a Progress per file, then Completed.
fn deliver_states<R>(
    files: Result<Vec<PlatformFile>, FileKitDialogException>,
    completed: impl FnOnce(Vec<PlatformFile>) -> R,
    on_result: &dyn Fn(FileKitPickerState<R>),
) {
    let files = match files {
        Err(cause) => return on_result(FileKitPickerState::Failed { cause }),
        Ok(f) if f.is_empty() => return on_result(FileKitPickerState::Cancelled),
        Ok(f) => f,
    };
    let total = files.len() as i32;
    on_result(FileKitPickerState::Started { total });
    for i in 0..files.len() {
        on_result(FileKitPickerState::Progress { processed: files[..=i].to_vec(), total });
    }
    on_result(FileKitPickerState::Completed { result: completed(files) });
}

fn picked_or_error(
    multiple: Option<Option<i32>>,
    result: FileDialogResult,
) -> Result<Vec<PlatformFile>, FileKitDialogException> {
    match result.error {
        Some(e) => Err(FileKitDialogException::new(e)),
        None => Ok(limit(multiple, result.files)),
    }
}

impl PickerMode for FileKitModeSingle {
    type Result = Option<PlatformFile>;
    fn multiple(&self) -> Option<Option<i32>> {
        None
    }
    fn deliver(
        &self,
        result: FileDialogResult,
        on_result: &dyn Fn(Self::Result),
        on_error: &dyn Fn(&FileKitDialogException),
    ) {
        match picked_or_error(None, result) {
            Err(e) => {
                on_error(&e);
                on_result(None);
            }
            Ok(files) => on_result(self.picked(files)),
        }
    }
}
impl SuspendPickerMode for FileKitModeSingle {
    fn picked(&self, files: Vec<PlatformFile>) -> Option<PlatformFile> {
        files.into_iter().next()
    }
}

impl PickerMode for FileKitModeMultiple {
    type Result = Option<Vec<PlatformFile>>;
    fn multiple(&self) -> Option<Option<i32>> {
        Some(self.max_items)
    }
    fn deliver(
        &self,
        result: FileDialogResult,
        on_result: &dyn Fn(Self::Result),
        on_error: &dyn Fn(&FileKitDialogException),
    ) {
        match picked_or_error(self.multiple(), result) {
            Err(e) => {
                on_error(&e);
                on_result(None);
            }
            Ok(files) => on_result(self.picked(files)),
        }
    }
}
impl SuspendPickerMode for FileKitModeMultiple {
    fn picked(&self, files: Vec<PlatformFile>) -> Option<Vec<PlatformFile>> {
        (!files.is_empty()).then_some(files)
    }
}

impl PickerMode for FileKitModeSingleWithState {
    type Result = FileKitPickerState<PlatformFile>;
    fn multiple(&self) -> Option<Option<i32>> {
        None
    }
    fn deliver(&self, result: FileDialogResult, on_result: &dyn Fn(Self::Result), _: &dyn Fn(&FileKitDialogException)) {
        deliver_states(picked_or_error(None, result), |f| f.into_iter().next().unwrap_or_default(), on_result);
    }
}

impl PickerMode for FileKitModeMultipleWithState {
    type Result = FileKitPickerState<Vec<PlatformFile>>;
    fn multiple(&self) -> Option<Option<i32>> {
        Some(self.max_items)
    }
    fn deliver(&self, result: FileDialogResult, on_result: &dyn Fn(Self::Result), _: &dyn Fn(&FileKitDialogException)) {
        deliver_states(picked_or_error(self.multiple(), result), |f| f, on_result);
    }
}

// ---- the states -----------------------------------------------------------------------------------------------

/// What a WithState mode's block is given as the picked files are taken (FileKit's sealed `FileKitPickerState`):
/// `Started` (how many), `Progress` (those taken so far), then `Completed` (the result: the file, or the list); or
/// `Cancelled` (closed without a choice), or `Failed`. Kotlin's `when (state) { is FileKitPickerState.Completed ->
/// state.result }` (the cases' own types below are what its `is` checks give).
///
/// Kotlin: `FileKitPickerState`
#[derive(Clone, PartialEq, Debug)]
pub enum FileKitPickerState<R> {
    Started { total: i32 },
    Progress { processed: Vec<PlatformFile>, total: i32 },
    Completed { result: R },
    Failed { cause: FileKitDialogException },
    Cancelled,
}

/// Kotlin: `FileKitPickerState.Started`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileKitPickerStateStarted {
    total: i32,
}
impl FileKitPickerStateStarted {
    /// How many files are taken.
    pub fn total(&self) -> i32 {
        self.total
    }
}

/// Kotlin: `FileKitPickerState.Progress`
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileKitPickerStateProgress {
    processed: Vec<PlatformFile>,
    total: i32,
}
impl FileKitPickerStateProgress {
    /// Those taken so far.
    pub fn processed(&self) -> Vec<PlatformFile> {
        self.processed.clone()
    }
    pub fn total(&self) -> i32 {
        self.total
    }
}

/// Kotlin: `FileKitPickerState.Completed`
/// (Its result a file unless said: what Kotlin's `is FileKitPickerState.Completed` names, Rust's types of a type
/// name's arguments not written there.)
#[derive(Clone, PartialEq, Debug)]
pub struct FileKitPickerStateCompleted<R = PlatformFile> {
    result: R,
}
impl<R: Clone> FileKitPickerStateCompleted<R> {
    /// What was picked: the file, or the list.
    pub fn result(&self) -> R {
        self.result.clone()
    }
}

/// Kotlin: `FileKitPickerState.Failed`
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileKitPickerStateFailed {
    cause: FileKitDialogException,
}
impl FileKitPickerStateFailed {
    /// Why.
    pub fn cause(&self) -> FileKitDialogException {
        self.cause.clone()
    }
}

/// Kotlin: `FileKitPickerState.Cancelled`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileKitPickerStateCancelled;

impl<R> KtAs<FileKitPickerStateStarted> for FileKitPickerState<R> {
    fn kt_as_safe(&self) -> Option<FileKitPickerStateStarted> {
        match self {
            FileKitPickerState::Started { total } => Some(FileKitPickerStateStarted { total: *total }),
            _ => None,
        }
    }
}
impl<R> KtAs<FileKitPickerStateProgress> for FileKitPickerState<R> {
    fn kt_as_safe(&self) -> Option<FileKitPickerStateProgress> {
        match self {
            FileKitPickerState::Progress { processed, total } => {
                Some(FileKitPickerStateProgress { processed: processed.clone(), total: *total })
            }
            _ => None,
        }
    }
}
impl<R: Clone> KtAs<FileKitPickerStateCompleted<R>> for FileKitPickerState<R> {
    fn kt_as_safe(&self) -> Option<FileKitPickerStateCompleted<R>> {
        match self {
            FileKitPickerState::Completed { result } => Some(FileKitPickerStateCompleted { result: result.clone() }),
            _ => None,
        }
    }
}
impl<R> KtAs<FileKitPickerStateFailed> for FileKitPickerState<R> {
    fn kt_as_safe(&self) -> Option<FileKitPickerStateFailed> {
        match self {
            FileKitPickerState::Failed { cause } => Some(FileKitPickerStateFailed { cause: cause.clone() }),
            _ => None,
        }
    }
}
impl<R> KtAs<FileKitPickerStateCancelled> for FileKitPickerState<R> {
    fn kt_as_safe(&self) -> Option<FileKitPickerStateCancelled> {
        matches!(self, FileKitPickerState::Cancelled).then_some(FileKitPickerStateCancelled)
    }
}
