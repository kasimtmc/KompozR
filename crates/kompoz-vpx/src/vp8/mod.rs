//! KompozR's VP8 decoder (RFC 6386).

mod loopfilter;
mod modes;
mod predict;
mod tables;
mod tokens;

use std::sync::Arc;

use crate::bool_decoder::BoolDecoder;
use crate::frame::{ColorSpace, Frame, FramePool, Pixel, Samples};
use crate::{Error, Result};
use loopfilter::MbFilter;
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
    pub fn new() -> Vp8Decoder {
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
            let mut above_ctx: Vec<TokenCtx> = vec![[false; 9]; mb_cols];
            let mut row_filters = vec![MbFilter::default(); mb_cols];
            let mut prev_filters = vec![MbFilter::default(); mb_cols];
            let mut coeffs: MbCoeffs = [[0; 16]; 25];
            for mb_y in 0..mb_rows {
                let tokens = &mut partitions[mb_y % num_partitions];
                let mut left_ctx: TokenCtx = [false; 9];
                for mb_x in 0..mb_cols {
                    // Modes.
                    let idx = (mb_y + 1) * mbs_stride + mb_x + 1;
                    let mut mb = MbInfo::default();
                    let map_idx = mb_y * mb_cols + mb_x;
                    if self.segmentation.update_map {
                        let p = &self.segmentation.tree_probs;
                        let s = if bd.read(p[0]) { 2 + bd.read(p[2]) as u8 } else { bd.read(p[1]) as u8 };
                        self.segment_map[map_idx] = s;
                    } else if key {
                        self.segment_map[map_idx] = 0;
                    }
                    mb.segment = if self.segmentation.enabled { self.segment_map[map_idx] } else { 0 };
                    mb.skip = skip_enabled && bd.read(skip_prob);
                    let (above, left, above_left) =
                        (self.mbs[idx - mbs_stride], self.mbs[idx - 1], self.mbs[idx - mbs_stride - 1]);
                    if key {
                        read_kf_modes(&mut bd, &mut mb, &above, &left);
                    } else {
                        let bounds = Bounds::of(mb_x, mb_y, mb_cols, mb_rows);
                        read_inter_modes(&mut bd, &mode_probs, &mut mb, &above, &left, &above_left, &bounds);
                    }
                    self.mbs[idx] = mb;

                    // Coefficients.
                    let has_y2 = mb.y_mode != B_PRED && mb.y_mode != SPLITMV;
                    let nz = if mb.skip {
                        tokens::skip_mb_tokens(has_y2, &mut above_ctx[mb_x], &mut left_ctx);
                        tokens::Nonzero::default()
                    } else {
                        coeffs = [[0; 16]; 25];
                        tokens::read_mb_tokens(
                            tokens,
                            &self.probs.coeff,
                            &dequant[mb.segment as usize],
                            has_y2,
                            &mut above_ctx[mb_x],
                            &mut left_ctx,
                            &mut coeffs,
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
                        reconstruct_intra(
                            &mut [&mut *py, &mut *pu, &mut *pv],
                            &strides,
                            mb_x,
                            mb_y,
                            mb_cols,
                            &mb,
                            &coeffs,
                            nz,
                        );
                    } else {
                        let r = refs[mb.ref_frame as usize].as_ref().ok_or(Error::MissingReference)?;
                        reconstruct_inter(
                            &mut [&mut *py, &mut *pu, &mut *pv],
                            &strides,
                            r,
                            mb_x,
                            mb_y,
                            &mb,
                            &coeffs,
                            nz,
                            filters,
                            full_pixel,
                        );
                    }

                    // Loop filter parameters.
                    let mut level = filter_level;
                    if self.segmentation.enabled {
                        let v = self.segmentation.filter_level[mb.segment as usize] as i32;
                        level = if self.segmentation.absolute { v } else { level + v };
                        level = level.clamp(0, 63);
                    }
                    if self.lf_delta_enabled {
                        level += self.ref_lf_delta[mb.ref_frame as usize] as i32;
                        if mb.ref_frame == INTRA_FRAME {
                            if mb.y_mode == B_PRED {
                                level += self.mode_lf_delta[0] as i32;
                            }
                        } else if mb.y_mode == ZEROMV {
                            level += self.mode_lf_delta[1] as i32;
                        } else if mb.y_mode == SPLITMV {
                            level += self.mode_lf_delta[3] as i32;
                        } else {
                            level += self.mode_lf_delta[2] as i32;
                        }
                    }
                    let mut f = filter_params(level, key);
                    f.inner = nz.any != 0 || mb.y_mode == B_PRED || mb.y_mode == SPLITMV;
                    row_filters[mb_x] = f;
                }
                // Filter the row above (this row's intra prediction has used it unfiltered).
                if filter_level != 0 && mb_y > 0 {
                    filter_row(&mut [&mut *py, &mut *pu, &mut *pv], &strides, mb_y - 1, &prev_filters, simple_filter);
                }
                std::mem::swap(&mut row_filters, &mut prev_filters);
            }
            if filter_level != 0 && mb_rows > 0 {
                filter_row(&mut [&mut *py, &mut *pu, &mut *pv], &strides, mb_rows - 1, &prev_filters, simple_filter);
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
    above: &mut [u8],
    left: &mut [u8],
) {
    if y0 == 0 {
        above[..1 + n + extra].fill(127);
    } else {
        let row = &px[(y0 - 1) * stride..(y0 - 1) * stride + plane_width];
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
    mb_x: usize,
    mb_y: usize,
    mb_cols: usize,
    mb: &MbInfo,
    coeffs: &MbCoeffs,
    nz: tokens::Nonzero,
) {
    let mut above = [0u8; 21];
    let mut left = [0u8; 16];
    // Luma.
    {
        let stride = strides[0];
        let px = &mut *planes[0];
        let (x0, y0) = (mb_x * 16, mb_y * 16);
        edges(px, stride, x0, y0, 16, 4, mb_cols * 16, &mut above, &mut left);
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
            predict::predict_mb(mb.y_mode, 16, &e, mb_y > 0, mb_x > 0, px, pos, stride);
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
        edges(px, stride, x0, y0, 8, 0, mb_cols * 8, &mut above, &mut left);
        let e = Edges { above: &above, left: &left };
        let pos = y0 * stride + x0;
        predict::predict_mb(mb.uv_mode, 8, &e, mb_y > 0, mb_x > 0, px, pos, stride);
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
) {
    let (x0, y0) = (mb_x * 16, mb_y * 16);
    // Luma.
    {
        let stride = strides[0];
        let px = &mut *planes[0];
        if mb.y_mode == SPLITMV {
            if mb.partitioning < 3 {
                for q in 0..4 {
                    let (bx, by) = ((q & 1) * 8, (q >> 1) * 8);
                    let mv = mb.mvs[(q >> 1) * 8 + (q & 1) * 2];
                    let pos = (y0 + by) * stride + x0 + bx;
                    predict::predict_inter(&r[0], x0 + bx, y0 + by, 8, 8, mv, filters, px, pos, stride);
                }
            } else {
                for b in 0..16 {
                    let (bx, by) = ((b & 3) * 4, (b >> 2) * 4);
                    let pos = (y0 + by) * stride + x0 + bx;
                    predict::predict_inter(&r[0], x0 + bx, y0 + by, 4, 4, mb.mvs[b], filters, px, pos, stride);
                }
            }
        } else {
            let pos = y0 * stride + x0;
            predict::predict_inter(&r[0], x0, y0, 16, 16, mb.mv, filters, px, pos, stride);
        }
        for b in 0..16 {
            let p = (y0 + (b >> 2) * 4) * stride + x0 + (b & 3) * 4;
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
                let pos = (cy0 + by) * stride + cx0 + bx;
                predict::predict_inter(&r[plane], cx0 + bx, cy0 + by, 4, 4, cmv[j], filters, px, pos, stride);
            }
        } else {
            let pos = cy0 * stride + cx0;
            predict::predict_inter(&r[plane], cx0, cy0, 8, 8, cmv[0], filters, px, pos, stride);
        }
        let first = if plane == 1 { 16 } else { 20 };
        for j in 0..4 {
            let p = (cy0 + (j >> 1) * 4) * stride + cx0 + (j & 1) * 4;
            add_residual(&coeffs[first + j], nz, first + j, px, p, stride);
        }
    }
}

fn filter_row(planes: &mut [&mut [u8]; 3], strides: &[usize; 3], mb_y: usize, filters: &[MbFilter], simple: bool) {
    for (mb_x, f) in filters.iter().enumerate() {
        if f.level == 0 {
            continue;
        }
        if simple {
            loopfilter::filter_mb_simple(planes[0], strides[0], mb_x, mb_y, f);
        } else {
            loopfilter::filter_mb_normal(planes[0], strides[0], mb_x, mb_y, 16, f);
            loopfilter::filter_mb_normal(planes[1], strides[1], mb_x, mb_y, 8, f);
            loopfilter::filter_mb_normal(planes[2], strides[2], mb_x, mb_y, 8, f);
        }
    }
}
