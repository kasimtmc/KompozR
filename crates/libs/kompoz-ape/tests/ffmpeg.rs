//! Files of every version, level, depth and channel count, written by the tests' encoder: ffmpeg's decode of each
//! (its CRC check on) is the source bit for bit — so they are real APE files —, and so is KompozR's.

mod common;

use common::encoder::{Params, encode};
use common::{Kind, decode, ffmpeg, ffmpeg_decode, pcm_bytes, signal};
use kompoz_ape::ApeDecoder;

fn check(name: &str, p: Params, src: &[i32]) {
    let file = encode(&p, src);
    if ffmpeg() {
        match ffmpeg_decode(&format!("{name}.ape"), &file, u32::from(p.bits)) {
            Ok(pcm) => assert!(pcm == pcm_bytes(src, u32::from(p.bits)), "{name}: ffmpeg's decode isn't the source"),
            Err(e) => panic!("{name}: ffmpeg: {e}"),
        }
    }
    let ours = decode(&file);
    assert_eq!(ours.len(), src.len(), "{name}: samples");
    if let Some(i) = ours.iter().zip(src).position(|(a, b)| a != b) {
        panic!("{name}: sample {i} is {} not {}", ours[i], src[i]);
    }
}

/// Every level, 8, 16 and 24 bits, mono and stereo, of the current version (3.99): frames of 9000 sample frames
/// (past the decoder's runs of 4608), and a short last one.
#[test]
fn every_level_depth_and_channel_count_of_399() {
    for level in [1000, 2000, 3000, 4000, 5000] {
        for bits in [8, 16, 24] {
            for channels in [1u16, 2] {
                let src = signal(Kind::Music, usize::from(channels), u32::from(bits), 20_000, u64::from(level + bits));
                check(&format!("v3990-l{level}-{bits}-{channels}"), Params::new(3990, level, bits, channels), &src);
            }
        }
    }
}

/// White noise at full scale (the escape codes), the extremes, silence, both channels the same (pseudo-stereo
/// frames), and frames of each kind in one file.
#[test]
fn hard_signals_and_frames_of_every_kind() {
    for (kind, level) in [
        (Kind::Noise, 1000),
        (Kind::Noise, 4000),
        (Kind::Extremes, 2000),
        (Kind::Extremes, 5000),
        (Kind::Silence, 3000),
        (Kind::Same, 3000),
        (Kind::Mixed, 2000),
        (Kind::Mixed, 5000),
    ] {
        for bits in [8, 16, 24] {
            for channels in [1u16, 2] {
                let src = signal(kind, usize::from(channels), u32::from(bits), 40_000, u64::from(bits) * 7);
                let mut p = Params::new(3990, level, bits, channels);
                p.blocks_per_frame = 10_000;
                check(&format!("{kind:?}-l{level}-{bits}-{channels}"), p, &src);
            }
        }
    }
}

/// Frames of many sizes, and files of one sample and of one frame exactly.
#[test]
fn frame_sizes() {
    for (blocks, frames) in [(1, 1), (1, 5), (4608, 4608), (4609, 9217), (73728, 100_000), (100, 1)] {
        let src = signal(Kind::Music, 2, 16, frames, blocks as u64);
        let mut p = Params::new(3990, 3000, 16, 2);
        p.blocks_per_frame = blocks;
        check(&format!("size-{blocks}-{frames}"), p, &src);
    }
}

/// The versions before 3.99: 3.98 (its descriptor, the new NN adaptation, the older range coding), 3.97 and 3.95
/// (the single header, frames of 294912 sample frames, the old NN adaptation); each with a frame past the first.
#[test]
fn older_versions() {
    for (version, level, bits, channels) in [
        (3980, 1000, 16, 2),
        (3980, 2000, 16, 2),
        (3980, 4000, 24, 2),
        (3980, 5000, 8, 1),
        (3970, 3000, 16, 2),
        (3970, 2000, 8, 2),
        (3960, 4000, 24, 1),
        (3950, 1000, 16, 2),
        (3950, 5000, 16, 1),
    ] {
        let mut p = Params::new(version, level, bits, channels);
        let frames = if version >= 3980 {
            p.blocks_per_frame = 9000;
            25_000
        } else {
            295_000
        };
        let src = signal(Kind::Music, usize::from(channels), u32::from(bits), frames, u64::from(version));
        check(&format!("v{version}-l{level}-{bits}-{channels}"), p, &src);
    }
}

/// The floats are the integers over 2^(bits - 1).
#[test]
fn floats_are_the_integers_scaled() {
    let src = signal(Kind::Music, 2, 24, 5000, 3);
    let file = encode(&Params::new(3990, 2000, 24, 2), &src);
    let (config, _, packets) = common::packets(&file);
    let mut d = ApeDecoder::new(&config).unwrap();
    assert_eq!((d.sample_rate(), d.channels(), d.bits()), (44100, 2, 24));
    let mut out = Vec::new();
    assert_eq!(d.decode(&packets[0], &mut out), Ok(5000));
    for (f, s) in out.iter().zip(&src) {
        assert_eq!(*f, *s as f32 / 8_388_608.0);
    }
}

/// ffmpeg checks the frames' CRC as this decoder does (so its decode of the tests' files proves their CRCs right): a
/// file whose CRC is one bit off is refused by both.
#[test]
fn a_wrong_crc_is_refused_by_both() {
    let src = signal(Kind::Music, 2, 16, 3000, 9);
    let mut file = encode(&Params::new(3990, 2000, 16, 2), &src);
    let (_, _, packets) = common::packets(&file);
    // (the first frame's first word is its CRC, its bytes stored the other way round: its lowest byte first)
    let first = file.len() - (packets[0].len() - 8);
    file[first] ^= 1;
    if ffmpeg() {
        let e = ffmpeg_decode("wrong-crc.ape", &file, 16).expect_err("ffmpeg took a wrong CRC");
        assert!(e.contains("CRC"), "{e}");
    }
    let (config, _, packets) = common::packets(&file);
    let mut d = ApeDecoder::new(&config).unwrap();
    let mut out = Vec::new();
    assert_eq!(d.decode_i32(&packets[0], &mut out), Err(kompoz_ape::Error::Invalid("the frame's CRC doesn't match")));
    assert!(out.is_empty());
}
