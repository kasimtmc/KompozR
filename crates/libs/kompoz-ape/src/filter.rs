//! The NN filters: adaptive FIR filters of 16 to 1280 taps over 16-bit history (saturated), their coefficients moved
//! by sign-sign adaptation each sample, the adaptation's steps from the output's size against its running average
//! (3.98 and later) or of a fixed size (before).

/// The orders and fractional bits of each compression level's filters, in the order they are applied (fast has
/// none).
pub(crate) const LEVELS: [&[(usize, u32)]; 5] =
    [&[], &[(16, 11)], &[(64, 11)], &[(32, 10), (256, 13)], &[(16, 11), (256, 13), (1280, 15)]];

/// How many samples the history holds past the filter's window before it is moved back.
const WINDOW: usize = 512;

pub(crate) struct NnFilter {
    order: usize,
    shift: u32,
    coeffs: Vec<i16>,
    /// The outputs (saturated to 16 bits), the window `[at - order, at)`.
    history: Vec<i16>,
    /// The adaptation steps, the same window.
    adapt: Vec<i16>,
    at: usize,
    average: i32,
}

pub(crate) fn sign(x: i32) -> i32 {
    i32::from(x < 0) - i32::from(x > 0)
}

impl NnFilter {
    pub(crate) fn new(order: usize, shift: u32) -> NnFilter {
        NnFilter {
            order,
            shift,
            coeffs: vec![0; order],
            history: vec![0; order + WINDOW],
            adapt: vec![0; order + WINDOW],
            at: order,
            average: 0,
        }
    }

    /// A frame's start: everything zero.
    pub(crate) fn reset(&mut self) {
        self.coeffs.fill(0);
        self.history[..self.order].fill(0);
        self.adapt[..self.order].fill(0);
        self.at = self.order;
        self.average = 0;
    }

    /// The filter run over `data` in place (`old`: a file before 3.98).
    pub(crate) fn apply(&mut self, data: &mut [i32], old: bool) {
        let order = self.order;
        let round = 1i64 << (self.shift - 1);
        for x in data {
            let input = *x;
            let step = sign(input) as i16;
            let from = self.at - order;
            let history = &self.history[from..self.at];
            let adapt = &self.adapt[from..self.at];
            let mut dot = 0i32;
            for ((c, &h), &a) in self.coeffs.iter_mut().zip(history).zip(adapt) {
                dot = dot.wrapping_add(i32::from(*c) * i32::from(h));
                *c = c.wrapping_add(step.wrapping_mul(a));
            }
            let output = (((i64::from(dot) + round) >> self.shift) as i32).wrapping_add(input);
            *x = output;
            let at = self.at;
            self.history[at] = output.clamp(-32768, 32767) as i16;
            if old {
                self.adapt[at] = if output == 0 { 0 } else { (((output >> 28) & 8) - 4) as i16 };
                self.adapt[at - 4] >>= 1;
                self.adapt[at - 8] >>= 1;
            } else {
                let magnitude = output.unsigned_abs();
                self.adapt[at] = if magnitude == 0 {
                    0
                } else {
                    let big = i64::from(magnitude) > i64::from(self.average) * 3;
                    let bigger = magnitude > self.average.wrapping_add(self.average / 3) as u32;
                    (sign(output) * (8 << (u32::from(big) + u32::from(bigger)))) as i16
                };
                self.average = self.average.wrapping_add(magnitude.wrapping_sub(self.average as u32) as i32 / 16);
                self.adapt[at - 1] >>= 1;
                self.adapt[at - 2] >>= 1;
                self.adapt[at - 8] >>= 1;
            }
            self.at += 1;
            if self.at == self.history.len() {
                let len = self.history.len();
                self.history.copy_within(len - order.., 0);
                self.adapt.copy_within(len - order.., 0);
                self.at = order;
            }
        }
    }
}
