//! What Windows' file dialogs offer in their type box (C++'s file_dialog.cpp's `filtersOf`): the request's
//! extensions, or the common images' and videos', as one filter of `*.ext` patterns, and any file after it. Plain
//! Rust: tested on every host.

use kompoz_ui::file_dialog::{FileDialogKind, FileDialogRequest, FileKitTypeKind};

/// The images' extensions offered where a picker asks for images.
pub const IMAGES: [&str; 9] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "avif", "svg"];
/// The videos'.
pub const VIDEOS: [&str; 7] = ["mp4", "webm", "mov", "mkv", "avi", "m4v", "wmv"];

/// One entry of the type box: what it says, and its patterns (`*.png;*.jpg`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Filter {
    pub name: String,
    pub patterns: String,
}

fn join<S: AsRef<str>>(extensions: &[S]) -> Filter {
    let name = extensions.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", ");
    let patterns = extensions.iter().map(|e| format!("*.{}", e.as_ref())).collect::<Vec<_>>().join(";");
    Filter { name, patterns }
}

/// The request's filters; none where it offers any file (the dialog's own box then).
pub fn filters_of(r: &FileDialogRequest) -> Vec<Filter> {
    let mut out = Vec::new();
    match r.kind {
        FileDialogKind::SaveFile if !r.allowed_extensions.is_empty() => out.push(join(&r.allowed_extensions)),
        FileDialogKind::OpenFiles => match r.r#type.kind {
            FileKitTypeKind::File if !r.r#type.extensions.is_empty() => out.push(join(&r.r#type.extensions)),
            FileKitTypeKind::File => {}
            FileKitTypeKind::Image => out.push(join(&IMAGES)),
            FileKitTypeKind::Video => out.push(join(&VIDEOS)),
            FileKitTypeKind::ImageAndVideo => out.push(join(&[IMAGES.as_slice(), VIDEOS.as_slice()].concat())),
        },
        _ => {}
    }
    // (and any file, as Windows' dialogs offer)
    if !out.is_empty() {
        out.push(Filter { name: "*.*".into(), patterns: "*.*".into() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_ui::file_dialog::FileKitType;

    fn any() -> Filter {
        Filter { name: "*.*".into(), patterns: "*.*".into() }
    }

    #[test]
    fn extensions_then_any_file() {
        let r = FileDialogRequest { r#type: FileKitType::File(["txt", "md"]), ..Default::default() };
        assert_eq!(filters_of(&r), [Filter { name: "txt, md".into(), patterns: "*.txt;*.md".into() }, any()]);
    }

    #[test]
    fn any_file_has_none() {
        assert!(filters_of(&FileDialogRequest::default()).is_empty());
        let folder = FileDialogRequest {
            kind: FileDialogKind::OpenDirectory,
            r#type: FileKitType::File(["txt"]),
            ..Default::default()
        };
        assert!(filters_of(&folder).is_empty());
        let save = FileDialogRequest { kind: FileDialogKind::SaveFile, ..Default::default() };
        assert!(filters_of(&save).is_empty());
    }

    #[test]
    fn images_and_videos_by_their_extensions() {
        let images = filters_of(&FileDialogRequest { r#type: FileKitType::Image, ..Default::default() });
        assert_eq!(images[0].patterns, "*.png;*.jpg;*.jpeg;*.gif;*.webp;*.bmp;*.heic;*.avif;*.svg");
        assert_eq!(images.len(), 2);
        let videos = filters_of(&FileDialogRequest { r#type: FileKitType::Video, ..Default::default() });
        assert_eq!(videos[0].name, "mp4, webm, mov, mkv, avi, m4v, wmv");
        let both = filters_of(&FileDialogRequest { r#type: FileKitType::ImageAndVideo, ..Default::default() });
        assert_eq!(both[0].patterns.split(';').count(), IMAGES.len() + VIDEOS.len());
        assert!(both[0].patterns.starts_with("*.png;") && both[0].patterns.ends_with(";*.wmv"));
        assert_eq!(both[1], any());
    }

    #[test]
    fn a_save_dialog_offers_its_allowed_extensions() {
        let r = FileDialogRequest {
            kind: FileDialogKind::SaveFile,
            allowed_extensions: vec!["csv".into()],
            r#type: FileKitType::Image,
            ..Default::default()
        };
        assert_eq!(filters_of(&r), [Filter { name: "csv".into(), patterns: "*.csv".into() }, any()]);
    }
}
