//! What a file dialog is asked to show and what it gives back (C++'s file_dialog.hpp): FileKit's types
//! (kompoz-filekit's launchers and `FileKit.openFilePicker`…) as the platform reads them
//! ([`PlatformCallbacks::file_dialog`](crate::platform::PlatformCallbacks::file_dialog)). Here, below the platforms
//! and kompoz-filekit both, so that each platform shows its own dialog and a test's host a fake one.

/// What kind of files a picker offers (FileKit's sealed `FileKitType`'s cases).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FileKitTypeKind {
    /// Any file, or those of some extensions ([`FileKitType::File`]).
    #[default]
    File,
    /// Images (the photo picker on Android; their extensions elsewhere).
    Image,
    /// Videos.
    Video,
    /// Both.
    ImageAndVideo,
}

/// What files the picker offers (FileKit's `FileKitType`): any file or those of some extensions
/// (`FileKitType.File("txt", "md")`), or images, videos or both (`FileKitType.Image`: from the photo picker on
/// Android; by their extensions elsewhere).
///
/// Kotlin: `FileKitType`
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct FileKitType {
    pub kind: FileKitTypeKind,
    /// [`FileKitTypeKind::File`]'s extensions, without the dot; none: any file.
    pub extensions: Vec<String>,
}

impl FileKitType {
    /// Images.
    ///
    /// Kotlin: `FileKitType.Image`
    pub const Image: FileKitType = FileKitType { kind: FileKitTypeKind::Image, extensions: Vec::new() };
    /// Videos.
    ///
    /// Kotlin: `FileKitType.Video`
    pub const Video: FileKitType = FileKitType { kind: FileKitTypeKind::Video, extensions: Vec::new() };
    /// Images and videos.
    ///
    /// Kotlin: `FileKitType.ImageAndVideo`
    pub const ImageAndVideo: FileKitType = FileKitType { kind: FileKitTypeKind::ImageAndVideo, extensions: Vec::new() };

    /// Files of `extensions` (without their dots: `"txt"`); none given: any file.
    ///
    /// Kotlin: `FileKitType.File(vararg extensions: String)`
    pub fn File<S: Into<String>>(extensions: impl IntoIterator<Item = S>) -> FileKitType {
        FileKitType { kind: FileKitTypeKind::File, extensions: extensions.into_iter().map(Into::into).collect() }
    }
}

/// Where macOS's panels may make folders, and whether they open what an alias points to (FileKit's
/// `FileKitMacOSSettings`).
///
/// Kotlin: `FileKitMacOSSettings`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FileKitMacOSSettings {
    pub can_create_directories: bool,
    /// None: the panel's own default.
    pub resolves_aliases: Option<bool>,
}

impl Default for FileKitMacOSSettings {
    fn default() -> Self {
        FileKitMacOSSettings { can_create_directories: true, resolves_aliases: None }
    }
}

/// What a file dialog does (C++'s `FileDialogRequest::Kind`; Android's KompozFiles takes it as its number).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FileDialogKind {
    /// One file or several, to open.
    #[default]
    OpenFiles = 0,
    /// A folder.
    OpenDirectory = 1,
    /// Where to save a file.
    SaveFile = 2,
}

/// What the platform is asked to show (C++'s `FileDialogRequest`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FileDialogRequest {
    pub kind: FileDialogKind,
    /// [`OpenFiles`](FileDialogKind::OpenFiles)': what files it offers.
    pub r#type: FileKitType,
    /// `OpenFiles`': several may be picked.
    pub multiple: bool,
    /// `OpenFiles`' with `multiple`: at most this many (where the platform's dialog can say so: Android's photo
    /// picker); what comes back is cut to it besides.
    pub max_items: Option<i32>,
    /// The dialog's title (macOS: its panel's message); none: the platform's own, or [`Strings`]' where it has none.
    ///
    /// [`Strings`]: crate::strings::Strings
    pub title: Option<String>,
    /// Where it opens (a path, or on Android a content URI); empty: where the platform likes.
    pub directory: String,
    /// [`SaveFile`](FileDialogKind::SaveFile)'s: the name offered, without its extension.
    pub suggested_name: String,
    /// `SaveFile`'s: the extension the name is given.
    pub default_extension: Option<String>,
    /// `SaveFile`'s: the extensions the dialog's filter offers (a hint).
    pub allowed_extensions: Vec<String>,
    pub mac_os: FileKitMacOSSettings,
}

impl FileDialogRequest {
    /// A save dialog's name: the suggested one with its default extension.
    pub fn save_name(&self) -> String {
        match &self.default_extension {
            Some(e) if !e.is_empty() => format!("{}.{e}", self.suggested_name),
            _ => self.suggested_name.clone(),
        }
    }

    /// The title it is shown with where the platform has none of its own: the request's, else the library's text
    /// for what it does.
    pub fn title_or(&self, strings: &crate::strings::Strings) -> String {
        if let Some(t) = &self.title {
            return t.clone();
        }
        match self.kind {
            FileDialogKind::OpenFiles if self.multiple => strings.open_files.clone(),
            FileDialogKind::OpenFiles => strings.open_file.clone(),
            FileDialogKind::OpenDirectory => strings.select_folder.clone(),
            FileDialogKind::SaveFile => strings.save_file.clone(),
        }
    }
}

/// What a dialog gave back (C++'s `FileDialogResult`): the files' paths (or URIs: Android's `content://`, a portal's
/// `file://`), none if it was closed without a choice; or why it couldn't be shown.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FileDialogResult {
    pub files: Vec<String>,
    pub error: Option<String>,
}

impl FileDialogResult {
    /// Closed without a choice.
    pub fn cancelled() -> FileDialogResult {
        FileDialogResult::default()
    }

    /// What was chosen.
    pub fn chosen(files: Vec<String>) -> FileDialogResult {
        FileDialogResult { files, error: None }
    }

    /// Why it couldn't be shown.
    pub fn failed(error: impl Into<String>) -> FileDialogResult {
        FileDialogResult { files: Vec::new(), error: Some(error.into()) }
    }
}

/// Where a dialog's answer goes: called once, from any thread.
pub type FileDialogDone = Box<dyn FnOnce(FileDialogResult) + Send>;
