//! Damaged and partial input: random, truncated and bit-flipped frames never panic; a decoder reset in the middle
//! of a stream (a seek) decodes silence where the bit reservoir's data is missing and then the stream as it is;
//! a frame whose CRC doesn't match decodes to silence and the frames after it decode as they are.

mod common;

use common::craft::{Layer1, Rng, layer1_stream};
use common::{MAX_LIMIT, RMS_LIMIT, accuracy, ffmpeg_stream, frames, lame_stream, reference, twolame_stream};
use kompoz_mp3::{Error, FrameHeader, Mp3Decoder, VbrInfo};

/// Streams of every layer to damage (those whose tools are installed).
fn streams() -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for path in [
        lame_stream("cbr128", ("music", 44100, 2, 2.0), &["-b", "128", "--resample", "44.1", "-m", "j"]),
        lame_stream("short-vbr", ("clicks", 44100, 2, 2.0), &["-V", "2"]),
        lame_stream("lsf-22050-mono", ("music", 22050, 1, 2.0), &["-b", "40", "-m", "m"]),
        lame_stream("crc-128", ("music", 44100, 2, 2.0), &["-b", "128", "-p"]),
        ffmpeg_stream("mp2-44100-128-s", ("music", 44100, 2, 1.0), &["-c:a", "mp2", "-b:a", "128k"]),
        twolame_stream("twolame-crc", ("music", 44100, 2, 1.0), &["-m", "j", "-b", "160", "-p"]),
    ]
    .into_iter()
    .flatten()
    {
        out.push(std::fs::read(path).unwrap());
    }
    let s = Layer1 { version: 3, rate_index: 0, bitrate_index: 8, mode: 1, mode_extension: 1, crc: true, frames: 20 };
    out.push(layer1_stream(&s, 5));
    out
}

/// Decodes `packet`, which must return (appending exactly what it says, nothing on an error) and not panic.
fn decode_any(decoder: &mut Mp3Decoder, packet: &[u8], out: &mut Vec<f32>) {
    let before = out.len();
    match decoder.decode(packet, out) {
        Ok(n) => {
            assert_eq!(out.len() - before, n * decoder.channels());
            assert!(out[before..].iter().all(|v| v.is_finite()), "a non-finite sample");
        }
        Err(_) => assert_eq!(out.len(), before),
    }
    out.clear();
}

#[test]
fn damaged_frames_never_panic() {
    let mut rng = Rng::new(42);
    let mut out = Vec::new();
    for data in streams() {
        let frames = frames(&data);
        let mut decoder = Mp3Decoder::new();
        for (i, frame) in frames.iter().enumerate() {
            // Each frame whole, then damaged in turn (the decoder carrying its state through all of it).
            decode_any(&mut decoder, frame, &mut out);
            if i % 3 != 0 {
                continue;
            }
            for cut in [1, 3, 4, 5, 6, 10, 20, 36, frame.len() / 2, frame.len() - 1] {
                decode_any(&mut decoder, &frame[..cut.min(frame.len())], &mut out);
            }
            for _ in 0..8 {
                let mut damaged = frame.to_vec();
                for _ in 0..1 + rng.below(12) {
                    let bit = rng.below(damaged.len() as u32 * 8) as usize;
                    damaged[bit / 8] ^= 0x80 >> (bit % 8);
                }
                decode_any(&mut decoder, &damaged, &mut out);
            }
            for _ in 0..4 {
                // A valid header with a random body.
                let mut random = frame.to_vec();
                for b in &mut random[4..] {
                    *b = rng.below(256) as u8;
                }
                decode_any(&mut decoder, &random, &mut out);
                // Random side information only.
                let mut side = frame.to_vec();
                for b in side.iter_mut().skip(4).take(34) {
                    *b = rng.below(256) as u8;
                }
                decode_any(&mut decoder, &side, &mut out);
            }
        }
    }
    // Wholly random packets, some starting with a sync word.
    let mut decoder = Mp3Decoder::new();
    for n in 0..20000 {
        let len = rng.below(3000) as usize;
        let mut packet: Vec<u8> = (0..len).map(|_| rng.below(256) as u8).collect();
        if n % 2 == 0 && len >= 2 {
            packet[0] = 0xff;
            packet[1] |= 0xe0;
        }
        decode_any(&mut decoder, &packet, &mut out);
        let _ = FrameHeader::free_format_len(&packet);
        let _ = VbrInfo::parse(&packet);
    }
}

#[test]
fn short_packets() {
    let mut decoder = Mp3Decoder::new();
    let mut out = Vec::new();
    assert_eq!(decoder.decode(&[], &mut out), Err(Error::Truncated));
    assert_eq!(decoder.decode(&[0xff, 0xfb, 0x90], &mut out), Err(Error::Truncated));
    assert!(matches!(decoder.decode(&[0, 0, 0, 0, 0], &mut out), Err(Error::Invalid(_))));
    // A 417-byte frame's header and a little of it.
    assert_eq!(decoder.decode(&[0xff, 0xfb, 0x90, 0x64, 0, 0, 0], &mut out), Err(Error::Truncated));
    assert!(out.is_empty());
}

/// Decodes `frames` (the Xing/Info frame skipped), resetting before frame `seek`: every frame decodes (the ones
/// whose reservoir data is missing to silence).
fn decode_with_seek(frames: &[&[u8]], seek: usize) -> (Vec<f32>, usize) {
    let mut decoder = Mp3Decoder::new();
    let mut out = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        if i == 0 && VbrInfo::parse(frame).is_some() {
            continue;
        }
        if i == seek {
            decoder.reset();
        }
        decoder.decode(frame, &mut out).unwrap_or_else(|e| panic!("frame {i}: {e}"));
    }
    (out, decoder.channels())
}

#[test]
fn reset_mid_stream() {
    for (name, args) in [
        ("vbr-v2", &["-V", "2"][..]),
        ("short-vbr", &["-V", "2"][..]),
        ("cbr320", &["-b", "320", "--resample", "44.1", "-m", "j"][..]),
    ] {
        let src = if name.starts_with("short") { "clicks" } else { "music" };
        let Some(path) = lame_stream(name, (src, 44100, 2, 2.0), args) else { return };
        let data = std::fs::read(&path).unwrap();
        let frames = frames(&data);
        let reference = reference(&path);
        for seek in [20, 41, 60] {
            let (ours, channels) = decode_with_seek(&frames, seek);
            assert_eq!(ours.len(), reference.len(), "{name}: sample count after a reset");
            // Three frames after the reset (the reservoir, the IMDCT's overlap and the filterbank refilled), the
            // decode is the stream's own.
            let from = (seek - 1 + 3) * 1152 * channels;
            let (rms, max) = accuracy(&ours[from..], &reference[from..]);
            eprintln!("{name}: after a reset at frame {seek}: RMS {rms:.3e}, max {max:.3e}");
            assert!(rms < RMS_LIMIT && max <= MAX_LIMIT, "{name}: after a reset at frame {seek}");
        }
    }
}

#[test]
fn crc_mismatch_is_silence() {
    for (name, path, frame_samples) in [
        ("crc-128", lame_stream("crc-128", ("music", 44100, 2, 2.0), &["-b", "128", "-p"]), 1152),
        ("twolame-crc", twolame_stream("twolame-crc", ("music", 44100, 2, 1.0), &["-m", "j", "-b", "160", "-p"]), 1152),
    ] {
        let Some(path) = path else { return };
        let data = std::fs::read(&path).unwrap();
        let frames = frames(&data);
        let skip = VbrInfo::parse(frames[0]).is_some() as usize;
        let reference = reference(&path);
        let damaged_at = 15;
        let mut decoder = Mp3Decoder::new();
        let mut out = Vec::new();
        for (i, frame) in frames.iter().enumerate().skip(skip) {
            if i == damaged_at {
                // A bit of the CRC word itself: the frame is whole, but its check fails.
                let mut frame = frame.to_vec();
                frame[5] ^= 1;
                decoder.decode(&frame, &mut out).unwrap();
            } else {
                decoder.decode(frame, &mut out).unwrap();
            }
        }
        assert_eq!(out.len(), reference.len());
        let channels = decoder.channels();
        let at = |frame: usize| (frame - skip) * frame_samples * channels;
        // The damaged frame's spectrum (subband samples) is dropped: what it plays is the frame before's tail
        // (the IMDCT's overlap, the filterbank's history) dying away, and its last slots are silent.
        let last = &out[at(damaged_at + 1) - 96 * channels..at(damaged_at + 1)];
        let reference_peak = reference[at(damaged_at)..at(damaged_at + 1)].iter().fold(0f32, |m, v| m.max(v.abs()));
        eprintln!("{name}: the frame failing its CRC ends in silence (the stream there peaks at {reference_peak:.2})");
        assert!(
            last.iter().all(|&v| v == 0.0) && reference_peak > 0.1,
            "{name}: the frame failing its CRC isn't silent"
        );
        // Two frames on, the stream decodes as it is.
        let (rms, max) = accuracy(&out[at(damaged_at + 2)..], &reference[at(damaged_at + 2)..]);
        assert!(rms < RMS_LIMIT && max <= MAX_LIMIT, "{name}: after the frame failing its CRC");
    }
}

#[test]
fn trailing_bytes_are_ignored() {
    let Some(path) = lame_stream("cbr128", ("music", 44100, 2, 2.0), &["-b", "128", "--resample", "44.1", "-m", "j"])
    else {
        return;
    };
    let data = std::fs::read(&path).unwrap();
    let frames = frames(&data);
    let (mut a, mut b) = (Mp3Decoder::new(), Mp3Decoder::new());
    let (mut out_a, mut out_b) = (Vec::new(), Vec::new());
    for frame in &frames[1..20] {
        a.decode(frame, &mut out_a).unwrap();
        let mut longer = frame.to_vec();
        longer.extend_from_slice(&[0xff; 100]);
        b.decode(&longer, &mut out_b).unwrap();
    }
    assert_eq!(out_a, out_b);
    assert_eq!((a.sample_rate(), a.channels()), (44100, 2));
}
