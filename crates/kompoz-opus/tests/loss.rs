//! Packet loss: concealment and in-band FEC compared with libopus's own (through the tests' C helper linked to the
//! installed libopus) packet by packet, FEC checked to recover more of the original than concealment does, and
//! long losses checked to fade out.

mod common;

use common::*;
use kompoz_opus::{OpusDecoder, OpusHead};

/// The test signal (48 kHz) encoded by ffmpeg's libopus with `args`: the original samples and the Ogg file.
fn encode(name: &str, channels: usize, args: &[&str]) -> Option<(Vec<f32>, Ogg)> {
    if !have("ffmpeg") {
        return None;
    }
    let dir = tmp("loss");
    let wav = dir.join(format!("{name}.wav"));
    let ogg = dir.join(format!("{name}.opus"));
    let original = signal(48000, channels, 6.0);
    write_wav(&wav, 48000, channels, &original);
    ffmpeg_encode(&wav, &ogg, args);
    Some((original, read_ogg(&std::fs::read(&ogg).unwrap())))
}

/// Whether packet `i` is lost: about one in six, in single losses and bursts of up to four.
fn lost(i: usize) -> bool {
    i >= 8 && (((i * 2654435761) >> 7).is_multiple_of(6) || (i % 50 >= 30 && i % 50 < 34))
}

#[test]
fn concealment_matches_libopus() {
    let Some(exe) = refdec() else { return };
    for (name, ch, args) in [
        ("plc-celt-20ms", 1, &["-application", "lowdelay", "-b:a", "32k"][..]),
        ("plc-celt-10ms-stereo", 2, &["-application", "lowdelay", "-b:a", "64k", "-frame_duration", "10"]),
        ("plc-celt-5ms-stereo", 2, &["-application", "lowdelay", "-b:a", "96k", "-frame_duration", "5"]),
        ("plc-celt-2.5ms", 1, &["-application", "lowdelay", "-b:a", "64k", "-frame_duration", "2.5"]),
        ("plc-silk-nb", 1, &["-application", "voip", "-b:a", "8k", "-cutoff", "4000"]),
        (
            "plc-silk-mb-stereo-40ms",
            2,
            &["-application", "voip", "-b:a", "16k", "-cutoff", "6000", "-frame_duration", "40"],
        ),
        ("plc-silk-wb-60ms", 1, &["-application", "voip", "-b:a", "16k", "-cutoff", "8000", "-frame_duration", "60"]),
        ("plc-hybrid-stereo", 2, &["-application", "voip", "-b:a", "40k"]),
        ("plc-audio-switching", 2, &["-b:a", "20k"]),
    ] {
        let Some((_, file)) = encode(name, ch, args) else { return };
        let head = single(ch);
        let packets = &file.packets[2..];
        let mut actions = Vec::new();
        for (i, p) in packets.iter().enumerate() {
            if lost(i) {
                // Concealment in the packet's duration, or in two pieces.
                let n = OpusDecoder::packet_frames(p).unwrap();
                if i % 3 == 0 && n >= 240 {
                    actions.extend([Action::Lose(n - 120), Action::Lose(120)]);
                } else {
                    actions.push(Action::Lose(n));
                }
            } else {
                actions.push(Action::Decode(p.clone()));
            }
        }
        compare(&exe, name, &head, &actions);
    }
}

/// The squared error of `pcm` against the original over the given output ranges, the original delayed by the
/// pre-skip.
fn error(original: &[f32], pcm: &[f32], ranges: &[(usize, usize)], skip: usize) -> f64 {
    let mut e = 0f64;
    for &(a, b) in ranges {
        for i in a..b {
            let o = i.checked_sub(skip).and_then(|j| original.get(j)).copied().unwrap_or(0.0);
            e += (pcm.get(i).copied().unwrap_or(0.0) as f64 - o as f64).powi(2);
        }
    }
    e
}

#[test]
fn fec_matches_libopus_and_beats_concealment() {
    let Some(exe) = refdec() else { return };
    for (name, ch, args) in [
        ("fec-silk-wb-24k", 1, &["-application", "voip", "-b:a", "24k", "-cutoff", "8000"][..]),
        ("fec-silk-nb-stereo", 2, &["-application", "voip", "-b:a", "32k", "-cutoff", "4000"]),
        ("fec-silk-mb-40ms", 1, &["-application", "voip", "-b:a", "24k", "-cutoff", "6000", "-frame_duration", "40"]),
        (
            "fec-silk-wb-60ms-stereo",
            2,
            &["-application", "voip", "-b:a", "28k", "-cutoff", "8000", "-frame_duration", "60"],
        ),
        ("fec-hybrid-32k", 1, &["-application", "voip", "-b:a", "32k"]),
        ("fec-hybrid-stereo-10ms", 2, &["-application", "voip", "-b:a", "48k", "-frame_duration", "10"]),
    ] {
        let mut a = args.to_vec();
        a.extend(["-fec", "1", "-packet_loss", "20"]);
        let Some((original, file)) = encode(name, ch, &a) else { return };
        let head = single(ch);
        let skip = OpusHead::parse(&file.packets[0]).unwrap().pre_skip as usize;
        let packets = &file.packets[2..];
        let (mut fec, mut plc) = (Vec::new(), Vec::new());
        let mut lost_ranges = Vec::new();
        let mut t = 0;
        for (i, p) in packets.iter().enumerate() {
            let n = OpusDecoder::packet_frames(p).unwrap();
            // Single losses (FEC only recovers the packet just before one that arrives).
            let gone = lost(i) && i + 1 < packets.len() && !lost(i + 1) && (i == 0 || !lost(i - 1));
            if gone {
                fec.push(Action::Fec(packets[i + 1].clone(), n));
                plc.push(Action::Lose(n));
                lost_ranges.push((t * ch, (t + n) * ch));
            } else {
                fec.push(Action::Decode(p.clone()));
                plc.push(Action::Decode(p.clone()));
            }
            t += n;
        }
        compare(&exe, &format!("{name}-fec"), &head, &fec);
        compare(&exe, &format!("{name}-plc"), &head, &plc);
        let flat = |r: Vec<(u32, Vec<f32>)>| -> Vec<f32> { r.into_iter().flat_map(|r| r.1).collect() };
        let with_fec = flat(ours(&head, &fec));
        let with_plc = flat(ours(&head, &plc));
        let e_fec = error(&original, &with_fec, &lost_ranges, skip * ch);
        let e_plc = error(&original, &with_plc, &lost_ranges, skip * ch);
        println!(
            "{name}: {} packets lost; error against the original over them: FEC {e_fec:.3e}, concealment {e_plc:.3e}",
            lost_ranges.len()
        );
        assert!(!lost_ranges.is_empty());
        assert!(e_fec < e_plc, "{name}: FEC recovers no more than concealment");
    }
}

#[test]
fn long_losses_fade_out() {
    for (name, ch, args) in [
        ("fade-celt", 2, &["-application", "lowdelay", "-b:a", "64k"][..]),
        ("fade-silk", 1, &["-application", "voip", "-b:a", "12k", "-cutoff", "6000"]),
        ("fade-hybrid", 2, &["-application", "voip", "-b:a", "40k"]),
    ] {
        let Some((_, file)) = encode(name, ch, args) else { return };
        let head = single(ch);
        let mut dec = OpusDecoder::new(&head).unwrap();
        let mut pcm = Vec::new();
        // Into a loud part of the signal (the chords start at 0.8 s).
        for p in &file.packets[2..2 + 55] {
            dec.decode(p, &mut pcm).unwrap();
        }
        let energy = |s: &[f32]| s.iter().map(|v| v * v).sum::<f32>();
        let before = energy(&pcm[pcm.len() - 9600 * ch..]);
        let mut lost = Vec::new();
        for _ in 0..100 {
            dec.conceal(960, &mut lost).unwrap();
        }
        assert!(lost.iter().all(|v| v.is_finite()));
        let first = energy(&lost[..9600 * ch]);
        let last = energy(&lost[lost.len() - 9600 * ch..]);
        println!(
            "{name}: energy of the 200 ms before the loss {before:.3e}, of the first 200 ms concealed {first:.3e}, \
             after 2 s {last:.3e}"
        );
        assert!(first > 0.0, "{name}: concealment starts silent");
        // Down to the background noise level CELT tracks, or silence.
        assert!(last < before * 0.05 && last < first, "{name}: concealment does not fade");
        // Decoding resumes.
        let mut after = Vec::new();
        for p in &file.packets[2 + 155..2 + 165] {
            dec.decode(p, &mut after).unwrap();
        }
        assert!(after.iter().all(|v| v.is_finite()));
    }
    // Concealment before any packet is silence; lengths must be whole 2.5 ms steps up to 120 ms.
    let mut dec = OpusDecoder::new(&OpusHead::stereo()).unwrap();
    let mut out = Vec::new();
    assert_eq!(dec.conceal(960, &mut out), Ok(960));
    assert!(out.iter().all(|&v| v == 0.0));
    assert!(dec.conceal(100, &mut out).is_err());
    assert!(dec.conceal(0, &mut out).is_err());
    assert!(dec.conceal(5880, &mut out).is_err());
    assert_eq!(dec.conceal(5760, &mut out), Ok(5760));
}
