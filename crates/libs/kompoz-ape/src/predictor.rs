//! The predictor of 3.95 and later: per channel, a first-order filter (31/32) around a 4-tap adaptive prediction of
//! the channel's own past, and (stereo) a 5-tap one of the other channel's output, its coefficients moved by
//! sign-sign adaptation. Its arithmetic is 32-bit, wrapping as the format's encoder's does.

use crate::filter::sign;

/// The history's length before it is moved back, and the part of it a sample reads.
const HISTORY: usize = 512;
const WINDOW: usize = 50;

// Where in the history (from the current sample) each part of it is: the channels' past values (A: its own, B: the
// other's), and their adaptation signs.
const Y_DELAY_A: usize = 50;
const Y_DELAY_B: usize = 42;
const X_DELAY_A: usize = 34;
const X_DELAY_B: usize = 26;
const Y_ADAPT_A: usize = 18;
const X_ADAPT_A: usize = 14;
const Y_ADAPT_B: usize = 10;
const X_ADAPT_B: usize = 5;

const INITIAL_A: [i32; 4] = [360, 317, -109, 98];

pub(crate) struct Predictor {
    buf: Vec<i32>,
    at: usize,
    last_a: [i32; 2],
    filter_a: [i32; 2],
    filter_b: [i32; 2],
    coeffs_a: [[i32; 4]; 2],
    coeffs_b: [[i32; 5]; 2],
}

impl Predictor {
    pub(crate) fn new() -> Predictor {
        let mut p = Predictor {
            buf: vec![0; HISTORY + WINDOW],
            at: 0,
            last_a: [0; 2],
            filter_a: [0; 2],
            filter_b: [0; 2],
            coeffs_a: [INITIAL_A; 2],
            coeffs_b: [[0; 5]; 2],
        };
        p.reset();
        p
    }

    /// A frame's start.
    pub(crate) fn reset(&mut self) {
        self.buf.fill(0);
        self.at = 0;
        self.last_a = [0; 2];
        self.filter_a = [0; 2];
        self.filter_b = [0; 2];
        self.coeffs_a = [INITIAL_A; 2];
        self.coeffs_b = [[0; 5]; 2];
    }

    fn advance(&mut self) {
        self.at += 1;
        if self.at == HISTORY {
            self.buf.copy_within(HISTORY..HISTORY + WINDOW, 0);
            self.at = 0;
        }
    }

    /// One stereo channel's sample (`filter` 0: the first channel coded, 1: the second).
    fn stereo_one(
        &mut self,
        value: i32,
        filter: usize,
        delay_a: usize,
        delay_b: usize,
        adapt_a: usize,
        adapt_b: usize,
    ) -> i32 {
        let b = &mut self.buf[self.at..self.at + WINDOW + 1];
        b[delay_a] = self.last_a[filter];
        b[adapt_a] = sign(b[delay_a]);
        b[delay_a - 1] = b[delay_a].wrapping_sub(b[delay_a - 1]);
        b[adapt_a - 1] = sign(b[delay_a - 1]);
        let ca = &mut self.coeffs_a[filter];
        let mut prediction_a = 0i32;
        for i in 0..4 {
            prediction_a = prediction_a.wrapping_add(b[delay_a - i].wrapping_mul(ca[i]));
        }

        b[delay_b] = self.filter_a[filter ^ 1].wrapping_sub(self.filter_b[filter].wrapping_mul(31) >> 5);
        b[adapt_b] = sign(b[delay_b]);
        b[delay_b - 1] = b[delay_b].wrapping_sub(b[delay_b - 1]);
        b[adapt_b - 1] = sign(b[delay_b - 1]);
        self.filter_b[filter] = self.filter_a[filter ^ 1];
        let cb = &mut self.coeffs_b[filter];
        let mut prediction_b = 0i32;
        for i in 0..5 {
            prediction_b = prediction_b.wrapping_add(b[delay_b - i].wrapping_mul(cb[i]));
        }

        self.last_a[filter] = value.wrapping_add(prediction_a.wrapping_add(prediction_b >> 1) >> 10);
        self.filter_a[filter] = self.last_a[filter].wrapping_add(self.filter_a[filter].wrapping_mul(31) >> 5);

        let s = sign(value);
        for i in 0..4 {
            ca[i] = ca[i].wrapping_add(b[adapt_a - i].wrapping_mul(s));
        }
        for i in 0..5 {
            cb[i] = cb[i].wrapping_add(b[adapt_b - i].wrapping_mul(s));
        }
        self.filter_a[filter]
    }

    /// The two channels' samples, in place (`y` coded first).
    pub(crate) fn stereo(&mut self, y: &mut [i32], x: &mut [i32]) {
        for (y, x) in y.iter_mut().zip(x.iter_mut()) {
            *y = self.stereo_one(*y, 0, Y_DELAY_A, Y_DELAY_B, Y_ADAPT_A, Y_ADAPT_B);
            *x = self.stereo_one(*x, 1, X_DELAY_A, X_DELAY_B, X_ADAPT_A, X_ADAPT_B);
            self.advance();
        }
    }

    /// A single channel's samples, in place.
    pub(crate) fn mono(&mut self, data: &mut [i32]) {
        let mut current = self.last_a[0];
        for v in data {
            let a = *v;
            let b = &mut self.buf[self.at..self.at + WINDOW + 1];
            b[Y_DELAY_A] = current;
            b[Y_DELAY_A - 1] = b[Y_DELAY_A].wrapping_sub(b[Y_DELAY_A - 1]);
            let ca = &mut self.coeffs_a[0];
            let mut prediction = 0i32;
            for i in 0..4 {
                prediction = prediction.wrapping_add(b[Y_DELAY_A - i].wrapping_mul(ca[i]));
            }
            current = a.wrapping_add(prediction >> 10);
            b[Y_ADAPT_A] = sign(b[Y_DELAY_A]);
            b[Y_ADAPT_A - 1] = sign(b[Y_DELAY_A - 1]);
            let s = sign(a);
            for i in 0..4 {
                ca[i] = ca[i].wrapping_add(b[Y_ADAPT_A - i].wrapping_mul(s));
            }
            self.advance();
            self.filter_a[0] = current.wrapping_add(self.filter_a[0].wrapping_mul(31) >> 5);
            *v = self.filter_a[0];
        }
        self.last_a[0] = current;
    }
}
