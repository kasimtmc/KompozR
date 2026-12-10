//! The conformance tests' helpers: streams made with the installed ffmpeg (libvorbis's encoder or ffmpeg's own),
//! libvorbis's float decode of them (ffmpeg with `-c:a libvorbis` as the decoder, `f32le` out), a minimal Ogg
//! reader and writer, and the sample-by-sample comparison. Without ffmpeg (or its libvorbis) the stream tests pass
//! with a note, skipped.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use kompoz_vorbis::VorbisDecoder;

/// Whether ffmpeg with libvorbis's encoder and decoder is installed.
pub fn ffmpeg() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let Ok(out) = Command::new("ffmpeg").args(["-hide_banner", "-encoders"]).output() else { return false };
        let encoders = String::from_utf8_lossy(&out.stdout);
        let Ok(out) = Command::new("ffmpeg").args(["-hide_banner", "-decoders"]).output() else { return false };
        let decoders = String::from_utf8_lossy(&out.stdout);
        encoders.contains(" libvorbis ") && decoders.contains(" libvorbis ")
    })
}

/// A name for a file being made, unique to this call (tests making the same file at once each write their own,
/// then rename it into place).
fn part_name(name: &str, ext: &str) -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    format!("{name}.{}-{}.part.{ext}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

pub fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-vorbis-streams");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A stream made (once, then kept in the target directory) by `ffmpeg <args> -f ogg <name>.ogg`; `None` without
/// ffmpeg.
pub fn stream(name: &str, args: &[&str]) -> Option<PathBuf> {
    if !ffmpeg() {
        eprintln!("ffmpeg with libvorbis is not installed: {name} skipped");
        return None;
    }
    let path = dir().join(format!("{name}.ogg"));
    if path.exists() {
        return Some(path);
    }
    let tmp = dir().join(part_name(name, "ogg"));
    let status = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .args(["-f", "ogg"])
        .arg(&tmp)
        .status()
        .unwrap();
    assert!(status.success(), "ffmpeg failed to make {name}");
    std::fs::rename(&tmp, &path).unwrap();
    Some(path)
}

/// libvorbis's decode of an Ogg Vorbis file (through ffmpeg's libvorbis wrapper), interleaved f32 in WAVE channel
/// order. The wrapper gives libvorbis's channels as coded (Vorbis's order: L C R for 3 channels, L C R BL BR LFE
/// for 5.1, ...) under ffmpeg's layout; they are put in WAVE order here, as ffmpeg's own decoder gives them.
pub fn reference(path: &Path, channels: usize) -> Vec<f32> {
    let coded = decode_with(path, "libvorbis");
    let order: &[usize] = match channels {
        3 => &[0, 2, 1],
        5 => &[0, 2, 1, 3, 4],
        6 => &[0, 2, 1, 5, 3, 4],
        7 => &[0, 2, 1, 6, 5, 3, 4],
        8 => &[0, 2, 1, 7, 5, 6, 3, 4],
        _ => return coded,
    };
    coded.chunks_exact(channels).flat_map(|frame| order.iter().map(|&c| frame[c])).collect()
}

/// An Ogg Vorbis file decoded by ffmpeg with `decoder` (`libvorbis`, or `vorbis`: ffmpeg's own), interleaved f32
/// in the channel order that decoder gives.
pub fn decode_with(path: &Path, decoder: &str) -> Vec<f32> {
    let raw = path.with_extension(format!("{decoder}.f32"));
    if !raw.exists() {
        let tmp = dir().join(part_name(&path.file_stem().unwrap().to_string_lossy(), "f32"));
        let status = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-c:a", decoder, "-i"])
            .arg(path)
            .args(["-f", "f32le"])
            .arg(&tmp)
            .status()
            .unwrap();
        assert!(status.success(), "{decoder} failed to decode {}", path.display());
        std::fs::rename(&tmp, &raw).unwrap();
    }
    std::fs::read(&raw).unwrap().as_chunks::<4>().0.iter().map(|&b| f32::from_le_bytes(b)).collect()
}

/// An Ogg packet: its data and its page's granule position when it is the last packet ending on the page.
pub struct Packet {
    pub data: Vec<u8>,
    pub granule: Option<i64>,
}

/// The packets of the first logical stream of an Ogg file (pages are trusted: these are the tests' own files).
pub fn ogg_packets(bytes: &[u8]) -> Vec<Packet> {
    let mut packets = Vec::new();
    let mut partial: Vec<u8> = Vec::new();
    let mut at = 0;
    let mut serial = None;
    while at + 27 <= bytes.len() && &bytes[at..at + 4] == b"OggS" {
        let segments = bytes[at + 26] as usize;
        let lacing = &bytes[at + 27..at + 27 + segments];
        let granule = i64::from_le_bytes(bytes[at + 6..at + 14].try_into().unwrap());
        let page_serial = u32::from_le_bytes(bytes[at + 14..at + 18].try_into().unwrap());
        let mut body = at + 27 + segments;
        let length: usize = lacing.iter().map(|&l| l as usize).sum();
        let next = body + length;
        if *serial.get_or_insert(page_serial) == page_serial {
            let first = packets.len();
            for &l in lacing {
                partial.extend_from_slice(&bytes[body..body + l as usize]);
                body += l as usize;
                if l < 255 {
                    packets.push(Packet { data: std::mem::take(&mut partial), granule: None });
                }
            }
            if packets.len() > first && granule != -1 {
                packets.last_mut().unwrap().granule = Some(granule);
            }
        }
        at = next;
    }
    packets
}

/// Ogg's CRC-32 (polynomial 0x04c11db7, not reflected, initial 0).
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &b in data {
        crc ^= (b as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 { crc << 1 ^ 0x04c1_1db7 } else { crc << 1 };
        }
    }
    crc
}

/// An Ogg file of one logical stream: each packet on its own page(s), with its granule position (-1: none).
pub fn ogg_file(packets: &[(Vec<u8>, i64)]) -> Vec<u8> {
    let mut file = Vec::new();
    let mut sequence = 0u32;
    for (i, (data, granule)) in packets.iter().enumerate() {
        // Segments of the packet, split over pages of at most 255 segments.
        let mut lacing: Vec<u8> = vec![255; data.len() / 255];
        lacing.push((data.len() % 255) as u8);
        let mut offset = 0;
        let chunks: Vec<&[u8]> = lacing.chunks(255).collect();
        for (c, chunk) in chunks.iter().enumerate() {
            let last_chunk = c + 1 == chunks.len();
            let mut flags = 0u8;
            if c > 0 {
                flags |= 1;
            }
            if i == 0 {
                flags |= 2;
            }
            if i + 1 == packets.len() && last_chunk {
                flags |= 4;
            }
            let body_length: usize = chunk.iter().map(|&l| l as usize).sum();
            let mut page = b"OggS".to_vec();
            page.push(0);
            page.push(flags);
            page.extend_from_slice(&(if last_chunk { *granule } else { -1 }).to_le_bytes());
            page.extend_from_slice(&0x4b6f_6d70u32.to_le_bytes());
            page.extend_from_slice(&sequence.to_le_bytes());
            page.extend_from_slice(&[0; 4]);
            page.push(chunk.len() as u8);
            page.extend_from_slice(chunk);
            page.extend_from_slice(&data[offset..offset + body_length]);
            offset += body_length;
            let crc = crc32(&page);
            page[22..26].copy_from_slice(&crc.to_le_bytes());
            file.extend_from_slice(&page);
            sequence += 1;
        }
    }
    file
}

/// Our decode of a whole Ogg Vorbis file: the decoder and the interleaved samples of every packet.
pub fn decode_file(path: &Path) -> (VorbisDecoder, Vec<f32>) {
    let bytes = std::fs::read(path).unwrap();
    let packets = ogg_packets(&bytes);
    assert!(packets.len() >= 3, "{}: no headers", path.display());
    let mut decoder = VorbisDecoder::new(&packets[0].data, &packets[1].data, &packets[2].data).unwrap();
    let mut out = Vec::new();
    for p in &packets[3..] {
        decoder.decode(&p.data, &mut out).unwrap();
    }
    (decoder, out)
}

/// The comparison of a decode with the reference's.
#[derive(Debug)]
pub struct Comparison {
    /// Where the reference starts in ours, in frames.
    pub offset: usize,
    /// Frames compared.
    pub frames: usize,
    pub max_difference: f32,
    /// Signal-to-noise ratio of ours against the reference (dB; infinite for identical output).
    pub snr: f64,
    /// The reference's peak.
    pub peak: f32,
}

/// Compares `ours` with `reference` (both interleaved `channels`): the reference is ours with some frames trimmed
/// at the start and end (by the container's granule positions), found as the offset that matches best.
pub fn compare(ours: &[f32], reference: &[f32], channels: usize) -> Comparison {
    let ours_frames = ours.len() / channels;
    let ref_frames = reference.len() / channels;
    assert!(ref_frames > 0 && ours_frames >= ref_frames, "ours {ours_frames} frames, the reference {ref_frames}");
    // The first frames of the reference that are not silent locate it.
    let start = reference.iter().position(|&v| v.abs() > 1e-4).map_or(0, |i| i / channels);
    let probe = (ref_frames - start).min(256);
    let mut best = (f64::INFINITY, 0);
    for offset in 0..=(ours_frames - ref_frames) {
        let mut error = 0f64;
        for i in start * channels..(start + probe) * channels {
            error += (ours[i + offset * channels] - reference[i]).abs() as f64;
            if error >= best.0 {
                break;
            }
        }
        if error < best.0 {
            best = (error, offset);
        }
    }
    let offset = best.1;
    let ours = &ours[offset * channels..offset * channels + reference.len()];
    let mut max_difference = 0f32;
    let (mut signal, mut noise) = (0f64, 0f64);
    let mut peak = 0f32;
    for (&a, &b) in ours.iter().zip(reference) {
        max_difference = max_difference.max((a - b).abs());
        peak = peak.max(b.abs());
        signal += b as f64 * b as f64;
        noise += (a - b) as f64 * (a - b) as f64;
    }
    let snr = if noise == 0.0 { f64::INFINITY } else { 10.0 * (signal / noise).log10() };
    Comparison { offset, frames: ref_frames, max_difference, snr, peak }
}
