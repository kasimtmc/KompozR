use crate::FileType::{self, *};

#[test]
fn kinds_of_mime_types() {
    let k = FileType::of_mime_type;
    assert_eq!(k("inode/directory"), Folder);
    assert_eq!(k("vnd.android.document/directory"), Folder);
    assert_eq!(k("image/png"), Image);
    assert_eq!(k("image/svg+xml"), Image);
    assert_eq!(k("image/vnd.djvu"), Ebook);
    assert_eq!(k("video/mp4"), Video);
    assert_eq!(k("audio/mpeg"), Audio);
    assert_eq!(k("audio/mp3"), Audio);
    assert_eq!(k("application/pdf"), Pdf);
    assert_eq!(k("application/zip"), Archive);
    assert_eq!(k("application/x-zip-compressed"), Archive);
    assert_eq!(k("application/x-compressed-tar"), Archive);
    assert_eq!(k("application/vnd.android.package-archive"), Apk);
    assert_eq!(k("text/plain; charset=utf-8"), Text);
    assert_eq!(k("text/markdown"), Text);
    assert_eq!(k("text/rust"), Code);
    assert_eq!(k("text/x-kotlin"), Code);
    assert_eq!(k("application/json"), Code);
    assert_eq!(k("application/x-shellscript"), Code);
    assert_eq!(k("application/vnd.openxmlformats-officedocument.wordprocessingml.document"), Document);
    assert_eq!(k("application/vnd.oasis.opendocument.text"), Document);
    assert_eq!(k("application/msword"), Document);
    assert_eq!(k("application/vnd.ms-excel"), Spreadsheet);
    assert_eq!(k("text/csv"), Spreadsheet);
    assert_eq!(k("application/vnd.openxmlformats-officedocument.presentationml.presentation"), Presentation);
    assert_eq!(k("application/epub+zip"), Ebook);
    assert_eq!(k("font/ttf"), Font);
    assert_eq!(k("application/x-font-ttf"), Font);
    assert_eq!(k("application/x-executable"), Executable);
    assert_eq!(k("application/x-msdownload"), Executable);
    assert_eq!(k("application/x-iso9660-image"), DiskImage);
    assert_eq!(k("text/calendar"), Calendar);
    assert_eq!(k("text/vcard"), Contact);
    assert_eq!(k("message/rfc822"), Email);
    assert_eq!(k("application/x-subrip"), Subtitles);
    assert_eq!(k("application/vnd.sqlite3"), Database);
    assert_eq!(k("model/gltf+json"), Model);
    assert_eq!(k("application/x-pem-file"), Key);
    assert_eq!(k("application/octet-stream"), Unknown);
    assert_eq!(k(""), Unknown);
}

#[test]
fn kinds_of_names_extensions_and_files() {
    assert_eq!(FileType::of_file_name("Holiday.JPG"), Image);
    assert_eq!(FileType::of_file_name("Makefile"), Code);
    assert_eq!(FileType::of_file_name("/home/me/backup.tar.gz"), Archive);
    assert_eq!(FileType::of_file_name("Sinfonia #20.flac"), Audio, "a plain name keeps its #");
    assert_eq!(FileType::of_file_name("what?.pdf"), Pdf, "and its ?");
    assert_eq!(FileType::of_file_name("notes.txt"), Text);
    assert_eq!(FileType::of_file_name("main.rs"), Code);
    assert_eq!(FileType::of_file_name("Raf.apk"), Apk);
    assert_eq!(FileType::of_file_name("no-extension"), Unknown);
    assert_eq!(FileType::of_extension("xlsx"), Spreadsheet);
    assert_eq!(FileType::of_extension("pptx"), Presentation);
    assert_eq!(FileType::of_extension("woff2"), Font);
    assert_eq!(FileType::of("x", None, true), Folder);
    assert_eq!(FileType::of("document", Some("application/pdf"), false), Pdf);
    assert_eq!(FileType::of("song.mp3", Some("application/octet-stream"), false), Audio);
    let dir = std::env::temp_dir().join(format!("kompoz-file-icons-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("download"), b"%PDF-1.4\n").unwrap();
    assert_eq!(FileType::of_file(dir.join("download")), Pdf);
    assert_eq!(FileType::of_file(&dir), Folder);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[cfg(all(feature = "filled", feature = "outlined", feature = "rounded", feature = "sharp", feature = "two-tone"))]
fn every_kind_has_an_icon_in_every_theme() {
    assert_eq!(FileType::entries().len(), 24);
    assert_eq!(FileType::default(), Unknown);
    for kind in FileType::entries() {
        let icons =
            [kind.filled_icon(), kind.outlined_icon(), kind.rounded_icon(), kind.sharp_icon(), kind.two_tone_icon()];
        for icon in &icons {
            assert!(icon.default_width().0 > 0.0, "{kind:?}");
        }
        assert_ne!(icons[0].name(), "", "{kind:?}");
    }
    use kompoz_material_icons_extended::Icons;
    assert_eq!(Folder.filled_icon(), Icons::Filled::Folder());
    assert_eq!(Pdf.outlined_icon(), Icons::Outlined::PictureAsPdf());
    assert_eq!(Unknown.rounded_icon(), Icons::AutoMirrored::Rounded::InsertDriveFile());
    assert_eq!(Email.sharp_icon(), Icons::Sharp::Email());
    assert_eq!(Apk.two_tone_icon(), Icons::TwoTone::Android());
    // (every kind's own icon)
    let names: std::collections::HashSet<String> =
        FileType::entries().iter().map(|k| k.filled_icon().name().to_string()).collect();
    assert_eq!(names.len(), FileType::entries().len());
}
