//! The conformance tests' helpers: source signals and streams made with the installed tools (ffmpeg, sox, LAME,
//! TwoLAME), mpg123's decode of them as the reference, the frames of a stream, and ISO/IEC 11172-4's accuracy check
//! of ours against the reference. Without a tool the tests needing it pass with a note, skipped.

#![allow(dead_code)]

pub mod craft;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use kompoz_mp3::{FrameHeader, Mp3Decoder, VbrInfo};

/// Whether a program is installed (it starts; `arg` asks it for its version or usage).
fn installed(program: &str, arg: &str) -> bool {
    Command::new(program).arg(arg).output().is_ok()
}

pub fn ffmpeg() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| installed("ffmpeg", "-version"))
}

pub fn lame() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| installed("lame", "--version"))
}

pub fn twolame() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| installed("twolame", "--help"))
}

pub fn mpg123() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| installed("mpg123", "--version"))
}

/// A name for a file being made, unique to this call (tests making the same file at once each write their own,
/// then rename it into place).
fn part_name(name: &str) -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    format!("{name}.{}-{}.part", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

pub fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-mp3-streams");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Makes `name` (once) with `make(tmp)` writing it to a temporary path, then renames it into place.
fn make(name: &str, make: impl FnOnce(&Path)) -> PathBuf {
    let path = dir().join(name);
    if path.exists() {
        return path;
    }
    let tmp = dir().join(part_name(name));
    make(&tmp);
    std::fs::rename(&tmp, &path).unwrap();
    path
}

fn run(cmd: &mut Command, what: &str) {
    let out = cmd.output().unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(out.status.success(), "{what} failed: {}", String::from_utf8_lossy(&out.stderr));
}

/// The test signals: music-like tones with vibrato and noise, the two channels different (and partly
/// correlated, for the joint stereo modes); "clicks" adds sharp transients (short blocks).
fn signal_expr(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "clicks" => (
            "0.5*sin(2*PI*330*t)*exp(-8*mod(t,0.37))+0.9*exp(-3000*mod(t,0.37))*sin(2*PI*2500*t)+0.05*(random(0)-0.5)",
            "0.4*sin(2*PI*495*t)*exp(-6*mod(t,0.29))+0.9*exp(-2500*mod(t,0.29))*sin(2*PI*3100*t)+0.05*(random(1)-0.5)",
        ),
        "quiet" => ("0.001*sin(2*PI*1000*t)", "0.0005*sin(2*PI*1500*t)"),
        _ => (
            "0.3*sin(2*PI*220*t+3*sin(2*PI*5*t))+0.2*sin(2*PI*1760*t)*sin(2*PI*0.7*t)+0.1*sin(2*PI*7040*t)+0.08*(random(0)-0.5)",
            "0.25*sin(2*PI*220*t+3*sin(2*PI*5*t))+0.2*sin(2*PI*2637*t)*cos(2*PI*0.5*t)+0.1*sin(2*PI*9000*t)+0.08*(random(1)-0.5)",
        ),
    }
}

/// A WAV source (`kind` as [`signal_expr`]) at a rate and channel count, `seconds` long.
pub fn source(kind: &str, rate: u32, channels: u32, seconds: f32) -> PathBuf {
    let name = format!("src-{kind}-{rate}-{channels}-{seconds}.wav");
    make(&name, |tmp| {
        let (l, r) = signal_expr(kind);
        // Commas inside a filter's option are escaped.
        let expr = if channels == 1 { l.to_string() } else { format!("{l}|{r}") }.replace(',', "\\,");
        run(
            Command::new("ffmpeg")
                .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
                .arg(format!("aevalsrc={expr}:s={rate}:d={seconds}"))
                .args(["-c:a", "pcm_s16le", "-f", "wav"])
                .arg(tmp),
            "ffmpeg (source)",
        )
    })
}

/// A stream made (once) by `lame <args> <source> <out>`; `None` without lame, ffmpeg or mpg123.
pub fn lame_stream(name: &str, src: (&str, u32, u32, f32), args: &[&str]) -> Option<PathBuf> {
    if !lame() || !ffmpeg() || !mpg123() {
        eprintln!("lame, ffmpeg or mpg123 is not installed: {name} skipped");
        return None;
    }
    let wav = source(src.0, src.1, src.2, src.3);
    Some(make(&format!("{name}.mp3"), |tmp| {
        run(Command::new("lame").args(["--quiet"]).args(args).arg(&wav).arg(tmp), "lame")
    }))
}

/// A stream made (once) by `ffmpeg -i <source> <args> -f <format> <out>`; `None` without ffmpeg or mpg123.
pub fn ffmpeg_stream(name: &str, src: (&str, u32, u32, f32), args: &[&str]) -> Option<PathBuf> {
    if !ffmpeg() || !mpg123() {
        eprintln!("ffmpeg or mpg123 is not installed: {name} skipped");
        return None;
    }
    let wav = source(src.0, src.1, src.2, src.3);
    Some(make(&format!("{name}.mpa"), |tmp| {
        run(
            Command::new("ffmpeg")
                .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
                .arg(&wav)
                .args(args)
                .args(["-f", "mp2"])
                .arg(tmp),
            "ffmpeg",
        )
    }))
}

/// A stream made (once) by `twolame <args> <source> <out>`; `None` without twolame, ffmpeg or mpg123.
pub fn twolame_stream(name: &str, src: (&str, u32, u32, f32), args: &[&str]) -> Option<PathBuf> {
    if !twolame() || !ffmpeg() || !mpg123() {
        eprintln!("twolame, ffmpeg or mpg123 is not installed: {name} skipped");
        return None;
    }
    let wav = source(src.0, src.1, src.2, src.3);
    Some(make(&format!("{name}.mp2"), |tmp| {
        run(Command::new("twolame").args(["--quiet"]).args(args).arg(&wav).arg(tmp), "twolame")
    }))
}

/// mpg123's decode of a stream: 32-bit float samples, interleaved, with no gapless trimming (cached beside it).
pub fn reference(path: &Path) -> Vec<f32> {
    let cache = path.with_extension("ref.f32");
    let bytes = match std::fs::read(&cache) {
        Ok(b) => b,
        Err(_) => {
            let out =
                Command::new("mpg123").args(["-q", "--no-gapless", "-e", "f32", "-s"]).arg(path).output().unwrap();
            assert!(out.status.success(), "mpg123 failed on {}", path.display());
            let tmp = dir().join(part_name("ref"));
            std::fs::write(&tmp, &out.stdout).unwrap();
            std::fs::rename(&tmp, &cache).unwrap();
            out.stdout
        }
    };
    bytes.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

/// The frames of a stream (after an ID3v2 tag, if any), each a whole frame; free-format frames split where the
/// next header is.
pub fn frames(data: &[u8]) -> Vec<&[u8]> {
    let mut at = 0;
    if data.starts_with(b"ID3") && data.len() >= 10 {
        let size = data[6..10].iter().fold(0usize, |s, &b| (s << 7) | (b & 0x7f) as usize);
        at = 10 + size;
    }
    let mut frames = Vec::new();
    while at + 4 <= data.len() {
        let Some(h) = FrameHeader::parse(&data[at..]) else {
            at += 1;
            continue;
        };
        let len = if h.frame_len == 0 {
            match FrameHeader::free_format_len(&data[at..]) {
                Some(len) => len,
                None => data.len() - at,
            }
        } else {
            h.frame_len
        };
        if at + len > data.len() {
            break;
        }
        frames.push(&data[at..at + len]);
        at += len;
    }
    frames
}

/// Decodes a whole stream with ours (the Xing/Info frame skipped, as mpg123 does): the samples and the channel
/// count.
pub fn decode(data: &[u8]) -> (Vec<f32>, usize) {
    let mut decoder = Mp3Decoder::new();
    let mut out = Vec::new();
    for (i, frame) in frames(data).into_iter().enumerate() {
        if i == 0 && VbrInfo::parse(frame).is_some() {
            continue;
        }
        decoder.decode(frame, &mut out).unwrap_or_else(|e| panic!("frame {i}: {e}"));
    }
    (out, decoder.channels())
}

/// ISO/IEC 11172-4's measures of ours against a reference: the RMS of the difference and its largest magnitude
/// (full scale 1).
pub fn accuracy(ours: &[f32], reference: &[f32]) -> (f64, f64) {
    let n = ours.len().min(reference.len());
    let mut sum = 0f64;
    let mut max = 0f64;
    for (a, b) in ours[..n].iter().zip(&reference[..n]) {
        let d = (*a as f64 - *b as f64).abs();
        sum += d * d;
        max = max.max(d);
    }
    ((sum / n.max(1) as f64).sqrt(), max)
}

/// "Full accuracy": RMS below 2^-15 / sqrt(12), no difference above 2^-14.
pub const RMS_LIMIT: f64 = 1.0 / 32768.0 / 3.4641016151377544;
pub const MAX_LIMIT: f64 = 1.0 / 16384.0;

/// Checks ours against mpg123's decode of a stream: same length, full accuracy.
pub fn check(path: &Path) {
    let data = std::fs::read(path).unwrap();
    let (ours, channels) = decode(&data);
    let reference = reference(path);
    let (rms, max) = accuracy(&ours, &reference);
    let name = path.file_name().unwrap().to_string_lossy();
    eprintln!(
        "{name}: {} sample frames, {channels} channels: RMS {rms:.3e} (limit {RMS_LIMIT:.3e}), max {max:.3e} (limit {MAX_LIMIT:.3e})",
        ours.len() / channels.max(1)
    );
    assert_eq!(ours.len(), reference.len(), "{name}: sample count differs from mpg123's");
    assert!(rms < RMS_LIMIT && max <= MAX_LIMIT, "{name}: not full accuracy: RMS {rms:.3e}, max {max:.3e}");
}

/// The 16-bit samples of a WAV file made by [`source`] (its data after the 44-byte header), as floats.
pub fn wav_samples(path: &Path) -> Vec<f32> {
    let data = std::fs::read(path).unwrap();
    let start = data.windows(4).position(|w| w == b"data").unwrap() + 8;
    data[start..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as f32 / 32768.0).collect()
}

/// The signal-to-noise ratio (dB) of a decode against its source, at the encoder's delay that fits best (for
/// streams no reference decoder decodes as the standard says).
pub fn snr_against_source(ours: &[f32], source: &[f32], channels: usize) -> f64 {
    let frames = (ours.len() / channels).min(source.len() / channels);
    let error = |lag: usize, step: usize| -> (f64, f64) {
        let (mut err, mut sig) = (0f64, 0f64);
        for i in (0..frames.saturating_sub(lag)).step_by(step) {
            for c in 0..channels {
                let (a, b) = (ours[(i + lag) * channels + c] as f64, source[i * channels + c] as f64);
                err += (a - b) * (a - b);
                sig += b * b;
            }
        }
        (err, sig)
    };
    let lag = (0..2400).min_by(|&a, &b| error(a, 13).0.total_cmp(&error(b, 13).0)).unwrap();
    let (err, sig) = error(lag, 1);
    10.0 * (sig / err.max(1e-30)).log10()
}

/// Saves a stream the test built (always anew) and checks ours against mpg123's decode of it.
pub fn check_crafted(name: &str, data: &[u8]) {
    if !mpg123() {
        eprintln!("mpg123 is not installed: {name} skipped");
        return;
    }
    let path = dir().join(name);
    std::fs::write(&path, data).unwrap();
    let _ = std::fs::remove_file(path.with_extension("ref.f32"));
    check(&path);
}
