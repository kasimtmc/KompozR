//! A file's type from its first bytes: their magic numbers (Java's `URLConnection.guessContentTypeFromStream`, with
//! the shared MIME database's kinds), then whether they are text.

/// The type a file's first bytes say (the more of them, the surer: [`SNIFF_LENGTH`](crate::SNIFF_LENGTH) tell a ZIP's
/// kind): an image, a sound, a video, a document, an archive (a ZIP told apart as an APK, a JAR, an EPUB, an
/// OpenDocument or an Office Open XML document), an executable, a font, a database, a script by its `#!` line, an
/// XML, HTML or SVG document, a calendar, a contact; `text/plain` for other text (UTF-8, or UTF-16 with its byte
/// order mark); none for bytes of no kind it knows.
pub(crate) fn guess_content_type_from_bytes(bytes: &[u8]) -> Option<&'static str> {
    // (UTF-16's byte order mark before an MPEG audio frame's sync, which it would match)
    if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff") {
        return Some("text/plain");
    }
    binary(bytes).or_else(|| text(bytes)).or_else(|| weak(bytes))
}

fn at(bytes: &[u8], offset: usize, magic: &[u8]) -> bool {
    bytes.len() >= offset + magic.len() && &bytes[offset..offset + magic.len()] == magic
}

fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && bytes.windows(needle.len()).any(|w| w == needle)
}

fn u32_be(bytes: &[u8], offset: usize) -> Option<u32> {
    bytes.get(offset..offset + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn binary(b: &[u8]) -> Option<&'static str> {
    let starts = |magic: &[u8]| at(b, 0, magic);
    // ---- images
    if starts(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if starts(b"\xff\xd8\xff") {
        return Some("image/jpeg");
    }
    if starts(b"GIF87a") || starts(b"GIF89a") {
        return Some("image/gif");
    }
    if starts(b"RIFF") && b.len() >= 12 {
        return match &b[8..12] {
            b"WEBP" => Some("image/webp"),
            b"WAVE" => Some("audio/x-wav"),
            b"AVI " => Some("video/x-msvideo"),
            _ => None,
        };
    }
    if starts(b"II*\0") || starts(b"MM\0*") {
        return Some(if at(b, 8, b"CR") { "image/x-canon-cr2" } else { "image/tiff" });
    }
    if starts(b"BM") && b.len() >= 18 && matches!(b[14], 12 | 40 | 52 | 56 | 64 | 108 | 124) && b[15..18] == [0, 0, 0] {
        return Some("image/bmp");
    }
    if (starts(b"\0\0\x01\0") || starts(b"\0\0\x02\0")) && b.len() >= 6 && b[4] > 0 && b[5] == 0 {
        return Some("image/x-icon");
    }
    if starts(b"8BPS") {
        return Some("image/vnd.adobe.photoshop");
    }
    if starts(b"gimp xcf") {
        return Some("image/x-xcf");
    }
    if starts(b"icns") {
        return Some("image/x-icns");
    }
    if starts(b"\xff\x0a") || starts(b"\0\0\0\x0cJXL \r\n\x87\n") {
        return Some("image/jxl");
    }
    if starts(b"AT&TFORM") {
        return Some("image/vnd.djvu");
    }
    if starts(b"#?RADIANCE") || starts(b"#?RGBE") {
        return Some("image/vnd.radiance");
    }
    // ---- ISO base media (MP4, QuickTime, HEIF, AVIF, 3GP)
    if at(b, 4, b"ftyp") && b.len() >= 12 {
        return Some(iso_media(b));
    }
    // ---- sound, video
    if starts(b"\x1a\x45\xdf\xa3") {
        let head = &b[..b.len().min(64)];
        return Some(if contains(head, b"webm") { "video/webm" } else { "video/x-matroska" });
    }
    if starts(b"OggS") {
        return Some(if contains(&b[..b.len().min(64)], b"OpusHead") {
            "audio/opus"
        } else if contains(&b[..b.len().min(64)], b"\x80theora") {
            "video/ogg"
        } else {
            "audio/ogg"
        });
    }
    if starts(b"fLaC") {
        return Some("audio/flac");
    }
    if starts(b"ID3") {
        return Some("audio/mpeg");
    }
    if starts(b"MThd") {
        return Some("audio/midi");
    }
    if starts(b"#!AMR") {
        return Some("audio/amr");
    }
    if starts(b"FORM") && b.len() >= 12 && (&b[8..12] == b"AIFF" || &b[8..12] == b"AIFC") {
        return Some("audio/x-aiff");
    }
    if starts(b"FLV\x01") {
        return Some("video/x-flv");
    }
    if starts(b"\0\0\x01\xba") || starts(b"\0\0\x01\xb3") {
        return Some("video/mpeg");
    }
    // (an MPEG audio frame's sync: layer 0 is AAC's ADTS)
    if b.len() >= 2 && b[0] == 0xff && b[1] & 0xe0 == 0xe0 && b[1] & 0x18 != 0x08 {
        return Some(if (b[1] >> 1) & 3 == 0 { "audio/aac" } else { "audio/mpeg" });
    }
    // ---- documents
    if starts(b"%PDF-") {
        return Some("application/pdf");
    }
    if starts(b"%!PS") {
        return Some("application/postscript");
    }
    if starts(b"{\\rtf") {
        return Some("application/rtf");
    }
    if starts(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") {
        return Some("application/x-ole-storage");
    }
    // ---- archives
    if starts(b"PK\x03\x04") {
        return Some(zip(b));
    }
    if starts(b"PK\x05\x06") || starts(b"PK\x07\x08") {
        return Some("application/zip");
    }
    if starts(b"\x1f\x8b") {
        return Some("application/gzip");
    }
    if starts(b"BZh") && b.len() >= 4 && (b'1'..=b'9').contains(&b[3]) {
        return Some("application/x-bzip2");
    }
    if starts(b"\xfd7zXZ\0") {
        return Some("application/x-xz");
    }
    if starts(b"7z\xbc\xaf\x27\x1c") {
        return Some("application/x-7z-compressed");
    }
    if starts(b"Rar!\x1a\x07") {
        return Some("application/vnd.rar");
    }
    if starts(b"\x28\xb5\x2f\xfd") {
        return Some("application/zstd");
    }
    if starts(b"\x04\x22\x4d\x18") {
        return Some("application/x-lz4");
    }
    if starts(b"LZIP") {
        return Some("application/x-lzip");
    }
    if starts(b"MSCF") {
        return Some("application/vnd.ms-cab-compressed");
    }
    if starts(b"\xed\xab\xee\xdb") {
        return Some("application/x-rpm");
    }
    if starts(b"!<arch>\n") {
        return Some(if at(b, 8, b"debian-binary") {
            "application/vnd.debian.binary-package"
        } else {
            "application/x-archive"
        });
    }
    if starts(b"070701") || starts(b"070702") || starts(b"070707") {
        return Some("application/x-cpio");
    }
    if at(b, 257, b"ustar") {
        return Some("application/x-tar");
    }
    if at(b, 0x8001, b"CD001") {
        return Some("application/x-iso9660-image");
    }
    // ---- executables, code
    if starts(b"\x7fELF") {
        let le = b.get(5) == Some(&1);
        let kind =
            b.get(16..18).map(|t| if le { u16::from_le_bytes([t[0], t[1]]) } else { u16::from_be_bytes([t[0], t[1]]) });
        return Some(match kind {
            Some(2) => "application/x-executable",
            Some(3) => "application/x-sharedlib",
            Some(4) => "application/x-core",
            _ => "application/x-object",
        });
    }
    if starts(b"\xfe\xed\xfa\xce")
        || starts(b"\xfe\xed\xfa\xcf")
        || starts(b"\xce\xfa\xed\xfe")
        || starts(b"\xcf\xfa\xed\xfe")
    {
        return Some("application/x-mach-binary");
    }
    if starts(b"\xca\xfe\xba\xbe") {
        // (a universal Mach-O binary counts its architectures, a few; a class file has its version there, 45 on)
        return Some(if u32_be(b, 4).is_some_and(|n| n < 30) {
            "application/x-mach-binary"
        } else {
            "application/java-vm"
        });
    }
    if starts(b"\0asm") {
        return Some("application/wasm");
    }
    if starts(b"dex\n") {
        return Some("application/vnd.android.dex");
    }
    if starts(b"SQLite format 3\0") {
        return Some("application/vnd.sqlite3");
    }
    // ---- fonts
    if starts(b"\0\x01\0\0") && b.len() >= 12 && u16::from_be_bytes([b[4], b[5]]) < 256 && b[12..].len() >= 4 {
        return Some("font/ttf");
    }
    if starts(b"OTTO") {
        return Some("font/otf");
    }
    if starts(b"ttcf") {
        return Some("font/collection");
    }
    if starts(b"wOFF") {
        return Some("font/woff");
    }
    if starts(b"wOF2") {
        return Some("font/woff2");
    }
    None
}

/// The signatures text could begin with too (`MZ`, `true`, an MPEG transport stream's `G` every 188 bytes): read
/// once the bytes are known not to be text.
fn weak(b: &[u8]) -> Option<&'static str> {
    if b.len() >= 377 && b[0] == 0x47 && b[188] == 0x47 && b[376] == 0x47 {
        return Some("video/mp2t");
    }
    if at(b, 0, b"MZ") && b.len() >= 64 {
        return Some("application/x-msdownload");
    }
    if at(b, 0, b"true") && b.len() >= 12 {
        return Some("font/ttf");
    }
    None
}

/// An ISO base media file's type by its brands.
fn iso_media(b: &[u8]) -> &'static str {
    let major = &b[8..12];
    let size = (u32_be(b, 0).unwrap_or(0) as usize).clamp(16, b.len().max(16));
    let compatible: Vec<&[u8; 4]> =
        b.get(16..size.min(b.len())).map_or(Vec::new(), |c| c.as_chunks::<4>().0.iter().collect());
    let has = |brand: &[u8; 4]| major == brand || compatible.contains(&brand);
    if has(b"avif") || has(b"avis") {
        return "image/avif";
    }
    match major {
        b"heic" | b"heix" | b"heim" | b"heis" => return "image/heic",
        b"hevc" | b"hevx" => return "image/heic-sequence",
        b"mif1" | b"msf1" => return if has(b"heic") || has(b"heix") { "image/heic" } else { "image/heif" },
        b"crx " => return "image/x-canon-cr3",
        b"M4A " | b"M4B " | b"M4P " => return "audio/mp4",
        b"M4V " | b"M4VH" | b"M4VP" => return "video/x-m4v",
        b"qt  " => return "video/quicktime",
        b"jxl " => return "image/jxl",
        _ => {}
    }
    if major.starts_with(b"3g2") {
        return "video/3gpp2";
    }
    if major.starts_with(b"3g") {
        return "video/3gpp";
    }
    "video/mp4"
}

/// A ZIP's type by its first entries: an APK, a JAR, an EPUB or an OpenDocument (its first entry `mimetype`, stored,
/// saying it), an Office Open XML document (its `word/`, `xl/` or `ppt/` folder), else a plain ZIP.
fn zip(b: &[u8]) -> &'static str {
    // (the first entry's name and, stored, its data)
    let name_len = b.get(26..28).map_or(0, |n| u16::from_le_bytes([n[0], n[1]]) as usize);
    let extra_len = b.get(28..30).map_or(0, |n| u16::from_le_bytes([n[0], n[1]]) as usize);
    let name = b.get(30..30 + name_len).unwrap_or(&[]);
    if name == b"mimetype" {
        let data = b.get(30 + name_len + extra_len..).unwrap_or(&[]);
        let data = &data[..data.len().min(80)];
        for (said, t) in [
            (&b"application/epub+zip"[..], "application/epub+zip"),
            (b"application/vnd.oasis.opendocument.text-template", "application/vnd.oasis.opendocument.text-template"),
            (b"application/vnd.oasis.opendocument.text", "application/vnd.oasis.opendocument.text"),
            (
                b"application/vnd.oasis.opendocument.spreadsheet-template",
                "application/vnd.oasis.opendocument.spreadsheet-template",
            ),
            (b"application/vnd.oasis.opendocument.spreadsheet", "application/vnd.oasis.opendocument.spreadsheet"),
            (b"application/vnd.oasis.opendocument.presentation", "application/vnd.oasis.opendocument.presentation"),
            (b"application/vnd.oasis.opendocument.graphics", "application/vnd.oasis.opendocument.graphics"),
            (b"application/vnd.oasis.opendocument.formula", "application/vnd.oasis.opendocument.formula"),
            (b"application/vnd.oasis.opendocument.database", "application/vnd.oasis.opendocument.database"),
        ] {
            if data.starts_with(said) {
                return t;
            }
        }
    }
    if contains(b, b"AndroidManifest.xml") || contains(b, b"classes.dex") {
        return "application/vnd.android.package-archive";
    }
    if contains(b, b"[Content_Types].xml") || contains(b, b"_rels/.rels") {
        if contains(b, b"word/") {
            return "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
        }
        if contains(b, b"xl/") {
            return "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
        }
        if contains(b, b"ppt/") {
            return "application/vnd.openxmlformats-officedocument.presentationml.presentation";
        }
    }
    if contains(b, b"META-INF/MANIFEST.MF") || name == b"META-INF/" {
        return "application/java-archive";
    }
    "application/zip"
}

/// Text's type: a script by its `#!` line, a markup document by its start, a calendar, a contact, a key, else
/// `text/plain`; none where the bytes aren't text.
fn text(b: &[u8]) -> Option<&'static str> {
    let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b);
    if b.is_empty() || !is_text(b) {
        return None;
    }
    let start = {
        let i = b.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(b.len());
        &b[i..]
    };
    let lower: Vec<u8> = start.iter().take(512).map(|c| c.to_ascii_lowercase()).collect();
    if let Some(line) = b.strip_prefix(b"#!") {
        let line = &line[..line.iter().position(|&c| c == b'\n').unwrap_or(line.len())];
        let line = String::from_utf8_lossy(line);
        let mut words = line.split_whitespace();
        let mut program = words.next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
        if program == "env" {
            program = words.find(|w| !w.starts_with('-')).unwrap_or("").to_string();
        }
        let program = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        return Some(match program {
            "python" | "pypy" => "text/x-python",
            "perl" => "application/x-perl",
            "ruby" => "text/x-ruby",
            "node" | "deno" | "bun" => "text/javascript",
            "php" => "application/x-php",
            "lua" | "luajit" => "text/x-lua",
            "awk" | "gawk" | "mawk" => "text/x-awk",
            "tclsh" | "wish" => "text/x-tcl",
            _ => "application/x-shellscript",
        });
    }
    if lower.starts_with(b"<!doctype html") || lower.starts_with(b"<html") || lower.starts_with(b"<head") {
        return Some("text/html");
    }
    if lower.starts_with(b"<svg")
        || (lower.starts_with(b"<?xml") || lower.starts_with(b"<!doctype svg")) && contains(&lower, b"<svg")
    {
        return Some("image/svg+xml");
    }
    if lower.starts_with(b"<?xml") {
        return Some(if contains(&lower, b"<html") { "application/xhtml+xml" } else { "application/xml" });
    }
    if start.starts_with(b"BEGIN:VCALENDAR") {
        return Some("text/calendar");
    }
    if start.starts_with(b"BEGIN:VCARD") {
        return Some("text/vcard");
    }
    if start.starts_with(b"-----BEGIN PGP") {
        return Some("application/pgp-signature");
    }
    if start.starts_with(b"-----BEGIN ") {
        return Some("application/x-pem-file");
    }
    if start.starts_with(b"WEBVTT") {
        return Some("text/vtt");
    }
    Some("text/plain")
}

/// Whether bytes are UTF-8 text: valid (a sequence cut at their end aside), no NUL and no control character but
/// tab, the line ends, form feed and escape.
fn is_text(b: &[u8]) -> bool {
    let valid = match std::str::from_utf8(b) {
        Ok(_) => true,
        // (the sniffed length may cut a character in two)
        Err(e) => e.error_len().is_none() && b.len() - e.valid_up_to() < 4,
    };
    valid && !b.iter().any(|&c| c < 0x20 && !matches!(c, b'\t' | b'\n' | b'\r' | 0x0c | 0x1b))
}
