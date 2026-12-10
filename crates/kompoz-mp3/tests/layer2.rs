//! Layer II conformance: streams ffmpeg's and TwoLAME's encoders make at every rate and bitrate (every allocation
//! table), in every channel mode (joint stereo's every bound), with CRCs, VBR and free format, decoded with full
//! accuracy (ISO/IEC 11172-4) against mpg123's decode.

mod common;

use common::{check, decode, ffmpeg_stream, snr_against_source, source, twolame_stream, wav_samples};

const MPEG1_KBPS: [u32; 14] = [32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384];
const LSF_KBPS: [u32; 14] = [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

fn ffmpeg(name: &str, rate: u32, channels: u32, kbps: u32) {
    let bitrate = format!("{kbps}k");
    if let Some(path) = ffmpeg_stream(name, ("music", rate, channels, 1.0), &["-c:a", "mp2", "-b:a", &bitrate]) {
        check(&path);
    }
}

fn twolame(name: &str, src: (&str, u32, u32, f32), args: &[&str]) {
    if let Some(path) = twolame_stream(name, src, args) {
        check(&path);
    }
}

#[test]
fn ffmpeg_mpeg1_stereo_every_rate_and_bitrate() {
    for rate in [44100, 48000, 32000] {
        for kbps in MPEG1_KBPS.into_iter().filter(|&k| k >= 64) {
            ffmpeg(&format!("mp2-{rate}-{kbps}-s"), rate, 2, kbps);
        }
    }
}

#[test]
fn ffmpeg_mpeg1_mono_every_rate_and_bitrate() {
    for rate in [44100, 48000, 32000] {
        for kbps in MPEG1_KBPS.into_iter().filter(|&k| k <= 192) {
            ffmpeg(&format!("mp2-{rate}-{kbps}-m"), rate, 1, kbps);
        }
    }
}

#[test]
fn ffmpeg_lsf_every_rate_and_bitrate() {
    for rate in [22050, 24000, 16000] {
        for kbps in LSF_KBPS {
            ffmpeg(&format!("mp2-{rate}-{kbps}-s"), rate, 2, kbps);
        }
        ffmpeg(&format!("mp2-{rate}-64-m"), rate, 1, 64);
    }
}

#[test]
fn twolame_joint_stereo() {
    // Low bitrates move the bound down (more subbands coded jointly).
    for kbps in ["64", "96", "128", "192", "256"] {
        twolame(&format!("twolame-j{kbps}"), ("music", 44100, 2, 1.0), &["-m", "j", "-b", kbps]);
    }
    twolame("twolame-j-48k", ("music", 48000, 2, 1.0), &["-m", "j", "-b", "112"]);
    twolame("twolame-j-lsf", ("music", 22050, 2, 1.0), &["-m", "j", "-b", "48"]);
}

#[test]
fn twolame_modes() {
    twolame("twolame-dual", ("music", 44100, 2, 1.0), &["-m", "d", "-b", "192"]);
    twolame("twolame-mono", ("music", 44100, 1, 1.0), &["-m", "m", "-b", "96"]);
    twolame("twolame-stereo-32k", ("music", 32000, 2, 1.0), &["-m", "s", "-b", "64"]);
}

#[test]
fn twolame_crc_vbr_free_format() {
    twolame("twolame-crc", ("music", 44100, 2, 1.0), &["-m", "j", "-b", "160", "-p"]);
    twolame("twolame-crc-lsf", ("music", 24000, 1, 1.0), &["-m", "m", "-b", "32", "-p"]);
    twolame("twolame-vbr", ("clicks", 44100, 2, 1.0), &["-m", "j", "-v", "-V", "5"]);
    // Free format at 48 kHz (allocation table A, which mpg123 picks for every free-format stream).
    twolame("twolame-free-48k", ("music", 48000, 2, 1.0), &["-m", "s", "--freeformat", "-b", "200"]);
    twolame("twolame-free-48k-joint", ("music", 48000, 2, 1.0), &["-m", "j", "--freeformat", "-b", "144"]);
    twolame("twolame-padding", ("music", 44100, 2, 1.0), &["-m", "s", "-b", "128", "-d"]);
}

/// Free format at 44.1 and 32 kHz: the standard's allocation table B (30 subbands) whatever the bitrate, where
/// mpg123 decodes with table A (27) and its output is noise. Ours is checked against the source signal instead.
/// (TwoLAME doesn't pad free-format frames, so the bitrates make whole-byte frames: 147 and 196 kbit/s at
/// 44.1 kHz, 480 and 640 bytes; 160 kbit/s at 32 kHz, 720 bytes.)
#[test]
fn twolame_free_format_table_b() {
    for (name, rate, args) in [
        ("twolame-free-b", 44100, ["-m", "s", "--freeformat", "-b", "196"]),
        ("twolame-free-b-joint", 44100, ["-m", "j", "--freeformat", "-b", "147"]),
        ("twolame-free-b-32k", 32000, ["-m", "s", "--freeformat", "-b", "160"]),
    ] {
        let Some(path) = twolame_stream(name, ("music", rate, 2, 1.0), &args) else {
            return;
        };
        let (ours, channels) = decode(&std::fs::read(&path).unwrap());
        let snr = snr_against_source(&ours, &wav_samples(&source("music", rate, 2, 1.0)), channels);
        eprintln!("{name}: SNR against the source {snr:.1} dB");
        assert!(snr > 15.0, "{name}: free format decodes to noise: SNR {snr:.1} dB");
    }
}
