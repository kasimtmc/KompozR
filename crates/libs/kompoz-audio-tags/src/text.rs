//! Text encodings the tags use (ISO-8859-1, UTF-16 with or without its byte order mark, UTF-8), base64 (an Ogg
//! picture's), ID3v1's genres, a picture's type from its bytes and its size.

/// `n` bytes of `b` at `at`, if it has them (a length read from a file never overflows the sum).
pub(crate) fn span(b: &[u8], at: usize, n: usize) -> Option<&[u8]> {
    b.get(at..at.checked_add(n)?)
}

/// ISO-8859-1's text: each byte its code point.
pub(crate) fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// `text` in ISO-8859-1, if every character is in it.
pub(crate) fn to_latin1(text: &str) -> Option<Vec<u8>> {
    text.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect()
}

/// `text` in ISO-8859-1, a character outside it as `?` (ID3v1's fixed fields).
pub(crate) fn to_latin1_lossy(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect()
}

/// UTF-16's text: its byte order from its mark (none: `big_endian`'s), the mark left out; an odd last byte and
/// lone surrogates replaced.
pub(crate) fn utf16(bytes: &[u8], big_endian: bool) -> String {
    let (bytes, be) = match bytes {
        [0xFF, 0xFE, rest @ ..] => (rest, false),
        [0xFE, 0xFF, rest @ ..] => (rest, true),
        _ => (bytes, big_endian),
    };
    let units =
        bytes.as_chunks::<2>().0.iter().map(|&c| if be { u16::from_be_bytes(c) } else { u16::from_le_bytes(c) });
    char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
}

/// `text` in UTF-16, little-endian with its byte order mark (ID3v2.3's encoding 1, as most taggers write it).
pub(crate) fn to_utf16_bom(text: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for u in text.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

/// UTF-8's text, invalid sequences replaced.
pub(crate) fn utf8(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Text that may be UTF-8 or ISO-8859-1 (RIFF INFO, AIFF's text chunks): UTF-8 where it is valid.
pub(crate) fn utf8_or_latin1(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => latin1(bytes),
    }
}

/// `bytes` without the NULs that end them.
pub(crate) fn trim_nuls(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    &bytes[..end]
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 with padding (RFC 4648).
pub(crate) fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n =
            (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Base64's bytes (padding and whitespace optional); none for another character.
pub(crate) fn unbase64(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0;
    for &c in text {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b' ' | b'\r' | b'\n' | b'\t' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// ID3v1's genres by number (Winamp's list, 0–191), as ID3v2's `(n)` references and MP4's `gnre` (n + 1) name them.
pub(crate) const GENRES: &[&str] = &[
    "Blues",
    "Classic Rock",
    "Country",
    "Dance",
    "Disco",
    "Funk",
    "Grunge",
    "Hip-Hop",
    "Jazz",
    "Metal",
    "New Age",
    "Oldies",
    "Other",
    "Pop",
    "R&B",
    "Rap",
    "Reggae",
    "Rock",
    "Techno",
    "Industrial",
    "Alternative",
    "Ska",
    "Death Metal",
    "Pranks",
    "Soundtrack",
    "Euro-Techno",
    "Ambient",
    "Trip-Hop",
    "Vocal",
    "Jazz+Funk",
    "Fusion",
    "Trance",
    "Classical",
    "Instrumental",
    "Acid",
    "House",
    "Game",
    "Sound Clip",
    "Gospel",
    "Noise",
    "Alternative Rock",
    "Bass",
    "Soul",
    "Punk",
    "Space",
    "Meditative",
    "Instrumental Pop",
    "Instrumental Rock",
    "Ethnic",
    "Gothic",
    "Darkwave",
    "Techno-Industrial",
    "Electronic",
    "Pop-Folk",
    "Eurodance",
    "Dream",
    "Southern Rock",
    "Comedy",
    "Cult",
    "Gangsta",
    "Top 40",
    "Christian Rap",
    "Pop/Funk",
    "Jungle",
    "Native American",
    "Cabaret",
    "New Wave",
    "Psychedelic",
    "Rave",
    "Showtunes",
    "Trailer",
    "Lo-Fi",
    "Tribal",
    "Acid Punk",
    "Acid Jazz",
    "Polka",
    "Retro",
    "Musical",
    "Rock & Roll",
    "Hard Rock",
    "Folk",
    "Folk-Rock",
    "National Folk",
    "Swing",
    "Fast Fusion",
    "Bebop",
    "Latin",
    "Revival",
    "Celtic",
    "Bluegrass",
    "Avantgarde",
    "Gothic Rock",
    "Progressive Rock",
    "Psychedelic Rock",
    "Symphonic Rock",
    "Slow Rock",
    "Big Band",
    "Chorus",
    "Easy Listening",
    "Acoustic",
    "Humour",
    "Speech",
    "Chanson",
    "Opera",
    "Chamber Music",
    "Sonata",
    "Symphony",
    "Booty Bass",
    "Primus",
    "Porn Groove",
    "Satire",
    "Slow Jam",
    "Club",
    "Tango",
    "Samba",
    "Folklore",
    "Ballad",
    "Power Ballad",
    "Rhythmic Soul",
    "Freestyle",
    "Duet",
    "Punk Rock",
    "Drum Solo",
    "A Cappella",
    "Euro-House",
    "Dance Hall",
    "Goa",
    "Drum & Bass",
    "Club-House",
    "Hardcore Techno",
    "Terror",
    "Indie",
    "BritPop",
    "Afro-Punk",
    "Polsk Punk",
    "Beat",
    "Christian Gangsta Rap",
    "Heavy Metal",
    "Black Metal",
    "Crossover",
    "Contemporary Christian",
    "Christian Rock",
    "Merengue",
    "Salsa",
    "Thrash Metal",
    "Anime",
    "J-Pop",
    "Synthpop",
    "Abstract",
    "Art Rock",
    "Baroque",
    "Bhangra",
    "Big Beat",
    "Breakbeat",
    "Chillout",
    "Downtempo",
    "Dub",
    "EBM",
    "Eclectic",
    "Electro",
    "Electroclash",
    "Emo",
    "Experimental",
    "Garage",
    "Global",
    "IDM",
    "Illbient",
    "Industro-Goth",
    "Jam Band",
    "Krautrock",
    "Leftfield",
    "Lounge",
    "Math Rock",
    "New Romantic",
    "Nu-Breakz",
    "Post-Punk",
    "Post-Rock",
    "Psytrance",
    "Shoegaze",
    "Space Rock",
    "Trop Rock",
    "World Music",
    "Neoclassical",
    "Audiobook",
    "Audio Theatre",
    "Neue Deutsche Welle",
    "Podcast",
    "Indie Rock",
    "G-Funk",
    "Dubstep",
    "Garage Rock",
    "Psybient",
];

/// A genre's ID3v1 number, by its name whatever its case.
pub(crate) fn genre_number(name: &str) -> Option<u8> {
    GENRES.iter().position(|g| g.eq_ignore_ascii_case(name)).and_then(|i| u8::try_from(i).ok())
}

/// An ID3v2 `TCON` value as its genre's name: `(17)`, `17` and `(17)Rock` are `Rock`, `(RX)` Remix, `(CR)` Cover;
/// text as it is.
pub(crate) fn id3_genre(value: &str) -> String {
    let v = value.trim();
    if let Ok(n) = v.parse::<usize>() {
        return GENRES.get(n).map_or_else(|| v.to_string(), |g| (*g).to_string());
    }
    if let Some(rest) = v.strip_prefix('(')
        && let Some((inner, after)) = rest.split_once(')')
    {
        if !after.is_empty() && !after.starts_with('(') {
            return after.to_string();
        }
        if let Ok(n) = inner.parse::<usize>()
            && let Some(g) = GENRES.get(n)
        {
            return (*g).to_string();
        }
        match inner {
            "RX" => return "Remix".into(),
            "CR" => return "Cover".into(),
            _ => {}
        }
    }
    v.to_string()
}

/// A picture's MIME type from its first bytes: JPEG, PNG, GIF, BMP, WebP, TIFF; none for others.
pub(crate) fn picture_mime(data: &[u8]) -> Option<&'static str> {
    match data {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'B', b'M', ..] => Some("image/bmp"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => Some("image/tiff"),
        _ => None,
    }
}

/// A PNG's or a JPEG's width, height and bits per pixel, read from its header (FLAC's PICTURE block carries them);
/// none for another picture or a broken one.
pub(crate) fn picture_size(data: &[u8]) -> Option<(u32, u32, u32)> {
    if data.len() >= 26 && data.starts_with(&[0x89, b'P', b'N', b'G']) && &data[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
        let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
        let channels = match data[25] {
            0 => 1,
            2 => 3,
            3 => 1,
            4 => 2,
            6 => 4,
            _ => return None,
        };
        return Some((w, h, u32::from(data[24]) * channels));
    }
    if data.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < data.len() {
            if data[i] != 0xFF {
                return None;
            }
            let marker = data[i + 1];
            if marker == 0xFF {
                i += 1;
                continue;
            }
            let len = usize::from(u16::from_be_bytes([data[i + 2], data[i + 3]]));
            // (the start of a frame: SOF0–SOF15 but DHT, JPG and DAC)
            if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                let h = u32::from(u16::from_be_bytes([data[i + 5], data[i + 6]]));
                let w = u32::from(u16::from_be_bytes([data[i + 7], data[i + 8]]));
                let components = u32::from(data[i + 9]);
                return Some((w, h, u32::from(data[i + 4]) * components));
            }
            i += 2 + len;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips() {
        for n in 0..10 {
            let bytes: Vec<u8> = (0..n).map(|i| (i * 37) as u8).collect();
            assert_eq!(unbase64(base64(&bytes).as_bytes()).unwrap(), bytes);
        }
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(unbase64(b"TW E=\n").unwrap(), b"Ma");
        assert!(unbase64(b"T*").is_none());
    }

    #[test]
    fn utf16_reads_either_order_and_its_mark() {
        let s = "Şarkı ğüçö";
        assert_eq!(utf16(&to_utf16_bom(s), true), s);
        let be: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(utf16(&be, true), s);
    }

    #[test]
    fn genres_read_as_id3_writes_them() {
        assert_eq!(GENRES.len(), 192);
        assert_eq!(id3_genre("(17)"), "Rock");
        assert_eq!(id3_genre("17"), "Rock");
        assert_eq!(id3_genre("(17)Hard"), "Hard");
        assert_eq!(id3_genre("(RX)"), "Remix");
        assert_eq!(id3_genre("Türkçe Pop"), "Türkçe Pop");
        assert_eq!(genre_number("rock"), Some(17));
    }

    #[test]
    fn latin1_only_where_every_character_is() {
        assert_eq!(to_latin1("çö").unwrap(), vec![0xE7, 0xF6]);
        assert!(to_latin1("ş").is_none());
        assert_eq!(to_latin1_lossy("aşb"), b"a?b");
    }
}
