//! Components' samples made rows of RGBA pixels: chroma brought to the picture's size, colors converted.

use super::{Color, Component, Frame, simd};

/// Where a component's rows of samples are: its row `first` starts at the data's `lead`th row.
#[derive(Clone, Copy, Default)]
pub(super) struct Samples<'a> {
    pub data: &'a [u8],
    pub first: usize,
    pub lead: usize,
}

impl<'a> Samples<'a> {
    fn row(&self, component: &Component, row: usize) -> &'a [u8] {
        let at = (row + self.lead - self.first) * component.stride;
        &self.data[at..at + component.stride]
    }
}

/// Room for a row of each component, and one between.
#[derive(Default)]
pub(super) struct Scratch {
    rows: [Vec<u8>; 4],
    between: Vec<u8>,
}

/// The rows of pixels from `first` on that `out` has room for.
pub(super) fn write(frame: &Frame, samples: &[Samples; 4], first: usize, out: &mut [u8], scratch: &mut Scratch) {
    let width = frame.out_width;
    for (i, out) in out.chunks_exact_mut(width * 4).enumerate() {
        let y = first + i;
        let mut rows: [&[u8]; 4] = [&[]; 4];
        let Scratch { rows: room, between } = scratch;
        for (((component, samples), room), row) in frame.components.iter().zip(samples).zip(room).zip(&mut rows) {
            *row = component_row(frame, component, samples, y, room, between);
        }
        let [a, b, c, d] = rows;
        convert(frame.color, [a, b, c, d], width, out);
    }
}

/// A component's samples for the pixels' row `y`: as they are, or made twice as wide or high (or both) with libjpeg's
/// triangle filter (three parts the nearest sample, one the next one), or the nearest of them for other sizes.
fn component_row<'a>(
    frame: &Frame,
    component: &Component,
    samples: &Samples<'a>,
    y: usize,
    room: &'a mut Vec<u8>,
    between: &mut Vec<u8>,
) -> &'a [u8] {
    let near = y * component.unit_rows / frame.unit_height;
    let row = samples.row(component, near);
    match component.upsampling {
        Upsampling::None => row,
        Upsampling::Nearest => {
            let unit = component.stride / frame.units_x;
            room.clear();
            room.extend((0..frame.out_width).map(|x| row[x * unit / frame.unit_width]));
            room
        }
        Upsampling::Triangle { wide, high } => {
            let row = if high {
                let last = component.unit_rows * frame.units_y - 1;
                let far = if y.is_multiple_of(2) { near.saturating_sub(1) } else { (near + 1).min(last) };
                let blended = if wide { &mut *between } else { &mut *room };
                blended.resize(component.stride, 0);
                for ((out, &near), &far) in blended.iter_mut().zip(row).zip(samples.row(component, far)) {
                    *out = ((near as u16 * 3 + far as u16 + 2) >> 2) as u8;
                }
                if !wide {
                    return room;
                }
                &between[..]
            } else {
                row
            };
            room.resize(component.stride * 2, 0);
            twice_as_wide(row, room);
            room
        }
    }
}

/// How a component's samples are brought to the picture's size.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Upsampling {
    None,
    Triangle { wide: bool, high: bool },
    Nearest,
}

fn twice_as_wide(row: &[u8], out: &mut [u8]) {
    let n = row.len();
    let blend = |near: u8, far: u8| ((near as u16 * 3 + far as u16 + 2) >> 2) as u8;
    out[0] = row[0];
    out[2 * n - 1] = row[n - 1];
    // Between each two samples, two: by sixteens (which the compiler makes vectors), then one by one.
    let (pairs, rest) = out[1..2 * n - 1].as_chunks_mut::<32>();
    let mut x = 0;
    for out in pairs {
        let (left, right) = (&row[x..x + 16], &row[x + 1..x + 17]);
        let (mut first, mut second) = ([0u8; 16], [0u8; 16]);
        for i in 0..16 {
            first[i] = blend(left[i], right[i]);
        }
        for i in 0..16 {
            second[i] = blend(right[i], left[i]);
        }
        for i in 0..16 {
            out[2 * i] = first[i];
            out[2 * i + 1] = second[i];
        }
        x += 16;
    }
    for (out, pair) in rest.as_chunks_mut::<2>().0.iter_mut().zip(row[x..].windows(2)) {
        *out = [blend(pair[0], pair[1]), blend(pair[1], pair[0])];
    }
}

/// `a` times `b`, both of 255, rounded.
fn times(a: u8, b: u8) -> u8 {
    let t = a as u32 * b as u32 + 128;
    ((t + (t >> 8)) >> 8) as u8
}

fn convert(color: Color, rows: [&[u8]; 4], width: usize, out: &mut [u8]) {
    let [a, b, c, d] = rows;
    match color {
        Color::Gray => {
            for (out, &a) in out.as_chunks_mut::<4>().0.iter_mut().zip(a) {
                *out = [a, a, a, 255];
            }
        }
        Color::Rgb => {
            for (((out, &a), &b), &c) in out.as_chunks_mut::<4>().0.iter_mut().zip(a).zip(b).zip(c) {
                *out = [a, b, c, 255];
            }
        }
        Color::YCbCr => simd::ycc_to_rgba(&a[..width], &b[..width], &c[..width], out),
        // (Both as Adobe writes them: inverted, 255 no ink.)
        Color::Cmyk => {
            for ((((out, &a), &b), &c), &k) in out.as_chunks_mut::<4>().0.iter_mut().zip(a).zip(b).zip(c).zip(d) {
                *out = [times(a, k), times(b, k), times(c, k), 255];
            }
        }
        Color::Ycck => {
            simd::ycc_to_rgba(&a[..width], &b[..width], &c[..width], out);
            for (out, &k) in out.as_chunks_mut::<4>().0.iter_mut().zip(d) {
                *out = [times(255 - out[0], k), times(255 - out[1], k), times(255 - out[2], k), 255];
            }
        }
    }
}
