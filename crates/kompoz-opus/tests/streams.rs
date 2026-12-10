//! Streams no single encoder setting makes, checked against libopus (opusdec) as the conformance tests are: mode
//! switches between packets of different encodes, multichannel layouts (mapping families 1 and 255), packets
//! repacked into every frame packing with padding, and an output gain.

mod common;

use common::*;
use kompoz_opus::{OpusDecoder, OpusHead};

/// The test signal encoded with each of `settings` (all with `channels`), as Ogg files' packets.
fn encodes(name: &str, channels: usize, settings: &[&[&str]]) -> Option<Vec<Ogg>> {
    if !have("ffmpeg") || !have("opusdec") {
        return None;
    }
    let dir = tmp("streams");
    let wav = dir.join(format!("{name}.wav"));
    write_wav(&wav, 48000, channels, &signal(48000, channels, 6.0));
    let mut out = Vec::new();
    for (i, args) in settings.iter().enumerate() {
        let ogg = dir.join(format!("{name}-{i}.opus"));
        ffmpeg_encode(&wav, &ogg, args);
        out.push(read_ogg(&std::fs::read(&ogg).unwrap()));
    }
    Some(out)
}

#[test]
fn mode_switches() {
    for ch in [1, 2] {
        let name = format!("switch-{ch}");
        let Some(files) = encodes(
            &name,
            ch,
            &[
                &["-application", "lowdelay", "-b:a", "64k"],
                &["-application", "voip", "-b:a", "8k", "-cutoff", "4000"],
                &["-application", "voip", "-b:a", "32k"],
                &["-application", "lowdelay", "-b:a", "96k", "-frame_duration", "10"],
                &["-application", "voip", "-b:a", "12k", "-cutoff", "6000"],
                &["-application", "voip", "-b:a", "16k", "-frame_duration", "10"],
                &["-application", "lowdelay", "-b:a", "48k", "-frame_duration", "5"],
                &["-application", "voip", "-b:a", "24k", "-frame_duration", "60"],
                &["-application", "lowdelay", "-b:a", "32k", "-frame_duration", "2.5"],
                &["-b:a", "20k"],
            ],
        ) else {
            return;
        };
        // Packets in turns of 120 ms from each encode, in the order above and then backwards, so that each mode
        // follows every other.
        let mut packets = vec![files[0].packets[0].clone(), files[0].packets[1].clone()];
        let mut time = 0usize;
        let order: Vec<usize> = (0..files.len()).chain((0..files.len()).rev()).chain(0..files.len()).collect();
        let total = 6 * 48000 - 2 * 5760;
        let mut turn = 0;
        while time < total {
            let f = &files[order[turn % order.len()]];
            let mut t = 0;
            for p in &f.packets[2..] {
                let n = OpusDecoder::packet_frames(p).unwrap();
                if t >= time && t < time + 5760 {
                    packets.push(p.clone());
                }
                t += n;
            }
            time += 5760;
            turn += 1;
        }
        let ogg = tmp("streams").join(format!("{name}.opus"));
        write_ogg(&ogg, &packets);
        check(&name, &ogg);
    }
}

#[test]
fn natural_switches_and_stereo_changes() {
    // libopus's own mode decisions over speech and music at middle bit rates (with redundant frames at the
    // switches), and mono packets in a stereo stream.
    let Some(files) = encodes(
        "natural",
        2,
        &[&["-b:a", "18k"], &["-b:a", "22k", "-frame_duration", "10"], &["-b:a", "28k", "-vbr", "off"]],
    ) else {
        return;
    };
    for (i, f) in files.iter().enumerate() {
        let ogg = tmp("streams").join(format!("natural-{i}-copy.opus"));
        write_ogg(&ogg, &f.packets);
        check(&format!("natural-{i}"), &ogg);
    }
    let Some(mono) = encodes("natural-mono", 1, &[&["-b:a", "24k"]]) else { return };
    let mut packets = files[0].packets[..2].to_vec();
    for (i, p) in files[0].packets[2..].iter().enumerate() {
        packets.push(if (i / 20) % 2 == 1 { mono[0].packets.get(i + 2).unwrap_or(p).clone() } else { p.clone() });
    }
    let ogg = tmp("streams").join("stereo-mono.opus");
    write_ogg(&ogg, &packets);
    check("stereo-mono", &ogg);
}

#[test]
fn multichannel() {
    if !have("ffmpeg") || !have("opusdec") || !have("opusenc") {
        return;
    }
    let dir = tmp("streams");
    for (name, ch, family, args) in [
        ("5.1-family1", 6, 1, &["-b:a", "256k"][..]),
        ("7.1-family1", 8, 1, &["-b:a", "320k"]),
        ("4ch-family255", 4, 255, &["-b:a", "128k"]),
    ] {
        let wav = dir.join(format!("{name}.wav"));
        write_wav(&wav, 48000, ch, &signal(48000, ch, 4.0));
        let ogg = dir.join(format!("{name}.opus"));
        let fam = family.to_string();
        let mut a = args.to_vec();
        a.extend(["-mapping_family", &fam]);
        ffmpeg_encode(&wav, &ogg, &a);
        if family == 255 {
            check_libopus(name, &ogg);
        } else {
            check(name, &ogg);
        }
    }
    // opusenc's 3, 4 and 5 channels and 7.1 (its own surround analysis), and a silent channel (index 255)
    // written into a family-255 head.
    for ch in [3, 4, 5] {
        let name = format!("{ch}ch-opusenc");
        let wav = dir.join(format!("{name}.wav"));
        write_wav(&wav, 48000, ch, &signal(48000, ch, 4.0));
        let ogg = dir.join(format!("{name}.opus"));
        opusenc(&wav, &ogg, &["--bitrate", "128"]);
        check(&name, &ogg);
    }
    let wav = dir.join("7.1-opusenc.wav");
    write_wav(&wav, 48000, 8, &signal(48000, 8, 4.0));
    let ogg = dir.join("7.1-opusenc.opus");
    opusenc(&wav, &ogg, &["--bitrate", "256"]);
    check("7.1-opusenc", &ogg);
    let mut file = read_ogg(&std::fs::read(&ogg).unwrap());
    let head = OpusHead::parse(&file.packets[0]).unwrap();
    let mut h = file.packets[0][..19].to_vec();
    h[9] = 9;
    h[18] = 255;
    h.extend([head.streams, head.coupled]);
    h.extend(&head.mapping);
    h.push(255);
    file.packets[0] = h;
    let ogg = dir.join("9ch-family255-silent.opus");
    write_ogg(&ogg, &file.packets);
    check_libopus("9ch-family255-silent", &ogg);
}

/// A packet's frames (as `opus_packet_parse` gives them) and its TOC byte.
fn frames(p: &[u8]) -> (u8, Vec<Vec<u8>>) {
    let toc = p[0];
    let size = |d: &[u8]| if d[0] < 252 { (d[0] as usize, 1) } else { (d[0] as usize + 4 * d[1] as usize, 2) };
    match toc & 3 {
        0 => (toc, vec![p[1..].to_vec()]),
        1 => {
            let h = (p.len() - 1) / 2;
            (toc, vec![p[1..1 + h].to_vec(), p[1 + h..].to_vec()])
        }
        2 => {
            let (s, b) = size(&p[1..]);
            (toc, vec![p[1 + b..1 + b + s].to_vec(), p[1 + b + s..].to_vec()])
        }
        _ => {
            let count = (p[1] & 0x3F) as usize;
            let mut pos = 2;
            let mut pad = 0;
            if p[1] & 0x40 != 0 {
                loop {
                    let v = p[pos] as usize;
                    pos += 1;
                    pad += if v == 255 { 254 } else { v };
                    if v != 255 {
                        break;
                    }
                }
            }
            let end = p.len() - pad;
            let mut sizes = Vec::new();
            if p[1] & 0x80 != 0 {
                for _ in 0..count - 1 {
                    let (s, b) = size(&p[pos..]);
                    pos += b;
                    sizes.push(s);
                }
                sizes.push(end - pos - sizes.iter().sum::<usize>());
            } else {
                sizes = vec![(end - pos) / count; count];
            }
            let mut out = Vec::new();
            for s in sizes {
                out.push(p[pos..pos + s].to_vec());
                pos += s;
            }
            (toc, out)
        }
    }
}

fn put_size(out: &mut Vec<u8>, s: usize) {
    if s < 252 {
        out.push(s as u8);
    } else {
        out.push((252 + (s & 3)) as u8);
        out.push(((s - 252) >> 2) as u8);
    }
}

/// `frames` packed as code 3 (VBR unless all sizes match, with `pad` bytes of padding).
fn code3(toc: u8, frames: &[Vec<u8>], pad: usize) -> Vec<u8> {
    let cbr = frames.iter().all(|f| f.len() == frames[0].len());
    let mut out =
        vec![(toc & !3) | 3, frames.len() as u8 | if cbr { 0 } else { 0x80 } | if pad > 0 { 0x40 } else { 0 }];
    if pad > 0 {
        let mut left = pad;
        // Each padding byte value v adds v bytes (255 adds 254 and continues).
        loop {
            if left > 254 {
                out.push(255);
                left -= 254;
            } else {
                out.push(left as u8);
                break;
            }
        }
    }
    let pad_total: usize = pad;
    if !cbr {
        for f in &frames[..frames.len() - 1] {
            put_size(&mut out, f.len());
        }
    }
    for f in frames {
        out.extend_from_slice(f);
    }
    out.extend(std::iter::repeat_n(0u8, pad_total));
    out
}

#[test]
fn frame_packings_padding_and_gain() {
    let Some(files) = encodes(
        "packing",
        2,
        &[
            &["-b:a", "64k", "-frame_duration", "10"],
            &["-application", "voip", "-b:a", "20k", "-frame_duration", "20"],
            &["-application", "lowdelay", "-b:a", "96k", "-frame_duration", "2.5"],
        ],
    ) else {
        return;
    };
    for (fi, f) in files.iter().enumerate() {
        // Pairs of packets as code 1 (when the same size), code 2, and groups of up to 6 as code 3 with padding.
        let mut packets = f.packets[..2].to_vec();
        let audio = &f.packets[2..];
        let mut i = 0;
        let mut k = 0;
        while i < audio.len() {
            let (toc, fr) = frames(&audio[i]);
            let one = fr.len() == 1;
            let n = OpusDecoder::packet_frames(&audio[i]).unwrap();
            let group = if one { (5760 / n).clamp(1, 6) } else { 1 };
            let mut all: Vec<Vec<u8>> = fr;
            let mut j = i + 1;
            while j < audio.len() && all.len() < group && audio[j][0] == audio[i][0] {
                all.extend(frames(&audio[j]).1);
                j += 1;
            }
            let p = match (all.len(), k % 3) {
                (2, 0) if all[0].len() == all[1].len() => {
                    let mut p = vec![(toc & !3) | 1];
                    p.extend(&all[0]);
                    p.extend(&all[1]);
                    p
                }
                (2, 1) => {
                    let mut p = vec![(toc & !3) | 2];
                    put_size(&mut p, all[0].len());
                    p.extend(&all[0]);
                    p.extend(&all[1]);
                    p
                }
                (1, _) if k % 2 == 0 => {
                    let mut p = vec![toc & !3];
                    p.extend(&all[0]);
                    p
                }
                _ => code3(toc, &all, [0, 1, 300, 600][k % 4]),
            };
            packets.push(p);
            i = j;
            k += 1;
        }
        // An output gain of -6 dB in the header (opusdec applies it as this decoder does).
        packets[0][16..18].copy_from_slice(&(-6i16 * 256).to_le_bytes());
        let ogg = tmp("streams").join(format!("packing-{fi}.opus"));
        write_ogg(&ogg, &packets);
        check(&format!("packing-{fi}"), &ogg);
    }
}

#[test]
fn headers() {
    let head = OpusHead::parse(&[
        b'O', b'p', b'u', b's', b'H', b'e', b'a', b'd', 1, 6, 0x38, 0x01, 0x80, 0xBB, 0, 0, 0x00, 0x01, 1, 4, 2, 0, 4,
        1, 2, 3, 5,
    ])
    .unwrap();
    assert_eq!(head.channels, 6);
    assert_eq!(head.pre_skip, 312);
    assert_eq!(head.input_sample_rate, 48000);
    assert_eq!(head.output_gain_q8, 256);
    assert_eq!((head.mapping_family, head.streams, head.coupled), (1, 4, 2));
    assert_eq!(head.mapping, [0, 4, 1, 2, 3, 5]);
    let dops = [0, 2, 0x01, 0x38, 0, 0, 0xBB, 0x80, 0xFF, 0x00, 0];
    let d = OpusHead::from_dops(&dops).unwrap();
    assert_eq!((d.channels, d.pre_skip, d.input_sample_rate, d.output_gain_q8), (2, 312, 48000, -256));
    assert_eq!((d.streams, d.coupled, d.mapping.clone()), (1, 1, vec![0, 1]));
    assert_eq!(OpusHead::stereo().channels, 2);
    assert!(OpusHead::parse(b"OpusHead").is_err());
    assert!(OpusHead::parse(b"OpusHeax\x01\x02\0\0\0\0\0\0\0\0\0").is_err());
    let mut bad = b"OpusHead\x01\x03\0\0\0\0\0\0\0\0\0".to_vec();
    assert!(OpusHead::parse(&bad).is_err(), "family 0 with 3 channels");
    bad[9] = 2;
    bad[8] = 0x10;
    assert!(matches!(OpusHead::parse(&bad), Err(kompoz_opus::Error::Unsupported(_))));
    let dec = OpusDecoder::new(&head).unwrap();
    assert_eq!((dec.channels(), dec.sample_rate()), (6, 48000));
}
