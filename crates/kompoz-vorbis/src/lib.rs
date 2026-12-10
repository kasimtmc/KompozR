//! KompozR's own Vorbis decoder, written in Rust from the Vorbis I specification (Xiph.Org, "Vorbis I
//! specification"), with no C code. It is what KompozR's media engine plays
//! Vorbis sound with (in Ogg, Matroska and WebM) where the platform has no decoder of its own.
//!
//! [`VorbisDecoder`] takes the stream's three header packets (identification, comment, setup) and then decodes
//! every audio packet to interleaved `f32` samples:
//!
//! - The setup header in full: codebooks with every lookup type (none, lattice and tessellated vector
//!   quantization), floors 0 (line spectral pairs on a Bark scale) and 1 (piecewise linear), residues 0, 1 and 2,
//!   mappings with submaps and channel coupling steps, modes.
//! - Both block sizes (64 to 8192 samples) and the window shapes between long and short blocks; the inverse MDCT
//!   is computed through a quarter-size complex FFT whose loops the compiler vectorizes (with an AVX2 copy on
//!   x86-64 where the CPU has it).
//! - Any channel count (1 to 255) and any sample rate. The specification's channel layouts of 1 to 8 channels come
//!   out in WAVE order (FL FR FC LFE BL BR SL SR, as WAVEFORMATEXTENSIBLE's masks order them): 3 channels L C R
//!   as L R C, 5.1 L C R BL BR LFE as FL FR FC LFE BL BR, 6.1 and 7.1 likewise. Other counts come out as coded.
//! - The comment header's vendor string and `KEY=value` comments ([`VorbisComments`]), for the player's metadata.
//!
//! Damaged or hostile packets never panic: a header that breaks the format's rules is an [`Error`]; an audio
//! packet that ends early decodes as far as it goes, as the specification says.
//!
//! The output follows libvorbis's float decode to rounding: the same integer steps for floor 1, the same mixture
//! of single and double precision for floor 0 and the codebooks' values, a transform as exact as single precision
//! allows. The tests encode tones, noise, silence, transients and mixtures with libvorbis (qualities -1 to 10, bit
//! rates from 16 to 500 kbit/s, 1 to 8 channels in ffmpeg's layouts, rates from 8 kHz to 192 kHz, block sizes
//! 256 to 4096) and with ffmpeg's own Vorbis encoder, decode them with libvorbis through ffmpeg and compare sample
//! by sample: the largest difference in any of them is 6e-7 of full scale (signal-to-noise ratios of 130 dB).
//! Floor 0 and residues 0 and 1, which libvorbis's encoder never makes, are checked on streams a small encoder in
//! the tests writes (with block sizes 64 to 8192, three channels coupled, several submaps, every codebook kind,
//! packets cut short), against libvorbis decoding the same streams: within 7e-7 of their peak.
//!
//! Decoding is allocation-free once the decoder is made (but for growing the caller's output) and some hundred
//! times faster than real time (`examples/bench.rs`: a stereo 44.1 kHz stream about 950 times on one core of a
//! desktop x86-64, a 5.1 48 kHz one about 350 times).
//!
//! Where it comes from: the specification, and libvorbis 1.3.7 where the output is to match libvorbis's to
//! rounding (floor 0's `toBARK` and `vorbis_lsp_to_curve`, floor 1's `render_point` and `render_line`, the block
//! overlap, the residue class book check), which follow libvorbis's code. libvorbis is under the BSD 3-Clause
//! License of the Xiph.Org Foundation; its text and the copyright notice are in KompozR's NOTICE file, which must go
//! with any copy of this crate, as source or built.

// Codec code follows the specification's indexed notation (loops over sample, partition and channel indices into
// several arrays at once) and passes a block's many parts to its stages.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]

mod bits;
mod codebook;
mod floor;
mod mdct;
mod residue;
mod simd;

use bits::{BitReader, ilog};
use codebook::Codebook;
use floor::{Floor, FloorData};
use mdct::Imdct;
use residue::{Residue, ResidueScratch};

/// Why a header or packet could not be decoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The data ends before the header (or the packet's mode) does.
    Truncated,
    /// The data breaks the format's rules.
    Invalid(&'static str),
    /// A feature this decoder does not know (another version of Vorbis).
    Unsupported(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Truncated => f.write_str("truncated Vorbis header or packet"),
            Error::Invalid(what) => write!(f, "invalid Vorbis stream: {what}"),
            Error::Unsupported(what) => write!(f, "unsupported Vorbis stream: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// A result of this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Whether `packet` is a Vorbis header packet: its type (1 identification, 3 comment, 5 setup), else `None`.
pub fn is_vorbis_header(packet: &[u8]) -> Option<u8> {
    match packet {
        [t @ (1 | 3 | 5), b'v', b'o', b'r', b'b', b'i', b's', ..] => Some(*t),
        _ => None,
    }
}

/// The comment header: the encoder's vendor string and the user comments.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct VorbisComments {
    /// The encoder's vendor string (e.g. `Xiph.Org libVorbis I 20200704 (Reducing Environment)`).
    pub vendor: String,
    /// The comments in their order, each split at its first `=`: `("TITLE", "...")`. The key keeps its case (keys
    /// are case-insensitive: compare with [`str::eq_ignore_ascii_case`], as [`VorbisComments::get`] does); a
    /// comment without `=` has an empty value. `METADATA_BLOCK_PICTURE` (a base64 FLAC picture block) is kept as
    /// its text.
    pub comments: Vec<(String, String)>,
}

impl VorbisComments {
    /// The value of the first comment named `key` (compared case-insensitively).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.comments.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
    }

    fn read(packet: &[u8]) -> Result<VorbisComments> {
        if is_vorbis_header(packet) != Some(3) {
            return Err(Error::Invalid("not a comment header"));
        }
        let mut at = 7usize;
        let mut take = |len: usize| -> Result<&[u8]> {
            let bytes = packet.get(at..at.checked_add(len).ok_or(Error::Truncated)?).ok_or(Error::Truncated)?;
            at += len;
            Ok(bytes)
        };
        let u32_at = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
        let vendor_length = u32_at(take(4)?);
        let vendor = String::from_utf8_lossy(take(vendor_length)?).into_owned();
        let count = u32_at(take(4)?);
        let mut comments = Vec::new();
        for _ in 0..count {
            let len = u32_at(take(4)?);
            let text = String::from_utf8_lossy(take(len)?).into_owned();
            let (key, value) = match text.split_once('=') {
                Some((k, v)) => (k.to_string(), v.to_string()),
                None => (text, String::new()),
            };
            comments.push((key, value));
        }
        // The framing bit is not checked: the comments are read whatever follows them.
        Ok(VorbisComments { vendor, comments })
    }
}

struct Mapping {
    /// (magnitude, angle) channel pairs.
    coupling: Vec<(u8, u8)>,
    /// Each channel's submap.
    mux: Vec<u8>,
    /// Each submap's (floor, residue).
    submaps: Vec<(u8, u8)>,
}

#[derive(Clone, Copy)]
struct Mode {
    long: bool,
    mapping: u8,
}

/// The source channel of each WAVE-ordered output channel for the specification's layouts of 1 to 8 channels.
fn wave_order(channels: usize) -> Vec<usize> {
    match channels {
        3 => vec![0, 2, 1],
        5 => vec![0, 2, 1, 3, 4],
        6 => vec![0, 2, 1, 5, 3, 4],
        7 => vec![0, 2, 1, 6, 5, 3, 4],
        8 => vec![0, 2, 1, 7, 5, 6, 3, 4],
        _ => (0..channels).collect(),
    }
}

/// A Vorbis stream's decoder.
pub struct VorbisDecoder {
    sample_rate: u32,
    channels: usize,
    block_sizes: [usize; 2],
    bitrates: [i32; 3],
    comments: VorbisComments,
    books: Vec<Codebook>,
    floors: Vec<Floor>,
    residues: Vec<Residue>,
    mappings: Vec<Mapping>,
    modes: Vec<Mode>,
    mode_bits: u32,
    order: Vec<usize>,
    imdct: [Imdct; 2],
    /// The rising half of each block size's window (`n/2` values).
    windows: [Vec<f32>; 2],
    /// Each channel's spectrum (`n/2` values of the largest block).
    spectra: Vec<Vec<f32>>,
    /// Each channel's second half of the last block's inverse MDCT, not windowed yet.
    overlap: Vec<Vec<f32>>,
    /// The last block's size flag; `None` before the first block (and after a reset).
    previous: Option<bool>,
    floor_data: Vec<FloorData>,
    residue_scratch: ResidueScratch,
    vector_scratch: Vec<f32>,
    /// The inverse MDCT's output.
    time: Vec<f32>,
}

impl std::fmt::Debug for VorbisDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VorbisDecoder")
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .field("block_sizes", &self.block_sizes)
            .finish_non_exhaustive()
    }
}

impl VorbisDecoder {
    /// A decoder from the stream's three header packets.
    pub fn new(ident: &[u8], comment: &[u8], setup: &[u8]) -> Result<VorbisDecoder> {
        // The identification header.
        if is_vorbis_header(ident) != Some(1) {
            return Err(Error::Invalid("not an identification header"));
        }
        if ident.len() < 30 {
            return Err(Error::Truncated);
        }
        let u32_at = |at: usize| u32::from_le_bytes([ident[at], ident[at + 1], ident[at + 2], ident[at + 3]]);
        if u32_at(7) != 0 {
            return Err(Error::Unsupported("Vorbis version"));
        }
        let channels = ident[11] as usize;
        let sample_rate = u32_at(12);
        let bitrates = [u32_at(16) as i32, u32_at(20) as i32, u32_at(24) as i32];
        let block_sizes = [1usize << (ident[28] & 15), 1usize << (ident[28] >> 4)];
        if channels == 0 || sample_rate == 0 {
            return Err(Error::Invalid("no channels or no sample rate"));
        }
        if block_sizes[0] < 64 || block_sizes[1] > 8192 || block_sizes[0] > block_sizes[1] {
            return Err(Error::Invalid("block sizes"));
        }
        if ident[29] & 1 == 0 {
            return Err(Error::Invalid("identification header framing"));
        }
        let comments = VorbisComments::read(comment)?;

        // The setup header.
        if is_vorbis_header(setup) != Some(5) {
            return Err(Error::Invalid("not a setup header"));
        }
        let mut r = BitReader::new(&setup[7..]);
        let r = &mut r;
        let rd = |r: &mut BitReader, n| r.read(n).ok_or(Error::Truncated);
        let count = rd(r, 8)? + 1;
        let mut books = Vec::with_capacity(count as usize);
        let mut budget = codebook::MAX_TOTAL_ENTRIES;
        for _ in 0..count {
            books.push(Codebook::read(r, &mut budget)?);
        }
        let count = rd(r, 6)? + 1;
        for _ in 0..count {
            if rd(r, 16)? != 0 {
                return Err(Error::Invalid("time domain transform"));
            }
        }
        let count = rd(r, 6)? + 1;
        let mut floors = Vec::with_capacity(count as usize);
        for _ in 0..count {
            floors.push(Floor::read(r, &books, block_sizes)?);
        }
        let count = rd(r, 6)? + 1;
        let mut residues = Vec::with_capacity(count as usize);
        for _ in 0..count {
            residues.push(Residue::read(r, &books)?);
        }
        let count = rd(r, 6)? + 1;
        let mut mappings = Vec::with_capacity(count as usize);
        for _ in 0..count {
            if rd(r, 16)? != 0 {
                return Err(Error::Invalid("mapping type"));
            }
            let submaps = if rd(r, 1)? != 0 { rd(r, 4)? + 1 } else { 1 };
            let mut coupling = Vec::new();
            if rd(r, 1)? != 0 {
                let steps = rd(r, 8)? + 1;
                let bits = ilog(channels as u32 - 1);
                for _ in 0..steps {
                    let magnitude = rd(r, bits)? as usize;
                    let angle = rd(r, bits)? as usize;
                    if magnitude == angle || magnitude >= channels || angle >= channels {
                        return Err(Error::Invalid("coupling channels"));
                    }
                    coupling.push((magnitude as u8, angle as u8));
                }
            }
            if rd(r, 2)? != 0 {
                return Err(Error::Invalid("mapping reserved bits"));
            }
            let mut mux = vec![0u8; channels];
            if submaps > 1 {
                for m in mux.iter_mut() {
                    *m = rd(r, 4)? as u8;
                    if *m as u32 >= submaps {
                        return Err(Error::Invalid("mapping submap"));
                    }
                }
            }
            let mut maps = Vec::with_capacity(submaps as usize);
            for _ in 0..submaps {
                rd(r, 8)?;
                let floor = rd(r, 8)?;
                let residue = rd(r, 8)?;
                if floor as usize >= floors.len() || residue as usize >= residues.len() {
                    return Err(Error::Invalid("mapping floor or residue"));
                }
                maps.push((floor as u8, residue as u8));
            }
            mappings.push(Mapping { coupling, mux, submaps: maps });
        }
        let count = rd(r, 6)? + 1;
        let mut modes = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let long = rd(r, 1)? != 0;
            if rd(r, 16)? != 0 || rd(r, 16)? != 0 {
                return Err(Error::Invalid("mode window or transform type"));
            }
            let mapping = rd(r, 8)?;
            if mapping as usize >= mappings.len() {
                return Err(Error::Invalid("mode mapping"));
            }
            modes.push(Mode { long, mapping: mapping as u8 });
        }
        if rd(r, 1)? == 0 {
            return Err(Error::Invalid("setup header framing"));
        }

        let window = |n: usize| -> Vec<f32> {
            let half = n / 2;
            (0..half)
                .map(|i| {
                    let x = (i as f64 + 0.5) / half as f64 * std::f64::consts::FRAC_PI_2;
                    (std::f64::consts::FRAC_PI_2 * x.sin().powi(2)).sin() as f32
                })
                .collect()
        };
        let half = block_sizes[1] / 2;
        let mut residue_scratch = ResidueScratch::default();
        for residue in &residues {
            residue_scratch.reserve(residue, &books, channels, half);
        }
        let max_order = floors.iter().map(Floor::max_order).max().unwrap_or(0);
        let max_dim = books.iter().filter(|b| b.has_values).map(|b| b.dim).max().unwrap_or(0);
        Ok(VorbisDecoder {
            sample_rate,
            channels,
            block_sizes,
            bitrates,
            comments,
            books,
            floors,
            residues,
            mappings,
            modes,
            mode_bits: ilog(count - 1),
            order: wave_order(channels),
            imdct: [Imdct::new(block_sizes[0]), Imdct::new(block_sizes[1])],
            windows: [window(block_sizes[0]), window(block_sizes[1])],
            spectra: vec![vec![0.0; half]; channels],
            overlap: vec![vec![0.0; half]; channels],
            previous: None,
            floor_data: (0..channels).map(|_| FloorData::new(max_order)).collect(),
            residue_scratch,
            vector_scratch: Vec::with_capacity(max_dim),
            time: vec![0.0; block_sizes[1]],
        })
    }

    /// A decoder from the three headers Xiph-laced into one buffer (Matroska's and WebM's `CodecPrivate`): the
    /// packet count less one (2), the first two packets' sizes (each a run of 255s and a last byte below 255),
    /// then the packets.
    pub fn from_xiph_laced(config: &[u8]) -> Result<VorbisDecoder> {
        let (&count, mut rest) = config.split_first().ok_or(Error::Truncated)?;
        if count != 2 {
            return Err(Error::Invalid("Xiph lacing of other than three headers"));
        }
        let mut sizes = [0usize; 2];
        for size in &mut sizes {
            loop {
                let (&b, tail) = rest.split_first().ok_or(Error::Truncated)?;
                rest = tail;
                *size += b as usize;
                if b < 255 {
                    break;
                }
            }
        }
        if sizes[0] + sizes[1] > rest.len() {
            return Err(Error::Truncated);
        }
        let (ident, rest) = rest.split_at(sizes[0]);
        let (comment, setup) = rest.split_at(sizes[1]);
        VorbisDecoder::new(ident, comment, setup)
    }

    /// The comment header's vendor string and comments.
    pub fn comments(&self) -> &VorbisComments {
        &self.comments
    }

    /// The sample rate in Hz.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The number of channels (1 to 255).
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// The short and long block sizes in samples (powers of two, 64 to 8192).
    pub fn block_sizes(&self) -> (usize, usize) {
        (self.block_sizes[0], self.block_sizes[1])
    }

    /// The identification header's bit rates in bits per second (maximum, nominal, minimum): hints, each `None`
    /// when not set.
    pub fn bitrates(&self) -> [Option<u32>; 3] {
        self.bitrates.map(|b| (b > 0).then_some(b as u32))
    }

    /// The packet's block size in samples (from its mode), without decoding it; `None` for a packet that is not
    /// an audio packet of this stream. A demuxer's granule arithmetic: a packet after one of block size `p`
    /// gives `p/4 + n/4` samples.
    pub fn packet_block_size(&self, packet: &[u8]) -> Option<usize> {
        let mut r = BitReader::new(packet);
        if r.read(1)? != 0 {
            return None;
        }
        let mode = self.modes.get(r.read(self.mode_bits)? as usize)?;
        Some(self.block_sizes[mode.long as usize])
    }

    /// Forgets the last block (after a seek): the next packet gives no samples, as the stream's first does.
    pub fn reset(&mut self) {
        self.previous = None;
    }

    /// Decodes one audio packet, appending its samples to `out` interleaved (nominal range -1 to 1, not
    /// clipped), the channels in WAVE order for the specification's layouts of 1 to 8 channels; returns the
    /// number of sample frames appended. The first packet after [`VorbisDecoder::new`] or
    /// [`VorbisDecoder::reset`] gives none (it only starts the overlap), as the specification says; each later one
    /// gives a quarter of the previous block and a quarter of its own. An empty packet gives nothing and changes
    /// nothing. The container trims the stream's first and last samples by its granule positions.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize> {
        if packet.is_empty() {
            return Ok(0);
        }
        let mut r = BitReader::new(packet);
        if r.read(1) != Some(0) {
            return Err(Error::Invalid("not an audio packet"));
        }
        let mode = r.read(self.mode_bits).ok_or(Error::Truncated)? as usize;
        let mode = *self.modes.get(mode).ok_or(Error::Invalid("mode number"))?;
        let long = mode.long;
        if long {
            // The neighbors' window flags: the window follows the blocks actually decoded, as libvorbis's does.
            r.read(2).ok_or(Error::Truncated)?;
        }
        let n = self.block_sizes[long as usize];
        let half = n / 2;
        let mapping = &self.mappings[mode.mapping as usize];

        // Floors.
        for ch in 0..self.channels {
            let floor = &self.floors[mapping.submaps[mapping.mux[ch] as usize].0 as usize];
            floor.decode(&mut r, &self.books, &mut self.floor_data[ch], &mut self.vector_scratch);
        }
        // A coupled pair is decoded if either channel's floor is used.
        let mut decode = [false; 256];
        for ch in 0..self.channels {
            decode[ch] = self.floor_data[ch].used;
        }
        for &(m, a) in &mapping.coupling {
            let any = decode[m as usize] || decode[a as usize];
            decode[m as usize] = any;
            decode[a as usize] = any;
        }
        // Residues, submap by submap.
        for spectrum in &mut self.spectra {
            spectrum[..half].fill(0.0);
        }
        for (submap, &(_, residue)) in mapping.submaps.iter().enumerate() {
            let mut channels = [0usize; 256];
            let mut flags = [false; 256];
            let mut count = 0;
            for ch in 0..self.channels {
                if mapping.mux[ch] as usize == submap {
                    channels[count] = ch;
                    flags[count] = decode[ch];
                    count += 1;
                }
            }
            self.residues[residue as usize].decode(
                &mut r,
                &self.books,
                &mut self.spectra,
                &channels[..count],
                &flags[..count],
                half,
                &mut self.residue_scratch,
            );
        }
        // Inverse coupling, last step first.
        for &(m, a) in mapping.coupling.iter().rev() {
            let (m, a) = (m as usize, a as usize);
            let (magnitude, angle) = if m < a {
                let (lo, hi) = self.spectra.split_at_mut(a);
                (&mut lo[m], &mut hi[0])
            } else {
                let (lo, hi) = self.spectra.split_at_mut(m);
                (&mut hi[0], &mut lo[a])
            };
            uncouple(&mut magnitude[..half], &mut angle[..half]);
        }
        // Floor curves, inverse MDCT, overlap and add.
        let frames = match self.previous {
            Some(previous) => self.block_sizes[previous as usize] / 4 + n / 4,
            None => 0,
        };
        let base = out.len();
        out.resize(base + frames * self.channels, 0.0);
        for ch in 0..self.channels {
            let floor = &self.floors[mapping.submaps[mapping.mux[ch] as usize].0 as usize];
            let spectrum = &mut self.spectra[ch][..half];
            floor.apply(&self.floor_data[ch], long, spectrum);
            self.imdct[long as usize].inverse(spectrum, &mut self.time);
            let position = self.order.iter().position(|&c| c == ch).unwrap_or(ch);
            if let Some(previous) = self.previous {
                let pn = self.block_sizes[previous as usize];
                let target = &mut out[base..];
                overlap_add(
                    &self.overlap[ch][..pn / 2],
                    &self.time[..n],
                    &self.windows[(previous && long) as usize],
                    target,
                    position,
                    self.channels,
                );
            }
            self.overlap[ch][..half].copy_from_slice(&self.time[half..n]);
        }
        self.previous = Some(long);
        Ok(frames)
    }
}

/// The specification's inverse channel coupling (square polar mapping).
#[inline(always)]
fn uncouple_imp(magnitude: &mut [f32], angle: &mut [f32]) {
    for (m, a) in magnitude.iter_mut().zip(angle.iter_mut()) {
        let (mv, av) = (*m, *a);
        if mv > 0.0 {
            if av > 0.0 {
                *a = mv - av;
            } else {
                *a = mv;
                *m = mv + av;
            }
        } else if av > 0.0 {
            *a = mv + av;
        } else {
            *a = mv;
            *m = mv - av;
        }
    }
}

simd::multiversion!(fn uncouple(magnitude: &mut [f32], angle: &mut [f32]) => uncouple_imp);

/// Overlaps the last block's second half (`prev`, not windowed) with this block (`cur`) as libvorbis does
/// (`prev * falling + cur * rising` over the shorter block's slope; a long block's flat part as it is), writing
/// the samples from the last block's center to this one's into channel `position` of the interleaved `out`.
fn overlap_add(prev: &[f32], cur: &[f32], window: &[f32], out: &mut [f32], position: usize, channels: usize) {
    let pn = prev.len() * 2;
    let n = cur.len();
    let slope = window.len();
    let frames = pn / 4 + n / 4;
    let mut write = |i: usize, v: f32| out[i * channels + position] = v;
    if pn == n {
        for i in 0..slope {
            write(i, prev[i] * window[slope - 1 - i] + cur[i] * window[i]);
        }
    } else if pn > n {
        // Long then short: the long block's flat part, then the short slope.
        let off = pn / 4 - n / 4;
        for i in 0..off {
            write(i, prev[i]);
        }
        for i in 0..slope {
            write(off + i, prev[off + i] * window[slope - 1 - i] + cur[i] * window[i]);
        }
    } else {
        // Short then long: the short slope, then the long block's flat part.
        let off = n / 4 - pn / 4;
        for i in 0..slope {
            write(i, prev[i] * window[slope - 1 - i] + cur[off + i] * window[i]);
        }
        for i in slope..frames {
            write(i, cur[off + i]);
        }
    }
}
