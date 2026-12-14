//! Luminance to dark and light: a threshold of its own for each 8×8 block, the mean of the 5×5 blocks around it (so a
//! shadow or a gradient across a code doesn't swallow half of it); a block of little contrast takes what is around it
//! (most likely light, a code's quiet zone or its inside). Images too small for blocks take one threshold, between the
//! histogram's two peaks.

/// Dark and light pixels, row by row.
pub(crate) struct BitImage {
    pub width: usize,
    pub height: usize,
    bits: Vec<bool>,
}

impl BitImage {
    /// Whether the pixel is dark (outside the image: light).
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < self.width
            && (y as usize) < self.height
            && self.bits[y as usize * self.width + x as usize]
    }

    /// The same image, dark for light.
    pub fn inverted(&self) -> BitImage {
        BitImage { width: self.width, height: self.height, bits: self.bits.iter().map(|b| !b).collect() }
    }
}

const BLOCK: usize = 8;
/// A block whose darkest and lightest differ by less is taken as one shade.
const MIN_CONTRAST: u8 = 24;

/// The image's dark and light pixels.
pub(crate) fn binarize(width: usize, height: usize, luminance: &[u8]) -> BitImage {
    if width < BLOCK * 5 || height < BLOCK * 5 {
        return global(width, height, luminance);
    }
    let bw = width.div_ceil(BLOCK);
    let bh = height.div_ceil(BLOCK);
    // Each block's mean (its pixels clamped to the image: the last row and column of blocks overlap the ones before).
    let mut means = vec![0u8; bw * bh];
    for by in 0..bh {
        let y0 = (by * BLOCK).min(height - BLOCK);
        for bx in 0..bw {
            let x0 = (bx * BLOCK).min(width - BLOCK);
            let (mut sum, mut min, mut max) = (0u32, 255u8, 0u8);
            for y in y0..y0 + BLOCK {
                let row = &luminance[y * width + x0..y * width + x0 + BLOCK];
                for &l in row {
                    sum += l as u32;
                    min = min.min(l);
                    max = max.max(l);
                }
            }
            let mut mean = (sum / (BLOCK * BLOCK) as u32) as u8;
            if max - min <= MIN_CONTRAST {
                // One shade: taken as light (half its darkest), unless the blocks before it say it is dark.
                mean = min / 2;
                if by > 0 && bx > 0 {
                    let around = (means[(by - 1) * bw + bx] as u32
                        + 2 * means[by * bw + bx - 1] as u32
                        + means[(by - 1) * bw + bx - 1] as u32)
                        / 4;
                    if (min as u32) < around {
                        mean = around as u8;
                    }
                }
            }
            means[by * bw + bx] = mean;
        }
    }
    let mut bits = vec![false; width * height];
    for by in 0..bh {
        let y0 = (by * BLOCK).min(height - BLOCK);
        for bx in 0..bw {
            let x0 = (bx * BLOCK).min(width - BLOCK);
            let (cx, cy) = (bx.clamp(2, bw.saturating_sub(3).max(2)), by.clamp(2, bh.saturating_sub(3).max(2)));
            let mut sum = 0u32;
            for y in cy - 2..=cy + 2 {
                for x in cx - 2..=cx + 2 {
                    sum += means[y.min(bh - 1) * bw + x.min(bw - 1)] as u32;
                }
            }
            let threshold = (sum / 25) as u8;
            for y in y0..y0 + BLOCK {
                for x in x0..x0 + BLOCK {
                    bits[y * width + x] = luminance[y * width + x] <= threshold;
                }
            }
        }
    }
    BitImage { width, height, bits }
}

/// One threshold for all of it: the deepest valley between the histogram's darkest peak and its highest.
fn global(width: usize, height: usize, luminance: &[u8]) -> BitImage {
    let mut buckets = [0u32; 32];
    for &l in &luminance[..width * height] {
        buckets[(l >> 3) as usize] += 1;
    }
    let first = (0..32).max_by_key(|&i| buckets[i]).unwrap_or(0);
    // The second peak: far from the first and high.
    let second = (0..32)
        .max_by_key(|&i| {
            let d = (i as i64 - first as i64).abs();
            buckets[i] as i64 * d * d
        })
        .unwrap_or(31);
    let (lo, hi) = (first.min(second), first.max(second));
    let threshold = if hi - lo <= 1 {
        128
    } else {
        let valley = (lo + 1..hi)
            .max_by_key(|&i| {
                let from_lo = (i - lo) as i64;
                from_lo * from_lo * (hi - i) as i64 * (buckets[first] as i64 - buckets[i] as i64)
            })
            .unwrap_or((lo + hi) / 2);
        (valley << 3) as u8
    };
    let bits = luminance[..width * height].iter().map(|&l| l < threshold).collect();
    BitImage { width, height, bits }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shadow_across_the_image_is_thresholded_locally() {
        let (w, h) = (96, 96);
        // Stripes 4 px wide, the light ones fading from 250 to 120 across, the dark ones 30 less than the light.
        let lum: Vec<u8> = (0..w * h)
            .map(|i| {
                let (x, _y) = (i % w, i / w);
                let light = 250 - (130 * x / w) as u8;
                if (x / 4) % 2 == 0 { light - 60 } else { light }
            })
            .collect();
        let bits = binarize(w, h, &lum);
        for x in 8..w - 8 {
            assert_eq!(bits.get(x as i32, 40), (x / 4) % 2 == 0, "{x}");
        }
    }
}
