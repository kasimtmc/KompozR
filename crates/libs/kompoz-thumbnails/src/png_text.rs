//! A PNG file's text chunks, read and written in place without its image decoded: `tEXt` (Latin-1) and uncompressed
//! `iTXt` (UTF-8), what the Thumbnail Managing Standard's keys are written in (a `zTXt`'s compressed text is left
//! alone: no thumbnailer writes its keys so). A thumbnail's keys are read wherever its chunks are (before its image
//! data, as GdkPixbuf and Qt write them, or after).

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// A chunk of a PNG file: its kind and where its data is.
struct Chunk {
    kind: [u8; 4],
    /// The chunk's first byte (its length) and its data's range.
    start: usize,
    data: std::ops::Range<usize>,
}

/// The chunks of `bytes`, in order (none where it isn't a PNG file: its signature, a chunk past its end).
fn chunks(bytes: &[u8]) -> Option<Vec<Chunk>> {
    if bytes.len() < 8 || &bytes[..8] != SIGNATURE {
        return None;
    }
    let mut out = Vec::new();
    let mut at = 8;
    while at + 12 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[at..at + 4].try_into().ok()?) as usize;
        let kind: [u8; 4] = bytes[at + 4..at + 8].try_into().ok()?;
        let end = at.checked_add(12)?.checked_add(length)?;
        if end > bytes.len() {
            return None;
        }
        out.push(Chunk { kind, start: at, data: at + 8..at + 8 + length });
        at = end;
        if &kind == b"IEND" {
            break;
        }
    }
    Some(out)
}

/// A text chunk's key and text (none for another chunk, a compressed one, or one that isn't well made).
fn text_of(kind: &[u8; 4], data: &[u8]) -> Option<(String, String)> {
    match kind {
        b"tEXt" => {
            let nul = data.iter().position(|&b| b == 0)?;
            let latin1 = |b: &[u8]| b.iter().map(|&c| c as char).collect::<String>();
            Some((latin1(&data[..nul]), latin1(&data[nul + 1..])))
        }
        b"iTXt" => {
            let nul = data.iter().position(|&b| b == 0)?;
            let key = std::str::from_utf8(&data[..nul]).ok()?.to_string();
            let rest = &data[nul + 1..];
            let (compressed, rest) = (*rest.first()?, rest.get(2..)?);
            if compressed != 0 {
                return None;
            }
            let lang_end = rest.iter().position(|&b| b == 0)?;
            let rest = &rest[lang_end + 1..];
            let translated_end = rest.iter().position(|&b| b == 0)?;
            Some((key, std::str::from_utf8(&rest[translated_end + 1..]).ok()?.to_string()))
        }
        _ => None,
    }
}

/// The text keys of the PNG file `bytes`, in order (none: not a PNG file).
pub fn texts(bytes: &[u8]) -> Option<Vec<(String, String)>> {
    let chunks = chunks(bytes)?;
    Some(chunks.iter().filter_map(|c| text_of(&c.kind, &bytes[c.data.clone()])).collect())
}

/// A `tEXt` chunk of `key` and `text` (Latin-1: a text with other characters as an `iTXt`, UTF-8, uncompressed).
pub fn text_chunk(key: &str, text: &str) -> Vec<u8> {
    let latin1 = text.chars().all(|c| (c as u32) < 0x100);
    let (kind, data): (&[u8; 4], Vec<u8>) = if latin1 {
        let mut d: Vec<u8> = key.bytes().collect();
        d.push(0);
        d.extend(text.chars().map(|c| c as u8));
        (b"tEXt", d)
    } else {
        let mut d: Vec<u8> = key.bytes().collect();
        d.extend([0, 0, 0, 0, 0]); // (not compressed, no method, no language, no translated key)
        d.extend(text.bytes());
        (b"iTXt", d)
    };
    let mut chunk = Vec::with_capacity(data.len() + 12);
    chunk.extend((data.len() as u32).to_be_bytes());
    chunk.extend(kind);
    chunk.extend(&data);
    let mut crc = crc32fast::Hasher::new();
    crc.update(kind);
    crc.update(&data);
    chunk.extend(crc.finalize().to_be_bytes());
    chunk
}

/// `bytes` (a PNG file) with the text of each key of `changes` set: its chunk written again where it has one (the
/// first; any others of the key taken away), else added before the image data. None: not a PNG file.
pub fn with_texts(bytes: &[u8], changes: &[(&str, &str)]) -> Option<Vec<u8>> {
    let chunks = chunks(bytes)?;
    let mut out = Vec::with_capacity(bytes.len() + 64);
    out.extend_from_slice(&bytes[..8]);
    let mut done = vec![false; changes.len()];
    let end_of = |c: &Chunk| c.data.end + 4;
    for c in &chunks {
        let key = text_of(&c.kind, &bytes[c.data.clone()]).map(|(k, _)| k);
        if let Some(i) = key.as_deref().and_then(|k| changes.iter().position(|(ck, _)| *ck == k)) {
            if !done[i] {
                out.extend(text_chunk(changes[i].0, changes[i].1));
                done[i] = true;
            }
            continue;
        }
        if &c.kind == b"IDAT" || &c.kind == b"IEND" {
            for (i, (k, t)) in changes.iter().enumerate() {
                if !done[i] {
                    out.extend(text_chunk(k, t));
                    done[i] = true;
                }
            }
        }
        out.extend_from_slice(&bytes[c.start..end_of(c)]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-pixel PNG the png crate writes, with `texts` as tEXt chunks.
    fn png_with(texts: &[(&str, &str)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, 1, 1);
        e.set_color(png::ColorType::Rgba);
        for (k, t) in texts {
            e.add_text_chunk(k.to_string(), t.to_string()).unwrap();
        }
        let mut w = e.write_header().unwrap();
        w.write_image_data(&[1, 2, 3, 4]).unwrap();
        w.finish().unwrap();
        out
    }

    #[test]
    fn texts_are_read_and_written_again() {
        let png = png_with(&[("Thumb::URI", "file:///a.png"), ("Thumb::MTime", "12")]);
        assert_eq!(
            texts(&png).unwrap(),
            [("Thumb::URI".to_string(), "file:///a.png".to_string()), ("Thumb::MTime".into(), "12".into())]
        );
        let moved = with_texts(&png, &[("Thumb::URI", "file:///b%20c.png"), ("Software", "KompozR ü")]).unwrap();
        let read = texts(&moved).unwrap();
        assert_eq!(read[0], ("Thumb::URI".to_string(), "file:///b%20c.png".to_string()), "in its place");
        assert_eq!(read[1], ("Thumb::MTime".to_string(), "12".to_string()));
        assert_eq!(read[2], ("Software".to_string(), "KompozR ü".to_string()), "added (Latin-1)");
        // Still a PNG the decoder reads, every CRC right.
        let mut decoder = png::Decoder::new(std::io::Cursor::new(&moved)).read_info().unwrap();
        let mut buf = vec![0; decoder.output_buffer_size().unwrap()];
        decoder.next_frame(&mut buf).unwrap();
        assert_eq!(buf, [1, 2, 3, 4]);
        // A text of another script goes as an iTXt.
        let utf8 = with_texts(&png, &[("Description", "Fotoğraf — 写真")]).unwrap();
        assert!(texts(&utf8).unwrap().contains(&("Description".to_string(), "Fotoğraf — 写真".to_string())));
        assert_eq!(texts(b"not a png"), None);
        assert_eq!(texts(&png[..png.len() - 5]).map(|t| t.len()), Some(2), "a cut end loses only the end");
    }
}
