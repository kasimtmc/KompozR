//! Conformance with streams ffmpeg's own FLAC encoder makes (another encoder than libFLAC, with other choices of
//! LPC, partitions and stereo modes), decoded bit-exactly as `flac -d` decodes them (and as the source was).

mod common;

use common::{Kind, check, ffmpeg_stream, signal};

fn conformance(name: &str, kind: Kind, channels: usize, bits: u32, rate: u32, n: usize, args: &[&str]) {
    let src = signal(kind, channels, bits, n, name.len() as u64 + 100);
    let args: Vec<&str> = ["-c:a", "flac"].iter().chain(args).copied().collect();
    let Some(path) = ffmpeg_stream(&format!("ffmpeg-{name}.flac"), &src, channels, bits, rate, &args) else { return };
    check(&path, &src, channels, bits);
}

#[test]
fn compression_levels() {
    for level in 0..=12 {
        let l = level.to_string();
        conformance(&format!("level{level}"), Kind::Mixed, 2, 16, 44100, 30000, &["-compression_level", &l]);
        conformance(&format!("level{level}-24"), Kind::Mixed, 2, 24, 96000, 15000, &["-compression_level", &l]);
    }
}

#[test]
fn lpc_types() {
    for t in ["none", "fixed", "levinson", "cholesky"] {
        conformance(&format!("lpc-{t}"), Kind::Mixed, 2, 16, 44100, 20000, &["-lpc_type", t]);
    }
    conformance(
        "lpc-32",
        Kind::Music,
        2,
        16,
        44100,
        20000,
        &["-compression_level", "12", "-max_prediction_order", "32", "-lpc_coeff_precision", "15", "-lpc_passes", "4"],
    );
    conformance(
        "lpc-search",
        Kind::Mixed,
        1,
        24,
        48000,
        20000,
        &["-prediction_order_method", "search", "-exact_rice_parameters", "1", "-multi_dim_quant", "1"],
    );
    conformance("lpc-prec-1", Kind::Music, 2, 16, 44100, 20000, &["-lpc_coeff_precision", "1"]);
    conformance(
        "partitions-8",
        Kind::Music,
        2,
        16,
        44100,
        20000,
        &["-min_partition_order", "8", "-max_partition_order", "8"],
    );
}

#[test]
fn stereo_modes() {
    for mode in ["indep", "left_side", "right_side", "mid_side"] {
        conformance(&format!("ch-{mode}"), Kind::Mixed, 2, 16, 44100, 20000, &["-ch_mode", mode]);
        conformance(&format!("ch-{mode}-24"), Kind::Mixed, 2, 24, 44100, 10000, &["-ch_mode", mode]);
    }
}

#[test]
fn channels_bits_and_rates() {
    for ch in 1..=8 {
        conformance(&format!("ch{ch}"), Kind::Mixed, ch, 16, 48000, 8000, &[]);
    }
    for (bits, rate) in [(16, 8000), (24, 192000), (16, 22050), (24, 7350), (16, 384000)] {
        conformance(&format!("bits{bits}-rate{rate}"), Kind::Mixed, 2, bits, rate, 10000, &[]);
    }
    conformance("silence", Kind::Silence, 2, 16, 44100, 10000, &[]);
    conformance("noise", Kind::Noise, 2, 16, 44100, 10000, &[]);
    conformance("wasted", Kind::Wasted(4), 2, 16, 44100, 10000, &[]);
    conformance("block-576", Kind::Mixed, 2, 16, 44100, 10000, &["-frame_size", "576"]);
    conformance("block-16", Kind::Mixed, 2, 16, 44100, 3000, &["-frame_size", "16"]);
    conformance("block-65535", Kind::Mixed, 2, 16, 44100, 70000, &["-frame_size", "65535"]);
}

#[test]
fn bits_32() {
    conformance("bits32", Kind::Mixed, 2, 32, 48000, 10000, &["-strict", "experimental"]);
    conformance("bits32-noise", Kind::Noise, 2, 32, 48000, 10000, &["-strict", "experimental"]);
}
