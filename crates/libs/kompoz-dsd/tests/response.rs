//! The filter as designed: for every DSD rate and both PCM rates, flat through the passband, 120 dB down from the
//! stopband's edge, and nothing folding into what is kept less than 120 dB down — the whole conversion's response,
//! each stage's gain at the frequency its input has a tone at.

use kompoz_dsd::{DsdToPcm, Error, PcmRate};

const RATES: [u32; 8] = [2_822_400, 5_644_800, 11_289_600, 22_579_200, 3_072_000, 6_144_000, 12_288_000, 24_576_000];

#[test]
fn flat_in_the_passband_and_nothing_folds_into_what_is_kept() {
    for dsd in RATES {
        for pcm in [PcmRate::High, PcmRate::Standard] {
            let c = DsdToPcm::new(dsd, 2, pcm).unwrap();
            let (pass, keep) = match pcm {
                PcmRate::High => (40_000.0, 68_000.0),
                PcmRate::Standard => (30_000.0, f64::from(c.pcm_rate()) / 2.0),
            };
            for i in 0..=400 {
                let f = pass * f64::from(i) / 400.0;
                let r = c.response_db(f);
                assert!(r.abs() < 0.001, "{dsd} → {}: {f} Hz at {r} dB", c.pcm_rate());
            }
            // (every tone above the stopband's edge, up to the DSD's Nyquist frequency: gone where it lands in what
            // is kept, and wherever it lands below the output's Nyquist frequency if it was below it)
            let steps = 200_000;
            for i in 0..=steps {
                let f = keep + (f64::from(dsd) / 2.0 - keep) * f64::from(i) / f64::from(steps);
                let lands = c.folds_to(f);
                if lands < keep || f <= f64::from(c.pcm_rate()) / 2.0 {
                    let r = c.response_db(f);
                    assert!(r < -119.0, "{dsd} → {}: {f} Hz (landing at {lands} Hz) at {r} dB", c.pcm_rate());
                }
            }
            assert!(c.delay_frames() < f64::from(c.pcm_rate()) * 0.0005, "{:?}", c.stage_taps());
        }
    }
    let dsd64 = DsdToPcm::new(2_822_400, 2, PcmRate::High).unwrap();
    assert_eq!(dsd64.pcm_rate(), 176_400);
    assert_eq!(DsdToPcm::new(3_072_000, 1, PcmRate::Standard).unwrap().pcm_rate(), 96_000);
    eprintln!("DSD64 to 176.4 kHz: taps {:?}, delay {:.1} frames", dsd64.stage_taps(), dsd64.delay_frames());
}

#[test]
fn rates_and_channels_it_doesnt_convert_are_errors() {
    for (rate, channels) in [(2_822_400, 0), (2_822_400, 9), (1_411_200, 2), (2_822_401, 2), (0, 1)] {
        assert!(matches!(DsdToPcm::new(rate, channels, PcmRate::High), Err(Error::Unsupported(_))));
    }
}

/// Bytes split anywhere (a frame's bytes across two calls) come out as the same PCM; a reset starts again.
#[test]
fn pieces_of_any_size_give_the_same_pcm() {
    let mut x = 0x1234_5678u32;
    let dsd: Vec<u8> = (0..30_000)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect();
    let mut whole = Vec::new();
    let mut c = DsdToPcm::new(5_644_800, 3, PcmRate::Standard).unwrap();
    let n = c.convert(&dsd, &mut whole);
    assert_eq!(whole.len(), n * 3);
    // (DSD128 to 88.2 kHz: a PCM frame every 8 bytes of a channel)
    assert_eq!(n, 30_000 / 3 / 8);
    for piece in [1, 2, 5, 7, 64, 1001] {
        c.reset();
        let mut out = Vec::new();
        for p in dsd.chunks(piece) {
            c.convert(p, &mut out);
        }
        assert_eq!(out, whole, "pieces of {piece}");
    }
    // (nothing at all, and less than a frame)
    let mut out = Vec::new();
    c.reset();
    assert_eq!(c.convert(&[], &mut out), 0);
    assert_eq!(c.convert(&[0x69], &mut out), 0);
    assert!(out.is_empty());
}

/// Silence (DSD's idle pattern) is silence; all ones is +1.0, all zeros −1.0, once the filters are full.
#[test]
fn idle_pattern_and_full_scale() {
    for (byte, level) in [(0x69u8, 0.0f32), (0xFF, 1.0), (0x00, -1.0)] {
        let mut c = DsdToPcm::new(2_822_400, 2, PcmRate::High).unwrap();
        let mut out = Vec::new();
        c.convert(&vec![byte; 2 * 8192], &mut out);
        for s in &out[out.len() / 2..] {
            assert!((s - level).abs() < 1e-5, "{byte:#x}: {s}");
        }
    }
}
