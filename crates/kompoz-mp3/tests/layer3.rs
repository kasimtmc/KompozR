//! Layer III conformance: streams LAME makes at every rate, bitrate, VBR and ABR mode and channel mode (with short
//! blocks, CRCs and in free format), decoded with full accuracy (ISO/IEC 11172-4) against mpg123's decode.

mod common;

use common::{check, lame_stream};

const MUSIC: (&str, u32, u32, f32) = ("music", 44100, 2, 2.0);
const CLICKS: (&str, u32, u32, f32) = ("clicks", 44100, 2, 2.0);

fn conformance(name: &str, src: (&str, u32, u32, f32), args: &[&str]) {
    if let Some(path) = lame_stream(name, src, args) {
        check(&path);
    }
}

#[test]
fn mpeg1_cbr_every_bitrate() {
    for kbps in ["32", "40", "48", "56", "64", "80", "96", "112", "128", "160", "192", "224", "256", "320"] {
        conformance(&format!("cbr{kbps}"), MUSIC, &["-b", kbps, "--resample", "44.1", "-m", "j"]);
    }
}

#[test]
fn mpeg1_rates() {
    conformance("cbr-48k", ("music", 48000, 2, 2.0), &["-b", "192", "-m", "s"]);
    conformance("cbr-32k", ("music", 32000, 2, 2.0), &["-b", "96", "-m", "j"]);
    conformance("cbr-32k-short", ("clicks", 32000, 2, 2.0), &["-b", "128", "-m", "j"]);
    conformance("cbr-48k-short", ("clicks", 48000, 1, 2.0), &["-b", "64", "-m", "m"]);
}

#[test]
fn mpeg2_lsf() {
    for (rate, kbps) in [(16000, "8"), (16000, "32"), (22050, "24"), (22050, "64"), (24000, "48"), (24000, "160")] {
        conformance(&format!("lsf-{rate}-{kbps}"), ("music", rate, 2, 2.0), &["-b", kbps, "-m", "j"]);
    }
    conformance("lsf-22050-mono", ("music", 22050, 1, 2.0), &["-b", "40", "-m", "m"]);
    conformance("lsf-24000-short", ("clicks", 24000, 2, 2.0), &["-b", "96", "-m", "j"]);
    conformance("lsf-16000-stereo", ("music", 16000, 2, 2.0), &["-b", "64", "-m", "s"]);
}

#[test]
fn mpeg25() {
    for (rate, kbps) in [(8000, "8"), (8000, "32"), (11025, "16"), (11025, "64"), (12000, "24"), (12000, "48")] {
        conformance(&format!("mpeg25-{rate}-{kbps}"), ("music", rate, 2, 2.0), &["-b", kbps, "-m", "j"]);
    }
    conformance("mpeg25-8000-short", ("clicks", 8000, 1, 2.0), &["-b", "16", "-m", "m"]);
    conformance("mpeg25-11025-short", ("clicks", 11025, 2, 2.0), &["-b", "32", "-m", "j"]);
}

#[test]
fn vbr_every_quality() {
    for q in 0..=9 {
        conformance(&format!("vbr-v{q}"), MUSIC, &["-V", &q.to_string()]);
    }
}

#[test]
fn abr() {
    conformance("abr128", MUSIC, &["--abr", "128"]);
    conformance("abr64-short", CLICKS, &["--abr", "64"]);
}

#[test]
fn channel_modes() {
    conformance("mode-mono", MUSIC, &["-b", "96", "-m", "m"]);
    conformance("mode-mono-source", ("music", 44100, 1, 2.0), &["-b", "64"]);
    conformance("mode-stereo", MUSIC, &["-b", "160", "-m", "s"]);
    conformance("mode-joint", MUSIC, &["-b", "112", "-m", "j"]);
    conformance("mode-forced-ms", MUSIC, &["-b", "128", "-m", "f"]);
    conformance("mode-dual", MUSIC, &["-b", "192", "-m", "d"]);
}

#[test]
fn short_blocks() {
    conformance("short-128", CLICKS, &["-b", "128", "-m", "j"]);
    conformance("short-320-stereo", CLICKS, &["-b", "320", "-m", "s"]);
    conformance("short-vbr", CLICKS, &["-V", "2"]);
    conformance("short-forced-ms", CLICKS, &["-b", "96", "-m", "f"]);
}

#[test]
fn crc() {
    conformance("crc-128", MUSIC, &["-b", "128", "-p"]);
    conformance("crc-lsf", ("music", 22050, 1, 2.0), &["-b", "32", "-p"]);
    conformance("crc-short", CLICKS, &["-V", "4", "-p"]);
}

#[test]
fn free_format() {
    conformance("free-400", MUSIC, &["--freeformat", "-b", "400"]);
    conformance("free-lsf", ("music", 24000, 2, 2.0), &["--freeformat", "-b", "200"]);
    conformance("free-short", CLICKS, &["--freeformat", "-b", "600"]);
}

#[test]
fn quiet_signal() {
    conformance("quiet", ("quiet", 44100, 2, 2.0), &["-b", "128"]);
}
