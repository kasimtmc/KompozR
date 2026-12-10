//! Run-time CPU feature checks for the hot loops. The loops are written so the compiler vectorizes them; on x86-64
//! they are compiled a second time with AVX2 enabled and that copy runs where the CPU has it. Elsewhere the
//! baseline is already vector code: NEON on AArch64, and WebAssembly's simd128 when the app is built with
//! `-C target-feature=+simd128` (WebAssembly has no run-time detection).

/// Whether the CPU has AVX2 (checked once).
#[cfg(target_arch = "x86_64")]
#[inline]
pub(crate) fn avx2() -> bool {
    use std::sync::atomic::{AtomicU8, Ordering};
    static STATE: AtomicU8 = AtomicU8::new(0);
    match STATE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let has = std::arch::is_x86_feature_detected!("avx2");
            STATE.store(1 + has as u8, Ordering::Relaxed);
            has
        }
    }
}

/// Defines `$name` (generic over one type, or not generic) calling `$imp` (an `#[inline(always)]` function) with
/// the same arguments, through a copy compiled for AVX2 where the CPU has it.
macro_rules! multiversion {
    ($(#[$m:meta])* $vis:vis fn $name:ident<$T:ident: $B:path>($($a:ident: $t:ty),* $(,)?) => $imp:ident) => {
        $(#[$m])*
        $vis fn $name<$T: $B>($($a: $t),*) {
            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx2")]
                fn avx2<$T: $B>($($a: $t),*) {
                    $imp($($a),*)
                }
                if crate::simd::avx2() {
                    // SAFETY: the CPU has AVX2 (checked at run time), all `avx2` needs.
                    return unsafe { avx2($($a),*) };
                }
            }
            $imp($($a),*)
        }
    };
    ($(#[$m:meta])* $vis:vis fn $name:ident($($a:ident: $t:ty),* $(,)?) => $imp:ident) => {
        $(#[$m])*
        $vis fn $name($($a: $t),*) {
            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx2")]
                fn avx2($($a: $t),*) {
                    $imp($($a),*)
                }
                if crate::simd::avx2() {
                    // SAFETY: the CPU has AVX2 (checked at run time), all `avx2` needs.
                    return unsafe { avx2($($a),*) };
                }
            }
            $imp($($a),*)
        }
    };
}
pub(crate) use multiversion;
