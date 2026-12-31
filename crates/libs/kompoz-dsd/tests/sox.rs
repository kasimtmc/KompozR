//! DSF and DSDIFF files made at test time by this machine's SoX (its `sdm` sigma-delta modulator; the tests pass
//! with a note where SoX, or SoX with DSD, isn't installed), read by the tests' own small readers and converted:
//! a tone's level, the audio band's noise and distortion, DSF and DSDIFF alike, DSD64 and DSD128, both PCM rates.

// (the fit's normal equations, indexed as written)
#![allow(clippy::needless_range_loop)]

use kompoz_dsd::{DsdToPcm, PcmRate, reverse_bits};
use std::path::PathBuf;
use std::process::Command;

fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-dsd");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A DSD file of `seconds` of a sine of `hz` at `level` (of full scale) made by SoX at `rate`; none without SoX.
fn sox_dsd(name: &str, rate: u32, hz: u32, level: f64, seconds: u32) -> Option<PathBuf> {
    let d = dir();
    let wav = d.join(format!("{name}.wav"));
    let out = d.join(name);
    let made = Command::new("sox")
        .args(["-n", "-r", "352800", "-b", "24", "-c", "2"])
        .arg(&wav)
        .args(["synth", &seconds.to_string(), "sine", &hz.to_string(), "vol", &level.to_string()])
        .status()
        .is_ok_and(|s| s.success())
        && Command::new("sox")
            .arg(&wav)
            .args(["-r", &rate.to_string()])
            .arg(&out)
            .args(["rate", "-v", &rate.to_string(), "sdm"])
            .status()
            .is_ok_and(|s| s.success());
    if !made {
        eprintln!("note: SoX (with DSD and its sdm effect) isn't installed: {name} not tested");
        return None;
    }
    Some(out)
}

/// A DSF file's rate, channels and bits, interleaved byte by byte, MSB first.
fn read_dsf(b: &[u8]) -> (u32, usize, Vec<u8>) {
    assert_eq!(&b[..4], b"DSD ");
    let fmt = &b[28..];
    assert_eq!(&fmt[..4], b"fmt ");
    let u32_at = |o: usize| u32::from_le_bytes(fmt[o..o + 4].try_into().unwrap());
    let channels = u32_at(24) as usize;
    let rate = u32_at(28);
    let lsb_first = u32_at(32) == 1;
    let samples = u64::from_le_bytes(fmt[36..44].try_into().unwrap());
    let block = u32_at(44) as usize;
    let fmt_len = u64::from_le_bytes(fmt[4..12].try_into().unwrap()) as usize;
    let data = &fmt[fmt_len..];
    assert_eq!(&data[..4], b"data");
    let len = u64::from_le_bytes(data[4..12].try_into().unwrap()) as usize - 12;
    let data = &data[12..12 + len];
    let bytes = (samples / 8) as usize;
    let mut out = Vec::with_capacity(bytes * channels);
    for i in 0..bytes {
        let (group, at) = (i / block, i % block);
        for c in 0..channels {
            out.push(data[(group * channels + c) * block + at]);
        }
    }
    if lsb_first {
        reverse_bits(&mut out);
    }
    (rate, channels, out)
}

/// A DSDIFF file's rate, channels and bits (its `DSD ` chunk, as it is).
fn read_dff(b: &[u8]) -> (u32, usize, Vec<u8>) {
    assert_eq!((&b[..4], &b[12..16]), (&b"FRM8"[..], &b"DSD "[..]));
    let (mut rate, mut channels) = (0, 0);
    let mut at = 16;
    while at + 12 <= b.len() {
        let id = &b[at..at + 4];
        let size = u64::from_be_bytes(b[at + 4..at + 12].try_into().unwrap()) as usize;
        let body = &b[at + 12..(at + 12 + size).min(b.len())];
        match id {
            b"PROP" => {
                let mut p = 4;
                while p + 12 <= body.len() {
                    let len = u64::from_be_bytes(body[p + 4..p + 12].try_into().unwrap()) as usize;
                    match &body[p..p + 4] {
                        b"FS  " => rate = u32::from_be_bytes(body[p + 12..p + 16].try_into().unwrap()),
                        b"CHNL" => channels = usize::from(u16::from_be_bytes([body[p + 12], body[p + 13]])),
                        _ => {}
                    }
                    p += 12 + len + (len & 1);
                }
            }
            b"DSD " => return (rate, channels, body.to_vec()),
            _ => {}
        }
        at += 12 + size + (size & 1);
    }
    panic!("no DSD chunk");
}

/// An FFT (radix 2, in place).
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let w = -2.0 * std::f64::consts::PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (w * k as f64).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (xr, xi) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - xr;
                im[b] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
            }
        }
        len <<= 1;
    }
}

/// A channel's tone level (its peak, by a least-squares fit of a sine of exactly `hz`) and its noise and distortion
/// from 20 Hz to 20 kHz (the power of what is left once the fitted sine is taken away, through a 4-term
/// Blackman-Harris window), relative to the tone, in dB.
fn analyse(x: &[f32], rate: u32, hz: f64) -> (f64, f64) {
    let n = 1 << 16;
    let x: Vec<f64> = x[x.len() / 2 - n / 2..][..n].iter().map(|&s| f64::from(s)).collect();
    let phase = |i: usize| 2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(rate);
    // (the normal equations of a·sin + b·cos + c)
    let mut m = [[0.0f64; 4]; 3];
    for (i, &v) in x.iter().enumerate() {
        let (s, c) = phase(i).sin_cos();
        let row = [s, c, 1.0];
        for r in 0..3 {
            for k in 0..3 {
                m[r][k] += row[r] * row[k];
            }
            m[r][3] += row[r] * v;
        }
    }
    for p in 0..3 {
        for r in 0..3 {
            if r != p {
                let f = m[r][p] / m[p][p];
                for k in 0..4 {
                    m[r][k] -= f * m[p][k];
                }
            }
        }
    }
    let (a, b, c) = (m[0][3] / m[0][0], m[1][3] / m[1][1], m[2][3] / m[2][2]);
    let w = |i: usize| {
        let t = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
        0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos()
    };
    let norm: f64 = (0..n).map(|i| w(i) * w(i)).sum::<f64>();
    let mut re: Vec<f64> = (0..n)
        .map(|i| {
            let (s, co) = phase(i).sin_cos();
            (x[i] - a * s - b * co - c) * w(i)
        })
        .collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    let bin = f64::from(rate) / n as f64;
    let noise: f64 = ((20.0 / bin) as usize..=(20_000.0 / bin) as usize)
        .map(|k| (re[k] * re[k] + im[k] * im[k]) * 2.0 / (norm * n as f64))
        .sum();
    let peak = (a * a + b * b).sqrt();
    (peak, 10.0 * (noise / (peak * peak / 2.0)).log10())
}

fn convert(rate: u32, channels: usize, dsd: &[u8], pcm: PcmRate) -> (u32, Vec<Vec<f32>>) {
    let mut c = DsdToPcm::new(rate, channels, pcm).unwrap();
    let mut out = Vec::new();
    // (in pieces of a DSF block's size, as the engine's demuxer hands them over)
    for piece in dsd.chunks(4096 * channels) {
        c.convert(piece, &mut out);
    }
    let per: Vec<Vec<f32>> = (0..channels).map(|ch| out.iter().skip(ch).step_by(channels).copied().collect()).collect();
    (c.pcm_rate(), per)
}

#[test]
fn a_tone_comes_out_at_its_level_with_the_band_clean() {
    for (name, rate, pcm) in [
        ("t64.dsf", 2_822_400, PcmRate::High),
        ("t64s.dsf", 2_822_400, PcmRate::Standard),
        ("t128.dsf", 5_644_800, PcmRate::High),
        ("t64.dff", 2_822_400, PcmRate::High),
    ] {
        let Some(path) = sox_dsd(name, rate, 1000, 0.5, 2) else { return };
        let bytes = std::fs::read(&path).unwrap();
        let (file_rate, channels, dsd) = if name.ends_with(".dsf") { read_dsf(&bytes) } else { read_dff(&bytes) };
        assert_eq!((file_rate, channels), (rate, 2), "{name}");
        let (pcm_rate, per) = convert(rate, channels, &dsd, pcm);
        for ch in &per {
            let (level, noise_db) = analyse(ch, pcm_rate, 1000.0);
            // (SoX's modulator takes PCM's full scale as SACD's 0 dB, 50 % modulation: the tone is half its
            // level in the 1-bit signal's full scale)
            let level_db = 20.0 * (level / 0.25).log10();
            eprintln!("{name} → {pcm_rate} Hz: the tone at {level_db:+.4} dB, the band's noise {noise_db:.1} dB");
            assert!(level_db.abs() < 0.01, "{name}: {level_db} dB");
            // (SoX's modulator's own floor is 100 dB down: ffmpeg's conversion of the same file measures it too)
            assert!(noise_db < -99.0, "{name}: {noise_db} dB");
            if let Some(theirs) = ffmpeg_noise_db(&path) {
                assert!(noise_db < theirs + 0.5, "{name}: {noise_db} dB, ffmpeg's {theirs} dB");
            }
        }
    }
}

/// The audio band's noise and distortion of ffmpeg's conversion of a DSD file's first channel (its own filter, to
/// an eighth of the DSD rate), as [`analyse`] measures it; none without ffmpeg.
fn ffmpeg_noise_db(path: &std::path::Path) -> Option<f64> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-af", "pan=mono|c0=c0", "-f", "f32le", "-"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let x: Vec<f32> = out.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    let rate = if path.to_string_lossy().contains("128") { 705_600 } else { 352_800 };
    let (_, noise) = analyse(&x, rate, 1000.0);
    eprintln!("  ffmpeg's conversion: the band's noise {noise:.1} dB");
    Some(noise)
}

/// SoX's DSF (its bits the least significant first, in blocks of a channel) and DSDIFF (the most significant
/// first, interleaved) of the same signal are the same bits, so the same PCM.
#[test]
fn dsf_and_dsdiff_of_the_same_signal_are_the_same_pcm() {
    let (Some(dsf), Some(dff)) =
        (sox_dsd("same.dsf", 2_822_400, 440, 0.25, 1), sox_dsd("same.dff", 2_822_400, 440, 0.25, 1))
    else {
        return;
    };
    let (_, _, a) = read_dsf(&std::fs::read(dsf).unwrap());
    let (_, _, b) = read_dff(&std::fs::read(dff).unwrap());
    let n = a.len().min(b.len());
    assert!(n > 600_000);
    assert_eq!(a[..n], b[..n]);
    assert_eq!(convert(2_822_400, 2, &a[..n], PcmRate::High), convert(2_822_400, 2, &b[..n], PcmRate::High));
}
