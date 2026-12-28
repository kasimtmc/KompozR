//! The parts that work on many samples at once: the 8 x 8 inverse DCT and YCbCr made RGBA, with SSE2 on x86-64 and
//! NEON on 64-bit Arm (both always there), plain code elsewhere. All of it integers, with the same results.

/// The transform's constants (12 bits): what each odd coefficient (1, 3, 5, 7) adds to the first four samples; the
/// last four are mirrored.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64", test))]
const ODD: [[i16; 4]; 4] =
    [[5683, 4816, 3219, 1131], [4816, -1129, -5681, -3218], [3219, -5681, 1132, 4816], [1131, -3218, 4816, -5680]];

/// The second pass's rounding: half of the 17 bits shifted out, with the first pass's, and the samples' middle (128).
const SECOND: i32 = 512 + 65536 + (128 << 17);

/// BT.601's full-range constants, 14 bits.
const RED_CR: i16 = 22970;
const GREEN_CR: i16 = -11700;
const GREEN_CB: i16 = -5638;
const BLUE_CB: i16 = 29032;
const ROUND: i32 = (1 << 13) - 1;

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
pub(super) use vectors::{inverse_8x8, ycc_to_rgba};
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
pub(super) use {inverse_8x8_plain as inverse_8x8, ycc_to_rgba_plain as ycc_to_rgba};

/// A block's 8 x 8 samples (`FEW`: only the first four coefficients of its first four rows aren't zero).
#[cfg(any(not(any(target_arch = "x86_64", target_arch = "aarch64")), test))]
pub(super) fn inverse_8x8_plain<const FEW: bool>(block: &[i16; 64], out: &mut [u8], stride: usize) {
    #[inline(always)]
    fn pass<const FEW: bool>(x: [i32; 8], round: i32) -> [i32; 8] {
        let [x0, x1, x2, x3, x4, x5, x6, x7] = x;
        let (even, odd) = if FEW {
            let z = (x1 + x3) * 4816;
            (
                [x0 * 4096 + x2 * 5352, x0 * 4096 + x2 * 2217],
                [z + x1 * 867, z - x3 * 5945, z - x3 * 10497 - x1 * 1597, z - x1 * 3685 - x3 * 8034],
            )
        } else {
            let z = (x2 + x6) * 2217;
            let (p1, p2, p3, p4) = (x7 + x1, x5 + x3, (x7 + x3) * -8034, (x5 + x1) * -1597);
            let p5 = (x7 + x3 + x5 + x1) * 4816;
            let (p1, p2) = (p5 - p1 * 3685, p5 - p2 * 10497);
            (
                [(x0 + x4) * 4096 + z + x2 * 3135, (x0 - x4) * 4096 + z - x6 * 7567],
                [x1 * 6149 + p1 + p4, x3 * 12586 + p2 + p3, x5 * 8410 + p2 + p4, x7 * 1223 + p1 + p3],
            )
        };
        let (a, b) = if FEW {
            (x0 * 4096 - x2 * 2217, x0 * 4096 - x2 * 5352)
        } else {
            let z = (x2 + x6) * 2217;
            ((x0 - x4) * 4096 - z + x6 * 7567, (x0 + x4) * 4096 - z - x2 * 3135)
        };
        let even = [even[0] + round, even[1] + round, a + round, b + round];
        [
            even[0] + odd[0],
            even[1] + odd[1],
            even[2] + odd[2],
            even[3] + odd[3],
            even[3] - odd[3],
            even[2] - odd[2],
            even[1] - odd[1],
            even[0] - odd[0],
        ]
    }
    let mut rows = [0i32; 64];
    for u in 0..if FEW { 4 } else { 8 } {
        let column = pass::<FEW>(std::array::from_fn(|v| block[v * 8 + u] as i32), 512);
        for (y, sample) in column.into_iter().enumerate() {
            rows[y * 8 + u] = (sample >> 10).clamp(i16::MIN as i32, i16::MAX as i32);
        }
    }
    for (row, out) in rows.as_chunks::<8>().0.iter().zip(out.chunks_mut(stride)) {
        let samples = pass::<FEW>(*row, SECOND);
        for (out, sample) in out[..8].iter_mut().zip(samples) {
            *out = (sample >> 17).clamp(0, 255) as u8;
        }
    }
}

/// YCbCr samples made opaque RGBA.
#[inline(always)]
pub(super) fn ycc_to_rgba_plain(y: &[u8], cb: &[u8], cr: &[u8], out: &mut [u8]) {
    for (((out, &y), &cb), &cr) in out.as_chunks_mut::<4>().0.iter_mut().zip(y).zip(cb).zip(cr) {
        let (y, cb, cr) = (((y as i32) << 14) + ROUND, cb as i32 - 128, cr as i32 - 128);
        let byte = |v: i32| (v >> 14).clamp(0, 255) as u8;
        *out = [
            byte(y + cr * RED_CR as i32),
            byte(y + cr * GREEN_CR as i32 + cb * GREEN_CB as i32),
            byte(y + cb * BLUE_CB as i32),
            255,
        ];
    }
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
mod vectors {
    use super::arch::{I16x8, Wide};
    use super::*;

    /// As [`inverse_8x8_plain`].
    pub(in super::super) fn inverse_8x8<const FEW: bool>(block: &[i16; 64], out: &mut [u8], stride: usize) {
        #[inline(always)]
        fn pass<const FEW: bool, const SHIFT: i32>(x: [I16x8; 8], round: i32) -> [I16x8; 8] {
            let [x0, x1, x2, x3, x4, x5, x6, x7] = x;
            let (a, b, c, d);
            if FEW {
                let middle = Wide::products(x0, x2, 4096, 0).plus(round);
                let (near, far) = (Wide::products(x2, x0, 5352, 0), Wide::products(x2, x0, 2217, 0));
                (a, b, c, d) = (middle.add(near), middle.add(far), middle.sub(far), middle.sub(near));
            } else {
                let sum = Wide::products(x0, x4, 4096, 4096).plus(round);
                let difference = Wide::products(x0, x4, 4096, -4096).plus(round);
                let (near, far) = (Wide::products(x2, x6, 5352, 2217), Wide::products(x2, x6, 2217, -5350));
                (a, b, c, d) = (sum.add(near), difference.add(far), difference.sub(far), sum.sub(near));
            }
            let odd = ODD.map(|[c1, c3, c5, c7]| {
                let low = Wide::products(x1, x3, c1, c3);
                if FEW { low } else { low.add(Wide::products(x5, x7, c5, c7)) }
            });
            [
                a.add(odd[0]).narrow::<SHIFT>(),
                b.add(odd[1]).narrow::<SHIFT>(),
                c.add(odd[2]).narrow::<SHIFT>(),
                d.add(odd[3]).narrow::<SHIFT>(),
                d.sub(odd[3]).narrow::<SHIFT>(),
                c.sub(odd[2]).narrow::<SHIFT>(),
                b.sub(odd[1]).narrow::<SHIFT>(),
                a.sub(odd[0]).narrow::<SHIFT>(),
            ]
        }
        let rows = block.as_chunks::<8>().0;
        let x = std::array::from_fn(|v| I16x8::load(&rows[v]));
        let y = I16x8::transpose(pass::<FEW, 10>(x, 512));
        let samples = I16x8::to_bytes_transposed(pass::<FEW, 17>(y, SECOND));
        for (samples, out) in samples.iter().zip(out.chunks_mut(stride)) {
            out[..8].copy_from_slice(samples);
        }
    }

    /// As [`ycc_to_rgba_plain`].
    pub(in super::super) fn ycc_to_rgba(y: &[u8], cb: &[u8], cr: &[u8], out: &mut [u8]) {
        let (out8, _) = out.as_chunks_mut::<32>();
        let (y8, cb8, cr8) = (y.as_chunks::<8>().0, cb.as_chunks::<8>().0, cr.as_chunks::<8>().0);
        let mut done = 0;
        for (((out, y), cb), cr) in out8.iter_mut().zip(y8).zip(cb8).zip(cr8) {
            let (y, cb, cr) = (I16x8::bytes(y), I16x8::bytes(cb).less(128), I16x8::bytes(cr).less(128));
            let r = Wide::products(y, cr, 16384, RED_CR).plus(ROUND).narrow::<14>();
            let g = Wide::products(y, cb, 16384, GREEN_CB).plus(ROUND).add(Wide::products(cr, cr, GREEN_CR, 0));
            let b = Wide::products(y, cb, 16384, BLUE_CB).plus(ROUND).narrow::<14>();
            I16x8::store_rgb(r, g.narrow::<14>(), b, out);
            done += 8;
        }
        ycc_to_rgba_plain(&y[done..], &cb[done..], &cr[done..], &mut out[done * 4..]);
    }
}

#[cfg(target_arch = "x86_64")]
mod arch {
    use std::arch::x86_64::*;

    #[derive(Clone, Copy)]
    pub(super) struct I16x8(__m128i);

    /// Eight 32-bit numbers.
    #[derive(Clone, Copy)]
    pub(super) struct Wide(__m128i, __m128i);

    // SSE2 is part of x86-64: its intrinsics are only unsafe where they take pointers.
    impl I16x8 {
        #[inline(always)]
        pub(super) fn load(x: &[i16; 8]) -> I16x8 {
            // SAFETY: 16 readable bytes, any alignment.
            I16x8(unsafe { _mm_loadu_si128(x.as_ptr().cast()) })
        }
        #[inline(always)]
        pub(super) fn bytes(x: &[u8; 8]) -> I16x8 {
            unsafe { I16x8(_mm_unpacklo_epi8(_mm_cvtsi64_si128(i64::from_le_bytes(*x)), _mm_setzero_si128())) }
        }
        #[inline(always)]
        pub(super) fn less(self, n: i16) -> I16x8 {
            unsafe { I16x8(_mm_sub_epi16(self.0, _mm_set1_epi16(n))) }
        }
        #[inline(always)]
        pub(super) fn transpose(x: [I16x8; 8]) -> [I16x8; 8] {
            unsafe {
                let pair = |a: I16x8, b: I16x8| (_mm_unpacklo_epi16(a.0, b.0), _mm_unpackhi_epi16(a.0, b.0));
                let (a0, a1) = pair(x[0], x[1]);
                let (a2, a3) = pair(x[2], x[3]);
                let (a4, a5) = pair(x[4], x[5]);
                let (a6, a7) = pair(x[6], x[7]);
                let pair = |a, b| (_mm_unpacklo_epi32(a, b), _mm_unpackhi_epi32(a, b));
                let (b0, b1) = pair(a0, a2);
                let (b2, b3) = pair(a1, a3);
                let (b4, b5) = pair(a4, a6);
                let (b6, b7) = pair(a5, a7);
                let low = |a, b| I16x8(_mm_unpacklo_epi64(a, b));
                let high = |a, b| I16x8(_mm_unpackhi_epi64(a, b));
                [
                    low(b0, b4),
                    high(b0, b4),
                    low(b1, b5),
                    high(b1, b5),
                    low(b2, b6),
                    high(b2, b6),
                    low(b3, b7),
                    high(b3, b7),
                ]
            }
        }
        /// Clamped to bytes, rows and columns changed over.
        #[inline(always)]
        pub(super) fn to_bytes_transposed(x: [I16x8; 8]) -> [[u8; 8]; 8] {
            unsafe {
                // (0 4, 1 5, 2 6, 3 7: three interleavings by bytes put them in order.)
                let pack = |i: usize| _mm_packus_epi16(x[i].0, x[i + 4].0);
                let (p0, p1, p2, p3) = (pack(0), pack(1), pack(2), pack(3));
                // Rows 0 and 1, 2 and 3 (low halves), 4 and 5, 6 and 7 (high halves).
                let (a, b) = (_mm_unpacklo_epi8(p0, p1), _mm_unpacklo_epi8(p2, p3));
                let (c, d) = (_mm_unpackhi_epi8(p0, p1), _mm_unpackhi_epi8(p2, p3));
                let (e, f) = (_mm_unpacklo_epi16(a, b), _mm_unpackhi_epi16(a, b));
                let (g, h) = (_mm_unpacklo_epi16(c, d), _mm_unpackhi_epi16(c, d));
                let rows = [
                    _mm_unpacklo_epi32(e, g),
                    _mm_unpackhi_epi32(e, g),
                    _mm_unpacklo_epi32(f, h),
                    _mm_unpackhi_epi32(f, h),
                ];
                let half = |i: usize| {
                    let row =
                        if i.is_multiple_of(2) { rows[i / 2] } else { _mm_unpackhi_epi64(rows[i / 2], rows[i / 2]) };
                    _mm_cvtsi128_si64(row).to_le_bytes()
                };
                [half(0), half(1), half(2), half(3), half(4), half(5), half(6), half(7)]
            }
        }
        /// Clamped to bytes, as opaque pixels.
        #[inline(always)]
        pub(super) fn store_rgb(r: I16x8, g: I16x8, b: I16x8, out: &mut [u8; 32]) {
            unsafe {
                let rb = _mm_packus_epi16(r.0, b.0);
                let ga = _mm_packus_epi16(g.0, _mm_set1_epi16(255));
                let (rg, ba) = (_mm_unpacklo_epi8(rb, ga), _mm_unpackhi_epi8(rb, ga));
                // SAFETY: 32 writable bytes, any alignment.
                _mm_storeu_si128(out.as_mut_ptr().cast(), _mm_unpacklo_epi16(rg, ba));
                _mm_storeu_si128(out.as_mut_ptr().add(16).cast(), _mm_unpackhi_epi16(rg, ba));
            }
        }
    }

    impl Wide {
        /// `a` times `by_a` plus `b` times `by_b`.
        #[inline(always)]
        pub(super) fn products(a: I16x8, b: I16x8, by_a: i16, by_b: i16) -> Wide {
            unsafe {
                let by = _mm_set1_epi32((by_b as i32) << 16 | by_a as u16 as i32);
                Wide(_mm_madd_epi16(_mm_unpacklo_epi16(a.0, b.0), by), _mm_madd_epi16(_mm_unpackhi_epi16(a.0, b.0), by))
            }
        }
        #[inline(always)]
        pub(super) fn plus(self, n: i32) -> Wide {
            unsafe {
                let n = _mm_set1_epi32(n);
                Wide(_mm_add_epi32(self.0, n), _mm_add_epi32(self.1, n))
            }
        }
        #[inline(always)]
        pub(super) fn add(self, o: Wide) -> Wide {
            unsafe { Wide(_mm_add_epi32(self.0, o.0), _mm_add_epi32(self.1, o.1)) }
        }
        #[inline(always)]
        pub(super) fn sub(self, o: Wide) -> Wide {
            unsafe { Wide(_mm_sub_epi32(self.0, o.0), _mm_sub_epi32(self.1, o.1)) }
        }
        /// Shifted right, then clamped to 16 bits.
        #[inline(always)]
        pub(super) fn narrow<const SHIFT: i32>(self) -> I16x8 {
            unsafe { I16x8(_mm_packs_epi32(_mm_srai_epi32::<SHIFT>(self.0), _mm_srai_epi32::<SHIFT>(self.1))) }
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod arch {
    use std::arch::aarch64::*;
    // The saturating narrows (`sqxtun`, `sqxtn`): under Miri, which runs neither, as they are defined — clamped, then
    // narrowed —, so that it runs everything else here as the processor does (the loads and stores through
    // pointers among it); natively the instructions, compared with the plain code by the test below.
    #[cfg(not(miri))]
    use std::arch::aarch64::{vqmovn_s32 as narrow_to_i16, vqmovun_s16 as narrow_to_u8};

    #[cfg(miri)]
    #[inline(always)]
    unsafe fn narrow_to_u8(x: int16x8_t) -> uint8x8_t {
        unsafe { vmovn_u16(vreinterpretq_u16_s16(vminq_s16(vmaxq_s16(x, vdupq_n_s16(0)), vdupq_n_s16(255)))) }
    }

    #[cfg(miri)]
    #[inline(always)]
    unsafe fn narrow_to_i16(x: int32x4_t) -> int16x4_t {
        // (`unsafe fn`, as the instructions' own are; every intrinsic here takes registers only, none a pointer)
        unsafe {
            let (low, high) = (vdupq_n_s32(i16::MIN.into()), vdupq_n_s32(i16::MAX.into()));
            vmovn_s32(vminq_s32(vmaxq_s32(x, low), high))
        }
    }

    #[derive(Clone, Copy)]
    pub(super) struct I16x8(int16x8_t);

    /// Eight 32-bit numbers.
    #[derive(Clone, Copy)]
    pub(super) struct Wide(int32x4_t, int32x4_t);

    // NEON is part of 64-bit Arm: its intrinsics are only unsafe where they take pointers.
    impl I16x8 {
        #[inline(always)]
        pub(super) fn load(x: &[i16; 8]) -> I16x8 {
            // SAFETY: 16 readable bytes.
            I16x8(unsafe { vld1q_s16(x.as_ptr()) })
        }
        #[inline(always)]
        pub(super) fn bytes(x: &[u8; 8]) -> I16x8 {
            unsafe { I16x8(vreinterpretq_s16_u16(vmovl_u8(vcreate_u8(u64::from_le_bytes(*x))))) }
        }
        #[inline(always)]
        pub(super) fn less(self, n: i16) -> I16x8 {
            unsafe { I16x8(vsubq_s16(self.0, vdupq_n_s16(n))) }
        }
        #[inline(always)]
        pub(super) fn transpose(x: [I16x8; 8]) -> [I16x8; 8] {
            unsafe {
                let pair = |a: I16x8, b: I16x8| {
                    let (even, odd) = (vtrn1q_s16(a.0, b.0), vtrn2q_s16(a.0, b.0));
                    (vreinterpretq_s32_s16(even), vreinterpretq_s32_s16(odd))
                };
                let (a0, a1) = pair(x[0], x[1]);
                let (a2, a3) = pair(x[2], x[3]);
                let (a4, a5) = pair(x[4], x[5]);
                let (a6, a7) = pair(x[6], x[7]);
                let pair = |a, b| (vreinterpretq_s64_s32(vtrn1q_s32(a, b)), vreinterpretq_s64_s32(vtrn2q_s32(a, b)));
                let (b0, b2) = pair(a0, a2);
                let (b1, b3) = pair(a1, a3);
                let (b4, b6) = pair(a4, a6);
                let (b5, b7) = pair(a5, a7);
                let low = |a, b| I16x8(vreinterpretq_s16_s64(vtrn1q_s64(a, b)));
                let high = |a, b| I16x8(vreinterpretq_s16_s64(vtrn2q_s64(a, b)));
                [
                    low(b0, b4),
                    low(b1, b5),
                    low(b2, b6),
                    low(b3, b7),
                    high(b0, b4),
                    high(b1, b5),
                    high(b2, b6),
                    high(b3, b7),
                ]
            }
        }
        /// Clamped to bytes, rows and columns changed over.
        #[inline(always)]
        pub(super) fn to_bytes_transposed(x: [I16x8; 8]) -> [[u8; 8]; 8] {
            unsafe {
                let pack = |i: usize| vcombine_u8(narrow_to_u8(x[i].0), narrow_to_u8(x[i + 4].0));
                let (p0, p1, p2, p3) = (pack(0), pack(1), pack(2), pack(3));
                // (Each vector two columns, 4 apart.)
                let pair = |a, b| (vreinterpretq_u16_u8(vtrn1q_u8(a, b)), vreinterpretq_u16_u8(vtrn2q_u8(a, b)));
                let (a0, a1) = pair(p0, p1);
                let (a2, a3) = pair(p2, p3);
                let pair = |a, b| (vreinterpretq_u32_u16(vtrn1q_u16(a, b)), vreinterpretq_u32_u16(vtrn2q_u16(a, b)));
                let (b0, b2) = pair(a0, a2);
                let (b1, b3) = pair(a1, a3);
                // Each of these: 4 bytes of two rows, then the other 4 of the same rows.
                let rows = |b| {
                    let (low, high) = (vget_low_u32(b), vget_high_u32(b));
                    let first = vget_lane_u64::<0>(vreinterpret_u64_u32(vtrn1_u32(low, high)));
                    let second = vget_lane_u64::<0>(vreinterpret_u64_u32(vtrn2_u32(low, high)));
                    (first.to_le_bytes(), second.to_le_bytes())
                };
                let ((r0, r4), (r1, r5), (r2, r6), (r3, r7)) = (rows(b0), rows(b1), rows(b2), rows(b3));
                [r0, r1, r2, r3, r4, r5, r6, r7]
            }
        }
        /// Clamped to bytes, as opaque pixels.
        #[inline(always)]
        pub(super) fn store_rgb(r: I16x8, g: I16x8, b: I16x8, out: &mut [u8; 32]) {
            // SAFETY: 32 writable bytes.
            unsafe {
                let pixels = uint8x8x4_t(narrow_to_u8(r.0), narrow_to_u8(g.0), narrow_to_u8(b.0), vdup_n_u8(255));
                vst4_u8(out.as_mut_ptr(), pixels);
            }
        }
    }

    impl Wide {
        /// `a` times `by_a` plus `b` times `by_b` (`by_b` 0: `a`'s alone).
        #[inline(always)]
        pub(super) fn products(a: I16x8, b: I16x8, by_a: i16, by_b: i16) -> Wide {
            unsafe {
                let low = vmull_n_s16(vget_low_s16(a.0), by_a);
                let high = vmull_n_s16(vget_high_s16(a.0), by_a);
                if by_b == 0 {
                    return Wide(low, high);
                }
                Wide(vmlal_n_s16(low, vget_low_s16(b.0), by_b), vmlal_n_s16(high, vget_high_s16(b.0), by_b))
            }
        }
        #[inline(always)]
        pub(super) fn plus(self, n: i32) -> Wide {
            unsafe {
                let n = vdupq_n_s32(n);
                Wide(vaddq_s32(self.0, n), vaddq_s32(self.1, n))
            }
        }
        #[inline(always)]
        pub(super) fn add(self, o: Wide) -> Wide {
            unsafe { Wide(vaddq_s32(self.0, o.0), vaddq_s32(self.1, o.1)) }
        }
        #[inline(always)]
        pub(super) fn sub(self, o: Wide) -> Wide {
            unsafe { Wide(vsubq_s32(self.0, o.0), vsubq_s32(self.1, o.1)) }
        }
        /// Shifted right, then clamped to 16 bits.
        #[inline(always)]
        pub(super) fn narrow<const SHIFT: i32>(self) -> I16x8 {
            // (the immediate shift, SSE2's `srai` here: the same arithmetic shift as `vshlq_s32` by -SHIFT, and one
            // Miri runs — `sshl` by a register it doesn't)
            unsafe {
                I16x8(vcombine_s16(
                    narrow_to_i16(vshrq_n_s32::<SHIFT>(self.0)),
                    narrow_to_i16(vshrq_n_s32::<SHIFT>(self.1)),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever the coefficients and samples, the processor's own code gives what the plain code does.
    #[test]
    fn vectors_and_plain_code_agree() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        // Under Miri (thousands of times slower) fewer rounds and colors, every kind of block still among them.
        let rounds = if cfg!(miri) { 300 } else { 20_000 };
        for round in 0..rounds {
            let mut block = [0i16; 64];
            let few = round % 3 == 0;
            for (i, c) in block.iter_mut().enumerate() {
                let big = [0xFF, 0x7FF, 0xFFFF][round % 3];
                if random() % 4 < 2 && (!few || (i % 8 < 4 && i / 8 < 4)) {
                    *c = ((random() & big) as i32 - (big / 2) as i32) as i16;
                }
            }
            if round % 50 == 0 {
                block = [if round % 100 == 0 { i16::MIN } else { i16::MAX }; 64];
            }
            let (mut a, mut b) = ([0u8; 64], [0u8; 64]);
            inverse_8x8::<false>(&block, &mut a, 8);
            inverse_8x8_plain::<false>(&block, &mut b, 8);
            assert_eq!(a, b, "{block:?}");
            if few && round % 50 != 0 {
                inverse_8x8::<true>(&block, &mut a, 8);
                assert_eq!(a, b, "{block:?}");
                inverse_8x8_plain::<true>(&block, &mut a, 8);
                assert_eq!(a, b, "{block:?}");
            }
        }
        // Every Cb and Cr with a few Y, 35 at a time (vectors and what is left over).
        let step = if cfg!(miri) { 257 } else { 1 };
        let all: Vec<[u8; 3]> = (0..1 << 16)
            .step_by(step)
            .flat_map(|c| [0, 1, 77, 128, 254, 255].map(|y| [y, c as u8, (c >> 8) as u8]))
            .collect();
        for part in all.chunks(35) {
            let [y, cb, cr]: [Vec<u8>; 3] = std::array::from_fn(|i| part.iter().map(|p| p[i]).collect());
            let (mut a, mut b) = (vec![0; part.len() * 4], vec![0; part.len() * 4]);
            ycc_to_rgba(&y, &cb, &cr, &mut a);
            ycc_to_rgba_plain(&y, &cb, &cr, &mut b);
            assert_eq!(a, b);
        }
    }
}
