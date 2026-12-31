//! What ffmpeg's encoder doesn't write, made by the tests' own encoder: 20 and 32 bits, escape elements of every
//! depth, shifted-out bytes, mid-side weights, the first-order predictor and mode 15, DSE and FIL elements, partial
//! frames. Decoded as the source was, and (where ffmpeg is installed) as ffmpeg decodes the same packets in a CAF.

mod common;

use common::encoder::{Frame, PLAIN, Prediction, config, encode};
use common::{Kind, decode_all, dir, ffmpeg, ffmpeg_decode, signal, write_caf};
use kompoz_alac::AlacConfig;

/// `src` encoded with `choose` decoded as it was, and by ffmpeg the same (`ffmpeg_too`). Where ffmpeg's decoder
/// differs from the format, as Apple's decoder (and encoder) have it, its check is left out: ffmpeg decodes no DSE
/// or FIL element, no 32-bit pair escaped (it takes the pair's channels as 33 bits wide), reads a negative mid-side
/// weight (`mixRes`, a signed byte) as unsigned, and takes a run's parameter at a Rice history of 0 as 7 where
/// Apple's takes 8 (a history factor of 0 keeps the history there), and adds a prediction's rounding in 64 bits
/// where Apple's 32-bit sum wraps.
fn round_trip(name: &str, config: &AlacConfig, src: &[i32], choose: impl Fn(usize) -> Frame, ffmpeg_too: bool) {
    let packets = encode(config, src, choose);
    let (_, ours) = decode_all(&config.to_bytes(), &packets);
    let ch = usize::from(config.channels);
    if let Some(i) = (0..src.len()).find(|&i| ours.get(i) != Some(&src[i])) {
        panic!("{name}: sample {i} (channel {}) is {:?}, the source's {}", i % ch, ours.get(i), src[i]);
    }
    assert_eq!(ours.len(), src.len(), "{name}");
    if !ffmpeg_too {
        return;
    }
    if !ffmpeg() {
        eprintln!("ffmpeg isn't installed: {name}'s check against it skipped");
        return;
    }
    let path = dir().join(format!("crafted-{name}.caf"));
    write_caf(&path, config, &packets, (src.len() / ch) as u64);
    let theirs = ffmpeg_decode(&path);
    let bits = u32::from(config.bit_depth);
    assert_eq!(theirs.len(), src.len(), "{name}: ffmpeg's length");
    for (i, (&t, &s)) in theirs.iter().zip(src).enumerate() {
        assert_eq!(t, ((s as u32) << (32 - bits)) as i32, "{name}: sample {i}, ffmpeg's");
    }
}

#[test]
fn every_depth_compressed_and_escaped() {
    for bits in [16u8, 20, 24, 32] {
        for channels in [1u8, 2] {
            let c = config(bits, channels, 4096, 48000);
            let src = signal(Kind::Mixed, usize::from(channels), u32::from(bits), 20000, u64::from(bits));
            // (32 bits are coded with two bytes shifted out: a channel is at most 32 bits wide)
            let shift = if bits == 32 { 2 } else { 0 };
            round_trip(&format!("plain-{bits}-{channels}"), &c, &src, |_| Frame { shift, ..PLAIN }, true);
            let ffmpeg_too = !(bits == 32 && channels == 2);
            round_trip(&format!("escape-{bits}-{channels}"), &c, &src, |_| Frame { escape: true, ..PLAIN }, ffmpeg_too);
            round_trip(
                &format!("alternate-{bits}-{channels}"),
                &c,
                &src,
                |i| Frame { escape: i % 2 == 1, shift, ..PLAIN },
                ffmpeg_too,
            );
        }
    }
}

#[test]
fn shifted_bytes_and_mid_side() {
    for (bits, shift) in [(20u8, 1u32), (24, 1), (24, 2), (32, 2)] {
        let c = config(bits, 2, 1000, 96000);
        let src = signal(Kind::Mixed, 2, u32::from(bits), 9000, 3);
        for mix in [(0, 0), (2, 2), (1, 1), (4, -3)] {
            let name = format!("shift{shift}-{bits}-mix{}_{}", mix.0, mix.1);
            round_trip(&name, &c, &src, |_| Frame { shift, mix, ..PLAIN }, mix.1 >= 0);
        }
    }
    let c = config(16, 2, 4096, 44100);
    let src = signal(Kind::Music, 2, 16, 12000, 9);
    round_trip("mix16", &c, &src, |_| Frame { mix: (2, 2), ..PLAIN }, true);
}

#[test]
fn every_predictor() {
    for bits in [16u8, 24] {
        let c = config(bits, 2, 4096, 44100);
        let src = signal(Kind::Mixed, 2, u32::from(bits), 20000, 11);
        for (name, prediction) in [
            ("copy", Prediction::Copy),
            ("first", Prediction::FirstOrder),
            ("mode15", Prediction::Mode15(&[], 9)),
            ("mode15-adaptive", Prediction::Mode15(&[3, -3, 1], 2)),
            ("order1", Prediction::Adaptive(&[1], 1)),
            ("order4", Prediction::Adaptive(&[1200, -400, 100, -20], 9)),
            ("order8", Prediction::Adaptive(&[7, -6, 5, -4, 3, -2, 1, 0], 3)),
            ("order30", Prediction::Adaptive(&[1; 30], 15)),
        ] {
            for pb_factor in [0, 4, 7] {
                let n = format!("{name}-{bits}-pb{pb_factor}");
                // (30 coefficients of 1 on 24-bit extremes take the prediction's sum past 32 bits: Apple's
                // arithmetic wraps it, ffmpeg's adds the rounding in 64 bits)
                let ffmpeg_too = pb_factor > 0 && !(name == "order30" && bits == 24);
                round_trip(&n, &c, &src, |_| Frame { prediction, pb_factor, ..PLAIN }, ffmpeg_too);
            }
        }
    }
}

#[test]
fn partial_frames_and_extra_elements() {
    let c = config(16, 2, 4096, 44100);
    // (a last frame of 1 sample, then of 4095)
    for n in [4097, 8191, 1, 4095] {
        let src = signal(Kind::Music, 2, 16, n, n as u64);
        round_trip(&format!("partial{n}"), &c, &src, |_| PLAIN, true);
    }
    let src = signal(Kind::Mixed, 2, 16, 10000, 5);
    round_trip("extra", &c, &src, |_| Frame { extra_elements: true, ..PLAIN }, false);
    let c = config(24, 1, 333, 44100);
    let src = signal(Kind::Mixed, 1, 24, 10000, 6);
    round_trip("extra-mono", &c, &src, |i| Frame { extra_elements: true, escape: i % 3 == 0, ..PLAIN }, false);
}
