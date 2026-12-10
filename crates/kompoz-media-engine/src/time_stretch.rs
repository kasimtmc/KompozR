//! Changing audio's speed (stage 17 V8), for engines whose platform doesn't (Android's MediaCodec engine; stage 18's
//! transformer's SpeedProvider): [`TimeStretch`] keeps the pitch (WSOLA: overlapping windows of the input laid at the
//! output's pace, each placed where it best continues the last — by cross-correlation within a search range — and
//! cross-faded into it), or, when the pitch may follow the speed, resamples (linear interpolation: a tape played
//! faster). Interleaved `f32` samples of any number of channels; 0.25× to 4×.
//!
//! The windows are SoundTouch's usual: 40 ms windows, 10 ms overlaps, a 15 ms search — good for speech and music
//! alike at the rates players offer.

/// A speed changer for one stream (see the module).
#[derive(Debug)]
pub struct TimeStretch {
    channels: usize,
    rate: u32,
    speed: f64,
    keep_pitch: bool,
    /// Input not used yet (interleaved).
    input: Vec<f32>,
    /// The last window's tail, cross-faded into the next window (WSOLA).
    tail: Vec<f32>,
    /// Where the next window is taken from, in input frames (fractional: hops of `(window - overlap) · speed`): the
    /// best continuation is searched for around it (`search` frames either side), the input before it kept for that.
    position: f64,
    window: usize,
    overlap: usize,
    search: usize,
}

impl TimeStretch {
    /// A stretcher of `channels` × `rate` Hz audio.
    pub fn new(channels: usize, rate: u32) -> TimeStretch {
        let ms = |ms: u32| (rate as usize * ms as usize / 1000).max(1);
        TimeStretch {
            channels: channels.max(1),
            rate,
            speed: 1.0,
            keep_pitch: true,
            input: Vec::new(),
            tail: Vec::new(),
            position: 0.0,
            window: ms(40),
            overlap: ms(10),
            search: ms(15),
        }
    }

    /// The speed (clamped to 0.25..4) and whether the pitch is kept, from the next samples on.
    pub fn set(&mut self, speed: f32, keep_pitch: bool) {
        let speed = f64::from(speed.clamp(0.25, 4.0));
        if (speed - self.speed).abs() > 1e-9 || keep_pitch != self.keep_pitch {
            self.speed = speed;
            self.keep_pitch = keep_pitch;
        }
    }

    /// The speed.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// The sample rate.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Forgets what it holds (a seek).
    pub fn clear(&mut self) {
        self.input.clear();
        self.tail.clear();
        self.position = 0.0;
    }

    /// Input frames held but not yet played out (what the output lags behind the input by, before the speed).
    pub fn latency_frames(&self) -> f64 {
        (self.input.len() / self.channels) as f64 - self.position + (self.tail.len() / self.channels) as f64
    }

    /// Takes `samples` in and appends what can be played of them so far to `out`.
    pub fn process(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        if (self.speed - 1.0).abs() < 1e-6 && self.input.is_empty() && self.tail.is_empty() {
            out.extend_from_slice(samples);
            return;
        }
        self.input.extend_from_slice(samples);
        if self.keep_pitch { self.wsola(out) } else { self.resample(out) }
    }

    /// Whatever it holds, played out (the end of the stream).
    pub fn drain(&mut self, out: &mut Vec<f32>) {
        if self.input.is_empty() && self.tail.is_empty() {
            return;
        }
        let silence = vec![0.0; (self.window + 2 * self.search) * self.channels];
        self.process(&silence, out);
        out.extend_from_slice(&self.tail);
        self.clear();
    }

    fn resample(&mut self, out: &mut Vec<f32>) {
        let c = self.channels;
        let frames = self.input.len() / c;
        while self.position + 1.0 < frames as f64 {
            let i = self.position.floor() as usize;
            let f = (self.position - i as f64) as f32;
            for k in 0..c {
                let a = self.input[i * c + k];
                let b = self.input[(i + 1) * c + k];
                out.push(a + (b - a) * f);
            }
            self.position += self.speed;
        }
        let used = (self.position.floor() as usize).min(frames);
        self.input.drain(..used * c);
        self.position -= used as f64;
    }

    fn wsola(&mut self, out: &mut Vec<f32>) {
        let c = self.channels;
        let (window, overlap, search) = (self.window, self.overlap, self.search);
        let piece_len = window - overlap;
        let hop = piece_len as f64 * self.speed;
        // A piece is played at 1× within itself: taken from where the output's place maps to, its sound would
        // drift across it (up to a piece's length × (1 − 1/speed): 30 ms early at 0.5×, 15 ms late at 2×). Taken
        // half that earlier or later, its middle is where it belongs, the sound on time on average.
        let bias = piece_len as f64 / 2.0 * (self.speed - 1.0);
        // (input kept behind `position`: the search's and the bias's reach)
        let history = search + (piece_len / 2).max(1) * 3 / 2 + 1;
        loop {
            let frames = self.input.len() / c;
            let centre = (self.position + bias).floor().max(0.0) as usize;
            if centre + search + window > frames {
                break;
            }
            // The offset (−search..search, as 0..2·search from `centre − search`) where the input best continues
            // the last window's tail: centred on where the piece belongs, the centre kept where all are alike (in
            // silence). (Searched only forwards, the sound came `search` early: 30 ms at 0.5×.)
            let first = search.saturating_sub(centre);
            let best = if self.tail.is_empty() {
                search
            } else {
                let score = |k: usize| {
                    let at = (centre + k - search) * c;
                    let candidate = &self.input[at..at + overlap * c];
                    let (mut dot, mut energy) = (0.0f32, 1e-9f32);
                    for (a, b) in candidate.iter().zip(&self.tail) {
                        dot += a * b;
                        energy += a * a;
                    }
                    dot / energy.sqrt()
                };
                let mut best = (search, score(search));
                for k in (first..=2 * search).step_by(if self.rate > 24_000 { 2 } else { 1 }) {
                    let v = score(k);
                    if v > best.1 + 1e-6 {
                        best = (k, v);
                    }
                }
                best.0
            };
            let at = (centre + best - search) * c;
            let piece = &self.input[at..at + window * c];
            if self.tail.is_empty() {
                out.extend_from_slice(&piece[..piece_len * c]);
            } else {
                for i in 0..overlap {
                    let t = (i as f32 + 0.5) / overlap as f32;
                    for k in 0..c {
                        out.push(self.tail[i * c + k] * (1.0 - t) + piece[i * c + k] * t);
                    }
                }
                out.extend_from_slice(&piece[overlap * c..piece_len * c]);
            }
            self.tail = piece[piece_len * c..].to_vec();
            self.position += hop;
            let drop = (self.position.floor() as usize).saturating_sub(history).min(frames);
            self.input.drain(..drop * c);
            self.position -= drop as f64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freq: f32, rate: u32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .flat_map(|i| {
                let v = (i as f32 / rate as f32 * freq * std::f32::consts::TAU).sin() * 0.5;
                [v, v]
            })
            .collect()
    }

    /// Zero crossings per second of the left channel: the tone's frequency × 2.
    fn crossings(samples: &[f32], rate: u32) -> f32 {
        let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
        let n = left.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
        n as f32 / (left.len() as f32 / rate as f32)
    }

    #[test]
    fn nothing_held_drains_to_nothing() {
        let mut s = TimeStretch::new(2, 48_000);
        s.set(1.0, true);
        let mut out = Vec::new();
        s.process(&tone(440.0, 48_000, 0.1), &mut out);
        let played = out.len();
        s.drain(&mut out);
        assert_eq!(out.len(), played, "no silence behind sound played as it is");
    }

    #[test]
    fn speed_changes_the_length_and_keeps_or_shifts_the_pitch() {
        let rate = 48_000;
        let input = tone(440.0, rate, 4.0);
        for (speed, keep) in [(2.0f32, true), (0.5, true), (1.5, false), (0.25, true), (4.0, true)] {
            let mut s = TimeStretch::new(2, rate);
            s.set(speed, keep);
            let mut out = Vec::new();
            for chunk in input.chunks(2 * 1024) {
                s.process(chunk, &mut out);
            }
            s.drain(&mut out);
            let want = input.len() as f32 / speed;
            let got = out.len() as f32;
            assert!((got - want).abs() / want < 0.06, "{speed}x: {got} samples, want about {want}");
            // (the middle, away from the ends' silence)
            let mid = &out[out.len() / 4 / 2 * 2..out.len() * 3 / 4 / 2 * 2];
            let freq = crossings(mid, rate) / 2.0;
            let expect = if keep { 440.0 } else { 440.0 * speed };
            assert!((freq - expect).abs() / expect < 0.05, "{speed}x keep {keep}: {freq} Hz, want {expect}");
        }
        // 1×: as it is.
        let mut s = TimeStretch::new(2, rate);
        let mut out = Vec::new();
        s.process(&input[..100], &mut out);
        assert_eq!(out, &input[..100]);
    }
}

#[cfg(test)]
mod timing_tests {
    use super::*;

    /// The energy-weighted centre (s) of a mono signal.
    fn centre(samples: &[f32], rate: u32) -> f32 {
        let (mut sum, mut weighted) = (0.0f64, 0.0f64);
        for (i, v) in samples.iter().enumerate() {
            let e = f64::from(v * v);
            sum += e;
            weighted += e * i as f64;
        }
        (weighted / sum / f64::from(rate)) as f32
    }

    #[test]
    fn sound_keeps_its_time_through_the_stretch() {
        // A 200 ms tone burst centred at 1.1 s of 3 s of silence: at each speed its centre at 1.1 s / speed, within
        // 8 ms (0.25×, a burst four times as long with its edges repeated: 40 ms). Before the windows were centred,
        // it came 33 ms early at 0.5× and 100 ms early at 0.25×.
        let rate = 48_000;
        let input: Vec<f32> = (0..3 * rate as usize)
            .map(|i| {
                let t = i as f32 / rate as f32;
                if (1.0..1.2).contains(&t) { (t * 523.0 * std::f32::consts::TAU).sin() * 0.5 } else { 0.0 }
            })
            .collect();
        for (speed, within) in
            [(0.5f32, 0.008), (0.75, 0.008), (1.5, 0.008), (2.0, 0.008), (3.0, 0.008), (4.0, 0.008), (0.25, 0.04)]
        {
            let mut s = TimeStretch::new(1, rate);
            s.set(speed, true);
            let mut out = Vec::new();
            for chunk in input.chunks(1024) {
                s.process(chunk, &mut out);
            }
            s.drain(&mut out);
            let got = centre(&out, rate);
            let want = 1.1 / speed;
            assert!((got - want).abs() < within, "{speed}x: the burst's centre at {got} s, want {want} s");
        }
    }
}
