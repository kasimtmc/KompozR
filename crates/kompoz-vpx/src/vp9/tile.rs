//! Decoding one tile column of a VP9 frame (spec sections 6.4 and 6.5): partitions, mode info, motion vector
//! prediction, coefficient tokens, and the block's prediction and reconstruction.
//!
//! A tile column touches only its own columns of the frame (pixels, mode info, above contexts), so tile columns
//! are decoded on separate threads, each through its own [`Stripe`]s, superblock row by superblock row (a row's
//! samples and mode info go on to the loop filter once the next row is decoded). With more threads than tile
//! columns, a tile column's blocks are parsed ([`decode_sb_row`] into [`Parsed`]) apart from their reconstruction
//! ([`recon_sb`]), which other threads do, superblock rows at once (libvpx's row multithreading).

use std::sync::OnceLock;

use super::header::*;
use super::mc::{self, McScratch, RefPlane};
use super::probs::*;
use super::recon::{self, IntraEdges, Stripe};
use super::tables::*;
use crate::bool_decoder::BoolDecoder;
use crate::frame::Pixel;
use crate::{Error, Result};

pub(crate) const BLOCK_8X8: u8 = 3;
pub(crate) const BLOCK_16X16: u8 = 6;
pub(crate) const BLOCK_64X64: u8 = 12;
const BLOCK_INVALID: u8 = 13;

pub(crate) const NUM_4X4_WIDE: [u8; 13] = [1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16];
pub(crate) const NUM_4X4_HIGH: [u8; 13] = [1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16];
const B_WIDTH_LOG2: [u8; 13] = [0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4];
const B_HEIGHT_LOG2: [u8; 13] = [0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4];
const MI_WIDTH_LOG2: [u8; 13] = [0, 0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3];
pub(crate) const NUM_8X8_WIDE: [u8; 13] = [1, 1, 1, 1, 1, 2, 2, 2, 4, 4, 4, 8, 8];
pub(crate) const NUM_8X8_HIGH: [u8; 13] = [1, 1, 1, 1, 2, 1, 2, 4, 2, 4, 8, 4, 8];
const SIZE_GROUP: [u8; 13] = [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3];
/// The largest transform for each block size (the last entry: an invalid size).
pub(crate) const MAX_TXSIZE: [u8; 14] = [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 0];
const TX_MODE_TO_BIGGEST: [u8; 5] = [0, 1, 2, 3, 3];
const I: u8 = BLOCK_INVALID;
const SUBSIZE: [[u8; 13]; 4] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
    [I, I, I, 2, I, I, 5, I, I, 8, I, I, 11],
    [I, I, I, 1, I, I, 4, I, I, 7, I, I, 10],
    [I, I, I, 0, I, I, 3, I, I, 6, I, I, 9],
];
/// `SS_SIZE[size][ssx][ssy]`: a block's size in a plane subsampled so.
const SS_SIZE: [[[u8; 2]; 2]; 13] = [
    [[0, I], [I, I]],
    [[1, 0], [I, I]],
    [[2, I], [0, I]],
    [[3, 2], [1, 0]],
    [[4, 3], [I, 1]],
    [[5, I], [3, 2]],
    [[6, 5], [4, 3]],
    [[7, 6], [I, 4]],
    [[8, I], [6, 5]],
    [[9, 8], [7, 6]],
    [[10, 9], [I, 7]],
    [[11, I], [9, 8]],
    [[12, 11], [10, 9]],
];

#[inline]
pub(crate) fn plane_block_size(size: u8, ssx: usize, ssy: usize) -> u8 {
    SS_SIZE[size as usize][ssx][ssy]
}

const MODE2TXFM: [u8; 14] = [0, 1, 2, 0, 3, 1, 2, 2, 1, 3, 0, 0, 0, 0];
const COEFBAND_4X4: [u8; 16] = [0, 1, 1, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 5, 5, 5];
const COEFBAND_8X8: [u8; 21] = [0, 1, 1, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4];
const ENERGY_CLASS: [u8; 11] = [0, 1, 2, 3, 3, 4, 4, 5, 5, 5, 5];
const CAT_PROBS: [&[u8]; 6] = [
    &[159],
    &[165, 145],
    &[173, 148, 140],
    &[176, 155, 140, 135],
    &[180, 157, 141, 134, 130],
    &[254, 254, 254, 252, 249, 243, 230, 196, 177, 153, 140, 133, 130, 129],
];
const CAT_BASE: [i32; 6] = [5, 7, 11, 19, 35, 67];
const IDX_N_COLUMN_TO_SUBBLOCK: [[usize; 2]; 4] = [[1, 2], [1, 3], [3, 2], [3, 3]];
const COUNTER_TO_CONTEXT: [u8; 19] = [2, 3, 4, 1, 3, 9, 0, 9, 9, 5, 5, 9, 5, 9, 9, 9, 9, 9, 6];

pub(crate) const NEARESTMV: u8 = 10;
pub(crate) const NEARMV: u8 = 11;
pub(crate) const ZEROMV: u8 = 12;
pub(crate) const NEWMV: u8 = 13;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Mv {
    pub row: i16,
    pub col: i16,
}

/// What a later block (in this frame or, for motion vectors, the next) needs to know of each 8x8 block.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MiInfo {
    pub size: u8,
    pub skip: bool,
    pub tx_size: u8,
    pub y_mode: u8,
    pub segment_id: u8,
    /// INTRA_FRAME is 0, NONE is -1.
    pub ref_frame: [i8; 2],
    pub interp_filter: u8,
    pub sub_modes: [u8; 4],
    pub mv: [[Mv; 4]; 2],
}

impl Default for MiInfo {
    fn default() -> MiInfo {
        MiInfo {
            size: 0,
            skip: false,
            tx_size: 0,
            y_mode: 0,
            segment_id: 0,
            ref_frame: [0, -1],
            interp_filter: 0,
            sub_modes: [0; 4],
            mv: [[Mv::default(); 4]; 2],
        }
    }
}

/// A block's references and motion vectors, as the next frame's motion vector prediction sees them.
#[derive(Clone, Copy, Default)]
pub(crate) struct PrevMv {
    pub ref_frame: [i8; 2],
    pub mv: [Mv; 2],
}

/// A reference frame as one frame's prediction sees it.
pub(crate) struct RefView<'a, T> {
    pub planes: [RefPlane<'a, T>; 3],
    /// Relative size (spec xScale, yScale), in 1/16384ths.
    pub x_scale: i32,
    pub y_scale: i32,
    pub x_step: i32,
    pub y_step: i32,
}

/// What every tile of a frame reads.
pub(crate) struct FrameInfo<'a, T> {
    pub h: &'a FrameHeader,
    pub fc: &'a FrameContext,
    pub seg: &'a Segmentation,
    pub mi_rows: usize,
    pub mi_cols: usize,
    pub ssx: usize,
    pub ssy: usize,
    pub bd: u8,
    pub sign_bias: [bool; 4],
    pub prev_seg_ids: &'a [u8],
    pub prev_mvs: Option<&'a [PrevMv]>,
    /// LAST, GOLDEN, ALTREF (None in intra frames, and while only parsing).
    pub refs: [Option<RefView<'a, T>>; 3],
    /// Whether each reference is there to predict from (once reconstructed).
    pub has_ref: [bool; 3],
    /// `dq[segment][plane > 0]`: the DC and AC dequantization factors.
    pub dq: [[[i32; 2]; 2]; 8],
}

/// What reconstructing blocks writes (a tile column's samples, or one superblock row's of it) and its scratch.
pub(crate) struct Recon<'a, T> {
    pub planes: [Stripe<'a, T>; 3],
    /// A transform block's coefficients (zero between blocks).
    coefs: Vec<i32>,
    pred: [Vec<u16>; 2],
    mc: McScratch<T>,
}

impl<'a, T: Pixel> Recon<'a, T> {
    pub fn new(planes: [Stripe<'a, T>; 3]) -> Recon<'a, T> {
        Recon { planes, coefs: vec![0; 1024], pred: [vec![0; 64 * 64], vec![0; 64 * 64]], mc: McScratch::new() }
    }
}

/// Blocks parsed but not reconstructed yet: their mode info, and each transform block's tokens (how many scan
/// positions were read, and the coefficients written: position and dequantized value). With row
/// multithreading, a tile column's parsing (the boolean decoder's work, in order) runs ahead of its
/// reconstruction, which threads share superblock row by superblock row, as libvpx's row-MT does.
#[derive(Default)]
pub(crate) struct Parsed {
    blocks: Vec<Block>,
    /// Per transform block with tokens: the eob and how many coefficients follow in `coefs`.
    txs: Vec<(u16, u16)>,
    coefs: Vec<(u16, i32)>,
    /// Where each superblock's blocks end.
    sb_ends: Vec<u32>,
}

impl Parsed {
    /// How many superblocks.
    pub fn sb_count(&self) -> usize {
        self.sb_ends.len()
    }
}

/// How far the reconstruction of a [`Parsed`] has got.
#[derive(Default)]
pub(crate) struct Cursor {
    block: usize,
    tx: usize,
    coef: usize,
}

/// A tile column's writable share of the frame and its decoding state.
pub(crate) struct TileCtx<'a, T> {
    /// Where its blocks are reconstructed as soon as they are parsed (`None`: they are kept in `parsed`, for row
    /// multithreading).
    pub rc: Option<Recon<'a, T>>,
    pub parsed: Parsed,
    pub mi: Stripe<'a, MiInfo>,
    /// Above contexts of this column: nonzero flags per plane (4x4 units), partition and segment prediction (8x8).
    pub above_nz: [&'a mut [u8]; 3],
    pub above_nz_x0: [usize; 3],
    pub above_part: &'a mut [u8],
    pub above_seg_pred: &'a mut [u8],
    pub mi_col_start: usize,
    pub mi_col_end: usize,
    pub counts: Box<Counts>,
    left_nz: [[u8; 16]; 3],
    left_part: [u8; 8],
    left_seg_pred: [u8; 8],
    eob_total: usize,
}

impl<'a, T: Pixel> TileCtx<'a, T> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        planes: [Stripe<'a, T>; 3],
        mi: Stripe<'a, MiInfo>,
        above_nz: [&'a mut [u8]; 3],
        above_nz_x0: [usize; 3],
        above_part: &'a mut [u8],
        above_seg_pred: &'a mut [u8],
        mi_col_start: usize,
        mi_col_end: usize,
    ) -> TileCtx<'a, T> {
        TileCtx {
            rc: Some(Recon::new(planes)),
            parsed: Parsed::default(),
            mi,
            above_nz,
            above_nz_x0,
            above_part,
            above_seg_pred,
            mi_col_start,
            mi_col_end,
            counts: Box::default(),
            left_nz: [[0; 16]; 3],
            left_part: [0; 8],
            left_seg_pred: [0; 8],
            eob_total: 0,
        }
    }
}

/// The block being decoded.
#[derive(Clone, Copy, Default)]
struct Block {
    r: usize,
    c: usize,
    size: u8,
    avail_u: bool,
    avail_l: bool,
    skip: bool,
    tx_size: u8,
    is_inter: bool,
    y_mode: u8,
    sub_modes: [u8; 4],
    uv_mode: u8,
    segment_id: u8,
    ref_frame: [i8; 2],
    interp_filter: u8,
    mv: [[Mv; 4]; 2],
}

/// Scan order and each position's two context neighbours, for one transform size and type.
struct Scan {
    scan: &'static [u16],
    nb: Vec<[u16; 2]>,
}

fn scans() -> &'static [[Scan; 3]; 4] {
    static S: OnceLock<[[Scan; 3]; 4]> = OnceLock::new();
    S.get_or_init(|| {
        // Types: 0 default (both neighbours), 1 column scan (above), 2 row scan (left).
        let make = |tx: usize, ty: usize| {
            let scan: &'static [u16] = match (tx, ty) {
                (0, 0) => &DEFAULT_SCAN_4X4,
                (0, 1) => &COL_SCAN_4X4,
                (0, 2) => &ROW_SCAN_4X4,
                (1, 0) => &DEFAULT_SCAN_8X8,
                (1, 1) => &COL_SCAN_8X8,
                (1, 2) => &ROW_SCAN_8X8,
                (2, 0) => &DEFAULT_SCAN_16X16,
                (2, 1) => &COL_SCAN_16X16,
                (2, 2) => &ROW_SCAN_16X16,
                _ => &DEFAULT_SCAN_32X32,
            };
            let n = 4usize << tx;
            let nb = scan
                .iter()
                .enumerate()
                .map(|(c, &pos)| {
                    if c == 0 {
                        return [0, 0];
                    }
                    let pos = pos as usize;
                    let (i, j) = (pos / n, pos % n);
                    let r = if i > 0 && j > 0 {
                        let a = (i - 1) * n + j;
                        let a2 = i * n + j - 1;
                        match ty {
                            1 => [a, a],
                            2 => [a2, a2],
                            _ => [a, a2],
                        }
                    } else if i > 0 {
                        [(i - 1) * n + j; 2]
                    } else {
                        [i * n + j - 1; 2]
                    };
                    [r[0] as u16, r[1] as u16]
                })
                .collect();
            Scan { scan, nb }
        };
        std::array::from_fn(|tx| std::array::from_fn(|ty| make(tx, if tx == 3 { 0 } else { ty })))
    })
}

#[inline]
fn round_q2(v: i32) -> i32 {
    (if v < 0 { v - 1 } else { v + 1 }) / 2
}

#[inline]
fn round_q4(v: i32) -> i32 {
    (if v < 0 { v - 2 } else { v + 2 }) / 4
}

/// Where a tile column is in its tile rows: the tiles (data, first and end mode-info rows), the next one to start,
/// and the boolean decoder of the current one.
pub(crate) struct TileRows<'d> {
    tiles: &'d [(&'d [u8], usize, usize)],
    next: usize,
    bd: Option<BoolDecoder<'d>>,
}

impl<'d> TileRows<'d> {
    pub fn new(tiles: &'d [(&'d [u8], usize, usize)]) -> TileRows<'d> {
        TileRows { tiles, next: 0, bd: None }
    }
}

/// Decodes the superblock row starting at mode-info row `r` of a tile column (rows in order, from the top). A tile
/// that starts at or before `r` starts its boolean decoder here (empty tiles too, which only check their marker).
pub(crate) fn decode_sb_row<T: Pixel>(
    f: &FrameInfo<T>,
    t: &mut TileCtx<T>,
    rows: &mut TileRows,
    r: usize,
) -> Result<()> {
    while let Some(&(data, start, _)) = rows.tiles.get(rows.next)
        && start <= r
    {
        let mut bd = BoolDecoder::new(data);
        if bd.read(128) {
            return Err(Error::Invalid("VP9 tile marker"));
        }
        rows.bd = Some(bd);
        rows.next += 1;
    }
    let bd = rows.bd.as_mut().ok_or(Error::Invalid("VP9 tile rows"))?;
    let mut d = TileDecoder { f, t };
    d.t.left_nz = [[0; 16]; 3];
    d.t.left_part = [0; 8];
    d.t.left_seg_pred = [0; 8];
    for c in (d.t.mi_col_start..d.t.mi_col_end).step_by(8) {
        d.decode_partition(bd, r, c, BLOCK_64X64)?;
        if d.t.rc.is_none() {
            let p = &mut d.t.parsed;
            p.sb_ends.push(p.blocks.len() as u32);
        }
    }
    Ok(())
}

/// Reconstructs superblock `sb` (its index in the superblock row) of a parsed superblock row.
pub(crate) fn recon_sb<T: Pixel>(
    f: &FrameInfo<T>,
    rc: &mut Recon<T>,
    p: &Parsed,
    sb: usize,
    cur: &mut Cursor,
) -> Result<()> {
    let end = p.sb_ends[sb] as usize;
    while cur.block < end {
        recon_block(f, rc, p, cur)?;
    }
    Ok(())
}

struct TileDecoder<'f, 'a, 'b, T> {
    f: &'f FrameInfo<'a, T>,
    t: &'f mut TileCtx<'b, T>,
}

impl<T: Pixel> TileDecoder<'_, '_, '_, T> {
    fn decode_partition(&mut self, bd: &mut BoolDecoder, r: usize, c: usize, bsize: u8) -> Result<()> {
        let f = self.f;
        if r >= f.mi_rows || c >= f.mi_cols {
            return Ok(());
        }
        let num8x8 = NUM_8X8_WIDE[bsize as usize] as usize;
        let half = num8x8 >> 1;
        let has_rows = r + half < f.mi_rows;
        let has_cols = c + half < f.mi_cols;
        // Context (section 9.3.2).
        let bsl = MI_WIDTH_LOG2[bsize as usize] as usize;
        let boffset = 3 - bsl;
        let mut above = 0;
        let mut left = 0;
        let ac = c - self.t.mi_col_start;
        for i in 0..num8x8 {
            above |= self.t.above_part[ac + i];
            left |= self.t.left_part[(r + i) & 7];
        }
        let above = (above & (1 << boffset) != 0) as usize;
        let left = (left & (1 << boffset) != 0) as usize;
        let ctx = bsl * 4 + left * 2 + above;
        let probs = if f.h.frame_is_intra() { &KF_PARTITION_PROBS[ctx] } else { &f.fc.partition[ctx] };
        let partition = if has_rows && has_cols {
            bd.read_tree(&PARTITION_TREE, probs) as usize
        } else if has_cols {
            if bd.read(probs[1]) { 3 } else { 1 }
        } else if has_rows {
            if bd.read(probs[2]) { 3 } else { 2 }
        } else {
            3
        };
        self.t.counts.partition[ctx][partition] += 1;
        let subsize = SUBSIZE[partition][bsize as usize];
        if subsize == BLOCK_INVALID {
            return Err(Error::Invalid("VP9 partition"));
        }
        if subsize < BLOCK_8X8 || partition == 0 {
            self.decode_block(bd, r, c, subsize)?;
        } else if partition == 1 {
            self.decode_block(bd, r, c, subsize)?;
            if has_rows {
                self.decode_block(bd, r + half, c, subsize)?;
            }
        } else if partition == 2 {
            self.decode_block(bd, r, c, subsize)?;
            if has_cols {
                self.decode_block(bd, r, c + half, subsize)?;
            }
        } else {
            self.decode_partition(bd, r, c, subsize)?;
            self.decode_partition(bd, r, c + half, subsize)?;
            self.decode_partition(bd, r + half, c, subsize)?;
            self.decode_partition(bd, r + half, c + half, subsize)?;
        }
        if bsize == BLOCK_8X8 || partition != 3 {
            let a = 15u8 >> B_WIDTH_LOG2[subsize as usize];
            let l = 15u8 >> B_HEIGHT_LOG2[subsize as usize];
            for i in 0..num8x8 {
                self.t.above_part[ac + i] = a;
                self.t.left_part[(r + i) & 7] = l;
            }
        }
        Ok(())
    }

    #[inline]
    fn mi(&self, r: usize, c: usize) -> &MiInfo {
        &self.t.mi.rows[r][c - self.t.mi.x0]
    }

    fn decode_block(&mut self, bd: &mut BoolDecoder, r: usize, c: usize, size: u8) -> Result<()> {
        let f = self.f;
        let mut b = Block {
            r,
            c,
            size,
            avail_u: r > 0,
            avail_l: c > self.t.mi_col_start,
            ref_frame: [0, -1],
            ..Default::default()
        };
        if f.h.frame_is_intra() {
            self.intra_frame_mode_info(bd, &mut b);
        } else {
            self.inter_frame_mode_info(bd, &mut b)?;
        }
        self.t.eob_total = 0;
        self.residual(bd, &b)?;
        self.t.parsed.blocks.push(b);
        if let Some(rc) = &mut self.t.rc {
            // Reconstructed now, and forgotten.
            let p = &mut self.t.parsed;
            recon_block(f, rc, p, &mut Cursor::default())?;
            p.blocks.clear();
            p.txs.clear();
            p.coefs.clear();
        }
        if b.is_inter && size >= BLOCK_8X8 && self.t.eob_total == 0 {
            b.skip = true;
        }
        let info = MiInfo {
            size,
            skip: b.skip,
            tx_size: b.tx_size,
            y_mode: b.y_mode,
            segment_id: b.segment_id,
            ref_frame: b.ref_frame,
            interp_filter: b.interp_filter,
            sub_modes: b.sub_modes,
            mv: b.mv,
        };
        let bh = (NUM_8X8_HIGH[size as usize] as usize).min(f.mi_rows - r);
        let bw = (NUM_8X8_WIDE[size as usize] as usize).min(f.mi_cols - c);
        let x0 = c - self.t.mi.x0;
        for y in 0..bh {
            self.t.mi.rows[r + y][x0..x0 + bw].fill(info);
        }
        Ok(())
    }

    fn read_skip(&mut self, bd: &mut BoolDecoder, b: &Block) -> bool {
        if self.f.seg.active(b.segment_id, SEG_LVL_SKIP) {
            return true;
        }
        let mut ctx = 0;
        if b.avail_u {
            ctx += self.mi(b.r - 1, b.c).skip as usize;
        }
        if b.avail_l {
            ctx += self.mi(b.r, b.c - 1).skip as usize;
        }
        let s = bd.read(self.f.fc.skip[ctx]);
        self.t.counts.skip[ctx][s as usize] += 1;
        s
    }

    fn read_tx_size(&mut self, bd: &mut BoolDecoder, b: &Block, allow_select: bool) -> u8 {
        let max_tx = MAX_TXSIZE[b.size as usize];
        let h = self.f.h;
        if allow_select && h.tx_mode == TX_MODE_SELECT && b.size >= BLOCK_8X8 {
            let mut above = max_tx;
            let mut left = max_tx;
            if b.avail_u {
                let m = self.mi(b.r - 1, b.c);
                if !m.skip {
                    above = m.tx_size;
                }
            }
            if b.avail_l {
                let m = self.mi(b.r, b.c - 1);
                if !m.skip {
                    left = m.tx_size;
                }
            }
            if !b.avail_l {
                left = above;
            }
            if !b.avail_u {
                above = left;
            }
            let ctx = ((above + left) > max_tx) as usize;
            let fc = self.f.fc;
            let tx = match max_tx {
                3 => {
                    let v = bd.read_tree(&TX_SIZE_32_TREE, &fc.tx32[ctx]) as u8;
                    self.t.counts.tx32[ctx][v as usize] += 1;
                    v
                }
                2 => {
                    let v = bd.read_tree(&TX_SIZE_16_TREE, &fc.tx16[ctx]) as u8;
                    self.t.counts.tx16[ctx][v as usize] += 1;
                    v
                }
                _ => {
                    let v = bd.read_tree(&TX_SIZE_8_TREE, &fc.tx8[ctx]) as u8;
                    self.t.counts.tx8[ctx][v as usize] += 1;
                    v
                }
            };
            return tx;
        }
        max_tx.min(TX_MODE_TO_BIGGEST[h.tx_mode as usize])
    }

    fn intra_frame_mode_info(&mut self, bd: &mut BoolDecoder, b: &mut Block) {
        let f = self.f;
        b.segment_id =
            if f.seg.enabled && f.seg.update_map { bd.read_tree(&SEGMENT_TREE, &f.seg.tree_probs) as u8 } else { 0 };
        b.skip = self.read_skip(bd, b);
        b.tx_size = self.read_tx_size(bd, b, true);
        b.ref_frame = [0, -1];
        b.is_inter = false;
        let above_modes = if b.avail_u { Some(self.mi(b.r - 1, b.c).sub_modes) } else { None };
        let left_modes = if b.avail_l { Some(self.mi(b.r, b.c - 1).sub_modes) } else { None };
        if b.size >= BLOCK_8X8 {
            let a = above_modes.map_or(0, |m| m[2]) as usize;
            let l = left_modes.map_or(0, |m| m[1]) as usize;
            let m = bd.read_tree(&INTRA_MODE_TREE, &KF_Y_MODE_PROBS[a][l]) as u8;
            b.y_mode = m;
            b.sub_modes = [m; 4];
        } else {
            let w4 = NUM_4X4_WIDE[b.size as usize] as usize;
            let h4 = NUM_4X4_HIGH[b.size as usize] as usize;
            let mut m = 0;
            for idy in (0..2).step_by(h4) {
                for idx in (0..2).step_by(w4) {
                    let a = if idy > 0 { b.sub_modes[idx] } else { above_modes.map_or(0, |m| m[2 + idx]) } as usize;
                    let l =
                        if idx > 0 { b.sub_modes[idy * 2] } else { left_modes.map_or(0, |m| m[1 + idy * 2]) } as usize;
                    m = bd.read_tree(&INTRA_MODE_TREE, &KF_Y_MODE_PROBS[a][l]) as u8;
                    for y2 in 0..h4 {
                        for x2 in 0..w4 {
                            b.sub_modes[(idy + y2) * 2 + idx + x2] = m;
                        }
                    }
                }
            }
            b.y_mode = m;
        }
        b.uv_mode = bd.read_tree(&INTRA_MODE_TREE, &KF_UV_MODE_PROBS[b.y_mode as usize]) as u8;
    }

    fn get_segment_id(&self, b: &Block) -> u8 {
        let f = self.f;
        let bw = NUM_8X8_WIDE[b.size as usize] as usize;
        let bh = NUM_8X8_HIGH[b.size as usize] as usize;
        let xmis = (f.mi_cols - b.c).min(bw);
        let ymis = (f.mi_rows - b.r).min(bh);
        let mut seg = 7;
        for y in 0..ymis {
            for x in 0..xmis {
                seg = seg.min(f.prev_seg_ids[(b.r + y) * f.mi_cols + b.c + x]);
            }
        }
        seg
    }

    fn inter_frame_mode_info(&mut self, bd: &mut BoolDecoder, b: &mut Block) -> Result<()> {
        let f = self.f;
        let fc = f.fc;
        let left = if b.avail_l { Some(*self.mi(b.r, b.c - 1)) } else { None };
        let above = if b.avail_u { Some(*self.mi(b.r - 1, b.c)) } else { None };
        let nb = Neighbours::new(above.as_ref(), left.as_ref());
        // Segment id.
        b.segment_id = 0;
        if f.seg.enabled {
            let predicted = self.get_segment_id(b);
            if f.seg.update_map {
                if f.seg.temporal_update {
                    let ac = b.c - self.t.mi_col_start;
                    let ctx = (self.t.left_seg_pred[b.r & 7] + self.t.above_seg_pred[ac]) as usize;
                    let pred = bd.read(f.seg.pred_probs[ctx]);
                    b.segment_id = if pred { predicted } else { bd.read_tree(&SEGMENT_TREE, &f.seg.tree_probs) as u8 };
                    for i in 0..NUM_8X8_WIDE[b.size as usize] as usize {
                        self.t.above_seg_pred[ac + i] = pred as u8;
                    }
                    for i in 0..NUM_8X8_HIGH[b.size as usize] as usize {
                        self.t.left_seg_pred[(b.r + i) & 7] = pred as u8;
                    }
                } else {
                    b.segment_id = bd.read_tree(&SEGMENT_TREE, &f.seg.tree_probs) as u8;
                }
            } else {
                b.segment_id = predicted;
            }
        }
        b.skip = self.read_skip(bd, b);
        // Is inter.
        b.is_inter = if f.seg.active(b.segment_id, SEG_LVL_REF_FRAME) {
            f.seg.feature_data[b.segment_id as usize][SEG_LVL_REF_FRAME] != 0
        } else {
            let ctx = if b.avail_u && b.avail_l {
                if nb.left_intra && nb.above_intra { 3 } else { (nb.left_intra || nb.above_intra) as usize }
            } else if b.avail_u || b.avail_l {
                2 * (if b.avail_u { nb.above_intra } else { nb.left_intra }) as usize
            } else {
                0
            };
            let v = bd.read(fc.is_inter[ctx]);
            self.t.counts.is_inter[ctx][v as usize] += 1;
            v
        };
        b.tx_size = self.read_tx_size(bd, b, !b.skip || !b.is_inter);
        if b.is_inter {
            self.inter_block_mode_info(bd, b, &nb, above.as_ref(), left.as_ref())?;
        } else {
            b.ref_frame = [0, -1];
            if b.size >= BLOCK_8X8 {
                let ctx = SIZE_GROUP[b.size as usize] as usize;
                let m = bd.read_tree(&INTRA_MODE_TREE, &fc.y_mode[ctx]) as u8;
                self.t.counts.intra_mode[ctx][m as usize] += 1;
                b.y_mode = m;
                b.sub_modes = [m; 4];
            } else {
                let w4 = NUM_4X4_WIDE[b.size as usize] as usize;
                let h4 = NUM_4X4_HIGH[b.size as usize] as usize;
                let mut m = 0;
                for idy in (0..2).step_by(h4) {
                    for idx in (0..2).step_by(w4) {
                        m = bd.read_tree(&INTRA_MODE_TREE, &fc.y_mode[0]) as u8;
                        self.t.counts.intra_mode[0][m as usize] += 1;
                        for y2 in 0..h4 {
                            for x2 in 0..w4 {
                                b.sub_modes[(idy + y2) * 2 + idx + x2] = m;
                            }
                        }
                    }
                }
                b.y_mode = m;
            }
            let uv = bd.read_tree(&INTRA_MODE_TREE, &fc.uv_mode[b.y_mode as usize]) as u8;
            self.t.counts.uv_mode[b.y_mode as usize][uv as usize] += 1;
            b.uv_mode = uv;
        }
        Ok(())
    }

    fn inter_block_mode_info(
        &mut self,
        bd: &mut BoolDecoder,
        b: &mut Block,
        nb: &Neighbours,
        above: Option<&MiInfo>,
        left: Option<&MiInfo>,
    ) -> Result<()> {
        let f = self.f;
        let fc = f.fc;
        self.read_ref_frames(bd, b, nb);
        for j in 0..2 {
            if b.ref_frame[j] > 0 && !f.has_ref[b.ref_frame[j] as usize - 1] {
                return Err(Error::MissingReference);
            }
        }
        let mut nearest = [Mv::default(); 2];
        let mut near = [Mv::default(); 2];
        let mut best = [Mv::default(); 2];
        let mut mode_context = [0u8; 4];
        for j in 0..2 {
            if b.ref_frame[j] > 0 {
                let rf = b.ref_frame[j];
                let (mut list, ctx) = self.find_mv_refs(b, rf, -1);
                mode_context[rf as usize] = ctx;
                // find_best_ref_mvs.
                for mv in list.iter_mut() {
                    let (mut dr, mut dc) = (mv.row as i32, mv.col as i32);
                    if !f.h.allow_high_precision_mv || !use_mv_hp(*mv) {
                        if dr & 1 != 0 {
                            dr += if dr > 0 { -1 } else { 1 };
                        }
                        if dc & 1 != 0 {
                            dc += if dc > 0 { -1 } else { 1 };
                        }
                    }
                    *mv = self.clamp_mv(b, dr, dc, (160 - 4) << 3);
                }
                nearest[j] = list[0];
                near[j] = list[1];
                best[j] = list[0];
            }
        }
        let is_compound = b.ref_frame[1] > 0;
        let inter_ctx = mode_context[b.ref_frame[0] as usize] as usize;
        if f.seg.active(b.segment_id, SEG_LVL_SKIP) {
            b.y_mode = ZEROMV;
        } else if b.size >= BLOCK_8X8 {
            let m = bd.read_tree(&INTER_MODE_TREE, &fc.inter_mode[inter_ctx]) as usize;
            self.t.counts.inter_mode[inter_ctx][m] += 1;
            b.y_mode = NEARESTMV + m as u8;
        }
        b.interp_filter = if f.h.interp_filter == SWITCHABLE {
            let li = match left {
                Some(m) if m.ref_frame[0] > 0 => m.interp_filter,
                _ => 3,
            };
            let ai = match above {
                Some(m) if m.ref_frame[0] > 0 => m.interp_filter,
                _ => 3,
            };
            let ctx = if li == ai {
                li
            } else if li == 3 && ai != 3 {
                ai
            } else if li != 3 && ai == 3 {
                li
            } else {
                3
            } as usize;
            let v = bd.read_tree(&INTERP_FILTER_TREE, &fc.interp_filter[ctx]) as u8;
            self.t.counts.interp_filter[ctx][v as usize] += 1;
            v
        } else {
            f.h.interp_filter
        };
        if b.size < BLOCK_8X8 {
            let w4 = NUM_4X4_WIDE[b.size as usize] as usize;
            let h4 = NUM_4X4_HIGH[b.size as usize] as usize;
            for idy in (0..2).step_by(h4) {
                for idx in (0..2).step_by(w4) {
                    let m = bd.read_tree(&INTER_MODE_TREE, &fc.inter_mode[inter_ctx]) as usize;
                    self.t.counts.inter_mode[inter_ctx][m] += 1;
                    b.y_mode = NEARESTMV + m as u8;
                    let block = idy * 2 + idx;
                    let mut sub_nearest = nearest;
                    let mut sub_near = near;
                    if b.y_mode == NEARESTMV || b.y_mode == NEARMV {
                        for j in 0..1 + is_compound as usize {
                            let (n0, n1) = self.append_sub8x8_mvs(b, block, j);
                            sub_nearest[j] = n0;
                            sub_near[j] = n1;
                        }
                    }
                    let mv = self.assign_mv(bd, b, is_compound, &sub_nearest, &sub_near, &best)?;
                    for y2 in 0..h4 {
                        for x2 in 0..w4 {
                            let blk = (idy + y2) * 2 + idx + x2;
                            for (rl, m) in mv.iter().enumerate().take(1 + is_compound as usize) {
                                b.mv[rl][blk] = *m;
                            }
                        }
                    }
                }
            }
        } else {
            let mv = self.assign_mv(bd, b, is_compound, &nearest, &near, &best)?;
            for (rl, m) in mv.iter().enumerate().take(1 + is_compound as usize) {
                b.mv[rl] = [*m; 4];
            }
        }
        Ok(())
    }

    fn read_ref_frames(&mut self, bd: &mut BoolDecoder, b: &mut Block, nb: &Neighbours) {
        let f = self.f;
        let fc = f.fc;
        let h = f.h;
        if f.seg.active(b.segment_id, SEG_LVL_REF_FRAME) {
            b.ref_frame = [f.seg.feature_data[b.segment_id as usize][SEG_LVL_REF_FRAME] as i8, -1];
            return;
        }
        let comp_mode = if h.reference_mode == REFERENCE_MODE_SELECT {
            let ctx = nb.comp_mode_ctx(b, h);
            let v = bd.read(fc.comp_mode[ctx]);
            self.t.counts.comp_mode[ctx][v as usize] += 1;
            v as u8
        } else {
            h.reference_mode
        };
        if comp_mode == COMPOUND_REFERENCE {
            let idx = f.sign_bias[h.comp_fixed_ref as usize] as usize;
            let ctx = nb.comp_ref_ctx(b, h, &f.sign_bias);
            let v = bd.read(fc.comp_ref[ctx]);
            self.t.counts.comp_ref[ctx][v as usize] += 1;
            b.ref_frame[idx] = h.comp_fixed_ref as i8;
            b.ref_frame[1 - idx] = h.comp_var_ref[v as usize] as i8;
        } else {
            let ctx = nb.single_ref_p1_ctx(b);
            let p1 = bd.read(fc.single_ref[ctx][0]);
            self.t.counts.single_ref[ctx][0][p1 as usize] += 1;
            let rf = if p1 {
                let ctx = nb.single_ref_p2_ctx(b);
                let p2 = bd.read(fc.single_ref[ctx][1]);
                self.t.counts.single_ref[ctx][1][p2 as usize] += 1;
                if p2 { 3 } else { 2 }
            } else {
                1
            };
            b.ref_frame = [rf, -1];
        }
    }

    fn assign_mv(
        &mut self,
        bd: &mut BoolDecoder,
        b: &Block,
        is_compound: bool,
        nearest: &[Mv; 2],
        near: &[Mv; 2],
        best: &[Mv; 2],
    ) -> Result<[Mv; 2]> {
        let mut mv = [Mv::default(); 2];
        for i in 0..1 + is_compound as usize {
            mv[i] = match b.y_mode {
                NEWMV => self.read_mv(bd, best[i]),
                NEARESTMV => nearest[i],
                NEARMV => near[i],
                _ => Mv::default(),
            };
        }
        Ok(mv)
    }

    fn read_mv(&mut self, bd: &mut BoolDecoder, best: Mv) -> Mv {
        let f = self.f;
        let use_hp = f.h.allow_high_precision_mv && use_mv_hp(best);
        let joint = bd.read_tree(&MV_JOINT_TREE, &f.fc.mv_joint) as usize;
        self.t.counts.mv_joint[joint] += 1;
        let mut diff = [0i32; 2];
        if joint == 2 || joint == 3 {
            diff[0] = self.read_mv_component(bd, 0, use_hp);
        }
        if joint == 1 || joint == 3 {
            diff[1] = self.read_mv_component(bd, 1, use_hp);
        }
        Mv { row: (best.row as i32 + diff[0]) as i16, col: (best.col as i32 + diff[1]) as i16 }
    }

    fn read_mv_component(&mut self, bd: &mut BoolDecoder, comp: usize, use_hp: bool) -> i32 {
        let fc = self.f.fc;
        let cnt = &mut self.t.counts;
        let sign = bd.read(fc.mv_sign[comp]);
        cnt.mv_sign[comp][sign as usize] += 1;
        let class = bd.read_tree(&MV_CLASS_TREE, &fc.mv_class[comp]) as usize;
        cnt.mv_class[comp][class] += 1;

        let mag = if class == 0 {
            let c0 = bd.read(fc.mv_class0_bit[comp]) as usize;
            cnt.mv_class0_bit[comp][c0] += 1;
            let fr = bd.read_tree(&MV_FR_TREE, &fc.mv_class0_fr[comp][c0]) as usize;
            cnt.mv_class0_fr[comp][c0][fr] += 1;
            let hp = if use_hp { bd.read(fc.mv_class0_hp[comp]) as usize } else { 1 };
            cnt.mv_class0_hp[comp][hp] += 1;
            ((c0 << 3) | (fr << 1) | hp) as i32 + 1
        } else {
            let mut d = 0;
            for i in 0..class {
                let bit = bd.read(fc.mv_bits[comp][i]) as usize;
                cnt.mv_bits[comp][i][bit] += 1;
                d |= bit << i;
            }
            let fr = bd.read_tree(&MV_FR_TREE, &fc.mv_fr[comp]) as usize;
            cnt.mv_fr[comp][fr] += 1;
            let hp = if use_hp { bd.read(fc.mv_hp[comp]) as usize } else { 1 };
            cnt.mv_hp[comp][hp] += 1;
            (2 << (class + 2)) + ((d << 3) | (fr << 1) | hp) as i32 + 1
        };
        if sign { -mag } else { mag }
    }

    fn clamp_mv(&self, b: &Block, row: i32, col: i32, border: i32) -> Mv {
        let f = self.f;
        let bh = NUM_8X8_HIGH[b.size as usize] as i32;
        let bw = NUM_8X8_WIDE[b.size as usize] as i32;
        let to_top = -((b.r as i32 * 8) * 8);
        let to_bottom = ((f.mi_rows as i32 - bh - b.r as i32) * 8) * 8;
        let to_left = -((b.c as i32 * 8) * 8);
        let to_right = ((f.mi_cols as i32 - bw - b.c as i32) * 8) * 8;
        Mv {
            row: row.clamp(to_top - border, to_bottom + border) as i16,
            col: col.clamp(to_left - border, to_right + border) as i16,
        }
    }

    /// Section 6.5.1: the two candidate motion vectors for `ref_frame` (clamped), and the mode context.
    fn find_mv_refs(&self, b: &Block, ref_frame: i8, block: isize) -> ([Mv; 2], u8) {
        let f = self.f;
        let mut list = [Mv::default(); 2];
        let mut count = 0;
        let mut add = |list: &mut [Mv; 2], mv: Mv| {
            if count >= 2 || (count == 1 && mv == list[0]) {
                return;
            }
            list[count] = mv;
            count += 1;
        };
        let mut different_ref_found = false;
        let mut context_counter = 0usize;
        let search = &MV_REF_BLOCKS[b.size as usize];
        let inside = |r: isize, c: isize| {
            r >= 0 && (r as usize) < f.mi_rows && c >= self.t.mi_col_start as isize && (c as usize) < self.t.mi_col_end
        };
        for (i, s) in search.iter().enumerate().take(2) {
            let (cr, cc) = (b.r as isize + s[0] as isize, b.c as isize + s[1] as isize);
            if inside(cr, cc) {
                let cand = self.mi(cr as usize, cc as usize);
                different_ref_found = true;
                context_counter += MODE_2_COUNTER[cand.y_mode as usize] as usize;
                for j in 0..2 {
                    if cand.ref_frame[j] == ref_frame {
                        let idx = if block >= 0 {
                            IDX_N_COLUMN_TO_SUBBLOCK[block as usize][(search[i][1] == 0) as usize]
                        } else {
                            3
                        };
                        add(&mut list, cand.mv[j][idx]);
                        break;
                    }
                }
            }
        }
        for s in search.iter().skip(2) {
            let (cr, cc) = (b.r as isize + s[0] as isize, b.c as isize + s[1] as isize);
            if inside(cr, cc) {
                let cand = self.mi(cr as usize, cc as usize);
                different_ref_found = true;
                for j in 0..2 {
                    if cand.ref_frame[j] == ref_frame {
                        add(&mut list, cand.mv[j][3]);
                        break;
                    }
                }
            }
        }
        let prev = f.prev_mvs.map(|p| p[b.r * f.mi_cols + b.c]);
        if let Some(p) = prev {
            for j in 0..2 {
                if p.ref_frame[j] == ref_frame {
                    add(&mut list, p.mv[j]);
                    break;
                }
            }
        }
        let sign_bias = f.sign_bias;
        let scale = |rf: i8, mv: Mv| {
            if sign_bias[rf as usize] != sign_bias[ref_frame as usize] {
                Mv { row: mv.row.wrapping_neg(), col: mv.col.wrapping_neg() }
            } else {
                mv
            }
        };
        let mut diff_add = |list: &mut [Mv; 2], rfs: [i8; 2], mvs: [Mv; 2]| {
            let same = mvs[0] == mvs[1];
            if rfs[0] > 0 && rfs[0] != ref_frame {
                add(list, scale(rfs[0], mvs[0]));
            }
            if rfs[1] > 0 && rfs[1] != ref_frame && !same {
                add(list, scale(rfs[1], mvs[1]));
            }
        };
        if different_ref_found {
            for s in search.iter() {
                let (cr, cc) = (b.r as isize + s[0] as isize, b.c as isize + s[1] as isize);
                if inside(cr, cc) {
                    let cand = self.mi(cr as usize, cc as usize);
                    diff_add(&mut list, cand.ref_frame, [cand.mv[0][3], cand.mv[1][3]]);
                }
            }
        }
        if let Some(p) = prev {
            diff_add(&mut list, p.ref_frame, p.mv);
        }
        let ctx = COUNTER_TO_CONTEXT[context_counter];
        for mv in list.iter_mut() {
            *mv = self.clamp_mv(b, mv.row as i32, mv.col as i32, 128);
        }
        (list, ctx)
    }

    fn append_sub8x8_mvs(&self, b: &Block, block: usize, ref_list: usize) -> (Mv, Mv) {
        let (list, _) = self.find_mv_refs(b, b.ref_frame[ref_list], block as isize);
        let mut out = [Mv::default(); 2];
        let mut dst;
        let bm = &b.mv[ref_list];
        if block == 0 {
            out = list;
            dst = 2;
        } else if block <= 2 {
            out[0] = bm[0];
            dst = 1;
        } else {
            out[0] = bm[2];
            dst = 1;
            for idx in [1, 0] {
                if dst < 2 && bm[idx] != out[0] {
                    out[dst] = bm[idx];
                    dst += 1;
                }
            }
        }
        for n in 0..2 {
            if dst < 2 && list[n] != out[0] {
                out[dst] = list[n];
                dst += 1;
            }
        }
        if dst < 2 {
            out[dst] = Mv::default();
        }
        (out[0], out[1])
    }

    /// Reads a block's tokens (into `parsed`).
    fn residual(&mut self, bd: &mut BoolDecoder, b: &Block) -> Result<()> {
        let f = self.f;
        let bsize = b.size.max(BLOCK_8X8);
        for plane in 0..3 {
            let (sx, sy) = if plane > 0 { (f.ssx, f.ssy) } else { (0, 0) };
            let tx = if plane > 0 { super::lf::uv_tx_size(b.size, b.tx_size, sx, sy) } else { b.tx_size } as usize;
            let step = 1 << tx;
            let psize = plane_block_size(bsize, sx, sy);
            if psize == BLOCK_INVALID {
                return Err(Error::Invalid("VP9 block size for its subsampling"));
            }
            let w4 = NUM_4X4_WIDE[psize as usize] as usize;
            let h4 = NUM_4X4_HIGH[psize as usize] as usize;
            let base_x = (b.c * 8) >> sx;
            let base_y = (b.r * 8) >> sy;
            let max_x = (f.mi_cols * 8) >> sx;
            let max_y = (f.mi_rows * 8) >> sy;
            let mut block_idx = 0;
            for y in (0..h4).step_by(step) {
                for x in (0..w4).step_by(step) {
                    let sx_ = base_x + 4 * x;
                    let sy_ = base_y + 4 * y;
                    let mut nonzero = false;
                    if sx_ < max_x && sy_ < max_y && !b.skip {
                        let first = self.t.parsed.coefs.len();
                        let eob = self.tokens(bd, b, plane, sx_, sy_, tx, block_idx, max_x, max_y);
                        let p = &mut self.t.parsed;
                        p.txs.push((eob as u16, (p.coefs.len() - first) as u16));
                        nonzero = eob > 0;
                        self.t.eob_total += eob;
                    }
                    let ax = (sx_ >> 2) - self.t.above_nz_x0[plane];
                    let ly = (sy_ >> 2) & 15;
                    let an = &mut self.t.above_nz[plane];
                    for i in 0..step {
                        an[ax + i] = nonzero as u8;
                    }
                    for i in 0..step {
                        self.t.left_nz[plane][(ly + i) & 15] = nonzero as u8;
                    }
                    block_idx += 1;
                }
            }
        }
        Ok(())
    }

    fn tx_type(&self, b: &Block, plane: usize, tx: usize, block_idx: usize) -> u8 {
        tx_type(self.f.h.lossless, b, plane, tx, block_idx)
    }

    /// Reads a transform block's tokens into `coefs` (dequantized); returns how many scan positions were read.
    #[allow(clippy::too_many_arguments)]
    fn tokens(
        &mut self,
        bd: &mut BoolDecoder,
        b: &Block,
        plane: usize,
        x: usize,
        y: usize,
        tx: usize,
        block_idx: usize,
        max_x: usize,
        max_y: usize,
    ) -> usize {
        let f = self.f;
        let tx_type = self.tx_type(b, plane, tx, block_idx);
        let ty = match tx_type {
            2 => 1,
            1 => 2,
            _ => 0,
        };
        let sc = &scans()[tx][ty];
        // The first token's context: are the neighbouring blocks' coefficients nonzero?
        let n = 1 << tx;
        let x4 = x >> 2;
        let y4 = y >> 2;
        let mx4 = max_x >> 2;
        let my4 = max_y >> 2;
        let mut above = 0;
        let mut left = 0;
        let ax = x4 - self.t.above_nz_x0[plane];
        for i in 0..n {
            if x4 + i < mx4 {
                above |= self.t.above_nz[plane][ax + i];
            }
            if y4 + i < my4 {
                left |= self.t.left_nz[plane][(y4 + i) & 15];
            }
        }
        let mut ctx = (above + left) as usize;
        let ptype = (plane > 0) as usize;
        let is_inter = b.is_inter as usize;
        let probs = &f.fc.coef[tx][ptype][is_inter];
        let counts = &mut self.t.counts;
        let tok_counts = &mut counts.token[tx][ptype][is_inter];
        let more_counts = &mut counts.more_coefs[tx][ptype][is_inter];
        let dq = f.dq[b.segment_id as usize][ptype];
        let dq_shift = (tx == 3) as u32;
        let seg_eob = 16 << (tx << 1);
        let mut cache = [0u8; 1024];
        let coefs = &mut self.t.parsed.coefs;
        let band = |c: usize| -> usize {
            if tx == 0 {
                COEFBAND_4X4[c] as usize
            } else if c < 21 {
                COEFBAND_8X8[c] as usize
            } else {
                5
            }
        };
        let bdepth = f.bd;
        let mut c = 0;
        let mut dqv = dq[0];
        'outer: while c < seg_eob {
            let mut bnd = band(c);
            let mut p = &probs[bnd][ctx];
            more_counts[bnd][ctx] += 1;
            if !bd.read(p[0]) {
                tok_counts[bnd][ctx][3] += 1;
                break;
            }
            loop {
                if bd.read(p[1]) {
                    break;
                }
                tok_counts[bnd][ctx][0] += 1;
                dqv = dq[1];
                cache[sc.scan[c] as usize] = 0;
                c += 1;
                if c >= seg_eob {
                    break 'outer;
                }
                let nbr = sc.nb[c];
                ctx = (1 + cache[nbr[0] as usize] as usize + cache[nbr[1] as usize] as usize) >> 1;
                bnd = band(c);
                p = &probs[bnd][ctx];
            }
            let token;
            let val: i32;
            if !bd.read(p[2]) {
                tok_counts[bnd][ctx][1] += 1;
                token = 1;
                val = 1;
            } else {
                tok_counts[bnd][ctx][2] += 1;
                let pp = &PARETO_FULL[p[2] as usize - 1];
                if !bd.read(pp[0]) {
                    // TWO, THREE or FOUR.
                    if !bd.read(pp[1]) {
                        token = 2;
                        val = 2;
                    } else {
                        token = if bd.read(pp[2]) { 4 } else { 3 };
                        val = token;
                    }
                } else {
                    let cat: usize = if !bd.read(pp[3]) {
                        if bd.read(pp[4]) { 1 } else { 0 }
                    } else if !bd.read(pp[5]) {
                        if bd.read(pp[6]) { 3 } else { 2 }
                    } else if bd.read(pp[7]) {
                        5
                    } else {
                        4
                    };
                    token = 5 + cat as i32;
                    let mut v = 0i32;
                    if cat == 5 {
                        for _ in 0..bdepth - 8 {
                            v = (v << 1) | bd.read(255) as i32;
                        }
                    }
                    for &pr in CAT_PROBS[cat] {
                        v = (v << 1) | bd.read(pr) as i32;
                    }
                    val = CAT_BASE[cat] + v;
                }
            }
            let v = val.wrapping_mul(dqv) >> dq_shift;
            let pos = sc.scan[c] as usize;
            coefs.push((pos as u16, if bd.read_bit() { -v } else { v }));
            cache[pos] = ENERGY_CLASS[token as usize];
            dqv = dq[1];
            c += 1;
            if c < seg_eob {
                let nbr = sc.nb[c];
                ctx = (1 + cache[nbr[0] as usize] as usize + cache[nbr[1] as usize] as usize) >> 1;
            }
        }
        c
    }
}

fn tx_type(lossless: bool, b: &Block, plane: usize, tx: usize, block_idx: usize) -> u8 {
    if plane > 0 || tx == 3 {
        0
    } else if tx == 0 {
        if lossless || b.is_inter {
            0
        } else {
            MODE2TXFM[if b.size < BLOCK_8X8 { b.sub_modes[block_idx] } else { b.y_mode } as usize]
        }
    } else {
        MODE2TXFM[b.y_mode as usize]
    }
}

/// Reconstructs the parsed block at `cur`: its prediction, then each transform block's (intra prediction and)
/// residual, in the order the spec decodes them.
fn recon_block<T: Pixel>(f: &FrameInfo<T>, rc: &mut Recon<T>, p: &Parsed, cur: &mut Cursor) -> Result<()> {
    let b = &p.blocks[cur.block];
    cur.block += 1;
    let bsize = b.size.max(BLOCK_8X8);
    for plane in 0..3 {
        let (sx, sy) = if plane > 0 { (f.ssx, f.ssy) } else { (0, 0) };
        let tx = if plane > 0 { super::lf::uv_tx_size(b.size, b.tx_size, sx, sy) } else { b.tx_size } as usize;
        let step = 1 << tx;
        // (Checked when parsed.)
        let psize = plane_block_size(bsize, sx, sy);
        let w4 = NUM_4X4_WIDE[psize as usize] as usize;
        let h4 = NUM_4X4_HIGH[psize as usize] as usize;
        let base_x = (b.c * 8) >> sx;
        let base_y = (b.r * 8) >> sy;
        if b.is_inter {
            if b.size < BLOCK_8X8 {
                for y in 0..h4 {
                    for x in 0..w4 {
                        predict_inter(f, rc, b, plane, base_x + 4 * x, base_y + 4 * y, 4, 4, y * w4 + x)?;
                    }
                }
            } else {
                predict_inter(f, rc, b, plane, base_x, base_y, w4 * 4, h4 * 4, 0)?;
            }
        }
        let max_x = (f.mi_cols * 8) >> sx;
        let max_y = (f.mi_rows * 8) >> sy;
        let mut block_idx = 0;
        for y in (0..h4).step_by(step) {
            for x in (0..w4).step_by(step) {
                let sx_ = base_x + 4 * x;
                let sy_ = base_y + 4 * y;
                if sx_ < max_x && sy_ < max_y {
                    if !b.is_inter {
                        let mode = if plane > 0 {
                            b.uv_mode
                        } else if b.size >= BLOCK_8X8 {
                            b.y_mode
                        } else {
                            b.sub_modes[block_idx]
                        };
                        let e = IntraEdges {
                            have_left: b.avail_l || x > 0,
                            have_above: b.avail_u || y > 0,
                            not_on_right: x + step < w4,
                            max_x: max_x - 1,
                            max_y: max_y - 1,
                        };
                        recon::predict_intra(&mut rc.planes[plane], sx_, sy_, tx, mode, &e, f.bd);
                    }
                    if !b.skip {
                        let (eob, n) = p.txs[cur.tx];
                        cur.tx += 1;
                        let n = n as usize;
                        if eob > 0 {
                            for &(pos, v) in &p.coefs[cur.coef..cur.coef + n] {
                                rc.coefs[pos as usize] = v;
                            }
                            let tx_type = tx_type(f.h.lossless, b, plane, tx, block_idx);
                            recon::reconstruct(
                                &mut rc.planes[plane],
                                sx_,
                                sy_,
                                tx,
                                tx_type,
                                f.h.lossless,
                                &mut rc.coefs,
                                eob as usize,
                                f.bd,
                            );
                        }
                        cur.coef += n;
                    }
                }
                block_idx += 1;
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn predict_inter<T: Pixel>(
    f: &FrameInfo<T>,
    rc: &mut Recon<T>,
    b: &Block,
    plane: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    block_idx: usize,
) -> Result<()> {
    let compound = b.ref_frame[1] > 0;
    let (sx, sy) = if plane > 0 { (f.ssx, f.ssy) } else { (0, 0) };
    for rl in 0..1 + compound as usize {
        let rv = f.refs[b.ref_frame[rl] as usize - 1].as_ref().ok_or(Error::MissingReference)?;
        if rv.x_scale <= 0 {
            return Err(Error::Invalid("VP9 reference of an unusable size"));
        }
        // Motion vector selection (8.5.2.1).
        let bm = &b.mv[rl];
        let mv = if plane == 0 || b.size >= BLOCK_8X8 || (f.ssx == 0 && f.ssy == 0) {
            [bm[block_idx].row as i32, bm[block_idx].col as i32]
        } else if f.ssx == 0 {
            let (a, c) = (bm[block_idx], bm[block_idx + 2]);
            [round_q2(a.row as i32 + c.row as i32), round_q2(a.col as i32 + c.col as i32)]
        } else if f.ssy == 0 {
            let (a, c) = (bm[block_idx], bm[block_idx + 1]);
            [round_q2(a.row as i32 + c.row as i32), round_q2(a.col as i32 + c.col as i32)]
        } else {
            let r: i32 = bm.iter().map(|m| m.row as i32).sum();
            let c: i32 = bm.iter().map(|m| m.col as i32).sum();
            [round_q4(r), round_q4(c)]
        };
        // Clamping (8.5.2.2).
        let bh = NUM_8X8_HIGH[b.size as usize] as i32;
        let bw = NUM_8X8_WIDE[b.size as usize] as i32;
        let to_top = -((b.r as i32 * 8) * 16) >> sy;
        let to_bottom = (((f.mi_rows as i32 - bh - b.r as i32) * 8) * 16) >> sy;
        let to_left = -((b.c as i32 * 8) * 16) >> sx;
        let to_right = (((f.mi_cols as i32 - bw - b.c as i32) * 8) * 16) >> sx;
        let spel_left = (4 + ((bw * 8) >> sx)) << 4;
        let spel_right = spel_left - 16;
        let spel_top = (4 + ((bh * 8) >> sy)) << 4;
        let spel_bottom = spel_top - 16;
        let cmv_row = ((2 * mv[0]) >> sy).clamp(to_top - spel_top, to_bottom + spel_bottom);
        let cmv_col = ((2 * mv[1]) >> sx).clamp(to_left - spel_left, to_right + spel_right);
        // Scaling (8.5.2.3).
        let (start_x, start_y, step_x, step_y);
        if rv.x_step == 16 && rv.y_step == 16 {
            start_x = ((x as i32) << 4) + cmv_col;
            start_y = ((y as i32) << 4) + cmv_row;
            step_x = 16;
            step_y = 16;
        } else {
            let xs = rv.x_scale as i64;
            let ys = rv.y_scale as i64;
            let base_x = (x as i64 * xs) >> 14;
            let base_y = (y as i64 * ys) >> 14;
            let luma_x = (x << sx) as i64;
            let luma_y = (y << sy) as i64;
            let frac_x = ((16 * luma_x * xs) >> 14) & 15;
            let frac_y = ((16 * luma_y * ys) >> 14) & 15;
            let dx = ((cmv_col as i64 * xs) >> 14) + frac_x;
            let dy = ((cmv_row as i64 * ys) >> 14) + frac_y;
            start_x = ((base_x << 4) + dx) as i32;
            start_y = ((base_y << 4) + dy) as i32;
            step_x = rv.x_step;
            step_y = rv.y_step;
        }
        let rp = &rv.planes[plane];
        // A reference still decoded (frame-parallel): its rows this reads published first.
        if let Some(bands) = &rp.bands {
            let (_, bottom) = mc::rows_read(start_y, step_y, h);
            if !bands.wait(bottom.clamp(0, rp.last_y) as usize) {
                return Err(Error::Invalid("VP9 reference frame not decoded"));
            }
        }
        mc::predict(
            rp,
            &mut rc.mc,
            start_x,
            start_y,
            step_x,
            step_y,
            w,
            h,
            b.interp_filter as usize,
            f.bd,
            &mut rc.pred[rl],
        );
    }
    let stripe = &mut rc.planes[plane];
    if compound {
        let (p0, p1) = (&rc.pred[0], &rc.pred[1]);
        for i in 0..h {
            let row = stripe.row_mut(x, y + i, w);
            for j in 0..w {
                row[j] = T::put((p0[i * w + j] as i32 + p1[i * w + j] as i32 + 1) >> 1);
            }
        }
    } else {
        let p0 = &rc.pred[0];
        for i in 0..h {
            let row = stripe.row_mut(x, y + i, w);
            for j in 0..w {
                row[j] = T::put(p0[i * w + j] as i32);
            }
        }
    }
    Ok(())
}

#[inline]
fn use_mv_hp(mv: Mv) -> bool {
    ((mv.row as i32).abs() >> 3) < 8 && ((mv.col as i32).abs() >> 3) < 8
}

/// The neighbouring blocks' references, for the reference contexts (section 9.3.2).
struct Neighbours {
    above_ref: [i8; 2],
    left_ref: [i8; 2],
    above_intra: bool,
    left_intra: bool,
    above_single: bool,
    left_single: bool,
}

impl Neighbours {
    fn new(above: Option<&MiInfo>, left: Option<&MiInfo>) -> Neighbours {
        let above_ref = above.map_or([0, -1], |m| m.ref_frame);
        let left_ref = left.map_or([0, -1], |m| m.ref_frame);
        Neighbours {
            above_ref,
            left_ref,
            above_intra: above_ref[0] <= 0,
            left_intra: left_ref[0] <= 0,
            above_single: above_ref[1] <= 0,
            left_single: left_ref[1] <= 0,
        }
    }

    fn comp_mode_ctx(&self, b: &Block, h: &FrameHeader) -> usize {
        let fixed = h.comp_fixed_ref as i8;
        if b.avail_u && b.avail_l {
            if self.above_single && self.left_single {
                ((self.above_ref[0] == fixed) ^ (self.left_ref[0] == fixed)) as usize
            } else if self.above_single {
                2 + (self.above_ref[0] == fixed || self.above_intra) as usize
            } else if self.left_single {
                2 + (self.left_ref[0] == fixed || self.left_intra) as usize
            } else {
                4
            }
        } else if b.avail_u {
            if self.above_single { (self.above_ref[0] == fixed) as usize } else { 3 }
        } else if b.avail_l {
            if self.left_single { (self.left_ref[0] == fixed) as usize } else { 3 }
        } else {
            1
        }
    }

    fn comp_ref_ctx(&self, b: &Block, h: &FrameHeader, sign_bias: &[bool; 4]) -> usize {
        let fix_ref_idx = sign_bias[h.comp_fixed_ref as usize] as usize;
        let var_ref_idx = 1 - fix_ref_idx;
        let var0 = h.comp_var_ref[0] as i8;
        let var1 = h.comp_var_ref[1] as i8;
        let fixed = h.comp_fixed_ref as i8;
        if b.avail_u && b.avail_l {
            if self.above_intra && self.left_intra {
                2
            } else if self.left_intra {
                if self.above_single {
                    1 + 2 * (self.above_ref[0] != var1) as usize
                } else {
                    1 + 2 * (self.above_ref[var_ref_idx] != var1) as usize
                }
            } else if self.above_intra {
                if self.left_single {
                    1 + 2 * (self.left_ref[0] != var1) as usize
                } else {
                    1 + 2 * (self.left_ref[var_ref_idx] != var1) as usize
                }
            } else {
                let vrfa = if self.above_single { self.above_ref[0] } else { self.above_ref[var_ref_idx] };
                let vrfl = if self.left_single { self.left_ref[0] } else { self.left_ref[var_ref_idx] };
                if vrfa == vrfl && var1 == vrfa {
                    0
                } else if self.left_single && self.above_single {
                    if (vrfa == fixed && vrfl == var0) || (vrfl == fixed && vrfa == var0) {
                        4
                    } else if vrfa == vrfl {
                        3
                    } else {
                        1
                    }
                } else if self.left_single || self.above_single {
                    let vrfc = if self.left_single { vrfa } else { vrfl };
                    let rfs = if self.above_single { vrfa } else { vrfl };
                    if vrfc == var1 && rfs != var1 {
                        1
                    } else if rfs == var1 && vrfc != var1 {
                        2
                    } else {
                        4
                    }
                } else if vrfa == vrfl {
                    4
                } else {
                    2
                }
            }
        } else if b.avail_u {
            if self.above_intra {
                2
            } else if self.above_single {
                3 * (self.above_ref[0] != var1) as usize
            } else {
                4 * (self.above_ref[var_ref_idx] != var1) as usize
            }
        } else if b.avail_l {
            if self.left_intra {
                2
            } else if self.left_single {
                3 * (self.left_ref[0] != var1) as usize
            } else {
                4 * (self.left_ref[var_ref_idx] != var1) as usize
            }
        } else {
            2
        }
    }

    fn single_ref_p1_ctx(&self, b: &Block) -> usize {
        const LAST: i8 = 1;
        let (a, l) = (&self.above_ref, &self.left_ref);
        if b.avail_u && b.avail_l {
            if self.above_intra && self.left_intra {
                2
            } else if self.left_intra {
                if self.above_single {
                    4 * (a[0] == LAST) as usize
                } else {
                    1 + (a[0] == LAST || a[1] == LAST) as usize
                }
            } else if self.above_intra {
                if self.left_single { 4 * (l[0] == LAST) as usize } else { 1 + (l[0] == LAST || l[1] == LAST) as usize }
            } else if self.above_single && self.left_single {
                2 * (a[0] == LAST) as usize + 2 * (l[0] == LAST) as usize
            } else if !self.above_single && !self.left_single {
                1 + (a[0] == LAST || a[1] == LAST || l[0] == LAST || l[1] == LAST) as usize
            } else {
                let rfs = if self.above_single { a[0] } else { l[0] };
                let crf1 = if self.above_single { l[0] } else { a[0] };
                let crf2 = if self.above_single { l[1] } else { a[1] };
                if rfs == LAST {
                    3 + (crf1 == LAST || crf2 == LAST) as usize
                } else {
                    (crf1 == LAST || crf2 == LAST) as usize
                }
            }
        } else if b.avail_u {
            if self.above_intra {
                2
            } else if self.above_single {
                4 * (a[0] == LAST) as usize
            } else {
                1 + (a[0] == LAST || a[1] == LAST) as usize
            }
        } else if b.avail_l {
            if self.left_intra {
                2
            } else if self.left_single {
                4 * (l[0] == LAST) as usize
            } else {
                1 + (l[0] == LAST || l[1] == LAST) as usize
            }
        } else {
            2
        }
    }

    fn single_ref_p2_ctx(&self, b: &Block) -> usize {
        const LAST: i8 = 1;
        const GOLDEN: i8 = 2;
        const ALTREF: i8 = 3;
        let (a, l) = (&self.above_ref, &self.left_ref);
        if b.avail_u && b.avail_l {
            if self.above_intra && self.left_intra {
                2
            } else if self.left_intra {
                if self.above_single {
                    if a[0] == LAST { 3 } else { 4 * (a[0] == GOLDEN) as usize }
                } else {
                    1 + 2 * (a[0] == GOLDEN || a[1] == GOLDEN) as usize
                }
            } else if self.above_intra {
                if self.left_single {
                    if l[0] == LAST { 3 } else { 4 * (l[0] == GOLDEN) as usize }
                } else {
                    1 + 2 * (l[0] == GOLDEN || l[1] == GOLDEN) as usize
                }
            } else if self.above_single && self.left_single {
                if a[0] == LAST && l[0] == LAST {
                    3
                } else if a[0] == LAST {
                    4 * (l[0] == GOLDEN) as usize
                } else if l[0] == LAST {
                    4 * (a[0] == GOLDEN) as usize
                } else {
                    2 * (a[0] == GOLDEN) as usize + 2 * (l[0] == GOLDEN) as usize
                }
            } else if !self.above_single && !self.left_single {
                if a[0] == l[0] && a[1] == l[1] { 3 * (a[0] == GOLDEN || a[1] == GOLDEN) as usize } else { 2 }
            } else {
                let rfs = if self.above_single { a[0] } else { l[0] };
                let crf1 = if self.above_single { l[0] } else { a[0] };
                let crf2 = if self.above_single { l[1] } else { a[1] };
                if rfs == GOLDEN {
                    3 + (crf1 == GOLDEN || crf2 == GOLDEN) as usize
                } else if rfs == ALTREF {
                    (crf1 == GOLDEN || crf2 == GOLDEN) as usize
                } else {
                    1 + 2 * (crf1 == GOLDEN || crf2 == GOLDEN) as usize
                }
            }
        } else if b.avail_u {
            if self.above_intra || (a[0] == LAST && self.above_single) {
                2
            } else if self.above_single {
                4 * (a[0] == GOLDEN) as usize
            } else {
                3 * (a[0] == GOLDEN || a[1] == GOLDEN) as usize
            }
        } else if b.avail_l {
            if self.left_intra || (l[0] == LAST && self.left_single) {
                2
            } else if self.left_single {
                4 * (l[0] == GOLDEN) as usize
            } else {
                3 * (l[0] == GOLDEN || l[1] == GOLDEN) as usize
            }
        } else {
            2
        }
    }
}
