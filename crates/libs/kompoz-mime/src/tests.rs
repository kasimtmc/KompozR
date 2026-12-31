use crate::*;

#[test]
fn the_table_is_sorted_and_each_extension_once() {
    let ext: Vec<&str> = table::BY_EXTENSION.iter().map(|(e, _)| *e).collect();
    for w in ext.windows(2) {
        assert!(w[0] < w[1], "{} before {}", w[0], w[1]);
    }
    for (e, t) in table::BY_EXTENSION {
        assert_eq!(*e, e.to_ascii_lowercase());
        assert_eq!(*t, t.to_ascii_lowercase());
        assert!(t.contains('/'), "{t}");
    }
    // (an alias names a type of the table, never one of its own; a preferred extension is the type's)
    for (alias, name) in table::ALIASES {
        assert_ne!(alias, name);
        assert!(!table::BY_EXTENSION.iter().any(|(_, t)| t == alias), "{alias} is in the table");
    }
    for (t, e) in table::PREFERRED {
        let t = canonical(t);
        assert_eq!(MimeTypeMap::get_singleton().get_mime_type_from_extension(e), Some(t.as_str()), "{e}");
    }
}

#[test]
fn mime_type_map_as_androids() {
    let map = MimeTypeMap::get_singleton();
    assert_eq!(map.get_mime_type_from_extension("pdf"), Some("application/pdf"));
    assert_eq!(map.get_mime_type_from_extension("PNG"), Some("image/png"));
    assert_eq!(map.get_mime_type_from_extension(".mkv"), Some("video/x-matroska"));
    assert_eq!(map.get_mime_type_from_extension("apk"), Some("application/vnd.android.package-archive"));
    assert_eq!(map.get_mime_type_from_extension("rs"), Some("text/rust"));
    assert_eq!(map.get_mime_type_from_extension("nope"), None);
    assert!(map.has_extension("docx") && !map.has_extension(""));
    assert_eq!(map.get_extension_from_mime_type("image/jpeg"), Some("jpg"));
    assert_eq!(map.get_extension_from_mime_type("IMAGE/JPEG; q=1"), Some("jpg"));
    assert_eq!(map.get_extension_from_mime_type("text/plain"), Some("txt"));
    assert_eq!(map.get_extension_from_mime_type("application/x-zip-compressed"), Some("zip"));
    assert_eq!(map.get_extension_from_mime_type("text/xml"), Some("xml"));
    assert_eq!(map.get_extension_from_mime_type("application/x-nothing"), None);
    assert!(map.has_mime_type("audio/wav") && map.has_mime_type("text/html") && !map.has_mime_type("x/y"));
    assert_eq!(MimeTypeMap::get_file_extension_from_url("https://example.org/a/b.tar.gz?x=1#top"), "gz");
    assert_eq!(MimeTypeMap::get_file_extension_from_url("file:///sdcard/My%20File.PDF"), "PDF");
    assert_eq!(MimeTypeMap::get_file_extension_from_url("/sdcard/my file.pdf"), "");
    assert_eq!(MimeTypeMap::get_file_extension_from_url("https://example.org/dir/"), "");
    assert_eq!(MimeTypeMap::get_file_extension_from_url("README"), "");
}

#[test]
fn types_normalized_compared_and_by_their_other_names() {
    assert_eq!(normalize_mime_type(" Text/HTML; charset=UTF-8"), "text/html");
    assert_eq!(canonical_mime_type("audio/mp3"), "audio/mpeg");
    assert_eq!(canonical_mime_type("image/png"), "image/png");
    assert!(compare_mime_types("image/png", "image/*"));
    assert!(compare_mime_types("image/png", "*/*"));
    assert!(compare_mime_types("Image/PNG", "image/png"));
    assert!(compare_mime_types("application/x-zip-compressed", "application/zip"));
    assert!(!compare_mime_types("video/mp4", "image/*"));
    assert!(!compare_mime_types("image/png", "image/jpeg"));
}

#[test]
fn types_by_name() {
    assert_eq!(guess_content_type_from_name("Makefile"), Some("text/x-makefile"));
    assert_eq!(guess_content_type_from_name("/src/Dockerfile"), Some("text/x-dockerfile"));
    assert_eq!(guess_content_type_from_name("C:\\work\\CMakeLists.txt"), Some("text/x-cmake"));
    assert_eq!(guess_content_type_from_name(".bashrc"), Some("application/x-shellscript"));
    assert_eq!(guess_content_type_from_name(".hidden"), None);
    assert_eq!(guess_content_type_from_name("backup.tar.gz"), Some("application/x-compressed-tar"));
    assert_eq!(guess_content_type_from_name("a.gz"), Some("application/gzip"));
    assert_eq!(guess_content_type_from_name("Photo.JPEG"), Some("image/jpeg"));
    assert_eq!(guess_content_type_from_name("https://x.org/song.mp3?dl=1"), Some("audio/mpeg"));
    assert_eq!(guess_content_type_from_name("noextension"), None);
    // (a plain name or path keeps its '#' and '?': valid in file names; only a URL has a query and a fragment)
    assert_eq!(guess_content_type_from_name("Sinfonia #20.flac"), Some("audio/flac"));
    assert_eq!(guess_content_type_from_name("Track #3.mp3"), Some("audio/mpeg"));
    assert_eq!(guess_content_type_from_name("what?.pdf"), Some("application/pdf"));
    assert_eq!(guess_content_type_from_name("/music/a#b/Sinfonia #20.flac"), Some("audio/flac"));
    assert_eq!(guess_content_type_from_name("C:\\Music\\Track #3.mp3"), Some("audio/mpeg"));
    assert_eq!(guess_content_type_from_name("Old #2.tar.gz"), Some("application/x-compressed-tar"));
    assert_eq!(guess_content_type_from_name("file:///music/song.ogg#t=30"), Some("audio/ogg"));
    assert_eq!(guess_content_type_from_name("content://media/a.pdf?x=1"), Some("application/pdf"));
    assert_eq!(guess_content_type_from_name("1x://not-a-scheme.txt"), Some("text/plain"));
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, data) in entries {
        out.extend_from_slice(b"PK\x03\x04\x14\0\0\0\0\0\0\0\0\0\0\0\0\0");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
    }
    out
}

#[test]
fn types_by_magic_numbers() {
    let g = guess_content_type_from_bytes;
    assert_eq!(g(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), Some("image/png"));
    assert_eq!(g(b"\xff\xd8\xff\xe0\0\x10JFIF"), Some("image/jpeg"));
    assert_eq!(g(b"GIF89a\x01\0"), Some("image/gif"));
    assert_eq!(g(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
    assert_eq!(g(b"RIFF\0\0\0\0WAVEfmt "), Some("audio/x-wav"));
    assert_eq!(g(b"RIFF\0\0\0\0AVI LIST"), Some("video/x-msvideo"));
    assert_eq!(g(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"), Some("image/heic"));
    assert_eq!(g(b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf"), Some("image/avif"));
    assert_eq!(g(b"\0\0\0\x18ftypmp42\0\0\0\0isommp42"), Some("video/mp4"));
    assert_eq!(g(b"\0\0\0\x14ftypqt  \0\0\0\0qt  "), Some("video/quicktime"));
    assert_eq!(g(b"\0\0\0\x18ftypM4A \0\0\0\0M4A mp42"), Some("audio/mp4"));
    assert_eq!(g(b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\x82\x84webm"), Some("video/webm"));
    assert_eq!(g(b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\x82\x88matroska"), Some("video/x-matroska"));
    assert_eq!(g(b"OggS\0\x02\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0OpusHead"), Some("audio/opus"));
    assert_eq!(g(b"OggS\0\x02\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01vorbis"), Some("audio/ogg"));
    assert_eq!(g(b"fLaC\0\0\0\x22"), Some("audio/flac"));
    assert_eq!(g(b"ID3\x04\0\0\0\0\0\0"), Some("audio/mpeg"));
    assert_eq!(g(b"\xff\xfb\x90\x64"), Some("audio/mpeg"));
    assert_eq!(g(b"\xff\xf1\x50\x80"), Some("audio/aac"));
    assert_eq!(g(b"%PDF-1.7\n"), Some("application/pdf"));
    assert_eq!(g(b"\x1f\x8b\x08\0"), Some("application/gzip"));
    assert_eq!(g(b"7z\xbc\xaf\x27\x1c\0\x04"), Some("application/x-7z-compressed"));
    assert_eq!(g(b"Rar!\x1a\x07\x01\0"), Some("application/vnd.rar"));
    assert_eq!(g(b"\xfd7zXZ\0\0\x04"), Some("application/x-xz"));
    assert_eq!(g(b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\x3e\0"), Some("application/x-sharedlib"));
    assert_eq!(g(b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x02\0\x3e\0"), Some("application/x-executable"));
    assert_eq!(g(b"\xca\xfe\xba\xbe\0\0\0\x02"), Some("application/x-mach-binary"));
    assert_eq!(g(b"\xca\xfe\xba\xbe\0\0\0\x41"), Some("application/java-vm"));
    assert_eq!(g(b"\0asm\x01\0\0\0"), Some("application/wasm"));
    assert_eq!(g(b"SQLite format 3\0\x10\0"), Some("application/vnd.sqlite3"));
    assert_eq!(g(b"OTTO\0\x0a\0\x80"), Some("font/otf"));
    assert_eq!(g(b"wOF2\0\x01\0\0"), Some("font/woff2"));
    let mut tar = vec![b'a'; 100];
    tar.resize(512, 0);
    tar[257..262].copy_from_slice(b"ustar");
    assert_eq!(g(&tar), Some("application/x-tar"));
    let mut mz = b"MZ\x90\0\x03\0\0\0".to_vec();
    mz.resize(128, 0);
    assert_eq!(g(&mz), Some("application/x-msdownload"));
    // (a text beginning so is text)
    assert_eq!(
        g(b"MZ is a name, and this is a line of text long enough to be read as a program's header if it were"),
        Some("text/plain")
    );
    assert_eq!(g(b"true and false are words and this text goes on"), Some("text/plain"));
    assert_eq!(g(&[0u8, 1, 2, 3, 0, 0, 7, 9]), None);
    assert_eq!(g(b""), None);
}

#[test]
fn zips_told_apart() {
    let g = guess_content_type_from_bytes;
    assert_eq!(
        g(&zip_of(&[("mimetype", b"application/epub+zip"), ("META-INF/container.xml", b"<x/>")])),
        Some("application/epub+zip")
    );
    assert_eq!(
        g(&zip_of(&[("mimetype", b"application/vnd.oasis.opendocument.text"), ("content.xml", b"<x/>")])),
        Some("application/vnd.oasis.opendocument.text")
    );
    assert_eq!(
        g(&zip_of(&[("[Content_Types].xml", b"<x/>"), ("word/document.xml", b"<x/>")])),
        Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document")
    );
    assert_eq!(
        g(&zip_of(&[("[Content_Types].xml", b"<x/>"), ("xl/workbook.xml", b"<x/>")])),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
    assert_eq!(
        g(&zip_of(&[("[Content_Types].xml", b"<x/>"), ("ppt/presentation.xml", b"<x/>")])),
        Some("application/vnd.openxmlformats-officedocument.presentationml.presentation")
    );
    assert_eq!(
        g(&zip_of(&[("AndroidManifest.xml", b"\x03\0"), ("classes.dex", b"dex\n")])),
        Some("application/vnd.android.package-archive")
    );
    assert_eq!(
        g(&zip_of(&[("META-INF/", b""), ("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0")])),
        Some("application/java-archive")
    );
    assert_eq!(g(&zip_of(&[("notes.txt", b"hello")])), Some("application/zip"));
}

#[test]
fn text_by_its_start() {
    let g = guess_content_type_from_bytes;
    assert_eq!(g(b"#!/usr/bin/env python3\nprint(1)\n"), Some("text/x-python"));
    assert_eq!(g(b"#!/bin/bash\necho hi\n"), Some("application/x-shellscript"));
    assert_eq!(g(b"#!/usr/bin/perl -w\n"), Some("application/x-perl"));
    assert_eq!(g(b"#!/usr/bin/env -S node --harmony\n"), Some("text/javascript"));
    assert_eq!(g(b"\xef\xbb\xbf<!DOCTYPE html><html>"), Some("text/html"));
    assert_eq!(g(b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>"), Some("image/svg+xml"));
    assert_eq!(g(b"<?xml version=\"1.0\"?>\n<project/>"), Some("application/xml"));
    assert_eq!(g(b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"), Some("text/calendar"));
    assert_eq!(g(b"BEGIN:VCARD\r\nVERSION:3.0\r\n"), Some("text/vcard"));
    assert_eq!(g(b"-----BEGIN CERTIFICATE-----\nMIIB"), Some("application/x-pem-file"));
    assert_eq!(g("Merhaba dünya, çalışıyor\n".as_bytes()), Some("text/plain"));
    // (a character cut by the sniffed length is still text; a broken one isn't)
    assert_eq!(g(&"ğğğ".as_bytes()[..5]), Some("text/plain"));
    assert_eq!(g(b"abc\xff\xfedef"), None);
    assert_eq!(g(b"\xff\xfeh\0i\0"), Some("text/plain"));
}

#[test]
fn files_by_name_then_bytes() {
    let dir = std::env::temp_dir().join(format!("kompoz-mime-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(guess_content_type_from_file(&dir), Some(MIME_TYPE_DIR));
    let named = dir.join("report.pdf");
    std::fs::write(&named, b"not really a pdf").unwrap();
    assert_eq!(guess_content_type_from_file(&named), Some("application/pdf"));
    let bare = dir.join("download");
    std::fs::write(&bare, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
    assert_eq!(guess_content_type_from_file(&bare), Some("image/png"));
    assert_eq!(guess_content_type_from_file(dir.join("missing")), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn parents_by_the_specifications_rules() {
    assert_eq!(mime_type_parents("text/x-csrc"), ["text/plain"]);
    assert_eq!(mime_type_parents("text/plain"), ["application/octet-stream"]);
    assert_eq!(mime_type_parents("Image/PNG; x=1"), ["application/octet-stream"]);
    assert!(mime_type_parents("inode/directory").is_empty());
    assert!(mime_type_parents("application/octet-stream").is_empty());
    assert!(is_mime_type_a("text/x-csrc", "text/plain"));
    assert!(is_mime_type_a("TEXT/X-CSRC", "application/octet-stream"));
    assert!(is_mime_type_a("image/png", "image/*") && is_mime_type_a("image/png", "*/*"));
    assert!(is_mime_type_a("audio/mp3", "audio/mpeg") && is_mime_type_a("image/png", "image/png"));
    assert!(!is_mime_type_a("image/png", "text/plain"));
    assert!(!is_mime_type_a("inode/directory", "application/octet-stream"));
    // (a crate's unit tests have no system database: the table answers)
    assert!(!uses_shared_mime_info());
}
