//! What the conformance tests share: test signals, the installed encoders and libopus's decoder run on them, an
//! Ogg reader and writer, and RFC 6716's `opus_compare` quality measure.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use kompoz_opus::{OpusDecoder, OpusHead};

/// A scratch directory for one test's files, under the target directory.
pub fn tmp(name: &str) -> PathBuf {
    // Integration tests get Cargo's temporary directory; the bench example uses the workspace's target/tmp.
    let base = option_env!("CARGO_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/tmp"));
    let dir = base.join("kompoz-opus").join(name);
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
                    if p < 0.01 { 0.7 * lcg(&mut seed) } else { 0.02 * (2.0 * std::f32::consts::PI * 3000.0 * t).sin() }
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
    let raw = ogg.with_extension("ref.wav");
    let ranges = ogg.with_extension("ref.rng");
    let mut cmd = Command::new("opusdec");
    cmd.args(["--quiet", "--rate", "48000", "--float", "--save-range"]).arg(&ranges).arg(ogg).arg(&raw);
    run(&mut cmd);
    // A float WAVE file (in WAVE's channel order).
    let bytes = std::fs::read(&raw).unwrap();
    let mut pos = 12;
    let mut data: &[u8] = &[];
    while pos + 8 <= bytes.len() {
        let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        if &bytes[pos..pos + 4] == b"data" {
            data = &bytes[pos + 8..(pos + 8 + len).min(bytes.len())];
            break;
        }
        pos += 8 + len + (len & 1);
    }
    let pcm = data.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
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
    let total =
        ((end.max(0) as usize).saturating_sub(head.pre_skip as usize) * ch).min(pcm.len() - skip.min(pcm.len()));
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
    let window: Vec<f32> = (0..WIN)
        .map(|j| 0.5 - 0.5 * ((2.0 * std::f64::consts::PI / (WIN - 1) as f64) * j as f64).cos() as f32)
        .collect();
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

pub enum Enc<'a> {
    Ffmpeg(&'a [&'a str]),
    Opusenc(&'a [&'a str]),
}

/// Encodes the test signal (`rate`, `channels`), decodes it both ways and checks the result; returns the quality.
pub fn case(name: &str, rate: u32, channels: usize, enc: Enc) -> Option<f64> {
    if !have("opusdec")
        || !have(match enc {
            Enc::Ffmpeg(_) => "ffmpeg",
            Enc::Opusenc(_) => "opusenc",
        })
    {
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
pub fn check(name: &str, ogg: &std::path::Path) -> Option<f64> {
    let file = read_ogg(&std::fs::read(ogg).unwrap());
    let (reference, ref_ranges) = opusdec(ogg);
    let (head, pcm, ranges) = decode_ogg(&file);
    let ch = head.channels as usize;
    let matched = ranges.iter().zip(&ref_ranges).filter(|(a, b)| a == b).count();
    let first_bad = ranges.iter().zip(&ref_ranges).position(|(a, b)| a != b);
    // Mode changes between packets (SILK-only, hybrid, CELT-only from the first stream's TOC).
    let mode = |p: &Vec<u8>| {
        if p[0] & 0x80 != 0 {
            2
        } else if p[0] & 0x60 == 0x60 {
            1
        } else {
            0
        }
    };
    let switches = file.packets[2..].windows(2).filter(|w| mode(&w[0]) != mode(&w[1])).count();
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
         mode switches {switches}, samples {}/{}",
        snr(&reference, &pcm),
        max_diff(&reference, &pcm),
        ref_ranges.len(),
        pcm.len(),
        reference.len()
    );
    if let Some(i) = reference.iter().zip(&pcm).position(|(a, b)| (a - b).abs() > 1e-3) {
        // Where the outputs part: the packet (counting from the pre-skip) and its neighbours' TOCs.
        let mut t = 0;
        let s = i / ch + head.pre_skip as usize;
        for (k, p) in file.packets[2..].iter().enumerate() {
            let n = kompoz_opus::OpusDecoder::packet_frames(p).unwrap_or(0);
            if t + n > s {
                let prev = if k > 0 { file.packets[k + 1][0] } else { 0 };
                println!(
                    "  first difference in packet {k} at sample {} of it (TOC {:#04x} after {prev:#04x})",
                    s - t,
                    p[0]
                );
                break;
            }
            t += n;
        }
    }
    assert_eq!(pcm.len(), reference.len(), "{name}: length");
    assert_eq!(ranges.len(), ref_ranges.len(), "{name}: packets");
    assert_eq!(first_bad, None, "{name}: final range");
    assert!(q >= 0.0, "{name}: quality {q}");
    Some(q)
}

/// What to do with a packet: decode it, conceal it (`frames` samples), or recover it from the next packet's FEC.
#[derive(Clone)]
pub enum Action {
    Decode(Vec<u8>),
    Lose(usize),
    Fec(Vec<u8>, usize),
}

/// The tests' libopus helper (tests/data/refdec.c), built with the installed C compiler and libopus; None (with
/// the reason printed) if they are missing.
pub fn refdec() -> Option<PathBuf> {
    let dir = tmp("refdec");
    let exe = dir.join("refdec");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/refdec.c");
    let out = Command::new("cc").arg("-O2").arg("-o").arg(&exe).arg(&src).arg("-lopus").output();
    match out {
        Ok(o) if o.status.success() => Some(exe),
        Ok(o) => {
            eprintln!("skipped: libopus's development files are missing: {}", String::from_utf8_lossy(&o.stderr));
            None
        }
        Err(e) => {
            eprintln!("skipped: no C compiler ({e})");
            None
        }
    }
}

/// A head for a single mono (1) or stereo (2) stream.
pub fn single(channels: usize) -> OpusHead {
    let mut head = OpusHead::stereo();
    if channels == 1 {
        head.channels = 1;
        head.coupled = 0;
        head.mapping = vec![0];
    }
    head
}

/// libopus's output (final range, samples) for each action on the streams `head` describes (no output gain;
/// channels in the mapping's order).
pub fn libopus(exe: &Path, name: &str, head: &OpusHead, actions: &[Action]) -> Vec<(u32, Vec<f32>)> {
    let channels = head.channels as usize;
    let dir = tmp("refdec");
    let input = dir.join(format!("{name}.in"));
    let output = dir.join(format!("{name}.out"));
    let mut w = vec![head.channels, head.streams, head.coupled];
    w.extend(&head.mapping);
    for a in actions {
        let (kind, frames, data): (u8, usize, &[u8]) = match a {
            Action::Decode(p) => (0, 0, p),
            Action::Lose(n) => (1, *n, &[]),
            Action::Fec(p, n) => (2, *n, p),
        };
        w.push(kind);
        w.extend_from_slice(&(frames as u32).to_le_bytes());
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(data);
    }
    std::fs::write(&input, w).unwrap();
    run(Command::new(exe).arg(&input).arg(&output));
    let bytes = std::fs::read(&output).unwrap();
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 8 <= bytes.len() {
        let rng = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap());
        let n = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize * channels;
        pos += 8;
        let pcm = bytes[pos..pos + 4 * n].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        pos += 4 * n;
        out.push((rng, pcm));
    }
    out
}

/// This decoder's output for the same actions.
pub fn ours(head: &OpusHead, actions: &[Action]) -> Vec<(u32, Vec<f32>)> {
    let mut dec = OpusDecoder::new(head).unwrap();
    actions
        .iter()
        .map(|a| {
            let mut pcm = Vec::new();
            let r = match a {
                Action::Decode(p) => dec.decode(p, &mut pcm),
                Action::Lose(n) => dec.conceal(*n, &mut pcm),
                Action::Fec(p, n) => dec.decode_fec(p, *n, &mut pcm),
            };
            r.unwrap();
            (dec.final_range(), pcm)
        })
        .collect()
}

/// The quality (`opus_compare`) of `test` against `reference` with `ch` channels: as stereo or mono, or for more
/// channels the worst of each channel compared alone.
pub fn quality(reference: &[f32], test: &[f32], ch: usize) -> f64 {
    if ch <= 2 {
        return opus_compare(reference, test, ch);
    }
    (0..ch)
        .map(|c| {
            let r: Vec<f32> = reference.iter().skip(c).step_by(ch).copied().collect();
            let t: Vec<f32> = test.iter().skip(c).step_by(ch).copied().collect();
            opus_compare(&r, &t, 1)
        })
        .fold(f64::MAX, f64::min)
}

/// Compares this decoder with libopus (the C helper) over `actions` on the streams `head` describes: the final
/// range of every decoded packet must match, the output must pass `opus_compare` (quality at least 0); returns
/// the quality.
pub fn compare(exe: &Path, name: &str, head: &OpusHead, actions: &[Action]) -> f64 {
    let ch = head.channels as usize;
    let reference = libopus(exe, name, head, actions);
    let mine = ours(head, actions);
    let mut first = None;
    let mut ranges = 0;
    let mut decoded = 0;
    for (i, (r, m)) in reference.iter().zip(&mine).enumerate() {
        let d = max_diff(&r.1, &m.1);
        let decode = matches!(actions[i], Action::Decode(_));
        decoded += decode as usize;
        ranges += (decode && r.0 == m.0) as usize;
        if (d > 1e-3 || r.1.len() != m.1.len() || (decode && r.0 != m.0)) && first.is_none() {
            let what = match &actions[i] {
                Action::Decode(p) => format!("decode, TOC {:#04x}", p[0]),
                Action::Lose(n) => format!("conceal {n}"),
                Action::Fec(p, n) => format!("FEC {n}, TOC {:#04x}", p[0]),
            };
            first = Some(format!("{i} ({what}): max diff {d:.2e}, samples {}/{}", m.1.len(), r.1.len()));
        }
    }
    let r: Vec<f32> = reference.iter().flat_map(|r| r.1.iter().copied()).collect();
    let m: Vec<f32> = mine.iter().flat_map(|r| r.1.iter().copied()).collect();
    let q = quality(&r, &m, ch);
    println!(
        "{name}: quality {q:.2}, SNR {:.1} dB, max diff {:.2e}, ranges {ranges}/{decoded}, first difference over 1e-3: \
         {}",
        snr(&r, &m),
        max_diff(&r, &m),
        first.unwrap_or_else(|| "none".into())
    );
    assert_eq!(r.len(), m.len(), "{name}: length");
    assert_eq!(ranges, decoded, "{name}: final ranges");
    assert!(q >= 0.0, "{name}: quality {q}");
    q
}

/// Decodes an Ogg Opus file with this decoder and with libopus through the C helper (for what opusdec can't
/// open, such as mapping family 255) and checks it as [`compare`] does.
pub fn check_libopus(name: &str, ogg: &Path) -> Option<f64> {
    let exe = refdec()?;
    let file = read_ogg(&std::fs::read(ogg).unwrap());
    let mut head = OpusHead::parse(&file.packets[0]).unwrap();
    head.output_gain_q8 = 0;
    let actions: Vec<Action> = file.packets[2..].iter().cloned().map(Action::Decode).collect();
    Some(compare(&exe, name, &head, &actions))
}
