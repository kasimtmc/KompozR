//! Frames: the memory the CPU writes once a frame (dynamic vertex buffers, each mapped with DISCARD at its first
//! write of a frame — Direct3D gives the GPU's copy its own memory — and NO_OVERWRITE after), an event query at each
//! frame's end (what was kept until the GPU is done let go of once it is: video frames back to their decoders), and
//! timed frames' timestamp queries around each pass, copy and mipmap chain (read a frame or two later).

use super::D3D11Device;
use crate::device::{BufferRef, GpuFrameTime, GpuPassTime, log};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_VERTEX_BUFFER, D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_WRITE, D3D11_MAP_WRITE_DISCARD,
    D3D11_MAP_WRITE_NO_OVERWRITE, D3D11_MAPPED_SUBRESOURCE, D3D11_QUERY_DATA_TIMESTAMP_DISJOINT, D3D11_QUERY_DESC,
    D3D11_QUERY_EVENT, D3D11_QUERY_TIMESTAMP, D3D11_QUERY_TIMESTAMP_DISJOINT, D3D11_USAGE_DYNAMIC, ID3D11Buffer,
    ID3D11Query,
};
use windows::core::Interface;

/// Frames the CPU records while the GPU draws those before.
pub(super) const FRAMES_IN_FLIGHT: usize = 2;
/// The frame memory comes in buffers this big (or as big as asked).
const CHUNK_SIZE: usize = 4 << 20;

/// How long the CPU waits for the GPU to finish before taking it as hung (Windows' own TDR gives a GPU 2 s for a
/// command; a wait that never ends, which TDR doesn't see, is given up on here).
const GPU_GIVEN_UP: std::time::Duration = std::time::Duration::from_secs(10);
/// A frame's timestamps at most (pairs: its passes' beyond go untimed).
const TIMESTAMPS: usize = 512;

/// A dynamic buffer of frame memory, how much of it is handed out this frame, and whether it was mapped in it yet.
pub(super) struct Chunk {
    pub buffer: ID3D11Buffer,
    pub size: usize,
    pub used: usize,
    pub fresh: bool,
}

/// What a frame in flight has.
#[derive(Default)]
pub(super) struct Frame {
    /// Signaled once the GPU is done with the frame.
    pub done: Option<ID3D11Query>,
    /// Kept until then ([`crate::device::Device::keep_until_done`]).
    pub kept: Vec<Box<dyn std::any::Any>>,
    /// Timed: the frame's disjoint query and each pass's (label, start, end).
    pub disjoint: Option<ID3D11Query>,
    pub passes: Vec<(String, ID3D11Query, ID3D11Query)>,
}

impl D3D11Device {
    /// A query of `desc`'s kind (from the pool of timestamps for those).
    fn query(&mut self, desc: &D3D11_QUERY_DESC) -> Option<ID3D11Query> {
        if desc.Query == D3D11_QUERY_TIMESTAMP
            && let Some(q) = self.timestamp_pool.pop()
        {
            return Some(q);
        }
        let mut query = None;
        // SAFETY: a valid query description.
        unsafe { self.device.CreateQuery(desc, Some(&mut query)) }.ok()?;
        query
    }

    /// Whether the query's result is there (without waiting, or waiting for it), read into `data`.
    fn query_data<T>(&mut self, query: &ID3D11Query, data: &mut T, wait: bool) -> bool {
        let start = std::time::Instant::now();
        loop {
            // SAFETY: the raw call (the wrapper folds S_FALSE, "not yet", into Ok): `data` is the query's result type,
            // its size given; flags 0 submit what is recorded.
            let hr = unsafe {
                (Interface::vtable(&self.context).GetData)(
                    Interface::as_raw(&self.context),
                    query.as_raw(),
                    (data as *mut T).cast(),
                    size_of::<T>() as u32,
                    0,
                )
            };
            if hr.0 == 0 {
                return true;
            }
            if hr.is_err() {
                self.check_removed(hr);
                return false;
            }
            if !wait || self.lost.is_some() {
                return false;
            }
            // (Waited on: briefly by yielding, then by sleeping, so a GPU that doesn't finish doesn't take a CPU core;
            // one that hasn't in GPU_GIVEN_UP is taken as hung, the device as lost: made again.)
            let waited = start.elapsed();
            if waited >= GPU_GIVEN_UP {
                let why = format!("the GPU hasn't finished in {} s", waited.as_secs());
                log(&format!("kompoz: Direct3D 11: {why}: taken as lost"));
                self.lost = Some(why);
                return false;
            }
            if waited < std::time::Duration::from_millis(2) {
                std::thread::yield_now();
            } else {
                std::thread::sleep(std::time::Duration::from_micros(500));
            }
        }
    }

    pub(super) fn start_frame(&mut self) {
        self.frame_index = (self.frame_index + 1) % FRAMES_IN_FLIGHT;
        // The frame before the last done (its kept objects let go of, its times read).
        if let Some(done) = self.frames[self.frame_index].done.take() {
            let mut finished = 0i32;
            self.query_data(&done, &mut finished, true);
            self.event_pool.push(done);
        }
        let kept = std::mem::take(&mut self.frames[self.frame_index].kept);
        drop(kept);
        self.read_times(self.frame_index);
        for chunk in &mut self.chunks {
            chunk.used = 0;
            chunk.fresh = true;
        }
        self.in_frame = true;
        if self.timing
            && let Some(disjoint) =
                self.query(&D3D11_QUERY_DESC { Query: D3D11_QUERY_TIMESTAMP_DISJOINT, MiscFlags: 0 })
        {
            // SAFETY: a disjoint query begun once, ended at the frame's end.
            unsafe { self.context.Begin(&disjoint) };
            self.frames[self.frame_index].disjoint = Some(disjoint);
        }
    }

    /// The frame's end: its timing ended, its event query issued.
    pub(super) fn end_frame_queries(&mut self) {
        if let Some(disjoint) = &self.frames[self.frame_index].disjoint {
            // SAFETY: begun at the frame's start.
            unsafe { self.context.End(disjoint) };
        }
        let event = self.event_pool.pop().or_else(|| {
            let mut q = None;
            // SAFETY: a valid query description.
            let _ = unsafe {
                self.device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut q))
            };
            q
        });
        if let Some(event) = event {
            // SAFETY: an event query issued after the frame's work.
            unsafe { self.context.End(&event) };
            self.frames[self.frame_index].done = Some(event);
        }
    }

    /// Waits for the GPU to finish everything recorded so far.
    pub(super) fn wait_for_gpu(&mut self) {
        let mut q = None;
        // SAFETY: a valid query description.
        let _ = unsafe {
            self.device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut q))
        };
        let Some(q) = q else { return };
        // SAFETY: an event query issued after everything recorded.
        unsafe { self.context.End(&q) };
        let mut finished = 0i32;
        self.query_data(&q, &mut finished, true);
    }

    /// `data` in this frame's memory at a multiple of `alignment` (16 at least).
    pub(super) fn write_data(&mut self, data: &[u8], alignment: usize) -> Option<BufferRef> {
        let alignment = alignment.max(16);
        let len = data.len();
        let found = self.chunks.iter().position(|c| c.used.next_multiple_of(alignment) + len <= c.size);
        let index = match found {
            Some(index) => index,
            None => {
                let size = CHUNK_SIZE.max(len.next_multiple_of(16));
                let desc = D3D11_BUFFER_DESC {
                    ByteWidth: size as u32,
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                    MiscFlags: 0,
                    StructureByteStride: 0,
                };
                let mut buffer = None;
                // SAFETY: a valid dynamic buffer's description.
                if let Err(e) = unsafe { self.device.CreateBuffer(&desc, None, Some(&mut buffer)) } {
                    self.check_removed(e.code());
                    return None;
                }
                self.chunks.push(Chunk { buffer: buffer?, size, used: 0, fresh: true });
                self.chunks.len() - 1
            }
        };
        let chunk = &mut self.chunks[index];
        let start = if chunk.fresh { 0 } else { chunk.used.next_multiple_of(alignment) };
        let how = if chunk.fresh { D3D11_MAP_WRITE_DISCARD } else { D3D11_MAP_WRITE_NO_OVERWRITE };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        let buffer = chunk.buffer.clone();
        // SAFETY: a dynamic buffer mapped for writing: DISCARD the first time this frame (the GPU's reads of the
        // frames before keep their memory), NO_OVERWRITE after (nothing written this frame is written again);
        // `len` bytes from `start` are within it.
        unsafe {
            if let Err(e) = self.context.Map(&buffer, 0, how, 0, Some(&mut mapped)) {
                self.check_removed(e.code());
                return None;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), (mapped.pData as *mut u8).add(start), len);
            self.context.Unmap(&buffer, 0);
        }
        let chunk = &mut self.chunks[index];
        chunk.fresh = false;
        chunk.used = start + len;
        Some(BufferRef::new(index as u64, start as u64))
    }

    /// Timed: a timestamp before what comes next (a pass, copy or mipmap chain named `label`; empty: an upload, not
    /// timed).
    pub(super) fn time_next(&mut self, label: impl FnOnce() -> String) {
        if self.frames[self.frame_index].disjoint.is_none() || self.frames[self.frame_index].passes.len() >= TIMESTAMPS
        {
            return;
        }
        let label = label();
        if label.is_empty() {
            return;
        }
        let desc = D3D11_QUERY_DESC { Query: D3D11_QUERY_TIMESTAMP, MiscFlags: 0 };
        let (Some(start), Some(end)) = (self.query(&desc), self.query(&desc)) else { return };
        // SAFETY: a timestamp query ended (written) now.
        unsafe { self.context.End(&start) };
        self.timing_open = Some((label, start, end));
    }

    /// Timed: the timestamp after what [`time_next`](Self::time_next) named.
    pub(super) fn time_done(&mut self) {
        if let Some((label, start, end)) = self.timing_open.take() {
            // SAFETY: a timestamp query ended (written) now.
            unsafe { self.context.End(&end) };
            self.frames[self.frame_index].passes.push((label, start, end));
        }
    }

    /// A timed frame's times, once its GPU work is done (its event query signaled).
    fn read_times(&mut self, frame: usize) {
        let Some(disjoint) = self.frames[frame].disjoint.take() else { return };
        let passes = std::mem::take(&mut self.frames[frame].passes);
        let mut d = D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default();
        let read = self.query_data(&disjoint, &mut d, true);
        let mut time = GpuFrameTime::default();
        if read && !d.Disjoint.as_bool() && d.Frequency > 0 {
            for (label, start, end) in &passes {
                let (mut a, mut b) = (0u64, 0u64);
                if self.query_data(start, &mut a, true) && self.query_data(end, &mut b, true) {
                    let ms = b.wrapping_sub(a) as f64 * 1000.0 / d.Frequency as f64;
                    time.passes.push(GpuPassTime { label: label.clone(), ms });
                    time.ms += ms;
                }
            }
        }
        for (_, start, end) in passes {
            self.timestamp_pool.push(start);
            self.timestamp_pool.push(end);
        }
        if !time.passes.is_empty() {
            self.timed.push(time);
        }
    }
}
