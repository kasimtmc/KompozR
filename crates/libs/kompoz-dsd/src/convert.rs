//! The converter: per channel, the first stage on the bits (tables of a byte's eight taps), then the halving stages.

use crate::filter::{ATTENUATION_DB, gain, kaiser_taps, lowpass};
use crate::{Error, PcmRate};

/// The first stage: an FIR of `8 * tables.len()` taps on the ±1 bits, decimating by 8 (one output a byte), its
/// taps grouped by the byte they fall on: `tables[j][byte]` is the sum over a byte's bits of their taps, the byte
/// `j` bytes before the newest.
#[derive(Clone, Debug)]
struct BitStage {
    tables: Vec<[f64; 256]>,
    taps: Vec<f64>,
}

impl BitStage {
    fn new(taps: Vec<f64>) -> BitStage {
        let tables = taps
            .as_chunks::<8>()
            .0
            .iter()
            .map(|group| {
                let mut table = [0.0; 256];
                for (byte, entry) in table.iter_mut().enumerate() {
                    // (the byte's bits in time order, its MSB first: tap k of the group is k bits before the
                    // byte's last, its LSB)
                    *entry = (0..8).map(|k| if byte >> k & 1 == 1 { group[k] } else { -group[k] }).sum();
                }
                table
            })
            .collect();
        BitStage { tables, taps }
    }
}

/// A halving stage: an FIR decimating by 2.
#[derive(Clone, Debug)]
struct HalfStage {
    taps: Vec<f64>,
}

/// One channel's state through the stages.
#[derive(Clone, Debug)]
struct Channel {
    /// The last bytes, twice over (each written at `at` and `at + len`), so the newest `len` are one slice.
    bytes: Vec<u8>,
    at: usize,
    /// Each halving stage's last inputs (twice over, as `bytes`), where it writes next and whether its next input
    /// makes an output.
    history: Vec<(Vec<f64>, usize, bool)>,
}

/// DSD converted to PCM: DSD's 1-bit samples (bytes of eight, the earliest bit the most significant: DSDIFF's
/// order; DSF's is reversed by [`reverse_bits`](crate::reverse_bits)), interleaved byte by byte across the channels,
/// in; PCM out, interleaved `f32` (a DSD bit of 1 is +1.0, of 0 −1.0: the full scale of the 1-bit signal, so SACD's
/// 0 dB, 50 % modulation, is −6 dBFS).
#[derive(Clone, Debug)]
pub struct DsdToPcm {
    dsd_rate: u32,
    pcm_rate: u32,
    channels: usize,
    first: BitStage,
    halves: Vec<HalfStage>,
    state: Vec<Channel>,
    /// A last byte of a frame not yet whole (fewer bytes than channels).
    held: Vec<u8>,
    /// Each channel's outputs of the packet being converted, before they are interleaved.
    scratch: Vec<Vec<f64>>,
}

impl DsdToPcm {
    /// A converter of `channels` channels of DSD at `dsd_rate` bits a second (64, 128, 256 or 512 times 44.1 or 48
    /// kHz: DSD64 2.8224 MHz to DSD512 22.5792 MHz, and the 48 kHz family's 3.072 to 24.576 MHz) into PCM at `pcm`'s
    /// rate.
    pub fn new(dsd_rate: u32, channels: usize, pcm: PcmRate) -> Result<DsdToPcm, Error> {
        if !(1..=8).contains(&channels) {
            return Err(Error::Unsupported("1 to 8 channels"));
        }
        let base = [44_100, 48_000]
            .into_iter()
            .find(|base| [64, 128, 256, 512].iter().any(|m| base * m == dsd_rate))
            .ok_or(Error::Unsupported("a DSD rate of 64, 128, 256 or 512 times 44.1 or 48 kHz"))?;
        let (pass, keep, pcm_rate) = match pcm {
            PcmRate::High => (40_000.0, 68_000.0, base * 4),
            PcmRate::Standard => (30_000.0, f64::from(base), base * 2),
        };
        let a = ATTENUATION_DB;
        // (the first stage: from the bits to an eighth of their rate; then halves down to the output's rate, the
        // last one flat to `pass` and down from `keep`, every one before it down wherever its output would fold
        // into what the rest keeps)
        let dsd = f64::from(dsd_rate);
        let after_first = dsd / 8.0;
        let stop = after_first - keep;
        let taps = kaiser_taps(a, stop - pass, dsd).next_multiple_of(8);
        let first = BitStage::new(lowpass(taps, pass, stop, dsd));
        let mut halves = Vec::new();
        let mut rate = after_first;
        while rate > f64::from(pcm_rate) {
            let out = rate / 2.0;
            let stop = if out == f64::from(pcm_rate) { keep } else { out - keep };
            let taps = kaiser_taps(a, stop - pass, rate);
            halves.push(HalfStage { taps: lowpass(taps, pass, stop, rate) });
            rate = out;
        }
        let state = (0..channels).map(|_| Channel::new(&first, &halves)).collect();
        Ok(DsdToPcm {
            dsd_rate,
            pcm_rate,
            channels,
            first,
            halves,
            state,
            held: Vec::new(),
            scratch: vec![Vec::new(); channels],
        })
    }

    pub fn dsd_rate(&self) -> u32 {
        self.dsd_rate
    }

    /// The PCM's samples a second.
    pub fn pcm_rate(&self) -> u32 {
        self.pcm_rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// DSD bytes in (interleaved byte by byte across the channels; a frame's last bytes may come with the next
    /// call), PCM appended to `out`, interleaved; the PCM sample frames given.
    pub fn convert(&mut self, dsd: &[u8], out: &mut Vec<f32>) -> usize {
        let channels = self.channels;
        let mut frames: Vec<u8>;
        let data = if self.held.is_empty() {
            dsd
        } else {
            frames = std::mem::take(&mut self.held);
            frames.extend_from_slice(dsd);
            frames.as_slice()
        };
        let whole = data.len() / channels * channels;
        for (c, scratch) in self.scratch.iter_mut().enumerate() {
            scratch.clear();
            let state = &mut self.state[c];
            for &byte in data[..whole].iter().skip(c).step_by(channels) {
                let x = state.first(&self.first, byte);
                state.halves(&self.halves, 0, x, scratch);
            }
        }
        self.held = data[whole..].to_vec();
        let n = self.scratch[0].len();
        out.reserve(n * channels);
        for i in 0..n {
            out.extend(self.scratch.iter().map(|s| s[i] as f32));
        }
        n
    }

    /// Everything before forgotten (a seek): the filters start again from silence (the bits' history all zeros,
    /// −1.0, would be a step).
    pub fn reset(&mut self) {
        self.state = (0..self.channels).map(|_| Channel::new(&self.first, &self.halves)).collect();
        self.held.clear();
    }

    /// How late the PCM is behind the DSD, in PCM sample frames (the filters are linear-phase: half their lengths,
    /// each at its rate; 0.2 to 0.35 ms).
    pub fn delay_frames(&self) -> f64 {
        let dsd = f64::from(self.dsd_rate);
        let mut seconds = (self.first.taps.len() - 1) as f64 / 2.0 / dsd;
        let mut rate = dsd / 8.0;
        for h in &self.halves {
            seconds += (h.taps.len() - 1) as f64 / 2.0 / rate;
            rate /= 2.0;
        }
        seconds * f64::from(self.pcm_rate)
    }

    /// The whole conversion's gain, in dB, for a tone of `hz` in the DSD (one past the PCM's Nyquist frequency is
    /// what is left of it where it folds down): each stage's gain at the frequency its input has it at.
    pub fn response_db(&self, hz: f64) -> f64 {
        let fold = |f: f64, rate: f64| {
            let f = f.rem_euclid(rate);
            if f > rate / 2.0 { rate - f } else { f }
        };
        let dsd = f64::from(self.dsd_rate);
        let mut f = fold(hz, dsd);
        let mut g = gain(&self.first.taps, f, dsd);
        let mut rate = dsd / 8.0;
        f = fold(f, rate);
        for h in &self.halves {
            g *= gain(&h.taps, f, rate);
            rate /= 2.0;
            f = fold(f, rate);
        }
        20.0 * g.max(1e-300).log10()
    }

    /// Where a tone of `hz` in the DSD comes out in the PCM (folded down where it is past the PCM's Nyquist).
    pub fn folds_to(&self, hz: f64) -> f64 {
        let rate = f64::from(self.pcm_rate);
        let f = hz.rem_euclid(rate);
        if f > rate / 2.0 { rate - f } else { f }
    }

    /// The taps of each stage, the first's at the DSD rate first (what the filter is: for the docs and tests).
    pub fn stage_taps(&self) -> Vec<usize> {
        std::iter::once(self.first.taps.len()).chain(self.halves.iter().map(|h| h.taps.len())).collect()
    }
}

impl Channel {
    fn new(first: &BitStage, halves: &[HalfStage]) -> Channel {
        let n = first.tables.len();
        // (silence's history: DSD's idle pattern, 0x69, whose bits average 0)
        Channel {
            bytes: vec![0x69; 2 * n],
            at: 0,
            history: halves.iter().map(|h| (vec![0.0; 2 * h.taps.len()], 0, false)).collect(),
        }
    }

    /// A byte through the first stage: its output.
    fn first(&mut self, stage: &BitStage, byte: u8) -> f64 {
        let n = stage.tables.len();
        self.bytes[self.at] = byte;
        self.bytes[self.at + n] = byte;
        // (the newest byte is `at`'s: the window `at - n + 1 ..= at`, of the second copy)
        let newest = self.at + n;
        self.at = if self.at + 1 == n { 0 } else { self.at + 1 };
        let mut y = 0.0;
        for (j, table) in stage.tables.iter().enumerate() {
            y += table[usize::from(self.bytes[newest - j])];
        }
        y
    }

    /// An input of halving stage `i` (and on, through the later stages): the outputs of the last appended to `out`.
    fn halves(&mut self, stages: &[HalfStage], i: usize, x: f64, out: &mut Vec<f64>) {
        let Some(stage) = stages.get(i) else {
            out.push(x);
            return;
        };
        let n = stage.taps.len();
        let (buf, at, odd) = &mut self.history[i];
        buf[*at] = x;
        buf[*at + n] = x;
        let newest = *at + n;
        *at = if *at + 1 == n { 0 } else { *at + 1 };
        *odd = !*odd;
        if !*odd {
            return;
        }
        let window = &buf[newest + 1 - n..=newest];
        // (tap k on the input k before the newest: the taps are symmetric, a linear-phase filter's, so the window
        // in time order takes them as they are; four sums at once, which the compiler vectorizes)
        let mut sums = [0.0f64; 4];
        let (taps, rest_taps) = stage.taps.as_chunks::<4>();
        let (xs, rest_xs) = window.as_chunks::<4>();
        for (h, x) in taps.iter().zip(xs) {
            for k in 0..4 {
                sums[k] += h[k] * x[k];
            }
        }
        let tail: f64 = rest_taps.iter().zip(rest_xs).map(|(h, x)| h * x).sum();
        let y = (sums[0] + sums[1]) + (sums[2] + sums[3]) + tail;
        self.halves(stages, i + 1, y, out);
    }
}
