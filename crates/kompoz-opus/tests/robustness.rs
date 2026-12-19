//! Damaged and made-up data never panics: real packets truncated and with bits flipped, random packets of every
//! TOC, random headers, and concealment and FEC calls in between, on mono, stereo and multistream decoders.

mod common;

use common::*;
use kompoz_opus::{OpusDecoder, OpusHead};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }

    fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n.max(1)
    }
}

/// Real packets of every mode (when ffmpeg is installed).
fn real_packets() -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if !have("ffmpeg") {
        return out;
    }
    let dir = tmp("robustness");
    for (i, (ch, args)) in [
        (2, &["-application", "lowdelay", "-b:a", "96k", "-frame_duration", "5"][..]),
        (1, &["-application", "voip", "-b:a", "12k", "-frame_duration", "60"]),
        (2, &["-application", "voip", "-b:a", "40k", "-fec", "1", "-packet_loss", "10"]),
        (2, &["-b:a", "20k"]),
        (1, &["-application", "lowdelay", "-b:a", "256k"]),
    ]
    .into_iter()
    .enumerate()
    {
        let wav = dir.join(format!("{i}.wav"));
        let ogg = dir.join(format!("{i}.opus"));
        write_wav(&wav, 48000, ch, &signal(48000, ch, 1.5));
        ffmpeg_encode(&wav, &ogg, args);
        out.extend(read_ogg(&std::fs::read(&ogg).unwrap()).packets.into_iter().skip(2));
    }
    out
}

fn decoders() -> Vec<OpusDecoder> {
    let mut mono = OpusHead::stereo();
    mono.channels = 1;
    mono.coupled = 0;
    mono.mapping = vec![0];
    let surround = OpusHead {
        version: 1,
        channels: 6,
        pre_skip: 0,
        input_sample_rate: 48000,
        output_gain_q8: 0,
        mapping_family: 1,
        streams: 4,
        coupled: 2,
        mapping: vec![0, 4, 1, 2, 3, 5],
    };
    [mono, OpusHead::stereo(), surround].iter().map(|h| OpusDecoder::new(h).unwrap()).collect()
}

/// Feeds a packet to every decoder (decode, and now and then FEC or concealment first); outputs must be finite.
fn feed(decs: &mut [OpusDecoder], p: &[u8], rng: &mut Rng, out: &mut Vec<f32>) {
    for d in decs.iter_mut() {
        out.clear();
        match rng.below(16) {
            0 => {
                let _ = d.decode_fec(p, 120 * (1 + rng.below(48)), out);
            }
            1 => {
                let _ = d.conceal(120 * (1 + rng.below(48)), out);
            }
            2 => d.reset(),
            _ => {}
        }
        let _ = d.decode(p, out);
        let _ = OpusDecoder::packet_frames(p);
        assert!(out.iter().all(|v| v.is_finite()), "non-finite output for {p:02x?}");
    }
}

#[test]
fn damaged_packets() {
    let packets = real_packets();
    let mut rng = Rng(1);
    let mut decs = decoders();
    let mut out = Vec::new();
    for (i, p) in packets.iter().enumerate() {
        // Whole, then truncated at a few lengths, then with a few bits flipped.
        feed(&mut decs, p, &mut rng, &mut out);
        if i % 3 == 0 {
            for _ in 0..3 {
                let len = rng.below(p.len());
                feed(&mut decs, &p[..len], &mut rng, &mut out);
            }
        }
        let mut q = p.clone();
        for _ in 0..1 + rng.below(4) {
            let bit = rng.below(q.len() * 8);
            q[bit / 8] ^= 1 << (bit % 8);
        }
        feed(&mut decs, &q, &mut rng, &mut out);
    }
}

#[test]
fn random_packets() {
    let mut rng = Rng(7);
    let mut decs = decoders();
    let mut out = Vec::new();
    // Under Miri (thousands of times slower) fewer: its run is over the decoder's MDCT and its AVX2 dispatch.
    let count = if cfg!(miri) { 16 } else { 3000 };
    for i in 0..count {
        let len = match i % 4 {
            0 => rng.below(8),
            1 => rng.below(64),
            2 => rng.below(400),
            _ => rng.below(1600),
        };
        let mut p: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if let Some(t) = p.first_mut() {
            // Every TOC byte in turn.
            *t = (i % 256) as u8;
        }
        feed(&mut decs, &p, &mut rng, &mut out);
    }
}

#[test]
fn random_headers() {
    let mut rng = Rng(3);
    for i in 0..20000 {
        let len = rng.below(40);
        let mut h: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if i % 2 == 0 && len >= 8 {
            h[..8].copy_from_slice(b"OpusHead");
            if len > 18 {
                h[8] = 1;
                h[18] = [0, 1, 255, 2, 3][i % 5];
            }
        }
        if let Ok(head) = OpusHead::parse(&h) {
            let mut d = OpusDecoder::new(&head).unwrap();
            let mut out = Vec::new();
            let _ = d.decode(&[0xFC, 0xFF, 0xFE], &mut out);
            assert_eq!(out.len() % head.channels as usize, 0);
        }
        if let Ok(head) = OpusHead::from_dops(&h) {
            let _ = OpusDecoder::new(&head);
        }
    }
}
