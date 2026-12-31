//! (stage 21) The platform's sound devices, for real: the outputs listed through this library's own backend (the
//! default one marked), their changes heard, a track sent to a chosen device, played there, moved as the device goes,
//! and a device asked to run at the stream's rate.
//!
//! Linux: only against a sound server of the test's own (`KOMPOZ_PRIVATE_PULSE=1`: a private PipeWire and its pulse
//! server, or CI's PulseAudio of the job's own), whose null sinks the test makes, chooses, makes the default and
//! takes away with `pactl` — never the desktop's server, whose default device and rates aren't touched. Elsewhere
//! (Windows, macOS) the outputs are listed and watched only (nothing is changed); skipped where there are none,
//! unless `KOMPOZ_AUDIO_REQUIRED=1`.

use kompoz_audio::{
    AudioAttributes, AudioAttributesBuilder, AudioDeviceChanges, AudioFormat, AudioFormatBuilder, AudioManager,
    AudioMixerAttributes, AudioMixerAttributesBuilder, AudioOutputFeature, AudioTrack, AudioTrackBuilder,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn required() -> bool {
    std::env::var_os("KOMPOZ_AUDIO_REQUIRED").is_some_and(|v| v == "1")
}

fn private_server() -> bool {
    std::env::var_os("KOMPOZ_PRIVATE_PULSE").is_some_and(|v| v == "1")
}

fn wait_for(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    done()
}

fn manager() -> Option<AudioManager> {
    kompoz_audio::device::platform_audio_devices().map(AudioManager::with_backend)
}

/// `pactl` on the test's own server; its output.
fn pactl(args: &[&str]) -> String {
    assert!(private_server(), "pactl only on the test's own server");
    let out = std::process::Command::new("pactl").args(args).output().expect("pactl");
    assert!(out.status.success(), "pactl {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A null sink of the test's server, taken away as it is dropped (or by [`NullSink::remove`]).
struct NullSink(Option<String>);

impl NullSink {
    fn remove(&mut self) {
        if let Some(module) = self.0.take() {
            pactl(&["unload-module", &module]);
        }
    }
}

impl Drop for NullSink {
    fn drop(&mut self) {
        self.remove();
    }
}

fn null_sink(name: &str) -> NullSink {
    NullSink(Some(pactl(&[
        "load-module",
        "module-null-sink",
        &format!("sink_name={name}"),
        &format!("sink_properties=device.description={name}"),
    ])))
}

/// The name of the sink the test's one playing stream plays to.
fn sink_of_stream() -> Option<String> {
    let inputs = pactl(&["list", "short", "sink-inputs"]);
    let sink_index = inputs.lines().next()?.split_whitespace().nth(1)?.to_string();
    pactl(&["list", "short", "sinks"])
        .lines()
        .find(|l| l.split_whitespace().next() == Some(sink_index.as_str()))
        .and_then(|l| l.split_whitespace().nth(1).map(str::to_string))
}

/// A quiet track (to a null sink: nothing is heard) of `rate` Hz.
fn track(rate: i32) -> AudioTrack {
    AudioTrackBuilder()
        .set_audio_attributes(AudioAttributesBuilder().set_usage(AudioAttributes::USAGE_MEDIA).build())
        .set_audio_format(
            AudioFormatBuilder()
                .set_sample_rate(rate)
                .set_channel_mask(AudioFormat::CHANNEL_OUT_STEREO)
                .set_encoding(AudioFormat::ENCODING_PCM_FLOAT)
                .build(),
        )
        .set_stream_name("KompozR devices test")
        .build()
}

/// Writes silence to `track` for `ms` (its pace).
fn play_for(track: &AudioTrack, ms: u64) {
    track.play();
    let chunk = vec![0f32; (track.sample_rate() as usize / 50) * 2];
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        track.write_with_mode(&chunk, 0, chunk.len() as i32, AudioTrack::WRITE_NON_BLOCKING);
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The outputs listed (the default first), watched while one is made the default and taken away.
fn devices_listed_and_watched(m: AudioManager) {
    kompoz_audio::set_audio_devices_backend(kompoz_audio::device::platform_audio_devices());
    assert!(m.supports(AudioOutputFeature::DeviceList));
    let a = null_sink("kompoz_dev_a");
    let b = null_sink("kompoz_dev_b");
    pactl(&["set-default-sink", "kompoz_dev_a"]);
    let names = |m: &AudioManager| -> Vec<String> {
        m.get_devices(AudioManager::GET_DEVICES_OUTPUTS).iter().map(|d| d.address()).collect()
    };
    assert!(wait_for(Duration::from_secs(5), || names(&m).first().map(String::as_str) == Some("kompoz_dev_a")));
    let list = m.get_devices(AudioManager::GET_DEVICES_OUTPUTS);
    println!("outputs: {list:#?}");
    let dev_b = list.iter().find(|d| d.address() == "kompoz_dev_b").expect("kompoz_dev_b listed").clone();
    assert_eq!(dev_b.product_name(), "kompoz_dev_b");
    assert!(list[0].is_default() && !dev_b.is_default());
    assert_eq!(dev_b.sample_rates(), vec![48_000]);
    // (changes)
    let heard: Arc<Mutex<Vec<AudioDeviceChanges>>> = Arc::default();
    let h = heard.clone();
    let listener = kompoz_audio::listen_audio_devices(move |c| h.lock().unwrap().push(c.clone()));
    let all = |heard: &Arc<Mutex<Vec<AudioDeviceChanges>>>| {
        let h = heard.lock().unwrap();
        let mut sum = AudioDeviceChanges::default();
        for c in h.iter() {
            sum.added.extend(c.added.iter().cloned());
            sum.removed.extend(c.removed.iter().cloned());
            if c.default_changed.is_some() {
                sum.default_changed = c.default_changed.clone();
            }
        }
        sum
    };
    let mut c = null_sink("kompoz_dev_c");
    assert!(wait_for(Duration::from_secs(5), || all(&heard).added.iter().any(|d| d.address() == "kompoz_dev_c")));
    pactl(&["set-default-sink", "kompoz_dev_b"]);
    assert!(wait_for(Duration::from_secs(5), || {
        all(&heard).default_changed.flatten().is_some_and(|d| d.address() == "kompoz_dev_b")
    }));
    c.remove();
    assert!(wait_for(Duration::from_secs(5), || all(&heard).removed.iter().any(|d| d.address() == "kompoz_dev_c")));
    drop(listener);
    drop((a, b));
    kompoz_audio::set_audio_devices_backend(None);
}

/// A track sent to a chosen sink plays there, follows another choice, and is moved to the default as its sink goes.
fn a_track_plays_to_the_chosen_device(m: AudioManager) {
    kompoz_audio::set_audio_devices_backend(kompoz_audio::device::platform_audio_devices());
    let a = null_sink("kompoz_dev_a");
    let mut b = null_sink("kompoz_dev_b");
    pactl(&["set-default-sink", "kompoz_dev_a"]);
    let find = |name: &str| {
        m.get_devices(AudioManager::GET_DEVICES_OUTPUTS).into_iter().find(|d| d.address() == name).expect(name)
    };
    let t = track(48_000);
    assert!(wait_for(Duration::from_secs(5), || sink_of_stream().as_deref() == Some("kompoz_dev_a")));
    assert!(t.set_preferred_device(Some(find("kompoz_dev_b"))));
    play_for(&t, 200);
    assert!(wait_for(Duration::from_secs(5), || sink_of_stream().as_deref() == Some("kompoz_dev_b")));
    assert_eq!(t.routed_device().map(|d| d.address()).as_deref(), Some("kompoz_dev_b"));
    assert_eq!(t.preferred_device().map(|d| d.address()).as_deref(), Some("kompoz_dev_b"));
    // (the chosen sink goes: the server moves the stream to the default, the track plays on)
    b.remove();
    play_for(&t, 300);
    assert!(wait_for(Duration::from_secs(5), || sink_of_stream().as_deref() == Some("kompoz_dev_a")));
    // (the default again)
    assert!(t.set_preferred_device(None));
    play_for(&t, 100);
    assert_eq!(t.routed_device().map(|d| d.address()).as_deref(), Some("kompoz_dev_a"));
    t.release();
    drop(a);
    kompoz_audio::set_audio_devices_backend(None);
}

/// A device asked to run at the stream's rate (PipeWire's graph: its allowed rates have 96 kHz on the test's server).
fn the_device_runs_at_the_streams_rate(m: AudioManager) {
    kompoz_audio::set_audio_devices_backend(kompoz_audio::device::platform_audio_devices());
    let a = null_sink("kompoz_dev_hires");
    pactl(&["set-default-sink", "kompoz_dev_hires"]);
    assert!(wait_for(Duration::from_secs(5), || m
        .get_devices(AudioManager::GET_DEVICES_OUTPUTS)
        .first()
        .is_some_and(|d| d.address() == "kompoz_dev_hires")));
    let dev = m.get_devices(AudioManager::GET_DEVICES_OUTPUTS).remove(0);
    if !m.supports(AudioOutputFeature::NativeSampleRate) {
        println!("not PipeWire: the rate isn't asked for");
        return;
    }
    let media = AudioAttributesBuilder().set_usage(AudioAttributes::USAGE_MEDIA).build();
    // (each stream's own rate)
    let any_rate = AudioFormatBuilder()
        .set_sample_rate(AudioFormat::SAMPLE_RATE_UNSPECIFIED)
        .set_encoding(AudioFormat::ENCODING_INVALID)
        .build();
    let mixer =
        AudioMixerAttributesBuilder(any_rate).set_mixer_behavior(AudioMixerAttributes::MIXER_BEHAVIOR_DEFAULT).build();
    assert!(m.set_preferred_mixer_attributes(media, dev.clone(), mixer));
    let t = track(96_000);
    play_for(&t, 600);
    let rate_of_sink = || {
        pactl(&["list", "short", "sinks"])
            .lines()
            .find(|l| l.contains("kompoz_dev_hires"))
            .map(|l| l.contains("96000Hz"))
            .unwrap_or(false)
    };
    let running = wait_for(Duration::from_secs(5), || {
        play_for(&t, 100);
        rate_of_sink()
    });
    println!("the sink: {}", pactl(&["list", "short", "sinks"]));
    println!("the output: {:?}", t.output_format());
    assert!(running, "the sink runs at the stream's 96 kHz");
    t.release();
    assert!(m.clear_preferred_mixer_attributes(media, dev));
    drop(a);
    kompoz_audio::set_audio_devices_backend(None);
}

/// The outputs listed and watched only (nothing changed): Windows', macOS's.
fn devices_listed_only(m: AudioManager) {
    let list = m.get_devices(AudioManager::GET_DEVICES_OUTPUTS);
    println!("outputs: {list:#?}");
    assert!(!list.is_empty(), "outputs listed");
    assert!(list[0].is_default(), "the default first");
    assert!(list.iter().filter(|d| d.is_default()).count() == 1);
    let listener = kompoz_audio::listen_audio_devices(|_| {});
    std::thread::sleep(Duration::from_millis(200));
    drop(listener);
}

fn main() {
    let mut run = kompoz_test_runner::Runner::new().start();
    let Some(m) = manager() else {
        assert!(!required(), "KOMPOZ_AUDIO_REQUIRED=1: no devices backend on this platform");
        run.skip("devices_listed_and_watched", "no devices backend on this platform");
        return run.finish().exit_if_failed();
    };
    if cfg!(target_os = "linux") {
        if !private_server() {
            run.skip("devices_listed_and_watched", "no sound server of the test's own (KOMPOZ_PRIVATE_PULSE=1)");
            return run.finish().exit_if_failed();
        }
        let (m1, m2) = (m.clone(), m.clone());
        run.test("devices_listed_and_watched", move || devices_listed_and_watched(m1));
        run.test("a_track_plays_to_the_chosen_device", move || a_track_plays_to_the_chosen_device(m2));
        run.test("the_device_runs_at_the_streams_rate", move || the_device_runs_at_the_streams_rate(m));
    } else if m.get_devices(AudioManager::GET_DEVICES_OUTPUTS).is_empty() && !required() {
        run.skip("devices_listed_only", "no outputs here");
    } else {
        run.test("devices_listed_only", move || devices_listed_only(m));
    }
    run.finish().exit_if_failed();
}
