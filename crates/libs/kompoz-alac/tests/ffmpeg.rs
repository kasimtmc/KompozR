//! Conformance with the streams ffmpeg's ALAC encoder makes into MP4 (M4A) and CAF: decoded bit-exactly as the
//! source was and as ffmpeg's own decoder decodes them.

mod common;

use common::{Kind, check, ffmpeg_stream, signal};

fn conformance(name: &str, kind: Kind, channels: usize, bits: u32, rate: u32, n: usize, args: &[&str]) {
    let src = signal(kind, channels, bits, n, name.len() as u64 + 7);
    let Some(path) = ffmpeg_stream(name, &src, channels, bits, rate, args) else { return };
    check(&path, &src, channels, bits);
}

#[test]
fn bit_depths_and_containers() {
    for container in ["m4a", "caf"] {
        for bits in [16, 24] {
            for kind in [Kind::Music, Kind::Noise, Kind::Silence, Kind::Mixed] {
                let name = format!("{kind:?}-{bits}.{container}");
                conformance(&name, kind, 2, bits, 44100, 40000, &[]);
            }
        }
    }
}

#[test]
fn channel_layouts() {
    for channels in 1..=8 {
        for bits in [16, 24] {
            let name = format!("ch{channels}-{bits}.m4a");
            conformance(&name, Kind::Mixed, channels, bits, 48000, 20000, &[]);
        }
    }
    conformance("ch6.caf", Kind::Music, 6, 16, 48000, 10000, &[]);
}

#[test]
fn compression_levels_and_orders() {
    for level in 0..=2 {
        let l = level.to_string();
        conformance(&format!("level{level}.m4a"), Kind::Mixed, 2, 16, 44100, 30000, &["-compression_level", &l]);
        conformance(&format!("level{level}-24.m4a"), Kind::Mixed, 2, 24, 96000, 20000, &["-compression_level", &l]);
    }
    for (min, max) in [(1, 1), (2, 4), (8, 8), (16, 16), (30, 30), (1, 30)] {
        let (a, b) = (min.to_string(), max.to_string());
        conformance(
            &format!("order{min}-{max}.m4a"),
            Kind::Music,
            2,
            16,
            44100,
            20000,
            &["-min_prediction_order", &a, "-max_prediction_order", &b],
        );
    }
}

#[test]
fn frame_sizes_and_rates() {
    for size in [16, 100, 1024, 4095, 4096, 8192, 16384] {
        let s = size.to_string();
        conformance(&format!("frame{size}.m4a"), Kind::Mixed, 2, 16, 44100, 33333, &["-frame_size", &s]);
    }
    for rate in [8000, 11025, 22050, 32000, 48000, 88200, 96000, 176400, 192000, 352800, 384000] {
        conformance(&format!("rate{rate}.m4a"), Kind::Music, 2, 24, rate, rate as usize / 10 + 17, &[]);
    }
}
