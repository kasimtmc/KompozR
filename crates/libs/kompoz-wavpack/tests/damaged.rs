//! Damaged and hostile input never panics and never passes off wrong samples: every truncation of a packet is an
//! error; every single flipped bit is an error or (where it lands on what the decoder skips) the same samples; random
//! bytes behind valid headers, and random packets, are errors or samples, never a panic.

mod common;

use common::{Kind, Rng, packets, path, signal, wavpack_stream, write_wav};
use kompoz_wavpack::{BlockHeader, WavPackDecoder, stream_info};

/// A few small packets of several kinds, made by `wavpack` once (none without it).
fn samples() -> Vec<Vec<u8>> {
    static MADE: std::sync::OnceLock<Vec<Vec<u8>>> = std::sync::OnceLock::new();
    MADE.get_or_init(make).clone()
}

fn make() -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for (i, (channels, bits, args)) in [
        (2, 16, &["--blocksize=256"][..]),
        (1, 24, &["-hhx3", "--blocksize=200"][..]),
        (2, 16, &["-b3", "--blocksize=300"][..]),
        (3, 32, &["-x2", "--blocksize=128"][..]),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("damaged{i}");
        let src = signal(Kind::Mixed, channels, bits, 1500, i as u64);
        let wav = path(&name, "wav");
        write_wav(&wav, &src, channels, bits, 44100, false, (channels > 2).then_some(7));
        let Some(wv) = wavpack_stream(&name, &wav, args) else { return out };
        let bytes = std::fs::read(&wv).unwrap();
        out.extend(packets(&bytes).into_iter().skip(1).take(2).map(<[u8]>::to_vec));
    }
    out
}

fn decode(p: &[u8]) -> Result<Vec<i32>, kompoz_wavpack::Error> {
    let _ = stream_info(p);
    let mut out = Vec::new();
    let mut f = Vec::new();
    let _ = WavPackDecoder::new().decode(p, &mut f);
    WavPackDecoder::new().decode_i32(p, &mut out).map(|_| out)
}

#[test]
fn truncations_are_errors() {
    for p in samples() {
        assert!(decode(&p).is_ok());
        for len in 0..p.len() {
            assert!(decode(&p[..len]).is_err(), "a packet cut to {len} of {} bytes", p.len());
        }
    }
}

#[test]
fn flipped_bits_are_errors_or_the_same_samples() {
    for p in samples() {
        let good = decode(&p).unwrap();
        for bit in 0..p.len() * 8 {
            let mut d = p.clone();
            d[bit / 8] ^= 1 << (bit % 8);
            if let Ok(samples) = decode(&d) {
                assert_eq!(samples, good, "bit {bit} flipped gave other samples without an error");
            }
        }
    }
}

#[test]
fn random_data_never_panics() {
    let mut rng = Rng::new(42);
    let packets = samples();
    for round in 0..3000 {
        let mut d = match packets.get(round % packets.len().max(1)) {
            // (a valid header and sub-blocks' start, random after)
            Some(p) => {
                let mut d = p.clone();
                let from = 32 + (rng.next() as usize % (d.len() - 32));
                for b in &mut d[from..] {
                    *b = rng.next() as u8;
                }
                d
            }
            None => Vec::new(),
        };
        let _ = decode(&d);
        // (random sub-blocks behind a made-up header)
        let len = 32 + (rng.next() % 600) as usize;
        d.clear();
        d.extend(b"wvpk");
        d.extend(((len - 8) as u32).to_le_bytes());
        d.extend(0x410u16.to_le_bytes());
        d.extend([0, 0]);
        d.extend([0xFF; 4]);
        d.extend(0u32.to_le_bytes());
        d.extend(((rng.next() % 5000) as u32).to_le_bytes());
        d.extend(((rng.next() as u32) | 0x1800).to_le_bytes());
        d.extend((rng.next() as u32).to_le_bytes());
        while d.len() < len {
            d.push(rng.next() as u8);
        }
        assert!(BlockHeader::parse(&d).is_some());
        let _ = decode(&d);
    }
}
