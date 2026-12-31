//! The tests' helpers: test signals, the tests' own encoder ([`encoder`]), ffmpeg's decode of its files (an
//! independent decoder: without ffmpeg the tests pass with a note), a file's frames as a demuxer gives them, and
//! KompozR's decode of them.

#![allow(dead_code)]

pub mod encoder;

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use kompoz_ape::{ApeDecoder, ApeHeader};

/// Whether ffmpeg with its APE decoder is installed.
pub fn ffmpeg() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let Ok(out) = Command::new("ffmpeg").args(["-hide_banner", "-decoders"]).output() else { return false };
        let ok = String::from_utf8_lossy(&out.stdout).contains(" ape ");
        if !ok {
            eprintln!("note: ffmpeg (with its APE decoder) isn't installed: the files aren't checked by it");
        }
        ok
    })
}

pub fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-ape-files");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A small deterministic random number generator (xorshift64*).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Uniform in -1..1.
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

/// What a test signal sounds like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Tones, their sum moving, with a little noise; the channels related.
    Music,
    /// White noise at full scale.
    Noise,
    Silence,
    /// Each sample at the largest or the smallest value.
    Extremes,
    /// Both channels the same (a pseudo-stereo frame's).
    Same,
    /// A second of music, a silent stretch, the channels the same, music again: frames of every kind in one file.
    Mixed,
}

/// `frames` sample frames of `channels` interleaved, of `bits`.
pub fn signal(kind: Kind, channels: usize, bits: u32, frames: usize, seed: u64) -> Vec<i32> {
    let max = (1i64 << (bits - 1)) - 1;
    let min = -(1i64 << (bits - 1));
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(frames * channels);
    for i in 0..frames {
        let t = i as f64 / 44100.0;
        let music = |rng: &mut Rng, c: usize| {
            let v = 0.3 * (t * 440.0 * std::f64::consts::TAU + c as f64).sin()
                + 0.2 * (t * 1234.5 * std::f64::consts::TAU).sin() * (t * 0.7).cos()
                + 0.15 * (t * 97.0 * std::f64::consts::TAU * (1.0 + 0.1 * c as f64)).sin()
                + 0.01 * rng.unit();
            ((v * max as f64) as i64).clamp(min, max) as i32
        };
        let first = match kind {
            Kind::Music | Kind::Same => music(&mut rng, 0),
            Kind::Noise => (rng.next() % (1u64 << bits)) as i64 as i32 + min as i32,
            Kind::Silence => 0,
            Kind::Extremes => {
                if rng.next() & 1 == 0 {
                    max as i32
                } else {
                    min as i32
                }
            }
            Kind::Mixed => match (i * 4 / frames.max(1)) % 4 {
                1 => 0,
                _ => music(&mut rng, 0),
            },
        };
        out.push(first);
        for c in 1..channels {
            let v = match kind {
                Kind::Music => music(&mut rng, c),
                Kind::Same => first,
                Kind::Mixed => match (i * 4 / frames.max(1)) % 4 {
                    1 => 0,
                    2 => first,
                    _ => music(&mut rng, c),
                },
                Kind::Noise => (rng.next() % (1u64 << bits)) as i64 as i32 + min as i32,
                Kind::Silence => 0,
                Kind::Extremes => {
                    if rng.next() & 1 == 0 {
                        max as i32
                    } else {
                        min as i32
                    }
                }
            };
            out.push(v);
        }
    }
    out
}

/// The samples as ffmpeg's decode prints them (u8, s16le, s24le).
pub fn pcm_bytes(samples: &[i32], bits: u32) -> Vec<u8> {
    let mut out = Vec::new();
    for &s in samples {
        match bits {
            8 => out.push((s + 128) as u8),
            16 => out.extend((s as i16).to_le_bytes()),
            _ => out.extend(&s.to_le_bytes()[..3]),
        }
    }
    out
}

/// ffmpeg's decode of a file (its CRC check on): the samples' bytes, or what it said went wrong.
pub fn ffmpeg_decode(name: &str, file: &[u8], bits: u32) -> Result<Vec<u8>, String> {
    let path = dir().join(name);
    std::fs::write(&path, file).unwrap();
    let format = match bits {
        8 => "u8",
        16 => "s16le",
        _ => "s24le",
    };
    let codec = match bits {
        8 => "pcm_u8",
        16 => "pcm_s16le",
        _ => "pcm_s24le",
    };
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-err_detect", "crccheck", "-i"])
        .arg(&path)
        .args(["-c:a", codec, "-f", format, "-"])
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&path);
    let errors = String::from_utf8_lossy(&out.stderr).to_string();
    if !out.status.success() || !errors.trim().is_empty() {
        return Err(errors);
    }
    Ok(out.stdout)
}

/// A file's frames as a demuxer gives them to the decoder: the sample frames, the bytes skipped in the first word,
/// the file's bytes from that word to the next frame's (whole words).
pub fn packets(file: &[u8]) -> (Vec<u8>, ApeHeader, Vec<Vec<u8>>) {
    let header = ApeHeader::parse(file).unwrap();
    let u32_at = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
    let (config_len, seek_at, seek_len, wav) = if header.version >= 3980 {
        let d = u32_at(8) as usize;
        let h = u32_at(12) as usize;
        (d + h, d + h, u32_at(16) as usize, u32_at(20) as usize)
    } else {
        (32, 32, 4 * header.total_frames as usize, u32_at(16) as usize)
    };
    let wav = if header.format_flags & 32 != 0 { 0 } else { wav };
    let first = seek_at + seek_len + wav;
    let positions: Vec<usize> = (0..header.total_frames as usize).map(|i| u32_at(seek_at + 4 * i) as usize).collect();
    assert_eq!(positions[0], first);
    let mut out = Vec::new();
    for (i, &pos) in positions.iter().enumerate() {
        let skip = (pos - first) % 4;
        let start = pos - skip;
        let next = positions.get(i + 1).copied().unwrap_or(file.len());
        let end = (first + (next - first).div_ceil(4) * 4).min(file.len());
        let blocks = if i + 1 == positions.len() { header.final_frame_blocks } else { header.blocks_per_frame };
        let mut p = blocks.to_le_bytes().to_vec();
        p.extend((skip as u32).to_le_bytes());
        p.extend(&file[start..end]);
        out.push(p);
    }
    (file[..config_len].to_vec(), header, out)
}

/// KompozR's decode of a whole file.
pub fn decode(file: &[u8]) -> Vec<i32> {
    let (config, _, packets) = packets(file);
    let mut d = ApeDecoder::new(&config).unwrap();
    let mut out = Vec::new();
    for (i, p) in packets.iter().enumerate() {
        d.decode_i32(p, &mut out).unwrap_or_else(|e| panic!("frame {i}: {e}"));
    }
    out
}
