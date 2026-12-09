//! What the decoders share to run their loop filters on threads as a wavefront of rows (of VP9's superblocks,
//! of VP8's macroblocks), as libvpx does: rows handed from the decoding to the filtering once no decoding reads
//! them any more ([`Pipe`]), and the few rows two neighbouring rows' filters both change, passed from the upper
//! row's filter to the lower one's column by column ([`Halo`]). Every sample is owned by one thread at a time, so
//! all of it is safe code: a row's filter owns its row, and the lower row's filter changes a copy of the upper
//! row's last rows, which goes back into the frame once both are done.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Rows on their way from the decoding to the loop filter: a row's pieces (one from each tile column; VP8 has
/// one), given once nothing decodes from them any more, and which row the filter takes next. Rows are taken in
/// order; one row's filter waits for the row above's only through their [`Halo`].
pub(crate) struct Pipe<P> {
    state: Mutex<PipeState<P>>,
    cv: Condvar,
    failed: AtomicBool,
}

struct PipeState<P> {
    /// `rows[k][t]`: piece `t` of row `k`, until the filter takes it.
    rows: Vec<Vec<Option<P>>>,
    arrived: Vec<usize>,
    next: usize,
}

impl<P> Pipe<P> {
    /// A pipe for `rows` rows of `pieces` pieces each.
    pub fn new(rows: usize, pieces: usize) -> Pipe<P> {
        Pipe {
            state: Mutex::new(PipeState {
                rows: (0..rows).map(|_| (0..pieces).map(|_| None).collect()).collect(),
                arrived: vec![0; rows],
                next: 0,
            }),
            cv: Condvar::new(),
            failed: AtomicBool::new(false),
        }
    }

    /// Piece `t` of row `k`.
    pub fn give(&self, k: usize, t: usize, piece: P) {
        let mut s = lock(&self.state);
        s.rows[k][t] = Some(piece);
        s.arrived[k] += 1;
        if s.arrived[k] == s.rows[k].len() {
            self.cv.notify_all();
        }
    }

    /// The next row to filter with all its pieces, waiting for them if `wait` (else `None` if they are not all
    /// there). `None` once every row is taken, or a thread failed.
    pub fn take(&self, wait: bool) -> Option<(usize, Vec<P>)> {
        let mut s = lock(&self.state);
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

    /// Stops everything: no row is taken any more (a decoder failed, or a filter could not finish).
    pub fn fail(&self) {
        let _s = lock(&self.state);
        self.failed.store(true, Ordering::Relaxed);
        self.cv.notify_all();
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
}

/// Fails the pipe if the thread holding this unwinds (so no other thread waits for its rows).
pub(crate) struct FailOnUnwind<'p, P>(pub &'p Pipe<P>);

impl<P> Drop for FailOnUnwind<'_, P> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.fail();
        }
    }
}

/// The last rows of a row (as many as the next row's filter reaches above its top edge), as the row's filter
/// leaves them, kept apart for the next row's filter. The row's filter is done with a column's last rows once it
/// has filtered the next column (whose left edge filter reaches back into them), and then publishes them here,
/// cell by cell; the next row's filter waits for that, filters its top edges into the copy, and the frame gets the
/// copies back at the end. So two rows are filtered at once, the lower at most at the column behind the one the
/// upper has finished, as libvpx's threads do (waiting `nsync` columns at a time, libvpx's sync range).
pub(crate) struct Halo<T> {
    /// Columns published, and whether the row's filter stopped (it panicked) and never will publish the rest.
    state: Mutex<(usize, bool)>,
    cv: Condvar,
    cells: Vec<Mutex<Vec<T>>>,
    nsync: usize,
}

impl<T: Copy + Default> Halo<T> {
    /// A halo of `cols` columns, each cell `len` samples.
    pub fn new(cols: usize, len: usize, nsync: usize) -> Halo<T> {
        Halo {
            state: Mutex::new((0, false)),
            cv: Condvar::new(),
            cells: (0..cols).map(|_| Mutex::new(vec![T::default(); len])).collect(),
            nsync,
        }
    }

    /// Column `c`'s cell (no other thread touches it while the protocol is kept, so this never waits).
    pub fn cell(&self, c: usize) -> MutexGuard<'_, Vec<T>> {
        lock(&self.cells[c])
    }

    pub fn cols(&self) -> usize {
        self.cells.len()
    }

    /// Before filtering column `c` of the row below: waits (every `nsync` columns) until the cells it reaches are
    /// published, as libvpx's `sync_read` does; false if they never will be.
    pub fn wait_for(&self, c: usize) -> bool {
        if !c.is_multiple_of(self.nsync) {
            return true;
        }
        let target = (c + self.nsync).min(self.cols());
        let mut s = lock(&self.state);
        while s.0 < target && !s.1 {
            s = self.cv.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        s.0 >= target
    }

    /// Columns `..done` are published.
    pub fn publish(&self, done: usize) {
        let mut s = lock(&self.state);
        s.0 = done;
        if done.is_multiple_of(self.nsync) || done == self.cols() {
            self.cv.notify_all();
        }
    }

    pub fn abort(&self) {
        lock(&self.state).1 = true;
        self.cv.notify_all();
    }
}

/// Marks a halo as never to be published if the thread filling it unwinds (so the next row's filter stops
/// waiting for it).
pub(crate) struct AbortOnUnwind<'h, T: Copy + Default>(pub Option<&'h Halo<T>>);

impl<T: Copy + Default> Drop for AbortOnUnwind<'_, T> {
    fn drop(&mut self) {
        if std::thread::panicking()
            && let Some(h) = self.0
        {
            h.abort();
        }
    }
}

/// Aborts a halo when dropped, however the thread holding this ends (once all is published, that changes nothing;
/// else the thread below stops waiting for what never will be).
pub(crate) struct AbortOnDrop<'h, T: Copy + Default>(pub Option<&'h Halo<T>>);

impl<T: Copy + Default> Drop for AbortOnDrop<'_, T> {
    fn drop(&mut self) {
        if let Some(h) = self.0 {
            h.abort();
        }
    }
}
