//! (stage 18; stage 20: through kompoz-audio) Where KompozR's own engine plays its sound on Windows and macOS (stage
//! 21: and Linux, the sound files GStreamer doesn't read): the platform's sound output of kompoz-audio (WASAPI's
//! shared-mode stream, Core Audio's default output unit, PulseAudio's or PipeWire's stream), pulling
//! from the engine's [`SoundFeed`] on the output's own thread or callback (the feed never waits: it hands out silence
//! when it can't). Streams of more than two channels are mixed into two by the engine (the output opens one or two;
//! macOS's two, mono mixed into both). The latency told to the feed is the output's: the frame being heard. An output
//! that goes (unplugged, the default changed) is told as the device lost: the engine opens the new default.

use kompoz_audio::device::{OutputConfig, OutputDevice, open_system_output};
use kompoz_media_engine::software_video::sound::{SoundDevice, SoundDeviceOpener, SoundFeed, SoundFormat};
use std::sync::Arc;

/// The engine's device over kompoz-audio's output.
struct Output {
    output: Box<dyn OutputDevice>,
    feed: Arc<SoundFeed>,
}

impl SoundDevice for Output {
    fn set_running(&mut self, running: bool) {
        self.output.set_running(running);
        self.feed.set_running(running);
    }

    fn latency_us(&self) -> i64 {
        self.output.latency_us()
    }

    fn format(&self) -> SoundFormat {
        let f = self.output.format();
        SoundFormat { rate: f.sample_rate, channels: f.channels }
    }

    fn flush(&mut self) {
        self.output.flush();
    }

    fn lost(&self) -> bool {
        self.output.lost()
    }
}

/// The sound output of KompozR's own engine: the platform's (media's usage, named for the app).
pub(crate) fn opener() -> SoundDeviceOpener {
    Arc::new(|format: SoundFormat, feed: Arc<SoundFeed>| {
        let config = OutputConfig::new(format.rate, format.channels.clamp(1, 2));
        let pull = Arc::clone(&feed);
        let output = open_system_output(&config, Box::new(move |out: &mut [f32], _latency| pull.pull(out)))?;
        Ok(Box::new(Output { output, feed }) as Box<dyn SoundDevice>)
    })
}
