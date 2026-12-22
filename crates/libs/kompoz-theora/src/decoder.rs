//! The frame decoder (the specification's chapter 7).

use std::sync::Arc;

use crate::bits::BitReader;
use crate::headers::{self, Setup, ZIG_ZAG};
use crate::recon::{self, PAD, Predictor};
use crate::{ChromaSiting, ColorInfo, Comments, Error, Frame, FrameData, Info, Plane, Rect, Result, Subsampling};

const INTER_NOMV: u8 = 0;
const INTRA: u8 = 1;
const INTER_MV: u8 = 2;
const INTER_MV_LAST: u8 = 3;
const INTER_MV_LAST2: u8 = 4;
const INTER_GOLDEN_NOMV: u8 = 5;
const INTER_GOLDEN_MV: u8 = 6;
const INTER_MV_FOUR: u8 = 7;

/// The mode alphabets of schemes 1 to 6 (7.3): the mode of each code.
const MODE_ALPHABETS: [[u8; 8]; 6] = [
    [3, 4, 2, 0, 1, 5, 6, 7],
    [3, 4, 0, 2, 1, 5, 6, 7],
    [3, 2, 4, 0, 1, 5, 6, 7],
    [3, 2, 0, 4, 1, 5, 6, 7],
    [0, 3, 4, 2, 1, 5, 6, 7],
    [0, 5, 3, 4, 2, 1, 6, 7],
];

/// The blocks of a super block in coded order (a Hilbert curve), as (x, y) with y upwards.
const HILBERT: [(usize, usize); 16] = [
    (0, 0),
    (1, 0),
    (1, 1),
    (0, 1),
    (0, 2),
    (0, 3),
    (1, 3),
    (1, 2),
    (2, 2),
    (2, 3),
    (3, 3),
    (3, 2),
    (3, 1),
    (2, 1),
    (2, 0),
    (3, 0),
];

/// How far a frame's reads may run past its packet's end (the bits there read as zeros, as the specification says:
/// an encoder may leave a packet's trailing zeros out). Further on, the frame is refused: data that ended long ago
/// isn't a frame, and decoding the zeros would cost as much as the whole frame (every block's 64 coefficients,
/// however few bytes the packet has).
const OVERRUN_BITS: usize = 256;

/// The DC predictor's weights of (L, DL, D, DR) and divisor, by the mask of the neighbours there are (7.8.1).
const DC_WEIGHTS: [([i32; 4], i32); 16] = [
    ([0, 0, 0, 0], 1),
    ([1, 0, 0, 0], 1),
    ([0, 1, 0, 0], 1),
    ([1, 0, 0, 0], 1),
    ([0, 0, 1, 0], 1),
    ([1, 0, 1, 0], 2),
    ([0, 0, 1, 0], 1),
    ([29, -26, 29, 0], 32),
    ([0, 0, 0, 1], 1),
    ([75, 0, 0, 53], 128),
    ([0, 1, 0, 1], 2),
    ([75, 0, 0, 53], 128),
    ([0, 0, 1, 0], 1),
    ([75, 0, 0, 53], 128),
    ([0, 3, 10, 3], 16),
    ([29, -26, 29, 0], 32),
];

/// One plane's layout: its blocks and where its samples are in a frame buffer.
#[derive(Clone, Copy)]
struct PlaneGeometry {
    width: usize,
    height: usize,
    /// Blocks across and up.
    blocks_x: usize,
    blocks_y: usize,
    /// The plane's first fragment (block) index.
    first_fragment: usize,
    pitch: usize,
    /// Where the padded plane starts in the buffer.
    offset: usize,
    /// Where the sample (0, 0) — the bottom-left one — is.
    origin: usize,
    /// Whether chroma is subsampled across / up (motion vectors are then in quarter samples).
    decimated_x: bool,
    decimated_y: bool,
}

impl PlaneGeometry {
    /// Where block (bx, by)'s bottom-left sample is.
    fn block_at(&self, bx: usize, by: usize) -> usize {
        self.origin + bx * 8 - by * 8 * self.pitch
    }
}

/// A macro block: its luma blocks A, B, C, D (lower-left, lower-right, upper-left, upper-right) and its chroma
/// blocks (4:2:0: Cb, Cr; 4:2:2: Cb lower, Cb upper, Cr lower, Cr upper; 4:4:4: Cb A..D, Cr A..D).
struct MacroBlock {
    luma: [u32; 4],
    chroma: [u32; 8],
}

/// Theora's decoder: made from a stream's three header packets, it decodes the stream's frame packets in order.
pub struct TheoraDecoder {
    info: Info,
    comments: Comments,
    setup: Setup,
    planes: [PlaneGeometry; 3],
    buffer_size: usize,
    luma_fragments: usize,
    chroma_blocks_per_mb: usize,
    /// Every fragment in coded order, and where each super block's start in it (one more: the end).
    coded_order: Vec<u32>,
    super_blocks: Vec<u32>,
    macro_blocks: Vec<MacroBlock>,
    // The frame being decoded, by fragment.
    coded: Vec<bool>,
    modes: Vec<u8>,
    mvs: Vec<[i8; 2]>,
    qii: Vec<u8>,
    ncoeffs: Vec<u8>,
    tis: Vec<u8>,
    coeffs: Vec<[i16; 64]>,
    // Scratch.
    coded_list: Vec<u32>,
    active: Vec<u32>,
    run_bits: Vec<bool>,
    run_bits2: Vec<bool>,
    mb_modes: Vec<u8>,
    references: Vec<u8>,
    // The reference frames, and the buffers frames are decoded into.
    previous: Option<FrameData>,
    golden: Option<FrameData>,
    pool: Vec<Arc<Vec<u8>>>,
}

impl TheoraDecoder {
    /// The largest frame [`TheoraDecoder::new`] decodes, in luma samples (the coded frame's width × height): 8192 ×
    /// 8192, more than 8K's 8192 × 4320. The identification header may declare up to 1048560 × 1048560, and a frame's
    /// memory and work grow with its size, however small its packets are.
    pub const DEFAULT_FRAME_SIZE_LIMIT: u64 = 8192 * 8192;

    /// A decoder of the stream whose three header packets (identification, comment, setup, in order) these are; a
    /// stream whose frames are larger than [`Self::DEFAULT_FRAME_SIZE_LIMIT`] is refused ([`Error::BadHeader`]).
    pub fn new<'a>(headers: impl IntoIterator<Item = &'a [u8]>) -> Result<TheoraDecoder> {
        TheoraDecoder::with_frame_size_limit(headers, Self::DEFAULT_FRAME_SIZE_LIMIT)
    }

    /// [`TheoraDecoder::new`] with another limit on the frame's size, in luma samples (the coded frame's width ×
    /// height; `u64::MAX`: none): a stream whose frames are larger is refused ([`Error::BadHeader`]).
    pub fn with_frame_size_limit<'a>(headers: impl IntoIterator<Item = &'a [u8]>, limit: u64) -> Result<TheoraDecoder> {
        let mut headers = headers.into_iter();
        let mut next = || headers.next().ok_or(Error::BadHeader("fewer than three header packets"));
        let info = headers::parse_info(next()?)?;
        if info.frame_width as u64 * info.frame_height as u64 > limit {
            return Err(Error::BadHeader("the frame is larger than the decoder's limit"));
        }
        let comments = headers::parse_comments(next()?)?;
        let setup = headers::parse_setup(next()?)?;
        Ok(TheoraDecoder::from_headers(info, comments, setup))
    }

    fn from_headers(info: Info, comments: Comments, setup: Setup) -> TheoraDecoder {
        let (sx, sy) = info.pixel_format.chroma_shift();
        let (fw, fh) = (info.frame_width as usize, info.frame_height as usize);
        let mut planes = [None; 3];
        let mut offset = 0;
        let mut first_fragment = 0;
        for (pli, plane) in planes.iter_mut().enumerate() {
            let (width, height) = if pli == 0 { (fw, fh) } else { (fw >> sx, fh >> sy) };
            // Rows 64-byte aligned, the border's columns included.
            let pitch = (width + 2 * PAD + 63) & !63;
            let geometry = PlaneGeometry {
                width,
                height,
                blocks_x: width / 8,
                blocks_y: height / 8,
                first_fragment,
                pitch,
                offset,
                origin: offset + (PAD + height - 1) * pitch + PAD,
                decimated_x: pli > 0 && sx == 1,
                decimated_y: pli > 0 && sy == 1,
            };
            offset += pitch * (height + 2 * PAD);
            first_fragment += geometry.blocks_x * geometry.blocks_y;
            *plane = Some(geometry);
        }
        let planes = planes.map(Option::unwrap);
        let fragments = first_fragment;

        // Coded order: super blocks in raster order plane after plane, a super block's blocks along the curve.
        let mut coded_order = Vec::with_capacity(fragments);
        let mut super_blocks = vec![0u32];
        for plane in &planes {
            for sby in 0..plane.blocks_y.div_ceil(4) {
                for sbx in 0..plane.blocks_x.div_ceil(4) {
                    for &(x, y) in &HILBERT {
                        let (bx, by) = (sbx * 4 + x, sby * 4 + y);
                        if bx < plane.blocks_x && by < plane.blocks_y {
                            coded_order.push((plane.first_fragment + by * plane.blocks_x + bx) as u32);
                        }
                    }
                    super_blocks.push(coded_order.len() as u32);
                }
            }
        }

        // Macro blocks in coded order: luma's super blocks in raster order, four in each.
        let (mbw, mbh) = (fw / 16, fh / 16);
        let mut macro_blocks = Vec::with_capacity(mbw * mbh);
        let fragment = |pli: usize, bx: usize, by: usize| {
            let p = &planes[pli];
            (p.first_fragment + by * p.blocks_x + bx) as u32
        };
        for sby in 0..mbh.div_ceil(2) {
            for sbx in 0..mbw.div_ceil(2) {
                for (x, y) in [(0, 0), (0, 1), (1, 1), (1, 0)] {
                    let (mx, my) = (sbx * 2 + x, sby * 2 + y);
                    if mx >= mbw || my >= mbh {
                        continue;
                    }
                    let luma = [
                        fragment(0, 2 * mx, 2 * my),
                        fragment(0, 2 * mx + 1, 2 * my),
                        fragment(0, 2 * mx, 2 * my + 1),
                        fragment(0, 2 * mx + 1, 2 * my + 1),
                    ];
                    let mut chroma = [0u32; 8];
                    match (sx, sy) {
                        (1, 1) => {
                            chroma[0] = fragment(1, mx, my);
                            chroma[1] = fragment(2, mx, my);
                        }
                        (1, 0) => {
                            chroma[..4].copy_from_slice(&[
                                fragment(1, mx, 2 * my),
                                fragment(1, mx, 2 * my + 1),
                                fragment(2, mx, 2 * my),
                                fragment(2, mx, 2 * my + 1),
                            ]);
                        }
                        _ => {
                            for (k, pli) in [(0, 1), (4, 2)] {
                                chroma[k] = fragment(pli, 2 * mx, 2 * my);
                                chroma[k + 1] = fragment(pli, 2 * mx + 1, 2 * my);
                                chroma[k + 2] = fragment(pli, 2 * mx, 2 * my + 1);
                                chroma[k + 3] = fragment(pli, 2 * mx + 1, 2 * my + 1);
                            }
                        }
                    }
                    macro_blocks.push(MacroBlock { luma, chroma });
                }
            }
        }
        let chroma_blocks_per_mb = match (sx, sy) {
            (1, 1) => 2,
            (1, 0) => 4,
            _ => 8,
        };

        TheoraDecoder {
            luma_fragments: planes[0].blocks_x * planes[0].blocks_y,
            info,
            comments,
            setup,
            planes,
            buffer_size: offset,
            chroma_blocks_per_mb,
            coded_order,
            super_blocks,
            macro_blocks,
            coded: vec![false; fragments],
            modes: vec![0; fragments],
            mvs: vec![[0; 2]; fragments],
            qii: vec![0; fragments],
            ncoeffs: vec![0; fragments],
            tis: vec![0; fragments],
            coeffs: vec![[0; 64]; fragments],
            coded_list: Vec::with_capacity(fragments),
            active: Vec::with_capacity(fragments),
            run_bits: Vec::new(),
            run_bits2: Vec::new(),
            mb_modes: Vec::new(),
            references: Vec::new(),
            previous: None,
            golden: None,
            pool: Vec::new(),
        }
    }

    /// The identification header.
    pub fn info(&self) -> &Info {
        &self.info
    }

    /// The comment header.
    pub fn comments(&self) -> &Comments {
        &self.comments
    }

    /// Forgets the reference frames (after a seek): inter frames are refused until the next key frame.
    pub fn reset(&mut self) {
        self.previous = None;
        self.golden = None;
    }

    /// Decodes one frame packet. An empty packet repeats the previous frame (a frame the encoder dropped).
    pub fn decode(&mut self, packet: &[u8]) -> Result<Frame> {
        if packet.is_empty() {
            let previous = self.previous.clone().ok_or(Error::NoKeyframe)?;
            let mut frame = self.frame(previous, false);
            frame.repeated = true;
            return Ok(frame);
        }
        let mut b = BitReader::new(packet);
        if b.read_bit() {
            return Err(Error::HeaderPacket);
        }
        let intra = !b.read_bit();
        let mut qis = [b.read(6) as usize, 0, 0];
        let mut nqis = 1;
        if b.read_bit() {
            qis[1] = b.read(6) as usize;
            nqis = 2;
            if b.read_bit() {
                qis[2] = b.read(6) as usize;
                nqis = 3;
            }
        }
        if intra && b.read(3) != 0 {
            return Err(Error::Corrupt("a key frame's reserved bits are set"));
        }
        if !intra && (self.previous.is_none() || self.golden.is_none()) {
            return Err(Error::NoKeyframe);
        }

        self.read_coded_flags(&mut b, intra);
        self.read_modes(&mut b, intra);
        self.read_qii(&mut b, nqis);
        let end = packet.len() * 8 + OVERRUN_BITS;
        if b.bits_read() > end {
            return Err(Error::Corrupt("the frame's data ends early"));
        }
        self.read_tokens(&mut b, end)?;
        self.undo_dc_prediction();

        // A buffer no frame uses.
        let free = self.pool.iter().position(|buffer| Arc::strong_count(buffer) == 1);
        let mut current = match free {
            Some(index) => self.pool.swap_remove(index),
            None => Arc::new(vec![0u8; self.buffer_size]),
        };
        // Keep at most two spare buffers.
        let mut spare = 0;
        self.pool.retain(|buffer| {
            let free = Arc::strong_count(buffer) == 1;
            spare += free as usize;
            !free || spare <= 2
        });
        let buffer = Arc::get_mut(&mut current).expect("a free buffer");
        if !intra {
            // Uncoded blocks are the previous frame's (and the loop filter reads them).
            buffer.copy_from_slice(self.previous.as_ref().unwrap());
        }
        self.reconstruct(buffer, &qis);
        self.loop_filter(buffer, self.setup.loop_filter_limits[qis[0]] as i32);
        for plane in &self.planes {
            recon::extend_borders(buffer, plane.offset, plane.pitch, plane.width, plane.height);
        }

        self.pool.push(current.clone());
        let data = FrameData(current);
        self.previous = Some(data.clone());
        if intra {
            self.golden = Some(data.clone());
        }
        Ok(self.frame(data, intra))
    }

    fn frame(&self, data: FrameData, keyframe: bool) -> Frame {
        let info = &self.info;
        let (sx, sy) = info.pixel_format.chroma_shift();
        let planes = self.planes.map(|p| Plane {
            offset: p.offset + PAD * p.pitch + PAD,
            stride: p.pitch,
            width: p.width as u32,
            height: p.height as u32,
        });
        Frame {
            data,
            planes,
            width: info.frame_width,
            height: info.frame_height,
            visible: Rect {
                x: info.picture_x,
                y: info.picture_y,
                width: info.picture_width,
                height: info.picture_height,
            },
            bit_depth: 8,
            subsampling: Subsampling { x: sx, y: sy },
            color: ColorInfo {
                space: info.color_space,
                full_range: false,
                h273: info.color_space.h273(),
                chroma_siting: ChromaSiting { horizontal_center: sx == 1, vertical_center: sy == 1 },
            },
            pixel_aspect: if info.pixel_aspect.0 == 0 { (1, 1) } else { info.pixel_aspect },
            keyframe,
            repeated: false,
        }
    }

    /// 7.3: which blocks are coded, and the list of them in coded order.
    fn read_coded_flags(&mut self, b: &mut BitReader, intra: bool) {
        self.coded_list.clear();
        if intra {
            self.coded.fill(true);
            self.coded_list.extend_from_slice(&self.coded_order);
            return;
        }
        let super_blocks = self.super_blocks.len() - 1;
        let mut partial = std::mem::take(&mut self.run_bits);
        let mut full = std::mem::take(&mut self.run_bits2);
        read_long_run(b, super_blocks, &mut partial);
        let not_partial = partial.iter().filter(|&&p| !p).count();
        read_long_run(b, not_partial, &mut full);
        let blocks_in_partial: usize = (0..super_blocks)
            .filter(|&sb| partial[sb])
            .map(|sb| (self.super_blocks[sb + 1] - self.super_blocks[sb]) as usize)
            .sum();
        let mut block_bits = Vec::new();
        read_short_run(b, blocks_in_partial, &mut block_bits);
        let (mut next_full, mut next_bit) = (0, 0);
        for (sb, &is_partial) in partial.iter().enumerate() {
            let blocks = &self.coded_order[self.super_blocks[sb] as usize..self.super_blocks[sb + 1] as usize];
            if is_partial {
                for &f in blocks {
                    let coded = block_bits[next_bit];
                    next_bit += 1;
                    self.coded[f as usize] = coded;
                    if coded {
                        self.coded_list.push(f);
                    }
                }
            } else {
                let coded = full[next_full];
                next_full += 1;
                for &f in blocks {
                    self.coded[f as usize] = coded;
                }
                if coded {
                    self.coded_list.extend_from_slice(blocks);
                }
            }
        }
        self.run_bits = partial;
        self.run_bits2 = full;
    }

    /// 7.4 and 7.5: the macro blocks' modes and motion vectors, given to their blocks.
    fn read_modes(&mut self, b: &mut BitReader, intra: bool) {
        if intra {
            self.modes.fill(INTRA);
            return;
        }
        let scheme = b.read(3) as usize;
        let alphabet = match scheme {
            0 => {
                let mut alphabet = [0u8; 8];
                for mode in 0..8 {
                    alphabet[b.read(3) as usize] = mode;
                }
                alphabet
            }
            1..=6 => MODE_ALPHABETS[scheme - 1],
            _ => [0, 1, 2, 3, 4, 5, 6, 7],
        };
        let mut mb_modes = std::mem::take(&mut self.mb_modes);
        mb_modes.clear();
        for mb in &self.macro_blocks {
            let mode = if mb.luma.iter().any(|&f| self.coded[f as usize]) {
                if scheme == 7 {
                    b.read(3) as u8
                } else {
                    let mut index = 0;
                    while index < 7 && b.read_bit() {
                        index += 1;
                    }
                    alphabet[index]
                }
            } else {
                INTER_NOMV
            };
            mb_modes.push(mode);
        }
        let fixed_mvs = b.read_bit();
        let read_mv =
            |b: &mut BitReader| -> [i8; 2] { [read_mv_component(b, fixed_mvs), read_mv_component(b, fixed_mvs)] };
        let (mut last1, mut last2) = ([0i8; 2], [0i8; 2]);
        let (sx, sy) = self.info.pixel_format.chroma_shift();
        let chroma_blocks = self.chroma_blocks_per_mb;
        for (mb, &mode) in self.macro_blocks.iter().zip(&mb_modes) {
            let luma_coded = mb.luma.map(|f| self.coded[f as usize]);
            let mut luma_mvs = [[0i8; 2]; 4];
            match mode {
                INTER_MV => {
                    let mv = read_mv(b);
                    (last2, last1) = (last1, mv);
                    luma_mvs = [mv; 4];
                }
                INTER_MV_LAST => luma_mvs = [last1; 4],
                INTER_MV_LAST2 => {
                    let mv = last2;
                    (last2, last1) = (last1, mv);
                    luma_mvs = [mv; 4];
                }
                INTER_GOLDEN_MV => luma_mvs = [read_mv(b); 4],
                INTER_MV_FOUR => {
                    let mut last_coded = [0i8; 2];
                    for k in 0..4 {
                        if luma_coded[k] {
                            luma_mvs[k] = read_mv(b);
                            last_coded = luma_mvs[k];
                        }
                    }
                    (last2, last1) = (last1, last_coded);
                }
                _ => {}
            }
            for (&f, &mv) in mb.luma.iter().zip(&luma_mvs) {
                self.modes[f as usize] = mode;
                self.mvs[f as usize] = mv;
            }
            for k in 0..chroma_blocks {
                let mv = if mode != INTER_MV_FOUR {
                    luma_mvs[0]
                } else {
                    match (sx, sy) {
                        (1, 1) => std::array::from_fn(|i| round_div(luma_mvs.iter().map(|v| v[i] as i32).sum(), 2)),
                        (1, 0) => {
                            let (a, c) = if k % 2 == 0 { (0, 1) } else { (2, 3) };
                            std::array::from_fn(|i| round_div(luma_mvs[a][i] as i32 + luma_mvs[c][i] as i32, 1))
                        }
                        _ => luma_mvs[k % 4],
                    }
                };
                let f = mb.chroma[k] as usize;
                self.modes[f] = mode;
                self.mvs[f] = mv;
            }
        }
        self.mb_modes = mb_modes;
    }

    /// 7.6: the coded blocks' qi indices.
    fn read_qii(&mut self, b: &mut BitReader, nqis: usize) {
        for &f in &self.coded_list {
            self.qii[f as usize] = 0;
        }
        let mut bits = std::mem::take(&mut self.run_bits);
        for qii in 0..nqis.saturating_sub(1) as u8 {
            let count = self.coded_list.iter().filter(|&&f| self.qii[f as usize] == qii).count();
            read_long_run(b, count, &mut bits);
            let mut next = 0;
            for &f in &self.coded_list {
                let f = f as usize;
                if self.qii[f] == qii {
                    self.qii[f] += bits[next] as u8;
                    next += 1;
                }
            }
        }
        self.run_bits = bits;
    }

    /// 7.7: the DCT coefficients' tokens, coefficient index by index across every coded block; refused once more than
    /// `end` bits are read.
    fn read_tokens(&mut self, b: &mut BitReader, end: usize) -> Result<()> {
        for &f in &self.coded_list {
            self.coeffs[f as usize] = [0; 64];
            self.tis[f as usize] = 0;
        }
        self.active.clear();
        self.active.extend_from_slice(&self.coded_list);
        let mut eob_run: usize = 0;
        let (mut hti_luma, mut hti_chroma) = (0, 0);
        let luma_fragments = self.luma_fragments as u32;
        for ti in 0..64usize {
            if ti <= 1 {
                hti_luma = b.read(4) as usize;
                hti_chroma = b.read(4) as usize;
            }
            let group = match ti {
                0 => 0,
                1..=5 => 1,
                6..=14 => 2,
                15..=27 => 3,
                _ => 4,
            };
            let luma_table = &self.setup.huffman[group * 16 + hti_luma];
            let chroma_table = &self.setup.huffman[group * 16 + hti_chroma];
            let mut kept = 0;
            for k in 0..self.active.len() {
                let f = self.active[k];
                let fi = f as usize;
                if self.tis[fi] as usize == ti {
                    self.ncoeffs[fi] = ti as u8;
                    if eob_run > 0 {
                        self.tis[fi] = 64;
                        eob_run -= 1;
                    } else {
                        let table = if f < luma_fragments { luma_table } else { chroma_table };
                        let token = table.decode(b);
                        if b.bits_read() > end {
                            return Err(Error::Corrupt("the frame's data ends early"));
                        }
                        if token < 7 {
                            let run = match token {
                                0..=2 => token as usize + 1,
                                3 => 4 + b.read(2) as usize,
                                4 => 8 + b.read(3) as usize,
                                5 => 16 + b.read(4) as usize,
                                _ => match b.read(12) as usize {
                                    // To the end of the frame.
                                    0 => usize::MAX,
                                    run => run,
                                },
                            };
                            self.tis[fi] = 64;
                            eob_run = run - 1;
                        } else {
                            let (zeros, value) = coefficient_token(b, token);
                            let at = ti + zeros;
                            if at >= 64 {
                                if value != 0 {
                                    return Err(Error::Corrupt("a token runs past the block's 64 coefficients"));
                                }
                                // A zero run to the end of the block.
                                self.tis[fi] = 64;
                            } else if value == 0 {
                                self.tis[fi] = at as u8;
                            } else {
                                self.coeffs[fi][at] = value;
                                self.tis[fi] = at as u8 + 1;
                                self.ncoeffs[fi] = at as u8 + 1;
                            }
                        }
                    }
                }
                if self.tis[fi] < 64 {
                    self.active[kept] = f;
                    kept += 1;
                }
            }
            self.active.truncate(kept);
        }
        Ok(())
    }

    /// 7.8: the DC coefficients' prediction undone, plane by plane in raster order.
    fn undo_dc_prediction(&mut self) {
        // Each fragment's reference frame index, 3 for an uncoded one (never anyone's neighbour).
        let mut references = std::mem::take(&mut self.references);
        references.clear();
        references
            .extend(self.coded.iter().zip(&self.modes).map(|(&c, &m)| if c { reference_index(m) as u8 } else { 3 }));
        for plane in &self.planes {
            let mut last_dc = [0i32; 3];
            let (w, h) = (plane.blocks_x, plane.blocks_y);
            for by in 0..h {
                for bx in 0..w {
                    let f = plane.first_fragment + by * w + bx;
                    let rfi = references[f];
                    if rfi == 3 {
                        continue;
                    }
                    let mut values = [0i32; 4];
                    let mut mask = 0;
                    let mut neighbour = |i: usize, g: usize| {
                        if references[g] == rfi {
                            values[i] = self.coeffs[g][0] as i32;
                            mask |= 1 << i;
                        }
                    };
                    if bx > 0 {
                        neighbour(0, f - 1);
                    }
                    if by > 0 {
                        if bx > 0 {
                            neighbour(1, f - w - 1);
                        }
                        neighbour(2, f - w);
                        if bx + 1 < w {
                            neighbour(3, f - w + 1);
                        }
                    }
                    let predicted = if mask == 0 {
                        last_dc[rfi as usize]
                    } else {
                        let (weights, divisor) = DC_WEIGHTS[mask];
                        let sum: i32 = (0..4).map(|i| weights[i] * values[i]).sum();
                        let mut predicted = sum / divisor;
                        if mask & 7 == 7 {
                            let (l, dl, d) = (values[0], values[1], values[2]);
                            if (predicted - d).abs() > 128 {
                                predicted = d;
                            } else if (predicted - l).abs() > 128 {
                                predicted = l;
                            } else if (predicted - dl).abs() > 128 {
                                predicted = dl;
                            }
                        }
                        predicted
                    };
                    let dc = (self.coeffs[f][0] as i32 + predicted) as i16;
                    self.coeffs[f][0] = dc;
                    last_dc[rfi as usize] = dc as i32;
                }
            }
        }
        self.references = references;
    }

    /// 7.9: every coded block predicted and its residual added (uncoded ones are already the previous frame's).
    fn reconstruct(&self, buffer: &mut [u8], qis: &[usize; 3]) {
        let previous = self.previous.as_deref().unwrap_or(&[]);
        let golden = self.golden.as_deref().unwrap_or(&[]);

        let mut residual = [0i16; 64];
        for (pli, plane) in self.planes.iter().enumerate() {
            for by in 0..plane.blocks_y {
                for bx in 0..plane.blocks_x {
                    let f = plane.first_fragment + by * plane.blocks_x + bx;
                    if !self.coded[f] {
                        continue;
                    }
                    let mode = self.modes[f];
                    let qti = (mode != INTRA) as usize;
                    let tables = &self.setup.dequant[qti][pli];
                    let coeffs = &self.coeffs[f];
                    let ncoeffs = self.ncoeffs[f] as usize;
                    let (res, dc) = if ncoeffs < 2 {
                        let dc = (coeffs[0] as i32 * tables[qis[0]][0] as i32 + 15) >> 5;
                        (None, dc as i16)
                    } else {
                        let mut dqc = [0i16; 64];
                        let ac = &tables[qis[self.qii[f] as usize]];
                        dqc[0] = (coeffs[0] as i32 * tables[qis[0]][0] as i32) as i16;
                        let mut rows = 1;
                        for zi in 1..ncoeffs {
                            if coeffs[zi] != 0 {
                                let ci = ZIG_ZAG[zi] as usize;
                                dqc[ci] = (coeffs[zi] as i32 * ac[zi] as i32) as i16;
                                rows = rows.max(ci / 8 + 1);
                            }
                        }
                        recon::idct8x8(&dqc, rows, &mut residual);
                        (Some(&residual), 0)
                    };
                    let at = plane.block_at(bx, by);
                    let predictor = if mode == INTRA {
                        Predictor::Intra
                    } else {
                        let reference = if reference_index(mode) == 2 { golden } else { previous };
                        let [mvx, mvy] = self.mvs[f];
                        let (x1, x2) = mv_offsets(mvx as i32, plane.decimated_x);
                        let (y1, y2) = mv_offsets(mvy as i32, plane.decimated_y);
                        let pitch = plane.pitch as isize;
                        Predictor::Inter { reference, first: x1 - y1 * pitch, second: x2 - y2 * pitch }
                    };
                    recon::put_block(buffer, at, plane.pitch, &predictor, res, dc);
                }
            }
        }
    }

    /// 7.10: the loop filter around every coded block.
    fn loop_filter(&self, buffer: &mut [u8], limit: i32) {
        if limit == 0 {
            return;
        }
        for plane in &self.planes {
            let (w, h) = (plane.blocks_x, plane.blocks_y);
            for by in 0..h {
                for bx in 0..w {
                    let f = plane.first_fragment + by * w + bx;
                    if !self.coded[f] {
                        continue;
                    }
                    let at = plane.block_at(bx, by);
                    if bx > 0 {
                        recon::filter_vertical_edge(buffer, at - 2, plane.pitch, limit);
                    }
                    if by > 0 {
                        recon::filter_horizontal_edge(buffer, at + 2 * plane.pitch, plane.pitch, limit);
                    }
                    if bx + 1 < w && !self.coded[f + 1] {
                        recon::filter_vertical_edge(buffer, at + 6, plane.pitch, limit);
                    }
                    if by + 1 < h && !self.coded[f + w] {
                        recon::filter_horizontal_edge(buffer, at - 6 * plane.pitch, plane.pitch, limit);
                    }
                }
            }
        }
    }
}

/// The reference frame a mode predicts from: 0 none (intra), 1 the previous frame, 2 the golden frame.
fn reference_index(mode: u8) -> usize {
    match mode {
        INTRA => 0,
        INTER_GOLDEN_NOMV | INTER_GOLDEN_MV => 2,
        _ => 1,
    }
}

/// A motion vector component's two whole-sample offsets (7.9.1): its value divided by 2 (by 4 where the plane is
/// subsampled that way) truncated towards zero, and rounded away from zero (the same when there is no fraction).
fn mv_offsets(v: i32, decimated: bool) -> (isize, isize) {
    let divisor = if decimated { 4 } else { 2 };
    let first = v / divisor;
    let second = if v % divisor != 0 { first + v.signum() } else { first };
    (first as isize, second as isize)
}

/// `value / 2^shift` rounded to the nearest, halves away from zero.
fn round_div(value: i32, shift: u32) -> i8 {
    let half = 1 << (shift - 1);
    let r = if value < 0 { -((-value + half) >> shift) } else { (value + half) >> shift };
    r as i8
}

/// A motion vector component (7.5.1): the variable-length code, or 5 bits of magnitude and a sign.
fn read_mv_component(b: &mut BitReader, fixed: bool) -> i8 {
    if fixed {
        let magnitude = b.read(5) as i8;
        return if b.read_bit() { -magnitude } else { magnitude };
    }
    let (magnitude, sign_follows) = match b.read(3) {
        0 => return 0,
        1 => return 1,
        2 => return -1,
        3 => (2, true),
        4 => (3, true),
        5 => (4 + b.read(2) as i8, true),
        6 => (8 + b.read(3) as i8, true),
        _ => (16 + b.read(4) as i8, true),
    };
    if sign_follows && b.read_bit() { -magnitude } else { magnitude }
}

/// A coefficient token (7.7.2, tokens 7 to 31): the zeros before its value, and the value (0: a pure zero run).
fn coefficient_token(b: &mut BitReader, token: u8) -> (usize, i16) {
    let signed = |b: &mut BitReader, magnitude: i16| if b.read_bit() { -magnitude } else { magnitude };
    match token {
        7 => (b.read(3) as usize + 1, 0),
        8 => (b.read(6) as usize + 1, 0),
        9 => (0, 1),
        10 => (0, -1),
        11 => (0, 2),
        12 => (0, -2),
        13..=16 => (0, signed(b, token as i16 - 10)),
        17..=22 => {
            let sign = b.read_bit();
            let (bits, base) = [(1, 7), (2, 9), (3, 13), (4, 21), (5, 37), (9, 69)][token as usize - 17];
            let magnitude = base + b.read(bits) as i16;
            (0, if sign { -magnitude } else { magnitude })
        }
        23..=27 => (token as usize - 22, signed(b, 1)),
        28 => {
            let sign = b.read_bit();
            let zeros = 6 + b.read(2) as usize;
            (zeros, if sign { -1 } else { 1 })
        }
        29 => {
            let sign = b.read_bit();
            let zeros = 10 + b.read(3) as usize;
            (zeros, if sign { -1 } else { 1 })
        }
        30 => {
            let sign = b.read_bit();
            let magnitude = 2 + b.read(1) as i16;
            (1, if sign { -magnitude } else { magnitude })
        }
        _ => {
            let sign = b.read_bit();
            let magnitude = 2 + b.read(1) as i16;
            let zeros = 2 + b.read(1) as usize;
            (zeros, if sign { -magnitude } else { magnitude })
        }
    }
}

/// A long-run bit string of `n` bits (7.2.1). Runs past `n` are cut (a malformed stream).
fn read_long_run(b: &mut BitReader, n: usize, out: &mut Vec<bool>) {
    out.clear();
    if n == 0 {
        return;
    }
    let mut bit = b.read_bit();
    while out.len() < n {
        let (start, extra) = if !b.read_bit() {
            (1, 0)
        } else if !b.read_bit() {
            (2, 1)
        } else if !b.read_bit() {
            (4, 1)
        } else if !b.read_bit() {
            (6, 2)
        } else if !b.read_bit() {
            (10, 3)
        } else if !b.read_bit() {
            (18, 4)
        } else {
            (34, 12)
        };
        let run = start + b.read(extra) as usize;
        let take = run.min(n - out.len());
        out.extend(std::iter::repeat_n(bit, take));
        if out.len() < n {
            bit = if run == 4129 { b.read_bit() } else { !bit };
        }
    }
}

/// A short-run bit string of `n` bits (7.2.2).
fn read_short_run(b: &mut BitReader, n: usize, out: &mut Vec<bool>) {
    out.clear();
    if n == 0 {
        return;
    }
    let mut bit = b.read_bit();
    while out.len() < n {
        let (start, extra) = if !b.read_bit() {
            (1, 1)
        } else if !b.read_bit() {
            (3, 1)
        } else if !b.read_bit() {
            (5, 1)
        } else if !b.read_bit() {
            (7, 2)
        } else if !b.read_bit() {
            (11, 2)
        } else {
            (15, 4)
        };
        let run = start + b.read(extra) as usize;
        let take = run.min(n - out.len());
        out.extend(std::iter::repeat_n(bit, take));
        bit = !bit;
    }
}
