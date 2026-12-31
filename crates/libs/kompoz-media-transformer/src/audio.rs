//! Sound processing (Media3's `AudioProcessor`s, `androidx.media3.common.audio`): [`ChannelMixingAudioProcessor`]
//! with its [`ChannelMixingMatrix`], [`SonicAudioProcessor`] (speed with the pitch kept, pitch, sample rate), and
//! what an export does between them: channels mixed to the output's, a windowed-sinc [`Resampler`] to its rate,
//! sequences summed ([`mix_into`]).
//!
//! Samples are 32-bit floats, interleaved, −1..1 (Media3's `C.ENCODING_PCM_FLOAT`): what KompozR's decoders give.

use kompoz_media_engine::time_stretch::TimeStretch;
use std::collections::HashMap;

/// Media3's `C.ENCODING_PCM_FLOAT`.
pub const ENCODING_PCM_FLOAT: i32 = 4;

/// Media3's `AudioProcessor.AudioFormat`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AudioFormat {
    pub sample_rate: i32,
    pub channel_count: i32,
    pub encoding: i32,
}

impl AudioFormat {
    /// Media3's `AudioFormat.NOT_SET`.
    pub const NOT_SET: AudioFormat = AudioFormat { sample_rate: -1, channel_count: -1, encoding: -1 };

    /// Kotlin: `AudioFormat(sampleRate: Int, channelCount: Int, encoding: Int)`
    pub fn new(sample_rate: i32, channel_count: i32, encoding: i32) -> AudioFormat {
        AudioFormat { sample_rate, channel_count, encoding }
    }

    /// Floats at `sample_rate` × `channel_count`.
    pub fn float(sample_rate: i32, channel_count: i32) -> AudioFormat {
        AudioFormat::new(sample_rate, channel_count, ENCODING_PCM_FLOAT)
    }
}

/// Media3's `AudioProcessor.UnhandledAudioFormatException`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnhandledAudioFormatException {
    pub input_audio_format: AudioFormat,
    pub message: String,
}

impl std::fmt::Display for UnhandledAudioFormatException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unhandled audio format {:?}: {}", self.input_audio_format, self.message)
    }
}

/// Media3's `AudioProcessor`: takes sound in, gives it changed. Configured before its first input with the format
/// it gets, saying the one it gives; given input, its output taken as it comes; told the end, drained.
pub trait AudioProcessor: Send {
    /// Kotlin: `configure(inputAudioFormat: AudioFormat): AudioFormat`
    fn configure(&mut self, input_audio_format: AudioFormat) -> Result<AudioFormat, UnhandledAudioFormatException>;
    /// Whether it changes anything (an inactive one is passed by).
    ///
    /// Kotlin: `isActive(): Boolean`
    fn is_active(&self) -> bool {
        true
    }
    /// Kotlin: `queueInput(inputBuffer: ByteBuffer)`
    fn queue_input(&mut self, samples: &[f32]);
    /// Kotlin: `queueEndOfStream()`
    fn queue_end_of_stream(&mut self);
    /// What it has given since it was last asked.
    ///
    /// Kotlin: `getOutput(): ByteBuffer`
    fn get_output(&mut self) -> Vec<f32>;
    /// Kotlin: `isEnded(): Boolean`
    fn is_ended(&self) -> bool;
    /// Forgets what it holds (its configuration kept).
    ///
    /// Kotlin: `flush()`
    fn flush(&mut self);
    /// (stage 20) Forgets what it holds, told where in its stream the next input is (Media3 1.11's
    /// `flush(StreamMetadata)`: a processor whose output depends on the position, a [`GainProcessor`]
    /// (crate::GainProcessor)'s fades, starts there). The export calls it as each item's sound starts (at 0); by
    /// default [`flush`](Self::flush).
    ///
    /// Kotlin: `flush(streamMetadata: AudioProcessor.StreamMetadata)`
    fn flush_with(&mut self, stream_metadata: &StreamMetadata) {
        let _ = stream_metadata;
        self.flush();
    }
    /// Kotlin: `reset()`
    fn reset(&mut self) {
        self.flush();
    }
}

/// Media3's `AudioProcessor.StreamMetadata` (1.11): where in its stream a processor's next input is, as it is
/// flushed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct StreamMetadata {
    /// The input's position from the stream's start, µs (the item's, after its speed is applied).
    pub position_offset_us: i64,
}

/// Media3's `AudioProcessor.StreamMetadata.Builder`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StreamMetadataBuilder(StreamMetadata);

impl StreamMetadata {
    /// Kotlin: `AudioProcessor.StreamMetadata.DEFAULT`
    pub const DEFAULT: StreamMetadata = StreamMetadata { position_offset_us: 0 };

    /// Kotlin: `AudioProcessor.StreamMetadata.Builder()`
    #[allow(non_snake_case)]
    pub fn Builder() -> StreamMetadataBuilder {
        StreamMetadataBuilder::default()
    }
}

impl StreamMetadataBuilder {
    /// Kotlin: `setPositionOffsetUs(positionOffsetUs: Long)`
    pub fn set_position_offset_us(mut self, position_offset_us: i64) -> Self {
        self.0.position_offset_us = position_offset_us;
        self
    }
    pub fn build(self) -> StreamMetadata {
        self.0
    }
}

/// Media3's `ChannelMixingMatrix`: how much of each input channel goes into each output channel.
#[derive(Clone, PartialEq, Debug)]
pub struct ChannelMixingMatrix {
    pub input_channel_count: usize,
    pub output_channel_count: usize,
    /// Row by input channel: `coefficients[input * output_channel_count + output]`.
    pub coefficients: Vec<f32>,
}

impl ChannelMixingMatrix {
    /// Kotlin: `ChannelMixingMatrix(inputChannelCount: Int, outputChannelCount: Int, coefficients: FloatArray)`
    pub fn new(input_channel_count: usize, output_channel_count: usize, coefficients: Vec<f32>) -> ChannelMixingMatrix {
        assert_eq!(
            coefficients.len(),
            input_channel_count * output_channel_count,
            "a channel mixing matrix has input × output coefficients"
        );
        ChannelMixingMatrix { input_channel_count, output_channel_count, coefficients }
    }

    /// Media3's defaults: the same count as it is; mono to stereo both sides at full; stereo to mono half of each;
    /// otherwise each output channel the input channel of its index (the rest left out, or silent).
    ///
    /// Kotlin: `ChannelMixingMatrix.create(inputChannelCount: Int, outputChannelCount: Int)`
    pub fn create(input_channel_count: usize, output_channel_count: usize) -> ChannelMixingMatrix {
        let (i, o) = (input_channel_count.max(1), output_channel_count.max(1));
        let mut c = vec![0.0; i * o];
        match (i, o) {
            (1, _) => c.iter_mut().for_each(|v| *v = 1.0),
            (_, 1) => c.iter_mut().for_each(|v| *v = 1.0 / i as f32),
            _ => (0..i.min(o)).for_each(|k| c[k * o + k] = 1.0),
        }
        ChannelMixingMatrix::new(i, o, c)
    }

    /// Kotlin: `scaleBy(scale: Float): ChannelMixingMatrix`
    pub fn scale_by(&self, scale: f32) -> ChannelMixingMatrix {
        ChannelMixingMatrix { coefficients: self.coefficients.iter().map(|c| c * scale).collect(), ..self.clone() }
    }

    /// Kotlin: `getMixingCoefficient(inputChannel: Int, outputChannel: Int): Float`
    pub fn get_mixing_coefficient(&self, input_channel: usize, output_channel: usize) -> f32 {
        self.coefficients[input_channel * self.output_channel_count + output_channel]
    }

    /// Kotlin: `isIdentity(): Boolean`
    pub fn is_identity(&self) -> bool {
        self.input_channel_count == self.output_channel_count
            && (0..self.input_channel_count).all(|i| {
                (0..self.output_channel_count)
                    .all(|o| self.get_mixing_coefficient(i, o) == if i == o { 1.0 } else { 0.0 })
            })
    }

    /// `samples` (interleaved, its input channels) mixed into `out` (its output channels).
    pub fn mix(&self, samples: &[f32], out: &mut Vec<f32>) {
        let (i, o) = (self.input_channel_count, self.output_channel_count);
        for frame in samples.chunks_exact(i) {
            for oc in 0..o {
                let mut v = 0.0;
                for (ic, s) in frame.iter().enumerate() {
                    v += s * self.coefficients[ic * o + oc];
                }
                out.push(v);
            }
        }
    }
}

/// Media3's `ChannelMixingAudioProcessor`: mixes channels by the matrix put for the input's channel count.
#[derive(Default, Debug)]
pub struct ChannelMixingAudioProcessor {
    matrices: HashMap<usize, ChannelMixingMatrix>,
    current: Option<ChannelMixingMatrix>,
    output: Vec<f32>,
    ended: bool,
}

impl ChannelMixingAudioProcessor {
    pub fn new() -> ChannelMixingAudioProcessor {
        ChannelMixingAudioProcessor::default()
    }

    /// The matrix used for inputs of its input channel count.
    ///
    /// Kotlin: `putChannelMixingMatrix(matrix: ChannelMixingMatrix)`
    pub fn put_channel_mixing_matrix(&mut self, matrix: ChannelMixingMatrix) {
        self.matrices.insert(matrix.input_channel_count, matrix);
    }
}

impl AudioProcessor for ChannelMixingAudioProcessor {
    fn configure(&mut self, input: AudioFormat) -> Result<AudioFormat, UnhandledAudioFormatException> {
        let Some(m) = self.matrices.get(&(input.channel_count.max(0) as usize)) else {
            return Err(UnhandledAudioFormatException {
                input_audio_format: input,
                message: format!("no channel mixing matrix for {} channels", input.channel_count),
            });
        };
        self.current = Some(m.clone());
        Ok(AudioFormat { channel_count: m.output_channel_count as i32, ..input })
    }
    fn is_active(&self) -> bool {
        self.current.as_ref().is_some_and(|m| !m.is_identity())
    }
    fn queue_input(&mut self, samples: &[f32]) {
        match &self.current {
            Some(m) => m.mix(samples, &mut self.output),
            None => self.output.extend_from_slice(samples),
        }
    }
    fn queue_end_of_stream(&mut self) {
        self.ended = true;
    }
    fn get_output(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.output)
    }
    fn is_ended(&self) -> bool {
        self.ended && self.output.is_empty()
    }
    fn flush(&mut self) {
        self.output.clear();
        self.ended = false;
    }
}

/// Media3's `SonicAudioProcessor`: speed (the pitch kept: WSOLA), pitch (resampled), the output's sample rate.
#[derive(Debug)]
pub struct SonicAudioProcessor {
    speed: f32,
    pitch: f32,
    output_rate: Option<i32>,
    format: AudioFormat,
    out_rate: i32,
    /// The pitch: a resampling by it (speed and pitch together), then the speed left kept with its pitch.
    pitch_stage: Option<TimeStretch>,
    stretch: Option<TimeStretch>,
    rate_stage: Option<Resampler>,
    output: Vec<f32>,
    ended: bool,
}

impl Default for SonicAudioProcessor {
    fn default() -> SonicAudioProcessor {
        SonicAudioProcessor::new()
    }
}

impl SonicAudioProcessor {
    pub fn new() -> SonicAudioProcessor {
        SonicAudioProcessor {
            speed: 1.0,
            pitch: 1.0,
            output_rate: None,
            format: AudioFormat::NOT_SET,
            out_rate: -1,
            pitch_stage: None,
            stretch: None,
            rate_stage: None,
            output: Vec::new(),
            ended: false,
        }
    }

    /// Kotlin: `setSpeed(speed: Float)`
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(crate::speed::MIN_SPEED, crate::speed::MAX_SPEED);
        self.reconfigure_stages();
    }

    /// Kotlin: `setPitch(pitch: Float)`
    pub fn set_pitch(&mut self, pitch: f32) {
        self.pitch = pitch.clamp(0.25, 4.0);
        self.reconfigure_stages();
    }

    /// Kotlin: `setOutputSampleRateHz(sampleRateHz: Int)`
    pub fn set_output_sample_rate_hz(&mut self, sample_rate_hz: i32) {
        self.output_rate = (sample_rate_hz > 0).then_some(sample_rate_hz);
    }

    fn reconfigure_stages(&mut self) {
        if let Some(p) = &mut self.pitch_stage {
            p.set(self.pitch, false);
        }
        if let Some(s) = &mut self.stretch {
            s.set(self.speed / self.pitch, true);
        }
    }
}

impl AudioProcessor for SonicAudioProcessor {
    fn configure(&mut self, input: AudioFormat) -> Result<AudioFormat, UnhandledAudioFormatException> {
        if input.channel_count < 1 || input.sample_rate < 1 {
            return Err(UnhandledAudioFormatException { input_audio_format: input, message: "no sound".into() });
        }
        let (c, r) = (input.channel_count as usize, input.sample_rate as u32);
        let mut pitch = TimeStretch::new(c, r);
        pitch.set(self.pitch, false);
        let mut stretch = TimeStretch::new(c, r);
        stretch.set(self.speed / self.pitch, true);
        self.out_rate = self.output_rate.unwrap_or(input.sample_rate);
        self.rate_stage = (self.out_rate != input.sample_rate).then(|| Resampler::new(c, r, self.out_rate as u32));
        self.pitch_stage = Some(pitch);
        self.stretch = Some(stretch);
        self.format = input;
        Ok(AudioFormat { sample_rate: self.out_rate, ..input })
    }
    fn is_active(&self) -> bool {
        (self.speed - 1.0).abs() > 1e-4 || (self.pitch - 1.0).abs() > 1e-4 || self.out_rate != self.format.sample_rate
    }
    fn queue_input(&mut self, samples: &[f32]) {
        let mut a = Vec::new();
        match &mut self.pitch_stage {
            Some(p) => p.process(samples, &mut a),
            None => a.extend_from_slice(samples),
        }
        let mut b = Vec::new();
        match &mut self.stretch {
            Some(s) => s.process(&a, &mut b),
            None => b = a,
        }
        match &mut self.rate_stage {
            Some(r) => r.process(&b, &mut self.output),
            None => self.output.extend_from_slice(&b),
        }
    }
    fn queue_end_of_stream(&mut self) {
        let mut a = Vec::new();
        if let Some(p) = &mut self.pitch_stage {
            p.drain(&mut a);
        }
        let mut b = Vec::new();
        if let Some(s) = &mut self.stretch {
            s.process(&a, &mut b);
            s.drain(&mut b);
        } else {
            b = a;
        }
        match &mut self.rate_stage {
            Some(r) => {
                r.process(&b, &mut self.output);
                r.drain(&mut self.output);
            }
            None => self.output.extend_from_slice(&b),
        }
        self.ended = true;
    }
    fn get_output(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.output)
    }
    fn is_ended(&self) -> bool {
        self.ended && self.output.is_empty()
    }
    fn flush(&mut self) {
        for s in [&mut self.pitch_stage, &mut self.stretch].into_iter().flatten() {
            s.clear();
        }
        if let Some(r) = &mut self.rate_stage {
            r.clear();
        }
        self.output.clear();
        self.ended = false;
    }
}

/// A streaming sample rate converter: a windowed sinc (Blackman, 32 taps a side), its cutoff the lower rate's
/// Nyquist (no aliasing when going down).
#[derive(Debug)]
pub struct Resampler {
    channels: usize,
    ratio: f64,
    cutoff: f64,
    /// Input held (interleaved), what the next outputs need.
    input: Vec<f32>,
    /// The next output's place in `input` (frames).
    position: f64,
}

const TAPS: usize = 32;

impl Resampler {
    pub fn new(channels: usize, from: u32, to: u32) -> Resampler {
        let ratio = from.max(1) as f64 / to.max(1) as f64;
        Resampler {
            channels: channels.max(1),
            ratio,
            cutoff: (1.0 / ratio).min(1.0) * 0.97,
            // (silence before the start: the first outputs' left taps)
            input: vec![0.0; TAPS * channels.max(1)],
            position: TAPS as f64,
        }
    }

    pub fn clear(&mut self) {
        self.input = vec![0.0; TAPS * self.channels];
        self.position = TAPS as f64;
    }

    fn kernel(&self, x: f64) -> f64 {
        let w = TAPS as f64;
        if x.abs() >= w {
            return 0.0;
        }
        let sinc = if x.abs() < 1e-9 {
            1.0
        } else {
            let p = std::f64::consts::PI * x * self.cutoff;
            p.sin() / p
        };
        let t = (x + w) / (2.0 * w);
        let blackman =
            0.42 - 0.5 * (2.0 * std::f64::consts::PI * t).cos() + 0.08 * (4.0 * std::f64::consts::PI * t).cos();
        sinc * blackman * self.cutoff
    }

    pub fn process(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        self.input.extend_from_slice(samples);
        let c = self.channels;
        let frames = self.input.len() / c;
        while (self.position.floor() as usize) + TAPS < frames {
            let centre = self.position.floor() as isize;
            let frac = self.position - centre as f64;
            for ch in 0..c {
                let mut v = 0.0f64;
                for k in -(TAPS as isize) + 1..=TAPS as isize {
                    let i = centre + k;
                    if i < 0 {
                        continue;
                    }
                    v += self.input[i as usize * c + ch] as f64 * self.kernel(k as f64 - frac);
                }
                out.push(v as f32);
            }
            self.position += self.ratio;
        }
        // (what no output needs any more: dropped)
        let keep_from = (self.position.floor() as usize).saturating_sub(TAPS);
        if keep_from > 0 {
            self.input.drain(..keep_from * c);
            self.position -= keep_from as f64;
        }
    }

    /// The input's end: what is left given out (silence after it).
    pub fn drain(&mut self, out: &mut Vec<f32>) {
        let silence = vec![0.0; (TAPS + 1) * self.channels];
        self.process(&silence, out);
    }
}

/// `samples` added into `into` (from its start; what is longer extends it), clipped to −1..1 where they overlap.
pub fn mix_into(into: &mut Vec<f32>, samples: &[f32]) {
    if into.len() < samples.len() {
        into.resize(samples.len(), 0.0);
    }
    for (a, b) in into.iter_mut().zip(samples) {
        *a = (*a + b).clamp(-1.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f32, frames: usize, channels: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                std::iter::repeat_n((i as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * 0.5, channels)
            })
            .collect()
    }

    /// The strongest frequency of a mono signal between 50 Hz and 5 kHz (by correlation with sines, 10 Hz apart).
    fn pitch(samples: &[f32], rate: u32) -> f32 {
        let mut best = (0.0, 0.0f32);
        for f in (50..5000).step_by(10) {
            let w = f as f32 * std::f32::consts::TAU / rate as f32;
            let (mut s, mut c) = (0.0, 0.0);
            for (i, v) in samples.iter().enumerate() {
                s += v * (w * i as f32).sin();
                c += v * (w * i as f32).cos();
            }
            let p = s * s + c * c;
            if p > best.1 {
                best = (f as f32, p);
            }
        }
        best.0
    }

    #[test]
    fn channel_matrices_mix_as_media3_s_do() {
        let up = ChannelMixingMatrix::create(1, 2);
        let mut out = Vec::new();
        up.mix(&[0.5, -0.25], &mut out);
        assert_eq!(out, vec![0.5, 0.5, -0.25, -0.25]);
        let down = ChannelMixingMatrix::create(2, 1);
        out.clear();
        down.mix(&[0.5, 0.25], &mut out);
        assert_eq!(out, vec![0.375]);
        assert!(ChannelMixingMatrix::create(2, 2).is_identity());
        assert_eq!(ChannelMixingMatrix::create(2, 2).scale_by(0.5).get_mixing_coefficient(1, 1), 0.5);
        // The processor uses the matrix for its input's count, and refuses others.
        let mut p = ChannelMixingAudioProcessor::new();
        p.put_channel_mixing_matrix(ChannelMixingMatrix::new(2, 2, vec![0.0, 1.0, 1.0, 0.0]));
        assert_eq!(p.configure(AudioFormat::float(48_000, 2)).unwrap().channel_count, 2);
        assert!(p.is_active());
        p.queue_input(&[0.1, 0.2]);
        assert_eq!(p.get_output(), vec![0.2, 0.1]);
        assert!(p.configure(AudioFormat::float(48_000, 6)).is_err());
    }

    #[test]
    fn sonic_keeps_the_pitch_through_speed_and_changes_it_by_pitch() {
        let rate = 16_000;
        let input = sine(rate, 440.0, rate as usize * 2, 1);
        let run = |speed: f32, pitch_by: f32| {
            let mut p = SonicAudioProcessor::new();
            p.set_speed(speed);
            p.set_pitch(pitch_by);
            p.configure(AudioFormat::float(rate as i32, 1)).unwrap();
            p.queue_input(&input);
            p.queue_end_of_stream();
            p.get_output()
        };
        let fast = run(2.0, 1.0);
        let len = fast.len() as f32 / input.len() as f32;
        assert!((len - 0.5).abs() < 0.05, "{len}");
        assert!((pitch(&fast[2000..6000], rate) - 440.0).abs() <= 10.0);
        let slow = run(0.5, 1.0);
        assert!((slow.len() as f32 / input.len() as f32 - 2.0).abs() < 0.1);
        assert!((pitch(&slow[4000..8000], rate) - 440.0).abs() <= 10.0);
        // Pitch up an octave, same length.
        let high = run(1.0, 2.0);
        assert!((high.len() as f32 / input.len() as f32 - 1.0).abs() < 0.05);
        assert!((pitch(&high[4000..8000], rate) - 880.0).abs() <= 10.0, "{}", pitch(&high[4000..8000], rate));
    }

    #[test]
    fn resampling_keeps_the_tone_and_the_length() {
        let input = sine(44_100, 1000.0, 44_100, 2);
        let mut r = Resampler::new(2, 44_100, 48_000);
        let mut out = Vec::new();
        for chunk in input.chunks(1000) {
            r.process(chunk, &mut out);
        }
        r.drain(&mut out);
        let frames = out.len() / 2;
        assert!((frames as i64 - 48_000).abs() < 80, "{frames}");
        let left: Vec<f32> = out.chunks(2).map(|c| c[0]).skip(1000).take(4800).collect();
        assert!((pitch(&left, 48_000) - 1000.0).abs() <= 10.0);
        let peak = left.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.5).abs() < 0.02, "{peak}");
    }

    #[test]
    fn mixing_adds_and_clips() {
        let mut a = vec![0.5, 0.75];
        mix_into(&mut a, &[0.25, 0.5, 0.1]);
        assert_eq!(a, vec![0.75, 1.0, 0.1]);
    }
}
