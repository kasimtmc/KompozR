//! Conformance with libFLAC: streams the installed `flac` encodes with many settings, decoded bit-exactly as
//! `flac -d` decodes them (and as the source was), STREAMINFO's MD5 matching.

mod common;

use common::{Kind, check, flac_stream, signal};

/// Encodes `kind` with `flac <args>` and checks our decode.
fn conformance(name: &str, kind: Kind, channels: usize, bits: u32, rate: u32, n: usize, args: &[&str]) {
    let src = signal(kind, channels, bits, n, name.len() as u64);
    let Some(path) = flac_stream(&format!("{name}.flac"), &src, channels, bits, rate, args) else { return };
    check(&path, &src, channels, bits);
}

#[test]
fn presets() {
    for level in 0..=8 {
        let arg = format!("-{level}");
        conformance(&format!("preset{level}"), Kind::Mixed, 2, 16, 44100, 30000, &[&arg]);
    }
}

#[test]
fn presets_24_bit() {
    for level in [0, 5, 8] {
        let arg = format!("-{level}");
        conformance(&format!("preset{level}-24"), Kind::Mixed, 2, 24, 96000, 20000, &[&arg]);
    }
}

#[test]
fn lpc_order_32_high_precision() {
    conformance("lpc32", Kind::Music, 2, 16, 44100, 30000, &["-l", "32", "-q", "15", "-e", "-p"]);
    conformance("lpc32-24", Kind::Music, 1, 24, 48000, 20000, &["-l", "32", "-q", "15", "-b", "8192"]);
    conformance("lpc32-q5", Kind::Mixed, 2, 16, 44100, 20000, &["-l", "32", "-q", "5"]);
    conformance("lpc12-exhaustive", Kind::Mixed, 2, 16, 44100, 20000, &["-8", "-e", "-p", "-r", "0,15"]);
}

#[test]
fn block_sizes() {
    for b in [16, 17, 100, 192, 255, 256, 576, 1000, 1152, 4095, 4608, 16384, 32768, 65535] {
        let arg = b.to_string();
        let n = (b * 3 + 123).max(2000);
        conformance(&format!("block{b}"), Kind::Mixed, 2, 16, 44100, n, &["-b", &arg]);
    }
}

#[test]
fn channels_1_to_8() {
    for ch in 1..=8 {
        conformance(&format!("ch{ch}"), Kind::Mixed, ch, 16, 48000, 12000, &["-5"]);
        conformance(&format!("ch{ch}-24"), Kind::Music, ch, 24, 48000, 6000, &["-8"]);
    }
}

#[test]
fn bits_per_sample() {
    for bits in [4, 8, 12, 16, 20, 24, 32] {
        for (name, kind) in [("music", Kind::Mixed), ("noise", Kind::Noise)] {
            conformance(&format!("bits{bits}-{name}"), kind, 2, bits, 44100, 12000, &["-8"]);
            conformance(&format!("bits{bits}-{name}-0"), kind, 1, bits, 44100, 8000, &["-0"]);
        }
    }
}

#[test]
fn sample_rates() {
    // The header codes some rates itself, others in 8 or 16 bits (kHz, Hz or tens of Hz); others only STREAMINFO
    // can say.
    for rate in [
        1, 7, 1000, 7350, 8000, 11025, 16000, 22050, 24000, 32000, 44100, 48000, 50000, 88200, 96000, 176400, 192000,
        255000, 384000, 655350, 705600, 65535, 65536, 655340,
    ] {
        conformance(&format!("rate{rate}"), Kind::Music, 2, 16, rate, 5000, &["-5"]);
    }
}

#[test]
fn silence_and_noise() {
    conformance("silence", Kind::Silence, 2, 16, 44100, 20000, &["-8"]);
    conformance("silence-24", Kind::Silence, 6, 24, 48000, 10000, &["-5"]);
    conformance("noise", Kind::Noise, 2, 16, 44100, 20000, &["-8"]);
    conformance("noise-0", Kind::Noise, 2, 16, 44100, 20000, &["-0"]);
    conformance("noise-32", Kind::Noise, 2, 32, 44100, 10000, &["-5"]);
    // VERBATIM forced: no CONSTANT, FIXED or LPC subframes.
    conformance(
        "verbatim",
        Kind::Mixed,
        2,
        16,
        44100,
        20000,
        &["--disable-constant-subframes", "--disable-fixed-subframes", "-l", "0"],
    );
    conformance("fixed-only", Kind::Mixed, 2, 24, 44100, 20000, &["--disable-constant-subframes", "-l", "0"]);
}

#[test]
fn wasted_bits() {
    for w in [1, 4, 8, 15] {
        conformance(&format!("wasted{w}"), Kind::Wasted(w), 2, 16, 44100, 15000, &["-8"]);
    }
    conformance("wasted-24", Kind::Wasted(8), 2, 24, 48000, 15000, &["-5"]);
    conformance("wasted-32", Kind::Wasted(13), 2, 32, 48000, 15000, &["-5"]);
}

#[test]
fn stereo_modes() {
    // -m: adaptive mid/side, -M loose; without: independent.
    conformance("stereo-independent", Kind::Mixed, 2, 16, 44100, 20000, &["-l", "8", "-b", "4096"]);
    conformance("stereo-mid-side", Kind::Mixed, 2, 16, 44100, 20000, &["-l", "8", "-b", "4096", "-m"]);
    conformance("stereo-loose", Kind::Mixed, 2, 16, 44100, 20000, &["-l", "8", "-b", "4096", "-M"]);
    conformance("stereo-32", Kind::Mixed, 2, 32, 44100, 20000, &["-8", "-m"]);
}

#[test]
fn apodizations_and_partitions() {
    conformance("apod", Kind::Mixed, 2, 16, 44100, 20000, &["-A", "tukey(0.5);partial_tukey(2);punchout_tukey(3)"]);
    conformance("rice-order-15", Kind::Music, 2, 16, 44100, 70000, &["-b", "65535", "-r", "15", "-l", "12"]);
    conformance("rice-order-0", Kind::Music, 2, 16, 44100, 20000, &["-r", "0"]);
}
