//! (stage 18 B) The sound tracks a file's container itself lists, and their coded frames: for an engine whose platform
//! leaves some out (Android's MediaExtractor lists no AC-3, E-AC-3 or DTS track of a Matroska file, no DTS track of an
//! MPEG-TS one and only one sound track of those, and takes MP4's DTS for AAC). Plain Rust, no decoder: what it reads
//! goes to the platform's. `probe_media` reads MPEG-TS through it too.
//!
//! Files may be damaged or hostile: nothing here panics, every loop moves on through the file, every step reads a
//! bounded part of it, and no size a file says is allocated unchecked.

pub(crate) mod frames;
pub(crate) mod matroska;
pub(crate) mod ts;

pub use frames::{Coding, dts_core};
pub(crate) use matroska::Map as MatroskaMap;

use crate::probe::{self, Budget, Input, ProbedAudioTrack};
use kompoz_graphics::video::container::ByteSource;
use matroska::MatroskaSound;
use ts::TsSound;

/// DTS Express, as Media3 names it: DTS-HD without the core a plain DTS decoder plays.
pub const DTS_EXPRESS: &str = "audio/vnd.dts.hd;profile=lbr";

/// How much of a step's file is read before the caller gets to do something else.
const STEP_BYTES: u64 = 2 << 20;
const STEP_ELEMENTS: u32 = 512;
/// Frames ending this long before a seek's target are passed over; those after it warm the decoder up.
const WARM_UP_US: i64 = 100_000;
/// How far before its target a seek starts to look (sound lies apart from the pictures of its time).
const EARLIER_US: i64 = 700_000;

/// A sound track as its container lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundTrack {
    /// The container's number for it: MP4's track ID, Matroska's track number, MPEG-TS's PID.
    pub id: u64,
    /// What `probe_media` tells of it.
    pub track: ProbedAudioTrack,
    /// How its frames are told apart, where they can be given to a decoder as [`SoundReader`] reads them.
    pub coding: Option<Coding>,
    /// The configuration its decoder needs (Android's `csd-0`), empty for none.
    pub config: Vec<u8>,
    /// What was left out of the start of each of its frames.
    pub(crate) prefix: Vec<u8>,
    /// How long each lasts, where the container says.
    pub(crate) frame_us: Option<f64>,
}

/// What kind of file a [`ContainerSound`] is of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundContainer {
    Mp4,
    Matroska,
    MpegTs,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Place {
    Mp4,
    Matroska(MatroskaMap),
    Ts {
        layout: ts::Layout,
        video: Option<u16>,
        /// The first time its picture says, else its sound.
        first: i64,
    },
}

/// A file's sound tracks, in its order.
#[derive(Clone, Debug, PartialEq)]
pub struct ContainerSound {
    pub tracks: Vec<SoundTrack>,
    pub(crate) place: Place,
}

/// How much of a transport stream's start is looked into.
pub(crate) fn scan_limit(budget: &Budget) -> u64 {
    if budget.walk { 8 << 20 } else { 2 << 20 }
}

/// The sound tracks of an MP4, Matroska or MPEG-TS file, spending no more than `budget`; none for another file.
pub fn container_sound(source: &mut dyn ByteSource, budget: Budget) -> Option<ContainerSound> {
    let mut input = Input::new(source, budget);
    match probe::container(&mut input)? {
        SoundContainer::Mp4 => Some(ContainerSound { tracks: probe::mp4_sound(&mut input)?, place: Place::Mp4 }),
        SoundContainer::Matroska => {
            let (tracks, map) = probe::matroska_sound(&mut input)?;
            Some(ContainerSound { tracks, place: Place::Matroska(map) })
        }
        SoundContainer::MpegTs => {
            let scan = ts::scan(&mut input, scan_limit(&budget), 0, &mut |_, _| true)?;
            let video = scan.streams.iter().find(|s| s.kind == ts::Kind::Video);
            let first = video.and_then(|v| v.first).or_else(|| scan.streams.iter().find_map(|s| s.first));
            let place = Place::Ts { layout: scan.layout, video: video.map(|v| v.pid), first: first.unwrap_or(0) };
            Some(ContainerSound { tracks: ts_tracks(&scan.streams), place })
        }
    }
}

/// A transport stream's sound tracks.
pub(crate) fn ts_tracks(streams: &[ts::Stream]) -> Vec<SoundTrack> {
    let sounds = || streams.iter().filter(|s| s.kind == ts::Kind::Audio);
    let only = sounds().count() == 1;
    sounds()
        .map(|s| SoundTrack {
            id: s.pid.into(),
            track: ProbedAudioTrack {
                mime_type: s.mime.map(Into::into),
                channels: s.header.map(|h| h.channels as i32).filter(|c| *c > 0),
                sample_rate: s.header.map(|h| h.rate as i32),
                language: s.language.clone(),
                label: None,
                is_default: only,
            },
            // (one whose data never came, or is scrambled, gives a decoder nothing)
            coding: s.coding.filter(|_| s.header.is_some()),
            config: s.config.clone(),
            ..SoundTrack::default()
        })
        .collect()
}

impl ContainerSound {
    pub fn container(&self) -> SoundContainer {
        match self.place {
            Place::Mp4 => SoundContainer::Mp4,
            Place::Matroska(_) => SoundContainer::Matroska,
            Place::Ts { .. } => SoundContainer::MpegTs,
        }
    }

    /// The time of an MPEG-TS file's own clock (90 kHz ticks) the platform's extractor counts from, going by the first
    /// sample it gives, which it says is heard or shown at `time_us`: a picture (`video`) or sound. MediaExtractor
    /// counts from the first packet it has finished of those it knows, which can't be told from outside, and sound
    /// read here must keep its pictures' time. Without a sample, or where the file hasn't it: the file's first time.
    pub fn clock_zero(&self, source: &mut dyn ByteSource, video: bool, sample: Option<(i64, &[u8])>) -> i64 {
        /// More than the largest first picture.
        const LIMIT: u64 = 16 << 20;
        let Place::Ts { layout, video: pictures, first } = self.place else { return 0 };
        let sounds: Vec<(u16, Coding)> =
            self.tracks.iter().filter_map(|t| Some((u16::try_from(t.id).ok()?, t.coding?))).collect();
        let of = (pictures.filter(|_| video), if video { &[][..] } else { &sounds[..] });
        sample.and_then(|s| ts::zero_by_sample(source, layout, of, s, LIMIT)).unwrap_or(first)
    }
}

/// What a step through a file came to.
pub(crate) enum Step {
    Sample { time_us: i64, duration_us: i64, data: Vec<u8> },
    Pending,
    End,
}

/// Where in `from..to` to start reading for `target`: the last place found whose time isn't past it (else `from`).
/// `probe(at, until)` gives the first time told from `at` on and its place, both before `until`.
pub(crate) fn bisect(from: u64, to: u64, target: i64, mut probe: impl FnMut(u64, u64) -> Option<(i64, u64)>) -> u64 {
    /// Closer than this, reading on costs no more than looking.
    const NEAR: u64 = 512 * 1024;
    /// How far a time is looked for.
    const FAR: u64 = 4 << 20;
    let (mut low, mut high, mut best) = (from, to, from);
    while target > 0 && high.saturating_sub(low) > NEAR {
        let middle = low + (high - low) / 2;
        match probe(middle, high.min(middle.saturating_add(FAR))) {
            Some((time, at)) if time <= target => (low, best) = (at.max(middle), at),
            _ => high = middle,
        }
    }
    best
}

/// A coded frame.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundSample {
    pub time_us: i64,
    pub data: Vec<u8>,
}

/// What [`SoundReader::sample`] has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundNext<'a> {
    Sample(&'a SoundSample),
    /// Nothing yet, after reading a good part of the file: to be asked again.
    Pending,
    End,
}

enum Track {
    Matroska(Box<MatroskaSound>),
    Ts(Box<TsSound>),
}

/// The frames of one sound track of a Matroska or MPEG-TS file, one by one.
pub struct SoundReader<S> {
    source: S,
    track: Track,
    next: Option<SoundSample>,
    /// Frames ending before this are passed over.
    from_us: i64,
}

impl<S: ByteSource> SoundReader<S> {
    /// The track `index` of `sound`, the file read through `source`; `zero` is [`ContainerSound::clock_zero`]'s. None
    /// where its frames can't be read.
    pub fn new(source: S, sound: &ContainerSound, index: usize, zero: i64) -> Option<SoundReader<S>> {
        let t = sound.tracks.get(index)?;
        let coding = t.coding?;
        let track = match sound.place {
            Place::Mp4 => return None,
            Place::Matroska(map) => Track::Matroska(Box::new(MatroskaSound::new(map, t.clone()))),
            Place::Ts { layout, .. } => {
                Track::Ts(Box::new(TsSound::new(layout, u16::try_from(t.id).ok()?, coding, zero)))
            }
        };
        Some(SoundReader { source, track, next: None, from_us: 0 })
    }

    /// Goes to `us`: the next sample is a few frames before the one heard then.
    pub fn seek(&mut self, us: i64) {
        self.next = None;
        self.from_us = us.saturating_sub(WARM_UP_US);
        let target = us.saturating_sub(EARLIER_US);
        match &mut self.track {
            Track::Matroska(t) => t.seek(&mut self.source, target),
            Track::Ts(t) => t.seek(&mut self.source, target),
        }
    }

    /// The sample the reader is at.
    pub fn sample(&mut self) -> SoundNext<'_> {
        // (frames passed over are work too)
        for _ in 0..STEP_ELEMENTS {
            if self.next.is_some() {
                break;
            }
            let step = match &mut self.track {
                Track::Matroska(t) => t.step(&mut self.source, STEP_ELEMENTS),
                Track::Ts(t) => t.step(&mut self.source, STEP_BYTES),
            };
            match step {
                // (sound before the file's start of time isn't heard)
                Step::Sample { time_us, duration_us, data } => {
                    if time_us.saturating_add(duration_us) > self.from_us && time_us >= 0 {
                        self.next = Some(SoundSample { time_us, data });
                    }
                }
                Step::Pending => return SoundNext::Pending,
                Step::End => return SoundNext::End,
            }
        }
        self.next.as_ref().map_or(SoundNext::Pending, SoundNext::Sample)
    }

    /// Past the sample the reader is at.
    pub fn advance(&mut self) {
        self.next = None;
    }
}

#[cfg(test)]
mod tests;
