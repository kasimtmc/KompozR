//! Each kind's Material icon, in each theme compiled (the extended set's, Compose's `Icons.<theme>.<name>`; those
//! Material mirrors right to left from `Icons.AutoMirrored.<theme>`): a folder's `Folder`, an image's `Image`, a
//! video's `VideoFile`, a sound's `AudioFile`, a PDF's `PictureAsPdf`, an archive's `FolderZip`, code's `Code`,
//! text's `Description`, a document's `Article`, a spreadsheet's `TableChart`, a presentation's `Slideshow`, an
//! e-book's `MenuBook`, an APK's `Android`, a font's `FontDownload`, a program's `Terminal`, a disk image's `Album`, a
//! calendar's `CalendarMonth`, a contact's `ContactPage`, an email's `Email`, subtitles' `Subtitles`, a database's
//! `Storage`, a model's `ViewInAr`, a key's `Key`, anything else's `InsertDriveFile` (`Article`, `MenuBook` and
//! `InsertDriveFile` the auto-mirrored ones).

use crate::FileType;
use kompoz_material_icons_core::ImageVector;

/// A kind's icon in a theme (`$theme`: the extended set's module of it).
macro_rules! icon {
    ($kind:expr, $theme:ident) => {{
        use kompoz_material_icons_extended::Icons::$theme as I;
        use kompoz_material_icons_extended::Icons::AutoMirrored::$theme as M;
        match $kind {
            FileType::Folder => I::Folder(),
            FileType::Image => I::Image(),
            FileType::Video => I::VideoFile(),
            FileType::Audio => I::AudioFile(),
            FileType::Pdf => I::PictureAsPdf(),
            FileType::Archive => I::FolderZip(),
            FileType::Code => I::Code(),
            FileType::Text => I::Description(),
            FileType::Document => M::Article(),
            FileType::Spreadsheet => I::TableChart(),
            FileType::Presentation => I::Slideshow(),
            FileType::Ebook => M::MenuBook(),
            FileType::Apk => I::Android(),
            FileType::Font => I::FontDownload(),
            FileType::Executable => I::Terminal(),
            FileType::DiskImage => I::Album(),
            FileType::Calendar => I::CalendarMonth(),
            FileType::Contact => I::ContactPage(),
            FileType::Email => I::Email(),
            FileType::Subtitles => I::Subtitles(),
            FileType::Database => I::Storage(),
            FileType::Model => I::ViewInAr(),
            FileType::Key => I::Key(),
            FileType::Unknown => M::InsertDriveFile(),
        }
    }};
}

impl FileType {
    /// Its icon in Material's filled theme, the baseline (`Icons.Filled`).
    #[cfg(feature = "filled")]
    pub fn filled_icon(&self) -> ImageVector {
        icon!(self, Filled)
    }

    /// Its icon in Material's outlined theme (`Icons.Outlined`).
    #[cfg(feature = "outlined")]
    pub fn outlined_icon(&self) -> ImageVector {
        icon!(self, Outlined)
    }

    /// Its icon in Material's rounded theme (`Icons.Rounded`).
    #[cfg(feature = "rounded")]
    pub fn rounded_icon(&self) -> ImageVector {
        icon!(self, Rounded)
    }

    /// Its icon in Material's sharp theme (`Icons.Sharp`).
    #[cfg(feature = "sharp")]
    pub fn sharp_icon(&self) -> ImageVector {
        icon!(self, Sharp)
    }

    /// Its icon in Material's two-tone theme (`Icons.TwoTone`).
    #[cfg(feature = "two-tone")]
    pub fn two_tone_icon(&self) -> ImageVector {
        icon!(self, TwoTone)
    }
}
