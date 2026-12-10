//! What the conformance tests share: test signals, the installed encoders and libopus's decoder run on them, an
//! Ogg reader and writer, and RFC 6716's `opus_compare` quality measure.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use kompoz_opus::{OpusDecoder, OpusHead};

/// A scratch directory for one test's files, under the target directory.
pub fn tmp(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-opus").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Whether a tool runs; if not, says why the test is skipped.
pub fn have(tool: &str) -> bool {
    let ok = Command::new(tool).arg("--help").output().is_ok();
    if !ok {
        eprintln!("skipped: `{tool}` is not installed");
    }
    ok
}

fn lcg(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
}

/// A test signal of `secs` seconds at `rate` with `channels` channels (interleaved, -1..1): voiced speech-like
/// segments (a gliding pitch through moving formants), chords, noise bursts, clicks and silence, different in each
/// channel.
pub fn signal(rate: u32, channels: usize, secs: f32) -> Vec<f32> {
    let n = (rate as f32 * secs) as usize;
    let mut out = vec![0f32; n * channels];
    let mut seed = 12345u32;
    for c in 0..channels {
        let mut phase = 0f32;
        let mut lp = [0f32; 2];
        let shift = c as f32 * 0.37;
        for i in 0..n {
            let t = i as f32 / rate as f32 + shift;
            let seg = (t * 1.25) as usize % 5;
            let mut v = match seg {
                0 => {
                    // Voiced: a pulse train through two resonances.
                    let f0 = 110.0 + 60.0 * (t * 2.1).sin() + 20.0 * c as f32;
                    phase += f0 / rate as f32;
                    let pulse = if phase >= 1.0 {
                        phase -= 1.0;
                        1.0
                    } else {
                        0.0
                    };
                    let f1 = 500.0 + 300.0 * (t * 3.0).sin();
                    let r = 0.97f32;
                    let w = 2.0 * std::f32::consts::PI * f1.min(rate as f32 * 0.4) / rate as f32;
                    let y = pulse + 2.0 * r * w.cos() * lp[0] - r * r * lp[1];
                    lp[1] = lp[0];
                    lp[0] = y;
                    0.08 * y
                }
                1 => {
                    let mut s = 0.0;
                    for (k, f) in [220.0f32, 277.2, 329.6, 440.0, 1760.0, 5274.0, 9000.0].iter().enumerate() {
                        if *f < rate as f32 * 0.45 {
                            s += (2.0 * std::f32::consts::PI * f * (1.0 + 0.003 * c as f32) * t).sin() / (k + 2) as f32;
                        }
                    }
                    0.3 * s
                }
                2 => 0.2 * lcg(&mut seed) * (0.5 + 0.5 * (t * 7.0).sin()),
                3 => {
                    let p = (t * 8.0).fract();
                    if p < 0.01 {
                        0.7 * lcg(&mut seed)
                    } else {
                        0.02 * (2.0 * std::f32::consts::PI * 3000.0 * t).sin()
                    }
                }
                _ => 0.0,
            };
            if seg == 4 && (t * 1.25).fract() > 0.5 {
                v = 0.001 * lcg(&mut seed);
            }
            out[i * channels + c] = v.clamp(-1.0, 1.0);
        }
    }
    out
}

/// Writes a 16-bit WAV file.
pub fn write_wav(path: &Path, rate: u32, channels: usize, samples: &[f32]) {
    let data_len = samples.len() * 2;
    let mut w = Vec::with_capacity(44 + data_len);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&(channels as u16).to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    w.extend_from_slice(&(channels as u16 * 2).to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(data_len as u32).to_le_bytes());
    for s in samples {
        w.extend_from_slice(&((s * 32767.0).round() as i16).to_le_bytes());
    }
    std::fs::write(path, w).unwrap();
}

/// Runs a command; panics with its output if it fails.
pub fn run(cmd: &mut Command) {
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{:?} failed: {}", cmd, String::from_utf8_lossy(&out.stderr));
}

/// Encodes `wav` with ffmpeg's libopus into an Ogg file with the extra encoder `args`.
pub fn ffmpeg_encode(wav: &Path, out: &Path, args: &[&str]) {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(wav).args(["-c:a", "libopus"]).args(args);
    cmd.args(["-f", "ogg"]).arg(out);
    run(&mut cmd);
}

/// Encodes `wav` with opusenc and the extra `args`.
pub fn opusenc(wav: &Path, out: &Path, args: &[&str]) {
    let mut cmd = Command::new("opusenc");
    cmd.arg("--quiet").args(args).arg(wav).arg(out);
    run(&mut cmd);
}

/// Decodes an Ogg Opus file with libopus (opusdec, 48 kHz float, its pre-skip and gain applied, the end trimmed
/// by the granule position) and the per-packet final range values it saves.
pub fn opusdec(ogg: &Path) -> (Vec<f32>, Vec<u32>) {
    let raw = ogg.with_extension("ref.f32");
    let ranges = ogg.with_extension("ref.rng");
    let mut cmd = Command::new("opusdec");
    cmd.args(["--quiet", "--rate", "48000", "--float", "--save-range"]).arg(&ranges).arg(ogg).arg(&raw);
    run(&mut cmd);
    let bytes = std::fs::read(&raw).unwrap();
    let pcm = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let text = std::fs::read_to_string(&ranges).unwrap();
    // Each line: the packet's duration and size, then per stream `[[toc, bytes], mode, bandwidth, channels,
    // duration, range]`.
    let rng = text
        .lines()
        .map(|l| {
            l.split("[[").skip(1).fold(0u32, |acc, g| {
                let after = g.split_once(']').map_or("", |(_, r)| r);
                let group = after.split(']').next().unwrap_or("");
                acc ^ group.rsplit(',').next().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0)
            })
        })
        .collect();
    (pcm, rng)
}

/// An Ogg Opus file's packets (header and tags first) and each packet's end granule position (or -1).
pub struct Ogg {
    pub packets: Vec<Vec<u8>>,
    pub granules: Vec<i64>,
}

/// Reads the first logical stream of an Ogg file.
pub fn read_ogg(data: &[u8]) -> Ogg {
    let mut packets = Vec::new();
    let mut granules = Vec::new();
    let mut pos = 0;
    let mut partial: Vec<u8> = Vec::new();
    let mut serial = None;
    while pos + 27 <= data.len() {
        assert_eq!(&data[pos..pos + 4], b"OggS");
        let granule = i64::from_le_bytes(data[pos + 6..pos + 14].try_into().unwrap());
        let s = u32::from_le_bytes(data[pos + 14..pos + 18].try_into().unwrap());
        let nseg = data[pos + 26] as usize;
        let lacing = &data[pos + 27..pos + 27 + nseg];
        let mut body = pos + 27 + nseg;
        let mine = *serial.get_or_insert(s) == s;
        let mut ended = Vec::new();
        for &l in lacing {
            if mine {
                partial.extend_from_slice(&data[body..body + l as usize]);
            }
            body += l as usize;
            if l < 255 && mine {
                ended.push(std::mem::take(&mut partial));
            }
        }
        let count = ended.len();
        for (i, p) in ended.into_iter().enumerate() {
            packets.push(p);
            granules.push(if i + 1 == count { granule } else { -1 });
        }
        pos = body;
    }
    Ogg { packets, granules }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &b in data {
        crc ^= (b as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04c1_1db7 } else { crc << 1 };
        }
    }
    crc
}

/// Writes an Ogg Opus file of `packets` (header and tags first), one packet per page, granule positions
/// counted from the packets' durations.
pub fn write_ogg(path: &Path, packets: &[Vec<u8>]) {
    let mut out = Vec::new();
    let mut granule = 0i64;
    for (seq, p) in packets.iter().enumerate() {
        if seq >= 2 {
            granule += OpusDecoder::packet_frames(p).unwrap_or(0) as i64;
        }
        let mut lacing = vec![255u8; p.len() / 255];
        lacing.push((p.len() % 255) as u8);
        let mut page = Vec::new();
        page.extend_from_slice(b"OggS");
        page.push(0);
        page.push(match seq {
            0 => 2,
            _ if seq + 1 == packets.len() => 4,
            _ => 0,
        });
        page.extend_from_slice(&granule.to_le_bytes());
        page.extend_from_slice(&0x4b4f_5052u32.to_le_bytes());
        page.extend_from_slice(&(seq as u32).to_le_bytes());
        page.extend_from_slice(&0u32.to_le_bytes());
        page.push(lacing.len() as u8);
        page.extend_from_slice(&lacing);
        page.extend_from_slice(p);
        let crc = crc32(&page);
        page[22..26].copy_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&page);
    }
    std::fs::write(path, out).unwrap();
}

/// Decodes all the audio packets of an Ogg Opus file with this decoder, trimmed as opusdec trims it (pre-skip at
/// the start, the last granule position at the end); also returns each packet's final range.
pub fn decode_ogg(ogg: &Ogg) -> (OpusHead, Vec<f32>, Vec<u32>) {
    let head = OpusHead::parse(&ogg.packets[0]).unwrap();
    let mut dec = OpusDecoder::new(&head).unwrap();
    let mut pcm = Vec::new();
    let mut ranges = Vec::new();
    for p in &ogg.packets[2..] {
        dec.decode(p, &mut pcm).unwrap();
        ranges.push(dec.final_range());
    }
    let ch = head.channels as usize;
    let skip = head.pre_skip as usize * ch;
    let end = ogg.granules.iter().rev().find(|&&g| g >= 0).copied().unwrap_or(0);
    let total = ((end.max(0) as usize).saturating_sub(head.pre_skip as usize) * ch).min(pcm.len() - skip.min(pcm.len()));
    let pcm = pcm[skip.min(pcm.len())..][..total].to_vec();
    (head, pcm, ranges)
}

/// RFC 6716 appendix A.4's `opus_compare` at 48 kHz: the quality (in percent; at least 0 passes) of `test`
/// against the reference decoder's output `reference` (interleaved, `channels` of 1 or 2, scaled -1..1).
pub fn opus_compare(reference: &[f32], test: &[f32], channels: usize) -> f64 {
    const NBANDS: usize = 21;
    const NFREQS: usize = 240;
    const WIN: usize = 480;
    const STEP: usize = 120;
    const BANDS: [usize; NBANDS + 1] =
        [0, 2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 40, 48, 56, 68, 80, 96, 120, 156, 200];
    let len = reference.len().min(test.len()) / channels;
    if len < WIN {
        return 100.0;
    }
    let nframes = (len - WIN + STEP) / STEP;
    let window: Vec<f32> =
        (0..WIN).map(|j| 0.5 - 0.5 * ((2.0 * std::f64::consts::PI / (WIN - 1) as f64) * j as f64).cos() as f32).collect();
    let cs: Vec<f32> = (0..WIN).map(|j| ((2.0 * std::f64::consts::PI / WIN as f64) * j as f64).cos() as f32).collect();
    let sn: Vec<f32> = (0..WIN).map(|j| ((2.0 * std::f64::consts::PI / WIN as f64) * j as f64).sin() as f32).collect();
    let band_energy = |input: &[f32], out: Option<&mut Vec<f32>>, ps: &mut Vec<f32>| {
        let mut out = out;
        let mut x = vec![0f32; channels * WIN];
        for xi in 0..nframes {
            for c in 0..channels {
                for k in 0..WIN {
                    x[c * WIN + k] = window[k] * input[(xi * STEP + k) * channels + c] * 32768.0;
                }
            }
            let mut xj = 0;
            for bi in 0..NBANDS {
                let mut p = [0f32; 2];
                while xj < BANDS[bi + 1] {
                    for c in 0..channels {
                        let (mut re, mut im) = (0f32, 0f32);
                        let mut ti = 0;
                        for k in 0..WIN {
                            re += cs[ti] * x[c * WIN + k];
                            im -= sn[ti] * x[c * WIN + k];
                            ti += xj;
                            if ti >= WIN {
                                ti -= WIN;
                            }
                        }
                        let v = re * re + im * im + 100000.0;
                        ps[(xi * NFREQS + xj) * channels + c] = v;
                        p[c] += v;
                    }
                    xj += 1;
                }
                if let Some(o) = out.as_deref_mut() {
                    for c in 0..channels {
                        o[(xi * NBANDS + bi) * channels + c] = p[c] / (BANDS[bi + 1] - BANDS[bi]) as f32;
                    }
                }
            }
        }
    };
    let mut xb = vec![0f32; nframes * NBANDS * channels];
    let mut xs = vec![0f32; nframes * NFREQS * channels];
    let mut ys = vec![0f32; nframes * NFREQS * channels];
    band_energy(reference, Some(&mut xb), &mut xs);
    band_energy(test, None, &mut ys);
    for xi in 0..nframes {
        let b = |bi: usize, c: usize| (xi * NBANDS + bi) * channels + c;
        for bi in 1..NBANDS {
            for c in 0..channels {
                xb[b(bi, c)] += 0.1 * xb[b(bi - 1, c)];
            }
        }
        for bi in (0..NBANDS - 1).rev() {
            for c in 0..channels {
                xb[b(bi, c)] += 0.03 * xb[b(bi + 1, c)];
            }
        }
        if xi > 0 {
            for bi in 0..NBANDS {
                for c in 0..channels {
                    xb[b(bi, c)] += 0.5 * xb[((xi - 1) * NBANDS + bi) * channels + c];
                }
            }
        }
        if channels == 2 {
            for bi in 0..NBANDS {
                let l = xb[b(bi, 0)];
                let r = xb[b(bi, 1)];
                xb[b(bi, 0)] += 0.01 * r;
                xb[b(bi, 1)] += 0.01 * l;
            }
        }
        for bi in 0..NBANDS {
            for xj in BANDS[bi]..BANDS[bi + 1] {
                for c in 0..channels {
                    xs[(xi * NFREQS + xj) * channels + c] += 0.1 * xb[b(bi, c)];
                    ys[(xi * NFREQS + xj) * channels + c] += 0.1 * xb[b(bi, c)];
                }
            }
        }
    }
    for xj in 0..BANDS[NBANDS] {
        for c in 0..channels {
            let mut xt = xs[xj * channels + c];
            let mut yt = ys[xj * channels + c];
            for xi in 1..nframes {
                let k = (xi * NFREQS + xj) * channels + c;
                let (x2, y2) = (xs[k], ys[k]);
                xs[k] += xt;
                ys[k] += yt;
                xt = x2;
                yt = y2;
            }
        }
    }
    let mut err = 0f64;
    for xi in 0..nframes {
        let mut ef = 0f64;
        for bi in 0..NBANDS {
            let mut eb = 0f64;
            for xj in BANDS[bi]..BANDS[bi + 1] {
                for c in 0..channels {
                    let k = (xi * NFREQS + xj) * channels + c;
                    let re = ys[k] / xs[k];
                    let mut im = re - re.ln() - 1.0;
                    if (79..=81).contains(&xj) {
                        im *= 0.1;
                    }
                    if xj == 80 {
                        im *= 0.1;
                    }
                    eb += im as f64;
                }
            }
            eb /= ((BANDS[bi + 1] - BANDS[bi]) * channels) as f64;
            ef += eb * eb;
        }
        ef /= NBANDS as f64;
        ef *= ef;
        err += ef * ef;
    }
    let err = (err / nframes as f64).powf(1.0 / 16.0);
    100.0 * (1.0 - 0.5 * (1.0 + err).ln() / 1.13f64.ln())
}

/// The signal-to-noise ratio (dB) of `test` against `reference`.
pub fn snr(reference: &[f32], test: &[f32]) -> f64 {
    let n = reference.len().min(test.len());
    let (mut s, mut e) = (1e-20f64, 1e-20f64);
    for i in 0..n {
        s += (reference[i] as f64).powi(2);
        e += (reference[i] as f64 - test[i] as f64).powi(2);
    }
    10.0 * (s / e).log10()
}

/// The largest sample difference.
pub fn max_diff(reference: &[f32], test: &[f32]) -> f32 {
    reference.iter().zip(test).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}
