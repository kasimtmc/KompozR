//! FLAC in containers: Ogg FLAC (`flac --ogg`), and FLAC copied by ffmpeg into Matroska and MP4. Their headers
//! (Ogg's first packets, Matroska's CodecPrivate, MP4's `dfLa` box) read as the native file's metadata, and their
//! frames decode bit-exactly as `flac -d` decodes the native file.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{Kind, decode_native, dir, ffmpeg, flac_stream, ogg_packets, reference, signal};
use kompoz_flac::{FlacDecoder, Metadata};

const TAGS: &[&str] = &["-T", "TITLE=Kompoz test", "-T", "ARTIST=Nobody", "-T", "COMMENT=a=b"];

/// The native stream the container tests start from, its source and its metadata.
fn native(name: &str, channels: usize, bits: u32, extra: &[&str]) -> Option<(PathBuf, Vec<i32>, Metadata)> {
    let src = signal(Kind::Mixed, channels, bits, 30000, 9);
    let args: Vec<&str> = TAGS.iter().chain(extra).copied().collect();
    let path = flac_stream(&format!("{name}.flac"), &src, channels, bits, 48000, &args)?;
    let bytes = std::fs::read(&path).unwrap();
    let d = decode_native(&bytes);
    assert!(d.samples == src);
    Some((path, src, d.meta))
}

#[test]
fn native_metadata() {
    let Some((_, _, meta)) = native("meta", 2, 16, &["-S", "1s", "--padding=1000"]) else { return };
    let info = meta.stream_info;
    assert_eq!((info.sample_rate, info.channels, info.bits_per_sample, info.total_samples), (48000, 2, 16, 30000));
    assert_eq!((info.min_block, info.max_block), (4096, 4096));
    assert!(info.min_frame > 0 && info.max_frame >= info.min_frame);
    assert!(meta.vendor.starts_with("reference libFLAC"), "{}", meta.vendor);
    assert!(meta.comments.contains(&("TITLE".into(), "Kompoz test".into())));
    assert!(meta.comments.contains(&("COMMENT".into(), "a=b".into())));
    // One point a second (the last second's too, if any; placeholders left out).
    assert!(!meta.seek_table.is_empty());
    assert_eq!(meta.seek_table[0].sample, 0);
    assert_eq!(meta.seek_table[0].offset, 0);
    assert_eq!(meta.seek_table[0].samples, 4096);
    eprintln!("native metadata: {info:?}, {} seek points, {} comments", meta.seek_table.len(), meta.comments.len());
}

#[test]
fn ogg_flac() {
    for (name, ch, bits) in [("ogg", 2, 16), ("ogg-6ch-24", 6, 24)] {
        let src = signal(Kind::Mixed, ch, bits, 30000, 9);
        let args: Vec<&str> = TAGS.iter().chain(&["--ogg", "-8"]).copied().collect();
        let Some(path) = flac_stream(&format!("{name}.oga"), &src, ch, bits, 44100, &args) else { return };
        let packets = ogg_packets(&std::fs::read(&path).unwrap());
        let mut meta = Metadata::parse_ogg_first(&packets[0]).unwrap();
        let headers = u16::from_be_bytes([packets[0][7], packets[0][8]]) as usize;
        let mut last = false;
        for p in &packets[1..=headers] {
            last = meta.add_block(p).unwrap();
        }
        assert!(last, "the last header packet's block says it's the last");
        let info = meta.stream_info;
        assert_eq!((info.channels as usize, info.bits_per_sample as u32, info.sample_rate), (ch, bits, 44100));
        assert!(meta.comments.contains(&("ARTIST".into(), "Nobody".into())));
        let mut dec = FlacDecoder::new(&info);
        let mut out = Vec::new();
        for p in &packets[1 + headers..] {
            assert_eq!(dec.frame_len(p).unwrap(), Some(p.len()));
            dec.decode_i32(p, &mut out).unwrap();
        }
        assert!(out == src && out == reference(&path), "{name}: not bit-exact");
        assert_eq!(common::md5(&out, bits), info.md5);
        eprintln!(
            "{name}: {} audio packets, {} samples: bit-exact with flac -d, MD5 matches",
            packets.len() - 1 - headers,
            out.len()
        );
    }
}

/// `ffmpeg -i <native> -c:a copy <name>`.
fn remux(native: &Path, name: &str) -> PathBuf {
    let path = dir().join(name);
    if !path.exists() {
        let tmp =
            dir().join(format!("{}.{}.part.{}", name, std::process::id(), path.extension().unwrap().to_str().unwrap()));
        let o = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(native)
            .args(["-c:a", "copy", "-strict", "experimental"])
            .arg(&tmp)
            .output()
            .unwrap();
        assert!(o.status.success(), "ffmpeg failed to make {name}: {}", String::from_utf8_lossy(&o.stderr));
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

/// An EBML variable-length number at `pos`: its value (the length marker kept for IDs) and its length.
fn vint(b: &[u8], pos: usize, keep_marker: bool) -> (u64, usize) {
    let len = b[pos].leading_zeros() as usize + 1;
    let mut v = if keep_marker { b[pos] as u64 } else { (b[pos] as u64) & (0xFF >> len) };
    for i in 1..len {
        v = v << 8 | b[pos + i] as u64;
    }
    (v, len)
}

/// Calls `f(id, body)` for each EBML element in `b`, descending into the master elements a FLAC track's data is
/// in (Segment, Tracks, TrackEntry, Cluster, BlockGroup).
fn ebml(b: &[u8], f: &mut dyn FnMut(u64, &[u8])) {
    let mut pos = 0;
    while pos < b.len() {
        let (id, n) = vint(b, pos, true);
        let (size, m) = vint(b, pos + n, false);
        let body = pos + n + m;
        // An unknown size (all ones) runs to the end of the parent.
        let end = if size == (1u64 << (7 * m)) - 1 { b.len() } else { (body + size as usize).min(b.len()) };
        match id {
            0x18538067 | 0x1654AE6B | 0xAE | 0x1F43B675 | 0xA0 => ebml(&b[body..end], f),
            _ => f(id, &b[body..end]),
        }
        pos = end;
    }
}

#[test]
fn matroska() {
    if !ffmpeg() {
        eprintln!("ffmpeg is not installed: skipped");
        return;
    }
    for (name, ch, bits) in [("mkv", 2, 16), ("mkv-8ch-24", 8, 24)] {
        let Some((path, src, native_meta)) = native(name, ch, bits, &["-5"]) else { return };
        let mka = remux(&path, &format!("{name}.mka"));
        let bytes = std::fs::read(&mka).unwrap();
        let mut private = None;
        let mut frames = Vec::new();
        ebml(&bytes, &mut |id, body| match id {
            0x63A2 => private = Some(body.to_vec()),
            // SimpleBlock or Block: track number, timecode, flags (no lacing for FLAC), the frame.
            0xA3 | 0xA1 => {
                let (_, n) = vint(body, 0, false);
                assert_eq!(body[n + 2] & 0x06, 0, "laced block");
                frames.push(body[n + 3..].to_vec());
            }
            _ => {}
        });
        let private = private.expect("CodecPrivate");
        let (meta, used) = Metadata::parse_native(&private).unwrap();
        assert_eq!(used, private.len());
        assert_eq!(meta.stream_info, native_meta.stream_info);
        let mut dec = FlacDecoder::new(&meta.stream_info);
        let mut out = Vec::new();
        for f in &frames {
            dec.decode_i32(f, &mut out).unwrap();
        }
        assert!(out == src && out == reference(&path), "{name}: not bit-exact");
        eprintln!(
            "{name}.mka: CodecPrivate's STREAMINFO is the native one's; {} blocks, {} samples bit-exact",
            frames.len(),
            out.len()
        );
    }
}

/// The top-level MP4 box `kind`'s body.
fn mp4_box<'a>(b: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    let mut pos = 0;
    while pos + 8 <= b.len() {
        let size = u32::from_be_bytes(b[pos..pos + 4].try_into().unwrap()) as usize;
        let (head, size) = match size {
            1 => (16, u64::from_be_bytes(b[pos + 8..pos + 16].try_into().unwrap()) as usize),
            0 => (8, b.len() - pos),
            s => (8, s),
        };
        if &b[pos + 4..pos + 8] == kind {
            return Some(&b[pos + head..pos + size]);
        }
        pos += size;
    }
    None
}

#[test]
fn mp4() {
    if !ffmpeg() {
        eprintln!("ffmpeg is not installed: skipped");
        return;
    }
    for (name, ch, bits) in [("mp4", 2, 16), ("mp4-3ch-24", 3, 24)] {
        let Some((path, src, native_meta)) = native(name, ch, bits, &["-8"]) else { return };
        let mp4 = remux(&path, &format!("{name}.mp4"));
        let bytes = std::fs::read(&mp4).unwrap();
        // The dfLa box (inside the fLaC sample entry): its size, "dfLa", then its payload.
        let at = bytes.windows(4).position(|w| w == b"dfLa").expect("a dfLa box");
        let size = u32::from_be_bytes(bytes[at - 4..at].try_into().unwrap()) as usize;
        let meta = Metadata::parse_dfla(&bytes[at + 4..at - 4 + size]).unwrap();
        assert_eq!(meta.stream_info, native_meta.stream_info);
        // The frames lie one after another in mdat: frame_len finds each.
        let mdat = mp4_box(&bytes, b"mdat").expect("mdat");
        let mut dec = FlacDecoder::new(&meta.stream_info);
        let mut out = Vec::new();
        let mut pos = 0;
        let mut frames = 0;
        while pos < mdat.len() {
            let len = dec.frame_len(&mdat[pos..]).unwrap().expect("a whole frame");
            dec.decode_i32(&mdat[pos..pos + len], &mut out).unwrap();
            pos += len;
            frames += 1;
        }
        assert!(out == src && out == reference(&path), "{name}: not bit-exact");
        eprintln!(
            "{name}: dfLa's STREAMINFO is the native one's; {frames} frames in mdat, {} samples bit-exact",
            out.len()
        );
    }
}
