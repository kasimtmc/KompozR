//! KompozR's VP9 decoder, written from the VP9 Bitstream & Decoding Process Specification (v0.6): profiles 0 to
//! 3 (8, 10 and 12 bits; 4:2:0, 4:2:2, 4:4:0 and 4:4:4), every intra and inter tool, scaled references,
//! segmentation, the loop filter, tiles, superframes, show_existing_frame and frame size changes. Tile columns
//! are decoded on separate threads (with threads to spare, their superblock rows reconstructed on several threads
//! at once, libvpx's row multithreading), and the loop filter runs on threads as a wavefront of superblock rows
//! behind the decoding. Frame-parallel decoding (the default from two threads, [`fp`]) also overlaps frames, as
//! libvpx's frame workers do.

mod fp;
mod header;
mod idct;
mod lf;
mod mc;
mod probs;
mod recon;
mod tables;
mod tile;

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use header::*;
use probs::{Counts, FrameContext};
use recon::Stripe;
use tables::{AC_QLOOKUP, DC_QLOOKUP};
use tile::{FrameInfo, MiInfo, PrevMv, RefView, TileCtx};

use crate::frame::{FramePool, Pixel, Samples};
use crate::wavefront::{AbortOnDrop, FailOnUnwind, Halo, Pipe};
use crate::workers::Workers;
use crate::{ColorSpace, Error, Frame, Result};

/// A decoded frame kept in one of the eight reference slots.
#[derive(Clone)]
struct RefSlot {
    data: SlotData,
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

/// A reference slot's samples: the frame's buffer, or (frame-parallel decoding) the bands of a frame still
/// decoded (its place in decoding order, and its bands).
#[derive(Clone)]
enum SlotData {
    Done(Arc<Samples>),
    Flying(u64, fp::AnyBands),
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
    /// The size, bit depth and subsampling of each reference slot's frame (known once its header is read).
    ref_meta: [Option<RefMeta>; 8],
    /// Frame-parallel decoding: a frame is reconstructed while the next one is parsed and reconstructed.
    frame_parallel: bool,
    /// Frame-parallel decoding's threads (started with its first frame), the frames they decode (oldest first),
    /// the last frame's place in decoding order, and frames done and not handed out yet.
    engine: Option<fp::Engine>,
    /// Plain decoding's threads, kept from frame to frame.
    workers: Workers,
    flying: VecDeque<Flying>,
    seq: u64,
    /// The frames done and not handed out yet, each with its packet's tag.
    ready: VecDeque<(Frame, i64)>,
}

/// A frame frame-parallel decoding decodes: the work, its reference slot (once done), whether it is shown, and
/// what the slots it refreshes held before (put back if it fails).
struct Flying {
    job: Arc<dyn fp::Job>,
    slot: RefSlot,
    show: bool,
    /// The tag of the packet it came in.
    tag: i64,
    replaced: [Option<Option<RefSlot>>; 8],
}

/// How many frames frame-parallel decoding on `threads` threads decodes at once, and so how many it holds back,
/// one fewer: two (a frame reconstructed while the one before still is), three from six threads (where two leave
/// threads waiting: 5 to 10% faster at eight, measured on a phone and a PC, and no faster below).
fn flying(threads: usize) -> usize {
    if threads >= 6 { 3 } else { 2 }
}

/// A reference frame's width, height, bit depth and subsampling.
type RefMeta = (u32, u32, u8, bool, bool);

impl Default for Vp9Decoder {
    fn default() -> Self {
        Vp9Decoder::new()
    }
}

impl Vp9Decoder {
    /// A decoder using as many threads as the machine has cores (at most 8; [`kompoz_cpus::all_cores`], slow ones
    /// included), decoding frame-parallel if that is two or more ([`Vp9Decoder::with_threads_auto`]). Frame-parallel
    /// threads take the oldest frame's work as it comes rather than waiting for each other, so a slow core still
    /// helps: on an 8-core phone with 6 fast cores it decoded 1080p at 112 frames a second on 4 threads and 127 on 8.
    /// (VP8's [`Vp8Decoder::new`](crate::Vp8Decoder::new), whose threads wait for each other, counts fast cores
    /// only.)
    pub fn new() -> Vp9Decoder {
        // (the web: the worker pool's threads where the page is cross-origin isolated, else one)
        #[cfg(not(target_family = "wasm"))]
        let threads = kompoz_cpus::all_cores().min(8);
        #[cfg(target_family = "wasm")]
        let threads = kompoz_thread::available_parallelism().map_or(1, |n| n.get()).min(8);
        Vp9Decoder::with_threads_auto(threads)
    }

    /// A decoder using at most `threads` threads the way that decodes fastest: frame-parallel
    /// ([`Vp9Decoder::with_frame_parallel`]) with two threads or more, else on the caller's thread. On an 8-core
    /// phone frame-parallel decoding was two to four times as fast as [`Vp9Decoder::with_threads`] at every
    /// thread count from two, 1080p and 4K (threads started for each frame, as plain decoding starts them, run
    /// on slow cores there); on a 16-thread PC it was as fast or faster, but for 4K in one tile column on two to
    /// four threads (a few percent slower). It holds frames back, so a player using it pairs frames with packets by
    /// their tags ([`Vp9Decoder::decode_tagged`]) and flushes at the end of the stream
    /// ([`Vp9Decoder::flush_tagged`]); [`Vp9Decoder::is_frame_parallel`] says whether it does.
    pub fn with_threads_auto(threads: usize) -> Vp9Decoder {
        Vp9Decoder::with_frame_parallel(threads)
    }

    /// A decoder using at most `threads` threads (1: all on the caller's thread). A frame's tile columns are
    /// decoded on up to that many threads, superblock row by row; the threads left over filter the rows already
    /// decoded (several rows at once, each behind the one above), and the decoding threads join them when done.
    /// With more threads than tile columns, the tile columns' threads only parse, and every thread reconstructs
    /// superblock rows (several at once) and filters.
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
            ref_meta: [None; 8],
            frame_parallel: false,
            engine: None,
            workers: Workers::default(),
            flying: VecDeque::new(),
            seq: 0,
            ready: VecDeque::new(),
        }
    }

    /// A decoder using at most `threads` threads that decodes frames in parallel, as libvpx's frame-parallel
    /// mode does: a frame's superblock rows are reconstructed and filtered while the frames before it still are
    /// (each prediction waiting for the rows of its reference it reads) and the next frame is parsed, on threads
    /// the decoder keeps. This holds frames back: [`Vp9Decoder::decode`] returns a frame an earlier packet showed,
    /// and [`Vp9Decoder::flush`] the ones still held at the end ([`Vp9Decoder::decode_tagged`] says which packet
    /// showed each). The frames are the same, bit for bit, in the same order. One thread (or fewer than two)
    /// decodes as [`Vp9Decoder::with_threads`] does, without the delay.
    pub fn with_frame_parallel(threads: usize) -> Vp9Decoder {
        Vp9Decoder { frame_parallel: threads > 1, ..Vp9Decoder::with_threads(threads) }
    }

    /// Whether it decodes frame-parallel (and so holds frames back).
    pub fn is_frame_parallel(&self) -> bool {
        self.frame_parallel
    }

    /// Forgets every reference: the next frame must be a key frame (after a seek).
    pub fn reset(&mut self) {
        let (threads, frame_parallel) = (self.threads, self.frame_parallel);
        let engine = self.engine.take();
        if let Some(e) = &engine {
            e.cancel_all();
        }
        let workers = std::mem::take(&mut self.workers);
        *self = Vp9Decoder { frame_parallel, engine, workers, ..Vp9Decoder::with_threads(threads) };
    }

    /// The frames held back, one a call (`None` once there are none): only frame-parallel decoding holds any
    /// ([`Vp9Decoder::with_frame_parallel`]); call it until `None` at the end of the stream.
    pub fn flush(&mut self) -> Option<Frame> {
        self.flush_tagged().map(|f| f.0)
    }

    /// [`Vp9Decoder::flush`], each frame with the tag of the packet that showed it
    /// ([`Vp9Decoder::decode_tagged`]).
    pub fn flush_tagged(&mut self) -> Option<(Frame, i64)> {
        while self.ready.is_empty() && !self.flying.is_empty() {
            // An error here leaves the frame undecoded, as decoding it would have.
            let _ = self.complete();
        }
        self.ready.pop_front()
    }

    /// Decodes one compressed frame (or superframe); returns the frame to show, if it shows one. As libvpx does,
    /// a superframe shows its last frame only (its others are hidden alt-ref frames). An empty packet (a frame the
    /// encoder dropped) shows the last frame again, marked [`Frame::repeated`].
    /// Decoding frame-parallel ([`Vp9Decoder::with_frame_parallel`]), it returns the frame the previous packet
    /// showed (an error is this packet's).
    pub fn decode(&mut self, data: &[u8]) -> Result<Option<Frame>> {
        Ok(self.decode_tagged(data, 0)?.map(|f| f.0))
    }

    /// [`Vp9Decoder::decode`] of a packet tagged `tag` (its presentation time, say): the frame it returns comes
    /// with the tag of the packet that showed it (frame-parallel decoding returns frames earlier packets showed).
    pub fn decode_tagged(&mut self, data: &[u8], tag: i64) -> Result<Option<(Frame, i64)>> {
        if self.frame_parallel {
            return self.decode_parallel(data, tag);
        }
        if data.is_empty() {
            return Ok(self.last_shown.clone().map(|f| (Frame { repeated: true, keyframe: false, ..f }, tag)));
        }
        let mut shown = None;
        for frame in superframe(data)? {
            shown = self.decode_frame(frame)?;
        }
        if shown.is_some() {
            self.last_shown.clone_from(&shown);
        }
        Ok(shown.map(|f| (f, tag)))
    }

    /// Frame-parallel decoding's [`Vp9Decoder::decode`]: the packet's frames each parsed and handed to the
    /// engine's threads, which reconstruct it while the frame before it still is; returns the oldest frame done.
    fn decode_parallel(&mut self, data: &[u8], tag: i64) -> Result<Option<(Frame, i64)>> {
        if data.is_empty() {
            self.drain()?;
            if let Some(f) = &self.last_shown {
                self.ready.push_back((Frame { repeated: true, keyframe: false, ..f.clone() }, tag));
            }
            return Ok(self.ready.pop_front());
        }
        let frames = superframe(data)?;
        let n = frames.len();
        for (i, frame) in frames.into_iter().enumerate() {
            match self.begin(frame)? {
                Begin::Existing(slot) => {
                    // The slot may be a frame still decoded; the frames before come out first.
                    self.drain()?;
                    let f = slot_frame(self.refs[slot].as_ref().ok_or(Error::MissingReference)?)?;
                    if i == n - 1 {
                        self.last_shown = Some(f.clone());
                        self.ready.push_back((f, tag));
                    }
                }
                Begin::Frame(st) => {
                    while self.flying.len() >= flying(self.threads) {
                        self.complete()?;
                    }
                    let show = st.h.show_frame && i == n - 1;
                    let at = st.tiles_start;
                    self.submit(st, &frame[at..], show, tag)?;
                }
            }
        }
        while self.flying.len() >= flying(self.threads) {
            self.complete()?;
        }
        Ok(self.ready.pop_front())
    }

    /// Frame-parallel decoding: parses frame `st` (its tiles `tiles`) and hands it to the engine; the reference
    /// slots it refreshes hold it from now on (its bands, until it is done).
    fn submit(&mut self, mut st: Box<FrameStart>, tiles: &[u8], show: bool, tag: i64) -> Result<()> {
        let (rows, counts, mi) = parse_frame(&st, tiles, &self.prev_seg_ids, &self.prev_mvs)?;
        self.end_parse(&mut st, &counts, &mi);
        let threads = self.threads;
        let engine = self.engine.get_or_insert_with(|| fp::Engine::new(threads));
        self.seq += 1;
        let seq = self.seq;
        let h = &st.h;
        let refs: [Option<(SlotData, u32, u32)>; 3] = std::array::from_fn(|i| {
            if h.frame_is_intra() {
                return None;
            }
            let r = self.refs[h.ref_frame_idx[i]].as_ref()?;
            Some((r.data.clone(), r.width, r.height))
        });
        let refresh = h.refresh_frame_flags;
        let spare = engine.shared.spare.clone();
        let (job, slot): (Arc<dyn fp::Job>, RefSlot) = if st.h.bit_depth == 8 {
            let f = Arc::new(fp::Flight::<u8>::new(seq, st, mi, rows, fp_refs(refs), &mut self.pool, &spare));
            let slot = slot_of(f.header(), SlotData::Flying(seq, fp::FpPixel::any(f.bands.clone())));
            (f, slot)
        } else {
            let f = Arc::new(fp::Flight::<u16>::new(seq, st, mi, rows, fp_refs(refs), &mut self.pool, &spare));
            let slot = slot_of(f.header(), SlotData::Flying(seq, fp::FpPixel::any(f.bands.clone())));
            (f, slot)
        };
        engine.push(job.clone());
        let mut replaced: [Option<Option<RefSlot>>; 8] = Default::default();
        for (i, r) in replaced.iter_mut().enumerate() {
            if refresh & (1 << i) != 0 {
                *r = Some(self.refs[i].replace(slot.clone()));
            }
        }
        self.flying.push_back(Flying { job, slot, show, tag, replaced });
        Ok(())
    }

    /// Frame-parallel decoding: waits for the oldest frame being decoded (helping), and puts it in the reference
    /// slots it refreshes (or, if it failed, what they held before) and out if shown.
    fn complete(&mut self) -> Result<()> {
        let Some(f) = self.flying.pop_front() else { return Ok(()) };
        let engine = self.engine.as_ref().expect("frame-parallel decoding's threads");
        engine.finish(&f.job);
        let seq = f.job.seq();
        match f.job.output() {
            Some(samples) => {
                self.pool.give(&samples);
                let done = RefSlot { data: SlotData::Done(samples), ..f.slot };
                self.resolve(seq, |_| Some(done.clone()));
                if f.show {
                    let frame = slot_frame(&done)?;
                    self.last_shown = Some(frame.clone());
                    self.ready.push_back((frame, f.tag));
                }
                Ok(())
            }
            None => {
                let replaced = f.replaced;
                self.resolve(seq, |i| replaced[i].clone().flatten());
                Err(Error::Invalid("VP9 reconstruction"))
            }
        }
    }

    /// Frame `seq` is done (or failed): the slots holding it (and those the frames after it put back if they
    /// fail) hold `value(slot)` instead.
    fn resolve(&mut self, seq: u64, value: impl Fn(usize) -> Option<RefSlot>) {
        let is = |s: &Option<RefSlot>| matches!(s, Some(RefSlot { data: SlotData::Flying(q, _), .. }) if *q == seq);
        for i in 0..8 {
            if is(&self.refs[i]) {
                self.refs[i] = value(i);
            }
            for f in &mut self.flying {
                if let Some(r) = &mut f.replaced[i]
                    && is(r)
                {
                    *r = value(i);
                }
            }
        }
    }

    /// Frame-parallel decoding: waits for every frame being decoded (the first error, if any, once all are done).
    fn drain(&mut self) -> Result<()> {
        let mut r = Ok(());
        while !self.flying.is_empty() {
            let c = self.complete();
            if r.is_ok() {
                r = c;
            }
        }
        r
    }

    /// Reads a frame's headers and sets up what its decoding reads (section 6.1 to 6.3): the frame to decode, or
    /// the reference a header-only frame shows.
    fn begin(&mut self, data: &[u8]) -> Result<Begin> {
        let mut sign_bias = self.sign_bias;
        let mut lf = self.lf.clone();
        let mut seg = self.seg.clone();
        let mut h = read_uncompressed(
            data,
            HeaderState {
                ref_sizes: &self.ref_meta,
                sign_bias: &mut sign_bias,
                lf: &mut lf,
                seg: &mut seg,
                last: &self.last,
            },
        )?;
        if h.show_existing_frame {
            return Ok(Begin::Existing(h.frame_to_show));
        }
        if !h.frame_is_intra() && self.ref_meta.iter().all(|r| r.is_none()) {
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
        // Whether each reference can be predicted from (there, and of this frame's sample type).
        let has_ref = std::array::from_fn(|i| {
            !h.frame_is_intra() && self.ref_meta[h.ref_frame_idx[i]].is_some_and(|r| (r.2 == 8) == (h.bit_depth == 8))
        });
        Ok(Begin::Frame(Box::new(FrameStart { h, fc, seg, lf, sign_bias, use_prev_mvs, has_ref, tiles_start })))
    }

    /// After a frame's parsing: the probability adaptation (refresh_probs) and the state the next frame's parsing
    /// sees (`mi`: the frame's mode info).
    fn end_parse(&mut self, st: &mut FrameStart, counts: &Counts, mi: &[MiInfo]) {
        let h = &st.h;
        if !h.error_resilient_mode && !h.frame_parallel_decoding_mode {
            let saved = &self.contexts[h.frame_context_idx];
            let fc = &st.fc;
            let mut nf = saved.clone();
            nf.tx8 = fc.tx8;
            nf.tx16 = fc.tx16;
            nf.tx32 = fc.tx32;
            nf.skip = fc.skip;
            probs::adapt_coef_probs(&mut nf, counts, h.frame_is_intra(), self.last_frame_type == KEY_FRAME);
            if !h.frame_is_intra() {
                nf.tx8 = saved.tx8;
                nf.tx16 = saved.tx16;
                nf.tx32 = saved.tx32;
                nf.skip = saved.skip;
                probs::adapt_noncoef_probs(
                    &mut nf,
                    counts,
                    h.interp_filter == SWITCHABLE,
                    h.tx_mode == TX_MODE_SELECT,
                    h.allow_high_precision_mv,
                );
            }
            st.fc = nf;
        }
        if h.refresh_frame_context {
            self.contexts[h.frame_context_idx] = st.fc.clone();
        }
        if st.seg.enabled && st.seg.update_map {
            for (p, m) in self.prev_seg_ids.iter_mut().zip(mi) {
                *p = m.segment_id;
            }
        }
        self.prev_mvs.clear();
        self.prev_mvs.extend(mi.iter().map(|m| PrevMv { ref_frame: m.ref_frame, mv: [m.mv[0][3], m.mv[1][3]] }));
        self.last_size = Some((h.width, h.height));
        self.last_show_frame = h.show_frame;
        self.last_frame_type = h.frame_type;
        self.sign_bias = st.sign_bias;
        self.lf = st.lf.clone();
        self.seg = st.seg.clone();
        for i in 0..8 {
            if h.refresh_frame_flags & (1 << i) != 0 {
                self.ref_meta[i] = Some((h.width, h.height, h.bit_depth, h.subsampling_x, h.subsampling_y));
            }
        }
        self.last = h.clone();
    }

    /// After a frame's reconstruction: the reference slots it refreshes; the frame, if it is shown.
    fn end_recon(&mut self, h: &FrameHeader, data: Arc<Samples>) -> Option<Frame> {
        self.pool.give(&data);
        let slot = slot_of(h, SlotData::Done(data));
        for i in 0..8 {
            if h.refresh_frame_flags & (1 << i) != 0 {
                self.refs[i] = Some(slot.clone());
            }
        }
        h.show_frame.then(|| slot_frame(&slot).expect("a frame decoded"))
    }

    fn decode_frame(&mut self, data: &[u8]) -> Result<Option<Frame>> {
        let mut st = match self.begin(data)? {
            Begin::Existing(i) => return Ok(Some(slot_frame(self.refs[i].as_ref().ok_or(Error::MissingReference)?)?)),
            Begin::Frame(st) => st,
        };
        let tiles = &data[st.tiles_start..];
        let (data_arc, counts) = if st.h.bit_depth == 8 {
            self.decode_tiles::<u8>(&st, tiles)?
        } else {
            self.decode_tiles::<u16>(&st, tiles)?
        };
        let mi = std::mem::take(&mut self.mi);
        self.end_parse(&mut st, &counts, &mi);
        self.mi = mi;
        Ok(self.end_recon(&st.h, data_arc))
    }

    fn decode_tiles<T: Pixel>(&mut self, st: &FrameStart, data: &[u8]) -> Result<(Arc<Samples>, Box<Counts>)> {
        let h = &st.h;
        let l = Layout::of(h);
        let (mi_rows, mi_cols, sb_rows, sb_cols, ssx, ssy) = (l.mi_rows, l.mi_cols, l.sb_rows, l.sb_cols, l.ssx, l.ssy);
        let mut buf = self.pool.take::<T>(sb_cols * 64, sb_rows * 64, (ssx as u32, ssy as u32));
        let bd = h.bit_depth;
        let tile_data = tile_data(h, &l, data)?;
        let tile_cols = l.col_starts.len() - 1;
        let info = FrameInfo {
            h,
            fc: &st.fc,
            seg: &st.seg,
            mi_rows,
            mi_cols,
            ssx,
            ssy,
            bd,
            sign_bias: st.sign_bias,
            prev_seg_ids: &self.prev_seg_ids,
            prev_mvs: if st.use_prev_mvs { Some(&self.prev_mvs) } else { None },
            refs: ref_views(h, &self.refs),
            has_ref: st.has_ref,
            dq: dequant(h, &st.seg),
        };

        let frame = Arc::get_mut(&mut buf).expect("a pool buffer is unique");
        let planes = T::planes_mut(frame).expect("a buffer of the frame's sample type");
        let strides = planes.stride;
        let mut counts = Box::<Counts>::default();
        let lff = lf_frame(h, &st.lf, &st.seg);
        // Each superblock row's last rows, for the next row's filter (all rows but the last).
        let halos: Vec<Halo<T>> =
            lff.as_ref().map_or_else(Vec::new, |f| (0..sb_rows - 1).map(|_| lf::new_halo(f)).collect());
        let tile_of = l.tile_of();
        {
            let (heights, widths) = (planes.height, planes.width);
            let stripes = plane_stripes(&l, planes.planes_mut(), &strides, &heights, &widths);
            let mut above = AboveCtx::new(&l);
            let mut ctxs = tile_ctxs(&l, &mut above, stripes, &mut self.mi);
            let pipe = Pipe::new(sb_rows, tile_cols);
            // Row multithreading where there are more threads than tile columns: each tile column's thread only
            // parses, and every thread reconstructs (and filters) superblock rows as they get parsed.
            let row_mt = self.threads > tile_cols && sb_rows > 1;
            let mt = row_mt.then(|| RowMt::new(&mut ctxs, sb_rows, ssx, ssy));
            let job = &Rows {
                mt: mt.as_ref(),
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
            let results: Vec<Result<()>> = if row_mt {
                self.workers.scope(|s| {
                    let parsing: Vec<_> = ctxs
                        .iter_mut()
                        .zip(&tile_data)
                        .enumerate()
                        .map(|(t, (c, d))| {
                            s.spawn(move || {
                                let r = job.parse(t, c, d);
                                let w = job.work();
                                r.and(w)
                            })
                        })
                        .collect();
                    let working: Vec<_> = (tile_cols..self.threads).map(|_| s.spawn(move || job.work())).collect();
                    parsing
                        .into_iter()
                        .chain(working)
                        .map(|h| h.join().unwrap_or(Err(Error::Invalid("VP9 tile thread"))))
                        .collect()
                })
            } else if self.threads <= 1 {
                let r = job.decode(&mut ctxs, &tile_data, 0, true);
                job.filter_rows(false);
                vec![r]
            } else {
                let per = tile_cols.div_ceil(threads);
                let decoders = tile_cols.div_ceil(per);
                let filterers = if lff.is_some() { self.threads - decoders } else { 0 };
                self.workers.scope(|s| {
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
                lf::write_back(halo, f, k, &mut planes, &strides);
            }
        }
        Ok((buf, counts))
    }
}

/// Parses frame `st` (its tiles `data`) on the caller's thread (frame-parallel decoding's threads meanwhile
/// reconstruct the frames before it; parsing threads started for each frame would cost more than they give, and
/// far more where a new thread starts on a slow core, as Android's scheduler starts them): its rows (row `k` of
/// tile column `t` at `k * tile_cols + t`), symbol counts and mode info.
fn parse_frame(
    st: &FrameStart,
    data: &[u8],
    prev_seg_ids: &[u8],
    prev_mvs: &[PrevMv],
) -> Result<(Vec<tile::Parsed>, Box<Counts>, Vec<MiInfo>)> {
    let h = &st.h;
    let l = Layout::of(h);
    let tiles = tile_data(h, &l, data)?;
    let info = FrameInfo::<u8> {
        h,
        fc: &st.fc,
        seg: &st.seg,
        mi_rows: l.mi_rows,
        mi_cols: l.mi_cols,
        ssx: l.ssx,
        ssy: l.ssy,
        bd: h.bit_depth,
        sign_bias: st.sign_bias,
        prev_seg_ids,
        prev_mvs: if st.use_prev_mvs { Some(prev_mvs) } else { None },
        refs: [None, None, None],
        has_ref: st.has_ref,
        dq: dequant(h, &st.seg),
    };
    let mut mi = vec![MiInfo::default(); l.mi_rows * l.mi_cols];
    let tile_cols = l.col_starts.len() - 1;
    let mut counts = Box::<Counts>::default();
    let mut rows: Vec<tile::Parsed> = Vec::with_capacity(l.sb_rows * tile_cols);
    {
        let mut above = AboveCtx::new(&l);
        let empty = (0..tile_cols).map(|_| std::array::from_fn(|_| Stripe { rows: Vec::new(), x0: 0 })).collect();
        let mut ctxs: Vec<TileCtx<u8>> = tile_ctxs(&l, &mut above, empty, &mut mi);
        let mut readers: Vec<tile::TileRows> = tiles.iter().map(|d| tile::TileRows::new(d)).collect();
        for c in &mut ctxs {
            c.rc = None;
        }
        for k in 0..l.sb_rows {
            for (c, r) in ctxs.iter_mut().zip(&mut readers) {
                tile::decode_sb_row(&info, c, r, k * 8)?;
                rows.push(std::mem::take(&mut c.parsed));
            }
        }
        for c in &ctxs {
            counts.merge(&c.counts);
        }
    }
    Ok((rows, counts, mi))
}

/// A frame's references as frame-parallel decoding reads them.
fn fp_refs<T: fp::FpPixel>(refs: [Option<(SlotData, u32, u32)>; 3]) -> [Option<fp::RefSrc<T>>; 3] {
    refs.map(|r| {
        let (data, width, height) = r?;
        Some(match data {
            SlotData::Done(s) => fp::RefSrc { samples: Some(s), bands: None, width, height },
            SlotData::Flying(_, b) => fp::RefSrc { samples: None, bands: Some(T::of(&b)?.clone()), width, height },
        })
    })
}

/// What a frame's header gave, for its decoding.
struct FrameStart {
    h: FrameHeader,
    fc: FrameContext,
    seg: Segmentation,
    lf: LoopFilterParams,
    sign_bias: [bool; 4],
    use_prev_mvs: bool,
    has_ref: [bool; 3],
    /// Where the tiles start in the frame's data.
    tiles_start: usize,
}

enum Begin {
    Frame(Box<FrameStart>),
    /// A header-only frame: shows reference slot `i`.
    Existing(usize),
}

/// A frame's sizes in blocks, subsampling and tile columns.
struct Layout {
    mi_rows: usize,
    mi_cols: usize,
    sb_rows: usize,
    sb_cols: usize,
    ssx: usize,
    ssy: usize,
    /// Each tile column's first mode-info column, then the end.
    col_starts: Vec<usize>,
}

impl Layout {
    fn of(h: &FrameHeader) -> Layout {
        let mi_cols = h.width.div_ceil(8) as usize;
        let mi_rows = h.height.div_ceil(8) as usize;
        let tile_cols = 1usize << h.tile_cols_log2;
        Layout {
            mi_rows,
            mi_cols,
            sb_rows: mi_rows.div_ceil(8),
            sb_cols: mi_cols.div_ceil(8),
            ssx: h.subsampling_x as usize,
            ssy: h.subsampling_y as usize,
            col_starts: (0..=tile_cols).map(|i| tile_offset(i, mi_cols, h.tile_cols_log2)).collect(),
        }
    }

    /// The tile column of each superblock column.
    fn tile_of(&self) -> Vec<usize> {
        (0..self.sb_cols).map(|c| self.col_starts.partition_point(|&s| s <= c * 8) - 1).collect()
    }
}

/// Tile `i`'s first mode-info row (column) of `mis` in `1 << log2` tiles.
fn tile_offset(i: usize, mis: usize, log2: u32) -> usize {
    let sbs = mis.div_ceil(8);
    (((i * sbs) >> log2) << 3).min(mis)
}

/// Each tile column's tiles: their data, and first and end mode-info rows.
#[allow(clippy::type_complexity)]
fn tile_data<'d>(h: &FrameHeader, l: &Layout, data: &'d [u8]) -> Result<Vec<Vec<(&'d [u8], usize, usize)>>> {
    let tile_cols = 1usize << h.tile_cols_log2;
    let tile_rows = 1usize << h.tile_rows_log2;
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
            let rows = |i| tile_offset(i, l.mi_rows, h.tile_rows_log2);
            td.push((d, rows(tr), rows(tr + 1)));
        }
    }
    Ok(tile_data)
}

/// The references, as frame `h`'s prediction sees them.
fn ref_views<'r, T: Pixel>(h: &FrameHeader, refs: &'r [Option<RefSlot>; 8]) -> [Option<RefView<'r, T>>; 3] {
    std::array::from_fn(|i| {
        if h.frame_is_intra() {
            return None;
        }
        let slot = refs[h.ref_frame_idx[i]].as_ref()?;
        let SlotData::Done(data) = &slot.data else { return None };
        let planes = T::planes(data)?;
        Some(ref_view(h, slot.width, slot.height, |p, last_x, last_y| mc::RefPlane {
            data: planes.plane(p),
            stride: planes.stride[p],
            last_x,
            last_y,
            bands: None,
        }))
    })
}

/// A reference of `width` x `height` as frame `h`'s prediction sees it, its planes from `plane(plane, last
/// column, last row)`.
fn ref_view<'r, T>(
    h: &FrameHeader,
    width: u32,
    height: u32,
    plane: impl Fn(usize, i32, i32) -> mc::RefPlane<'r, T>,
) -> RefView<'r, T> {
    let (ssx, ssy) = (h.subsampling_x as i32, h.subsampling_y as i32);
    let ok = scalable(h.width, h.height, width, height);
    let x_scale = if ok { ((width << 14) / h.width) as i32 } else { -1 };
    let y_scale = if ok { ((height << 14) / h.height) as i32 } else { -1 };
    let planes = std::array::from_fn(|p| {
        let (sx, sy) = if p > 0 { (ssx, ssy) } else { (0, 0) };
        plane(p, ((width as i32 + sx) >> sx) - 1, ((height as i32 + sy) >> sy) - 1)
    });
    RefView { planes, x_scale, y_scale, x_step: (16 * x_scale) >> 14, y_step: (16 * y_scale) >> 14 }
}

/// Dequantization factors per segment.
fn dequant(h: &FrameHeader, seg: &Segmentation) -> [[[i32; 2]; 2]; 8] {
    let mut dq = [[[0i32; 2]; 2]; 8];
    let qi = ((h.bit_depth - 8) >> 1) as usize;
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
    dq
}

/// The loop filter's frame-wide parameters (None: not filtered).
fn lf_frame(h: &FrameHeader, lfp: &LoopFilterParams, seg: &Segmentation) -> Option<lf::LfFrame> {
    let l = Layout::of(h);
    (lfp.level > 0).then(|| lf::LfFrame {
        mi_rows: l.mi_rows,
        mi_cols: l.mi_cols,
        lvl: lf::level_lookup(lfp, seg),
        limits: lf::Limits::table(lfp.sharpness, h.bit_depth),
        bd: h.bit_depth,
        ssx: l.ssx,
        ssy: l.ssy,
        nsync: lf::sync_range(h.width),
    })
}

/// Each tile column's columns of a frame's planes, every row.
fn plane_stripes<'a, T>(
    l: &Layout,
    planes: [&'a mut [T]; 3],
    strides: &[usize; 3],
    heights: &[usize; 3],
    widths: &[usize; 3],
) -> Vec<[Stripe<'a, T>; 3]> {
    let mut per_plane = planes.into_iter().enumerate().map(|(p, data)| {
        let sx = if p > 0 { l.ssx } else { 0 };
        split_rows(data, strides[p], heights[p], &l.bounds(sx, 8, widths[p]))
    });
    let (s0, s1, s2) = (per_plane.next().unwrap(), per_plane.next().unwrap(), per_plane.next().unwrap());
    s0.into_iter().zip(s1).zip(s2).map(|((a, b), c)| [a, b, c]).collect()
}

impl Layout {
    /// The tile columns' bounds in units of `unit >> shift` per mode-info column (the last one `end`).
    fn bounds(&self, shift: usize, unit: usize, end: usize) -> Vec<usize> {
        let mut v: Vec<usize> = self.col_starts.iter().map(|&c| (c * unit) >> shift).collect();
        *v.last_mut().unwrap() = end;
        v
    }

    /// Each plane's width in samples (whole superblocks).
    fn widths(&self) -> [usize; 3] {
        let w = self.sb_cols * 64;
        [w, w >> self.ssx, w >> self.ssx]
    }
}

/// The above contexts of a frame's parsing (nonzero flags per plane, partition, segment prediction).
struct AboveCtx {
    nz: [Vec<u8>; 3],
    part: Vec<u8>,
    seg: Vec<u8>,
}

impl AboveCtx {
    fn new(l: &Layout) -> AboveCtx {
        let w = l.widths();
        AboveCtx {
            nz: std::array::from_fn(|p| vec![0u8; w[p] / 4 + 16]),
            part: vec![0u8; l.sb_cols * 8],
            seg: vec![0u8; l.sb_cols * 8],
        }
    }
}

/// Each tile column's decoding state: its samples (`stripes`), mode info and above contexts.
fn tile_ctxs<'a, T: Pixel>(
    l: &Layout,
    above: &'a mut AboveCtx,
    stripes: Vec<[Stripe<'a, T>; 3]>,
    mi: &'a mut [MiInfo],
) -> Vec<TileCtx<'a, T>> {
    let mi_stripes = split_rows(mi, l.mi_cols, l.mi_rows, &l.bounds(0, 1, l.mi_cols));
    let nz_bounds = |p: usize, len: usize| l.bounds(if p > 0 { l.ssx } else { 0 }, 2, len);
    let nzb: [Vec<usize>; 3] = std::array::from_fn(|p| nz_bounds(p, 0));
    let mut nz = above.nz.iter_mut().enumerate().map(|(p, v)| {
        let len = v.len();
        split_slice(v, &nz_bounds(p, len))
    });
    let (n0, n1, n2) = (nz.next().unwrap(), nz.next().unwrap(), nz.next().unwrap());
    let ap = split_slice(&mut above.part, &l.bounds(0, 1, l.sb_cols * 8));
    let asg = split_slice(&mut above.seg, &l.bounds(0, 1, l.sb_cols * 8));
    let iter = stripes.into_iter().zip(mi_stripes).zip(n0).zip(n1).zip(n2).zip(ap).zip(asg);
    iter.enumerate()
        .map(|(i, ((((((planes, m), z0), z1), z2), pp), sp))| {
            TileCtx::new(
                planes,
                m,
                [z0, z1, z2],
                [nzb[0][i], nzb[1][i], nzb[2][i]],
                pp,
                sp,
                l.col_starts[i],
                l.col_starts[i + 1],
            )
        })
        .collect()
}

/// A frame's decoding and loop filtering, superblock row by row, on one or more threads.
struct Rows<'r, 'a, 'f, T> {
    mt: Option<&'r RowMt<'a, T>>,
    info: &'r FrameInfo<'f, T>,
    pipe: &'r Pipe<lf::BandPiece<'a, T>>,
    lff: Option<&'r lf::LfFrame>,
    halos: &'r [Halo<T>],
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

    /// Row multithreading: parses tile column `t` (`c`, its tiles `d`) superblock row by superblock row, each
    /// row's blocks left for [`Rows::work`] to reconstruct.
    fn parse(&self, t: usize, c: &mut TileCtx<'a, T>, d: &[(&[u8], usize, usize)]) -> Result<()> {
        let mt = self.mt.expect("row multithreading");
        let _fail = mt.fail_on_unwind(self.pipe);
        let mut rows = tile::TileRows::new(d);
        for k in 0..self.sb_rows {
            if mt.failed() {
                return Ok(());
            }
            if let Err(e) = tile::decode_sb_row(self.info, c, &mut rows, k * 8) {
                mt.fail(self.pipe);
                return Err(e);
            }
            let parsed = std::mem::take(&mut c.parsed);
            let mut s = mt.lock();
            s.slot(k, t).parsed = Some(parsed);
            // The row above's mode info is no longer read (motion vector candidates reach three rows up at
            // most, within the superblock row above).
            if k > 0 {
                s.slot(k - 1, t).mi = Some(c.mi.take_rows((k - 1) * 8..k * 8).into_iter().map(|r| &*r).collect());
                self.try_give(&mut s, k - 1, t);
            }
            if k == self.sb_rows - 1 {
                s.slot(k, t).mi =
                    Some(c.mi.take_rows(k * 8..(k * 8 + 8).min(self.mi_rows)).into_iter().map(|r| &*r).collect());
                self.try_give(&mut s, k, t);
            }
            mt.event(s);
        }
        Ok(())
    }

    /// Row multithreading: reconstructs superblock rows (in order, each tile column's) as they get parsed, and
    /// filters rows while it waits; once every row is taken, filters the rest.
    fn work(&self) -> Result<()> {
        let mt = self.mt.expect("row multithreading");
        let _fail = mt.fail_on_unwind(self.pipe);
        loop {
            let mut s = mt.lock();
            let j = s.next;
            if j == s.slots.len() {
                break;
            }
            s.next += 1;
            let (k, t) = (j / mt.tile_cols, j % mt.tile_cols);
            // The row below waits for this row's last samples; it stops waiting however this ends.
            let _line = AbortOnDrop(mt.lines.get(k).map(|l| &l[t]));
            let (parsed, mut rows) = loop {
                if s.failed {
                    return Ok(());
                }
                let slot = s.slot(k, t);
                if let Some(p) = slot.parsed.take() {
                    break (p, slot.rows.take().expect("a row's samples"));
                }
                let seen = s.events;
                drop(s);
                if self.lff.is_some()
                    && let Some((k, pieces)) = self.pipe.take(false)
                {
                    self.filter(k, pieces);
                    s = mt.lock();
                    continue;
                }
                s = mt.wait(seen);
            };
            drop(s);
            let rl = RowLines { lines: &mt.lines, x0: &mt.x0, ssx: mt.ssx, ssy: self.ssy };
            if let Err(e) = recon_row(self.info, &rl, k, t, &parsed, &mut rows) {
                mt.fail(self.pipe);
                return Err(e);
            }
            let mut s = mt.lock();
            let slot = s.slot(k, t);
            slot.rows = Some(rows);
            slot.reconstructed = true;
            self.try_give(&mut s, k, t);
            mt.event(s);
        }
        if self.lff.is_some() {
            self.filter_rows(true);
        }
        Ok(())
    }

    /// Hands superblock row `k` of tile column `t` to the loop filter once it is reconstructed and its mode info
    /// no longer parsed from.
    fn try_give(&self, s: &mut MtState<'a, T>, k: usize, t: usize) {
        let Some(_) = self.lff else { return };
        let slot = s.slot(k, t);
        if slot.reconstructed && slot.mi.is_some() {
            let planes = slot.rows.take().expect("a row's samples");
            let mi = slot.mi.take().expect("a row's mode info");
            let mt = self.mt.expect("row multithreading");
            self.pipe.give(k, t, lf::BandPiece { planes, x0: mt.x0[t], mi, mi_x0: mt.mi_x0[t] });
        }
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

/// What reconstructing a superblock row reads besides its blocks: `lines[k][t]`, superblock row `k` of tile
/// column `t`'s last samples (for row `k + 1`'s intra prediction), each tile column's first sample column per
/// plane, and the chroma subsampling.
pub(super) struct RowLines<'r, T> {
    pub lines: &'r [Vec<Halo<T>>],
    pub x0: &'r [[usize; 3]],
    pub ssx: usize,
    pub ssy: usize,
}

/// Reconstructs superblock row `k` of tile column `t` (its samples `rows`), superblock by superblock, each
/// once the row above has its superblock and the next one's last samples (which its intra prediction reads)
/// published.
fn recon_row<T: Pixel>(
    info: &FrameInfo<T>,
    rl: &RowLines<T>,
    k: usize,
    t: usize,
    parsed: &tile::Parsed,
    rows: &mut [Vec<&mut [T]>; 3],
) -> Result<()> {
    let h = |p: usize| if p > 0 { 64 >> rl.ssy } else { 64 };
    let w = |p: usize| if p > 0 { 64 >> rl.ssx } else { 64 };
    // The row above's last samples, filled superblock by superblock.
    let mut above: [Vec<T>; 3] = std::array::from_fn(|p| vec![T::default(); rows[p][0].len()]);
    let planes = {
        let mut above = above.iter_mut();
        let mut rows = rows.iter_mut();
        std::array::from_fn(|p| {
            let (a, r) = (above.next().unwrap(), rows.next().unwrap());
            let mut v: Vec<&mut [T]> = std::iter::repeat_with(Default::default).take(k * h(p)).collect();
            if k > 0 {
                v[k * h(p) - 1] = &mut a[..];
            }
            v.extend(r.iter_mut().map(|r| &mut **r));
            Stripe { rows: v, x0: rl.x0[t][p] }
        })
    };
    let mut rc = tile::Recon::new(planes);
    let line_above = k.checked_sub(1).map(|a| &rl.lines[a][t]);
    let line = rl.lines.get(k).map(|l| &l[t]);
    let cols = parsed.sb_count();
    let mut cur = tile::Cursor::default();
    let segment = |p: usize, c: usize, len: usize| {
        let off = [0, 64, 64 + w(1)][p];
        let start = (c * w(p)).min(len);
        (off, start, (start + w(p)).min(len) - start)
    };
    for c in 0..cols {
        if let Some(a) = line_above {
            if !a.wait_for(c + 1) {
                return Err(Error::Invalid("VP9 superblock row above"));
            }
            for cc in if c == 0 { 0..2 } else { c + 1..c + 2 } {
                if cc >= cols {
                    break;
                }
                let cell = a.cell(cc);
                for p in 0..3 {
                    let dst = &mut *rc.planes[p].rows[k * h(p) - 1];
                    let (off, start, n) = segment(p, cc, dst.len());
                    dst[start..start + n].copy_from_slice(&cell[off..off + n]);
                }
            }
        }
        tile::recon_sb(info, &mut rc, parsed, c, &mut cur)?;
        if let Some(l) = line {
            let mut cell = l.cell(c);
            for p in 0..3 {
                let src = &*rc.planes[p].rows[(k + 1) * h(p) - 1];
                let (off, start, n) = segment(p, c, src.len());
                cell[off..off + n].copy_from_slice(&src[start..start + n]);
            }
            drop(cell);
            l.publish(c + 1);
        }
    }
    Ok(())
}

/// Row multithreading's shared state (libvpx's row-MT): each tile column's superblock rows, parsed by the tile
/// column's thread in order and then reconstructed by any thread, rows of a tile column as a wavefront (a
/// superblock after the row above's next one), the row above's last samples passed down through a [`Halo`].
struct RowMt<'a, T> {
    state: Mutex<MtState<'a, T>>,
    cv: Condvar,
    /// `lines[k][t]`: superblock row `k` of tile column `t`'s last samples (each plane's), per superblock, for
    /// row `k + 1`'s intra prediction (every row but the last).
    lines: Vec<Vec<Halo<T>>>,
    tile_cols: usize,
    ssx: usize,
    /// Each tile column's first sample column in each plane, and first mode-info column.
    x0: Vec<[usize; 3]>,
    mi_x0: Vec<usize>,
}

struct MtState<'a, T> {
    /// Superblock row `k` of tile column `t`: `slots[k * tile_cols + t]`.
    slots: Vec<Slot<'a, T>>,
    tile_cols: usize,
    /// The next one to reconstruct.
    next: usize,
    /// Counts what happened (a row parsed, reconstructed or handed to the filter), for threads waiting for it.
    events: u64,
    failed: bool,
}

/// One tile column's superblock row on its way through row multithreading.
struct Slot<'a, T> {
    /// Its samples (taken to reconstruct them, then back until the loop filter takes them).
    rows: Option<[Vec<&'a mut [T]>; 3]>,
    parsed: Option<tile::Parsed>,
    reconstructed: bool,
    /// Its mode info, once the parsing of the next row no longer reads it.
    mi: Option<Vec<&'a [MiInfo]>>,
}

impl<'a, T: Pixel> RowMt<'a, T> {
    /// Takes the tile columns' samples, superblock row by superblock row (their contexts parse only).
    fn new(ctxs: &mut [TileCtx<'a, T>], sb_rows: usize, ssx: usize, ssy: usize) -> RowMt<'a, T> {
        let stripes = ctxs.iter_mut().map(|c| c.rc.take().expect("a tile column's samples").planes).collect();
        let mi_x0 = ctxs.iter().map(|c| c.mi.x0).collect();
        RowMt::from_stripes(stripes, mi_x0, sb_rows, ssx, ssy)
    }

    /// Row multithreading over each tile column's samples (`stripes`, its first mode-info column in `mi_x0`).
    fn from_stripes(
        stripes: Vec<[Stripe<'a, T>; 3]>,
        mi_x0: Vec<usize>,
        sb_rows: usize,
        ssx: usize,
        ssy: usize,
    ) -> RowMt<'a, T> {
        let tile_cols = stripes.len();
        let mut slots: Vec<Slot<T>> = (0..sb_rows * tile_cols)
            .map(|_| Slot { rows: None, parsed: None, reconstructed: false, mi: None })
            .collect();
        let mut x0 = Vec::with_capacity(tile_cols);
        let mut widths = Vec::with_capacity(tile_cols);
        for (t, mut planes) in stripes.into_iter().enumerate() {
            x0.push(std::array::from_fn(|p| planes[p].x0));
            widths.push(planes[0].rows.first().map_or(0, |r| r.len()));
            for k in 0..sb_rows {
                slots[k * tile_cols + t].rows = Some(std::array::from_fn(|p| {
                    let h = if p > 0 { 64 >> ssy } else { 64 };
                    planes[p].take_rows(k * h..(k + 1) * h)
                }));
            }
        }
        let len = 64 + 2 * (64 >> ssx);
        let lines =
            (0..sb_rows - 1).map(|_| widths.iter().map(|w| Halo::new(w.div_ceil(64), len, 1)).collect()).collect();
        RowMt {
            state: Mutex::new(MtState { slots, tile_cols, next: 0, events: 0, failed: false }),
            cv: Condvar::new(),
            lines,
            tile_cols,
            ssx,
            x0,
            mi_x0,
        }
    }

    fn lock(&self) -> MutexGuard<'_, MtState<'a, T>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Waits for something to happen after event `seen`.
    fn wait(&self, seen: u64) -> MutexGuard<'_, MtState<'a, T>> {
        let mut s = self.lock();
        while s.events == seen && !s.failed {
            s = self.cv.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        s
    }

    /// Something happened (while `s` was held).
    fn event(&self, mut s: MutexGuard<'_, MtState<'a, T>>) {
        s.events += 1;
        drop(s);
        self.cv.notify_all();
    }

    fn failed(&self) -> bool {
        self.lock().failed
    }

    /// Stops everything (a thread failed).
    fn fail<P>(&self, pipe: &Pipe<P>) {
        let mut s = self.lock();
        s.failed = true;
        self.event(s);
        pipe.fail();
    }

    fn fail_on_unwind<'m, P>(&'m self, pipe: &'m Pipe<P>) -> MtFailOnUnwind<'m, 'a, T, P> {
        MtFailOnUnwind(self, pipe)
    }
}

impl<'a, T> MtState<'a, T> {
    fn slot(&mut self, k: usize, t: usize) -> &mut Slot<'a, T> {
        &mut self.slots[k * self.tile_cols + t]
    }
}

/// Fails row multithreading (and the pipe) if the thread holding this unwinds.
struct MtFailOnUnwind<'m, 'a, T: Pixel, P>(&'m RowMt<'a, T>, &'m Pipe<P>);

impl<T: Pixel, P> Drop for MtFailOnUnwind<'_, '_, T, P> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.fail(self.1);
        }
    }
}

/// A tile column's share of superblock row `k`, handed to the loop filter.
fn band_piece<'a, T>(t: &mut TileCtx<'a, T>, k: usize, mi_rows: usize, ssy: usize) -> lf::BandPiece<'a, T> {
    let planes = std::array::from_fn(|p| {
        let h = if p > 0 { 64 >> ssy } else { 64 };
        t.rc.as_mut().expect("reconstructed in place").planes[p].take_rows(k * h..(k + 1) * h)
    });
    let mi = t.mi.take_rows(k * 8..(k * 8 + 8).min(mi_rows)).into_iter().map(|r| &*r).collect();
    lf::BandPiece {
        planes,
        x0: std::array::from_fn(|p| t.rc.as_ref().expect("reconstructed in place").planes[p].x0),
        mi,
        mi_x0: t.mi.x0,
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

/// Frame `h`'s reference slot, its samples `data`.
fn slot_of(h: &FrameHeader, data: SlotData) -> RefSlot {
    RefSlot {
        data,
        width: h.width,
        height: h.height,
        render: (h.render_width, h.render_height),
        bit_depth: h.bit_depth,
        ssx: h.subsampling_x,
        ssy: h.subsampling_y,
        space: color_space(h.color_space),
        full_range: h.color_range,
        keyframe: h.frame_type == KEY_FRAME,
    }
}

fn slot_frame(s: &RefSlot) -> Result<Frame> {
    let SlotData::Done(data) = &s.data else { return Err(Error::MissingReference) };
    Ok(Frame::new(
        data.clone(),
        s.width,
        s.height,
        s.bit_depth,
        (s.ssx as u8, s.ssy as u8),
        s.space,
        s.full_range,
        s.render,
        s.keyframe,
    ))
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
