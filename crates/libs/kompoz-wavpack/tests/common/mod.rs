//! The conformance tests' helpers: test signals written as WAVE files, streams made from them by the installed
//! `wavpack` (libwavpack) and ffmpeg, libwavpack's own decode of them (`wvunpack`), and a check that ours is the
//! same, sample for sample (and, lossless, the source). Without the tools the tests pass with a note, skipped.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use kompoz_wavpack::{BlockHeader, WavPackDecoder, stream_info};

/// Whether `wavpack` and `wvunpack` are installed.
pub fn wavpack() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let ok = |tool: &str| Command::new(tool).arg("--version").output().is_ok_and(|o| o.status.success());
        let found = ok("wavpack") && ok("wvunpack");
        if !found {
            eprintln!("note: wavpack / wvunpack aren't installed: the WavPack conformance tests are skipped");
        }
        found
    })
}

/// Whether ffmpeg with its WavPack encoder is installed.
pub fn ffmpeg() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let Ok(out) = Command::new("ffmpeg").args(["-hide_banner", "-encoders"]).output() else { return false };
        String::from_utf8_lossy(&out.stdout).contains(" wavpack ")
    })
}

pub fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-wavpack-streams");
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
    /// Tones (different in each channel), a sweep and a little noise, at most -1 dBFS.
    Music,
    /// Full-scale white noise.
    Noise,
    /// Digital silence.
    Silence,
    /// Music with stretches of silence, of noise and of full-scale extremes, and channels that are equal or
    /// opposite.
    Mixed,
}

/// `n` sample frames of `channels` interleaved channels in -1..1.
pub fn signal_f64(kind: Kind, channels: usize, n: usize, seed: u64) -> Vec<f64> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(n * channels);
    for i in 0..n {
        let t = i as f64 / 44100.0;
        let section = (i / 4000) % 6;
        let first = out.len();
        for c in 0..channels {
            let music = || {
                let f = 220.0 * (1.0 + c as f64 * 0.37);
                0.45 * (std::f64::consts::TAU * f * t).sin()
                    + 0.25 * (std::f64::consts::TAU * (f * 2.71 + 300.0 * t) * t).sin()
                    + 0.15 * (std::f64::consts::TAU * 5000.0 * t * (1.0 + 0.1 * c as f64)).sin()
            };
            let v = match kind {
                Kind::Music => music() + 0.003 * rng.unit(),
                Kind::Noise => rng.unit(),
                Kind::Silence => 0.0,
                Kind::Mixed => match section {
                    0 => music() + 0.001 * rng.unit(),
                    1 => 0.0,
                    2 => rng.unit(),
                    3 if c > 0 => out[first],
                    3 => music(),
                    4 if c > 0 => -out[first],
                    4 => music() * 1.5,
                    _ => {
                        if rng.next() & 1 == 0 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                },
            };
            out.push(v.clamp(-1.0, 1.0));
        }
    }
    out
}

/// The signal as integers of `bits` (8-bit ones signed, as WavPack keeps them).
pub fn signal(kind: Kind, channels: usize, bits: u32, n: usize, seed: u64) -> Vec<i32> {
    let max = ((1i64 << (bits - 1)) - 1) as f64;
    signal_f64(kind, channels, n, seed)
        .into_iter()
        .map(|v| ((v * (max + 1.0)).round().clamp(-max - 1.0, max)) as i32)
        .collect()
}

/// A WAVE file of the samples (floats as their bits where `float`), WAVE_FORMAT_EXTENSIBLE with `mask` where
/// one is given.
pub fn write_wav(path: &Path, samples: &[i32], channels: usize, bits: u32, rate: u32, float: bool, mask: Option<u32>) {
    let bytes = bits.div_ceil(8) as usize;
    let mut data = Vec::with_capacity(samples.len() * bytes);
    for &s in samples {
        if bytes == 1 {
            data.push((s + 128) as u8);
        } else {
            data.extend_from_slice(&s.to_le_bytes()[..bytes]);
        }
    }
    let mut fmt = Vec::new();
    let tag: u16 = if mask.is_some() {
        0xFFFE
    } else if float {
        3
    } else {
        1
    };
    fmt.extend(tag.to_le_bytes());
    fmt.extend((channels as u16).to_le_bytes());
    fmt.extend(rate.to_le_bytes());
    fmt.extend((rate * (bytes * channels) as u32).to_le_bytes());
    fmt.extend(((bytes * channels) as u16).to_le_bytes());
    fmt.extend(((bytes * 8) as u16).to_le_bytes());
    if let Some(mask) = mask {
        fmt.extend(22u16.to_le_bytes());
        fmt.extend((bits as u16).to_le_bytes());
        fmt.extend(mask.to_le_bytes());
        let mut guid = [0u8; 16];
        guid[0] = if float { 3 } else { 1 };
        guid[2..]
            .copy_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71]);
        fmt.extend(guid);
    }
    let mut out = b"RIFF".to_vec();
    out.extend(((4 + 8 + fmt.len() + 8 + data.len()) as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend((fmt.len() as u32).to_le_bytes());
    out.extend(fmt);
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    std::fs::write(path, out).unwrap();
}

/// A WAVE file's channels, stored bytes and samples (8-bit ones made signed).
pub fn read_wav(path: &Path) -> (usize, usize, Vec<i32>) {
    let b = std::fs::read(path).unwrap();
    assert_eq!(&b[..4], b"RIFF", "{}", path.display());
    let mut at = 12;
    let (mut channels, mut bytes) = (0, 0);
    loop {
        let id = &b[at..at + 4];
        let len = u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = &b[at + 8..];
        if id == b"fmt " {
            channels = u16::from_le_bytes([body[2], body[3]]) as usize;
            bytes = (u16::from_le_bytes([body[14], body[15]]) as usize).div_ceil(8);
        } else if id == b"data" {
            let data = &body[..len.min(body.len())];
            let samples = data
                .chunks_exact(bytes)
                .map(|s| match bytes {
                    1 => i32::from(s[0]) - 128,
                    2 => i32::from(i16::from_le_bytes([s[0], s[1]])),
                    3 => (i32::from_le_bytes([0, s[0], s[1], s[2]])) >> 8,
                    _ => i32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                })
                .collect();
            return (channels, bytes, samples);
        }
        at += 8 + len + (len & 1);
    }
}

/// A test's files' path, unique to it.
pub fn path(name: &str, ext: &str) -> PathBuf {
    dir().join(format!("{name}.{ext}"))
}

/// The source written as `name.wav`, encoded by `wavpack <args>` into `name.wv` (a `.wvc` beside it with `-c`).
pub fn wavpack_stream(name: &str, wav: &Path, args: &[&str]) -> Option<PathBuf> {
    if !wavpack() {
        return None;
    }
    let wv = path(name, "wv");
    let _ = std::fs::remove_file(&wv);
    let _ = std::fs::remove_file(path(name, "wvc"));
    let out = Command::new("wavpack").args(["-q", "-y"]).args(args).arg(wav).arg("-o").arg(&wv).output().unwrap();
    assert!(out.status.success(), "wavpack {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    Some(wv)
}

/// The source encoded by ffmpeg's WavPack encoder at `level`.
pub fn ffmpeg_stream(name: &str, wav: &Path, level: u32) -> Option<PathBuf> {
    if !ffmpeg() {
        eprintln!("note: ffmpeg's WavPack encoder isn't installed: {name} skipped");
        return None;
    }
    let wv = path(name, "wv");
    let out = Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-i"])
        .arg(wav)
        .args(["-c:a", "wavpack", "-compression_level", &level.to_string()])
        .arg(&wv)
        .output()
        .unwrap();
    assert!(out.status.success(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
    Some(wv)
}

/// libwavpack's decode of a `.wv` (its `.wvc`, if any, set aside first: the lossy part alone) as a WAVE file's
/// samples.
pub fn wvunpack(wv: &Path) -> (usize, usize, Vec<i32>) {
    let (ok, why, decoded) = wvunpack_reporting(wv);
    assert!(ok, "wvunpack: {why}");
    decoded
}

/// [`wvunpack`]'s decode, and whether it reported no error (and what it said).
pub fn wvunpack_reporting(wv: &Path) -> (bool, String, (usize, usize, Vec<i32>)) {
    let wvc = wv.with_extension("wvc");
    if wvc.exists() {
        std::fs::rename(&wvc, wv.with_extension("wvc-aside")).unwrap();
    }
    let wav = wv.with_extension("ref.wav");
    let out = Command::new("wvunpack").args(["-q", "-y"]).arg(wv).arg("-o").arg(&wav).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned(), read_wav(&wav))
}

/// A `.wv` file's packets: its blocks from each initial block to its final one (up to its tags: an APEv2 tag
/// ffmpeg writes after them).
pub fn packets(bytes: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut start = None;
    while at + 32 <= bytes.len() {
        let Some(h) = BlockHeader::parse(&bytes[at..]) else {
            assert!(bytes[at..].starts_with(b"APETAGEX"), "a block or a tag at {at}");
            break;
        };
        if h.initial() {
            start = Some(at);
        }
        at += h.block_size as usize;
        if h.is_final() {
            out.push(&bytes[start.take().expect("an initial block")..at]);
        }
    }
    out
}

/// The file decoded by ours, packet by packet, as integers (or floats' bits).
pub fn decode_file(wv: &Path) -> (usize, Vec<i32>) {
    let bytes = std::fs::read(wv).unwrap();
    let mut d = WavPackDecoder::new();
    let mut out = Vec::new();
    let mut channels = 0;
    for p in packets(&bytes) {
        let info = stream_info(p).unwrap();
        if info.float {
            let mut f = Vec::new();
            d.decode(p, &mut f).unwrap_or_else(|e| panic!("{}: {e}", wv.display()));
            out.extend(f.iter().map(|x| x.to_bits() as i32));
        } else {
            d.decode_i32(p, &mut out).unwrap_or_else(|e| panic!("{}: {e}", wv.display()));
        }
        channels = d.channels();
    }
    (channels, out)
}

/// Ours against `wvunpack`'s decode, sample for sample (and against `source` where it is lossless).
pub fn check(wv: &Path, source: Option<&[i32]>, channels: usize) {
    let (ours_channels, ours) = decode_file(wv);
    if let Some(src) = source {
        assert_eq!(ours.len(), src.len(), "{}: length against the source", wv.display());
        if let Some(i) = ours.iter().zip(src).position(|(a, b)| a != b) {
            panic!("{}: sample {i} is {} against the source's {}", wv.display(), ours[i], src[i]);
        }
    }
    let (ref_channels, bytes, reference) = wvunpack(wv);
    assert_eq!((ours_channels, ref_channels), (channels, channels), "{}", wv.display());
    // (wvunpack writes a 32-bit stream's samples as they are, a narrower one's in its bytes)
    let _ = bytes;
    assert_eq!(ours.len(), reference.len(), "{}: length against wvunpack", wv.display());
    if let Some(i) = ours.iter().zip(&reference).position(|(a, b)| a != b) {
        panic!("{}: sample {i} is {} against wvunpack's {}", wv.display(), ours[i], reference[i]);
    }
}
