//! KompozR's own sound in the player, on files FFmpeg makes here (skipped where there is no `ffmpeg` with the
//! encoder): every container and codec read and decoded, compared with FFmpeg's decode of the same file (the same
//! samples where the codec is lossless; the same length and the same sound where it isn't); seeks landing on the
//! sample of their time; the volume, the speed (the pitch kept, or following it), silences skipped; the engine of our
//! own playing a file without a picture; and the picture in sync with the sound (a flash and a beep at the same
//! times, the frame shown when its beep is heard).

use super::super::demux::VideoDemuxer;
use super::output::{SoundDevice, SoundDeviceOpener, SoundFeed, SoundFormat};
use super::{MediaClock, SoftwareSound, SoundDecoder, SoundEvent, SoundOutput, SoundSettings, SoundTiming};
use crate::audio::{AudioEffects, SilenceSkipper};
use crate::engine::{PlaybackEngine, PlaybackSession, SerialQueue, SessionEvent, SessionListener};
use crate::types::TrackType;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn dir() -> PathBuf {
    let d = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../target/tmp/kompoz-software-sound"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Two channels: 440 Hz left, 660 Hz right, a second at 48 kHz.
const TONE: &str = "aevalsrc=0.4*sin(2*PI*440*t)|0.3*sin(2*PI*660*t):s=48000:d=1";

/// A file FFmpeg makes from `inputs` (made once), or none without FFmpeg or the encoder.
fn made(name: &str, inputs: &[&str], args: &[&str]) -> Option<PathBuf> {
    let path = dir().join(name);
    if path.exists() {
        return Some(path);
    }
    let tmp = dir().join(format!("tmp-{}-{name}", std::process::id()));
    let mut c = Command::new("ffmpeg");
    c.args(["-hide_banner", "-loglevel", "error", "-y"]);
    for i in inputs {
        c.args(["-f", "lavfi", "-i", i]);
    }
    c.args(args).arg(&tmp);
    match c.status() {
        Ok(s) if s.success() => {
            std::fs::rename(&tmp, &path).ok()?;
            Some(path)
        }
        _ => {
            let _ = std::fs::remove_file(&tmp);
            eprintln!("  ({name}: no ffmpeg or encoder here; skipped)");
            None
        }
    }
}

/// FFmpeg's decode of a file's first sound track, interleaved floats.
fn reference(path: &std::path::Path) -> Option<Vec<f32>> {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-map", "0:a:0", "-f", "f32le", "-"])
        .output()
        .ok()?;
    out.status.success().then(|| out.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
}

/// What a test device heard: each pull's time and samples.
#[derive(Default)]
struct Heard {
    pulls: Mutex<Vec<(Instant, Vec<f32>)>>,
    format: Mutex<Option<SoundFormat>>,
}

impl Heard {
    fn samples(&self) -> Vec<f32> {
        self.pulls.lock().unwrap().iter().flat_map(|p| p.1.iter().copied()).collect()
    }
}

/// A device taking 5 ms at a time, at real time or as fast as the feed fills.
struct TestDevice {
    format: SoundFormat,
    running: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SoundDevice for TestDevice {
    fn set_running(&mut self, running: bool) {
        self.running.store(running, Ordering::Relaxed);
    }

    fn latency_us(&self) -> i64 {
        0
    }

    fn format(&self) -> SoundFormat {
        self.format
    }
}

impl Drop for TestDevice {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
}

fn test_output(heard: &Arc<Heard>, realtime: bool) -> SoundDeviceOpener {
    let heard = Arc::clone(heard);
    Arc::new(move |format: SoundFormat, feed: Arc<SoundFeed>| {
        *heard.format.lock().unwrap() = Some(format);
        let (running, stop) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (r, s, h) = (Arc::clone(&running), Arc::clone(&stop), Arc::clone(&heard));
        let thread = std::thread::spawn(move || {
            let frames = (format.rate / 200) as usize;
            let mut buf = vec![0f32; frames * format.channels];
            let mut next = Instant::now();
            while !s.load(Ordering::Relaxed) {
                if !r.load(Ordering::Relaxed) {
                    feed.set_running(false);
                    std::thread::sleep(Duration::from_millis(1));
                    next = Instant::now();
                    continue;
                }
                feed.set_running(true);
                let n = feed.pull(&mut buf);
                if n > 0 {
                    h.pulls.lock().unwrap().push((Instant::now(), buf[..n * format.channels].to_vec()));
                }
                if realtime {
                    next += Duration::from_millis(5);
                    if let Some(wait) = next.checked_duration_since(Instant::now()) {
                        std::thread::sleep(wait);
                    }
                } else if n == 0 {
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
        });
        Ok(Box::new(TestDevice { format, running, stop, thread: Some(thread) }) as Box<dyn SoundDevice>)
    })
}

/// A device whose samples the test takes itself ([`step`](Stepped::step)): the heard clock moves on only as the test
/// says, whatever the machine's load (a real-time device's thread, and a test's sleeps, can be late by tens of
/// milliseconds on a busy machine).
#[derive(Default)]
struct Stepped {
    feed: Mutex<Option<Arc<SoundFeed>>>,
}

struct SteppedDevice {
    format: SoundFormat,
    feed: Arc<SoundFeed>,
}

impl SoundDevice for SteppedDevice {
    fn set_running(&mut self, running: bool) {
        self.feed.set_running(running);
    }

    fn latency_us(&self) -> i64 {
        0
    }

    fn format(&self) -> SoundFormat {
        self.format
    }
}

impl Stepped {
    fn output(self: &Arc<Self>) -> SoundDeviceOpener {
        let stepped = Arc::clone(self);
        Arc::new(move |format: SoundFormat, feed: Arc<SoundFeed>| {
            *stepped.feed.lock().unwrap() = Some(Arc::clone(&feed));
            Ok(Box::new(SteppedDevice { format, feed }) as Box<dyn SoundDevice>)
        })
    }

    /// Takes `frames` frames of sound (heard), waiting for the decoder to write them where it hasn't yet.
    fn step(&self, frames: usize) {
        let mut got = 0;
        wait_for("the sound to take", || {
            let Some(feed) = self.feed.lock().unwrap().clone() else { return false };
            let c = feed.format().channels;
            let mut buf = vec![0f32; (frames - got) * c];
            got += feed.pull(&mut buf);
            got == frames
        });
    }
}

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(30), "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A file's first sound track played on a test device from `from_us` with `settings` (from its first sample: the
/// decoding starts as the sound does); what was heard.
fn play(path: &std::path::Path, realtime: bool, from_us: i64, settings: SoundSettings) -> Arc<Heard> {
    let info = VideoDemuxer::open_file(path).unwrap_or_else(|| panic!("{}: not read", path.display())).info().clone();
    let stream = info.sound.first().unwrap_or_else(|| panic!("{}: no sound", path.display())).clone();
    let codec = stream.codec.unwrap_or_else(|| panic!("{}: a codec KompozR doesn't know", path.display()));
    let demuxer = VideoDemuxer::open_sound(Box::new(std::fs::File::open(path).unwrap()), stream.id).unwrap();
    let decoder = SoundDecoder::new(codec, &stream.config, stream.rate, stream.channels).unwrap();
    let heard = Arc::new(Heard::default());
    let events = Arc::new(Mutex::new(Vec::new()));
    let e = Arc::clone(&events);
    let sound = SoftwareSound::start(
        Box::new(demuxer),
        decoder,
        SoundTiming { preroll_us: codec.preroll_us(), end_us: stream.end_us },
        Arc::new(MediaClock::new()),
        AudioEffects::new(),
        SilenceSkipper::new(),
        SoundOutput(Some(test_output(&heard, realtime))),
        settings,
        Box::new(move |ev| e.lock().unwrap().push(ev)),
    );
    if from_us > 0 {
        sound.seek(from_us);
    }
    sound.play();
    wait_for("the end", || sound.ended());
    sound.release();
    assert!(!events.lock().unwrap().iter().any(|e| matches!(e, SoundEvent::Error(_))), "{:?}", events);
    heard
}

/// Every file of a codec and container KompozR reads: (name, FFmpeg's arguments, lossless).
fn files() -> Vec<(PathBuf, bool)> {
    let list: &[(&str, &[&str], bool)] = &[
        ("vorbis.ogg", &["-c:a", "libvorbis"], false),
        ("vorbis.webm", &["-c:a", "libvorbis"], false),
        ("flac.flac", &["-c:a", "flac"], true),
        ("flac.oga", &["-c:a", "flac", "-f", "ogg"], true),
        ("flac.mka", &["-c:a", "flac"], true),
        ("flac.mp4", &["-c:a", "flac"], true),
        ("mp3.mp3", &["-c:a", "libmp3lame", "-b:a", "128k"], false),
        ("mp3.mka", &["-c:a", "libmp3lame", "-b:a", "128k"], false),
        ("mp3.mp4", &["-c:a", "libmp3lame", "-b:a", "128k"], false),
        ("mp2.mp2", &["-c:a", "mp2", "-b:a", "192k"], false),
        ("s16.wav", &["-c:a", "pcm_s16le"], true),
        ("s24.wav", &["-c:a", "pcm_s24le"], true),
        ("f32.wav", &["-c:a", "pcm_f32le"], true),
        ("u8.wav", &["-c:a", "pcm_u8"], true),
        ("alaw.wav", &["-c:a", "pcm_alaw"], true),
        ("mulaw.wav", &["-c:a", "pcm_mulaw"], true),
        ("s16.mka", &["-c:a", "pcm_s16le"], true),
        ("s24be.mov", &["-c:a", "pcm_s24be"], true),
        ("s16.mov", &["-c:a", "pcm_s16le"], true),
        ("f32.mov", &["-c:a", "pcm_f32be"], true),
        ("opus.opus", &["-c:a", "libopus", "-b:a", "96k"], false),
        ("opus.webm", &["-c:a", "libopus", "-b:a", "96k"], false),
        ("opus.mp4", &["-c:a", "libopus", "-b:a", "96k"], false),
        // (stage 21) ALAC in MP4, CAF and Matroska; WavPack's own files and in Matroska; AIFF and AIFF-C (its
        // little-endian integers, floats, µ-law); PCM in CAF
        ("alac.m4a", &["-c:a", "alac"], true),
        ("alac.caf", &["-c:a", "alac"], true),
        ("alac.mka", &["-c:a", "alac"], true),
        ("alac-24.m4a", &["-c:a", "alac", "-sample_fmt", "s32p"], true),
        ("wavpack.wv", &["-c:a", "wavpack"], true),
        ("wavpack-s16.wv", &["-c:a", "wavpack", "-sample_fmt", "s16p"], true),
        ("wavpack.mka", &["-c:a", "wavpack", "-sample_fmt", "s16p"], true),
        ("s16.aiff", &["-c:a", "pcm_s16be"], true),
        ("s24.aiff", &["-c:a", "pcm_s24be"], true),
        ("s16le.aifc", &["-c:a", "pcm_s16le", "-f", "aiff"], true),
        ("f32.aifc", &["-c:a", "pcm_f32be", "-f", "aiff"], true),
        ("mulaw.aifc", &["-c:a", "pcm_mulaw", "-f", "aiff"], true),
        ("s16.caf", &["-c:a", "pcm_s16le"], true),
        ("f32.caf", &["-c:a", "pcm_f32be"], true),
    ];
    let mut files: Vec<(PathBuf, bool)> =
        list.iter().filter_map(|(name, args, lossless)| Some((made(name, &[TONE], args)?, *lossless))).collect();
    // (stage 21) Monkey's Audio: no encoder here; the tone as kompoz-ape's tests' encoder wrote it (its files
    // checked by ffmpeg's decoder there), 16 bits
    files.push((PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/tone.ape")), true));
    files
}

/// Correlation of two signals (1: the same sound).
fn correlation(a: &[f32], b: &[f32]) -> f64 {
    let n = a.len().min(b.len());
    let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
    for i in 0..n {
        ab += f64::from(a[i]) * f64::from(b[i]);
        aa += f64::from(a[i]).powi(2);
        bb += f64::from(b[i]).powi(2);
    }
    ab / (aa * bb).sqrt().max(1e-30)
}

#[test]
fn every_container_and_codec_decodes_as_ffmpeg_does() {
    let mut failures = Vec::new();
    let Some(source) = made("tone.wav", &[TONE], &["-c:a", "pcm_f32le"]).and_then(|p| reference(&p)) else { return };
    for (path, lossless) in files() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let info = VideoDemuxer::open_file(&path).map(|d| d.info().clone());
        let Some(codec) = info.as_ref().and_then(|i| i.sound.first()).and_then(|s| s.codec) else {
            failures.push(format!("{name}: no sound KompozR knows ({info:?})"));
            continue;
        };
        if !codec.decodes() {
            eprintln!("  ({name}: {} isn't in this build; skipped)", codec.mime());
            continue;
        }
        let ours = play(&path, false, 0, SoundSettings::default()).samples();
        let Some(theirs) = reference(&path) else { continue };
        let (n, m) = (ours.len() / 2, theirs.len() / 2);
        let diff = ours.iter().zip(&theirs).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        let corr = correlation(&ours, &theirs);
        let source_corr = correlation(&ours, &source);
        eprintln!(
            "  {name}: {n} frames (FFmpeg {m}, source {}), max difference from FFmpeg {diff:.2e}, correlation with \
             FFmpeg {corr:.6}, with the source {source_corr:.6}",
            source.len() / 2
        );
        // (lossless: FFmpeg's samples; lossy: the source's length and sound (its encoder's delay and padding left
        // out, as gapless players do), or FFmpeg's where the file doesn't say them (MPEG audio Layer II))
        let ok = if lossless {
            // (the source's length — FFmpeg's CAF reader drops an ALAC file's last frames — and FFmpeg's samples;
            // 16-bit files of the tone are the source rounded: the same sound)
            n == source.len() / 2 && diff == 0.0 && source_corr > 0.9999
        } else {
            (n == source.len() / 2 && source_corr > 0.99) || (n == m && corr > 0.9999)
        };
        if !ok {
            failures.push(format!("{name}: {n} frames against {m}, max difference {diff}, correlation {corr}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A ramp (lossless files): each sample says its time, `t / 4`.
const RAMP: &str = "aevalsrc=t/4|-t/4:s=48000:d=3";

#[test]
fn seeks_land_on_the_sample_of_their_time() {
    for (name, args) in [
        ("ramp.flac", &["-c:a", "flac", "-sample_fmt", "s32"][..]),
        ("ramp.wav", &["-c:a", "pcm_s24le"][..]),
        ("ramp.oga", &["-c:a", "flac", "-sample_fmt", "s32", "-f", "ogg"][..]),
        ("ramp.mka", &["-c:a", "flac", "-sample_fmt", "s32"][..]),
        ("ramp-s16.mov", &["-c:a", "pcm_s16be"][..]),
        // (stage 21)
        ("ramp.aiff", &["-c:a", "pcm_s24be"][..]),
        ("ramp.caf", &["-c:a", "alac", "-sample_fmt", "s32p"][..]),
        ("ramp.m4a", &["-c:a", "alac", "-sample_fmt", "s32p"][..]),
        ("ramp.wv", &["-c:a", "wavpack", "-sample_fmt", "s32p"][..]),
        ("ramp-s16.ape", &[][..]),
    ] {
        let path = if name.ends_with(".ape") {
            // (kompoz-ape's tests' encoder's: no encoder here)
            Some(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/ramp-s16.ape")))
        } else {
            made(name, &[RAMP], args)
        };
        let Some(path) = path else { continue };
        for at_ms in [0i64, 750, 1333, 2500] {
            let heard = play(&path, false, at_ms * 1000, SoundSettings::default()).samples();
            let first = heard.first().copied().unwrap_or(f32::NAN);
            let want = at_ms as f32 / 4000.0;
            // (one sample at 48 kHz is 1/192000 of the ramp (5.2e-6); 16 bits' step is 3e-5)
            let tolerance = if name.contains("s16") { 4e-5 } else { 3e-6 };
            assert!((first - want).abs() < tolerance, "{name} from {at_ms} ms: {first}, not {want}");
            let left = heard.len() / 2;
            let expected = (3000 - at_ms) as usize * 48;
            assert_eq!(left, expected, "{name} from {at_ms} ms");
        }
    }
}

/// The main frequency of a stretch of one channel (from its zero crossings).
fn frequency(samples: &[f32], channels: usize, rate: f64) -> f64 {
    let s: Vec<f32> = samples.iter().step_by(channels).copied().collect();
    let crossings = s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
    crossings as f64 * rate / s.len().max(1) as f64
}

/// (stage 21) DSD (DSF and DSDIFF, made by SoX's `sdm` modulator from the tone; skipped without SoX with DSD) plays
/// as PCM of 176.4 kHz: its length the file's, each channel its tone at its level (SoX takes PCM's full scale as
/// SACD's 0 dB, half the 1-bit signal's: −6 dB), sought to its time.
#[test]
fn dsd_plays_as_pcm() {
    let Some(tone) = made("tone-s24.wav", &[TONE], &["-c:a", "pcm_s24le"]) else { return };
    for name in ["tone.dsf", "tone.dff"] {
        let path = dir().join(name);
        if !path.exists() {
            let made = Command::new("sox")
                .arg(&tone)
                .args(["-r", "2822400"])
                .arg(&path)
                .args(["rate", "-v", "2822400", "sdm"])
                .status()
                .is_ok_and(|s| s.success());
            if !made {
                eprintln!("  ({name}: no SoX with DSD here; skipped)");
                return;
            }
        }
        let info = VideoDemuxer::open_file(&path).expect("a DSD file").info().clone();
        assert_eq!(info.sound[0].codec, Some(super::SoundCodec::Dsd), "{name}");
        assert!((info.duration_us - 1_000_000).abs() < 2_000, "{name}: {} µs", info.duration_us);
        let heard = play(&path, false, 0, SoundSettings::default());
        let format = heard.format.lock().unwrap().unwrap();
        assert_eq!((format.rate, format.channels), (176_400, 2), "{name}");
        let samples = heard.samples();
        let frames = samples.len() / 2;
        assert!(frames.abs_diff(176_400) < 400, "{name}: {frames} frames");
        let middle = &samples[2 * 20_000..2 * 150_000];
        for (channel, hz, level) in [(0, 440.0, 0.2f64), (1, 660.0, 0.15)] {
            let s: Vec<f32> = middle.iter().skip(channel).step_by(2).copied().collect();
            let f = frequency(&s, 1, 176_400.0);
            let rms = (s.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / s.len() as f64).sqrt();
            assert!((f - hz).abs() < 2.0, "{name} channel {channel}: {f} Hz");
            assert!((rms / (level / 2f64.sqrt()) - 1.0).abs() < 0.01, "{name} channel {channel}: rms {rms}");
        }
        // (from half a second on: the rest, its first frame the tone's at that time)
        let heard = play(&path, false, 500_000, SoundSettings::default()).samples();
        assert!((heard.len() / 2).abs_diff(88_200) < 4_200, "{name}: {} frames from 0.5 s", heard.len() / 2);
    }
}

/// (stage 21) The containers the players hand to KompozR's own engine are told by their first bytes as the demuxer
/// reads them, or by their extension.
#[test]
fn sound_containers_are_told_by_their_head() {
    use super::super::demux::{Container, sound_container};
    for (path, _) in files() {
        let bytes = std::fs::read(&path).unwrap();
        let container = VideoDemuxer::open_file(&path).unwrap().info().container;
        let extension = path.extension().unwrap().to_string_lossy().into_owned();
        let told = sound_container(&bytes[..16], "");
        if matches!(container, Container::Aiff | Container::Caf | Container::WavPack | Container::Ape) {
            assert_eq!(told, Some(container), "{}", path.display());
            assert_eq!(sound_container(&[], &extension), Some(container), "{}", path.display());
        } else {
            assert_eq!(told, None, "{}", path.display());
        }
    }
    assert_eq!(sound_container(b"ID3\x04\0\0\0\0\0\x10..........", "APE"), Some(Container::Ape));
    assert_eq!(sound_container(b"ID3\x04\0\0\0\0\0\x10..........", "wv"), None);
    assert_eq!(sound_container(b"DSD \x1c\0\0\0\0\0\0\0........", ""), Some(Container::Dsf));
    assert_eq!(sound_container(b"FRM8\0\0\0\0\0\0\0\0DSD ", ""), Some(Container::Dff));
    assert_eq!(sound_container(b"", "mp3"), None);
}

/// (stage 21) The new sound files' readers on damaged files: cut anywhere, bytes changed anywhere — read to their
/// end, sought, decoded — never panic and never run on (a reader that finds nothing it can read ends).
#[test]
fn damaged_sound_files_never_panic() {
    use super::super::presenter::{CodedSource, SourceNext};
    let mut files: Vec<PathBuf> = files()
        .into_iter()
        .map(|f| f.0)
        .filter(|p| {
            p.extension().is_some_and(|e| ["m4a", "caf", "wv", "aiff", "aifc", "ape"].contains(&&*e.to_string_lossy()))
        })
        .collect();
    files.extend(["tone.dsf", "tone.dff"].map(|n| dir().join(n)).into_iter().filter(|p| p.exists()));
    let mut x = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        let mut variants = Vec::new();
        for i in 1..12 {
            variants.push(bytes[..bytes.len() * i / 12].to_vec());
        }
        for _ in 0..16 {
            let mut b = bytes.clone();
            for _ in 0..1 + random() % 8 {
                let at = (random() % b.len() as u64) as usize;
                // (most changes in the headers, where the readers look)
                let at = if random() % 2 == 0 { at % 256.min(b.len()) } else { at };
                b[at] = random() as u8;
            }
            variants.push(b);
        }
        for v in variants {
            let Some(mut d) = VideoDemuxer::open_bytes(v) else { continue };
            let info = d.info().clone();
            let mut decoder = info
                .sound
                .first()
                .and_then(|s| s.codec.and_then(|c| SoundDecoder::new(c, &s.config, s.rate, s.channels).ok()));
            let mut out = Vec::new();
            for round in 0..2 {
                // (a damaged reader that runs on past its file's frames is held to them: a second's worth)
                for i in 0..400 {
                    match d.next() {
                        SourceNext::Frame(f) => {
                            // (the first few decoded: the decoders' own tests take them apart)
                            if let Some(dec) = decoder.as_mut().filter(|_| i < 8) {
                                out.clear();
                                let _ = dec.decode(&f.data, &mut out);
                            }
                        }
                        SourceNext::End => break,
                        _ => break,
                    }
                }
                if round == 0 {
                    d.seek(info.duration_us / 2);
                }
            }
        }
    }
}

#[test]
fn lossy_seeks_land_near_their_time() {
    // (a tone whose pitch says the time: 300 Hz + 100 Hz each 200 ms)
    let steps = "aevalsrc=0.5*sin(2*PI*t*(300+100*floor(t*5))):s=48000:d=2";
    for (name, args) in [
        ("steps.ogg", &["-c:a", "libvorbis"][..]),
        ("steps.mp3", &["-c:a", "libmp3lame", "-b:a", "192k"][..]),
        ("steps.opus", &["-c:a", "libopus", "-b:a", "128k"][..]),
        ("steps.webm", &["-c:a", "libvorbis"][..]),
    ] {
        let Some(path) = made(name, &[steps], args) else { continue };
        let codec = VideoDemuxer::open_file(&path).and_then(|d| d.info().sound.first().and_then(|s| s.codec));
        if !codec.is_some_and(|c| c.decodes()) {
            continue;
        }
        let channels = VideoDemuxer::open_file(&path).unwrap().info().sound[0].channels;
        for at_ms in [300i64, 1100] {
            let heard = play(&path, false, at_ms * 1000, SoundSettings::default()).samples();
            let first = &heard[..(4800 * channels).min(heard.len())];
            let f = frequency(first, channels, 48000.0);
            let want = 300.0 + 100.0 * (at_ms / 200) as f64;
            assert!((f - want).abs() < 40.0, "{name} from {at_ms} ms: {f} Hz, not {want}");
            let left = heard.len() / channels;
            let expected = (2000 - at_ms) as usize * 48;
            assert!(left.abs_diff(expected) <= 48 * 30, "{name} from {at_ms} ms: {left} frames, not {expected}");
        }
    }
}

#[test]
fn volume_and_speed_apply() {
    let Some(path) = made("tone.flac", &["aevalsrc=0.5*sin(2*PI*500*t):s=48000:d=2"], &["-c:a", "flac"]) else {
        return;
    };
    let full = play(&path, false, 0, SoundSettings::default()).samples();
    let half = play(&path, false, 0, SoundSettings { volume: 0.5, ..SoundSettings::default() }).samples();
    let peak = |s: &[f32]| s.iter().fold(0f32, |m, x| m.max(x.abs()));
    assert!((peak(&half) * 2.0 - peak(&full)).abs() < 1e-3);
    // (twice as fast, the pitch kept: half as long, 500 Hz still; the pitch following: 1000 Hz)
    let kept =
        play(&path, false, 0, SoundSettings { speed: 2.0, keep_pitch: true, ..SoundSettings::default() }).samples();
    assert!(kept.len().abs_diff(full.len() / 2) < 4800, "{} against {}", kept.len(), full.len());
    let f = frequency(&kept[..48000], 1, 48000.0);
    assert!((f - 500.0).abs() < 25.0, "{f}");
    let tape =
        play(&path, false, 0, SoundSettings { speed: 2.0, keep_pitch: false, ..SoundSettings::default() }).samples();
    assert!(tape.len().abs_diff(full.len() / 2) < 4800);
    let f = frequency(&tape[..24000], 1, 48000.0);
    assert!((f - 1000.0).abs() < 25.0, "{f}");
}

/// A session of the engine of our own on `path`, its events gathered.
struct Session {
    session: std::rc::Rc<dyn PlaybackSession>,
    queue: Arc<SerialQueue>,
    events: Vec<SessionEvent>,
}

impl Session {
    fn open(path: &std::path::Path, heard: &Arc<Heard>) -> Session {
        Session::open_on(path, test_output(heard, true))
    }

    /// The session on a sound output of the test's.
    fn open_on(path: &std::path::Path, output: SoundDeviceOpener) -> Session {
        let queue = Arc::new(SerialQueue::default());
        let listener = SessionListener::new(1, Arc::clone(&queue));
        let engine =
            super::super::SoftwareEngine::new(&crate::engine::EngineConfig::default()).with_sound_output(output);
        let session = engine.open(path.to_str().unwrap(), listener, &Default::default());
        Session { session, queue, events: Vec::new() }
    }

    fn poll(&mut self) {
        while let std::task::Poll::Ready(job) = self.queue.poll_next(std::task::Waker::noop()) {
            if let crate::engine::Job::Event { event, .. } = job {
                self.events.push(event);
            }
        }
    }

    fn wait(&mut self, what: &str, f: impl Fn(&SessionEvent) -> bool) {
        let start = Instant::now();
        loop {
            self.poll();
            if self.events.iter().any(&f) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "waited too long for {what}: {:?}", self.events);
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

#[test]
fn the_engine_of_our_own_plays_a_sound_file() {
    let Some(path) = made("song.ogg", &["aevalsrc=0.3*sin(2*PI*330*t):s=44100:d=1.5"], &["-c:a", "libvorbis"]) else {
        return;
    };
    let heard = Arc::new(Heard::default());
    let mut s = Session::open(&path, &heard);
    s.wait("ready", |e| matches!(e, SessionEvent::Ready(_)));
    let ready = s.events.iter().find_map(|e| if let SessionEvent::Ready(i) = e { Some(i.clone()) } else { None });
    let ready = ready.unwrap();
    assert!(ready.has_audio);
    assert_eq!(ready.mime_type.as_deref(), Some("audio/ogg"));
    assert!((1490..=1510).contains(&ready.duration_ms), "{}", ready.duration_ms);
    let tracks = s.events.iter().find_map(|e| if let SessionEvent::Tracks(t) = e { Some(t.clone()) } else { None });
    let tracks = tracks.unwrap();
    assert!(tracks.iter().any(|t| t.r#type == TrackType::AUDIO && t.playable && t.selected), "{tracks:?}");
    s.session.seek_to(1000);
    s.wait("the seek", |e| *e == SessionEvent::SeekCompleted(1000));
    assert_eq!(s.session.position_ms(), 1000);
    let started = Instant::now();
    s.session.play();
    s.wait("the end", |e| *e == SessionEvent::Ended);
    // (half a second heard at real time)
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(450) && took < Duration::from_millis(1500), "{took:?}");
    assert!(s.session.position_ms() >= 1490, "{}", s.session.position_ms());
    assert_eq!(*heard.format.lock().unwrap(), Some(SoundFormat { rate: 44100, channels: 1 }));
    // (the effects' level is measured once asked for)
    s.session.release();
}

#[test]
fn the_picture_follows_the_sound() {
    // (a white flash and a beep at 0.5 s and 1.5 s; black and silence otherwise)
    let Some(path) = made(
        "flash.webm",
        &[
            "color=c=black:s=64x48:r=25:d=2,drawbox=c=white:t=fill:enable='between(mod(t,1),0.5,0.54)'",
            "aevalsrc=0.5*sin(2*PI*1000*t)*between(mod(t\\,1)\\,0.5\\,0.54):s=48000:d=2",
        ],
        &["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-g", "5", "-c:a", "libvorbis"],
    ) else {
        return;
    };
    let heard = Arc::new(Heard::default());
    let mut s = Session::open(&path, &heard);
    s.wait("ready", |e| matches!(e, SessionEvent::Ready(_)));
    s.session.play();
    // (when each frame is shown, as the engine says, polled)
    let mut shown: Vec<(Instant, i64)> = Vec::new();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        s.poll();
        if let Some(ms) = s.session.displayed_frame_ms()
            && shown.last().is_none_or(|l| l.1 != ms)
        {
            shown.push((Instant::now(), ms));
        }
        if s.events.contains(&SessionEvent::Ended) {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    s.session.release();
    assert!(s.events.contains(&SessionEvent::Ended), "{:?}", s.events);
    // (when each beep was heard: the first loud pull after silence)
    let pulls = heard.pulls.lock().unwrap();
    let mut beeps = Vec::new();
    let mut loud = false;
    for (t, p) in pulls.iter() {
        let now = p.iter().any(|x| x.abs() > 0.1);
        if now && !loud {
            beeps.push(*t);
        }
        loud = now;
    }
    assert_eq!(beeps.len(), 2, "beeps heard: {}", beeps.len());
    for (beep, ms) in beeps.iter().zip([500i64, 1500]) {
        let flash = shown.iter().find(|f| f.1 >= ms).unwrap_or_else(|| panic!("no frame at {ms}: {shown:?}")).0;
        let offset = flash.duration_since(*beep).as_millis() as i64 - beep.duration_since(flash).as_millis() as i64;
        eprintln!("  flash at {ms} ms shown {offset} ms after its beep was heard");
        // (within a frame (40 ms) and a pull)
        assert!(offset.abs() <= 50, "the flash at {ms} ms is {offset} ms off its beep");
    }
}

#[test]
fn long_silences_are_skipped() {
    let Some(path) =
        made("gap.flac", &["aevalsrc=0.5*sin(2*PI*400*t)*(1-between(t\\,0.5\\,2.5)):s=48000:d=3"], &["-c:a", "flac"])
    else {
        return;
    };
    let heard = Arc::new(Heard::default());
    let mut s = Session::open(&path, &heard);
    s.wait("ready", |e| matches!(e, SessionEvent::Ready(_)));
    s.session.set_skip_silence(true);
    let started = Instant::now();
    s.session.play();
    s.wait("the end", |e| *e == SessionEvent::Ended);
    let took = started.elapsed();
    s.session.release();
    // (3 s of media, 2 s of it silent: the silence left out but for what is kept on each side)
    assert!(took < Duration::from_millis(2200), "{took:?}");
}

/// (stage 20) The player's tap: what is heard at the session's heard clock is the file's very samples at that time —
/// a WAV written here (no FFmpeg needed), heard 16 ms at a time as the test takes it (a stepped device: every window
/// checked, however busy the machine); nothing kept before the tap is observed.
#[test]
fn the_tap_holds_the_samples_heard_at_the_heard_clock() {
    let rate = 48_000usize;
    // (a ramp-like signal no two windows of which are alike: a chirp)
    let pcm: Vec<i16> = (0..rate * 3 / 2)
        .map(|i| {
            let t = i as f64 / rate as f64;
            (0.5 * (2.0 * std::f64::consts::PI * (200.0 + 400.0 * t) * t).sin() * 32767.0) as i16
        })
        .collect();
    let data: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 1 | (1 << 16), rate as u32, rate as u32 * 2, 2 | (16 << 16)] {
        file.extend_from_slice(&v.to_le_bytes());
    }
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(data.len() as u32).to_le_bytes());
    file.extend_from_slice(&data);
    let path = dir().join("chirp.wav");
    std::fs::write(&path, file).unwrap();
    let stepped = Arc::new(Stepped::default());
    let mut s = Session::open_on(&path, stepped.output());
    let tap = crate::audio::AudioTap::new();
    assert!(s.session.set_audio_tap(tap.clone()));
    s.wait("ready", |e| matches!(e, SessionEvent::Ready(_)));
    s.session.play();
    // (16 ms a time: a frame's)
    let step = rate * 16 / 1000;
    for _ in 0..12 {
        stepped.step(step);
    }
    let mut out = vec![0.0f32; 1024];
    let at = s.session.heard_time_us().unwrap();
    assert!(at >= 150_000, "heard to {at} µs");
    assert_eq!(tap.heard(at, &mut out), None, "not observed: nothing kept");
    // (observed, then sought back: what is decoded from there is kept)
    let _observer = tap.observe();
    s.session.seek_to(0);
    s.wait("the seek", |e| *e == SessionEvent::SeekCompleted(0));
    // (before the file's start: silence)
    let sample = |i: i64| if i < 0 { 0.0 } else { pcm.get(i as usize).map_or(0.0, |s| f32::from(*s) / 32768.0) };
    let mut last = -1;
    for _ in 0..60 {
        // (what is heard was decoded, and kept, before the device took it: every window is there)
        stepped.step(step);
        let at = s.session.heard_time_us().unwrap();
        assert!(at >= last, "the heard clock went back from {last} to {at} µs");
        last = at;
        let r = tap.heard(at, &mut out).unwrap_or_else(|| panic!("at {at} µs nothing kept"));
        assert_eq!(r, rate as u32);
        // (the window ends at the sample of the time heard: within a sample of it, rounding)
        let end = (at as f64 * rate as f64 / 1e6).round() as i64;
        let matches = (end - 1..=end + 1).any(|e| {
            let first = e - out.len() as i64;
            out.iter().enumerate().all(|(i, a)| (a - sample(first + i as i64)).abs() < 1e-4)
        });
        assert!(matches, "at {at} µs the tap's window isn't the file's samples ending there");
    }
    // (60 frames heard after the seek: near a second of the file)
    assert!(last >= 900_000, "heard to {last} µs");
    s.session.release();
}

/// (stage 18) FLAC with none of its metadata kept (Windows' FLAC source gives a type of rate, channels and bits per
/// sample alone): a STREAMINFO made of those decodes a file's frames to the very samples its own STREAMINFO does,
/// at 16 and 24 bits.
#[test]
fn flac_without_its_metadata_decodes_as_with_it() {
    use super::{SoundCodec, flac_config};
    assert!(flac_config(0, 2, 16).is_none() && flac_config(48_000, 9, 16).is_none());
    assert!(flac_config(48_000, 2, 3).is_none() && flac_config(1 << 20, 2, 16).is_none());
    for (name, args, bits) in [
        ("config-s16.flac", &["-c:a", "flac", "-sample_fmt", "s16"][..], 16),
        ("config-s24.flac", &["-c:a", "flac", "-sample_fmt", "s32", "-bits_per_raw_sample", "24"][..], 24),
    ] {
        let Some(path) = made(name, &[TONE], args) else { continue };
        let demuxer = VideoDemuxer::open_file(&path).expect("the FLAC file");
        let stream = demuxer.info().sound[0].clone();
        let own = kompoz_flac::Metadata::parse_native(&stream.config).expect("its metadata").0.stream_info;
        assert_eq!(own.bits_per_sample, bits, "{name}: made at its bits");
        let made = flac_config(stream.rate, stream.channels, own.bits_per_sample as u32).expect("made");
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let mut theirs = SoundDecoder::new(SoundCodec::Flac, &stream.config, stream.rate, stream.channels).unwrap();
        let mut ours = SoundDecoder::new(SoundCodec::Flac, &made, stream.rate, stream.channels).unwrap();
        use crate::software_video::{CodedSource, SourceNext};
        let mut demuxer = VideoDemuxer::open_sound(Box::new(std::fs::File::open(&path).unwrap()), stream.id).unwrap();
        while let SourceNext::Frame(f) = demuxer.next() {
            theirs.decode(&f.data, &mut a).unwrap();
            ours.decode(&f.data, &mut b).unwrap();
        }
        assert!(a.len() >= 48_000 * stream.channels && a == b, "{name}: {} and {} samples", a.len(), b.len());
        assert_eq!((ours.sample_rate(), ours.channels()), (48_000, 2), "{name}");
    }
}

/// (stage 18) A FLAC file's bytes handed over in pieces cut at no frame's edge (as Windows' FLAC source gives them:
/// its metadata first, in pieces of its own size) decode, made of only the rate, channels and bits, to the very
/// samples the file's frames decode to one by one; the file's own STREAMINFO is read as it comes. After a reset (a
/// seek) the bytes from a frame on decode as from the start.
#[test]
fn a_flac_streams_bytes_decode_as_its_frames() {
    use super::{SoundCodec, flac_config};
    use crate::software_video::{CodedSource, SourceNext};
    let Some(path) = made("bytes-s16.flac", &[TONE], &["-c:a", "flac", "-sample_fmt", "s16"]) else { return };
    let bytes = std::fs::read(&path).unwrap();
    let stream = VideoDemuxer::open_file(&path).unwrap().info().sound[0].clone();
    let mut framed = SoundDecoder::new(SoundCodec::Flac, &stream.config, stream.rate, stream.channels).unwrap();
    let mut want = Vec::new();
    let mut frames = Vec::new();
    let mut demuxer = VideoDemuxer::open_sound(Box::new(std::fs::File::open(&path).unwrap()), stream.id).unwrap();
    while let SourceNext::Frame(f) = demuxer.next() {
        framed.decode(&f.data, &mut want).unwrap();
        frames.push(f.data);
    }
    let config = flac_config(stream.rate, stream.channels, 16).unwrap();
    for piece in [1, 7, 1000, 4096, 42_204, bytes.len()] {
        let mut d = SoundDecoder::stream(SoundCodec::Flac, &config, stream.rate, stream.channels).unwrap();
        assert!(d.takes_bytes());
        let mut got = Vec::new();
        for chunk in bytes.chunks(piece) {
            d.decode(chunk, &mut got).unwrap();
        }
        assert!(got == want, "pieces of {piece}: {} samples, want {}", got.len(), want.len());
        // (a seek: the bytes from a frame on, after a reset)
        d.reset();
        let from: Vec<u8> = frames[3..].concat();
        let mut again = Vec::new();
        for chunk in from.chunks(piece) {
            d.decode(chunk, &mut again).unwrap();
        }
        let skip = frames[..3].iter().map(|f| {
            let mut n = Vec::new();
            framed.decode(f, &mut n).unwrap();
            n.len()
        });
        let skip: usize = skip.sum();
        assert!(again == want[skip..], "pieces of {piece}, after a seek: {} samples", again.len());
    }
    // (bytes that are no FLAC at all: an error once more than 4 MB of them came without a frame — not passed over
    // in silence for good, as a player would wait on them —, then the stream's frames decode again)
    let mut d = SoundDecoder::stream(SoundCodec::Flac, &config, stream.rate, stream.channels).unwrap();
    let junk = vec![0x55u8; 1 << 20];
    let errors: Vec<usize> = (0..10).filter(|_| d.decode(&junk, &mut Vec::new()).is_err()).collect();
    assert_eq!(errors, [4, 9], "junk refused past each 4 MB of it (the 5th and the 10th MB)");
    let mut after = Vec::new();
    for f in &frames {
        d.decode(f, &mut after).unwrap();
    }
    assert!(after == want, "the frames after the junk: {} samples", after.len());
}

/// (stage 18) MPEG audio's bytes handed over many frames a piece, at no frame's edge (Windows' MP3 source gives
/// about a second of them a sample, its first the encoder's Info frame) decode to the very samples its frames do
/// one by one — the Info frame to nothing, every Layer III frame with the reservoir of those before it — at
/// MPEG-1's and MPEG-2's rates, and Layer II. After a reset (a seek) the bytes from a frame on decode as the frames
/// from there do after one.
#[test]
fn mpeg_audios_bytes_decode_as_its_frames() {
    use crate::software_video::{CodedSource, SourceNext};
    for (name, args) in [
        ("bytes-48k.mp3", &["-c:a", "libmp3lame", "-b:a", "64k"][..]),
        ("bytes-22k.mp3", &["-c:a", "libmp3lame", "-ar", "22050", "-b:a", "32k"][..]),
        ("bytes-l2.mp2", &["-c:a", "mp2", "-b:a", "128k"][..]),
    ] {
        let Some(path) = made(name, &[TONE], args) else { continue };
        let bytes = std::fs::read(&path).unwrap();
        let stream = VideoDemuxer::open_file(&path).unwrap().info().sound[0].clone();
        let codec = stream.codec.unwrap();
        let mut demuxer = VideoDemuxer::open_sound(Box::new(std::fs::File::open(&path).unwrap()), stream.id).unwrap();
        let mut frames = Vec::new();
        while let SourceNext::Frame(f) = demuxer.next() {
            frames.push(f.data);
        }
        let one_by_one = |from: usize| {
            let mut d = SoundDecoder::new(codec, &[], stream.rate, stream.channels).unwrap();
            let mut out = Vec::new();
            for f in &frames[from..] {
                d.decode(f, &mut out).unwrap();
            }
            out
        };
        let want = one_by_one(0);
        // (nearly a second of the tone, at the file's rate)
        let second = stream.rate as usize * stream.channels;
        assert!(want.len() * 10 >= second * 9, "{name}: {} samples, a second is {second}", want.len());
        // (the file's bytes as they are: its Info frame first, where the encoder wrote one)
        let start = bytes.windows(2).position(|w| w[0] == 0xFF && w[1] & 0xE0 == 0xE0).unwrap();
        for piece in [1, 97, 1000, 8064, bytes.len()] {
            let mut d = SoundDecoder::stream(codec, &[], stream.rate, stream.channels).unwrap();
            assert!(d.takes_bytes(), "{name}");
            let mut got = Vec::new();
            for chunk in bytes[start..].chunks(piece) {
                d.decode(chunk, &mut got).unwrap();
            }
            assert!(got == want, "{name}, pieces of {piece}: {} samples, want {}", got.len(), want.len());
            d.reset();
            let mut again = Vec::new();
            for chunk in frames[5..].concat().chunks(piece) {
                d.decode(chunk, &mut again).unwrap();
            }
            assert!(again == one_by_one(5), "{name}, pieces of {piece}, after a seek");
        }
    }
}

/// What platforms keep of a stream's configuration makes its decoder: Media3's two Vorbis headers (the comment
/// header left out), Media Foundation's user data, made-up Opus and FLAC headers.
#[test]
fn configurations_from_what_platforms_keep() {
    use super::{SoundCodec, decoder_config};
    let head = decoder_config(SoundCodec::Opus, &[], 48_000, 2).expect("a header");
    assert!(head.starts_with(b"OpusHead") && head[9] == 2 && head.len() == 19);
    assert!(SoundDecoder::new(SoundCodec::Opus, &head, 48_000, 2).is_ok());
    assert!(decoder_config(SoundCodec::Opus, &[], 48_000, 6).is_none());
    let flac = decoder_config(SoundCodec::Flac, &[&[0; 34]], 0, 0).expect("FLAC");
    assert!(flac.starts_with(b"fLaC\x80\x00\x00\x22") && flac.len() == 42);
    let Some(path) = made("config.ogg", &[TONE], &["-c:a", "libvorbis"]) else { return };
    let demuxer = crate::software_video::demux::VideoDemuxer::open_file(&path).expect("the Ogg file");
    let stream = demuxer.info().sound[0].clone();
    let headers = crate::software_video::xiph_unlace(&stream.config).expect("three headers");
    // (one after another, as Media Foundation's user data may keep them; Media3's two)
    let joined: Vec<u8> = headers.concat();
    for config in [
        decoder_config(SoundCodec::Vorbis, &[&joined], 0, 0),
        decoder_config(SoundCodec::Vorbis, &[headers[0], headers[2]], 0, 0),
        decoder_config(SoundCodec::Vorbis, &[&stream.config], 0, 0),
    ] {
        let config = config.expect("a Vorbis configuration");
        let d = SoundDecoder::new(SoundCodec::Vorbis, &config, 0, 0).expect("a Vorbis decoder");
        assert_eq!((d.sample_rate(), d.channels()), (48_000, 2));
    }
}

/// (stage 18) Samples decoded elsewhere (the web's decoding worker) come through as they were, their rate and channels
/// the decoder's, changing with them.
#[test]
fn samples_decoded_elsewhere_come_through() {
    use super::{SoundCodec, decoded_packet};
    let mut d = SoundDecoder::decoded(SoundCodec::Opus, 48_000, 2);
    let mut out = Vec::new();
    let n = d.decode(&decoded_packet(44_100, 2, &[0.5, -0.5, 0.25, -0.25]), &mut out).expect("decoded");
    assert_eq!((n, out.as_slice()), (2, &[0.5, -0.5, 0.25, -0.25][..]));
    assert_eq!((d.sample_rate(), d.channels(), d.codec()), (44_100, 2, SoundCodec::Opus));
    out.clear();
    assert_eq!(d.decode(&decoded_packet(22_050, 1, &[0.125]), &mut out), Ok(1));
    assert_eq!((d.sample_rate(), d.channels(), out.as_slice()), (22_050, 1, &[0.125][..]));
    assert!(d.decode(&[1, 2], &mut out).is_err());
}

/// (stage 18) A long Ogg sound (Vorbis, Opus) opened and sought near its end reads only its start, its end and a few
/// places near the target (an interpolated bisection over its pages, no index of every page): what lets the web's
/// decoding worker read it by ranges. The seek lands where the pitch says (200 Hz + 5 Hz a second).
#[test]
fn ogg_sound_is_sought_without_being_read_whole() {
    use kompoz_video::container::ByteSource;
    use std::collections::HashSet;
    struct Counting(std::fs::File, Arc<Mutex<HashSet<u64>>>);
    impl ByteSource for Counting {
        fn len(&self) -> u64 {
            self.0.len()
        }
        fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
            let n = self.0.read_at(at, buf);
            let mut t = self.1.lock().unwrap();
            for block in at / 4096..(at + n as u64).div_ceil(4096) {
                t.insert(block);
            }
            n
        }
    }
    // (noise on the right: a bitrate a real recording's, pages of a few hundred milliseconds)
    let steps = "aevalsrc=0.5*sin(2*PI*t*(200+5*floor(t)))|0.3*(random(0)*2-1):s=48000:d=180";
    for (name, args) in [
        ("long-noise.ogg", &["-c:a", "libvorbis", "-q:a", "6"][..]),
        ("long-noise.opus", &["-c:a", "libopus", "-b:a", "128k"][..]),
    ] {
        let Some(path) = made(name, &[steps], args) else { continue };
        let size = std::fs::metadata(&path).unwrap().len();
        let stream = VideoDemuxer::open_file(&path).unwrap().info().sound[0].clone();
        if !stream.codec.is_some_and(|c| c.decodes()) {
            continue;
        }
        let touched = Arc::new(Mutex::new(HashSet::new()));
        let file = Counting(std::fs::File::open(&path).unwrap(), touched.clone());
        let mut demuxer = VideoDemuxer::open_sound(Box::new(file), stream.id).expect("opened");
        let duration = demuxer.info().duration_us;
        assert!((duration - 180_000_000).abs() < 100_000, "{name}: {duration} µs");
        use crate::software_video::{CodedSource, SourceNext};
        let key = demuxer.seek(150_000_000).expect("a seek");
        assert!((149_000_000..=150_000_000).contains(&key), "{name}: the seek went to {key} µs");
        let mut decoder =
            SoundDecoder::new(stream.codec.unwrap(), &stream.config, stream.rate, stream.channels).unwrap();
        let (mut samples, mut first) = (Vec::new(), None);
        while samples.len() < 2 * 48_000 * stream.channels {
            let SourceNext::Frame(f) = demuxer.next() else { break };
            if f.pts_us != crate::software_video::demux::UNKNOWN_US && first.is_none() {
                first = Some(f.pts_us);
            }
            decoder.decode(&f.data, &mut samples).unwrap();
        }
        let first = first.expect("a time");
        assert!((148_000_000..=150_000_000).contains(&first) && first <= key, "{name}: the first packet at {first} µs");
        let read = touched.lock().unwrap().len() as u64 * 4096;
        assert!(read * 10 < size, "{name}: {read} of its {size} bytes read");
        // (from 150.2 s to 150.8 s: 200 + 5 × 150 Hz)
        let skip = ((150_200_000 - first).max(0) / 1000) as usize * 48 * stream.channels;
        let window = &samples[skip.min(samples.len())..(skip + 28_800 * stream.channels).min(samples.len())];
        let f = frequency(window, stream.channels, 48_000.0);
        assert!((f - 950.0).abs() < 30.0, "{name}: {f} Hz");
        eprintln!("  {name}: {size} bytes, a seek to 150 s read {read} of them");
    }
}

/// (stage 21) A sweep of 3 s at 44.1 kHz, mono: what a gapless playlist is cut from.
const SWEEP: &str = "aevalsrc=0.4*sin(2*PI*(200+150*t)*t):s=44100:d=3";
/// Where it is cut: at samples no codec's frame lines up with.
const CUTS: [u64; 4] = [0, 37_777, 89_011, 132_300];

/// The sweep's part `i` in a file of `extension` encoded with `args`.
fn sweep_part(i: usize, extension: &str, args: &[&str]) -> Option<PathBuf> {
    let trim = format!("atrim=start_sample={}:end_sample={},asetpts=PTS-STARTPTS", CUTS[i], CUTS[i + 1]);
    let tag = args.join("").replace([' ', ':', '-'], "");
    let mut all: Vec<&str> = vec!["-af", &trim];
    all.extend_from_slice(args);
    made(&format!("sweep-{i}-{tag}.{extension}"), &[SWEEP], &all)
}

/// The engine of our own on a playlist of `parts` (each queued as the one before it plays), with `crossfade`: what
/// was heard, and the items' transitions told.
fn play_playlist(parts: &[PathBuf], crossfade: Option<crate::MediaCrossfade>) -> (Vec<f32>, usize) {
    let heard = Arc::new(Heard::default());
    let mut s = Session::open_on(&parts[0], test_output(&heard, false));
    s.wait("ready", |e| matches!(e, SessionEvent::Ready(_)));
    assert!(s.session.set_crossfade(crossfade), "the engine of our own crossfades itself");
    assert!(s.session.queues_next(), "a sound alone is queued");
    let settle = || {
        let start = Instant::now();
        while kompoz_coroutines::background_work_in_flight() > 0 && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    s.session.queue_next(parts[1].to_str().unwrap());
    settle();
    s.session.play();
    let mut transitions = 0;
    for next in &parts[2..] {
        let before = transitions;
        s.wait("the next item", |e| matches!(e, SessionEvent::ItemTransition(_)));
        transitions = s.events.iter().filter(|e| matches!(e, SessionEvent::ItemTransition(_))).count();
        assert!(transitions > before);
        s.session.queue_next(next.to_str().unwrap());
        settle();
    }
    s.wait("the end", |e| *e == SessionEvent::Ended);
    let transitions = s.events.iter().filter(|e| matches!(e, SessionEvent::ItemTransition(_))).count();
    s.session.release();
    (heard.samples(), transitions)
}

#[test]
fn a_gapless_playlist_plays_its_items_back_to_back() {
    let mut failures = Vec::new();
    for (extension, args, lossless) in [
        ("flac", &["-c:a", "flac"][..], true),
        ("wav", &["-c:a", "pcm_s16le"][..], true),
        ("mp3", &["-c:a", "libmp3lame", "-b:a", "192k"][..], false),
        ("ogg", &["-c:a", "libvorbis", "-q:a", "6"][..], false),
        ("opus", &["-c:a", "libopus", "-b:a", "128k"][..], false),
        ("mp4", &["-c:a", "libmp3lame", "-b:a", "192k"][..], false),
        ("mka", &["-c:a", "libopus", "-b:a", "128k"][..], false),
    ] {
        let Some(parts) = (0..3).map(|i| sweep_part(i, extension, args)).collect::<Option<Vec<_>>>() else {
            continue;
        };
        let info = VideoDemuxer::open_file(&parts[0]).map(|d| d.info().clone());
        if !info.as_ref().and_then(|i| i.sound.first()).and_then(|s| s.codec).is_some_and(|c| c.decodes()) {
            continue;
        }
        // (the items' samples, one after the other: each as FFmpeg decodes it, its delay and padding left out —
        // the source's where FFmpeg's decode isn't of its length (its Vorbis decoder's start), at the source's rate)
        let Some(mut decoded) = parts.iter().map(|p| reference(p)).collect::<Option<Vec<_>>>() else { continue };
        let rate = info.as_ref().and_then(|i| i.sound.first()).map_or(0, |s| s.rate);
        if rate == 44_100 && decoded.iter().zip(CUTS.windows(2)).any(|(d, c)| d.len() as u64 != c[1] - c[0]) {
            let Some(source) = made("sweep.wav", &[SWEEP], &["-c:a", "pcm_f32le"]).and_then(|p| reference(&p)) else {
                continue;
            };
            decoded = CUTS.windows(2).map(|c| source[c[0] as usize..c[1] as usize].to_vec()).collect();
        }
        let whole: Vec<f32> = decoded.concat();
        let (heard, transitions) = play_playlist(&parts, None);
        let n = heard.len();
        let mut cut = 0;
        let worst_join = decoded[..2]
            .iter()
            .map(|d| {
                cut += d.len();
                let (a, b) = (cut - 2000, (cut + 2000).min(whole.len()));
                correlation(&heard[a.min(n)..b.min(n)], &whole[a..b])
            })
            .fold(1f64, f64::min);
        let diff = heard.iter().zip(&whole).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        eprintln!(
            "  {extension}: {n} samples (the sweep {}), {transitions} transitions, the joins' correlation \
             {worst_join:.6}, max difference {diff:.2e}",
            whole.len()
        );
        // (every sample of every item, nothing between them: the sweep's length; its samples where lossless, its
        // sound through the joins where not)
        let ok = n == whole.len()
            && transitions == 2
            && if lossless { diff == 0.0 } else { worst_join > 0.995 && correlation(&heard, &whole) > 0.995 };
        if !ok {
            failures.push(format!("{extension}: {n} samples, {transitions} transitions, joins {worst_join}, {diff}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_crossfade_mixes_the_items_along_its_curve() {
    use crate::{CrossfadeCurve, MediaCrossfade};
    let a = "aevalsrc=0.4*sin(2*PI*440*t):s=48000:d=1.5";
    let b = "aevalsrc=0.4*sin(2*PI*660*t):s=48000:d=1.5";
    let (Some(pa), Some(pb)) =
        (made("fade-a.flac", &[a], &["-c:a", "flac"]), made("fade-b.flac", &[b], &["-c:a", "flac"]))
    else {
        return;
    };
    let (Some(sa), Some(sb)) = (reference(&pa), reference(&pb)) else { return };
    for curve in [CrossfadeCurve::LINEAR, CrossfadeCurve::EQUAL_POWER] {
        let fade = MediaCrossfade { duration_ms: 500, curve };
        let (heard, transitions) = play_playlist(&[pa.clone(), pb.clone(), pa.clone()], Some(fade));
        // (two overlaps of 24 000 samples: a, a × b, b, b × a, a)
        let overlap = 24_000usize;
        let mut expected = Vec::new();
        let mix = |out: &mut Vec<f32>, from: &[f32], to: &[f32]| {
            let start = from.len() - overlap;
            for i in 0..overlap {
                let (g_out, g_in) = curve.gains(i as f64 / overlap as f64);
                out.push(from[start + i] * g_out + to[i] * g_in);
            }
        };
        expected.extend_from_slice(&sa[..sa.len() - overlap]);
        mix(&mut expected, &sa, &sb);
        expected.extend_from_slice(&sb[overlap..sb.len() - overlap]);
        mix(&mut expected, &sb, &sa);
        expected.extend_from_slice(&sa[overlap..]);
        let diff = heard.iter().zip(&expected).map(|(x, y)| (x - y).abs()).fold(0f32, f32::max);
        eprintln!(
            "  {curve:?}: {} samples (expected {}), {transitions} transitions, max difference {diff:.2e}",
            heard.len(),
            expected.len()
        );
        assert_eq!(heard.len(), expected.len(), "{curve:?}");
        assert_eq!(transitions, 2, "{curve:?}");
        assert!(diff < 1e-5, "{curve:?}: {diff}");
    }
}

/// A WAV file of 16-bit mono samples at 44.1 kHz, written here (no FFmpeg needed).
fn wav_file(name: &str, samples: &[i16]) -> PathBuf {
    let path = dir().join(name);
    let data = (samples.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + data as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&44_100u32.to_le_bytes());
    bytes.extend_from_slice(&(44_100u32 * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        bytes.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(&path, bytes).unwrap();
    path
}

/// Output devices by address, as a platform's are: each opened on the feed's device, lost (and so opened again) once
/// the feed is told another; what each took, in the order taken, and the devices opened.
#[derive(Default)]
struct Routed {
    pulls: Mutex<Vec<(Option<String>, Vec<f32>)>>,
    opened: Mutex<Vec<Option<String>>>,
}

struct RoutedDevice {
    format: SoundFormat,
    feed: Arc<SoundFeed>,
    device: Option<String>,
    running: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SoundDevice for RoutedDevice {
    fn set_running(&mut self, running: bool) {
        self.running.store(running, Ordering::Relaxed);
    }

    fn latency_us(&self) -> i64 {
        0
    }

    fn format(&self) -> SoundFormat {
        self.format
    }

    fn lost(&self) -> bool {
        self.feed.device() != self.device
    }
}

impl Drop for RoutedDevice {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
}

fn routed_output(routed: &Arc<Routed>) -> SoundDeviceOpener {
    let routed = Arc::clone(routed);
    Arc::new(move |format: SoundFormat, feed: Arc<SoundFeed>| {
        let device = feed.device();
        routed.opened.lock().unwrap().push(device.clone());
        let (running, stop) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (r, s, h, f, d) =
            (Arc::clone(&running), Arc::clone(&stop), Arc::clone(&routed), Arc::clone(&feed), device.clone());
        let thread = std::thread::spawn(move || {
            // (5 ms at a time, at real time: the playlist lasts long enough for a device chosen as it plays)
            let mut buf = vec![0f32; (format.rate / 200) as usize * format.channels];
            let mut next = Instant::now();
            while !s.load(Ordering::Relaxed) {
                // (a device the stream left takes nothing more; what it takes is recorded as it takes it)
                let n = {
                    let mut pulls = h.pulls.lock().unwrap();
                    if !r.load(Ordering::Relaxed) || f.device() != d {
                        0
                    } else {
                        f.set_running(true);
                        let n = f.pull(&mut buf);
                        if n > 0 {
                            pulls.push((d.clone(), buf[..n * format.channels].to_vec()));
                        }
                        n
                    }
                };
                if n == 0 {
                    std::thread::sleep(Duration::from_micros(200));
                    next = Instant::now();
                } else {
                    next += Duration::from_millis(5);
                    if let Some(wait) = next.checked_duration_since(Instant::now()) {
                        std::thread::sleep(wait);
                    }
                }
            }
        });
        Ok(Box::new(RoutedDevice { format, feed, device, running, stop, thread: Some(thread) }) as Box<dyn SoundDevice>)
    })
}

/// (stage 21) A gapless playlist on the preferred output device: the next items queued are heard on it, sample-exact,
/// and a device chosen mid-playlist moves the stream without dropping the item queued or a sample at the join.
#[test]
fn a_gapless_playlist_plays_on_the_preferred_device_and_follows_a_new_one() {
    let parts: Vec<Vec<i16>> =
        (0..3).map(|p| (0..22_050).map(|i| ((i * 7 + p * 1000) % 20_000 - 10_000) as i16).collect()).collect();
    let files: Vec<PathBuf> = parts.iter().enumerate().map(|(i, s)| wav_file(&format!("routed-{i}.wav"), s)).collect();
    let whole: Vec<f32> = parts.concat().iter().map(|&s| f32::from(s) / 32_768.0).collect();
    let routed = Arc::new(Routed::default());
    let mut s = Session::open_on(&files[0], routed_output(&routed));
    s.wait("ready", |e| matches!(e, SessionEvent::Ready(_)));
    assert!(s.session.queues_next());
    let dac = kompoz_audio::AudioDeviceInfo::output("alsa_output.usb-dac", "USB DAC", 11);
    let speakers = kompoz_audio::AudioDeviceInfo::output("alsa_output.speakers", "Speakers", 2);
    assert!(s.session.set_preferred_audio_device(Some(&dac)));
    let settle = || {
        let start = Instant::now();
        while kompoz_coroutines::background_work_in_flight() > 0 && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    s.session.queue_next(files[1].to_str().unwrap());
    settle();
    s.session.play();
    s.wait("the next item", |e| matches!(e, SessionEvent::ItemTransition(_)));
    // (the third item queued, the device changed while the second plays: the third still joins it)
    s.session.queue_next(files[2].to_str().unwrap());
    settle();
    assert!(s.session.set_preferred_audio_device(Some(&speakers)));
    s.wait("the end", |e| *e == SessionEvent::Ended);
    let transitions = s.events.iter().filter(|e| matches!(e, SessionEvent::ItemTransition(_))).count();
    s.session.release();
    let pulls = std::mem::take(&mut *routed.pulls.lock().unwrap());
    let opened = routed.opened.lock().unwrap().clone();
    let (dac, speakers) = (Some(dac.output_address()), Some(speakers.output_address()));
    let heard: Vec<f32> = pulls.iter().flat_map(|p| p.1.iter().copied()).collect();
    let heard_on = |device: &Option<String>| pulls.iter().filter(|p| &p.0 == device).map(|p| p.1.len()).sum::<usize>();
    eprintln!(
        "  opened {opened:?}; {} samples on the DAC, {} on the speakers, {} elsewhere",
        heard_on(&dac),
        heard_on(&speakers),
        heard.len() - heard_on(&dac) - heard_on(&speakers)
    );
    assert_eq!(transitions, 2, "both joins told");
    assert_eq!(heard.len(), whole.len(), "every sample, nothing between the items");
    assert!(heard == whole, "the items' own samples, one after the other");
    assert_eq!(heard_on(&dac) + heard_on(&speakers), whole.len(), "nothing heard on the default");
    assert!(heard_on(&dac) > parts[0].len(), "the first item and the queued one began on the DAC");
    assert!(heard_on(&speakers) > 0, "the rest moved to the speakers");
    let first_speakers = pulls.iter().position(|p| p.0 == speakers).unwrap();
    assert!(pulls[first_speakers..].iter().all(|p| p.0 == speakers), "no sample on the DAC after the move");
    assert_eq!(opened.last(), Some(&speakers));
}
