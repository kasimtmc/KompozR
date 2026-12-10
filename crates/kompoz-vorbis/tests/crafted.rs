//! What libvorbis's encoder never makes, in streams a small encoder here writes: floor 0, residues 0 and 1 (and 2
//! beside them), several submaps, coupling steps over three channels, block sizes 64 and 8192, codebooks ordered,
//! sparse, of a single entry, with codewords longer than the decoder's table, lookup types 1 and 2 with and without
//! sequence. The packets are random but valid (some cut short, so their ends are decoded as the specification says);
//! the streams are written into Ogg files and decoded by libvorbis through ffmpeg, and ours must decode them as it
//! does.

// The encoder follows the specification's indexed notation, as the decoder does.
#![allow(clippy::needless_range_loop)]

mod common;

use kompoz_vorbis::VorbisDecoder;

/// A deterministic random source (xorshift).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

/// Vorbis's bit packing: least significant bit first.
#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    fn put(&mut self, value: u64, n: u32) {
        for i in 0..n {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if value >> i & 1 != 0 {
                *self.bytes.last_mut().unwrap() |= 1 << (self.bits % 8);
            }
            self.bits += 1;
        }
    }
}

fn ilog(x: u64) -> u32 {
    64 - x.leading_zeros()
}

/// The specification's float32 packing of `mantissa * 2^exponent`.
fn float32(mantissa: i32, exponent: i32) -> u64 {
    let sign = if mantissa < 0 { 1u64 << 31 } else { 0 };
    sign | ((exponent + 788) as u64) << 21 | mantissa.unsigned_abs() as u64
}

/// A codebook as the encoder knows it.
struct Book {
    dim: usize,
    lengths: Vec<u8>,
    /// Each entry's codeword (MSB first), as the specification assigns them.
    codes: Vec<u32>,
    ordered: bool,
    sparse: bool,
    /// (type, min, delta, value bits, sequence, multiplicands)
    lookup: Option<(u8, u64, u64, u32, bool, Vec<u32>)>,
}

impl Book {
    fn new(
        dim: usize,
        lengths: Vec<u8>,
        ordered: bool,
        sparse: bool,
        lookup: Option<(u8, u64, u64, u32, bool, Vec<u32>)>,
    ) -> Book {
        // The specification's assignment, by brute force: each entry in order takes the lowest codeword of its
        // length that no codeword taken is a prefix of (nor has it as a prefix).
        let mut taken: Vec<(u32, u8)> = Vec::new();
        let mut codes = vec![0; lengths.len()];
        for (e, &l) in lengths.iter().enumerate() {
            if l == 0 {
                continue;
            }
            let code = (0..1u64 << l)
                .map(|c| c as u32)
                .find(|&c| {
                    taken.iter().all(|&(t, tl)| {
                        let common = tl.min(l);
                        (t >> (tl - common)) != (c >> (l - common))
                    })
                })
                .expect("lengths over-full");
            taken.push((code, l));
            codes[e] = code;
        }
        Book { dim, lengths, codes, ordered, sparse, lookup }
    }

    fn used(&self) -> Vec<usize> {
        (0..self.lengths.len()).filter(|&e| self.lengths[e] > 0).collect()
    }

    fn write(&self, w: &mut BitWriter) {
        w.put(0x56_4342, 24);
        w.put(self.dim as u64, 16);
        w.put(self.lengths.len() as u64, 24);
        w.put(self.ordered as u64, 1);
        if self.ordered {
            let mut current = 0;
            let mut length = self.lengths[0];
            w.put(length as u64 - 1, 5);
            while current < self.lengths.len() {
                let number = self.lengths[current..].iter().take_while(|&&l| l == length).count();
                w.put(number as u64, ilog((self.lengths.len() - current) as u64));
                current += number;
                length += 1;
            }
        } else {
            w.put(self.sparse as u64, 1);
            for &l in &self.lengths {
                if self.sparse {
                    w.put((l > 0) as u64, 1);
                    if l > 0 {
                        w.put(l as u64 - 1, 5);
                    }
                } else {
                    w.put(l as u64 - 1, 5);
                }
            }
        }
        match &self.lookup {
            None => w.put(0, 4),
            Some((kind, min, delta, bits, sequence, multiplicands)) => {
                w.put(*kind as u64, 4);
                w.put(*min, 32);
                w.put(*delta, 32);
                w.put(*bits as u64 - 1, 4);
                w.put(*sequence as u64, 1);
                for &m in multiplicands {
                    w.put(m as u64, *bits);
                }
            }
        }
    }

    /// Writes a random used entry's codeword.
    fn symbol(&self, w: &mut BitWriter, rng: &mut Random) -> usize {
        let used = self.used();
        let e = used[rng.below(used.len() as u64) as usize];
        self.symbol_of(w, e);
        e
    }

    fn symbol_of(&self, w: &mut BitWriter, e: usize) {
        let (code, l) = (self.codes[e], self.lengths[e]);
        if self.used().len() == 1 {
            // A single entry's codeword: any bits of its length.
            w.put(0, l as u32);
            return;
        }
        for i in (0..l).rev() {
            w.put((code >> i & 1) as u64, 1);
        }
    }
}

/// Lengths of a complete tree of `n` leaves: a chain `chain` deep, the rest balanced, shuffled.
fn complete_lengths(n: usize, chain: usize, rng: &mut Random) -> Vec<u8> {
    let mut leaves = vec![0u8];
    for _ in 0..chain.min(n - 1) {
        let deepest = *leaves.iter().max().unwrap();
        let at = leaves.iter().rposition(|&l| l == deepest).unwrap();
        leaves[at] += 1;
        leaves.push(deepest + 1);
    }
    while leaves.len() < n {
        let shallowest = *leaves.iter().min().unwrap();
        let at = leaves.iter().position(|&l| l == shallowest).unwrap();
        leaves[at] += 1;
        leaves.push(shallowest + 1);
    }
    for i in (1..leaves.len()).rev() {
        leaves.swap(i, rng.below(i as u64 + 1) as usize);
    }
    leaves
}

struct Floor1 {
    classes: Vec<(usize, u32, usize, [i32; 4])>, // (dim, subclass bits, master book, subbooks)
    partitions: Vec<usize>,
    multiplier: u32,
    range_bits: u32,
    xs: Vec<u32>,
}

enum Floor {
    Zero { order: usize, books: Vec<usize> },
    One(Floor1),
}

struct Residue {
    kind: u16,
    begin: usize,
    end: usize,
    partition_size: usize,
    classifications: usize,
    classbook: usize,
    books: Vec<[Option<usize>; 8]>,
}

struct Mapping {
    submaps: Vec<(usize, usize)>,
    mux: Vec<usize>,
    coupling: Vec<(usize, usize)>,
}

struct Stream {
    channels: usize,
    block_bits: (u32, u32),
    books: Vec<Book>,
    floors: Vec<Floor>,
    residues: Vec<Residue>,
    mappings: Vec<Mapping>,
    modes: Vec<(bool, usize)>,
}

impl Stream {
    fn new(channels: usize, block_bits: (u32, u32), rng: &mut Random) -> Stream {
        let long_half = 1usize << (block_bits.1 - 1);
        let short_half = 1usize << (block_bits.0 - 1);
        // Book 0: floor 0 line spectral pairs, 2 values of 4 levels, sequence: increasing coefficients about
        // pi/9 apart (a stable filter's, so the curve stays finite).
        let b0 = Book::new(
            2,
            vec![4; 16],
            false,
            false,
            Some((1, float32(629146, -21), float32(1006633, -25), 2, true, vec![0, 1, 2, 3])),
        );
        // Book 1: residue classes, 3 classifications 2 to a codeword; lengths ordered.
        let b1 = Book::new(2, vec![3, 3, 3, 3, 3, 3, 3, 4, 4], true, false, None);
        // Book 2: 4 values of -1, 0, 1 (lattice), 81 entries, codewords up to 16 bits.
        let b2 = Book::new(
            4,
            complete_lengths(81, 14, rng),
            false,
            false,
            Some((1, float32(-1, 0), float32(1, 0), 2, false, vec![0, 1, 2])),
        );
        // Book 3: 2 values each listed (tessellated), sparse: 25 of 32 entries used.
        let mut lengths = complete_lengths(25, 4, rng);
        for _ in 0..7 {
            let at = rng.below(lengths.len() as u64 + 1) as usize;
            lengths.insert(at, 0);
        }
        let multiplicands = (0..64).map(|_| rng.below(16) as u32).collect();
        let b3 = Book::new(2, lengths, false, true, Some((2, float32(-2, 0), float32(1, -2), 4, false, multiplicands)));
        // Book 4: scalar, 8 levels with sequence.
        let b4 = Book::new(
            1,
            complete_lengths(8, 3, rng),
            false,
            false,
            Some((1, float32(-3, -2), float32(1, -3), 3, true, (0..8).collect())),
        );
        // Book 5: floor 1 class (master) book, 4 entries.
        let b5 = Book::new(1, vec![2, 2, 2, 2], false, false, None);
        // Book 6: floor 1 values, 64 entries.
        let b6 = Book::new(1, complete_lengths(64, 9, rng), false, true, None);
        // Book 7: a single entry.
        let b7 = Book::new(1, vec![1], false, false, None);
        // Book 8: floor 0 coefficients, 3 values listed with sequence (order 8 is not a multiple of 3).
        let mut l8 = vec![5u8; 27];
        for l in l8.iter_mut().take(5) {
            *l = 4;
        }
        // 5/16 + 22/32 = 1.
        let multiplicands = (0..27 * 3).map(|_| rng.below(4) as u32).collect();
        let b8 = Book::new(
            3,
            l8,
            false,
            false,
            Some((2, float32(629146, -21), float32(1006633, -25), 2, true, multiplicands)),
        );
        // Book 9: as book 8, its coefficients about pi/6 apart (for order 5).
        let multiplicands = (0..27 * 3).map(|_| rng.below(4) as u32).collect();
        let b9 = Book::new(
            3,
            (0..27).map(|i| if i % 5 == 0 && i < 25 { 4 } else { 5 }).collect(),
            false,
            false,
            Some((2, float32(1048576, -21), float32(1006633, -25), 2, true, multiplicands)),
        );
        let books = vec![b0, b1, b2, b3, b4, b5, b6, b7, b8, b9];

        let floor1 = |range_bits: u32, rng: &mut Random| {
            let classes = vec![(3, 2, 5, [-1, 6, 7, 6]), (2, 0, 0, [6, -1, -1, -1]), (1, 1, 5, [7, 6, -1, -1])];
            let partitions = vec![0, 1, 2, 0, 1];
            let posts: usize = partitions.iter().map(|&p: &usize| classes[p].0).sum();
            let mut xs: Vec<u32> = Vec::new();
            while xs.len() < posts {
                let x = 1 + rng.below((1 << range_bits) - 1) as u32;
                if !xs.contains(&x) {
                    xs.push(x);
                }
            }
            Floor::One(Floor1 { classes, partitions, multiplier: 1 + rng.below(4) as u32, range_bits, xs })
        };
        let floors = vec![
            Floor::Zero { order: 8, books: vec![0, 8] },
            floor1(block_bits.1 - 1, rng),
            floor1(block_bits.0 - 1, rng),
            Floor::Zero { order: 5, books: vec![9] },
        ];
        let residue = |kind: u16, begin: usize, end: usize, partition_size: usize| Residue {
            kind,
            begin,
            end,
            partition_size,
            classifications: 3,
            classbook: 1,
            books: vec![
                [None; 8],
                [Some(2), None, None, None, None, None, None, None],
                [Some(3), Some(2), None, Some(4), None, None, None, None],
            ],
        };
        let residues = vec![
            residue(0, 0, long_half, 8),
            residue(1, 16, 3000.min(long_half), 12),
            residue(2, 6, long_half * channels - 10, 6),
            residue(0, 2, short_half - 3, 4),
        ];
        let pairs = |channels: usize| -> Vec<(usize, usize)> {
            match channels {
                1 => vec![],
                2 => vec![(0, 1)],
                _ => vec![(1, 2), (0, 2)],
            }
        };
        let two = (channels > 1) as usize + 1;
        let mappings = vec![
            Mapping { submaps: vec![(2, 0)], mux: vec![0; channels], coupling: pairs(channels) },
            Mapping { submaps: vec![(0, 0)], mux: vec![0; channels], coupling: pairs(channels.min(2)) },
            Mapping {
                submaps: (0..two).map(|s| [(1, 1), (0, 2)][s]).collect(),
                mux: (0..channels).map(|c| c % two).collect(),
                coupling: pairs(channels),
            },
            Mapping {
                submaps: vec![(3, 3), (2, 1)],
                mux: (0..channels).map(|c| (c + 1) % 2).collect(),
                coupling: vec![],
            },
            Mapping { submaps: vec![(1, 2)], mux: vec![0; channels], coupling: pairs(channels) },
        ];
        let modes = vec![(false, 0), (true, 1), (true, 2), (false, 3), (true, 4)];
        Stream { channels, block_bits, books, floors, residues, mappings, modes }
    }

    fn ident(&self) -> Vec<u8> {
        let mut p = vec![1];
        p.extend_from_slice(b"vorbis");
        p.extend_from_slice(&0u32.to_le_bytes());
        p.push(self.channels as u8);
        p.extend_from_slice(&44100u32.to_le_bytes());
        p.extend_from_slice(&[0; 12]);
        p.push((self.block_bits.1 << 4 | self.block_bits.0) as u8);
        p.push(1);
        p
    }

    fn comment(&self) -> Vec<u8> {
        let mut p = vec![3];
        p.extend_from_slice(b"vorbis");
        let vendor = b"kompoz-vorbis crafted";
        p.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
        p.extend_from_slice(vendor);
        let comments: [&[u8]; 2] = [b"TITLE=Crafted", b"NOEQUALS"];
        p.extend_from_slice(&(comments.len() as u32).to_le_bytes());
        for c in comments {
            p.extend_from_slice(&(c.len() as u32).to_le_bytes());
            p.extend_from_slice(c);
        }
        p.push(1);
        p
    }

    fn setup(&self) -> Vec<u8> {
        let mut w = BitWriter::default();
        w.bytes.push(5);
        w.bytes.extend_from_slice(b"vorbis");
        w.bits = 7 * 8;
        w.put(self.books.len() as u64 - 1, 8);
        for b in &self.books {
            b.write(&mut w);
        }
        w.put(0, 6);
        w.put(0, 16);
        w.put(self.floors.len() as u64 - 1, 6);
        for f in &self.floors {
            match f {
                Floor::Zero { order, books } => {
                    w.put(0, 16);
                    w.put(*order as u64, 8);
                    w.put(44100, 16);
                    w.put(256, 16);
                    w.put(6, 6);
                    w.put(40, 8);
                    w.put(books.len() as u64 - 1, 4);
                    for &b in books {
                        w.put(b as u64, 8);
                    }
                }
                Floor::One(f) => {
                    w.put(1, 16);
                    w.put(f.partitions.len() as u64, 5);
                    for &p in &f.partitions {
                        w.put(p as u64, 4);
                    }
                    for &(dim, sub, master, subbooks) in &f.classes {
                        w.put(dim as u64 - 1, 3);
                        w.put(sub as u64, 2);
                        if sub > 0 {
                            w.put(master as u64, 8);
                        }
                        for &s in &subbooks[..1 << sub] {
                            w.put((s + 1) as u64, 8);
                        }
                    }
                    w.put(f.multiplier as u64 - 1, 2);
                    w.put(f.range_bits as u64, 4);
                    for &x in &f.xs {
                        w.put(x as u64, f.range_bits);
                    }
                }
            }
        }
        w.put(self.residues.len() as u64 - 1, 6);
        for r in &self.residues {
            w.put(r.kind as u64, 16);
            w.put(r.begin as u64, 24);
            w.put(r.end as u64, 24);
            w.put(r.partition_size as u64 - 1, 24);
            w.put(r.classifications as u64 - 1, 6);
            w.put(r.classbook as u64, 8);
            for books in &r.books {
                let cascade: u64 = (0..8).filter(|&p| books[p].is_some()).map(|p| 1 << p).sum();
                w.put(cascade & 7, 3);
                w.put((cascade > 7) as u64, 1);
                if cascade > 7 {
                    w.put(cascade >> 3, 5);
                }
            }
            for books in &r.books {
                for b in books.iter().flatten() {
                    w.put(*b as u64, 8);
                }
            }
        }
        w.put(self.mappings.len() as u64 - 1, 6);
        for m in &self.mappings {
            w.put(0, 16);
            w.put((m.submaps.len() > 1) as u64, 1);
            if m.submaps.len() > 1 {
                w.put(m.submaps.len() as u64 - 1, 4);
            }
            w.put(!m.coupling.is_empty() as u64, 1);
            if !m.coupling.is_empty() {
                w.put(m.coupling.len() as u64 - 1, 8);
                for &(a, b) in &m.coupling {
                    w.put(a as u64, ilog(self.channels as u64 - 1));
                    w.put(b as u64, ilog(self.channels as u64 - 1));
                }
            }
            w.put(0, 2);
            if m.submaps.len() > 1 {
                for &x in &m.mux {
                    w.put(x as u64, 4);
                }
            }
            for &(floor, residue) in &m.submaps {
                w.put(0, 8);
                w.put(floor as u64, 8);
                w.put(residue as u64, 8);
            }
        }
        w.put(self.modes.len() as u64 - 1, 6);
        for &(long, mapping) in &self.modes {
            w.put(long as u64, 1);
            w.put(0, 16);
            w.put(0, 16);
            w.put(mapping as u64, 8);
        }
        w.put(1, 1);
        w.bytes
    }

    /// A random audio packet of mode `mode` between blocks `previous` and `next` (long or not).
    fn packet(&self, mode: usize, previous: bool, next: bool, rng: &mut Random) -> Vec<u8> {
        let mut w = BitWriter::default();
        w.put(0, 1);
        w.put(mode as u64, ilog(self.modes.len() as u64 - 1));
        let (long, mapping) = self.modes[mode];
        if long {
            w.put(previous as u64, 1);
            w.put(next as u64, 1);
        }
        let half = 1usize << (if long { self.block_bits.1 } else { self.block_bits.0 } - 1);
        let m = &self.mappings[mapping];
        let mut used = vec![false; self.channels];
        for ch in 0..self.channels {
            let floor = &self.floors[m.submaps[m.mux[ch]].0];
            used[ch] = !rng.chance(15);
            match floor {
                Floor::Zero { order, books } => {
                    if !used[ch] {
                        w.put(0, 6);
                        continue;
                    }
                    w.put(10 + rng.below(30), 6);
                    let b = rng.below(books.len() as u64) as usize;
                    w.put(b as u64, ilog(books.len() as u64));
                    let book = &self.books[books[b]];
                    for _ in 0..order.div_ceil(book.dim) {
                        book.symbol(&mut w, rng);
                    }
                }
                Floor::One(f) => {
                    w.put(used[ch] as u64, 1);
                    if !used[ch] {
                        continue;
                    }
                    let range = [256, 128, 86, 64][f.multiplier as usize - 1];
                    let bits = ilog(range - 1);
                    w.put(rng.below(range / 2) + range / 4, bits);
                    w.put(rng.below(range / 2) + range / 4, bits);
                    for &p in &f.partitions {
                        let (dim, sub, master, subbooks) = f.classes[p];
                        let mut cval = if sub > 0 { self.books[master].symbol(&mut w, rng) } else { 0 };
                        for _ in 0..dim {
                            let book = subbooks[cval & ((1 << sub) - 1)];
                            cval >>= sub;
                            if book >= 0 {
                                let book = &self.books[book as usize];
                                // Mostly small corrections: values from the start of the book.
                                let e = if rng.chance(70) {
                                    rng.below(8) as usize
                                } else {
                                    rng.below(book.lengths.len() as u64) as usize
                                };
                                let e = if book.lengths.get(e) == Some(&0) || e >= book.lengths.len() {
                                    book.used()[0]
                                } else {
                                    e
                                };
                                book.symbol_of(&mut w, e);
                            }
                        }
                    }
                }
            }
        }
        let mut decode = used.clone();
        for &(a, b) in &m.coupling {
            let any = decode[a] || decode[b];
            decode[a] = any;
            decode[b] = any;
        }
        for (s, &(_, r)) in m.submaps.iter().enumerate() {
            let r = &self.residues[r];
            let chans: Vec<usize> = (0..self.channels).filter(|&c| m.mux[c] == s).collect();
            let (vectors, length) = if r.kind == 2 {
                if !chans.iter().any(|&c| decode[c]) {
                    continue;
                }
                (1, half * chans.len())
            } else {
                (chans.iter().filter(|&&c| decode[c]).count(), half)
            };
            let end = r.end.min(length);
            if end <= r.begin || vectors == 0 {
                continue;
            }
            let partitions = (end - r.begin) / r.partition_size;
            let mut classes = vec![0usize; vectors * partitions];
            for c in classes.iter_mut() {
                *c = rng.below(r.classifications as u64) as usize;
            }
            for pass in 0..8 {
                let mut i = 0;
                while i < partitions {
                    if pass == 0 {
                        for j in 0..vectors {
                            let c0 = classes[j * partitions + i];
                            let c1 = if i + 1 < partitions { classes[j * partitions + i + 1] } else { 0 };
                            self.books[r.classbook].symbol_of(&mut w, c0 * 3 + c1);
                        }
                    }
                    for _ in 0..2 {
                        if i >= partitions {
                            break;
                        }
                        for j in 0..vectors {
                            if let Some(b) = r.books[classes[j * partitions + i]][pass] {
                                let book = &self.books[b];
                                // Format 0 takes whole vectors; formats 1 and 2 a last one in part.
                                let count = if r.kind == 0 {
                                    r.partition_size / book.dim
                                } else {
                                    r.partition_size.div_ceil(book.dim)
                                };
                                for _ in 0..count {
                                    book.symbol(&mut w, rng);
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
        }
        let mut bytes = w.bytes;
        // Some packets end early: their ends decode as the specification says.
        if rng.chance(8) && bytes.len() > 4 {
            let keep = 2 + rng.below(bytes.len() as u64 - 2) as usize;
            bytes.truncate(keep);
        }
        bytes
    }
}

/// Writes a stream of `packets` audio packets, decodes it with ours and libvorbis, and compares.
fn check(name: &str, channels: usize, block_bits: (u32, u32), packets: usize, seed: u64) {
    if !common::ffmpeg() {
        eprintln!("ffmpeg with libvorbis is not installed: {name} skipped");
        return;
    }
    let mut rng = Random(seed);
    let stream = Stream::new(channels, block_bits, &mut rng);
    let headers = [stream.ident(), stream.comment(), stream.setup()];
    let mut decoder = VorbisDecoder::new(&headers[0], &headers[1], &headers[2]).expect("our decoder takes the headers");
    assert_eq!(decoder.comments().vendor, "kompoz-vorbis crafted");
    assert_eq!(decoder.comments().get("title"), Some("Crafted"));
    assert_eq!(decoder.comments().comments[1], ("NOEQUALS".to_string(), String::new()));
    let modes: Vec<usize> = (0..packets).map(|_| rng.below(stream.modes.len() as u64) as usize).collect();
    let mut ogg: Vec<(Vec<u8>, i64)> = headers.iter().map(|h| (h.clone(), 0)).collect();
    let mut ours = Vec::new();
    let mut granule = 0i64;
    let sizes = (1usize << block_bits.0, 1usize << block_bits.1);
    for i in 0..packets {
        let long = |m: usize| stream.modes[m].0;
        let previous = i > 0 && long(modes[i - 1]);
        let next = i + 1 < packets && long(modes[i + 1]);
        let packet = stream.packet(modes[i], previous, next, &mut rng);
        let size = if long(modes[i]) { sizes.1 } else { sizes.0 };
        assert_eq!(decoder.packet_block_size(&packet), Some(size));
        let frames = decoder.decode(&packet, &mut ours).unwrap();
        if i > 0 {
            let p = if previous { sizes.1 } else { sizes.0 };
            assert_eq!(frames, p / 4 + size / 4);
        } else {
            assert_eq!(frames, 0);
        }
        granule += frames as i64;
        ogg.push((packet, granule));
    }
    let path = common::dir().join(format!("{name}.ogg"));
    std::fs::write(&path, common::ogg_file(&ogg)).unwrap();
    let _ = std::fs::remove_file(path.with_extension("libvorbis.f32"));
    let reference = common::reference(&path, channels);
    let c = common::compare(&ours, &reference, channels);
    let relative = c.max_difference / c.peak.max(1.0);
    println!(
        "{name}: {channels} ch blocks {}/{}, {} frames (offset {}), max difference {:.2e} ({:.2e} of the peak {:.1}), SNR {:.1} dB",
        sizes.0, sizes.1, c.frames, c.offset, c.max_difference, relative, c.peak, c.snr
    );
    assert!(c.peak > 0.0 && ours.iter().all(|v| v.is_finite()), "{name}: silent or not finite");
    assert!(c.frames + 1 >= ours.len() / channels * 9 / 10, "{name}: libvorbis decoded only {} frames", c.frames);
    assert!(relative < 1e-5, "{name}: differs from libvorbis");
}

#[test]
fn floor0_and_residues_three_channels() {
    check("crafted-3ch-64-8192", 3, (6, 13), 120, 0x1234_5678);
}

#[test]
fn floor0_and_residues_stereo() {
    check("crafted-2ch-128-1024", 2, (7, 10), 200, 0x9e37_79b9);
}

#[test]
fn floor0_and_residues_mono() {
    check("crafted-1ch-256-2048", 1, (8, 11), 200, 0xdead_beef);
}

#[test]
fn floor0_and_residues_equal_blocks() {
    check("crafted-2ch-512-512", 2, (9, 9), 150, 0x0bad_cafe);
}

/// The crafted streams' setup headers and packets damaged (bit flips, truncations): floor 0 and residues 0 and 1
/// meet broken data too. They decode or fail; they never panic. (No ffmpeg needed.)
#[test]
fn damaged_crafted_streams_never_panic() {
    let rounds: usize = std::env::var("KOMPOZ_VORBIS_FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
    let mut rng = Random(0xc0ff_ee11);
    for (channels, bits) in [(3, (6, 13)), (1, (8, 11)), (2, (7, 10))] {
        let stream = Stream::new(channels, bits, &mut rng);
        let headers = [stream.ident(), stream.comment(), stream.setup()];
        let packets: Vec<Vec<u8>> = (0..40)
            .map(|i| {
                let mode = rng.below(stream.modes.len() as u64) as usize;
                stream.packet(mode, i % 2 == 0, i % 3 == 0, &mut rng)
            })
            .collect();
        for round in 0..rounds {
            let mut setup = headers[2].clone();
            if round % 4 != 0 {
                for _ in 0..1 + rng.below(3) {
                    let at = 7 + rng.below(setup.len() as u64 - 7) as usize;
                    setup[at] ^= 1 << rng.below(8);
                }
            }
            let Ok(mut decoder) = VorbisDecoder::new(&headers[0], &headers[1], &setup) else { continue };
            let mut out = Vec::new();
            for p in &packets {
                let mut p = p.clone();
                match rng.below(3) {
                    0 => p.truncate(rng.below(p.len() as u64 + 1) as usize),
                    1 => {
                        let at = rng.below(p.len() as u64) as usize;
                        p[at] ^= 1 << rng.below(8);
                    }
                    _ => {}
                }
                let _ = decoder.decode(&p, &mut out);
                let _ = decoder.packet_block_size(&p);
            }
        }
    }
}
