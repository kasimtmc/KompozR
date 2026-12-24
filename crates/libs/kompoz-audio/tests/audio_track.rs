//! An AudioTrack on the headless recorder (the test moves the output's time): writes of each kind and encoding, the
//! buffer's limit, an underrun's silence, pause, flush, stop, release, blocking writes from another thread, the
//! volume, a frame's bytes split between writes, an output that goes opened again, the builder's errors.

use kompoz_audio::device::{self, OutputBackend, OutputConfig, OutputDevice, OutputFormat, RecordingOutput, Render};
use kompoz_audio::{
    AudioAttributes, AudioAttributesBuilder, AudioFormat, AudioFormatBuilder, AudioTimestamp, AudioTrack,
    AudioTrackBuilder, AudioTrackError,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A recorder on this thread.
fn recorder() -> RecordingOutput {
    let rec = RecordingOutput::new();
    device::set_output_backend(Some(Arc::new(rec.clone())));
    rec
}

/// Konrul's track: 48 kHz mono 16-bit, three 200 ms chunks of buffer.
fn konrul() -> AudioTrack {
    AudioTrackBuilder()
        .set_audio_attributes(
            AudioAttributesBuilder()
                .set_usage(AudioAttributes::USAGE_MEDIA)
                .set_content_type(AudioAttributes::CONTENT_TYPE_MOVIE)
                .build(),
        )
        .set_audio_format(
            AudioFormatBuilder()
                .set_sample_rate(48_000)
                .set_channel_mask(AudioFormat::CHANNEL_OUT_MONO)
                .set_encoding(AudioFormat::ENCODING_PCM_16BIT)
                .build(),
        )
        .set_buffer_size_in_bytes(3 * 19_200)
        .set_transfer_mode(AudioTrack::MODE_STREAM)
        .set_stream_name("Telefon medya sesi")
        .try_build()
        .expect("a track")
}

/// `frames` frames of 16-bit mono, each its index (from `from`) as the sample.
fn chunk(from: i16, frames: usize) -> Vec<u8> {
    (0..frames).flat_map(|i| (from.wrapping_add(i as i16)).to_le_bytes()).collect()
}

fn s16(v: i16) -> f32 {
    f32::from(v) / 32768.0
}

fn writes_play_in_order_and_an_underrun_is_silence() {
    let rec = recorder();
    let track = konrul();
    let out = rec.last().expect("an output");
    assert_eq!(out.config.name, "Telefon medya sesi");
    assert_eq!(out.config.media_role(), Some("video"));
    assert_eq!(out.format, OutputFormat { sample_rate: 48_000, channels: 1 });
    assert_eq!((track.state(), track.play_state()), (AudioTrack::STATE_INITIALIZED, AudioTrack::PLAYSTATE_STOPPED));
    assert_eq!((track.buffer_capacity_in_frames(), track.buffer_size_in_frames()), (28_800, 28_800));
    // (written before it plays: kept)
    let a = chunk(1, 9600);
    assert_eq!(track.write_with_mode(&a, 0, a.len() as i32, AudioTrack::WRITE_NON_BLOCKING), 19_200);
    rec.advance(100);
    assert!(rec.last().unwrap().samples.is_empty());
    track.play();
    assert_eq!(track.play_state(), AudioTrack::PLAYSTATE_PLAYING);
    rec.advance(9000);
    assert_eq!(track.playback_head_position(), 9000);
    let s = rec.last().unwrap().samples;
    assert_eq!((s[0], s[8999]), (s16(1), s16(9000)));
    // (the rest, then silence: an underrun, the output still running)
    rec.advance(1000);
    let s = rec.last().unwrap().samples;
    assert_eq!(s[9599], s16(9600));
    assert!(s[9600..].iter().all(|&v| v == 0.0));
    assert!(rec.last().unwrap().running);
    assert_eq!((track.playback_head_position(), track.underrun_count()), (9600, 1));
    // (frames again, then dry again: a second underrun; silence while dry doesn't count again)
    let b = chunk(100, 480);
    assert_eq!(track.write(&b, 0, b.len() as i32), 960);
    rec.advance(480);
    rec.advance(480);
    rec.advance(480);
    let s = rec.last().unwrap().samples;
    assert_eq!(s[10_000], s16(100));
    assert_eq!(track.underrun_count(), 2);
    let mut ts = AudioTimestamp::default();
    assert!(track.get_timestamp(&mut ts));
    assert!(ts.frame_position <= 10_080 && ts.nano_time > 0, "{ts:?}");
    device::set_output_backend(None);
}

fn the_buffer_holds_what_it_was_built_for() {
    let rec = recorder();
    let track = konrul();
    let c = chunk(0, 9600);
    // (three chunks fit, a fourth doesn't: a non-blocking write takes nothing of it)
    for _ in 0..3 {
        assert_eq!(track.write_with_mode(&c, 0, c.len() as i32, AudioTrack::WRITE_NON_BLOCKING), 19_200);
    }
    assert_eq!(track.write_with_mode(&c, 0, c.len() as i32, AudioTrack::WRITE_NON_BLOCKING), 0);
    track.play();
    rec.advance(1000);
    assert_eq!(track.write_with_mode(&c, 0, c.len() as i32, AudioTrack::WRITE_NON_BLOCKING), 2000);
    // (the buffer made smaller: at least two 10 ms periods, at most its capacity)
    assert_eq!(track.set_buffer_size_in_frames(10), 960);
    assert_eq!(track.set_buffer_size_in_frames(1_000_000), 28_800);
    assert_eq!(track.set_buffer_size_in_frames(-1), AudioTrack::ERROR_BAD_VALUE);
    // (bad slices and modes)
    assert_eq!(track.write_with_mode(&c, 10, c.len() as i32, 0), AudioTrack::ERROR_BAD_VALUE);
    assert_eq!(track.write_with_mode(&c, 0, 2, 7), AudioTrack::ERROR_BAD_VALUE);
    assert_eq!(track.write_with_mode(&[0.0f32], 0, 1, 0), AudioTrack::ERROR_INVALID_OPERATION);
    device::set_output_backend(None);
}

fn a_blocking_write_waits_for_room() {
    let rec = recorder();
    let track = konrul();
    track.play();
    let writer = {
        let track = track.clone();
        std::thread::spawn(move || {
            let c = chunk(0, 9600);
            (0..5).map(|_| track.write(&c, 0, c.len() as i32)).collect::<Vec<_>>()
        })
    };
    // (five chunks into a buffer of three: the writer waits until two have played)
    std::thread::sleep(Duration::from_millis(100));
    assert!(!writer.is_finished());
    for _ in 0..40 {
        rec.advance(480);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(writer.join().unwrap(), [19_200; 5]);
    // (a write waiting as the track is released returns)
    track.pause();
    let c = chunk(0, 9600);
    while track.write_with_mode(&c, 0, c.len() as i32, AudioTrack::WRITE_NON_BLOCKING) > 0 {}
    let waiting = {
        let track = track.clone();
        std::thread::spawn(move || {
            let c = chunk(0, 9600);
            track.write(&c, 0, c.len() as i32)
        })
    };
    std::thread::sleep(Duration::from_millis(100));
    track.release();
    assert_eq!(waiting.join().unwrap(), AudioTrack::ERROR_INVALID_OPERATION);
    device::set_output_backend(None);
}

fn pause_keeps_flush_drops_stop_plays_out() {
    let rec = recorder();
    let track = konrul();
    let c = chunk(1, 4800);
    track.write(&c, 0, c.len() as i32);
    track.play();
    rec.advance(1000);
    // (paused: nothing pulled, what was written kept)
    track.pause();
    assert_eq!(track.play_state(), AudioTrack::PLAYSTATE_PAUSED);
    assert!(!rec.last().unwrap().running);
    rec.advance(1000);
    assert_eq!(rec.last().unwrap().pulled_frames, 1000);
    track.play();
    rec.advance(1000);
    assert_eq!(rec.last().unwrap().samples[1000], s16(1001));
    // (a flush while playing does nothing; paused, it drops what is written and the head starts again)
    track.flush();
    assert_eq!(track.playback_head_position(), 2000);
    track.pause();
    track.flush();
    assert_eq!(track.playback_head_position(), 0);
    assert_eq!(rec.last().unwrap().flushes, 1);
    track.play();
    rec.advance(100);
    assert!(rec.last().unwrap().samples[2000..].iter().all(|&v| v == 0.0));
    // (stopped while playing: what was written plays out, then the output stops)
    let d = chunk(500, 300);
    track.write(&d, 0, d.len() as i32);
    track.stop();
    assert_eq!(track.play_state(), AudioTrack::PLAYSTATE_STOPPED);
    rec.advance(200);
    rec.advance(200);
    let s = rec.last().unwrap().samples;
    assert_eq!((s[2100], s[2399]), (s16(500), s16(799)));
    assert_eq!(track.play_state(), AudioTrack::PLAYSTATE_STOPPED);
    assert!(!rec.last().unwrap().running);
    // (playing again after a stop: the head from 0)
    track.write(&d, 0, d.len() as i32);
    track.play();
    rec.advance(100);
    assert_eq!(track.playback_head_position(), 100);
    // (a paused track stopped drops what it holds)
    track.pause();
    track.stop();
    track.play();
    rec.advance(100);
    assert_eq!(track.playback_head_position(), 0);
    device::set_output_backend(None);
}

fn release_closes_the_output() {
    let rec = recorder();
    let track = konrul();
    track.play();
    track.release();
    let out = rec.last().unwrap();
    assert!(out.closed && !out.running);
    assert_eq!(track.state(), AudioTrack::STATE_UNINITIALIZED);
    let c = chunk(0, 10);
    assert_eq!(track.write(&c, 0, c.len() as i32), AudioTrack::ERROR_INVALID_OPERATION);
    track.play();
    assert_eq!(track.play_state(), AudioTrack::PLAYSTATE_STOPPED);
    // (the last handle dropped releases too)
    let other = konrul();
    drop(other);
    assert!(rec.last().unwrap().closed);
    device::set_output_backend(None);
}

fn each_encoding_and_channel_count_plays() {
    let rec = recorder();
    let format = |encoding, mask| {
        AudioFormatBuilder().set_sample_rate(44_100).set_channel_mask(mask).set_encoding(encoding).build()
    };
    // (16-bit stereo: shorts)
    let t = AudioTrackBuilder().set_audio_format(format(2, AudioFormat::CHANNEL_OUT_STEREO)).try_build().unwrap();
    assert_eq!(rec.last().unwrap().format.channels, 2);
    assert_eq!(t.write_with_mode(&[16_384i16, -16_384, 1], 0, 3, AudioTrack::WRITE_NON_BLOCKING), 2);
    t.play();
    rec.advance(2);
    assert_eq!(rec.last().unwrap().samples, [0.5, -0.5, 0.0, 0.0]);
    // (floats, 5.1 mixed into two)
    let t = AudioTrackBuilder().set_audio_format(format(4, AudioFormat::CHANNEL_OUT_5POINT1)).try_build().unwrap();
    assert_eq!(rec.last().unwrap().format.channels, 2);
    assert_eq!(t.write_with_mode(&[1.0f32, 0.0, 0.0, 0.0, 0.0, 0.0], 0, 6, AudioTrack::WRITE_BLOCKING), 6);
    assert_eq!(t.write(&[0i16], 0, 1), AudioTrack::ERROR_INVALID_OPERATION);
    t.play();
    rec.advance(1);
    let s = rec.last().unwrap().samples;
    assert!(s[0] > 0.0 && s[1] == 0.0, "{s:?}");
    // (24-bit packed bytes, a frame's bytes split between writes; the volume)
    let t = AudioTrackBuilder().set_audio_format(format(21, AudioFormat::CHANNEL_OUT_MONO)).try_build().unwrap();
    let half = (4_194_304i32).to_le_bytes();
    assert_eq!(t.write(&half[..2], 0, 2), 2);
    assert_eq!(t.write(&half[2..3], 0, 1), 1);
    assert_eq!(t.set_volume(0.5), AudioTrack::SUCCESS);
    t.play();
    rec.advance(1);
    assert_eq!(rec.last().unwrap().samples, [0.25]);
    // (8-bit, the defaults: stereo at 48 kHz where nothing was said)
    let t = AudioTrackBuilder().set_audio_format(AudioFormatBuilder().set_encoding(3).build()).try_build().unwrap();
    assert_eq!((t.sample_rate(), t.channel_count(), t.audio_format()), (48_000, 2, 3));
    assert_eq!(t.channel_configuration(), AudioFormat::CHANNEL_OUT_STEREO);
    let t = AudioTrackBuilder().try_build().unwrap();
    assert_eq!((t.audio_format(), t.buffer_capacity_in_frames()), (AudioFormat::ENCODING_PCM_16BIT, 960));
    assert_eq!(t.audio_attributes().usage(), AudioAttributes::USAGE_MEDIA);
    device::set_output_backend(None);
}

fn the_builder_refuses_what_it_cant_play() {
    let _rec = recorder();
    let unsupported = |b: AudioTrackBuilder| matches!(b.try_build(), Err(AudioTrackError::UnsupportedOperation(_)));
    assert!(unsupported(AudioTrackBuilder().set_transfer_mode(AudioTrack::MODE_STATIC)));
    assert!(unsupported(AudioTrackBuilder().set_buffer_size_in_bytes(0)));
    // (a buffer of whole frames only: 16-bit stereo's are 4 bytes)
    assert!(unsupported(AudioTrackBuilder().set_buffer_size_in_bytes(6)));
    assert!(unsupported(AudioTrackBuilder().set_audio_format(AudioFormatBuilder().set_encoding(13).build())));
    assert!(unsupported(AudioTrackBuilder().set_audio_format(AudioFormatBuilder().set_sample_rate(1000).build())));
    assert!(unsupported(
        AudioTrackBuilder().set_audio_format(AudioFormatBuilder().set_channel_index_mask(0x3ff).build())
    ));
    // (low latency asked through the attributes' flag)
    let t = AudioTrackBuilder()
        .set_audio_attributes(AudioAttributesBuilder().set_flags(AudioAttributes::FLAG_LOW_LATENCY).build())
        .try_build()
        .unwrap();
    assert_eq!(t.performance_mode(), AudioTrack::PERFORMANCE_MODE_LOW_LATENCY);
    device::set_output_backend(None);
    // (no output to open: why)
    struct None_;
    impl OutputBackend for None_ {
        fn open(&self, _: &OutputConfig, _: Render) -> Result<Box<dyn OutputDevice>, String> {
            Err("no device".into())
        }
    }
    device::set_output_backend(Some(Arc::new(None_)));
    assert_eq!(AudioTrackBuilder().try_build().unwrap_err(), AudioTrackError::NoOutput("no device".into()));
    device::set_output_backend(None);
}

/// A recorder whose first output goes (unplugged) when asked.
struct Losing {
    rec: RecordingOutput,
    lose: Arc<AtomicBool>,
    opened: Mutex<u32>,
}

struct LosingDevice {
    inner: Box<dyn OutputDevice>,
    lose: Option<Arc<AtomicBool>>,
}

impl OutputDevice for LosingDevice {
    fn set_running(&mut self, running: bool) {
        self.inner.set_running(running);
    }
    fn latency_us(&self) -> i64 {
        0
    }
    fn format(&self) -> OutputFormat {
        self.inner.format()
    }
    fn lost(&self) -> bool {
        self.lose.as_ref().is_some_and(|l| l.load(Ordering::Relaxed))
    }
}

impl OutputBackend for Losing {
    fn open(&self, config: &OutputConfig, render: Render) -> Result<Box<dyn OutputDevice>, String> {
        let mut opened = self.opened.lock().unwrap();
        *opened += 1;
        let lose = (*opened == 1).then(|| Arc::clone(&self.lose));
        Ok(Box::new(LosingDevice { inner: self.rec.open(config, render)?, lose }))
    }
}

fn an_output_that_goes_is_opened_again() {
    let rec = RecordingOutput::new();
    let lose = Arc::new(AtomicBool::new(false));
    device::set_output_backend(Some(Arc::new(Losing {
        rec: rec.clone(),
        lose: Arc::clone(&lose),
        opened: Mutex::new(0),
    })));
    let track = konrul();
    track.play();
    lose.store(true, Ordering::Relaxed);
    let c = chunk(7, 100);
    assert_eq!(track.write(&c, 0, c.len() as i32), 200);
    let outputs = rec.outputs();
    assert_eq!(outputs.len(), 2);
    assert!(outputs[0].closed && outputs[1].running);
    rec.advance(100);
    assert_eq!(rec.last().unwrap().samples[0], s16(7));
    device::set_output_backend(None);
}

fn main() {
    let tests: [(&str, fn()); 9] = [
        ("writes_play_in_order_and_an_underrun_is_silence", writes_play_in_order_and_an_underrun_is_silence),
        ("the_buffer_holds_what_it_was_built_for", the_buffer_holds_what_it_was_built_for),
        ("a_blocking_write_waits_for_room", a_blocking_write_waits_for_room),
        ("pause_keeps_flush_drops_stop_plays_out", pause_keeps_flush_drops_stop_plays_out),
        ("release_closes_the_output", release_closes_the_output),
        ("each_encoding_and_channel_count_plays", each_encoding_and_channel_count_plays),
        ("the_builder_refuses_what_it_cant_play", the_builder_refuses_what_it_cant_play),
        ("an_output_that_goes_is_opened_again", an_output_that_goes_is_opened_again),
        ("min_buffer_size", || {
            assert_eq!(AudioTrack::get_min_buffer_size(48_000, AudioFormat::CHANNEL_OUT_MONO, 2), 1920)
        }),
    ];
    for (name, test) in tests {
        test();
        println!("test {name} ... ok");
    }
    println!("test result: ok. {} passed", tests.len());
}
