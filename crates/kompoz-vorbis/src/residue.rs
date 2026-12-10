//! Residues (specification section 8): the spectral fine structure, vector quantized in partitions, each
//! partition classified, its classes' books applied in up to eight passes. Format 0 interleaves a partition's
//! vectors, format 1 lays them one after the other, format 2 codes the channels interleaved as one vector.

use crate::bits::BitReader;
use crate::codebook::Codebook;
use crate::{Error, Result};

/// A residue of the setup header.
pub(crate) struct Residue {
    pub kind: u8,
    begin: usize,
    end: usize,
    partition_size: usize,
    classifications: usize,
    classbook: u8,
    /// `classifications ^ partitions per codeword`: the class codewords allowed.
    class_values: u32,
    /// Each class's book of each pass.
    books: Vec<[Option<u8>; 8]>,
}

/// Buffers a residue decode needs (sized for the stream's largest).
#[derive(Default)]
pub(crate) struct ResidueScratch {
    classes: Vec<u8>,
    entries: Vec<u32>,
    vector: Vec<f32>,
}

impl ResidueScratch {
    /// Makes room for `residue` on `channels` channels of blocks of `half` spectral values.
    pub fn reserve(&mut self, residue: &Residue, books: &[Codebook], channels: usize, half: usize) {
        let vectors = if residue.kind == 2 { 1 } else { channels };
        let length = if residue.kind == 2 { half * channels } else { half };
        let partitions = residue.end.min(length).saturating_sub(residue.begin) / residue.partition_size;
        let classes = vectors * partitions;
        if self.classes.len() < classes {
            self.classes.resize(classes, 0);
        }
        if residue.kind == 0 {
            let min_dim = residue.books.iter().flatten().flatten().map(|&b| books[b as usize].dim).min().unwrap_or(1);
            // A partition longer than the vector is never decoded.
            let entries = residue.partition_size.min(length) / min_dim.max(1);
            if self.entries.len() < entries {
                self.entries.resize(entries, 0);
            }
        }
    }
}

impl Residue {
    /// Reads a residue configuration from the setup header.
    pub fn read(r: &mut BitReader, books: &[Codebook]) -> Result<Residue> {
        let rd = |r: &mut BitReader, n| r.read(n).ok_or(Error::Truncated);
        let kind = rd(r, 16)?;
        if kind > 2 {
            return Err(Error::Invalid("residue type"));
        }
        let begin = rd(r, 24)? as usize;
        let end = rd(r, 24)? as usize;
        let partition_size = rd(r, 24)? as usize + 1;
        let classifications = rd(r, 6)? as usize + 1;
        let classbook = rd(r, 8)? as u8;
        let mut cascade = Vec::with_capacity(classifications);
        for _ in 0..classifications {
            let low = rd(r, 3)?;
            let high = if rd(r, 1)? != 0 { rd(r, 5)? } else { 0 };
            cascade.push(high << 3 | low);
        }
        let mut residue_books = Vec::with_capacity(classifications);
        for &bits in &cascade {
            let mut passes = [None; 8];
            for (pass, slot) in passes.iter_mut().enumerate() {
                if bits >> pass & 1 != 0 {
                    let b = rd(r, 8)? as u8;
                    let book = books.get(b as usize).ok_or(Error::Invalid("residue book"))?;
                    if !book.has_values {
                        return Err(Error::Invalid("residue book without values"));
                    }
                    *slot = Some(b);
                }
            }
            residue_books.push(passes);
        }
        // libvorbis's check of the class book: its codewords must be able to name every combination of classes.
        let class = books.get(classbook as usize).ok_or(Error::Invalid("residue class book"))?;
        if class.dim < 1 {
            return Err(Error::Invalid("residue class book dimensions"));
        }
        let mut class_values = 1u64;
        for _ in 0..class.dim {
            class_values *= classifications as u64;
            if class_values > class.entries as u64 {
                return Err(Error::Invalid("residue class book too small"));
            }
        }
        Ok(Residue {
            kind: kind as u8,
            begin,
            end,
            partition_size,
            classifications,
            classbook,
            class_values: class_values as u32,
            books: residue_books,
        })
    }

    /// Decodes the residue of `channels` (indices into `spectra`, each `half` values, zeroed by the caller) whose
    /// `decode` flag is set (the others' floors are unused). Stops at the end of the packet, keeping what was
    /// decoded (as the specification says).
    pub fn decode(
        &self,
        r: &mut BitReader,
        books: &[Codebook],
        spectra: &mut [Vec<f32>],
        channels: &[usize],
        decode: &[bool],
        half: usize,
        scratch: &mut ResidueScratch,
    ) {
        if self.kind == 2 {
            if decode.iter().any(|&d| d) {
                self.decode_vectors(r, books, spectra, channels, half, scratch);
            }
            return;
        }
        let mut used = [0usize; 256];
        let mut count = 0;
        for (&c, &d) in channels.iter().zip(decode) {
            if d {
                used[count] = c;
                count += 1;
            }
        }
        if count > 0 {
            self.decode_vectors(r, books, spectra, &used[..count], half, scratch);
        }
    }

    /// Decodes the vectors of `channels` (one interleaved vector of all of them for format 2).
    fn decode_vectors(
        &self,
        r: &mut BitReader,
        books: &[Codebook],
        spectra: &mut [Vec<f32>],
        channels: &[usize],
        half: usize,
        scratch: &mut ResidueScratch,
    ) {
        let (vectors, length) = if self.kind == 2 { (1, half * channels.len()) } else { (channels.len(), half) };
        let end = self.end.min(length);
        if end <= self.begin {
            return;
        }
        let partitions = (end - self.begin) / self.partition_size;
        if partitions == 0 {
            return;
        }
        let classbook = &books[self.classbook as usize];
        let per_word = classbook.dim;
        let ResidueScratch { classes, entries, vector } = scratch;
        if classes.len() < vectors * partitions {
            classes.resize(vectors * partitions, 0);
        }
        let passes = self.books.iter().flatten().enumerate().filter(|(_, b)| b.is_some()).count();
        if passes == 0 {
            // No books: nothing to decode beyond the class words (which change nothing).
            return;
        }
        for pass in 0..8 {
            let mut i = 0;
            while i < partitions {
                if pass == 0 {
                    for j in 0..vectors {
                        let Some(mut word) = classbook.decode(r) else { return };
                        if word >= self.class_values {
                            return;
                        }
                        for k in (0..per_word).rev() {
                            if i + k < partitions {
                                classes[j * partitions + i + k] = (word % self.classifications as u32) as u8;
                            }
                            word /= self.classifications as u32;
                        }
                    }
                }
                let mut k = 0;
                while k < per_word && i < partitions {
                    for j in 0..vectors {
                        let class = classes[j * partitions + i] as usize;
                        let Some(b) = self.books[class][pass] else { continue };
                        let book = &books[b as usize];
                        let offset = self.begin + i * self.partition_size;
                        let ok = match self.kind {
                            0 => part0(
                                book,
                                r,
                                &mut spectra[channels[j]][offset..],
                                self.partition_size,
                                entries,
                                vector,
                            ),
                            1 => part1(book, r, &mut spectra[channels[j]][offset..], self.partition_size, vector),
                            _ => part2(book, r, spectra, channels, offset, self.partition_size, vector),
                        };
                        if !ok {
                            return;
                        }
                    }
                    i += 1;
                    k += 1;
                }
            }
        }
    }
}

/// Format 0: the partition's vectors interleaved (value `k` of vector `j` at `j + k * step`). As libvorbis does,
/// the partition's vectors are all decoded before any is added.
fn part0(
    book: &Codebook,
    r: &mut BitReader,
    out: &mut [f32],
    n: usize,
    entries: &mut Vec<u32>,
    vector: &mut Vec<f32>,
) -> bool {
    let step = n / book.dim;
    if entries.len() < step {
        entries.resize(step, 0);
    }
    for e in &mut entries[..step] {
        match book.decode(r) {
            Some(entry) => *e = entry,
            None => return false,
        }
    }
    for (j, &entry) in entries[..step].iter().enumerate() {
        let v = book.vector(entry, vector);
        for (k, &x) in v.iter().enumerate() {
            out[j + k * step] += x;
        }
    }
    true
}

/// Format 1: the partition's vectors one after the other.
fn part1(book: &Codebook, r: &mut BitReader, out: &mut [f32], n: usize, vector: &mut Vec<f32>) -> bool {
    let mut i = 0;
    while i < n {
        let Some(entry) = book.decode(r) else { return false };
        let v = book.vector(entry, vector);
        let take = v.len().min(n - i);
        for (o, &x) in out[i..i + take].iter_mut().zip(&v[..take]) {
            *o += x;
        }
        i += take;
    }
    true
}

/// Format 2: as format 1 on the channels' interleaved vector (position `p` is channel `p % channels`'s value
/// `p / channels`).
fn part2(
    book: &Codebook,
    r: &mut BitReader,
    spectra: &mut [Vec<f32>],
    channels: &[usize],
    offset: usize,
    n: usize,
    vector: &mut Vec<f32>,
) -> bool {
    let count = channels.len();
    let mut channel = offset % count;
    let mut index = offset / count;
    let mut i = 0;
    while i < n {
        let Some(entry) = book.decode(r) else { return false };
        let v = book.vector(entry, vector);
        let take = v.len().min(n - i);
        for &x in &v[..take] {
            spectra[channels[channel]][index] += x;
            channel += 1;
            if channel == count {
                channel = 0;
                index += 1;
            }
        }
        i += take;
    }
    true
}
