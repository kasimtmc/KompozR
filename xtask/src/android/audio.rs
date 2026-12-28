//! `cargo xtask android audio-check [--serial <emulator>] [--out <dir>] [--wav <file>]`: kompoz-audio's output on
//! Android (an AAudio stream whose data callback pulls the track's samples) checked on an emulator, as CI's
//! emulator job runs it. kompoz-audio's real-output test (`tests/audio_device.rs`) is built for the emulator's ABI
//! (cargo-ndk), pushed to /data/local/tmp and run there with `KOMPOZ_AUDIO_REQUIRED=1` (no output opening is a
//! failure, not a skip) and `KOMPOZ_AUDIO_AUDIBLE=1` (its tone loud); its music stream's volume set to the most
//! first. The test passes only if AAudio opened a stream and its data callback took the track's frames at the
//! device's pace: the playback head (the frames the callback pulled) reaches the 600 ms written no faster than real
//! time, an underrun is counted as it runs dry, pause holds the head, flush clears it, stop plays out.
//!
//! With `--wav`: the emulator's sound card written to that file on the host (the emulator started with
//! `QEMU_AUDIO_DRV=wav QEMU_WAV_PATH=<file>` and without `-noaudio`: CI's audio-check step), and what the run added
//! to it read back — the test's 440 Hz tone must be there, for at least 300 ms of its 400, loud and clean: the sound
//! went through AAudio, the audio server's mixer and the emulator's sound card out of the device. It refuses a device
//! that isn't an emulator (the tone is loud).

use super::{MIN_SDK, Options, adb, adb_output, sdk};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Where the test runs on the device.
const DEVICE_DIR: &str = "/data/local/tmp/kompozr-audio";

/// The test's tone (tests/audio_device.rs): 440 Hz, two chunks of 200 ms.
const TONE_HZ: f64 = 440.0;
/// How much of the tone's 400 ms must be found in the capture.
const TONE_FOUND_MS: u32 = 300;

pub(super) fn run(workspace: &Path, o: &Options, wav: Option<&Path>) -> Result<(), String> {
    if !super::is_emulator(o) {
        return Err("android audio-check plays a loud tone: an emulator only (--serial emulator-<port>)".into());
    }
    super::ci::boot(o)?;
    let abi = shell(o, "getprop ro.product.cpu.abi")?.trim().to_string();
    let program = build(workspace, &abi)?;
    adb(o, &["shell", "rm", "-rf", DEVICE_DIR])?;
    adb(o, &["shell", "mkdir", "-p", DEVICE_DIR])?;
    adb(o, &["push", &program.to_string_lossy(), &format!("{DEVICE_DIR}/audio_device")])?;
    // (the music stream — the track's usage, media — at its most: what the capture is to hear. Raised by the volume
    // key, as a user would: `cmd media_session volume --set` says it set it and leaves it as it was on the API 36
    // emulator)
    for _ in 0..4 {
        let volume = shell(o, "cmd media_session volume --stream 3 --get")?;
        let (now, most) = volume_range(&volume).ok_or(format!("the music stream's volume: {volume:?}"))?;
        if now >= most {
            break;
        }
        let keys = vec!["input keyevent KEYCODE_VOLUME_UP"; (most - now) as usize];
        shell(o, &keys.join("; "))?;
        std::thread::sleep(Duration::from_millis(500));
    }
    let volume = shell(o, "cmd media_session volume --stream 3 --get")?;
    match volume_range(&volume) {
        Some((now, most)) if now >= most => println!("audio-check: the music stream's volume {now} of {most}"),
        _ => return Err(format!("the music stream's volume isn't at its most: {volume:?}")),
    }
    let before = match wav {
        Some(wav) => {
            std::fs::metadata(wav).map_err(|e| format!("{}: {e} (the emulator's capture)", wav.display()))?.len()
        }
        None => 0,
    };
    adb(o, &["logcat", "-c"])?;
    let run = format!(
        "cd {DEVICE_DIR} && HOME={DEVICE_DIR} KOMPOZ_AUDIO_REQUIRED=1 KOMPOZ_AUDIO_AUDIBLE=1 ./audio_device 2>&1; \
         echo exit=$?"
    );
    let output = String::from_utf8_lossy(&adb_output(o, &["shell", &run], None)?).into_owned();
    print!("{output}");
    if let Some(out) = &o.out {
        let _ = std::fs::create_dir_all(out);
        let _ = std::fs::write(out.join("audio-check.txt"), &output);
        let log = adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default();
        let _ = std::fs::write(out.join("logcat-audio.txt"), log);
    }
    let _ = adb(o, &["shell", "rm", "-rf", DEVICE_DIR]);
    if !output.contains("exit=0") || !output.contains("the real output played") {
        return Err("kompoz-audio's real-output test failed on the emulator (its output above)".into());
    }
    if let Some(wav) = wav {
        // (what the sound card had of the run's end reaches the file)
        std::thread::sleep(Duration::from_secs(1));
        let bytes = std::fs::read(wav).map_err(|e| format!("{}: {e}", wav.display()))?;
        let capture = Capture::parse(&bytes, before as usize)?;
        let found = capture.tone_ms(TONE_HZ);
        println!(
            "audio-check: the capture ({} Hz, {} channels, {} ms of this run's): the 440 Hz tone for {found} ms",
            capture.rate,
            capture.channels,
            capture.samples.len() as u64 * 1000 / u64::from(capture.rate.max(1))
        );
        if found < TONE_FOUND_MS {
            return Err(format!(
                "the emulator's sound card didn't play the test's tone: {found} ms of 440 Hz found in {}, \
                 {TONE_FOUND_MS} wanted",
                wav.display()
            ));
        }
    }
    println!("audio-check: passed");
    Ok(())
}

/// `command` run by the device's shell, its output.
fn shell(o: &Options, command: &str) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&adb_output(o, &["shell", command], None)?).into_owned())
}

/// A stream's volume and the most it goes to, from `cmd media_session volume --get`'s "volume is 5 in range [0..25]".
fn volume_range(answer: &str) -> Option<(u32, u32)> {
    let (before, range) = answer.split_once(" in range [")?;
    let now = before.rsplit(' ').next()?.trim().parse().ok()?;
    let (_, most) = range.split_once("..")?;
    Some((now, most.split(']').next()?.trim().parse().ok()?))
}

/// kompoz-audio's real-output test built for `abi` (cargo-ndk, the app's minSdk): its program.
fn build(workspace: &Path, abi: &str) -> Result<PathBuf, String> {
    let ndk = sdk().join("ndk/29.0.14206865");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let triple = match abi {
        "arm64-v8a" => "aarch64-linux-android",
        "x86_64" => "x86_64-linux-android",
        other => return Err(format!("android audio-check: no Rust target for the ABI {other}")),
    };
    let status = Command::new(cargo)
        .current_dir(workspace)
        .env("ANDROID_NDK_HOME", &ndk)
        .args(["ndk", "-t", abi, "--platform", MIN_SDK, "test", "-p", "kompoz-audio", "--test", "audio_device"])
        .arg("--no-run")
        .status()
        .map_err(|e| format!("cargo ndk: {e}"))?;
    if !status.success() {
        return Err(format!("cargo ndk: {status}"));
    }
    // (cargo-ndk passes none of cargo's messages on: the test's program is the newest of its name, where cargo
    // keeps a test's program — its build directory, the target directory unless configured otherwise)
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| workspace.join("target"));
    let build_dir = std::env::var_os("CARGO_BUILD_BUILD_DIR").map(PathBuf::from).unwrap_or(target);
    let debug = build_dir.join(triple).join("debug");
    let programs = program_dirs(&debug, "kompoz-audio").into_iter().flat_map(|dir| {
        std::fs::read_dir(dir).into_iter().flatten().filter_map(|e| {
            let e = e.ok()?;
            let modified = e.metadata().ok()?.modified().ok()?;
            Some((e.file_name().to_string_lossy().into_owned(), modified, e.path()))
        })
    });
    test_program(programs).ok_or(format!("cargo ndk built no audio_device test program in {}", debug.display()))
}

/// The folders of a profile's build folder (`debug`) where cargo puts `package`'s test programs: `deps` (the layout
/// of cargo before its build directory's new one), and each `build/<package>/<hash>/out` (the new layout's: a unit's
/// own folder, its program not copied to `deps`).
fn program_dirs(debug: &Path, package: &str) -> Vec<PathBuf> {
    let mut dirs = vec![debug.join("deps")];
    if let Ok(units) = std::fs::read_dir(debug.join("build").join(package)) {
        dirs.extend(units.filter_map(|u| u.ok()).map(|u| u.path().join("out")).filter(|d| d.is_dir()));
    }
    dirs
}

/// The `audio_device` test's program among a deps folder's files (name, when written, path): the newest
/// `audio_device-<hash>` without an extension (not its `.d`).
fn test_program(files: impl Iterator<Item = (String, std::time::SystemTime, PathBuf)>) -> Option<PathBuf> {
    files
        .filter(|(name, _, _)| name.strip_prefix("audio_device-").is_some_and(|h| !h.is_empty() && !h.contains('.')))
        .max_by_key(|(_, modified, _)| *modified)
        .map(|(_, _, path)| path)
}

/// A capture of the emulator's sound card (QEMU's WAV driver: 16-bit PCM), the frames written after a point, mixed to
/// one channel, as -1..1.
struct Capture {
    rate: u32,
    channels: u16,
    samples: Vec<f32>,
}

impl Capture {
    /// The capture in `wav`'s bytes from byte `from` on (the file's size before the run; its header's lengths are
    /// written only as the emulator ends, so the data runs to the file's end).
    fn parse(wav: &[u8], from: usize) -> Result<Capture, String> {
        if wav.len() < 12 || &wav[..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
            return Err("the capture isn't a WAV file".into());
        }
        let (mut at, mut format, mut data) = (12, None, None);
        while at + 8 <= wav.len() {
            let id = &wav[at..at + 4];
            let len = u32::from_le_bytes(wav[at + 4..at + 8].try_into().unwrap()) as usize;
            if id == b"fmt " && at + 24 <= wav.len() {
                let u16_at = |i: usize| u16::from_le_bytes([wav[at + 8 + i], wav[at + 9 + i]]);
                let rate = u32::from_le_bytes(wav[at + 12..at + 16].try_into().unwrap());
                format = Some((u16_at(0), u16_at(2), rate, u16_at(14)));
            }
            if id == b"data" {
                data = Some(at + 8);
                break;
            }
            at += 8 + len + (len & 1);
        }
        let (kind, channels, rate, bits) = format.ok_or("the capture has no format")?;
        let data = data.ok_or("the capture has no data")?;
        if kind != 1 || bits != 16 || channels == 0 || rate == 0 {
            return Err(format!("the capture is format {kind}, {bits} bits, {channels} channels: not 16-bit PCM"));
        }
        let frame = 2 * usize::from(channels);
        let start = data + from.saturating_sub(data).div_ceil(frame) * frame;
        let samples = wav
            .get(start..)
            .unwrap_or_default()
            .chunks_exact(frame)
            .map(|f| {
                let sum: i32 = f.as_chunks::<2>().0.iter().map(|&s| i32::from(i16::from_le_bytes(s))).sum();
                sum as f32 / f32::from(channels) / 32768.0
            })
            .collect();
        Ok(Capture { rate, channels, samples })
    }

    /// How long, in ms, a tone of `hz` lasts: the longest stretch of 10 ms windows that are the tone — loud (above
    /// -30 dBFS) and nearly all of it (Goertzel's power at `hz` at least 80 % of the window's) —, with gaps of at most
    /// 30 ms between them and at least 80 % of its windows the tone. (The emulator's capture has a glitch now and then:
    /// a window where its sound card's buffer skipped, the tone cut and joined.)
    fn tone_ms(&self, hz: f64) -> u32 {
        let window = (self.rate / 100).max(1) as usize;
        let coefficient = 2.0 * (std::f64::consts::TAU * hz / f64::from(self.rate)).cos();
        let tone: Vec<bool> = self
            .samples
            .chunks_exact(window)
            .map(|w| {
                let energy: f64 = w.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
                let rms = (energy / window as f64).sqrt();
                let (mut s1, mut s2) = (0.0f64, 0.0f64);
                for &x in w {
                    let s0 = f64::from(x) + coefficient * s1 - s2;
                    s2 = s1;
                    s1 = s0;
                }
                // (a pure tone's power at its frequency, times 2/N, is its energy: the share of the window's)
                let power = (s1 * s1 + s2 * s2 - coefficient * s1 * s2) * 2.0 / window as f64;
                rms > 0.03 && power >= 0.8 * energy
            })
            .collect();
        let mut best = 0;
        let mut i = 0;
        while i < tone.len() {
            if !tone[i] {
                i += 1;
                continue;
            }
            // (a stretch from window i: on while the next tone window is at most 3 away)
            let (start, mut last, mut count) = (i, i, 1);
            let mut j = i + 1;
            while j < tone.len() && j - last <= 4 {
                if tone[j] {
                    last = j;
                    count += 1;
                }
                j += 1;
            }
            let length = last - start + 1;
            if count * 5 >= length * 4 {
                best = best.max(length as u32 * 10);
            }
            i = last + 1;
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::{Capture, program_dirs, test_program, volume_range};
    use std::path::PathBuf;

    /// A WAV of QEMU's driver (16-bit stereo; its lengths not written yet) of `samples` (mono, both channels).
    fn wav(rate: u32, samples: &[f32]) -> Vec<u8> {
        let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
        w.extend(rate.to_le_bytes());
        w.extend((rate * 4).to_le_bytes());
        w.extend([4, 0, 16, 0]);
        w.extend(b"data\0\0\0\0");
        for &s in samples {
            let v = ((s * 32767.0) as i16).to_le_bytes();
            w.extend(v);
            w.extend(v);
        }
        w
    }

    fn tone(rate: u32, hz: f32, level: f32, ms: u32) -> Vec<f32> {
        (0..rate * ms / 1000).map(|i| (i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin() * level).collect()
    }

    #[test]
    fn the_tone_is_found_in_the_capture_after_the_runs_start() {
        let rate = 48_000;
        let mut samples = vec![0.0; rate as usize / 2];
        samples.extend(tone(rate, 440.0, 0.5, 400));
        samples.extend(vec![0.0; rate as usize / 5]);
        let file = wav(rate, &samples);
        let capture = Capture::parse(&file, 0).unwrap();
        assert_eq!((capture.rate, capture.channels), (rate, 2));
        assert!((380..=400).contains(&capture.tone_ms(440.0)), "{}", capture.tone_ms(440.0));
        // (glitches — 10 ms of the tone skipped, twice — don't break it; two tones apart aren't added up)
        let mut glitched = tone(rate, 440.0, 0.5, 400);
        glitched.drain(4_800..5_280);
        glitched.drain(12_000..12_480);
        let at = |s: &[f32]| Capture::parse(&wav(rate, s), 0).unwrap().tone_ms(440.0);
        assert!(at(&glitched) >= 360, "{}", at(&glitched));
        let mut apart = tone(rate, 440.0, 0.5, 200);
        apart.extend(vec![0.0; rate as usize / 10]);
        apart.extend(tone(rate, 440.0, 0.5, 200));
        assert!((190..=200).contains(&at(&apart)), "{}", at(&apart));
        // (another frequency, or the tone too quiet, or before the run: not found)
        assert_eq!(capture.tone_ms(1000.0), 0);
        let quiet = Capture::parse(&wav(rate, &tone(rate, 440.0, 0.001, 400)), 0).unwrap();
        assert_eq!(quiet.tone_ms(440.0), 0);
        let after = Capture::parse(&file, file.len() - 4 * rate as usize / 10).unwrap();
        assert_eq!(after.tone_ms(440.0), 0);
        // (44.1 kHz too, and noise isn't a tone)
        let other = Capture::parse(&wav(44_100, &tone(44_100, 440.0, 0.3, 400)), 0).unwrap();
        assert!(other.tone_ms(440.0) >= 360);
        let mut x = 1u32;
        let noise: Vec<f32> = (0..48_000)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (x >> 16) as f32 / 32768.0 - 1.0
            })
            .collect();
        assert_eq!(Capture::parse(&wav(rate, &noise), 0).unwrap().tone_ms(440.0), 0);
        assert!(Capture::parse(b"RIFF\0\0\0\0WAVE", 0).is_err());
        assert!(Capture::parse(b"not a wav", 0).is_err());
    }

    #[test]
    fn the_volumes_range_and_the_test_program_are_read() {
        assert_eq!(volume_range("[V] Connecting to AudioService\n[V] volume is 5 in range [0..25]\n"), Some((5, 25)));
        assert_eq!(volume_range("no such stream"), None);
        let at = |s: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(s);
        let file = |name: &str, s: u64| (name.to_string(), at(s), PathBuf::from(format!("/deps/{name}")));
        let files = vec![
            file("audio_device-1a2b", 10),
            file("audio_device-3c4d", 20),
            file("audio_device-3c4d.d", 30),
            file("audio_track-5e6f", 40),
        ];
        assert_eq!(test_program(files.into_iter()), Some(PathBuf::from("/deps/audio_device-3c4d")));
        assert_eq!(test_program(vec![file("libkompoz_audio-1.rlib", 1)].into_iter()), None);
    }

    /// Cargo's two layouts of a build folder: a test's program in `deps`, or in its unit's own `out` folder (the new
    /// layout's `build/<package>/<hash>/out`, what CI's cargo makes).
    #[test]
    fn test_programs_are_looked_for_in_both_layouts() {
        let debug = std::env::temp_dir().join(format!("kompoz-xtask-program-dirs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&debug);
        let unit = debug.join("build/kompoz-audio/0123abcd/out");
        std::fs::create_dir_all(&unit).unwrap();
        std::fs::create_dir_all(debug.join("build/kompoz-audio/4567ef01")).unwrap(); // (a unit without one)
        std::fs::create_dir_all(debug.join("build/kompoz-other/89ab/out")).unwrap();
        assert_eq!(program_dirs(&debug, "kompoz-audio"), [debug.join("deps"), unit]);
        let _ = std::fs::remove_dir_all(&debug);
        assert_eq!(program_dirs(&debug, "kompoz-audio"), [debug.join("deps")]);
    }
}
