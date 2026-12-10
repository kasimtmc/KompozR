//! Streams encoded by libopus over its modes, bandwidths, frame durations, bit rates and channel layouts, decoded
//! by libopus (opusdec) and by this decoder: every packet's final range must match libopus's (RFC 6716 4.1.4),
//! and the output must pass RFC 6716's `opus_compare` against libopus's (a quality of at least 0).

mod common;

use common::*;

enum Enc<'a> {
    Ffmpeg(&'a [&'a str]),
    Opusenc(&'a [&'a str]),
}

/// Encodes the test signal (`rate`, `channels`), decodes it both ways and checks the result; returns the quality.
fn case(name: &str, rate: u32, channels: usize, enc: Enc) -> Option<f64> {
    if !have("opusdec") || !have(match enc {
        Enc::Ffmpeg(_) => "ffmpeg",
        Enc::Opusenc(_) => "opusenc",
    }) {
        return None;
    }
    let dir = tmp("conformance");
    let wav = dir.join(format!("{name}.wav"));
    let ogg = dir.join(format!("{name}.opus"));
    write_wav(&wav, rate, channels, &signal(rate, channels, 4.0));
    match enc {
        Enc::Ffmpeg(args) => ffmpeg_encode(&wav, &ogg, args),
        Enc::Opusenc(args) => opusenc(&wav, &ogg, args),
    }
    check(name, &ogg)
}

/// Decodes an Ogg Opus file both ways and checks it.
fn check(name: &str, ogg: &std::path::Path) -> Option<f64> {
    let file = read_ogg(&std::fs::read(ogg).unwrap());
    let (reference, ref_ranges) = opusdec(ogg);
    let (head, pcm, ranges) = decode_ogg(&file);
    let ch = head.channels as usize;
    let matched = ranges.iter().zip(&ref_ranges).filter(|(a, b)| a == b).count();
    let first_bad = ranges.iter().zip(&ref_ranges).position(|(a, b)| a != b);
    let mut q = f64::MAX;
    if ch <= 2 {
        q = opus_compare(&reference, &pcm, ch);
    } else {
        for c in 0..ch {
            let r: Vec<f32> = reference.iter().skip(c).step_by(ch).copied().collect();
            let t: Vec<f32> = pcm.iter().skip(c).step_by(ch).copied().collect();
            q = q.min(opus_compare(&r, &t, 1));
        }
    }
    println!(
        "{name}: quality {q:.2}, SNR {:.1} dB, max diff {:.2e}, ranges {matched}/{} (first mismatch {first_bad:?}), \
         samples {}/{}",
        snr(&reference, &pcm),
        max_diff(&reference, &pcm),
        ref_ranges.len(),
        pcm.len(),
        reference.len()
    );
    assert_eq!(pcm.len(), reference.len(), "{name}: length");
    assert_eq!(ranges.len(), ref_ranges.len(), "{name}: packets");
    assert_eq!(first_bad, None, "{name}: final range");
    assert!(q >= 0.0, "{name}: quality {q}");
    Some(q)
}

#[test]
fn celt_only() {
    for (name, ch, args) in [
        ("celt-2.5ms-mono-64k", 1, &["-application", "lowdelay", "-frame_duration", "2.5", "-b:a", "64k"][..]),
        ("celt-5ms-stereo-96k", 2, &["-application", "lowdelay", "-frame_duration", "5", "-b:a", "96k"]),
        ("celt-10ms-stereo-24k", 2, &["-application", "lowdelay", "-frame_duration", "10", "-b:a", "24k"]),
        ("celt-20ms-stereo-510k", 2, &["-application", "lowdelay", "-frame_duration", "20", "-b:a", "510k"]),
        ("celt-20ms-mono-12k-cbr", 1, &["-application", "lowdelay", "-b:a", "12k", "-vbr", "off"]),
        ("celt-20ms-stereo-64k-cvbr", 2, &["-application", "lowdelay", "-b:a", "64k", "-vbr", "constrained"]),
        ("celt-20ms-stereo-32k-intensity", 2, &["-application", "lowdelay", "-b:a", "32k"]),
        ("celt-nb-cutoff", 1, &["-application", "lowdelay", "-b:a", "16k", "-cutoff", "4000"]),
        ("celt-wb-cutoff", 2, &["-application", "lowdelay", "-b:a", "48k", "-cutoff", "8000"]),
        ("celt-swb-cutoff", 2, &["-application", "lowdelay", "-b:a", "48k", "-cutoff", "12000"]),
        ("celt-40ms-stereo-128k", 2, &["-application", "lowdelay", "-frame_duration", "40", "-b:a", "128k"]),
        ("celt-60ms-mono-48k", 1, &["-application", "lowdelay", "-frame_duration", "60", "-b:a", "48k"]),
    ] {
        case(name, 48000, ch, Enc::Ffmpeg(args));
    }
}

#[test]
fn silk_only() {
    for (name, rate, ch, args) in [
        ("silk-nb-8k-10ms", 8000, 1, &["-application", "voip", "-b:a", "8k", "-frame_duration", "10"][..]),
        ("silk-nb-6k-20ms", 8000, 1, &["-application", "voip", "-b:a", "6k"]),
        ("silk-mb-12k-40ms", 12000, 1, &["-application", "voip", "-b:a", "12k", "-frame_duration", "40"]),
        ("silk-wb-16k-60ms", 16000, 1, &["-application", "voip", "-b:a", "16k", "-frame_duration", "60"]),
        ("silk-wb-stereo-24k", 16000, 2, &["-application", "voip", "-b:a", "24k"]),
        ("silk-nb-stereo-12k-cbr", 8000, 2, &["-application", "voip", "-b:a", "12k", "-vbr", "off"]),
        ("silk-wb-20k-cvbr", 16000, 1, &["-application", "voip", "-b:a", "20k", "-vbr", "constrained"]),
        ("silk-wb-120ms", 16000, 1, &["-application", "voip", "-b:a", "16k", "-frame_duration", "120"]),
        ("silk-mb-stereo-80ms", 12000, 2, &["-application", "voip", "-b:a", "20k", "-frame_duration", "80"]),
    ] {
        case(name, rate, ch, Enc::Ffmpeg(args));
    }
}

#[test]
fn hybrid() {
    for (name, rate, ch, args) in [
        ("hybrid-swb-mono-24k", 24000, 1, &["-application", "voip", "-b:a", "24k"][..]),
        ("hybrid-fb-mono-32k", 48000, 1, &["-application", "voip", "-b:a", "32k"]),
        ("hybrid-fb-stereo-48k", 48000, 2, &["-application", "voip", "-b:a", "48k"]),
        ("hybrid-fb-stereo-40k-10ms", 48000, 2, &["-application", "voip", "-b:a", "40k", "-frame_duration", "10"]),
        ("hybrid-fb-mono-28k-60ms", 48000, 1, &["-application", "voip", "-b:a", "28k", "-frame_duration", "60"]),
        ("hybrid-fb-stereo-36k-cbr", 48000, 2, &["-application", "voip", "-b:a", "36k", "-vbr", "off"]),
    ] {
        case(name, rate, ch, Enc::Ffmpeg(args));
    }
}

#[test]
fn audio_application() {
    for (name, rate, ch, args) in [
        ("audio-48k-stereo-6k", 48000, 2, &["-b:a", "6k"][..]),
        ("audio-48k-stereo-16k", 48000, 2, &["-b:a", "16k"]),
        ("audio-48k-stereo-64k", 48000, 2, &["-b:a", "64k"]),
        ("audio-48k-stereo-256k", 48000, 2, &["-b:a", "256k"]),
        ("audio-24k-mono-32k", 24000, 1, &["-b:a", "32k"]),
        ("audio-12k-mono-10k", 12000, 1, &["-b:a", "10k"]),
        ("audio-8k-stereo-20k-40ms", 8000, 2, &["-b:a", "20k", "-frame_duration", "40"]),
    ] {
        case(name, rate, ch, Enc::Ffmpeg(args));
    }
}

#[test]
fn opusenc_settings() {
    for (name, rate, ch, args) in [
        ("opusenc-96k-hard-cbr", 48000, 2, &["--bitrate", "96", "--hard-cbr"][..]),
        ("opusenc-40k-cvbr-speech", 16000, 1, &["--bitrate", "40", "--cvbr", "--speech"]),
        ("opusenc-60ms-stereo", 48000, 2, &["--bitrate", "48", "--framesize", "60"]),
        ("opusenc-2.5ms", 48000, 1, &["--bitrate", "128", "--framesize", "2.5"]),
        ("opusenc-510k-hard-cbr", 48000, 2, &["--bitrate", "510", "--hard-cbr"]),
        ("opusenc-12k-input-24k", 12000, 2, &["--bitrate", "24"]),
        ("opusenc-comp0", 48000, 1, &["--bitrate", "20", "--comp", "0"]),
    ] {
        case(name, rate, ch, Enc::Opusenc(args));
    }
}
