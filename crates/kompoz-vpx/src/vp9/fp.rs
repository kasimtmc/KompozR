//! Frame-parallel decoding, as libvpx's frame workers overlap frames: a frame's superblock rows are reconstructed
//! and filtered while the frames before it still are, each prediction waiting for the reference rows it reads.
//!
//! A frame being decoded this way keeps its samples in superblock rows (bands), each tile column's share of a band
//! its own buffer ([`Piece`]): the thread reconstructing or filtering a piece owns it, and once a band is final (its
//! loop filter done, and the next band's, which filters across their edge) it is published, read-only, for the
//! frames predicting from it ([`Bands`]). A frame's progress is the number of bands published from its top;
//! a prediction from a frame still decoded waits until the bands it reads are (helping with the older frames'
//! work meanwhile, so threads waiting never leave the work they wait for undone). Each published band is copied
//! into the frame's buffer too, which the frame is handed out (and kept as a reference) in once it is done.
//!
//! The work of the frames being decoded is shared by a set of threads the decoder keeps ([`Engine`]), oldest frame
//! first; the decoder's own thread parses each frame and joins in while it waits for
//! the oldest frame to be done.

use kompoz_thread::JoinHandle;
use std::collections::VecDeque;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

use super::lf::{self, LfFrame};
use super::mc::RefPlane;
use super::tile::{self, FrameInfo, MiInfo, RefView};
use super::{FrameStart, Layout, RowLines, dequant, lf_frame, recon_row, ref_view};
use crate::frame::{FramePool, Pixel, Samples};
use crate::wavefront::{AbortOnDrop, Halo};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One tile column's share of a band: each plane's rows, as wide as the tile column's share of the plane.
type Piece<T> = [Vec<T>; 3];

/// A sample type frame-parallel decoding keeps its bands in.
pub(crate) trait FpPixel: Pixel {
    fn any(b: Arc<Bands<Self>>) -> AnyBands;
    fn of(a: &AnyBands) -> Option<&Arc<Bands<Self>>>;
    fn spare(s: &Spare) -> &Arc<Mutex<Vec<Vec<Self>>>>;
}

/// A frame's bands, of either sample type.
#[derive(Clone)]
pub(crate) enum AnyBands {
    U8(Arc<Bands<u8>>),
    U16(Arc<Bands<u16>>),
}

impl FpPixel for u8 {
    fn any(b: Arc<Bands<u8>>) -> AnyBands {
        AnyBands::U8(b)
    }
    fn of(a: &AnyBands) -> Option<&Arc<Bands<u8>>> {
        match a {
            AnyBands::U8(b) => Some(b),
            AnyBands::U16(_) => None,
        }
    }
    fn spare(s: &Spare) -> &Arc<Mutex<Vec<Vec<u8>>>> {
        &s.u8
    }
}

impl FpPixel for u16 {
    fn any(b: Arc<Bands<u16>>) -> AnyBands {
        AnyBands::U16(b)
    }
    fn of(a: &AnyBands) -> Option<&Arc<Bands<u16>>> {
        match a {
            AnyBands::U16(b) => Some(b),
            AnyBands::U8(_) => None,
        }
    }
    fn spare(s: &Spare) -> &Arc<Mutex<Vec<Vec<u16>>>> {
        &s.u16
    }
}

/// Plane buffers of bands no longer read, for the next frames' pieces.
#[derive(Default)]
pub(crate) struct Spare {
    u8: Arc<Mutex<Vec<Vec<u8>>>>,
    u16: Arc<Mutex<Vec<Vec<u16>>>>,
}

/// How many plane buffers [`Spare`] keeps of each sample type (4K in four tile columns uses about 400 a frame).
const SPARE_MAX: usize = 4096;

impl Spare {
    /// A buffer of `len` samples (its values whatever a band before left in it).
    fn take<T: FpPixel>(&self, len: usize) -> Vec<T> {
        let mut v = lock(T::spare(self)).pop().unwrap_or_default();
        v.resize(len, T::default());
        v
    }
}

fn give_spare<T>(spare: &Mutex<Vec<Vec<T>>>, v: Vec<T>) {
    let mut s = lock(spare);
    if s.len() < SPARE_MAX {
        s.push(v);
    }
}

/// A frame's samples as frame-parallel decoding publishes them: superblock row by superblock row, each once final.
pub(crate) struct Bands<T> {
    /// The frame's place in decoding order (a prediction waiting for it helps with frames up to it).
    seq: u64,
    /// Each plane's band height, and each tile column's first sample column in it (then the plane's width).
    bh: [usize; 3],
    x0: [Vec<usize>; 3],
    done: Vec<OnceLock<Vec<Piece<T>>>>,
    /// Which bands are published, and how many from the top are.
    published: Mutex<Vec<bool>>,
    prefix: AtomicUsize,
    failed: AtomicBool,
    spare: Arc<Mutex<Vec<Vec<T>>>>,
}

impl<T: Pixel> Bands<T> {
    /// Whether bands `..=k` are published.
    fn ready(&self, k: usize) -> bool {
        self.prefix.load(Ordering::Acquire) > k
    }

    fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    fn publish(&self, k: usize, pieces: Vec<Piece<T>>) {
        if self.done[k].set(pieces).is_err() {
            unreachable!("a band published twice");
        }
        let mut p = lock(&self.published);
        p[k] = true;
        let mut n = self.prefix.load(Ordering::Relaxed);
        while n < p.len() && p[n] {
            n += 1;
        }
        self.prefix.store(n, Ordering::Release);
    }

    fn band(&self, k: usize) -> &[Piece<T>] {
        self.done[k].get().expect("a band waited for")
    }

    fn tile(&self, p: usize, x: usize) -> usize {
        self.x0[p].partition_point(|&s| s <= x) - 1
    }

    /// The samples of plane `p` that a prediction reads (columns `left..=right`, rows `top..=bottom`, positions
    /// past the plane's last visible column and row `last_x`, `last_y` taking the nearest edge sample), all of
    /// them published: in place if they are in one piece, else gathered into `win`. Gives the samples, their
    /// row stride and the first one's index.
    #[allow(clippy::too_many_arguments)]
    fn window<'s>(
        &'s self,
        p: usize,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        last_x: i32,
        last_y: i32,
        win: &'s mut [T],
    ) -> (&'s [T], usize, usize) {
        let bh = self.bh[p];
        if left >= 0 && top >= 0 && right <= last_x && bottom <= last_y {
            let (top, bottom, left, right) = (top as usize, bottom as usize, left as usize, right as usize);
            let k = top / bh;
            let t = self.tile(p, left);
            if bottom / bh == k && right < self.x0[p][t + 1] {
                let pw = self.x0[p][t + 1] - self.x0[p][t];
                return (&self.band(k)[t][p], pw, (top - k * bh) * pw + left - self.x0[p][t]);
            }
        }
        let ww = (right - left + 1) as usize;
        let wh = (bottom - top + 1) as usize;
        // Columns left of the plane, in it, and right of it.
        let n_left = (-left).clamp(0, ww as i32) as usize;
        let (x_from, x_to) = (left.max(0), right.min(last_x));
        for j in 0..wh {
            let sy = (top + j as i32).clamp(0, last_y) as usize;
            let (band, r) = (self.band(sy / bh), sy % bh);
            let sample = |x: usize| {
                let t = self.tile(p, x);
                let pw = self.x0[p][t + 1] - self.x0[p][t];
                band[t][p][r * pw + x - self.x0[p][t]]
            };
            let dst = &mut win[j * ww..(j + 1) * ww];
            dst[..n_left].fill(sample(0));
            let mut i = n_left;
            let mut x = x_from;
            while x <= x_to {
                let xu = x as usize;
                let t = self.tile(p, xu);
                let (x0, x1) = (self.x0[p][t], self.x0[p][t + 1]);
                let n = (x_to as usize + 1).min(x1) - xu;
                let pw = x1 - x0;
                dst[i..i + n].copy_from_slice(&band[t][p][r * pw + xu - x0..][..n]);
                i += n;
                x += n as i32;
            }
            if i < ww {
                dst[i..].fill(sample(last_x as usize));
            }
        }
        (win, ww, 0)
    }
}

impl<T> Drop for Bands<T> {
    fn drop(&mut self) {
        for band in &mut self.done {
            for piece in band.take().into_iter().flatten() {
                for v in piece {
                    give_spare(&self.spare, v);
                }
            }
        }
    }
}

/// A plane of a frame still decoded, as a prediction from it reads it.
pub(crate) struct BandSrc<'a, T> {
    bands: &'a Bands<T>,
    plane: usize,
    eng: &'a Shared,
}

impl<T> Clone for BandSrc<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for BandSrc<'_, T> {}

impl<'a, T: Pixel> BandSrc<'a, T> {
    /// Waits until the plane's rows up to `row` are published; false if they never will be (the frame failed).
    pub fn wait(&self, row: usize) -> bool {
        let b = self.bands;
        let k = row / b.bh[self.plane];
        if !b.ready(k) {
            self.eng.help_until(b.seq, &|| b.ready(k) || b.failed());
        }
        b.ready(k)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn window<'s>(
        &'s self,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        last_x: i32,
        last_y: i32,
        win: &'s mut [T],
    ) -> (&'s [T], usize, usize)
    where
        'a: 's,
    {
        self.bands.window(self.plane, left, top, right, bottom, last_x, last_y, win)
    }
}

/// A frame frame-parallel decoding works on, as the [`Engine`] sees it.
pub(crate) trait Job: Send + Sync {
    /// Its place in decoding order.
    fn seq(&self) -> u64;
    /// Its next task ready to run, if any (called with the engine's state locked).
    fn take(&self) -> Option<usize>;
    fn run(&self, task: usize, eng: &Shared);
    /// Whether it is done (or failed).
    fn finished(&self) -> bool;
    /// Stops it: tasks of it still running end, and whatever waits for it stops waiting.
    fn fail(&self);
    /// Its samples, once done (None if it failed).
    fn output(&self) -> Option<Arc<Samples>>;
}

/// The state the engine's threads share.
pub(crate) struct Shared {
    state: Mutex<EState>,
    cv: Condvar,
    pub spare: Arc<Spare>,
}

struct EState {
    /// The frames being decoded, oldest first.
    jobs: VecDeque<Arc<dyn Job>>,
    /// Counts what happened (a task done, a frame added), for threads waiting for it.
    events: u64,
    shutdown: bool,
}

impl EState {
    /// The oldest task ready to run of the frames up to `max_seq`.
    fn take(&self, max_seq: u64) -> Option<(Arc<dyn Job>, usize)> {
        for j in &self.jobs {
            if j.seq() > max_seq {
                break;
            }
            if let Some(t) = j.take() {
                return Some((j.clone(), t));
            }
        }
        None
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, EState> {
        lock(&self.state)
    }

    /// Something happened: threads waiting look again.
    fn event(&self) {
        self.lock().events += 1;
        self.cv.notify_all();
    }

    fn run(&self, job: &Arc<dyn Job>, task: usize) {
        if std::panic::catch_unwind(AssertUnwindSafe(|| job.run(task, self))).is_err() {
            job.fail();
        }
        self.event();
    }

    /// Runs tasks of the frames up to `max_seq` (oldest first) until `cond` holds, waiting when there are none.
    pub fn help_until(&self, max_seq: u64, cond: &dyn Fn() -> bool) {
        loop {
            let seen = self.lock().events;
            if cond() {
                return;
            }
            let mut s = self.lock();
            if s.events != seen {
                continue;
            }
            if let Some((job, task)) = s.take(max_seq) {
                drop(s);
                self.run(&job, task);
                continue;
            }
            if s.shutdown {
                return;
            }
            while s.events == seen {
                s = self.cv.wait(s).unwrap_or_else(|e| e.into_inner());
            }
        }
    }

    /// An engine thread: runs tasks, oldest frame first, until shut down.
    fn work(&self) {
        let mut s = self.lock();
        while !s.shutdown {
            if let Some((job, task)) = s.take(u64::MAX) {
                drop(s);
                self.run(&job, task);
                s = self.lock();
                continue;
            }
            s = self.cv.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// The threads frame-parallel decoding keeps: one fewer than the decoder's, the decoder's own thread joining
/// them while it waits for a frame.
pub(crate) struct Engine {
    pub shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

impl Engine {
    pub fn new(threads: usize) -> Engine {
        let shared = Arc::new(Shared {
            state: Mutex::new(EState { jobs: VecDeque::new(), events: 0, shutdown: false }),
            cv: Condvar::new(),
            spare: Arc::default(),
        });
        let workers = (1..threads)
            .filter_map(|_| {
                let s = shared.clone();
                kompoz_thread::Builder::new().name("kompoz-vp9".into()).stack_size(8 << 20).spawn(move || s.work()).ok()
            })
            .collect();
        Engine { shared, workers }
    }

    pub fn push(&self, job: Arc<dyn Job>) {
        self.shared.lock().jobs.push_back(job);
        self.shared.event();
    }

    /// Waits for `job` to be done, running tasks meanwhile, and lets it go.
    pub fn finish(&self, job: &Arc<dyn Job>) {
        self.shared.help_until(u64::MAX, &|| job.finished());
        self.shared.lock().jobs.retain(|j| !Arc::ptr_eq(j, job));
    }

    /// Stops every frame being decoded (a reset).
    pub fn cancel_all(&self) {
        {
            let mut s = self.shared.lock();
            for j in s.jobs.drain(..) {
                j.fail();
            }
        }
        self.shared.event();
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.cancel_all();
        self.shared.lock().shutdown = true;
        self.shared.event();
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
    }
}

/// A reference of a frame decoded frame-parallel: done (its buffer) or still decoded (its bands); its size.
pub(crate) struct RefSrc<T: FpPixel> {
    pub samples: Option<Arc<Samples>>,
    pub bands: Option<Arc<Bands<T>>>,
    pub width: u32,
    pub height: u32,
}

/// Bit for a filter task (else a reconstruction task: superblock row `k` of tile column `t`, `k * tile_cols + t`).
const FILTER: usize = 1 << 31;

/// A frame decoded frame-parallel: parsed, its superblock rows reconstructed and filtered by the engine's threads.
pub(crate) struct Flight<T: FpPixel> {
    seq: u64,
    st: Box<FrameStart>,
    mi: Vec<MiInfo>,
    l: Layout,
    tile_cols: usize,
    lff: Option<LfFrame>,
    tile_of: Vec<usize>,
    dq: [[[i32; 2]; 2]; 8],
    refs: [Option<RefSrc<T>>; 3],
    /// `lines[k][t]`: superblock row `k` of tile column `t`'s last samples, for row `k + 1`'s intra prediction.
    lines: Vec<Vec<Halo<T>>>,
    /// Each superblock row's last rows, for the next row's filter.
    halos: Vec<Halo<T>>,
    /// Each tile column's first sample column per plane, and its pieces' widths.
    x0: Vec<[usize; 3]>,
    pw: Vec<[usize; 3]>,
    bh: [usize; 3],
    pub bands: Arc<Bands<T>>,
    /// The frame's buffer, each band copied in once published.
    out: Mutex<Option<Arc<Samples>>>,
    state: Mutex<FState<T>>,
    failed: AtomicBool,
    finished: AtomicBool,
}

struct FState<T> {
    /// Per superblock row and tile column (`k * tile_cols + t`): its parsed blocks and its samples (while no task
    /// has them).
    parsed: Vec<Option<tile::Parsed>>,
    pieces: Vec<Option<Piece<T>>>,
    next_recon: usize,
    /// Per band: tile columns not reconstructed yet.
    recon_left: Vec<usize>,
    next_filter: usize,
    filtered: Vec<bool>,
    published: usize,
}

impl<T: FpPixel> Flight<T> {
    /// Frame `st` (parsed: its mode info `mi` and its rows, `rows[k * tile_cols + t]`), predicting from `refs`,
    /// its buffer from `pool`.
    pub fn new(
        seq: u64,
        st: Box<FrameStart>,
        mi: Vec<MiInfo>,
        rows: Vec<tile::Parsed>,
        refs: [Option<RefSrc<T>>; 3],
        pool: &mut FramePool,
        spare: &Arc<Spare>,
    ) -> Flight<T> {
        let h = &st.h;
        let l = Layout::of(h);
        let tile_cols = l.col_starts.len() - 1;
        let sb_rows = l.sb_rows;
        let widths = l.widths();
        let bh = [64, 64 >> l.ssy, 64 >> l.ssy];
        let bounds: [Vec<usize>; 3] = std::array::from_fn(|p| l.bounds(if p > 0 { l.ssx } else { 0 }, 8, widths[p]));
        let x0: Vec<[usize; 3]> = (0..tile_cols).map(|t| std::array::from_fn(|p| bounds[p][t])).collect();
        let pw: Vec<[usize; 3]> =
            (0..tile_cols).map(|t| std::array::from_fn(|p| bounds[p][t + 1] - bounds[p][t])).collect();
        let pieces = (0..sb_rows * tile_cols)
            .map(|j| Some(std::array::from_fn(|p| spare.take::<T>(pw[j % tile_cols][p] * bh[p]))))
            .collect();
        let lff = lf_frame(h, &st.lf, &st.seg);
        let halos = lff.as_ref().map_or_else(Vec::new, |f| (0..sb_rows - 1).map(|_| lf::new_halo(f)).collect());
        let len = 64 + 2 * (64 >> l.ssx);
        let lines =
            (0..sb_rows - 1).map(|_| pw.iter().map(|w| Halo::new(w[0].div_ceil(64), len, 1)).collect()).collect();
        let out = pool.take::<T>(l.sb_cols * 64, sb_rows * 64, (l.ssx as u32, l.ssy as u32));
        let bands = Arc::new(Bands {
            seq,
            bh,
            x0: bounds,
            done: (0..sb_rows).map(|_| OnceLock::new()).collect(),
            published: Mutex::new(vec![false; sb_rows]),
            prefix: AtomicUsize::new(0),
            failed: AtomicBool::new(false),
            spare: T::spare(spare).clone(),
        });
        let state = FState {
            parsed: rows.into_iter().map(Some).collect(),
            pieces,
            next_recon: 0,
            recon_left: vec![tile_cols; sb_rows],
            next_filter: 0,
            filtered: vec![false; sb_rows],
            published: 0,
        };
        Flight {
            seq,
            dq: dequant(h, &st.seg),
            tile_of: l.tile_of(),
            tile_cols,
            lff,
            st,
            mi,
            l,
            refs,
            lines,
            halos,
            x0,
            pw,
            bh,
            bands,
            out: Mutex::new(Some(out)),
            state: Mutex::new(state),
            failed: AtomicBool::new(false),
            finished: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> MutexGuard<'_, FState<T>> {
        lock(&self.state)
    }

    pub fn header(&self) -> &super::FrameHeader {
        &self.st.h
    }

    /// What the frame's reconstruction reads, its references' planes waited for through `eng`.
    fn info<'s>(&'s self, eng: &'s Shared) -> FrameInfo<'s, T> {
        let h = &self.st.h;
        FrameInfo {
            h,
            fc: &self.st.fc,
            seg: &self.st.seg,
            mi_rows: self.l.mi_rows,
            mi_cols: self.l.mi_cols,
            ssx: self.l.ssx,
            ssy: self.l.ssy,
            bd: h.bit_depth,
            sign_bias: self.st.sign_bias,
            prev_seg_ids: &[],
            prev_mvs: None,
            refs: std::array::from_fn(|i| {
                let r = self.refs[i].as_ref()?;
                self.ref_planes(h, r, eng)
            }),
            has_ref: self.st.has_ref,
            dq: self.dq,
        }
    }

    fn ref_planes<'s>(&'s self, h: &super::FrameHeader, r: &'s RefSrc<T>, eng: &'s Shared) -> Option<RefView<'s, T>> {
        if let Some(b) = &r.bands {
            return Some(ref_view(h, r.width, r.height, |p, last_x, last_y| RefPlane {
                data: &[],
                stride: 0,
                last_x,
                last_y,
                bands: Some(BandSrc { bands: b, plane: p, eng }),
            }));
        }
        let planes = T::planes(r.samples.as_ref()?)?;
        Some(ref_view(h, r.width, r.height, |p, last_x, last_y| RefPlane {
            data: planes.plane(p),
            stride: planes.stride[p],
            last_x,
            last_y,
            bands: None,
        }))
    }

    fn rows_of<'p>(&self, piece: &'p mut Piece<T>, t: usize) -> [Vec<&'p mut [T]>; 3] {
        let mut it = piece.iter_mut().enumerate();
        std::array::from_fn(|_| {
            let (p, v) = it.next().unwrap();
            v.chunks_mut(self.pw[t][p]).collect()
        })
    }

    fn recon(&self, j: usize, eng: &Shared) {
        let (k, t) = (j / self.tile_cols, j % self.tile_cols);
        // The row below waits for this row's last samples; it stops waiting however this ends.
        let _line = AbortOnDrop(self.lines.get(k).map(|l| &l[t]));
        let (parsed, mut piece) = {
            let mut s = self.lock();
            (s.parsed[j].take().expect("a row parsed"), s.pieces[j].take().expect("a row's samples"))
        };
        let info = self.info(eng);
        let rl = RowLines { lines: &self.lines, x0: &self.x0, ssx: self.l.ssx, ssy: self.l.ssy };
        let mut rows = self.rows_of(&mut piece, t);
        let r = recon_row(&info, &rl, k, t, &parsed, &mut rows);
        drop(rows);
        if r.is_err() {
            self.fail();
            return;
        }
        let publish = {
            let mut s = self.lock();
            s.pieces[j] = Some(piece);
            s.recon_left[k] -= 1;
            self.lff.is_none() && s.recon_left[k] == 0
        };
        if publish {
            self.publish(k);
        }
    }

    fn filter(&self, k: usize) {
        let f = self.lff.as_ref().expect("a filtered frame");
        let mut pieces: Vec<Piece<T>> = {
            let mut s = self.lock();
            (0..self.tile_cols).map(|t| s.pieces[k * self.tile_cols + t].take().expect("a row's samples")).collect()
        };
        let (mi_rows, mi_cols) = (self.l.mi_rows, self.l.mi_cols);
        let ok = {
            let mut bps: Vec<lf::BandPiece<T>> = pieces
                .iter_mut()
                .enumerate()
                .map(|(t, piece)| {
                    let (c0, c1) = (self.l.col_starts[t], self.l.col_starts[t + 1]);
                    lf::BandPiece {
                        planes: self.rows_of(piece, t),
                        x0: self.x0[t],
                        mi: (k * 8..(k * 8 + 8).min(mi_rows))
                            .map(|r| &self.mi[r * mi_cols + c0..r * mi_cols + c1])
                            .collect(),
                        mi_x0: c0,
                    }
                })
                .collect();
            let above = k.checked_sub(1).map(|a| &self.halos[a]);
            lf::filter_band(f, k, &mut bps, &self.tile_of, above, self.halos.get(k))
        };
        if !ok {
            self.fail();
            return;
        }
        let last = self.l.sb_rows - 1;
        let (a, b) = {
            let mut s = self.lock();
            for (t, piece) in pieces.into_iter().enumerate() {
                s.pieces[k * self.tile_cols + t] = Some(piece);
            }
            s.filtered[k] = true;
            // A band is final once the next one is filtered too (its top edge filter reaches into this one).
            (k > 0 && s.filtered[k - 1], k == last || s.filtered[k + 1])
        };
        if a {
            self.publish(k - 1);
        }
        if b {
            self.publish(k);
        }
    }

    /// Band `k` is final: its rows the next band's filter changed put back, copied into the frame's buffer, and
    /// published.
    fn publish(&self, k: usize) {
        let mut pieces: Vec<Piece<T>> = {
            let mut s = self.lock();
            (0..self.tile_cols).map(|t| s.pieces[k * self.tile_cols + t].take().expect("a row's samples")).collect()
        };
        if let (Some(f), Some(halo)) = (&self.lff, self.halos.get(k)) {
            lf::write_back_with(halo, f, |p, r, x, src| {
                let t = self.x0.partition_point(|x0| x0[p] <= x) - 1;
                let pw = self.pw[t][p];
                pieces[t][p][r * pw + x - self.x0[t][p]..][..src.len()].copy_from_slice(src);
            });
        }
        {
            let mut out = lock(&self.out);
            let buf = Arc::get_mut(out.as_mut().expect("the frame's buffer")).expect("a buffer of its own");
            let planes = T::planes_mut(buf).expect("a buffer of the frame's sample type");
            let strides = planes.stride;
            for (p, plane) in planes.planes_mut().into_iter().enumerate() {
                let bh = self.bh[p];
                for (t, piece) in pieces.iter().enumerate() {
                    let pw = self.pw[t][p];
                    for (r, src) in piece[p].chunks_exact(pw).enumerate() {
                        let at = (k * bh + r) * strides[p] + self.x0[t][p];
                        plane[at..at + pw].copy_from_slice(src);
                    }
                }
            }
        }
        self.bands.publish(k, pieces);
        let mut s = self.lock();
        s.published += 1;
        if s.published == self.l.sb_rows {
            self.finished.store(true, Ordering::Release);
        }
    }
}

impl<T: FpPixel> Job for Flight<T> {
    fn seq(&self) -> u64 {
        self.seq
    }

    fn take(&self) -> Option<usize> {
        if self.failed.load(Ordering::Acquire) {
            return None;
        }
        let mut s = self.lock();
        // Filtering first: a band is published (for the frames predicting from it) once filtered.
        if self.lff.is_some() && s.next_filter < self.l.sb_rows && s.recon_left[s.next_filter] == 0 {
            s.next_filter += 1;
            return Some(FILTER | (s.next_filter - 1));
        }
        if s.next_recon < s.parsed.len() {
            s.next_recon += 1;
            return Some(s.next_recon - 1);
        }
        None
    }

    fn run(&self, task: usize, eng: &Shared) {
        if self.failed.load(Ordering::Acquire) {
            return;
        }
        if task & FILTER != 0 {
            self.filter(task & !FILTER);
        } else {
            self.recon(task, eng);
        }
    }

    fn finished(&self) -> bool {
        self.finished.load(Ordering::Acquire) || self.failed.load(Ordering::Acquire)
    }

    fn fail(&self) {
        self.failed.store(true, Ordering::Release);
        self.bands.failed.store(true, Ordering::Release);
        for h in self.lines.iter().flatten().chain(&self.halos) {
            h.abort();
        }
    }

    fn output(&self) -> Option<Arc<Samples>> {
        if self.failed.load(Ordering::Acquire) || !self.finished.load(Ordering::Acquire) {
            return None;
        }
        lock(&self.out).take()
    }
}
