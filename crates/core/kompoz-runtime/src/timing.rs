//! (stage 20) Where a frame's time goes inside its phases: timers around the parts that can stall the first frames
//! (the system's fonts scanned, font files read, text shaped and broken into lines, glyphs rasterized and hinted,
//! paths split into edges, pipelines made or waited for, the window and the GPU device made). Off unless asked
//! for ([`set_enabled`]: the app core turns them on with `KOMPOZ_PROFILE=1` or `KOMPOZ_FRAME_TIMES=1`); off, a
//! timer is one relaxed load.
//!
//! Each part's time and count add up across the process's threads until [`take`] takes them (the app core does
//! once per frame, logging what the frame's parts took). A part can run inside another (the hinter inside glyphs,
//! shaping inside text layout): each is its own total, not subtracted from the one around it.

use crate::clock::Instant;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// A part of the work timed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Part {
    /// The platform's window opened.
    Window,
    /// The GPU device made (the instance, the adapter chosen, the device and its queues, the swapchain).
    Device,
    /// The system's fonts listed (fontconfig, CoreText, DirectWrite through fontique) and its fallback chain read,
    /// on the thread that lays out text — or, scanned ahead, the time it waited for the scan.
    FontScan,
    /// The system's fonts scanned ahead, on a thread of their own as the app starts (beside the window and the GPU
    /// device).
    FontScanAhead,
    /// Font files read and parsed (a family's faces, a face's tables).
    FontFiles,
    /// The fonts for a text's runs chosen (families, fallback by script and language).
    FontMatch,
    /// Text laid out: its paragraph's intrinsics (runs, shaping, line-break opportunities) and its lines.
    TextLayout,
    /// Runs shaped (harfrust), those the shape cache didn't have.
    Shaping,
    /// Text split into words, graphemes and line-break opportunities (ICU4X's segmenters).
    Segmenting,
    /// Glyphs rasterized (outlines scaled, hinted, filled), those the glyph cache didn't have.
    Glyphs,
    /// The hinter: a face's hinting prepared (the autohinter's styles and metrics, a TrueType font's programs) and
    /// glyphs hinted.
    Hinter,
    /// Paths split into contours and edges (flattened), for their coverage masks.
    PathSplit,
    /// Pipelines made on the frame's thread (not taken made from the warming).
    Pipelines,
    /// The frame's thread waiting for a pipeline the warming was making.
    PipelineWait,
    /// Pipelines made ahead on the warming threads (not on the frame's thread: alongside it).
    PipelinesAhead,
}

impl Part {
    /// Every part, in the order they are logged.
    pub const ALL: [Part; 15] = [
        Part::Window,
        Part::Device,
        Part::FontScan,
        Part::FontScanAhead,
        Part::FontFiles,
        Part::FontMatch,
        Part::TextLayout,
        Part::Shaping,
        Part::Segmenting,
        Part::Glyphs,
        Part::Hinter,
        Part::PathSplit,
        Part::Pipelines,
        Part::PipelineWait,
        Part::PipelinesAhead,
    ];

    /// Its name in the log.
    pub fn name(self) -> &'static str {
        match self {
            Part::Window => "window",
            Part::Device => "device",
            Part::FontScan => "font-scan",
            Part::FontScanAhead => "font-scan-ahead",
            Part::FontFiles => "font-files",
            Part::FontMatch => "font-match",
            Part::TextLayout => "text-layout",
            Part::Shaping => "shaping",
            Part::Segmenting => "segmenting",
            Part::Glyphs => "glyphs",
            Part::Hinter => "hinter",
            Part::PathSplit => "path-split",
            Part::Pipelines => "pipelines",
            Part::PipelineWait => "pipeline-wait",
            Part::PipelinesAhead => "pipelines-ahead",
        }
    }
}

const PARTS: usize = Part::ALL.len();

static ENABLED: AtomicBool = AtomicBool::new(false);
static NANOS: [AtomicU64; PARTS] = [const { AtomicU64::new(0) }; PARTS];
static COUNTS: [AtomicU32; PARTS] = [const { AtomicU32::new(0) }; PARTS];

/// Turns the timers on or off (for the whole process).
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

/// Whether the timers are on.
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// A part timed until the timer is dropped (nothing when the timers are off).
#[must_use = "the part is timed until this is dropped"]
pub struct Timer(Option<(Part, Instant)>);

impl Drop for Timer {
    fn drop(&mut self) {
        if let Some((part, start)) = self.0.take() {
            add(part, start.elapsed().as_nanos() as u64);
        }
    }
}

/// Times `part` until the returned timer is dropped.
pub fn start(part: Part) -> Timer {
    Timer(enabled().then(|| (part, Instant::now())))
}

/// Times `part` while `f` runs.
pub fn time<R>(part: Part, f: impl FnOnce() -> R) -> R {
    let _timer = start(part);
    f()
}

/// Adds `nanos` and one to `part`'s totals (a time measured elsewhere).
pub fn add(part: Part, nanos: u64) {
    NANOS[part as usize].fetch_add(nanos, Ordering::Relaxed);
    COUNTS[part as usize].fetch_add(1, Ordering::Relaxed);
}

/// The totals since the last take (each part that ran: its nanoseconds and how many times), the totals zeroed.
pub fn take() -> Vec<(Part, u64, u32)> {
    Part::ALL
        .iter()
        .filter_map(|&part| {
            let count = COUNTS[part as usize].swap(0, Ordering::Relaxed);
            let nanos = NANOS[part as usize].swap(0, Ordering::Relaxed);
            (count > 0).then_some((part, nanos, count))
        })
        .collect()
}

/// The totals as a log line's words: `font-scan 12.31 (1) shaping 0.80 (4) …` (ms, and the count).
pub fn describe(parts: &[(Part, u64, u32)]) -> String {
    let words: Vec<String> = parts
        .iter()
        .map(|(part, nanos, count)| format!("{} {:.2} ({count})", part.name(), *nanos as f64 / 1e6))
        .collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_add_up_until_taken() {
        // (One test: the totals are the process's.)
        set_enabled(false);
        drop(start(Part::Shaping));
        assert!(take().is_empty(), "off: nothing timed");
        set_enabled(true);
        time(Part::Shaping, || ());
        time(Part::Shaping, || ());
        add(Part::Glyphs, 2_500_000);
        let taken = take();
        assert_eq!(taken.iter().map(|(p, _, c)| (*p, *c)).collect::<Vec<_>>(), [(Part::Shaping, 2), (Part::Glyphs, 1)]);
        assert!(describe(&taken).ends_with("glyphs 2.50 (1)"), "{}", describe(&taken));
        assert!(take().is_empty(), "taken: zeroed");
        set_enabled(false);
    }
}
