//! An AudioTrack on the platform's real output: Konrul's format (48 kHz mono 16-bit, 200 ms chunks), silence and
//! then a quiet tone at a very low volume (inaudible), the playback head moving at the device's pace, an underrun's
//! silence counted while the output keeps running, pause, flush, stop and release.
//!
//! Skipped where no output opens, unless `KOMPOZ_AUDIO_REQUIRED=1` (CI's jobs with a sound server or device). On
//! Linux it plays only to the sink `KOMPOZ_AUDIO_SINK` names (CI's null sink; never the desktop's speakers): without
//! it, and not required, it is skipped.
//!
//! (stage 20) With `KOMPOZ_AUDIO_AUDIBLE=1` the tone is loud (half of full scale, the track's volume whole), for an
//! output whose sound is captured and looked for: CI's Android emulator, its sound card written to a WAV file on the
//! host (`cargo xtask android audio-check`, which finds the tone there). Never set where someone could hear it.

use kompoz_audio::{
    AudioAttributes, AudioAttributesBuilder, AudioFormat, AudioFormatBuilder, AudioTimestamp, AudioTrack,
};
use std::time::{Duration, Instant};

const RATE: usize = 48_000;
const CHUNK_FRAMES: usize = RATE / 5;

fn required() -> bool {
    std::env::var_os("KOMPOZ_AUDIO_REQUIRED").is_some_and(|v| v == "1")
}

/// The tone played loud enough to be found in a capture of the output (`KOMPOZ_AUDIO_AUDIBLE=1`).
fn audible() -> bool {
    std::env::var_os("KOMPOZ_AUDIO_AUDIBLE").is_some_and(|v| v == "1")
}

/// The test's name (the runner's).
const NAME: &str = "a_track_plays_on_the_real_output";

/// Why the test can't run here, as the runner says it (a failure where an output is required).
fn skip(why: &str) {
    assert!(!required(), "KOMPOZ_AUDIO_REQUIRED=1: {why}");
    let mut run = kompoz_test_runner::Runner::new().start();
    run.skip(NAME, why);
    run.finish().exit_if_failed();
}

/// A chunk of 16-bit mono: silence, or a 440 Hz tone at `level` of full scale.
fn chunk(level: f32, from: usize) -> Vec<u8> {
    (0..CHUNK_FRAMES)
        .flat_map(|i| {
            let t = (from + i) as f32 / RATE as f32;
            let v = (t * 440.0 * std::f32::consts::TAU).sin() * level * 32767.0;
            (v as i16).to_le_bytes()
        })
        .collect()
}

/// Waits until `done` or `timeout` passes; whether it was done.
fn wait_for(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    done()
}

fn main() {
    if cfg!(target_os = "linux") && std::env::var("KOMPOZ_AUDIO_SINK").is_ok_and(|s| s.is_empty()) {
        return skip("KOMPOZ_AUDIO_SINK is empty");
    }
    if cfg!(target_os = "linux") && std::env::var_os("KOMPOZ_AUDIO_SINK").is_none() {
        return skip("no KOMPOZ_AUDIO_SINK naming a null sink to play to (the desktop's speakers aren't played to)");
    }
    let track = match konrul_track() {
        Ok(t) => t,
        Err(e) => return skip(&format!("no output: {e}")),
    };
    let mut run = kompoz_test_runner::Runner::new().start();
    run.test(NAME, move || plays(track));
    run.finish().exit_if_failed();
}

/// Silence, then a quiet tone, on the output `track` opened.
fn plays(track: AudioTrack) {
    println!("output opened: {:?}", track);
    let (volume, level) = if audible() { (1.0, 0.5) } else { (0.01, 0.01) };
    track.set_volume(volume);
    // (silence written ahead, then played: the head moves at the device's pace)
    let silence = chunk(0.0, 0);
    assert_eq!(track.write(&silence, 0, silence.len() as i32), silence.len() as i32);
    track.play();
    assert_eq!(track.play_state(), AudioTrack::PLAYSTATE_PLAYING);
    let start = Instant::now();
    assert!(wait_for(Duration::from_secs(5), || track.playback_head_position() > 0), "the head didn't move: {track:?}");
    // (a quiet tone, at 1 % of 1 % of full scale; audible: at half of it)
    for n in 1..3 {
        let tone = chunk(level, n * CHUNK_FRAMES);
        assert_eq!(track.write(&tone, 0, tone.len() as i32), tone.len() as i32);
    }
    // (all three chunks played, no faster than real time; then dry: an underrun, the output still running)
    let all = 3 * CHUNK_FRAMES as i32;
    assert!(
        wait_for(Duration::from_secs(10), || track.playback_head_position() >= all),
        "not all played: head {}",
        track.playback_head_position()
    );
    let took = start.elapsed();
    // (the head is what the device took: it runs ahead of what is heard by the device's buffer — an emulator's
    // AAudio stream fills a buffer of more than 100 ms at once —, so what is heard is what must keep to real time)
    let mut ts = AudioTimestamp::default();
    assert!(track.get_timestamp(&mut ts));
    assert!(ts.frame_position <= i64::from(all), "{ts:?}");
    let ahead = Duration::from_millis(((i64::from(all) - ts.frame_position).max(0) * 1000 / RATE as i64) as u64);
    println!("600 ms taken by the device in {took:?}, {ahead:?} of it not heard yet");
    assert!(took + ahead >= Duration::from_millis(500), "600 ms of sound played in {took:?} (+ {ahead:?} buffered)");
    assert!(ahead <= Duration::from_millis(600), "{ahead:?} buffered by the device");
    assert!(wait_for(Duration::from_secs(2), || track.underrun_count() >= 1), "no underrun counted");
    assert_eq!(track.playback_head_position(), all);
    // (frames again after the underrun: played)
    let more = chunk(0.0, 0);
    track.write(&more, 0, more.len() as i32);
    assert!(
        wait_for(Duration::from_secs(5), || track.playback_head_position() > all),
        "nothing played after the underrun"
    );
    // (paused: the head stands; flushed: from 0)
    track.pause();
    std::thread::sleep(Duration::from_millis(100));
    let paused_at = track.playback_head_position();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(track.playback_head_position(), paused_at);
    track.flush();
    assert_eq!(track.playback_head_position(), 0);
    // (played again, stopped: what was written plays out)
    track.write(&silence, 0, silence.len() as i32);
    track.play();
    assert!(wait_for(Duration::from_secs(5), || track.playback_head_position() > 0));
    track.stop();
    assert_eq!(track.play_state(), AudioTrack::PLAYSTATE_STOPPED);
    assert!(
        wait_for(Duration::from_secs(5), || track.playback_head_position() >= CHUNK_FRAMES as i32),
        "the stop didn't play out: head {}",
        track.playback_head_position()
    );
    track.release();
    assert_eq!(track.state(), AudioTrack::STATE_UNINITIALIZED);
    assert_eq!(track.write(&silence, 0, 2), AudioTrack::ERROR_INVALID_OPERATION);
    println!("the real output played 1 s of sound in {:?}", start.elapsed());
}

/// The track Konrul makes (its stream name, a film's sound), at the least latency.
fn konrul_track() -> Result<AudioTrack, kompoz_audio::AudioTrackError> {
    kompoz_audio::AudioTrackBuilder()
        .set_audio_attributes(
            AudioAttributesBuilder()
                .set_usage(AudioAttributes::USAGE_MEDIA)
                .set_content_type(AudioAttributes::CONTENT_TYPE_MOVIE)
                .build(),
        )
        .set_audio_format(
            AudioFormatBuilder()
                .set_sample_rate(RATE as i32)
                .set_channel_mask(AudioFormat::CHANNEL_OUT_MONO)
                .set_encoding(AudioFormat::ENCODING_PCM_16BIT)
                .build(),
        )
        .set_buffer_size_in_bytes(3 * 2 * CHUNK_FRAMES as i32)
        .set_performance_mode(AudioTrack::PERFORMANCE_MODE_LOW_LATENCY)
        .set_stream_name("KompozR audio test")
        .try_build()
}
