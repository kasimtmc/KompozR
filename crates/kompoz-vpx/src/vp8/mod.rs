//! KompozR's VP8 decoder (RFC 6386).

mod loopfilter;
mod modes;
mod predict;
mod tables;
mod tokens;

use std::sync::{Arc, Condvar, Mutex};

use crate::bool_decoder::BoolDecoder;
use crate::frame::{ColorSpace, Frame, FramePool, Pixel, Samples};
use crate::wavefront::{AbortOnDrop, AbortOnUnwind, FailOnUnwind, Halo, Pipe};
use crate::workers::Workers;
use crate::{Error, Result};
use loopfilter::{Above, MbFilter};
use modes::*;
use predict::{Edges, RefPlane};
use tables::*;
use tokens::{CoeffProbs, Dequant, MbCoeffs, TokenCtx};

/// The probabilities a frame may update and keep for the next (or not: refresh_entropy_probs).
#[derive(Clone)]
struct EntropyProbs {
    coeff: CoeffProbs,
    mv: [[u8; 19]; 2],
    y_mode: [u8; 4],
    uv_mode: [u8; 3],
}

impl EntropyProbs {
    fn defaults() -> EntropyProbs {
        EntropyProbs {
            coeff: DEFAULT_COEFF_PROBS,
            mv: DEFAULT_MV_PROBS,
            y_mode: DEFAULT_Y_MODE_PROBS,
            uv_mode: DEFAULT_UV_MODE_PROBS,
        }
    }
}

#[derive(Clone, Default)]
struct Segmentation {
    enabled: bool,
    update_map: bool,
    absolute: bool,
    tree_probs: [u8; 3],
    quant: [i8; 4],
    filter_level: [i8; 4],
}

/// A VP8 decoder: one compressed frame in, at most one shown frame out.
///
/// ```no_run
/// # fn packets() -> Vec<Vec<u8>> { Vec::new() }
/// let mut decoder = kompoz_vpx::Vp8Decoder::new();
/// for packet in packets() {
///     if let Some(frame) = decoder.decode(&packet)? {
///         // frame.data and frame.planes: I420 (8-bit 4:2:0) planes, as they are.
///         let _ = (&frame.data[..], frame.planes);
///     }
/// }
/// # Ok::<(), kompoz_vpx::Error>(())
/// ```
pub struct Vp8Decoder {
    pool: FramePool,
    /// The last, golden and alt-ref frames (index 1, 2, 3).
    refs: [Option<Arc<Samples>>; 4],
    width: u32,
    height: u32,
    mb_cols: usize,
    mb_rows: usize,
    probs: EntropyProbs,
    segmentation: Segmentation,
    /// The segment of each macroblock, kept from frame to frame.
    segment_map: Vec<u8>,
    lf_delta_enabled: bool,
    ref_lf_delta: [i8; 4],
    mode_lf_delta: [i8; 4],
    sign_bias: [bool; 4],
    /// The last frame shown: an empty packet shows it again.
    last_shown: Option<Frame>,
    /// The macroblock records of the frame being decoded, with a border row above and column on the left.
    mbs: Vec<MbInfo>,
    threads: usize,
    /// The threads decoding and filtering rows, kept from frame to frame.
    workers: Workers,
}

impl Default for Vp8Decoder {
    fn default() -> Self {
        Vp8Decoder::new()
    }
}

struct FrameHeader {
    key: bool,
    version: u8,
    show: bool,
    first_part_size: usize,
}

impl Vp8Decoder {
    /// A decoder using as many threads as the machine has fast cores, at most 4 ([`kompoz_cpus::fast_cores`]): a
    /// frame's threads wait for each other, so one on a phone's slow core holds the others back, and past four the
    /// rows' hand-offs cost more than the threads bring (1080p on an 8-core phone with 6 fast cores, one token
    /// partition: 135 frames a second on 4 threads, 47-60 on 6, 32-37 on 8; eight partitions: 94-98, 96-115, 88-93).
    pub fn new() -> Vp8Decoder {
        // (the web: the worker pool's threads where the page is cross-origin isolated, else one)
        #[cfg(not(target_family = "wasm"))]
        let threads = kompoz_cpus::fast_cores().min(4);
        #[cfg(target_family = "wasm")]
        let threads = kompoz_thread::available_parallelism().map_or(1, |n| n.get()).min(4);
        Vp8Decoder::with_threads(threads)
    }

    /// A decoder using at most `threads` threads (1: all on the caller's thread). With one token partition, the
    /// macroblock rows are decoded in order on the caller's thread and the others filter the rows already decoded,
    /// several rows at once; with several (and four threads or more), the caller's thread parses the rows' modes
    /// ahead of half the threads decoding rows at once (one a partition at most), and the others filter.
    pub fn with_threads(threads: usize) -> Vp8Decoder {
        Vp8Decoder {
            pool: FramePool::default(),
            refs: [None, None, None, None],
            width: 0,
            height: 0,
            mb_cols: 0,
            mb_rows: 0,
            probs: EntropyProbs::defaults(),
            segmentation: Segmentation::default(),
            segment_map: Vec::new(),
            lf_delta_enabled: false,
            ref_lf_delta: [0; 4],
            mode_lf_delta: [0; 4],
            sign_bias: [false; 4],
            last_shown: None,
            mbs: Vec::new(),
            threads: threads.max(1),
            workers: Workers::default(),
        }
    }

    /// Forgets every reference frame (a seek): the next frame must be a key frame.
    pub fn reset(&mut self) {
        self.refs = [None, None, None, None];
        self.last_shown = None;
    }

    /// The end of the stream: VP8 holds no frames back, so there is none to give.
    pub fn flush(&mut self) -> Option<Frame> {
        None
    }

    /// Decodes one compressed frame; returns the frame to show, if it is shown (an alt-ref frame is not).
    /// An empty packet (a frame the encoder dropped) shows the last frame again, marked [`Frame::repeated`].
    pub fn decode(&mut self, data: &[u8]) -> Result<Option<Frame>> {
        if data.is_empty() {
            return Ok(self.last_shown.clone().map(|f| Frame { repeated: true, keyframe: false, ..f }));
        }
        if data.len() < 3 {
            return Err(Error::Truncated);
        }
        let raw = data[0] as u32 | (data[1] as u32) << 8 | (data[2] as u32) << 16;
        let hdr = FrameHeader {
            key: raw & 1 == 0,
            version: ((raw >> 1) & 7) as u8,
            show: (raw >> 4) & 1 == 1,
            first_part_size: (raw >> 5) as usize,
        };
        let mut pos = 3;
        if hdr.key {
            if data.len() < 10 {
                return Err(Error::Truncated);
            }
            if data[3..6] != [0x9d, 0x01, 0x2a] {
                return Err(Error::Invalid("no key frame start code"));
            }
            let w = (data[6] as u32 | (data[7] as u32) << 8) & 0x3fff;
            let h = (data[8] as u32 | (data[9] as u32) << 8) & 0x3fff;
            if w == 0 || h == 0 {
                return Err(Error::Invalid("zero frame size"));
            }
            pos = 10;
            if w != self.width || h != self.height {
                self.width = w;
                self.height = h;
                self.mb_cols = (w as usize).div_ceil(16);
                self.mb_rows = (h as usize).div_ceil(16);
                self.segment_map = vec![0; self.mb_cols * self.mb_rows];
                self.refs = [None, None, None, None];
            }
        } else if self.refs[LAST_FRAME as usize].is_none() {
            return Err(Error::MissingReference);
        }
        if hdr.version > 3 {
            return Err(Error::Unsupported("VP8 version above 3"));
        }
        let rest = &data[pos..];
        if hdr.first_part_size > rest.len() {
            return Err(Error::Truncated);
        }
        let (first, partitions_data) = rest.split_at(hdr.first_part_size);
        self.decode_frame(&hdr, first, partitions_data)
    }

    fn decode_frame(&mut self, hdr: &FrameHeader, first: &[u8], partitions_data: &[u8]) -> Result<Option<Frame>> {
        let mut bd = BoolDecoder::new(first);
        let key = hdr.key;
        if key {
            let color_space = bd.read_bit();
            let _clamping_type = bd.read_bit();
            if color_space {
                return Err(Error::Unsupported("reserved VP8 colour space"));
            }
            // Key frames reset what persists.
            self.probs = EntropyProbs::defaults();
            self.segmentation = Segmentation::default();
            self.ref_lf_delta = [0; 4];
            self.mode_lf_delta = [0; 4];
            self.sign_bias = [false; 4];
        }

        // Segmentation (RFC 6386 section 9.3).
        let seg = &mut self.segmentation;
        seg.enabled = bd.read_bit();
        if seg.enabled {
            seg.update_map = bd.read_bit();
            let update_data = bd.read_bit();
            if update_data {
                seg.absolute = bd.read_bit();
                for i in 0..4 {
                    seg.quant[i] = read_signed(&mut bd, 7) as i8;
                }
                for i in 0..4 {
                    seg.filter_level[i] = read_signed(&mut bd, 6) as i8;
                }
            }
            if seg.update_map {
                for i in 0..3 {
                    seg.tree_probs[i] = if bd.read_bit() { bd.read_literal(8) as u8 } else { 255 };
                }
            }
        } else {
            seg.update_map = false;
        }

        // Loop filter (section 9.4).
        let simple_filter = bd.read_bit();
        let filter_level = bd.read_literal(6) as i32;
        let sharpness = bd.read_literal(3) as i32;
        self.lf_delta_enabled = bd.read_bit();
        if self.lf_delta_enabled && bd.read_bit() {
            for i in 0..4 {
                if bd.read_bit() {
                    self.ref_lf_delta[i] = read_magnitude_sign(&mut bd, 6) as i8;
                }
            }
            for i in 0..4 {
                if bd.read_bit() {
                    self.mode_lf_delta[i] = read_magnitude_sign(&mut bd, 6) as i8;
                }
            }
        }

        // Token partitions (section 9.5).
        let num_partitions = 1usize << bd.read_literal(2);
        let sizes_len = 3 * (num_partitions - 1);
        if partitions_data.len() < sizes_len {
            return Err(Error::Truncated);
        }
        let (sizes, mut part_rest) = partitions_data.split_at(sizes_len);
        let mut partitions = Vec::with_capacity(num_partitions);
        for i in 0..num_partitions {
            let size = if i + 1 < num_partitions {
                sizes[3 * i] as usize | (sizes[3 * i + 1] as usize) << 8 | (sizes[3 * i + 2] as usize) << 16
            } else {
                part_rest.len()
            };
            // A truncated partition is read as far as it goes (zeros after), as libvpx does.
            let size = size.min(part_rest.len());
            let (p, r) = part_rest.split_at(size);
            partitions.push(BoolDecoder::new(p));
            part_rest = r;
        }

        // Quantizers (section 9.6).
        let q_index = bd.read_literal(7) as i32;
        let y1_dc = read_signed(&mut bd, 4);
        let y2_dc = read_signed(&mut bd, 4);
        let y2_ac = read_signed(&mut bd, 4);
        let uv_dc = read_signed(&mut bd, 4);
        let uv_ac = read_signed(&mut bd, 4);

        // References (sections 9.7 and 9.8).
        let (mut refresh_golden, mut refresh_altref, mut copy_golden, mut copy_altref) = (true, true, 0, 0);
        let refresh_entropy;
        let mut refresh_last = true;
        if !key {
            refresh_golden = bd.read_bit();
            refresh_altref = bd.read_bit();
            if !refresh_golden {
                copy_golden = bd.read_literal(2);
            }
            if !refresh_altref {
                copy_altref = bd.read_literal(2);
            }
            self.sign_bias[GOLDEN_FRAME as usize] = bd.read_bit();
            self.sign_bias[ALTREF_FRAME as usize] = bd.read_bit();
            refresh_entropy = bd.read_bit();
            refresh_last = bd.read_bit();
        } else {
            refresh_entropy = bd.read_bit();
        }
        let saved_probs = if refresh_entropy { None } else { Some(self.probs.clone()) };

        // Coefficient probability updates (section 9.9).
        for i in 0..4 {
            for j in 0..8 {
                for k in 0..3 {
                    for l in 0..11 {
                        if bd.read(COEFF_UPDATE_PROBS[i][j][k][l]) {
                            self.probs.coeff[i][j][k][l] = bd.read_literal(8) as u8;
                        }
                    }
                }
            }
        }
        let skip_enabled = bd.read_bit();
        let skip_prob = if skip_enabled { bd.read_literal(8) as u8 } else { 0 };
        let (mut prob_intra, mut prob_last, mut prob_golden) = (0, 0, 0);
        if !key {
            prob_intra = bd.read_literal(8) as u8;
            prob_last = bd.read_literal(8) as u8;
            prob_golden = bd.read_literal(8) as u8;
            if bd.read_bit() {
                for i in 0..4 {
                    self.probs.y_mode[i] = bd.read_literal(8) as u8;
                }
            }
            if bd.read_bit() {
                for i in 0..3 {
                    self.probs.uv_mode[i] = bd.read_literal(8) as u8;
                }
            }
            for i in 0..2 {
                for j in 0..19 {
                    if bd.read(MV_UPDATE_PROBS[i][j]) {
                        let x = bd.read_literal(7) as u8;
                        self.probs.mv[i][j] = if x != 0 { x << 1 } else { 1 };
                    }
                }
            }
        }

        // Dequantization factors per segment.
        let segments = if self.segmentation.enabled { 4 } else { 1 };
        let mut dequant = [Dequant::default(); 4];
        for (s, dq) in dequant.iter_mut().enumerate().take(segments) {
            let mut q = q_index;
            if self.segmentation.enabled {
                let v = self.segmentation.quant[s] as i32;
                q = if self.segmentation.absolute { v } else { q + v };
                q = q.clamp(0, 127);
            }
            let dc = |d: i32| DC_Q[(q + d).clamp(0, 127) as usize];
            let ac = |d: i32| AC_Q[(q + d).clamp(0, 127) as usize];
            dq.y = [dc(y1_dc), ac(0)];
            dq.y2 = [dc(y2_dc) * 2, ((ac(y2_ac) as i32 * 101581) >> 16).max(8) as i16];
            dq.uv = [dc(uv_dc).min(132), ac(uv_ac)];
        }

        // Loop filter parameters per segment, reference frame and mode (section 15.4 / libvpx's frame init).
        let filter_params = |level: i32, key: bool| -> MbFilter {
            let level = level.clamp(0, 63);
            let mut interior = level;
            if sharpness > 0 {
                interior >>= if sharpness > 4 { 2 } else { 1 };
                interior = interior.min(9 - sharpness);
            }
            interior = interior.max(1);
            let mut hev = 0;
            if level >= 40 {
                hev = if key { 2 } else { 3 };
            } else if level >= 20 {
                hev = if key { 1 } else { 2 };
            } else if level >= 15 {
                hev = 1;
            }
            MbFilter { level: level as u8, interior: interior as u8, hev_threshold: hev, inner: false }
        };

        let mb_cols = self.mb_cols;
        let mb_rows = self.mb_rows;
        let mbs_stride = mb_cols + 1;
        self.mbs.clear();
        self.mbs.resize(mbs_stride * (mb_rows + 1), MbInfo::default());

        // The frame being decoded: macroblock-aligned planes.
        let mut cur = self.pool.take::<u8>(mb_cols * 16, mb_rows * 16, (1, 1));
        {
            let planes = u8::planes_mut(Arc::get_mut(&mut cur).expect("a pooled buffer is unique")).unwrap();
            let strides = planes.stride;
            let [py, pu, pv] = planes.planes_mut();
            let refs: [Option<[RefPlane; 3]>; 4] = std::array::from_fn(|i| {
                self.refs[i].as_ref().map(|r| {
                    let p = u8::planes(r).unwrap();
                    std::array::from_fn(|k| RefPlane {
                        data: p.plane(k),
                        stride: p.stride[k],
                        width: p.width[k],
                        height: p.height[k],
                    })
                })
            });
            let filters = if hdr.version == 0 { &SIXTAP_FILTERS } else { &BILINEAR_FILTERS };
            let full_pixel = hdr.version == 3;
            let mode_probs = ModeProbs {
                y_mode: &self.probs.y_mode,
                uv_mode: &self.probs.uv_mode,
                mv: &self.probs.mv,
                prob_intra,
                prob_last,
                prob_golden,
                sign_bias: self.sign_bias,
            };
            let lf_on = filter_level != 0;
            let halos: Vec<Halo<u8>> = if lf_on && self.threads > 1 {
                (1..mb_rows).map(|_| Halo::new(mb_cols, HALO_CELL, sync_range(self.width))).collect()
            } else {
                Vec::new()
            };
            let pipe: Pipe<Band> = Pipe::new(mb_rows, 1);
            let band_len = [16 * strides[0], 8 * strides[1], 8 * strides[2]];
            let threads = self.threads;
            let filter = |k: usize, mut bands: Vec<Band>| {
                let band = bands.pop().expect("a row");
                let above = k.checked_sub(1).map(|a| &halos[a]);
                if !filter_band(band, &strides, simple_filter, above, halos.get(k)) {
                    pipe.fail();
                }
            };
            let mbd = MbDecode {
                coeff_probs: &self.probs.coeff,
                dequant: &dequant,
                refs: &refs,
                strides: &strides,
                filters,
                full_pixel,
                mb_cols,
            };
            // A macroblock's loop filter (its mode's level; its inner edges if it has coefficients or subblocks).
            let segmentation = &self.segmentation;
            let (lf_delta_enabled, ref_lf_delta, mode_lf_delta) =
                (self.lf_delta_enabled, self.ref_lf_delta, self.mode_lf_delta);
            let mb_filter = |mb: &MbInfo, nz: tokens::Nonzero| -> MbFilter {
                let mut level = filter_level;
                if segmentation.enabled {
                    let v = segmentation.filter_level[mb.segment as usize] as i32;
                    level = if segmentation.absolute { v } else { level + v };
                    level = level.clamp(0, 63);
                }
                if lf_delta_enabled {
                    level += ref_lf_delta[mb.ref_frame as usize] as i32;
                    if mb.ref_frame == INTRA_FRAME {
                        if mb.y_mode == B_PRED {
                            level += mode_lf_delta[0] as i32;
                        }
                    } else if mb.y_mode == ZEROMV {
                        level += mode_lf_delta[1] as i32;
                    } else if mb.y_mode == SPLITMV {
                        level += mode_lf_delta[3] as i32;
                    } else {
                        level += mode_lf_delta[2] as i32;
                    }
                }
                let mut f = filter_params(level, key);
                f.inner = nz.any != 0 || mb.y_mode == B_PRED || mb.y_mode == SPLITMV;
                f
            };
            // A macroblock's modes (section 19.3), from the first partition, in order.
            let mbs = &mut self.mbs;
            let segment_map = &mut self.segment_map;
            let mut read_modes = |bd: &mut BoolDecoder, mb_x: usize, mb_y: usize| -> MbInfo {
                let idx = (mb_y + 1) * mbs_stride + mb_x + 1;
                let mut mb = MbInfo::default();
                let map_idx = mb_y * mb_cols + mb_x;
                if segmentation.update_map {
                    let p = &segmentation.tree_probs;
                    let s = if bd.read(p[0]) { 2 + bd.read(p[2]) as u8 } else { bd.read(p[1]) as u8 };
                    segment_map[map_idx] = s;
                } else if key {
                    segment_map[map_idx] = 0;
                }
                mb.segment = if segmentation.enabled { segment_map[map_idx] } else { 0 };
                mb.skip = skip_enabled && bd.read(skip_prob);
                let (above, left, above_left) = (mbs[idx - mbs_stride], mbs[idx - 1], mbs[idx - mbs_stride - 1]);
                if key {
                    read_kf_modes(bd, &mut mb, &above, &left);
                } else {
                    let bounds = Bounds::of(mb_x, mb_y, mb_cols, mb_rows);
                    read_inter_modes(bd, &mode_probs, &mut mb, &above, &left, &above_left, &bounds);
                }
                mbs[idx] = mb;
                mb
            };
            // With several token partitions, macroblock rows are decoded on threads at once, as libvpx does: the
            // modes parsed row by row on this thread (the first partition) while the decoding threads decode
            // each row from its partition once its modes are there, a wavefront of rows
            // (a macroblock after the row above's next one), each row's last samples and token contexts passed
            // down macroblock by macroblock; a partition's rows in order (row r + partitions starts once row r is
            // done).
            let rows_mt = row_decoders(threads, num_partitions) > 1 && mb_rows > 1;
            // Whether the rows are filtered on other threads (else here, in place, each row once the next one is
            // decoded).
            let apart = lf_on && threads > 1;
            // The planes from the first row still decoded from on.
            let mut tails: [&mut [u8]; 3] = [py, pu, pv];
            // Decodes the macroblock rows in order, filtering or handing over each row once the next row is decoded
            // (whose intra prediction reads the row's last samples unfiltered).
            let mut decode_rows = || -> Result<()> {
                let give = |k: usize, band| pipe.give(k, 0, band);
                let mut row_filters: Vec<Vec<MbFilter>> = Vec::with_capacity(mb_rows);
                let mut above_ctx: Vec<TokenCtx> = vec![[false; 9]; mb_cols];
                let mut coeffs: MbCoeffs = [[0; 16]; 25];
                for mb_y in 0..mb_rows {
                    if apart && mb_y >= 2 {
                        let planes = split_band(&mut tails, &band_len);
                        give(mb_y - 2, Band { planes, filters: std::mem::take(&mut row_filters[mb_y - 2]) });
                    }
                    // The first row in `tails`.
                    let base = if apart { mb_y.saturating_sub(1) } else { 0 };
                    let mut filters_row = vec![MbFilter::default(); mb_cols];
                    let tokens = &mut partitions[mb_y % num_partitions];
                    let mut left_ctx: TokenCtx = [false; 9];
                    for mb_x in 0..mb_cols {
                        let mb = read_modes(&mut bd, mb_x, mb_y);
                        let [a, b, c] = &mut tails;
                        let mut cur3: [&mut [u8]; 3] = [&mut **a, &mut **b, &mut **c];
                        let at = MbAt { x: mb_x, y: mb_y, base, top: None };
                        let ctx = (&mut above_ctx[mb_x], &mut left_ctx);
                        let nz = mbd.decode(tokens, &mb, &at, ctx, &mut coeffs, &mut cur3)?;
                        filters_row[mb_x] = mb_filter(&mb, nz);
                    }
                    row_filters.push(filters_row);
                    if lf_on && !apart && mb_y > 0 {
                        filter_row(&mut tails, &strides, mb_y - 1, &row_filters[mb_y - 1], simple_filter);
                    }
                }
                if apart {
                    for k in mb_rows.saturating_sub(2)..mb_rows {
                        let planes = split_band(&mut tails, &band_len);
                        give(k, Band { planes, filters: std::mem::take(&mut row_filters[k]) });
                    }
                } else if lf_on {
                    filter_row(&mut tails, &strides, mb_rows - 1, &row_filters[mb_rows - 1], simple_filter);
                }
                Ok(())
            };
            let filter_rows = || {
                let _fail = FailOnUnwind(&pipe);
                while let Some((k, bands)) = pipe.take(true) {
                    filter(k, bands);
                }
            };
            let result = if rows_mt {
                let modes = ModeRows::new(mb_rows);
                let bands: Vec<Mutex<Option<[&mut [u8]; 3]>>> =
                    (0..mb_rows).map(|_| Mutex::new(Some(split_band(&mut tails, &band_len)))).collect();
                let parts: Vec<Mutex<BoolDecoder>> = partitions.into_iter().map(Mutex::new).collect();
                let lines: Vec<Halo<u8>> = (1..mb_rows).map(|_| Halo::new(mb_cols, LINE_CELL, 1)).collect();
                let decoders = row_decoders(threads, num_partitions);
                let rows = MtRows { mbd: &mbd, modes: &modes, mb_cols, bands: &bands, parts: &parts, lines: &lines };
                let decode = |i: usize| -> Result<()> {
                    let _fail = FailOnUnwind(&pipe);
                    for mb_y in (i..mb_rows).step_by(decoders) {
                        if pipe.failed() {
                            return Ok(());
                        }
                        match rows.decode_row(mb_y, &mb_filter) {
                            Ok(band) => {
                                if lf_on {
                                    pipe.give(mb_y, 0, band);
                                }
                            }
                            Err(e) => {
                                pipe.fail();
                                return Err(e);
                            }
                        }
                    }
                    if lf_on {
                        filter_rows();
                    }
                    Ok(())
                };
                self.workers.scope(|s| {
                    let decoding: Vec<_> = (0..decoders).map(|i| s.spawn(move || decode(i))).collect();
                    let filtering: Vec<_> = if lf_on {
                        (decoders + 1..threads).map(|_| s.spawn(filter_rows)).collect()
                    } else {
                        Vec::new()
                    };
                    // The modes, row by row, as the decoding threads take them; then the filtering.
                    {
                        let _fail = modes.fail_on_unwind();
                        for mb_y in 0..mb_rows {
                            modes.put(mb_y, (0..mb_cols).map(|mb_x| read_modes(&mut bd, mb_x, mb_y)).collect());
                        }
                    }
                    if lf_on {
                        filter_rows();
                    }
                    let mut r = Ok(());
                    for d in decoding {
                        let d = d.join().unwrap_or(Err(Error::Invalid("VP8 row thread")));
                        r = r.and(d);
                    }
                    for w in filtering {
                        if w.join().is_err() {
                            pipe.fail();
                        }
                    }
                    r
                })
            } else if !apart {
                decode_rows()
            } else {
                // The decoding on this thread, the filtering on the others (a wavefront of rows), then here too.
                self.workers.scope(|s| {
                    let workers: Vec<_> = (1..threads).map(|_| s.spawn(filter_rows)).collect();
                    let r = {
                        let _fail = FailOnUnwind(&pipe);
                        decode_rows()
                    };
                    if r.is_err() {
                        pipe.fail();
                    } else {
                        filter_rows();
                    }
                    for w in workers {
                        if w.join().is_err() {
                            pipe.fail();
                        }
                    }
                    r
                })
            };
            result?;
            if pipe.failed() {
                return Err(Error::Invalid("VP8 loop filter thread"));
            }
            drop(pipe);
            // The rows each macroblock row's filter shared with the next one's, back into the frame.
            let mut planes = planes.planes_mut();
            for (k, halo) in halos.iter().enumerate() {
                write_back(halo, k, &mut planes, &strides);
            }
        }

        if let Some(saved) = saved_probs {
            self.probs = saved;
        }

        // Reference updates (alt-ref's copy first, then golden's, then the refreshes).
        self.pool.give(&cur);
        let last = self.refs[LAST_FRAME as usize].clone();
        let golden = self.refs[GOLDEN_FRAME as usize].clone();
        match copy_altref {
            1 => self.refs[ALTREF_FRAME as usize] = last.clone(),
            2 => self.refs[ALTREF_FRAME as usize] = golden,
            _ => {}
        }
        match copy_golden {
            1 => self.refs[GOLDEN_FRAME as usize] = last,
            2 => self.refs[GOLDEN_FRAME as usize] = self.refs[ALTREF_FRAME as usize].clone(),
            _ => {}
        }
        if refresh_golden {
            self.refs[GOLDEN_FRAME as usize] = Some(cur.clone());
        }
        if refresh_altref {
            self.refs[ALTREF_FRAME as usize] = Some(cur.clone());
        }
        if refresh_last {
            self.refs[LAST_FRAME as usize] = Some(cur.clone());
        }
        if !hdr.show {
            return Ok(None);
        }
        let frame = Frame::new(
            cur,
            self.width,
            self.height,
            8,
            (1, 1),
            ColorSpace::Bt601,
            false,
            (self.width, self.height),
            key,
        );
        self.last_shown = Some(frame.clone());
        Ok(Some(frame))
    }
}

/// What decoding a macroblock's tokens and samples reads of the frame.
struct MbDecode<'a> {
    coeff_probs: &'a CoeffProbs,
    dequant: &'a [Dequant; 4],
    refs: &'a [Option<[RefPlane<'a>; 3]>; 4],
    strides: &'a [usize; 3],
    filters: &'a [[i32; 6]; 8],
    full_pixel: bool,
    mb_cols: usize,
}

/// Where a macroblock is: its column and row, the row its planes' samples start at (`base`), and the samples
/// right above them, if they are elsewhere (`top`, each plane's row).
struct MbAt<'t> {
    x: usize,
    y: usize,
    base: usize,
    top: Option<[&'t [u8]; 3]>,
}

impl MbDecode<'_> {
    /// Reads macroblock `mb`'s tokens from its partition (`ctx`: the token contexts above and on the left) and
    /// reconstructs it; returns which blocks have coefficients.
    fn decode(
        &self,
        tokens: &mut BoolDecoder,
        mb: &MbInfo,
        at: &MbAt,
        ctx: (&mut TokenCtx, &mut TokenCtx),
        coeffs: &mut MbCoeffs,
        planes: &mut [&mut [u8]; 3],
    ) -> Result<tokens::Nonzero> {
        let has_y2 = mb.y_mode != B_PRED && mb.y_mode != SPLITMV;
        let nz = if mb.skip {
            tokens::skip_mb_tokens(has_y2, ctx.0, ctx.1);
            tokens::Nonzero::default()
        } else {
            *coeffs = [[0; 16]; 25];
            tokens::read_mb_tokens(
                tokens,
                self.coeff_probs,
                &self.dequant[mb.segment as usize],
                has_y2,
                ctx.0,
                ctx.1,
                coeffs,
            )
        };
        if has_y2 && nz.any != 0 {
            // The Y2 block's inverse WHT gives the Y blocks' DC values.
            let dc = if nz.any & (1 << 24) != 0 { predict::inverse_wht(&coeffs[24]) } else { [0; 16] };
            for i in 0..16 {
                coeffs[i][0] = dc[i];
            }
        }
        let mut nz = nz;
        if has_y2 && nz.any & (1 << 24) != 0 {
            // Every Y block may have a DC now.
            nz.any |= 0xffff;
        }
        // Prediction and reconstruction.
        if mb.ref_frame == INTRA_FRAME {
            reconstruct_intra(planes, self.strides, self.mb_cols, at, mb, coeffs, nz);
        } else {
            let r = self.refs[mb.ref_frame as usize].as_ref().ok_or(Error::MissingReference)?;
            reconstruct_inter(
                planes,
                self.strides,
                r,
                at.x,
                at.y,
                mb,
                coeffs,
                nz,
                self.filters,
                self.full_pixel,
                at.base,
            );
        }
        Ok(nz)
    }
}

/// How many threads decode macroblock rows at once: half the threads (the others filter; the filter takes about
/// as long as the rest), at most one a token partition.
fn row_decoders(threads: usize, partitions: usize) -> usize {
    (threads / 2).min(partitions)
}

/// A line cell ([`Halo`]): a macroblock's last row of luma, then of each chroma plane, then its token contexts
/// below (what the next row's intra prediction and tokens read of it).
const LINE_CELL: usize = 16 + 8 + 8 + 9;

/// Each macroblock row's modes, handed from the thread parsing them (the first partition, in order) to the
/// threads decoding the rows.
struct ModeRows {
    /// The rows not taken yet, and whether the parsing stopped (it panicked).
    rows: Mutex<(Vec<Option<Vec<MbInfo>>>, bool)>,
    cv: Condvar,
}

impl ModeRows {
    fn new(rows: usize) -> ModeRows {
        ModeRows { rows: Mutex::new(((0..rows).map(|_| None).collect(), false)), cv: Condvar::new() }
    }

    fn put(&self, k: usize, row: Vec<MbInfo>) {
        lock(&self.rows).0[k] = Some(row);
        self.cv.notify_all();
    }

    /// Row `k`'s modes, waiting for them (`None` if they never come).
    fn take(&self, k: usize) -> Option<Vec<MbInfo>> {
        let mut s = lock(&self.rows);
        loop {
            if let Some(row) = s.0[k].take() {
                return Some(row);
            }
            if s.1 {
                return None;
            }
            s = self.cv.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn fail_on_unwind(&self) -> ModesFailOnUnwind<'_> {
        ModesFailOnUnwind(self)
    }
}

/// Stops the threads waiting for modes if the parsing thread unwinds.
struct ModesFailOnUnwind<'m>(&'m ModeRows);

impl Drop for ModesFailOnUnwind<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            lock(&self.0.rows).1 = true;
            self.0.cv.notify_all();
        }
    }
}

/// The macroblock rows of a frame decoded on threads at once (with several token partitions).
struct MtRows<'r, 'a> {
    mbd: &'r MbDecode<'a>,
    /// Each row's modes, as they get parsed.
    modes: &'r ModeRows,
    mb_cols: usize,
    /// Each row's samples, until its decoding takes them.
    bands: &'r [Mutex<Option<[&'a mut [u8]; 3]>>],
    parts: &'r [Mutex<BoolDecoder<'a>>],
    /// `lines[k]`: row `k`'s last samples and token contexts, macroblock by macroblock, for row `k + 1`.
    lines: &'r [Halo<u8>],
}

impl<'a> MtRows<'_, 'a> {
    /// Decodes macroblock row `mb_y`, each macroblock once the row above has it and the next one.
    fn decode_row(&self, mb_y: usize, mb_filter: &impl Fn(&MbInfo, tokens::Nonzero) -> MbFilter) -> Result<Band<'a>> {
        let cols = self.mb_cols;
        // The row below waits for this row's line; it stops waiting however this ends.
        let line = self.lines.get(mb_y);
        let _abort = AbortOnDrop(line);
        let above = mb_y.checked_sub(1).map(|a| &self.lines[a]);
        let mut planes = lock(&self.bands[mb_y]).take().expect("a row's samples");
        let mbs = self.modes.take(mb_y).ok_or(Error::Invalid("VP8 modes"))?;
        let mut tokens = lock(&self.parts[mb_y % self.parts.len()]);
        let mut top: [Vec<u8>; 3] = [vec![0; cols * 16], vec![0; cols * 8], vec![0; cols * 8]];
        let mut above_ctx: Vec<TokenCtx> = vec![[false; 9]; cols];
        let mut left_ctx: TokenCtx = [false; 9];
        let mut coeffs: MbCoeffs = [[0; 16]; 25];
        let mut filters = vec![MbFilter::default(); cols];
        let sizes = [16, 8, 8];
        let offs = [0, 16, 24];
        let strides = self.mbd.strides;
        for mb_x in 0..cols {
            if let Some(a) = above {
                if !a.wait_for(mb_x + 1) {
                    return Err(Error::Invalid("VP8 macroblock row above"));
                }
                for c in if mb_x == 0 { 0..2 } else { mb_x + 1..mb_x + 2 } {
                    if c >= cols {
                        break;
                    }
                    let cell = a.cell(c);
                    for p in 0..3 {
                        let n = sizes[p];
                        top[p][c * n..c * n + n].copy_from_slice(&cell[offs[p]..offs[p] + n]);
                    }
                    for (d, s) in above_ctx[c].iter_mut().zip(&cell[32..41]) {
                        *d = *s != 0;
                    }
                }
            }
            let mb = mbs[mb_x];
            let at = MbAt { x: mb_x, y: mb_y, base: mb_y, top: above.map(|_| [&top[0][..], &top[1][..], &top[2][..]]) };
            let nz = self.mbd.decode(
                &mut tokens,
                &mb,
                &at,
                (&mut above_ctx[mb_x], &mut left_ctx),
                &mut coeffs,
                &mut planes,
            )?;
            filters[mb_x] = mb_filter(&mb, nz);
            if let Some(l) = line {
                let mut cell = l.cell(mb_x);
                for p in 0..3 {
                    let n = sizes[p];
                    let at = (n - 1) * strides[p] + mb_x * n;
                    cell[offs[p]..offs[p] + n].copy_from_slice(&planes[p][at..at + n]);
                }
                for (d, s) in cell[32..41].iter_mut().zip(&above_ctx[mb_x]) {
                    *d = *s as u8;
                }
                drop(cell);
                l.publish(mb_x + 1);
            }
        }
        Ok(Band { planes, filters })
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A flag, then if set an `n`-bit magnitude and a sign: 0 when the flag is clear.
fn read_signed(bd: &mut BoolDecoder, n: u32) -> i32 {
    if bd.read_bit() { read_magnitude_sign(bd, n) } else { 0 }
}

fn read_magnitude_sign(bd: &mut BoolDecoder, n: u32) -> i32 {
    let v = bd.read_literal(n) as i32;
    if bd.read_bit() { -v } else { v }
}

/// Builds a macroblock's edges in a plane: the row above (with above-left, and `extra` above-right samples) and
/// the column on the left, with VP8's out-of-frame values (127 above, 129 on the left).
fn edges(
    px: &[u8],
    stride: usize,
    x0: usize,
    y0: usize,
    n: usize,
    extra: usize,
    plane_width: usize,
    top: Option<&[u8]>,
    above: &mut [u8],
    left: &mut [u8],
) {
    // The row above: in `px`, or `top` (the row above `px`'s first, if any: else the frame's top).
    let row = if y0 > 0 { Some(&px[(y0 - 1) * stride..(y0 - 1) * stride + plane_width]) } else { top };
    if let Some(row) = row {
        above[0] = if x0 == 0 { 129 } else { row[x0 - 1] };
        above[1..1 + n].copy_from_slice(&row[x0..x0 + n]);
        if extra > 0 {
            if x0 + n < plane_width {
                above[1 + n..1 + n + extra].copy_from_slice(&row[x0 + n..x0 + n + extra]);
            } else {
                // The last macroblock of a row: the sample left of the above-right repeats.
                let last = row[plane_width - 1];
                above[1 + n..1 + n + extra].fill(last);
            }
        }
    } else {
        above[..1 + n + extra].fill(127);
    }
    if x0 == 0 {
        left[..n].fill(129);
    } else {
        for (i, l) in left[..n].iter_mut().enumerate() {
            *l = px[(y0 + i) * stride + x0 - 1];
        }
    }
}

fn reconstruct_intra(
    planes: &mut [&mut [u8]; 3],
    strides: &[usize; 3],
    mb_cols: usize,
    at: &MbAt,
    mb: &MbInfo,
    coeffs: &MbCoeffs,
    nz: tokens::Nonzero,
) {
    let (mb_x, mb_y) = (at.x, at.y - at.base);
    // Whether there is a row above in the frame.
    let has_above = at.y > 0;
    let mut above = [0u8; 21];
    let mut left = [0u8; 16];
    // Luma.
    {
        let stride = strides[0];
        let px = &mut *planes[0];
        let (x0, y0) = (mb_x * 16, mb_y * 16);
        let top = at.top.map(|t| t[0]);
        edges(px, stride, x0, y0, 16, 4, mb_cols * 16, top, &mut above, &mut left);
        if mb.y_mode == B_PRED {
            for b in 0..16 {
                let (bx, by) = (b & 3, b >> 2);
                let (x, y) = (x0 + bx * 4, y0 + by * 4);
                let mut a = [0u8; 9];
                let mut l = [0u8; 4];
                // Above (and above-left, above-right): the macroblock's edge on its top row, else its own samples
                // above; the right column's above-right is always the macroblock's above-right.
                if by == 0 {
                    a.copy_from_slice(&above[bx * 4..bx * 4 + 9]);
                } else {
                    let row = (y - 1) * stride;
                    a[0] = if bx == 0 { left[by * 4 - 1] } else { px[row + x - 1] };
                    a[1..5].copy_from_slice(&px[row + x..row + x + 4]);
                    if bx == 3 {
                        a[5..9].copy_from_slice(&above[17..21]);
                    } else {
                        a[5..9].copy_from_slice(&px[row + x + 4..row + x + 8]);
                    }
                }
                if bx == 0 {
                    l.copy_from_slice(&left[by * 4..by * 4 + 4]);
                } else {
                    for i in 0..4 {
                        l[i] = px[(y + i) * stride + x - 1];
                    }
                }
                let pos = y * stride + x;
                predict::predict_subblock(mb.bmodes[b], &a, &l, px, pos, stride);
                add_residual(&coeffs[b], nz, b, px, pos, stride);
            }
        } else {
            let e = Edges { above: &above, left: &left };
            let pos = y0 * stride + x0;
            predict::predict_mb(mb.y_mode, 16, &e, has_above, mb_x > 0, px, pos, stride);
            for b in 0..16 {
                let p = pos + (b >> 2) * 4 * stride + (b & 3) * 4;
                add_residual(&coeffs[b], nz, b, px, p, stride);
            }
        }
    }
    // Chroma.
    for plane in 1..3 {
        let stride = strides[plane];
        let px = &mut *planes[plane];
        let (x0, y0) = (mb_x * 8, mb_y * 8);
        edges(px, stride, x0, y0, 8, 0, mb_cols * 8, at.top.map(|t| t[plane]), &mut above, &mut left);
        let e = Edges { above: &above, left: &left };
        let pos = y0 * stride + x0;
        predict::predict_mb(mb.uv_mode, 8, &e, has_above, mb_x > 0, px, pos, stride);
        let first = if plane == 1 { 16 } else { 20 };
        for j in 0..4 {
            let p = pos + (j >> 1) * 4 * stride + (j & 1) * 4;
            add_residual(&coeffs[first + j], nz, first + j, px, p, stride);
        }
    }
}

#[inline]
fn add_residual(c: &[i16; 16], nz: tokens::Nonzero, b: usize, px: &mut [u8], pos: usize, stride: usize) {
    if nz.any & (1 << b) == 0 {
        return;
    }
    if nz.ac & (1 << b) != 0 {
        predict::idct_add(c, px, pos, stride);
    } else if c[0] != 0 {
        predict::idct_dc_add(c[0], px, pos, stride);
    }
}

#[allow(clippy::too_many_arguments)]
fn reconstruct_inter(
    planes: &mut [&mut [u8]; 3],
    strides: &[usize; 3],
    r: &[RefPlane; 3],
    mb_x: usize,
    mb_y: usize,
    mb: &MbInfo,
    coeffs: &MbCoeffs,
    nz: tokens::Nonzero,
    filters: &[[i32; 6]; 8],
    full_pixel: bool,
    base: usize,
) {
    let (x0, y0) = (mb_x * 16, mb_y * 16);
    // Where the planes' rows start: the samples are written at rows counted from there.
    let (ly0, lcy0) = ((mb_y - base) * 16, (mb_y - base) * 8);
    // Luma.
    {
        let stride = strides[0];
        let px = &mut *planes[0];
        if mb.y_mode == SPLITMV {
            if mb.partitioning < 3 {
                for q in 0..4 {
                    let (bx, by) = ((q & 1) * 8, (q >> 1) * 8);
                    let mv = mb.mvs[(q >> 1) * 8 + (q & 1) * 2];
                    let pos = (ly0 + by) * stride + x0 + bx;
                    predict::predict_inter(&r[0], x0 + bx, y0 + by, 8, 8, mv, filters, px, pos, stride);
                }
            } else {
                for b in 0..16 {
                    let (bx, by) = ((b & 3) * 4, (b >> 2) * 4);
                    let pos = (ly0 + by) * stride + x0 + bx;
                    predict::predict_inter(&r[0], x0 + bx, y0 + by, 4, 4, mb.mvs[b], filters, px, pos, stride);
                }
            }
        } else {
            let pos = ly0 * stride + x0;
            predict::predict_inter(&r[0], x0, y0, 16, 16, mb.mv, filters, px, pos, stride);
        }
        for b in 0..16 {
            let p = (ly0 + (b >> 2) * 4) * stride + x0 + (b & 3) * 4;
            add_residual(&coeffs[b], nz, b, px, p, stride);
        }
    }
    // Chroma vectors: the luma vector halved (rounded away from zero), or for split macroblocks the average of
    // each 2x2 group of subblock vectors; whole pixels only in version 3.
    let mut cmv = [Mv::ZERO; 4];
    if mb.y_mode == SPLITMV {
        for (j, c) in cmv.iter_mut().enumerate() {
            let b = (j >> 1) * 8 + (j & 1) * 2;
            let avg = |f: fn(Mv) -> i16| -> i16 {
                let s =
                    f(mb.mvs[b]) as i32 + f(mb.mvs[b + 1]) as i32 + f(mb.mvs[b + 4]) as i32 + f(mb.mvs[b + 5]) as i32;
                let s = s + if s < 0 { -4 } else { 4 };
                let v = s / 8;
                (if full_pixel { v & !7 } else { v }) as i16
            };
            *c = Mv { x: avg(|m| m.x), y: avg(|m| m.y) };
        }
    } else {
        let half = |v: i16| -> i16 {
            let v = v as i32;
            let h = (v + if v < 0 { -1 } else { 1 }) / 2;
            (if full_pixel { h & !7 } else { h }) as i16
        };
        cmv = [Mv { x: half(mb.mv.x), y: half(mb.mv.y) }; 4];
    }
    let (cx0, cy0) = (mb_x * 8, mb_y * 8);
    for plane in 1..3 {
        let stride = strides[plane];
        let px = &mut *planes[plane];
        if mb.y_mode == SPLITMV {
            for j in 0..4 {
                let (bx, by) = ((j & 1) * 4, (j >> 1) * 4);
                let pos = (lcy0 + by) * stride + cx0 + bx;
                predict::predict_inter(&r[plane], cx0 + bx, cy0 + by, 4, 4, cmv[j], filters, px, pos, stride);
            }
        } else {
            let pos = lcy0 * stride + cx0;
            predict::predict_inter(&r[plane], cx0, cy0, 8, 8, cmv[0], filters, px, pos, stride);
        }
        let first = if plane == 1 { 16 } else { 20 };
        for j in 0..4 {
            let p = (lcy0 + (j >> 1) * 4) * stride + cx0 + (j & 1) * 4;
            add_residual(&coeffs[first + j], nz, first + j, px, p, stride);
        }
    }
}

/// Filters macroblock row `k` of the frame's planes in place (one thread decoding and filtering).
fn filter_row(planes: &mut [&mut [u8]; 3], strides: &[usize; 3], k: usize, filters: &[MbFilter], simple: bool) {
    let above = || if k > 0 { Above::InPlace } else { Above::None };
    for (mb_x, f) in filters.iter().enumerate() {
        if f.level == 0 {
            continue;
        }
        if simple {
            loopfilter::filter_mb_simple(planes[0], strides[0], mb_x, k * 16, f, above());
        } else {
            loopfilter::filter_mb_normal(planes[0], strides[0], mb_x, k * 16, 16, f, above());
            loopfilter::filter_mb_normal(planes[1], strides[1], mb_x, k * 8, 8, f, above());
            loopfilter::filter_mb_normal(planes[2], strides[2], mb_x, k * 8, 8, f, above());
        }
    }
}

/// A macroblock row on its way to the loop filter: its samples in each plane, and its macroblocks' filters.
struct Band<'a> {
    planes: [&'a mut [u8]; 3],
    filters: Vec<MbFilter>,
}

/// A halo cell ([`Halo`]): a macroblock's last four rows of luma, then of each chroma plane (four: the most the
/// next row's filter reads above its top edge).
const HALO_CELL: usize = 4 * 16 + 2 * 4 * 8;

/// Where plane `plane`'s rows are in a halo cell, and the plane's macroblock size.
fn halo_part(plane: usize) -> (usize, usize) {
    match plane {
        0 => (0, 16),
        1 => (64, 8),
        _ => (96, 8),
    }
}

/// libvpx's VP8 sync range: how many macroblocks a row's filter waits for at a time on the row above.
fn sync_range(width: u32) -> usize {
    match width {
        0..640 => 1,
        640..=1280 => 8,
        1281..=2560 => 16,
        _ => 32,
    }
}

/// Takes the next macroblock row off the front of `tails`.
fn split_band<'a>(tails: &mut [&'a mut [u8]; 3], len: &[usize; 3]) -> [&'a mut [u8]; 3] {
    std::array::from_fn(|p| {
        let (band, rest) = std::mem::take(&mut tails[p]).split_at_mut(len[p]);
        tails[p] = rest;
        band
    })
}

/// Copies macroblock column `c`'s last rows from a row into its halo cell.
fn fill(halo: &Halo<u8>, band: &Band, strides: &[usize; 3], c: usize) {
    let mut cell = halo.cell(c);
    for p in 0..3 {
        let (off, size) = halo_part(p);
        for (r, dst) in cell[off..off + 4 * size].chunks_exact_mut(size).enumerate() {
            let at = (size - 4 + r) * strides[p] + c * size;
            dst.copy_from_slice(&band.planes[p][at..at + size]);
        }
    }
}

/// Puts macroblock row `k`'s halo back into the frame's planes.
fn write_back(halo: &Halo<u8>, k: usize, planes: &mut [&mut [u8]; 3], strides: &[usize; 3]) {
    for c in 0..halo.cols() {
        let cell = halo.cell(c);
        for p in 0..3 {
            let (off, size) = halo_part(p);
            for (r, src) in cell[off..off + 4 * size].chunks_exact(size).enumerate() {
                let at = (k * size + size - 4 + r) * strides[p] + c * size;
                planes[p][at..at + size].copy_from_slice(src);
            }
        }
    }
}

/// Filters a macroblock row, macroblock by macroblock (section 15). `above`: the row above's halo, whose rows this
/// row's top edges filter, waited for column by column; `below`: this row's halo, published for the next row.
/// False if the row above's filter stopped (this row then is not finished).
fn filter_band(
    band: Band,
    strides: &[usize; 3],
    simple: bool,
    above: Option<&Halo<u8>>,
    below: Option<&Halo<u8>>,
) -> bool {
    let _guard = AbortOnUnwind(below);
    let cols = band.filters.len();
    for mb_x in 0..cols {
        if let Some(a) = above
            && !a.wait_for(mb_x)
        {
            if let Some(b) = below {
                b.abort();
            }
            return false;
        }
        let f = band.filters[mb_x];
        if f.level != 0 {
            let mut cell = above.map(|a| a.cell(mb_x));
            for p in 0..if simple { 1 } else { 3 } {
                let (off, size) = halo_part(p);
                let above = match cell.as_deref_mut() {
                    Some(c) => Above::Apart(&mut c[off..off + 4 * size]),
                    None => Above::None,
                };
                if simple {
                    loopfilter::filter_mb_simple(band.planes[0], strides[0], mb_x, 0, &f, above);
                } else {
                    loopfilter::filter_mb_normal(band.planes[p], strides[p], mb_x, 0, size, &f, above);
                }
            }
        }
        if let Some(b) = below {
            if mb_x >= 1 {
                fill(b, &band, strides, mb_x - 1);
            }
            if mb_x == cols - 1 {
                fill(b, &band, strides, mb_x);
                b.publish(cols);
            } else {
                b.publish(mb_x);
            }
        }
    }
    true
}
