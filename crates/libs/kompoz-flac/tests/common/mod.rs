//! The conformance tests' helpers: test signals written as WAVE files, streams made from them by the installed
//! `flac` (libFLAC) and ffmpeg, libFLAC's own decode of them (`flac -d`), and a check that ours is the same,
//! sample for sample, and matches the source and STREAMINFO's MD5. Without the tools the tests pass with a note,
//! skipped.

#![allow(dead_code)]

pub mod craft;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use kompoz_flac::{FlacDecoder, FrameHeader, Md5, Metadata};

/// Whether the `flac` command line tool is installed.
pub fn flac() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| Command::new("flac").arg("--version").output().is_ok_and(|o| o.status.success()))
}

/// Whether ffmpeg with its FLAC encoder is installed.
pub fn ffmpeg() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let Ok(out) = Command::new("ffmpeg").args(["-hide_banner", "-encoders"]).output() else { return false };
        String::from_utf8_lossy(&out.stdout).contains(" flac ")
    })
}

/// A name for a file being made, unique to this call (tests making the same file at once each write their own,
/// then rename it into place).
fn part_name(name: &str) -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    format!("{name}.{}-{}.part", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

pub fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-flac-streams");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A small deterministic random number generator (xorshift64*).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    /// Uniform in -1..1.
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

/// What a test signal sounds like.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Tones (different in each channel), a sweep and a little noise, at most -1 dBFS: what LPC predicts well.
    Music,
    /// Full-scale white noise: what nothing predicts (VERBATIM subframes).
    Noise,
    /// Digital silence (CONSTANT subframes).
    Silence,
    /// Music whose low `n` bits are zero (wasted bits).
    Wasted(u32),
    /// Music with stretches of silence and of noise, and channels that are equal or opposite (every subframe
    /// type and stereo mode in one stream).
    Mixed,
}

/// `n` sample frames of `channels` interleaved channels of `bits` bits.
pub fn signal(kind: Kind, channels: usize, bits: u32, n: usize, seed: u64) -> Vec<i32> {
    let mut rng = Rng::new(seed);
    let max = ((1i64 << (bits - 1)) - 1) as f64;
    let min = -(1i64 << (bits - 1));
    let mut out = Vec::with_capacity(n * channels);
    let mut sweep = 0.0f64;
    for i in 0..n {
        let t = i as f64;
        sweep += 0.0005 + 0.3 * (i as f64 / n as f64);
        let section = i * 8 / n.max(1);
        for c in 0..channels {
            let music = 0.45 * (t * 0.031 * (c + 1) as f64).sin()
                + 0.25 * (t * 0.0071 * (c as f64 + 1.5)).sin()
                + 0.15 * sweep.sin()
                + 0.02 * rng.unit();
            let v = match kind {
                Kind::Music | Kind::Wasted(_) => music * 0.89,
                Kind::Noise => rng.unit(),
                Kind::Silence => 0.0,
                Kind::Mixed => match section {
                    1 => 0.0,
                    3 => rng.unit(),
                    5 if c % 2 == 1 => -1.0,
                    6 if c % 2 == 1 => 1.0,
                    _ => music * 0.89,
                },
            };
            let mut s = ((v * max).round() as i64).clamp(min, max as i64);
            match kind {
                Kind::Wasted(w) => s &= !((1i64 << w) - 1),
                // Channel 1 a copy (or the negation) of channel 0 in sections 5 and 6.
                Kind::Mixed if section == 5 && c % 2 == 1 => s = out[out.len() - 1] as i64,
                Kind::Mixed if section == 6 && c % 2 == 1 => s = (-(out[out.len() - 1] as i64)).clamp(min, max as i64),
                _ => {}
            }
            out.push(s as i32);
        }
    }
    out
}

/// WAVE's channel mask for `channels` channels, as libFLAC expects them.
fn channel_mask(channels: usize) -> u32 {
    [0x4, 0x3, 0x7, 0x33, 0x37, 0x3F, 0x70F, 0x63F][channels - 1]
}

/// Writes `samples` (interleaved, `bits` bits each) as a WAVE_FORMAT_EXTENSIBLE file.
pub fn write_wav(path: &Path, samples: &[i32], channels: usize, bits: u32, rate: u32) {
    let container = bits.div_ceil(8) * 8;
    let width = (container / 8) as usize;
    let mut data = Vec::with_capacity(samples.len() * width);
    for &s in samples {
        let v = (s as i64) << (container - bits);
        if container == 8 {
            data.push((v + 128) as u8);
        } else {
            data.extend_from_slice(&v.to_le_bytes()[..width]);
        }
    }
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&0xFFFEu16.to_le_bytes());
    fmt.extend_from_slice(&(channels as u16).to_le_bytes());
    fmt.extend_from_slice(&rate.to_le_bytes());
    fmt.extend_from_slice(&(rate.wrapping_mul((channels * width) as u32)).to_le_bytes());
    fmt.extend_from_slice(&((channels * width) as u16).to_le_bytes());
    fmt.extend_from_slice(&(container as u16).to_le_bytes());
    fmt.extend_from_slice(&22u16.to_le_bytes());
    fmt.extend_from_slice(&(bits as u16).to_le_bytes());
    fmt.extend_from_slice(&channel_mask(channels).to_le_bytes());
    fmt.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((4 + 8 + fmt.len() + 8 + data.len()) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
    out.extend_from_slice(&fmt);
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    std::fs::write(path, out).unwrap();
}

/// A WAVE file's channels, bits per sample (the valid bits) and samples (interleaved, right-justified).
pub fn read_wav(path: &Path) -> (usize, u32, Vec<i32>) {
    let b = std::fs::read(path).unwrap();
    assert_eq!(&b[..4], b"RIFF");
    let le16 = |p: usize| u16::from_le_bytes([b[p], b[p + 1]]) as u32;
    let le32 = |p: usize| u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]);
    let mut pos = 12;
    let (mut channels, mut container, mut bits) = (0, 0, 0);
    loop {
        let id = &b[pos..pos + 4];
        let len = le32(pos + 4) as usize;
        let body = pos + 8;
        if id == b"fmt " {
            channels = le16(body) as usize;
            container = le16(body + 14);
            bits = if le16(body) == 0xFFFE && len >= 18 + 4 { le16(body + 18) } else { container };
            if bits == 0 {
                bits = container;
            }
        } else if id == b"data" {
            // libFLAC writes a data size of 0 or the real one; take what is there.
            let end = (body + len).min(b.len());
            let end = if len == 0 { b.len() } else { end };
            let width = (container / 8) as usize;
            let samples = b[body..end]
                .chunks_exact(width)
                .map(|c| {
                    let v = if width == 1 { c[0] as i64 - 128 } else { le_signed(c) };
                    (v >> (container - bits)) as i32
                })
                .collect();
            return (channels, bits, samples);
        }
        pos = body + len + (len & 1);
    }
}

/// A little-endian two's complement number of 2 to 4 bytes.
fn le_signed(c: &[u8]) -> i64 {
    let mut v: i64 = 0;
    for (i, &x) in c.iter().enumerate() {
        v |= (x as i64) << (8 * i);
    }
    let s = 64 - 8 * c.len() as u32;
    (v << s) >> s
}

/// A stream made (once, then kept in the target directory) by running `make(source.wav, out)`.
fn made(name: &str, samples: &[i32], channels: usize, bits: u32, rate: u32, make: impl Fn(&Path, &Path)) -> PathBuf {
    let path = dir().join(name);
    if path.exists() {
        return path;
    }
    let wav = dir().join(part_name(name) + ".wav");
    write_wav(&wav, samples, channels, bits, rate);
    let tmp = dir().join(part_name(name) + "." + path.extension().unwrap().to_str().unwrap());
    make(&wav, &tmp);
    std::fs::remove_file(&wav).unwrap();
    std::fs::rename(&tmp, &path).unwrap();
    path
}

/// `samples` encoded by `flac <args>` into `name` (a .flac or, with `--ogg`, an .oga file); `None` without flac.
pub fn flac_stream(
    name: &str,
    samples: &[i32],
    channels: usize,
    bits: u32,
    rate: u32,
    args: &[&str],
) -> Option<PathBuf> {
    if !flac() {
        eprintln!("flac is not installed: {name} skipped");
        return None;
    }
    Some(made(name, samples, channels, bits, rate, |wav, out| {
        let o =
            Command::new("flac").args(["-s", "-f", "--lax"]).args(args).arg("-o").arg(out).arg(wav).output().unwrap();
        assert!(o.status.success(), "flac failed to make {name}: {}", String::from_utf8_lossy(&o.stderr));
    }))
}

/// `samples` encoded by `ffmpeg -i source.wav <args> name`; `None` without ffmpeg (or flac, for the reference).
pub fn ffmpeg_stream(
    name: &str,
    samples: &[i32],
    channels: usize,
    bits: u32,
    rate: u32,
    args: &[&str],
) -> Option<PathBuf> {
    if !ffmpeg() || !flac() {
        eprintln!("ffmpeg or flac is not installed: {name} skipped");
        return None;
    }
    Some(made(name, samples, channels, bits, rate, |wav, out| {
        let o = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(wav)
            .args(args)
            .args(["-f", "flac"])
            .arg(out)
            .output()
            .unwrap();
        assert!(o.status.success(), "ffmpeg failed to make {name}: {}", String::from_utf8_lossy(&o.stderr));
    }))
}

/// libFLAC's decode of a .flac (or .oga) file: `flac -d`'s WAVE output, read back.
pub fn reference(path: &Path) -> Vec<i32> {
    let out = dir().join(part_name(path.file_name().unwrap().to_str().unwrap()) + ".wav");
    let o = Command::new("flac").args(["-d", "-s", "-f", "-o"]).arg(&out).arg(path).output().unwrap();
    assert!(o.status.success(), "flac -d failed on {}: {}", path.display(), String::from_utf8_lossy(&o.stderr));
    let (_, _, samples) = read_wav(&out);
    std::fs::remove_file(&out).unwrap();
    samples
}

/// What decoding a whole stream gave.
pub struct Decode {
    pub meta: Metadata,
    pub samples: Vec<i32>,
    pub frames: usize,
    /// The block sizes the frames had, in order.
    pub blocks: Vec<u32>,
}

/// Decodes the frames of a native stream (after its metadata) one by one, each found with `frame_len`, as `i32`
/// and as `f32` (checked to be the integers scaled).
pub fn decode_native(bytes: &[u8]) -> Decode {
    let (meta, mut pos) = Metadata::parse_native(bytes).unwrap();
    let info = meta.stream_info;
    let mut dec = FlacDecoder::new(&info);
    let mut samples = Vec::new();
    let mut floats = Vec::new();
    let mut frames = 0;
    let mut blocks = Vec::new();
    let mut expected_first = 0u64;
    while pos < bytes.len() {
        let rest = &bytes[pos..];
        let header = FrameHeader::parse(rest, Some(&info)).expect("a frame header");
        assert_eq!(header.first_sample(&info), expected_first, "frame {frames}'s first sample");
        let len = dec.frame_len(rest).unwrap().expect("a whole frame");
        // The frame alone, as a demuxer gives it.
        let frame = &rest[..len];
        let before = samples.len();
        let n = dec.decode_i32(frame, &mut samples).unwrap();
        assert_eq!(n, header.block_size as usize);
        assert_eq!(samples.len() - before, n * info.channels as usize);
        let fb = floats.len();
        assert_eq!(dec.decode(frame, &mut floats).unwrap(), n);
        let bits = header.bits.unwrap() as u32;
        let scale = 1.0 / (1u64 << (bits - 1)) as f32;
        for (f, &s) in floats[fb..].iter().zip(&samples[before..]) {
            assert_eq!(*f, s as f32 * scale);
        }
        floats.clear();
        // A frame cut short isn't whole yet.
        assert_eq!(dec.frame_len(&rest[..len - 1]).unwrap(), None);
        expected_first += n as u64;
        blocks.push(header.block_size);
        frames += 1;
        pos += len;
    }
    Decode { meta, samples, frames, blocks }
}

/// The MD5 of decoded samples as STREAMINFO holds it.
pub fn md5(samples: &[i32], bits: u32) -> [u8; 16] {
    let mut m = Md5::new();
    m.update_samples(samples, bits);
    m.finish()
}

/// Checks our decode of the native stream at `path` against libFLAC's, `source` and STREAMINFO's MD5, and
/// prints what was compared.
pub fn check(path: &Path, source: &[i32], channels: usize, bits: u32) -> Decode {
    let bytes = std::fs::read(path).unwrap();
    let d = decode_native(&bytes);
    let info = d.meta.stream_info;
    assert_eq!(info.channels as usize, channels);
    assert_eq!(info.bits_per_sample as u32, bits);
    let reference = reference(path);
    let name = path.file_name().unwrap().to_str().unwrap();
    assert_eq!(d.samples.len(), reference.len(), "{name}: sample count against flac -d");
    let mismatches = d.samples.iter().zip(&reference).filter(|(a, b)| a != b).count();
    assert_eq!(mismatches, 0, "{name}: samples differing from flac -d's");
    assert!(d.samples == source, "{name}: the decode isn't the source");
    assert_eq!(info.total_samples as usize * channels, d.samples.len(), "{name}: STREAMINFO's sample count");
    let md5_ok = info.md5 == [0; 16] || md5(&d.samples, bits) == info.md5;
    assert!(md5_ok, "{name}: MD5 mismatch");
    let (min, max) = d.blocks.iter().fold((u32::MAX, 0), |(a, b), &x| (a.min(x), b.max(x)));
    eprintln!(
        "{name}: {} frames (blocks {min}..{max}), {} samples, {channels} ch, {bits} bits, {} Hz: bit-exact with flac -d and the source, MD5 {}",
        d.frames,
        d.samples.len(),
        info.sample_rate,
        if info.md5 == [0; 16] { "not set" } else { "matches" }
    );
    d
}

/// A bitwise CRC-8 (FLAC's frame header checksum), for crafting streams.
pub fn crc8(data: &[u8]) -> u8 {
    let mut c = 0u8;
    for &b in data {
        c ^= b;
        for _ in 0..8 {
            c = if c & 0x80 != 0 { (c << 1) ^ 0x07 } else { c << 1 };
        }
    }
    c
}

/// A bitwise CRC-16 (FLAC's frame checksum), for crafting streams.
pub fn crc16(data: &[u8]) -> u16 {
    let mut c = 0u16;
    for &b in data {
        c ^= (b as u16) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ 0x8005 } else { c << 1 };
        }
    }
    c
}

/// The packets of an Ogg file's (one) logical stream.
pub fn ogg_packets(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    let mut cur = Vec::new();
    let mut pos = 0;
    while pos + 27 <= bytes.len() {
        assert_eq!(&bytes[pos..pos + 4], b"OggS");
        let nseg = bytes[pos + 26] as usize;
        let lacing = &bytes[pos + 27..pos + 27 + nseg];
        let mut data = pos + 27 + nseg;
        for &l in lacing {
            cur.extend_from_slice(&bytes[data..data + l as usize]);
            data += l as usize;
            if l < 255 {
                packets.push(std::mem::take(&mut cur));
            }
        }
        pos = data;
    }
    packets
}
