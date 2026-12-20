//! Streams no encoder setting makes, built from generated ones: hidden intra-only frames (libvpx's encoder makes
//! them only for spatial layers) and key frames that change the picture's size.

use kompoz_vpx::ivf::IvfReader;

/// The packets of an IVF file and its header (32 bytes).
pub fn packets(ivf: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let reader = IvfReader::new(ivf).unwrap();
    (ivf[..32].to_vec(), reader.map(|p| p.unwrap().data.to_vec()).collect())
}

/// An IVF file of `packets` (timestamps renumbered) with `header`'s fields otherwise.
pub fn ivf(header: &[u8], packets: &[Vec<u8>]) -> Vec<u8> {
    let mut out = header.to_vec();
    out[24..28].copy_from_slice(&(packets.len() as u32).to_le_bytes());
    for (i, p) in packets.iter().enumerate() {
        out.extend_from_slice(&(p.len() as u32).to_le_bytes());
        out.extend_from_slice(&(i as u64).to_le_bytes());
        out.extend_from_slice(p);
    }
    out
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn f(&mut self, n: usize) -> u32 {
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | ((self.data[self.pos >> 3] >> (7 - (self.pos & 7))) & 1) as u32;
            self.pos += 1;
        }
        v
    }
}

#[derive(Default)]
struct Writer {
    data: Vec<u8>,
    bits: usize,
}

impl Writer {
    fn put(&mut self, n: usize, v: u32) {
        for i in (0..n).rev() {
            if self.bits.is_multiple_of(8) {
                self.data.push(0);
            }
            let bit = ((v >> i) & 1) as u8;
            *self.data.last_mut().unwrap() |= bit << (7 - (self.bits % 8));
            self.bits += 1;
        }
    }

    fn copy(&mut self, r: &mut Reader, n: usize) -> u32 {
        let v = r.f(n);
        self.put(n, v);
        v
    }
}

/// Rewrites a key frame (not a superframe) of an error-resilient stream into a hidden intra-only frame that
/// refreshes the slots `refresh`. `reset_frame_context` `None` makes it error-resilient too; else it resets the
/// probability contexts as that says, and adapts and saves its probabilities (`refresh_frame_context`).
///
/// In an error-resilient stream every frame starts from the default probabilities and no frame's adaptation
/// carries over, so the intra-only frame decodes to the key frame's picture (each context still holds the
/// defaults when it reads them) and the frames after it still parse; they predict from it where they predicted
/// from the slots it refreshed.
pub fn key_to_intra_only(key: &[u8], refresh: u8, reset_frame_context: Option<u32>) -> Vec<u8> {
    let mut r = Reader { data: key, pos: 0 };
    let mut w = Writer::default();
    assert_eq!(w.copy(&mut r, 2), 2, "frame marker");
    let lo = w.copy(&mut r, 1);
    let hi = w.copy(&mut r, 1);
    let profile = (hi << 1) | lo;
    if profile == 3 {
        w.copy(&mut r, 1);
    }
    assert_eq!(r.f(1), 0, "show_existing_frame");
    assert_eq!(r.f(1), 0, "a key frame");
    r.f(1); // show_frame
    let key_error_resilient = r.f(1) == 1;
    w.put(1, 0); // show_existing_frame
    w.put(1, 1); // frame_type: non-key
    w.put(1, 0); // show_frame
    w.put(1, reset_frame_context.is_none() as u32); // error_resilient_mode
    w.put(1, 1); // intra_only
    if let Some(reset) = reset_frame_context {
        w.put(2, reset);
    }
    w.copy(&mut r, 24); // frame sync code
    // Colour configuration: intra-only frames of profile 0 have none (8-bit 4:2:0 BT.601).
    if profile == 0 {
        let cs = r.f(3);
        if cs != 7 {
            r.f(1);
        }
    } else {
        if profile >= 2 {
            w.copy(&mut r, 1);
        }
        let cs = w.copy(&mut r, 3);
        if cs != 7 {
            w.copy(&mut r, 1);
            if profile == 1 || profile == 3 {
                w.copy(&mut r, 3);
            }
        } else if profile == 1 || profile == 3 {
            w.copy(&mut r, 1);
        }
    }
    w.put(8, refresh as u32);
    let width = w.copy(&mut r, 16) + 1;
    w.copy(&mut r, 16);
    if w.copy(&mut r, 1) == 1 {
        w.copy(&mut r, 32);
    }
    // The rest of the header, as it is but for refresh_frame_context and frame_parallel_decoding_mode.
    if !key_error_resilient {
        r.f(2);
    }
    if reset_frame_context.is_some() {
        w.put(1, 1);
        w.put(1, 0);
    }
    w.copy(&mut r, 2); // frame_context_idx
    w.copy(&mut r, 9); // loop filter level, sharpness
    if w.copy(&mut r, 1) == 1 && w.copy(&mut r, 1) == 1 {
        for _ in 0..6 {
            if w.copy(&mut r, 1) == 1 {
                w.copy(&mut r, 7);
            }
        }
    }
    w.copy(&mut r, 8);
    for _ in 0..3 {
        if w.copy(&mut r, 1) == 1 {
            w.copy(&mut r, 5);
        }
    }
    if w.copy(&mut r, 1) == 1 {
        if w.copy(&mut r, 1) == 1 {
            for _ in 0..7 {
                if w.copy(&mut r, 1) == 1 {
                    w.copy(&mut r, 8);
                }
            }
            if w.copy(&mut r, 1) == 1 {
                for _ in 0..3 {
                    if w.copy(&mut r, 1) == 1 {
                        w.copy(&mut r, 8);
                    }
                }
            }
        }
        if w.copy(&mut r, 1) == 1 {
            w.copy(&mut r, 1);
            const BITS: [usize; 4] = [8, 6, 2, 0];
            const SIGNED: [bool; 4] = [true, true, false, false];
            for _ in 0..8 {
                for j in 0..4 {
                    if w.copy(&mut r, 1) == 1 {
                        w.copy(&mut r, BITS[j]);
                        if SIGNED[j] {
                            w.copy(&mut r, 1);
                        }
                    }
                }
            }
        }
    }
    // Tile information.
    let sb64_cols = (width as usize).div_ceil(64);
    let mut min_log2 = 0;
    while (64 << min_log2) < sb64_cols {
        min_log2 += 1;
    }
    let mut max_log2 = 1;
    while (sb64_cols >> max_log2) >= 4 {
        max_log2 += 1;
    }
    max_log2 -= 1;
    let mut log2 = min_log2;
    while log2 < max_log2 {
        if w.copy(&mut r, 1) == 1 {
            log2 += 1;
        } else {
            break;
        }
    }
    if w.copy(&mut r, 1) == 1 {
        w.copy(&mut r, 1);
    }
    w.copy(&mut r, 16); // header_size_in_bytes
    let mut out = w.data;
    out.extend_from_slice(&key[r.pos.div_ceil(8)..]);
    out
}

/// A one-byte frame showing reference slot `slot` (show_existing_frame) of a stream of profile `profile`.
pub fn show_existing(profile: u8, slot: u8) -> Vec<u8> {
    let mut w = Writer::default();
    w.put(2, 2);
    w.put(1, (profile & 1) as u32);
    w.put(1, (profile >> 1) as u32);
    if profile == 3 {
        w.put(1, 0);
    }
    w.put(1, 1);
    w.put(3, slot as u32);
    w.data
}

/// Whether a packet is a key frame (not a superframe).
pub fn is_key(packet: &[u8]) -> bool {
    let mut r = Reader { data: packet, pos: 0 };
    r.f(2);
    let profile = r.f(1) | (r.f(1) << 1);
    if profile == 3 {
        r.f(1);
    }
    r.f(1) == 0 && r.f(1) == 0
}
