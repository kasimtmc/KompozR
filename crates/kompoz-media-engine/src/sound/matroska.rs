//! One sound track's frames in a Matroska file: its blocks read, the other tracks' passed over.

use super::frames::{Coding, header};
use super::{SoundTrack, Step, bisect};
use kompoz_graphics::video::container::{ByteSource, elements, uint, vint};
use std::collections::VecDeque;

const CLUSTER: u32 = 0x1F43_B675;
const CUES: u32 = 0x1C53_BB6B;
const TIMESTAMP: u32 = 0xE7;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;

/// The largest block of sound, and the largest index, read.
const MAX_BLOCK: u64 = 4 << 20;
const MAX_CUES: u64 = 16 << 20;
/// What is read for an element's header, and while looking for a cluster.
const SMALL: usize = 4 * 1024;
const LARGE: usize = 64 * 1024;

/// Where the parts of a file are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Map {
    /// The segment's data: what its positions count from.
    pub segment: u64,
    pub end: u64,
    pub first_cluster: u64,
    pub cues: Option<u64>,
    /// ns a tick.
    pub scale: u64,
}

impl Map {
    fn micros(&self, ticks: i64) -> i64 {
        ((i128::from(ticks) * i128::from(self.scale) + 500) / 1000).clamp(0, 1 << 60) as i64
    }
}

/// Bytes of the file kept in memory around where it is read.
#[derive(Default)]
struct Window {
    at: u64,
    data: Vec<u8>,
}

impl Window {
    /// What there is from `at` on, `want` bytes unless the file ends; `read` are read where they aren't there.
    fn get(&mut self, source: &mut dyn ByteSource, at: u64, want: usize, read: usize) -> &[u8] {
        let from = at.checked_sub(self.at).filter(|n| n.saturating_add(want as u64) <= self.data.len() as u64);
        if from.is_none() {
            self.data.resize(read.max(want), 0);
            let n = source.read_at(at, &mut self.data).min(self.data.len());
            self.data.truncate(n);
            self.at = at;
        }
        &self.data[from.unwrap_or(0) as usize..]
    }
}

/// An element's id, where its body starts and, unless that is unknown, its size.
fn element(b: &[u8]) -> Option<(u32, usize, Option<u64>)> {
    let (id, n) = vint(b, true)?;
    let (size, m) = vint(b.get(n..)?, false)?;
    let known = size != (1u64 << (7 * m)) - 1;
    Some((u32::try_from(id).ok()?, n + m, known.then_some(size)))
}

/// A cluster's time, if `b` starts with one (coded pictures can hold any bytes: its time comes first, or after a
/// checksum).
fn cluster_time(b: &[u8]) -> Option<i64> {
    let (id, n, _) = element(b)?;
    let body = b.get(n..b.len().min(n + 32))?;
    let time = elements(body).take(2).find(|e| e.0 == TIMESTAMP && e.1.len() <= 8)?;
    (id == CLUSTER).then(|| i64::try_from(uint(time.1)).ok())?
}

/// The first cluster from `at` on, before `until`: its time in ticks, its place.
fn next_cluster(source: &mut dyn ByteSource, mut at: u64, until: u64) -> Option<(i64, u64)> {
    let mut chunk = vec![0; LARGE];
    while at < until {
        let n = source.read_at(at, &mut chunk).min(LARGE);
        let b = &chunk[..n];
        let starts = b.windows(4).enumerate().filter(|w| w.1 == CLUSTER.to_be_bytes());
        for (i, _) in starts {
            if n - i < 64 && i > 0 && n == LARGE {
                break;
            }
            if let Some(time) = cluster_time(&b[i..]) {
                return Some((time, at + i as u64)).filter(|c| c.1 < until);
            }
        }
        if n < LARGE {
            return None;
        }
        at += (LARGE - 64) as u64;
    }
    None
}

/// A track's frames.
pub struct MatroskaSound {
    map: Map,
    track: SoundTrack,
    window: Window,
    /// Where the next element starts.
    at: u64,
    /// The cluster's time, in ticks.
    cluster: i64,
    /// A block's frames: when each is heard, how long it lasts, its data.
    frames: VecDeque<(i64, i64, Vec<u8>)>,
    /// The index: when and where each of its clusters is. Read at the first seek.
    cues: Option<Vec<(i64, u64)>>,
}

impl MatroskaSound {
    pub fn new(map: Map, track: SoundTrack) -> MatroskaSound {
        let (window, frames) = (Window::default(), VecDeque::new());
        MatroskaSound { map, track, window, at: map.first_cluster, cluster: 0, frames, cues: None }
    }

    fn read_cues(&self, source: &mut dyn ByteSource) -> Vec<(i64, u64)> {
        let mut head = [0; 16];
        let Some(at) = self.map.cues else { return Vec::new() };
        let n = source.read_at(at, &mut head).min(head.len());
        let Some((CUES, skip, Some(size))) = element(&head[..n]) else { return Vec::new() };
        let from = at.saturating_add(skip as u64);
        let mut data = vec![0; size.min(MAX_CUES).min(source.len().saturating_sub(from)) as usize];
        let n = source.read_at(from, &mut data).min(data.len());
        let find = |data: &[u8], id: u32| elements(data).find(|e| e.0 == id).map(|e| uint(e.1));
        let points = elements(&data[..n]).filter(|e| e.0 == 0xBB);
        let mut cues: Vec<(i64, u64)> = points
            .filter_map(|(_, point)| {
                let time = i64::try_from(find(point, 0xB3)?).ok()?;
                let places = elements(point).filter(|e| e.0 == 0xB7);
                let at = places.filter_map(|p| find(p.1, 0xF1)).min()?.checked_add(self.map.segment)?;
                (at >= self.map.first_cluster && at < self.map.end).then_some((self.map.micros(time), at))
            })
            .collect();
        cues.sort_unstable();
        cues
    }

    /// To a cluster that starts before `target_us`.
    pub fn seek(&mut self, source: &mut dyn ByteSource, target_us: i64) {
        self.frames.clear();
        self.cluster = 0;
        self.at = self.map.first_cluster;
        if target_us <= 0 {
            return;
        }
        if self.cues.is_none() {
            self.cues = Some(self.read_cues(source));
        }
        let cues = self.cues.as_deref().unwrap_or_default();
        if !cues.is_empty() {
            let before = cues.partition_point(|c| c.0 <= target_us);
            self.at = before.checked_sub(1).map_or(self.at, |i| cues[i].1);
            return;
        }
        let map = self.map;
        self.at = bisect(map.first_cluster, map.end.min(source.len()), target_us, |from, until| {
            next_cluster(source, from, until).map(|(time, at)| (map.micros(time), at))
        });
    }

    /// The next frame, after a bounded part of the file.
    pub fn step(&mut self, source: &mut dyn ByteSource, mut elements: u32) -> Step {
        loop {
            if let Some((time_us, duration_us, data)) = self.frames.pop_front() {
                return Step::Sample { time_us, duration_us, data };
            }
            if self.at >= self.map.end {
                return Step::End;
            }
            if elements == 0 {
                return Step::Pending;
            }
            elements -= 1;
            let head = self.window.get(source, self.at, 16, SMALL);
            if head.is_empty() {
                return Step::End;
            }
            let Some((id, skip, size)) = element(head) else {
                self.find_cluster(source);
                continue;
            };
            let body = self.at.saturating_add(skip as u64);
            match (id, size) {
                // (their children one by one)
                (CLUSTER | BLOCK_GROUP, _) => self.at = body,
                (TIMESTAMP, Some(n @ ..=8)) => {
                    let time = self.window.get(source, body, n as usize, SMALL);
                    self.cluster = i64::try_from(uint(&time[..time.len().min(n as usize)])).unwrap_or(0);
                    self.at = body + n;
                }
                (SIMPLE_BLOCK | BLOCK, Some(size)) => {
                    let start = self.window.get(source, body, 8, SMALL);
                    if size <= MAX_BLOCK && vint(start, false).is_some_and(|t| t.0 == self.track.id) {
                        let block = self.window.get(source, body, size as usize, SMALL);
                        let block = block[..block.len().min(size as usize)].to_vec();
                        self.take(&block);
                    }
                    self.at = body.saturating_add(size);
                }
                (_, Some(size)) => self.at = body.saturating_add(size),
                // (nothing else has an unknown size: damage)
                _ => self.find_cluster(source),
            }
        }
    }

    /// Past damage, to the next cluster, no further than a step may read.
    fn find_cluster(&mut self, source: &mut dyn ByteSource) {
        let until = self.at.saturating_add(1 + LARGE as u64);
        self.at = next_cluster(source, self.at + 1, until).map_or(until, |c| c.1);
    }

    /// A block's frames.
    fn take(&mut self, block: &[u8]) -> Option<()> {
        let (_, n) = vint(block, false)?;
        let time = i16::from_be_bytes([*block.get(n)?, *block.get(n + 1)?]);
        let lacing = (block.get(n + 2)? >> 1) & 3;
        let mut time = self.map.micros(self.cluster.saturating_add(time.into())) as f64;
        for frame in laces(lacing, &block[n + 3..])? {
            let data = [&self.track.prefix[..], frame].concat();
            let coding = self.track.coding.filter(|c| *c != Coding::Aac);
            let told = coding.and_then(|c| header(c, &data)).filter(|h| !h.joins).map(|h| h.duration_us());
            let lasts = told.or(self.track.frame_us).unwrap_or(0.0);
            if !data.is_empty() {
                self.frames.push_back((time as i64, lasts as i64, data));
            }
            time += lasts;
        }
        Some(())
    }
}

/// The frames of a block's data.
pub(crate) fn laces(lacing: u8, data: &[u8]) -> Option<Vec<&[u8]>> {
    if lacing == 0 {
        return Some(vec![data]);
    }
    let count = usize::from(*data.first()?);
    let mut rest = &data[1..];
    let mut sizes: Vec<usize> = Vec::new();
    match lacing {
        // (Xiph's: each size as bytes of 255 and the rest)
        1 => {
            for _ in 0..count {
                let n = rest.iter().position(|b| *b != 255)?;
                sizes.push(n * 255 + usize::from(rest[n]));
                rest = &rest[n + 1..];
            }
        }
        // (all as long)
        2 => sizes = vec![rest.len() / (count + 1); count],
        // (EBML's: the first size, then what each differs by)
        _ => {
            let mut last = 0i64;
            for i in 0..count {
                let (v, n) = vint(rest, false)?;
                let v = i64::try_from(v).ok()?;
                last = if i == 0 { v } else { last.checked_add(v - ((1 << (7 * n - 1)) - 1))? };
                sizes.push(usize::try_from(last).ok()?);
                rest = &rest[n..];
            }
        }
    }
    let mut out = Vec::with_capacity(count + 1);
    for size in sizes {
        let (frame, after) = rest.split_at_checked(size)?;
        out.push(frame);
        rest = after;
    }
    out.push(rest);
    Some(out)
}
