//! The conformance tests' helpers: test signals, streams made of them by the installed ffmpeg (into MP4 and CAF),
//! the packets read back out of those containers, ffmpeg's own decode of them, and a check that ours is the same,
//! sample for sample, and matches the source. Without ffmpeg the tests pass with a note, skipped.

#![allow(dead_code)]

pub mod encoder;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use kompoz_alac::{AlacConfig, AlacDecoder};

/// Whether ffmpeg with its ALAC encoder is installed.
pub fn ffmpeg() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let Ok(out) = Command::new("ffmpeg").args(["-hide_banner", "-encoders"]).output() else { return false };
        String::from_utf8_lossy(&out.stdout).contains(" alac ")
    })
}

pub fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-alac-streams");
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
    /// Full-scale white noise (what nothing predicts: escapes).
    Noise,
    /// Digital silence (runs of zeros).
    Silence,
    /// Music with stretches of silence, of noise and of the full-scale extremes, and channels equal or opposite.
    Mixed,
}

/// `n` sample frames of `channels` interleaved channels of `bits` bits (WAVE's order).
pub fn signal(kind: Kind, channels: usize, bits: u32, n: usize, seed: u64) -> Vec<i32> {
    let mut rng = Rng::new(seed);
    let max = ((1i64 << (bits - 1)) - 1) as f64;
    let (lo, hi) = (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1);
    let mut out = Vec::with_capacity(n * channels);
    for i in 0..n {
        let t = i as f64 / 44100.0;
        let part = (i * 8 / n.max(1)) as u32;
        for c in 0..channels {
            let music = || {
                let f = 220.0 * (c as f64 + 1.0);
                0.5 * (2.0 * std::f64::consts::PI * f * t).sin()
                    + 0.3 * (2.0 * std::f64::consts::PI * (300.0 + 3000.0 * t) * t).sin()
            };
            let v = match kind {
                Kind::Music => (music() + 0.01 * rng.unit()) * 0.89 * max,
                Kind::Noise => rng.unit() * max,
                Kind::Silence => 0.0,
                Kind::Mixed => match part {
                    0 | 4 => (music() + 0.01 * rng.unit()) * 0.89 * max,
                    1 => 0.0,
                    2 => rng.unit() * max,
                    3 => {
                        if (i / 7 + c) % 2 == 0 {
                            hi as f64
                        } else {
                            lo as f64
                        }
                    }
                    // (equal channels, then opposite ones)
                    5 => music() * 0.7 * max,
                    6 => music() * 0.7 * max * if c % 2 == 0 { 1.0 } else { -1.0 },
                    _ => (rng.unit() * 0.001 + music() * 0.05) * max,
                },
            };
            out.push((v.round() as i64).clamp(lo, hi) as i32);
        }
    }
    if kind == Kind::Mixed && channels >= 2 {
        // (part 5's channels made exactly equal)
        for i in 5 * n / 8..6 * n / 8 {
            let first = out[i * channels];
            for c in 1..channels {
                out[i * channels + c] = first;
            }
        }
    }
    out
}

/// ffmpeg's name of a layout of `channels` (the ALAC encoder's).
pub fn layout(channels: usize) -> &'static str {
    ["mono", "stereo", "3.0", "4.0", "5.0", "5.1", "6.1(back)", "7.1(wide)"][channels - 1]
}

/// `src` written as raw 32-bit little-endian samples (`bits` bits in the top of each).
fn raw32(src: &[i32], bits: u32) -> Vec<u8> {
    src.iter().flat_map(|&s| ((s as u32) << (32 - bits)).to_le_bytes()).collect()
}

/// A stream ffmpeg makes of `src` (`args` after the input; the output's extension says the container), or none
/// (with a note) without ffmpeg.
pub fn ffmpeg_stream(name: &str, src: &[i32], channels: usize, bits: u32, rate: u32, args: &[&str]) -> Option<PathBuf> {
    if !ffmpeg() {
        eprintln!("ffmpeg isn't installed: {name} skipped");
        return None;
    }
    let d = dir();
    let raw = d.join(format!("{name}.raw"));
    let out = d.join(name);
    let (fmt, sfmt) = if bits <= 16 { ("s16le", "s16p") } else { ("s32le", "s32p") };
    let input = if bits <= 16 {
        src.iter().flat_map(|&s| (s as i16).to_le_bytes()).collect::<Vec<u8>>()
    } else {
        raw32(src, bits)
    };
    std::fs::write(&raw, input).unwrap();
    let rate_s = rate.to_string();
    let status = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", fmt, "-ar", &rate_s, "-ch_layout", layout(channels)])
        .arg("-i")
        .arg(&raw)
        .args(["-c:a", "alac", "-sample_fmt", sfmt])
        .args(args)
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success(), "ffmpeg failed to make {name}");
    let _ = std::fs::remove_file(&raw);
    Some(out)
}

/// ffmpeg's decode of a file, as 32-bit samples (the stream's in their top bits), interleaved in its order.
pub fn ffmpeg_decode(path: &Path) -> Vec<i32> {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-f", "s32le", "-c:a", "pcm_s32le", "-"])
        .output()
        .unwrap();
    assert!(out.status.success(), "ffmpeg failed to decode {}", path.display());
    out.stdout.as_chunks::<4>().0.iter().map(|b| i32::from_le_bytes(*b)).collect()
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

fn be64(b: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(b[at..at + 8].try_into().unwrap())
}

/// The boxes of `b`: (type, body).
fn boxes(b: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 8 <= b.len() {
        let mut size = be32(b, at) as usize;
        let kind: [u8; 4] = b[at + 4..at + 8].try_into().unwrap();
        let mut head = 8;
        if size == 1 {
            size = be64(b, at + 8) as usize;
            head = 16;
        } else if size == 0 {
            size = b.len() - at;
        }
        out.push((kind, &b[at + head..at + size]));
        at += size;
    }
    out
}

fn child<'a>(b: &'a [u8], kind: &[u8; 4]) -> &'a [u8] {
    boxes(b).into_iter().find(|(k, _)| k == kind).map(|(_, v)| v).unwrap_or_else(|| panic!("no {kind:?}"))
}

/// An MP4's (M4A's) first track's magic cookie (its `alac` sample entry, whole) and packets.
pub fn mp4_packets(file: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let moov = child(file, b"moov");
    let stbl = child(child(child(child(moov, b"trak"), b"mdia"), b"minf"), b"stbl");
    let stsd = child(stbl, b"stsd");
    let entry = stsd[8..].to_vec();
    let stsz = child(stbl, b"stsz");
    let fixed = be32(stsz, 4);
    let count = be32(stsz, 8) as usize;
    let sizes: Vec<usize> =
        (0..count).map(|i| if fixed > 0 { fixed as usize } else { be32(stsz, 12 + 4 * i) as usize }).collect();
    let offsets: Vec<u64> = match boxes(stbl).into_iter().find(|(k, _)| k == b"stco" || k == b"co64") {
        Some((k, b)) if &k == b"stco" => (0..be32(b, 4) as usize).map(|i| u64::from(be32(b, 8 + 4 * i))).collect(),
        Some((_, b)) => (0..be32(b, 4) as usize).map(|i| be64(b, 8 + 8 * i)).collect(),
        None => panic!("no chunk offsets"),
    };
    let stsc = child(stbl, b"stsc");
    let runs: Vec<(usize, usize)> = (0..be32(stsc, 4) as usize)
        .map(|i| (be32(stsc, 8 + 12 * i) as usize, be32(stsc, 12 + 12 * i) as usize))
        .collect();
    let mut packets = Vec::new();
    let mut sample = 0;
    for (c, &offset) in offsets.iter().enumerate() {
        let per = runs.iter().rev().find(|r| r.0 <= c + 1).map(|r| r.1).unwrap();
        let mut at = offset as usize;
        for _ in 0..per {
            if sample == sizes.len() {
                break;
            }
            packets.push(file[at..at + sizes[sample]].to_vec());
            at += sizes[sample];
            sample += 1;
        }
    }
    (entry, packets)
}

/// A CAF's magic cookie (`kuki`), packets (by `pakt`) and valid frames.
pub fn caf_packets(file: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>, u64) {
    assert_eq!(&file[..4], b"caff");
    let mut at = 8;
    let (mut cookie, mut sizes, mut data, mut valid) = (Vec::new(), Vec::new(), Vec::new(), 0);
    while at + 12 <= file.len() {
        let kind = &file[at..at + 4];
        let size = be64(file, at + 4) as i64;
        let body = if size < 0 { &file[at + 12..] } else { &file[at + 12..at + 12 + size as usize] };
        match kind {
            b"kuki" => cookie = body.to_vec(),
            b"pakt" => {
                let n = be64(body, 0) as usize;
                valid = be64(body, 8);
                let mut p = 24;
                for _ in 0..n {
                    let mut v = 0usize;
                    loop {
                        let b = body[p];
                        p += 1;
                        v = (v << 7) | usize::from(b & 0x7F);
                        if b & 0x80 == 0 {
                            break;
                        }
                    }
                    sizes.push(v);
                }
            }
            b"data" => data = body[4..].to_vec(),
            _ => {}
        }
        at += 12 + body.len();
    }
    let mut packets = Vec::new();
    let mut p = 0;
    for s in sizes {
        packets.push(data[p..p + s].to_vec());
        p += s;
    }
    (cookie, packets, valid)
}

/// A CAF of ALAC packets (what the tests' own encoder writes, for ffmpeg to decode too).
pub fn write_caf(path: &Path, config: &AlacConfig, packets: &[Vec<u8>], frames: u64) {
    let mut f = b"caff\x00\x01\x00\x00".to_vec();
    let chunk = |f: &mut Vec<u8>, kind: &[u8], body: &[u8]| {
        f.extend(kind);
        f.extend((body.len() as u64).to_be_bytes());
        f.extend(body);
    };
    let mut desc = Vec::new();
    desc.extend(f64::from(config.sample_rate).to_be_bytes());
    desc.extend(b"alac");
    let flag: u32 = match config.bit_depth {
        16 => 1,
        20 => 2,
        24 => 3,
        _ => 4,
    };
    desc.extend(flag.to_be_bytes());
    desc.extend(0u32.to_be_bytes());
    desc.extend(config.frame_length.to_be_bytes());
    desc.extend(u32::from(config.channels).to_be_bytes());
    desc.extend(0u32.to_be_bytes());
    chunk(&mut f, b"desc", &desc);
    chunk(&mut f, b"kuki", &config.to_bytes());
    let mut pakt = Vec::new();
    pakt.extend((packets.len() as u64).to_be_bytes());
    pakt.extend(frames.to_be_bytes());
    pakt.extend([0; 8]);
    for p in packets {
        let mut v = p.len();
        let mut bytes = vec![(v & 0x7F) as u8];
        v >>= 7;
        while v > 0 {
            bytes.push(0x80 | (v & 0x7F) as u8);
            v >>= 7;
        }
        bytes.reverse();
        pakt.extend(bytes);
    }
    chunk(&mut f, b"pakt", &pakt);
    let mut data = vec![0; 4];
    for p in packets {
        data.extend(p);
    }
    chunk(&mut f, b"data", &data);
    std::fs::write(path, f).unwrap();
}

/// Our decode of `packets` with `cookie`: the exact integers, interleaved, and the frames.
pub fn decode_all(cookie: &[u8], packets: &[Vec<u8>]) -> (AlacConfig, Vec<i32>) {
    let config = AlacConfig::parse(cookie).expect("the cookie");
    let mut decoder = AlacDecoder::new(&config);
    let mut out = Vec::new();
    for (i, p) in packets.iter().enumerate() {
        decoder.decode_i32(p, &mut out).unwrap_or_else(|e| panic!("packet {i}: {e}"));
    }
    (config, out)
}

/// The file at `path` (MP4 or CAF by its extension) decoded by ours: every sample the same as the source's (`src`,
/// `bits` bits) and as ffmpeg's decode; the floats are the integers scaled.
pub fn check(path: &Path, src: &[i32], channels: usize, bits: u32) {
    let file = std::fs::read(path).unwrap();
    let (cookie, packets) = if path.extension().is_some_and(|e| e == "caf") {
        let (c, p, _) = caf_packets(&file);
        (c, p)
    } else {
        mp4_packets(&file)
    };
    let (config, ours) = decode_all(&cookie, &packets);
    assert_eq!((usize::from(config.channels), u32::from(config.bit_depth)), (channels, bits), "{}", path.display());
    let name = path.file_name().unwrap().to_string_lossy();
    if let Some(i) = (0..src.len()).find(|&i| ours.get(i) != Some(&src[i])) {
        panic!("{name}: sample {i} (channel {}) is {:?}, the source's {}", i % channels, ours.get(i), src[i]);
    }
    assert_eq!(ours.len(), src.len(), "{name}: our length");
    let theirs = ffmpeg_decode(path);
    if path.extension().is_some_and(|e| e == "caf") {
        // (ffmpeg trims its own CAF's `pakt` remainder off the last, already partial, packet a second time: its
        // decode is short by that, the rest the same)
        let short = src.len() - theirs.len();
        assert!(short < config.frame_length as usize * channels, "{name}: ffmpeg's length {}", theirs.len());
    } else {
        assert_eq!(theirs.len(), src.len(), "{name}: ffmpeg's length");
    }
    for (i, (&t, &o)) in theirs.iter().zip(&ours).enumerate() {
        assert_eq!(t, ((o as u32) << (32 - bits)) as i32, "{name}: sample {i} against ffmpeg's");
    }
    // (the floats: the same integers, scaled)
    let config = AlacConfig::parse(&cookie).unwrap();
    let mut d = AlacDecoder::new(&config);
    let mut floats = Vec::new();
    d.decode(&packets[0], &mut floats).unwrap();
    let scale = (1u64 << (bits - 1)) as f32;
    for (f, &o) in floats.iter().zip(&ours) {
        assert_eq!(*f, o as f32 / scale);
    }
}
