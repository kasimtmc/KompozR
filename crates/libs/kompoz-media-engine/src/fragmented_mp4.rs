//! (stage 20) Fragmented MP4 written as it is made — what the media transformer's
//! `InAppFragmentedMp4Muxer` writes, so that what is written can be sent before the export ends:
//!
//! - [`FragmentOutput`] — where the pieces go: a file, a stream of the app's (`Write`), or both. It takes the bytes
//!   as a platform's muxer writes them (in order, or a byte stream's writes at positions, an earlier one rewritten)
//!   and hands the stream whole pieces only: the initialization segment (`ftyp` and `moov`), then each fragment
//!   (`moof` and its `mdat`), each in one `write_all` and followed by a `flush`.
//! - [`FragmentedMp4Muxer`] — KompozR's own muxer of encoded samples (Media3's `FragmentedMp4Muxer`): where the
//!   platform's encoders give samples (Android's MediaCodec, GStreamer's encoders on Linux), it writes the
//!   initialization segment as the first sample comes and a fragment each time the video reaches a key frame at
//!   least the fragment's duration after the fragment's start (sound alone: every fragment's duration), as Media3's
//!   does.

use crate::mp4::{self, Sample, TrackConfig, TrackRun};
use crate::types::TrackType;
use std::io::{Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex};

/// Where a fragmented MP4 goes: a file and/or a stream of the app's. Shared by the export and its platform's muxer
/// (clones are the same output).
#[derive(Clone)]
pub struct FragmentOutput(Arc<Mutex<Target>>);

struct Target {
    path: Option<String>,
    file: Option<std::fs::File>,
    stream: Option<Box<dyn Write + Send>>,
    /// Where `pending` starts in the output, and the bytes not yet handed to the stream.
    base: u64,
    pending: Vec<u8>,
    /// Whether the initialization segment was handed on (what comes before the first `moof` is all of it).
    init_sent: bool,
    /// The output's length (its furthest byte written).
    length: u64,
    /// The pieces handed to the stream.
    pieces: u64,
    /// The stream's error, once it refused (said by every write after).
    failed: Option<String>,
}

impl std::fmt::Debug for FragmentOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let t = self.lock();
        f.debug_struct("FragmentOutput").field("path", &t.path).field("stream", &t.stream.is_some()).finish()
    }
}

impl PartialEq for FragmentOutput {
    fn eq(&self, other: &FragmentOutput) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// The end of the box starting at `at` of `data` (its size from its header), none while its header or body isn't
/// all there (a size of 0, "to the end", isn't known until the end).
fn box_end(data: &[u8], at: usize) -> Option<(usize, [u8; 4])> {
    let head = data.get(at..at + 8)?;
    let kind = [head[4], head[5], head[6], head[7]];
    let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
        0 => return None,
        1 => u64::from_be_bytes(data.get(at + 8..at + 16)?.try_into().ok()?),
        n => u64::from(n),
    };
    let end = at.checked_add(usize::try_from(size).ok()?)?;
    (size >= 8 && end <= data.len()).then_some((end, kind))
}

impl Target {
    /// The whole pieces at the start of `pending`'s: up to the end of the `moov` (the initialization segment), up to
    /// the end of each `mdat` after it (a fragment).
    fn ready(&self) -> usize {
        let (mut at, mut cut, mut init) = (0, 0, self.init_sent);
        while let Some((end, kind)) = box_end(&self.pending, at) {
            at = end;
            if (!init && &kind == b"moov") || (init && &kind == b"mdat") {
                cut = end;
                init = true;
            }
        }
        cut
    }

    fn hand_on(&mut self, n: usize) -> Result<(), String> {
        if n == 0 {
            return Ok(());
        }
        let piece: Vec<u8> = self.pending.drain(..n).collect();
        self.base += n as u64;
        self.init_sent = true;
        self.pieces += 1;
        if let Some(stream) = &mut self.stream {
            let sent = stream.write_all(&piece).and_then(|()| stream.flush());
            if let Err(e) = sent {
                let why = format!("the output stream refused a piece: {e}");
                self.failed = Some(why.clone());
                return Err(why);
            }
        }
        Ok(())
    }

    fn write_at(&mut self, position: u64, bytes: &[u8]) -> Result<(), String> {
        if let Some(why) = &self.failed {
            return Err(why.clone());
        }
        if let Some(file) = &mut self.file {
            file.seek(SeekFrom::Start(position))
                .and_then(|_| file.write_all(bytes))
                .map_err(|e| format!("{} can't be written: {e}", self.path.as_deref().unwrap_or("the file")))?;
        }
        self.length = self.length.max(position + bytes.len() as u64);
        // (bytes handed on already can't be taken back: a muxer's rewrite of them reaches the file alone)
        let skip = self.base.saturating_sub(position).min(bytes.len() as u64) as usize;
        let (position, bytes) = (position + skip as u64, &bytes[skip..]);
        if bytes.is_empty() {
            return Ok(());
        }
        let at = (position - self.base) as usize;
        if self.pending.len() < at + bytes.len() {
            self.pending.resize(at + bytes.len(), 0);
        }
        self.pending[at..at + bytes.len()].copy_from_slice(bytes);
        let n = self.ready();
        self.hand_on(n)
    }
}

impl FragmentOutput {
    /// An output to a file at `path` (made, or emptied) and/or to `stream`.
    pub fn create(path: Option<&str>, stream: Option<Box<dyn Write + Send>>) -> Result<FragmentOutput, String> {
        let file = match path {
            Some(p) => Some(std::fs::File::create(p).map_err(|e| format!("{p} can't be written: {e}"))?),
            None => None,
        };
        Ok(FragmentOutput(Arc::new(Mutex::new(Target {
            path: path.map(str::to_string),
            file,
            stream,
            base: 0,
            pending: Vec::new(),
            init_sent: false,
            length: 0,
            pieces: 0,
            failed: None,
        }))))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Target> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The file it writes, if any.
    pub fn path(&self) -> Option<String> {
        self.lock().path.clone()
    }

    /// Bytes after what was written (a whole piece, or a part of the output: handed on as its pieces complete).
    pub fn write(&self, bytes: &[u8]) -> Result<(), String> {
        let mut t = self.lock();
        let end = t.length;
        t.write_at(end, bytes)
    }

    /// Bytes at `position` of the output, as a byte stream's write (after the end, or rewriting what was written).
    pub fn write_at(&self, position: u64, bytes: &[u8]) -> Result<(), String> {
        self.lock().write_at(position, bytes)
    }

    /// The output's length so far.
    pub fn len(&self) -> u64 {
        self.lock().length
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Why the stream refused a piece, if it did (what fails the export then is the output's, not an encoder's).
    pub fn failure(&self) -> Option<String> {
        self.lock().failed.clone()
    }

    /// The pieces handed to the stream so far (the initialization segment counts).
    pub fn pieces(&self) -> u64 {
        self.lock().pieces
    }

    /// The end: what is left handed on (whatever it is), the file flushed; its length.
    pub fn finish(&self) -> Result<u64, String> {
        let mut t = self.lock();
        if let Some(why) = &t.failed {
            return Err(why.clone());
        }
        let n = t.pending.len();
        t.hand_on(n)?;
        if let Some(file) = &mut t.file {
            file.flush().map_err(|e| format!("the file couldn't be finished: {e}"))?;
        }
        t.file = None;
        Ok(t.length)
    }

    /// Given up: the file deleted, nothing more handed on.
    pub fn abandon(&self) {
        let mut t = self.lock();
        t.file = None;
        t.pending.clear();
        t.stream = None;
        if let Some(p) = &t.path {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// The time of `us` in `timescale` units (rounded: whole units).
fn units(us: i64, timescale: u32) -> u64 {
    ((us.max(0) as i128 * i128::from(timescale) + 500_000) / 1_000_000) as u64
}

/// One sample waiting for its fragment.
struct Pending {
    data: Vec<u8>,
    time_us: i64,
    key: bool,
}

struct Track {
    config: TrackConfig,
    pending: Vec<Pending>,
    /// The last sample's duration written (the next fragment's last sample takes it where nothing follows).
    last_duration: u32,
}

/// KompozR's fragmented MP4 muxer of encoded samples (Media3's `FragmentedMp4Muxer`): tracks added, then samples in
/// each track's decode order; the pieces into its [`FragmentOutput`].
pub struct FragmentedMp4Muxer {
    output: FragmentOutput,
    fragment_duration_us: i64,
    tracks: Vec<Track>,
    video: Option<usize>,
    started: bool,
    sequence: u32,
}

impl FragmentedMp4Muxer {
    /// Media3's `FragmentedMp4Muxer.DEFAULT_FRAGMENT_DURATION_MS`, in µs.
    pub const DEFAULT_FRAGMENT_DURATION_US: i64 = 2_000_000;

    /// A muxer into `output`, fragments of at least `fragment_duration_us` (0 or less: the default, 2 s).
    pub fn new(output: FragmentOutput, fragment_duration_us: i64) -> FragmentedMp4Muxer {
        FragmentedMp4Muxer {
            output,
            fragment_duration_us: if fragment_duration_us > 0 {
                fragment_duration_us
            } else {
                Self::DEFAULT_FRAGMENT_DURATION_US
            },
            tracks: Vec::new(),
            video: None,
            started: false,
            sequence: 1,
        }
    }

    /// A track (its id the next one: 1, 2, …), before the first sample; its index for
    /// [`write_sample`](Self::write_sample).
    pub fn add_track(&mut self, mut config: TrackConfig) -> Result<usize, String> {
        if self.started {
            return Err("a track added after the first sample".into());
        }
        config.id = self.tracks.len() as u32 + 1;
        if config.kind == TrackType::VIDEO && self.video.is_none() {
            self.video = Some(self.tracks.len());
        }
        self.tracks.push(Track { config, pending: Vec::new(), last_duration: 0 });
        Ok(self.tracks.len() - 1)
    }

    /// A sample of `track` (an access unit as MP4 holds it: H.264's and HEVC's NAL units length-prefixed) presented
    /// at `time_us`, a key frame (a sync sample) or not; in decode order.
    pub fn write_sample(&mut self, track: usize, data: &[u8], time_us: i64, key: bool) -> Result<(), String> {
        if track >= self.tracks.len() {
            return Err(format!("no track {track}"));
        }
        if !self.started {
            let configs: Vec<TrackConfig> = self.tracks.iter().map(|t| t.config.clone()).collect();
            self.output.write(&mp4::init_segment(&configs))?;
            self.started = true;
        }
        let time_us = time_us.max(0);
        let video = self.video == Some(track);
        // A fragment ends where the video reaches a key frame its duration after the fragment's start (sound alone:
        // where a track's waiting samples span its duration). (A twentieth short counts: a key frame each fragment
        // duration falls on a picture's time, rounded — 15 pictures at 30 fps are 499 995 µs.)
        if video
            && key
            && let Some(first) = self.tracks[track].pending.first()
            && time_us - first.time_us >= self.fragment_duration_us - self.fragment_duration_us / 20
        {
            self.flush(Some(time_us), false)?;
        }
        let key = key || self.tracks[track].config.kind != TrackType::VIDEO;
        self.tracks[track].pending.push(Pending { data: data.to_vec(), time_us, key });
        if self.video.is_none() {
            let span = |t: &Track| match (t.pending.first(), t.pending.last()) {
                (Some(a), Some(b)) => b.time_us - a.time_us,
                _ => 0,
            };
            if self.tracks.iter().any(|t| span(t) >= self.fragment_duration_us) {
                self.flush(None, false)?;
            }
        }
        Ok(())
    }

    /// A fragment of what waits: the video's samples (the next key frame at `cut_us`), the sound's but its last (its
    /// duration known by the next one) unless at the end.
    fn flush(&mut self, cut_us: Option<i64>, end: bool) -> Result<(), String> {
        let mut runs = Vec::new();
        for (i, t) in self.tracks.iter_mut().enumerate() {
            let video = self.video == Some(i);
            let keep = if video || end { 0 } else { 1 };
            if t.pending.len() <= keep {
                continue;
            }
            let next_us = if video { cut_us } else { (!end).then(|| t.pending.last().map(|p| p.time_us)).flatten() };
            let taken: Vec<Pending> = t.pending.drain(..t.pending.len() - keep).collect();
            let scale = t.config.timescale;
            // Decode times: the presentation times in order (pictures reordered by B-frames decoded at the times
            // they are shown in order, each shown at its own: a composition offset, negative where it comes first).
            let mut order: Vec<u64> = taken.iter().map(|p| units(p.time_us, scale)).collect();
            order.sort_unstable();
            let mut samples = Vec::with_capacity(taken.len());
            for (k, p) in taken.into_iter().enumerate() {
                let next = match order.get(k + 1) {
                    Some(n) => Some(*n),
                    None => next_us.map(|n| units(n, scale)),
                };
                let duration = match next {
                    Some(n) => n.saturating_sub(order[k]).min(u64::from(u32::MAX)) as u32,
                    None => t.last_duration,
                };
                t.last_duration = duration;
                let shown = units(p.time_us, scale) as i64;
                samples.push(Sample {
                    duration,
                    key: p.key,
                    composition_offset: (shown - order[k] as i64).clamp(i64::from(i32::MIN), i64::from(i32::MAX))
                        as i32,
                    data: p.data,
                });
            }
            runs.push(TrackRun { track_id: t.config.id, base_decode_time: order[0], samples });
        }
        if runs.is_empty() {
            return Ok(());
        }
        let piece = mp4::fragment(self.sequence, &runs);
        self.sequence += 1;
        self.output.write(&piece)
    }

    /// The end: what waits written as the last fragment, the output finished; its length.
    pub fn finish(mut self) -> Result<u64, String> {
        if !self.started {
            return Err("nothing was written".into());
        }
        self.flush(None, true)?;
        self.output.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mp4::{Codec, avc_config, boxes, decode_times, find};

    /// A stream of the test's: the pieces as they came.
    #[derive(Clone, Default)]
    struct Pieces(Arc<Mutex<Vec<Vec<u8>>>>);

    impl Write for Pieces {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().push(buf.to_vec());
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn kinds(data: &[u8]) -> Vec<String> {
        boxes(data).iter().map(|b| String::from_utf8_lossy(&b.kind).into_owned()).collect()
    }

    /// A `trun`'s samples of a fragment's track fragment `index`: (duration, flags, composition offset).
    fn trun(fragment: &[u8], index: usize) -> Vec<(u32, u32, i32)> {
        let moof = find(fragment, b"moof").unwrap();
        let traf = boxes(moof.body).into_iter().filter(|b| &b.kind == b"traf").nth(index).unwrap();
        let trun = find(traf.body, b"trun").unwrap().body;
        let be = |at: usize| u32::from_be_bytes(trun[at..at + 4].try_into().unwrap());
        (0..be(4) as usize).map(|i| (be(12 + i * 16), be(20 + i * 16), be(24 + i * 16) as i32)).collect()
    }

    #[test]
    fn the_stream_gets_whole_pieces_however_the_bytes_come() {
        let init = mp4::init_segment(&[TrackConfig::audio(1, Codec::Aac { config: vec![0x11, 0x90] }, 48_000, 2)]);
        let f1 = mp4::fragment(1, &[TrackRun { track_id: 1, base_decode_time: 0, samples: vec![Sample::default()] }]);
        let f2 = mp4::fragment(2, &[TrackRun { track_id: 1, base_decode_time: 1024, samples: vec![] }]);
        let all: Vec<u8> = [init.clone(), f1.clone(), f2.clone()].concat();
        let dir = std::env::temp_dir().join(format!("kompoz-fragments-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bytes.mp4");
        let stream = Pieces::default();
        let out = FragmentOutput::create(Some(path.to_str().unwrap()), Some(Box::new(stream.clone()))).unwrap();
        // (in bits of 7 bytes, as a byte stream might write them)
        for chunk in all.chunks(7) {
            out.write(chunk).unwrap();
        }
        assert_eq!(*stream.0.lock().unwrap(), vec![init.clone(), f1.clone(), f2.clone()]);
        assert_eq!(out.finish().unwrap(), all.len() as u64);
        assert_eq!(std::fs::read(&path).unwrap(), all);

        // A muxer writing a box's size after its body (a placeholder of 0, "to the end", then the size): nothing
        // handed on until it is known; a rewrite of what was handed on reaches the file alone.
        let stream = Pieces::default();
        let out = FragmentOutput::create(Some(path.to_str().unwrap()), Some(Box::new(stream.clone()))).unwrap();
        out.write(&init).unwrap();
        let mut placeholder = f1.clone();
        let mdat = find(&f1, b"mdat").unwrap().offset;
        placeholder[mdat..mdat + 4].copy_from_slice(&[0, 0, 0, 0]);
        out.write(&placeholder).unwrap();
        assert_eq!(stream.0.lock().unwrap().len(), 1);
        out.write_at((init.len() + mdat) as u64, &f1[mdat..mdat + 4]).unwrap();
        assert_eq!(*stream.0.lock().unwrap(), vec![init.clone(), f1.clone()]);
        out.write_at(0, b"\0\0\0\x20").unwrap();
        assert_eq!(stream.0.lock().unwrap().len(), 2);
        // (what is left at the end handed on as it is: an index after the last fragment)
        out.write(b"\0\0\0\x08free").unwrap();
        out.finish().unwrap();
        assert_eq!(stream.0.lock().unwrap().last().unwrap(), b"\0\0\0\x08free");

        // A stream that refuses: the export's error, said again by every write after.
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "gone"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let out = FragmentOutput::create(None, Some(Box::new(Broken))).unwrap();
        assert!(out.write(&init).unwrap_err().contains("gone"));
        assert!(out.write(&f1).is_err() && out.finish().is_err());

        // Given up: the file deleted.
        let out = FragmentOutput::create(Some(path.to_str().unwrap()), None).unwrap();
        out.write(&init).unwrap();
        out.abandon();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fragments_start_at_key_frames_their_duration_apart_with_their_sound() {
        let stream = Pieces::default();
        let out = FragmentOutput::create(None, Some(Box::new(stream.clone()))).unwrap();
        let mut m = FragmentedMp4Muxer::new(out.clone(), 1_000_000);
        let avc = Codec::Avc { config: avc_config(&[0x67, 0x42, 0xc0, 0x14], &[&[0x68, 0xce]]) };
        let v = m.add_track(TrackConfig::video(9, avc, 64, 48)).unwrap();
        let a = m.add_track(TrackConfig::audio(9, Codec::Aac { config: vec![0x11, 0x90] }, 48_000, 2)).unwrap();
        // 3 s at 30 fps, a key frame each half second; sound in 1024-frame packets alongside.
        let mut audio_us = 0i64;
        for frame in 0..90i64 {
            let t = frame * 1_000_000 / 30;
            while audio_us <= t {
                m.write_sample(a, &[0xaa; 4], audio_us, true).unwrap();
                audio_us += 21_333;
            }
            m.write_sample(v, &[0, 0, 0, 1, 0x65], t, frame % 15 == 0).unwrap();
        }
        assert!(m.add_track(TrackConfig::audio(3, Codec::Mp3, 44_100, 1)).is_err());
        m.finish().unwrap();
        let pieces = stream.0.lock().unwrap().clone();
        // The initialization segment, then fragments of 1 s: 0–1, 1–2, 2–3 s.
        assert_eq!(kinds(&pieces[0]), ["ftyp", "moov"]);
        assert_eq!(mp4::init_tracks(&pieces[0]), [(1, 90_000, *b"vide"), (2, 48_000, *b"soun")]);
        assert_eq!(pieces.len(), 4, "{:?}", pieces.iter().map(|p| kinds(p)).collect::<Vec<_>>());
        for (i, p) in pieces[1..].iter().enumerate() {
            assert_eq!(kinds(p), ["moof", "mdat"]);
            let times = decode_times(p);
            assert_eq!(times[0], (1, i as u64 * 90_000), "fragment {i}");
            let video = trun(p, 0);
            assert_eq!(video.len(), 30);
            // (the key frames sync samples — the first, and the one half way, too soon for a fragment —, the others
            // not)
            for (k, s) in video.iter().enumerate() {
                assert_eq!(s.1, if k % 15 == 0 { 0x0200_0000 } else { 0x0101_0000 }, "picture {k}");
            }
            // (every picture 1/30 s, the last one up to the next fragment's key frame; times are whole units)
            assert_eq!(video.iter().map(|s| s.0 as u64).sum::<u64>(), 90_000);
        }
        // The sound follows on: each fragment's from where the last one's ended.
        let mut end = 0u64;
        for p in &pieces[1..] {
            let (_, start) = decode_times(p)[1];
            assert_eq!(start, end);
            end = start + trun(p, 1).iter().map(|s| u64::from(s.0)).sum::<u64>();
        }
        assert_eq!(out.pieces(), 4);
    }

    #[test]
    fn pictures_out_of_order_are_decoded_in_order_and_shown_at_their_times() {
        let stream = Pieces::default();
        let out = FragmentOutput::create(None, Some(Box::new(stream.clone()))).unwrap();
        let mut m = FragmentedMp4Muxer::new(out.clone(), 0);
        let avc = Codec::Avc { config: avc_config(&[0x67, 0x64, 0, 0x1f], &[&[0x68]]) };
        let v = m.add_track(TrackConfig::video(1, avc, 16, 16)).unwrap();
        // I0 P3 B1 B2 (decode order), 10 ms apart as shown.
        for (t, key) in [(0, true), (30_000, false), (10_000, false), (20_000, false)] {
            m.write_sample(v, &[1], t, key).unwrap();
        }
        m.finish().unwrap();
        let pieces = stream.0.lock().unwrap().clone();
        assert_eq!(pieces.len(), 2);
        // Decoded at 0, 10, 20, 30 ms; shown at 0, 30, 10, 20 ms (offsets in 90 kHz units; the last picture as long
        // as the one before it).
        assert_eq!(trun(&pieces[1], 0), [(900, 0x0200_0000, 0), (900, 0x0101_0000, 1800), (900, 0x0101_0000, -900), (
            900,
            0x0101_0000,
            -900
        )]);
        assert_eq!(out.len(), (pieces[0].len() + pieces[1].len()) as u64);
    }

    #[test]
    fn sound_alone_is_cut_by_duration_and_nothing_written_is_an_error() {
        let stream = Pieces::default();
        let out = FragmentOutput::create(None, Some(Box::new(stream.clone()))).unwrap();
        let mut m = FragmentedMp4Muxer::new(out, 500_000);
        let a = m.add_track(TrackConfig::audio(1, Codec::Opus { config: mp4::opus_config(2, 312, 48_000) }, 48_000, 2));
        let a = a.unwrap();
        for i in 0..100i64 {
            m.write_sample(a, &[0x55; 3], i * 20_000, false).unwrap();
        }
        m.finish().unwrap();
        let pieces = stream.0.lock().unwrap().clone();
        // 2 s of 20 ms packets in fragments of 0.5 s (a packet carried into the next to know its duration).
        assert_eq!(pieces.len(), 1 + 4);
        let moov = find(&pieces[0], b"moov").unwrap();
        assert!(moov.body.windows(4).any(|w| w == b"dOps") && moov.body.windows(4).any(|w| w == b"Opus"));
        let mut end = 0u64;
        for p in &pieces[1..] {
            let (_, start) = decode_times(p)[0];
            assert_eq!(start, end);
            let samples = trun(p, 0);
            assert!(samples.iter().all(|s| s.0 == 960 && s.1 == 0x0200_0000), "{samples:?}");
            end = start + samples.len() as u64 * 960;
        }
        assert_eq!(end, 100 * 960);
        let m = FragmentedMp4Muxer::new(FragmentOutput::create(None, None).unwrap(), 0);
        assert!(m.finish().is_err());
    }
}
