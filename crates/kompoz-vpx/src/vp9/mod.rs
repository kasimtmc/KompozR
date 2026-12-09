//! KompozR's VP9 decoder, written from the VP9 Bitstream & Decoding Process Specification (v0.6): profiles 0 to
//! 3 (8, 10 and 12 bits; 4:2:0, 4:2:2, 4:4:0 and 4:4:4), every intra and inter tool, scaled references,
//! segmentation, the loop filter, tiles (tile columns decoded on separate threads), superframes,
//! show_existing_frame and frame size changes.

mod header;
mod idct;
mod lf;
mod mc;
mod probs;
mod recon;
mod tables;
mod tile;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use header::*;
use probs::{Counts, FrameContext};
use recon::Stripe;
use tables::{AC_QLOOKUP, DC_QLOOKUP};
use tile::{FrameInfo, MiInfo, PrevMv, RefView, TileCtx};

use crate::frame::{FramePool, Pixel, Samples};
use crate::{ColorSpace, Error, Frame, Result};

/// A decoded frame kept in one of the eight reference slots.
#[derive(Clone)]
struct RefSlot {
    data: Arc<Samples>,
    width: u32,
    height: u32,
    render: (u32, u32),
    bit_depth: u8,
    ssx: bool,
    ssy: bool,
    space: ColorSpace,
    full_range: bool,
    keyframe: bool,
}

/// A VP9 decoder: one compressed frame (a container's packet, possibly a superframe) in, at most one shown frame
/// out.
pub struct Vp9Decoder {
    pool: FramePool,
    refs: [Option<RefSlot>; 8],
    contexts: Box<[FrameContext; 4]>,
    /// The last decoded frame's header (its colour configuration carries over to inter frames).
    last: FrameHeader,
    lf: LoopFilterParams,
    seg: Segmentation,
    sign_bias: [bool; 4],
    prev_seg_ids: Vec<u8>,
    prev_mvs: Vec<PrevMv>,
    mi: Vec<MiInfo>,
    /// The size the last decoded frame had, and whether it was shown.
    last_size: Option<(u32, u32)>,
    last_show_frame: bool,
    last_frame_type: u8,
    threads: usize,
    /// The last frame shown: an empty packet shows it again.
    last_shown: Option<Frame>,
}

impl Default for Vp9Decoder {
    fn default() -> Self {
        Vp9Decoder::new()
    }
}

impl Vp9Decoder {
    /// A decoder that decodes tile columns on as many threads as the machine has (at most 8).
    pub fn new() -> Vp9Decoder {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
        Vp9Decoder::with_threads(threads)
    }

    /// A decoder using at most `threads` threads for a frame's tile columns (1: all on the caller's thread).
    pub fn with_threads(threads: usize) -> Vp9Decoder {
        Vp9Decoder {
            pool: FramePool::default(),
            refs: Default::default(),
            contexts: Box::new(std::array::from_fn(|_| FrameContext::default())),
            last: FrameHeader::default(),
            lf: LoopFilterParams::default(),
            seg: Segmentation::default(),
            sign_bias: [false; 4],
            prev_seg_ids: Vec::new(),
            prev_mvs: Vec::new(),
            mi: Vec::new(),
            last_size: None,
            last_show_frame: false,
            last_frame_type: KEY_FRAME,
            threads: threads.max(1),
            last_shown: None,
        }
    }

    /// Forgets every reference: the next frame must be a key frame (after a seek).
    pub fn reset(&mut self) {
        let threads = self.threads;
        *self = Vp9Decoder::with_threads(threads);
    }

    /// VP9 has no frames held back: nothing to drain.
    pub fn flush(&mut self) -> Option<Frame> {
        None
    }

    /// Decodes one compressed frame (or superframe); returns the frame to show, if it shows one. As libvpx does,
    /// a superframe shows its last frame only (its others are hidden alt-ref frames). An empty packet (a frame the
    /// encoder dropped) shows the last frame again, marked [`Frame::repeated`].
    pub fn decode(&mut self, data: &[u8]) -> Result<Option<Frame>> {
        if data.is_empty() {
            return Ok(self.last_shown.clone().map(|f| Frame { repeated: true, keyframe: false, ..f }));
        }
        let mut shown = None;
        for frame in superframe(data)? {
            shown = self.decode_frame(frame)?;
        }
        if shown.is_some() {
            self.last_shown.clone_from(&shown);
        }
        Ok(shown)
    }

    fn decode_frame(&mut self, data: &[u8]) -> Result<Option<Frame>> {
        let ref_sizes: [Option<(u32, u32, u8, bool, bool)>; 8] =
            std::array::from_fn(|i| self.refs[i].as_ref().map(|r| (r.width, r.height, r.bit_depth, r.ssx, r.ssy)));
        let mut sign_bias = self.sign_bias;
        let mut lf = self.lf.clone();
        let mut seg = self.seg.clone();
        let mut h = read_uncompressed(
            data,
            HeaderState {
                ref_sizes: &ref_sizes,
                sign_bias: &mut sign_bias,
                lf: &mut lf,
                seg: &mut seg,
                last: &self.last,
            },
        )?;
        if h.show_existing_frame {
            let slot = self.refs[h.frame_to_show].as_ref().ok_or(Error::MissingReference)?;
            return Ok(Some(slot_frame(slot)));
        }
        if !h.frame_is_intra() && self.refs.iter().all(|r| r.is_none()) {
            return Err(Error::MissingReference);
        }
        if h.header_size == 0 {
            return Err(Error::Invalid("VP9 frame without a compressed header"));
        }
        let comp_start = h.uncompressed_size;
        let tiles_start = comp_start + h.header_size;
        if tiles_start > data.len() {
            return Err(Error::Truncated);
        }
        // setup_past_independence's frame context resets.
        if h.frame_is_intra() || h.error_resilient_mode {
            if h.frame_type == KEY_FRAME || h.error_resilient_mode || h.reset_frame_context == 3 {
                for c in self.contexts.iter_mut() {
                    *c = FrameContext::default();
                }
            } else if h.reset_frame_context == 2 {
                self.contexts[h.frame_context_idx] = FrameContext::default();
            }
            h.frame_context_idx = 0;
        }
        let mut fc = self.contexts[h.frame_context_idx].clone();
        read_compressed(&data[comp_start..tiles_start], &mut h, &mut fc, &sign_bias)?;

        // compute_image_size.
        let mi_cols = h.width.div_ceil(8) as usize;
        let mi_rows = h.height.div_ceil(8) as usize;
        let size_changed = self.last_size != Some((h.width, h.height));
        if size_changed || self.prev_seg_ids.len() != mi_rows * mi_cols {
            self.prev_seg_ids = vec![0; mi_rows * mi_cols];
            self.mi = vec![MiInfo::default(); mi_rows * mi_cols];
        }
        let use_prev_mvs = !size_changed
            && self.last_show_frame
            && !h.error_resilient_mode
            && !h.frame_is_intra()
            && self.prev_mvs.len() == mi_rows * mi_cols;
        if h.frame_is_intra() || h.error_resilient_mode {
            self.prev_seg_ids.fill(0);
        }

        let frame = if h.bit_depth == 8 {
            self.decode_tiles::<u8>(&h, &fc, &seg, &lf, sign_bias, use_prev_mvs, &data[tiles_start..])?
        } else {
            self.decode_tiles::<u16>(&h, &fc, &seg, &lf, sign_bias, use_prev_mvs, &data[tiles_start..])?
        };
        let (data_arc, counts) = frame;

        // Probability adaptation (refresh_probs).
        if !h.error_resilient_mode && !h.frame_parallel_decoding_mode {
            let saved = &self.contexts[h.frame_context_idx];
            let mut nf = saved.clone();
            nf.tx8 = fc.tx8;
            nf.tx16 = fc.tx16;
            nf.tx32 = fc.tx32;
            nf.skip = fc.skip;
            probs::adapt_coef_probs(&mut nf, &counts, h.frame_is_intra(), self.last_frame_type == KEY_FRAME);
            if !h.frame_is_intra() {
                nf.tx8 = saved.tx8;
                nf.tx16 = saved.tx16;
                nf.tx32 = saved.tx32;
                nf.skip = saved.skip;
                probs::adapt_noncoef_probs(
                    &mut nf,
                    &counts,
                    h.interp_filter == SWITCHABLE,
                    h.tx_mode == TX_MODE_SELECT,
                    h.allow_high_precision_mv,
                );
            }
            fc = nf;
        }
        if h.refresh_frame_context {
            self.contexts[h.frame_context_idx] = fc;
        }

        // The state the next frame sees.
        if seg.enabled && seg.update_map {
            for (p, m) in self.prev_seg_ids.iter_mut().zip(&self.mi) {
                *p = m.segment_id;
            }
        }
        self.prev_mvs.clear();
        self.prev_mvs.extend(self.mi.iter().map(|m| PrevMv { ref_frame: m.ref_frame, mv: [m.mv[0][3], m.mv[1][3]] }));
        self.last_size = Some((h.width, h.height));
        self.last_show_frame = h.show_frame;
        self.last_frame_type = h.frame_type;
        self.sign_bias = sign_bias;
        self.lf = lf;
        self.seg = seg;
        let slot = RefSlot {
            data: data_arc,
            width: h.width,
            height: h.height,
            render: (h.render_width, h.render_height),
            bit_depth: h.bit_depth,
            ssx: h.subsampling_x,
            ssy: h.subsampling_y,
            space: color_space(h.color_space),
            full_range: h.color_range,
            keyframe: h.frame_type == KEY_FRAME,
        };
        self.pool.give(&slot.data);
        for i in 0..8 {
            if h.refresh_frame_flags & (1 << i) != 0 {
                self.refs[i] = Some(slot.clone());
            }
        }
        let shown = h.show_frame.then(|| slot_frame(&slot));
        self.last = h;
        Ok(shown)
    }

    #[allow(clippy::too_many_arguments)]
    fn decode_tiles<T: Pixel>(
        &mut self,
        h: &FrameHeader,
        fc: &FrameContext,
        seg: &Segmentation,
        lfp: &LoopFilterParams,
        sign_bias: [bool; 4],
        use_prev_mvs: bool,
        data: &[u8],
    ) -> Result<(Arc<Samples>, Box<Counts>)> {
        let mi_cols = h.width.div_ceil(8) as usize;
        let mi_rows = h.height.div_ceil(8) as usize;
        let sb_cols = mi_cols.div_ceil(8);
        let sb_rows = mi_rows.div_ceil(8);
        let (ssx, ssy) = (h.subsampling_x as usize, h.subsampling_y as usize);
        let aw = sb_cols * 64;
        let ah = sb_rows * 64;
        let mut buf = self.pool.take::<T>(aw, ah, (ssx as u32, ssy as u32));
        let bd = h.bit_depth;

        // The references, as this frame's prediction sees them.
        let refs: [Option<RefView<T>>; 3] = std::array::from_fn(|i| {
            if h.frame_is_intra() {
                return None;
            }
            let slot = self.refs[h.ref_frame_idx[i]].as_ref()?;
            let planes = T::planes(&slot.data)?;
            let ok = scalable(h.width, h.height, slot.width, slot.height);
            let x_scale = if ok { ((slot.width << 14) / h.width) as i32 } else { -1 };
            let y_scale = if ok { ((slot.height << 14) / h.height) as i32 } else { -1 };
            let plane = |p: usize| {
                let (sx, sy) = if p > 0 { (ssx, ssy) } else { (0, 0) };
                mc::RefPlane {
                    data: planes.plane(p),
                    stride: planes.stride[p],
                    last_x: ((slot.width as i32 + sx as i32) >> sx) - 1,
                    last_y: ((slot.height as i32 + sy as i32) >> sy) - 1,
                }
            };
            Some(RefView {
                planes: [plane(0), plane(1), plane(2)],
                x_scale,
                y_scale,
                x_step: (16 * x_scale) >> 14,
                y_step: (16 * y_scale) >> 14,
            })
        });

        // Dequantization factors per segment.
        let mut dq = [[[0i32; 2]; 2]; 8];
        let qi = ((bd - 8) >> 1) as usize;
        let dc_q = |b: i32| DC_QLOOKUP[qi][b.clamp(0, 255) as usize];
        let ac_q = |b: i32| AC_QLOOKUP[qi][b.clamp(0, 255) as usize];
        for (s, d) in dq.iter_mut().enumerate() {
            let q = if seg.active(s as u8, SEG_LVL_ALT_Q) {
                let data = seg.feature_data[s][SEG_LVL_ALT_Q];
                (if seg.abs_or_delta_update { data } else { h.base_q_idx + data }).clamp(0, 255)
            } else {
                h.base_q_idx
            };
            *d = [[dc_q(q + h.delta_q_y_dc), ac_q(q)], [dc_q(q + h.delta_q_uv_dc), ac_q(q + h.delta_q_uv_ac)]];
        }

        // Tiles: their data, and their columns' bounds.
        let tile_cols = 1usize << h.tile_cols_log2;
        let tile_rows = 1usize << h.tile_rows_log2;
        let offset = |i: usize, mis: usize, log2: u32| -> usize {
            let sbs = mis.div_ceil(8);
            (((i * sbs) >> log2) << 3).min(mis)
        };
        let mut tile_data: Vec<Vec<(&[u8], usize, usize)>> = vec![Vec::new(); tile_cols];
        let mut pos = 0;
        for tr in 0..tile_rows {
            for (tc, td) in tile_data.iter_mut().enumerate() {
                let last = tr == tile_rows - 1 && tc == tile_cols - 1;
                let size = if last {
                    data.len() - pos
                } else {
                    let b = data.get(pos..pos + 4).ok_or(Error::Truncated)?;
                    pos += 4;
                    u32::from_be_bytes(b.try_into().unwrap()) as usize
                };
                let d = data.get(pos..pos + size).ok_or(Error::Truncated)?;
                pos += size;
                td.push((d, offset(tr, mi_rows, h.tile_rows_log2), offset(tr + 1, mi_rows, h.tile_rows_log2)));
            }
        }
        let col_starts: Vec<usize> = (0..=tile_cols).map(|i| offset(i, mi_cols, h.tile_cols_log2)).collect();

        let info = FrameInfo {
            h,
            fc,
            seg,
            mi_rows,
            mi_cols,
            ssx,
            ssy,
            bd,
            sign_bias,
            prev_seg_ids: &self.prev_seg_ids,
            prev_mvs: if use_prev_mvs { Some(&self.prev_mvs) } else { None },
            refs,
            dq,
        };

        let frame = Arc::get_mut(&mut buf).expect("a pool buffer is unique");
        let planes = T::planes_mut(frame).expect("a buffer of the frame's sample type");
        let strides = planes.stride;
        let heights = planes.height;
        let widths = planes.width;
        let mut counts = Box::<Counts>::default();
        let lff = (lfp.level > 0).then(|| lf::LfFrame {
            mi_rows,
            mi_cols,
            lvl: lf::level_lookup(lfp, seg),
            sharpness: lfp.sharpness,
            bd,
            ssx,
            ssy,
            nsync: lf::sync_range(h.width),
        });
        // Each superblock row's last rows, for the next row's filter (all rows but the last).
        let halos: Vec<lf::Halo<T>> =
            lff.as_ref().map_or_else(Vec::new, |f| (0..sb_rows - 1).map(|_| lf::Halo::new(f)).collect());
        // The tile column of each superblock column.
        let tile_of: Vec<usize> = (0..sb_cols).map(|c| col_starts.partition_point(|&s| s <= c * 8) - 1).collect();
        {
            let [p0, p1, p2] = planes.planes_mut();
            // Split everything a tile column writes into its columns.
            let bounds = |shift: usize, unit: usize, end: usize| -> Vec<usize> {
                let mut v: Vec<usize> = col_starts.iter().map(|&c| (c * unit) >> shift).collect();
                *v.last_mut().unwrap() = end;
                v
            };
            let mut plane_stripes = [p0, p1, p2].into_iter().enumerate().map(|(p, data)| {
                let sx = if p > 0 { ssx } else { 0 };
                split_rows(data, strides[p], heights[p], &bounds(sx, 8, widths[p]))
            });
            let s0 = plane_stripes.next().unwrap();
            let s1 = plane_stripes.next().unwrap();
            let s2 = plane_stripes.next().unwrap();
            let mi_stripes = split_rows(&mut self.mi, mi_cols, mi_rows, &bounds(0, 1, mi_cols));
            let mut above_nz: Vec<Vec<u8>> = (0..3).map(|p| vec![0u8; widths[p] / 4 + 16]).collect();
            let mut above_part = vec![0u8; sb_cols * 8];
            let mut above_seg = vec![0u8; sb_cols * 8];
            let [an0, an1, an2] = &mut above_nz[..] else { unreachable!() };
            let nz_bounds = |p: usize, len: usize| {
                let sx = if p > 0 { ssx } else { 0 };
                bounds(sx, 2, len)
            };
            let l0 = an0.len();
            let n0 = split_slice(an0, &nz_bounds(0, l0));
            let l1 = an1.len();
            let n1 = split_slice(an1, &nz_bounds(1, l1));
            let l2 = an2.len();
            let n2 = split_slice(an2, &nz_bounds(2, l2));
            let ap = split_slice(&mut above_part, &bounds(0, 1, sb_cols * 8));
            let asg = split_slice(&mut above_seg, &bounds(0, 1, sb_cols * 8));
            let nzb: [Vec<usize>; 3] = std::array::from_fn(|p| nz_bounds(p, 0));
            let mut ctxs: Vec<TileCtx<T>> = Vec::with_capacity(tile_cols);
            let iter = s0.into_iter().zip(s1).zip(s2).zip(mi_stripes).zip(n0).zip(n1).zip(n2).zip(ap).zip(asg);
            for (i, ((((((((a, b), c), m), z0), z1), z2), pp), sp)) in iter.enumerate() {
                ctxs.push(TileCtx::new(
                    [a, b, c],
                    m,
                    [z0, z1, z2],
                    [nzb[0][i], nzb[1][i], nzb[2][i]],
                    pp,
                    sp,
                    col_starts[i],
                    col_starts[i + 1],
                ));
            }
            let pipe = Pipe::new(sb_rows, tile_cols);
            let job = &Rows {
                info: &info,
                pipe: &pipe,
                lff: lff.as_ref(),
                halos: &halos,
                tile_of: &tile_of,
                sb_rows,
                mi_rows,
                ssy,
            };
            let threads = self.threads.min(tile_cols);
            let results: Vec<Result<()>> = if self.threads <= 1 {
                let r = job.decode(&mut ctxs, &tile_data, 0, true);
                job.filter_rows(false);
                vec![r]
            } else {
                let per = tile_cols.div_ceil(threads);
                let decoders = tile_cols.div_ceil(per);
                let filterers = if lff.is_some() { self.threads - decoders } else { 0 };
                std::thread::scope(|s| {
                    let filtering: Vec<_> = (0..filterers).map(|_| s.spawn(move || job.filter_rows(true))).collect();
                    let decoding: Vec<_> = ctxs
                        .chunks_mut(per)
                        .zip(tile_data.chunks(per))
                        .enumerate()
                        .map(|(i, (cs, ds))| {
                            s.spawn(move || {
                                let r = job.decode(cs, ds, i * per, false);
                                if r.is_ok() && job.lff.is_some() {
                                    job.filter_rows(true);
                                }
                                r
                            })
                        })
                        .collect();
                    let mut results: Vec<Result<()>> = decoding
                        .into_iter()
                        .map(|h| h.join().unwrap_or(Err(Error::Invalid("VP9 tile thread"))))
                        .collect();
                    for h in filtering {
                        if h.join().is_err() {
                            results.push(Err(Error::Invalid("VP9 loop filter thread")));
                        }
                    }
                    results
                })
            };
            for r in results {
                r?;
            }
            if job.pipe.failed() {
                return Err(Error::Invalid("VP9 loop filter"));
            }
            for t in &ctxs {
                counts.merge(&t.counts);
            }
        }

        // The rows each superblock row's filter shared with the next one's, back into the frame.
        if let Some(f) = &lff {
            let mut planes = planes.planes_mut();
            for (k, halo) in halos.iter().enumerate() {
                halo.write_back(f, k, &mut planes, &strides);
            }
        }
        Ok((buf, counts))
    }
}

/// A frame's decoding and loop filtering, superblock row by row, on one or more threads.
struct Rows<'r, 'a, 'f, T> {
    info: &'r FrameInfo<'f, T>,
    pipe: &'r Pipe<'a, T>,
    lff: Option<&'r lf::LfFrame>,
    halos: &'r [lf::Halo<T>],
    tile_of: &'r [usize],
    sb_rows: usize,
    mi_rows: usize,
    ssy: usize,
}

impl<'a, T: Pixel> Rows<'_, 'a, '_, T> {
    /// Decodes tile columns `t0..` (`cs`, their tiles `ds`) superblock row by row, handing each row to the loop
    /// filter once the row below it is decoded (its intra prediction reads the row's last samples unfiltered).
    /// `filter_between`: also filters each row as soon as it is ready (one thread doing everything, which then
    /// filters a row while its samples are still in the cache). With threads, the decoders leave the filtering to
    /// the threads that do nothing else, and join them once they are done decoding: a decoder filtering a row
    /// would hold its tile column back.
    fn decode(
        &self,
        cs: &mut [TileCtx<'a, T>],
        ds: &[Vec<(&[u8], usize, usize)>],
        t0: usize,
        filter_between: bool,
    ) -> Result<()> {
        let _fail = FailOnUnwind(self.pipe);
        let filtering = self.lff.is_some();
        let mut rows: Vec<tile::TileRows> = ds.iter().map(|d| tile::TileRows::new(d)).collect();
        for k in 0..self.sb_rows {
            if self.pipe.failed() {
                return Ok(());
            }
            for (i, (t, r)) in cs.iter_mut().zip(&mut rows).enumerate() {
                if let Err(e) = tile::decode_sb_row(self.info, t, r, k * 8) {
                    self.pipe.fail();
                    return Err(e);
                }
                if filtering && k > 0 {
                    self.pipe.give(k - 1, t0 + i, band_piece(t, k - 1, self.mi_rows, self.ssy));
                }
            }
            if filtering && filter_between {
                while let Some((k, pieces)) = self.pipe.take(false) {
                    self.filter(k, pieces);
                }
            }
        }
        if filtering {
            for (i, t) in cs.iter_mut().enumerate() {
                self.pipe.give(self.sb_rows - 1, t0 + i, band_piece(t, self.sb_rows - 1, self.mi_rows, self.ssy));
            }
        }
        Ok(())
    }

    /// Filters superblock row `k` (its pieces).
    fn filter(&self, k: usize, mut pieces: Vec<lf::BandPiece<'a, T>>) {
        let f = self.lff.expect("a filtered frame");
        let above = k.checked_sub(1).map(|a| &self.halos[a]);
        if !lf::filter_band(f, k, &mut pieces, self.tile_of, above, self.halos.get(k)) {
            self.pipe.fail();
        }
    }

    /// Filters superblock rows as they get ready (waiting for them if `wait`), until all are taken.
    fn filter_rows(&self, wait: bool) {
        let _fail = FailOnUnwind(self.pipe);
        while let Some((k, pieces)) = self.pipe.take(wait) {
            self.filter(k, pieces);
        }
    }
}

/// A tile column's share of superblock row `k`, handed to the loop filter.
fn band_piece<'a, T>(t: &mut TileCtx<'a, T>, k: usize, mi_rows: usize, ssy: usize) -> lf::BandPiece<'a, T> {
    let planes = std::array::from_fn(|p| {
        let h = if p > 0 { 64 >> ssy } else { 64 };
        t.planes[p].take_rows(k * h..(k + 1) * h)
    });
    let mi = t.mi.take_rows(k * 8..(k * 8 + 8).min(mi_rows)).into_iter().map(|r| &*r).collect();
    lf::BandPiece { planes, x0: std::array::from_fn(|p| t.planes[p].x0), mi, mi_x0: t.mi.x0 }
}

/// Superblock rows on their way from the tile columns' decoders to the loop filter: a row's pieces (one from each
/// tile column, given once the column has decoded the row below), and which row the filter takes next. Rows are
/// taken in order; one row's filter waits for the row above's only through their [`lf::Halo`].
struct Pipe<'a, T> {
    state: Mutex<PipeState<'a, T>>,
    cv: Condvar,
    failed: AtomicBool,
}

struct PipeState<'a, T> {
    /// `rows[k][t]`: tile column `t`'s piece of superblock row `k`, until the filter takes it.
    rows: Vec<Vec<Option<lf::BandPiece<'a, T>>>>,
    arrived: Vec<usize>,
    next: usize,
}

impl<'a, T> Pipe<'a, T> {
    fn new(sb_rows: usize, tile_cols: usize) -> Pipe<'a, T> {
        Pipe {
            state: Mutex::new(PipeState {
                rows: (0..sb_rows).map(|_| (0..tile_cols).map(|_| None).collect()).collect(),
                arrived: vec![0; sb_rows],
                next: 0,
            }),
            cv: Condvar::new(),
            failed: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PipeState<'a, T>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn give(&self, k: usize, t: usize, piece: lf::BandPiece<'a, T>) {
        let mut s = self.lock();
        s.rows[k][t] = Some(piece);
        s.arrived[k] += 1;
        if s.arrived[k] == s.rows[k].len() {
            self.cv.notify_all();
        }
    }

    /// The next row to filter with all its pieces, waiting for them if `wait` (else `None` if they are not all
    /// there). `None` once every row is taken, or a thread failed.
    fn take(&self, wait: bool) -> Option<(usize, Vec<lf::BandPiece<'a, T>>)> {
        let mut s = self.lock();
        loop {
            let k = s.next;
            if self.failed() || k == s.rows.len() {
                return None;
            }
            if s.arrived[k] == s.rows[k].len() {
                s.next += 1;
                return Some((k, s.rows[k].iter_mut().map(|p| p.take().expect("a piece")).collect()));
            }
            if !wait {
                return None;
            }
            s = self.cv.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn fail(&self) {
        let _s = self.lock();
        self.failed.store(true, Ordering::Relaxed);
        self.cv.notify_all();
    }

    fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
}

/// Fails the pipe if the thread holding this unwinds (so no other thread waits for its rows).
struct FailOnUnwind<'p, 'a, T>(&'p Pipe<'a, T>);

impl<T> Drop for FailOnUnwind<'_, '_, T> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.fail();
        }
    }
}

/// Splits each of the first `rows` rows (`stride` apart) of `data` at `bounds` (column starts, then the end).
fn split_rows<'a, T>(data: &'a mut [T], stride: usize, rows: usize, bounds: &[usize]) -> Vec<Stripe<'a, T>> {
    let mut out: Vec<Stripe<T>> =
        bounds.windows(2).map(|w| Stripe { rows: Vec::with_capacity(rows), x0: w[0] }).collect();
    for row in data.chunks_mut(stride).take(rows) {
        let mut rest = &mut row[bounds[0]..*bounds.last().unwrap()];
        for (s, w) in out.iter_mut().zip(bounds.windows(2)) {
            let (a, b) = rest.split_at_mut(w[1] - w[0]);
            s.rows.push(a);
            rest = b;
        }
    }
    out
}

fn split_slice<'a, T>(mut data: &'a mut [T], bounds: &[usize]) -> Vec<&'a mut [T]> {
    let mut out = Vec::with_capacity(bounds.len() - 1);
    for w in bounds.windows(2) {
        let (a, b) = data.split_at_mut(w[1] - w[0]);
        out.push(a);
        data = b;
    }
    out
}

fn color_space(cs: u8) -> ColorSpace {
    match cs {
        1 => ColorSpace::Bt601,
        2 => ColorSpace::Bt709,
        3 => ColorSpace::Smpte170,
        4 => ColorSpace::Smpte240,
        5 => ColorSpace::Bt2020,
        6 => ColorSpace::Reserved,
        7 => ColorSpace::Srgb,
        _ => ColorSpace::Unknown,
    }
}

fn slot_frame(s: &RefSlot) -> Frame {
    Frame::new(
        s.data.clone(),
        s.width,
        s.height,
        s.bit_depth,
        (s.ssx as u8, s.ssy as u8),
        s.space,
        s.full_range,
        s.render,
        s.keyframe,
    )
}

/// The frames of a packet: a superframe's (Annex B), or the packet as one frame.
fn superframe(data: &[u8]) -> Result<Vec<&[u8]>> {
    let last = data[data.len() - 1];
    if last & 0xe0 == 0xc0 {
        let frames = (last & 7) as usize + 1;
        let size_bytes = ((last >> 3) & 3) as usize + 1;
        let index = 2 + size_bytes * frames;
        if data.len() >= index && data[data.len() - index] == last {
            let mut out = Vec::with_capacity(frames);
            let mut pos = 0;
            let mut p = data.len() - index + 1;
            for _ in 0..frames {
                let mut size = 0usize;
                for j in 0..size_bytes {
                    size |= (data[p + j] as usize) << (8 * j);
                }
                p += size_bytes;
                let end = pos + size;
                if end > data.len() - index {
                    return Err(Error::Truncated);
                }
                if size > 0 {
                    out.push(&data[pos..end]);
                }
                pos = end;
            }
            return Ok(out);
        }
    }
    Ok(vec![data])
}
