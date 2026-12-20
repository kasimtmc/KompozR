// Ported from rav1d (https://github.com/memorysafety/rav1d, commit 2e7216c20ac2a75de204d6c8d7268b75a45959b4),
// a Rust port of dav1d (https://code.videolan.org/videolan/dav1d); changed for KompozR (see README.md).
// Copyright © 2018-2019, VideoLAN and dav1d authors
// Copyright © 2023-2024, VideoLAN, dav1d authors, and Internet Security Research Group
// SPDX-License-Identifier: BSD-2-Clause (see LICENSE)

#[cfg(target_family = "wasm")]
use kompoz_thread::available_parallelism;
use std::ffi::c_uint;
use std::num::NonZero;
use std::sync::atomic::{AtomicU32, Ordering};

use bitflags::bitflags;

use crate::const_fn::const_for;

#[cfg(not(any(
    target_arch = "x86",
    target_arch = "x86_64",
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "riscv32",
    target_arch = "riscv64",
)))]
bitflags! {
    #[derive(Clone, Copy)]
    pub struct CpuFlags: c_uint {}
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
bitflags! {
    #[derive(Clone, Copy)]
    pub struct CpuFlags: c_uint {
        const SSE2 = 1 << 0;
        const SSSE3 = 1 << 1;
        const SSE41 = 1 << 2;
        const AVX2 = 1 << 3;

        /// F/CD/BW/DQ/VL/VNNI/IFMA/VBMI/VBMI2/
        /// VPOPCNTDQ/BITALG/GFNI/VAES/VPCLMULQDQ
        const AVX512ICL = 1 << 4;

        /// Flag CPUs where gather instructions are
        /// slow enough to cause performance regressions.
        const SLOW_GATHER = 1 << 5;
    }
}

#[cfg(any(target_arch = "arm", target_arch = "aarch64"))]
bitflags! {
    #[derive(Clone, Copy)]
    pub struct CpuFlags: c_uint {
        const NEON = 1 << 0;
        const DOTPROD = 1 << 1;
        const I8MM = 1 << 2;
        const SVE = 1 << 3;
        const SVE2 = 1 << 4;
    }
}

#[cfg(any(target_arch = "riscv64", target_arch = "riscv32"))]
bitflags! {
    #[derive(Clone, Copy)]
    pub struct CpuFlags: c_uint {
        const V = 1 << 0;
    }
}

impl CpuFlags {
    pub const fn compile_time_detect() -> Self {
        let individual_flags = [
            #[cfg(target_feature = "sse2")]
            CpuFlags::SSE2,
            #[cfg(target_feature = "sse3")]
            CpuFlags::SSSE3,
            #[cfg(target_feature = "sse4.1")]
            CpuFlags::SSE41,
            #[cfg(target_feature = "avx2")]
            CpuFlags::AVX2,
            #[cfg(all(
                target_feature = "avx512f",
                target_feature = "avx512cd",
                target_feature = "avx512bw",
                target_feature = "avx512dq",
                target_feature = "avx512vl",
                target_feature = "avx512vnni",
                target_feature = "avx512ifma",
                target_feature = "avx512vbmi",
                target_feature = "avx512vbmi2",
                target_feature = "avx512vpopcntdq",
                target_feature = "avx512bitalg",
                target_feature = "gfni",
                target_feature = "vaes",
                target_feature = "vpclmulqdq",
            ))]
            CpuFlags::AVX512ICL,
            #[cfg(target_feature = "neon")]
            CpuFlags::NEON,
            #[cfg(target_feature = "i8mm")]
            CpuFlags::I8MM,
            #[cfg(target_feature = "dotprod")]
            CpuFlags::DOTPROD,
            #[cfg(target_feature = "sve")]
            CpuFlags::SVE,
            #[cfg(target_feature = "sve2")]
            CpuFlags::SVE2,
            #[cfg(target_feature = "v")]
            CpuFlags::V,
        ];

        let mut combined_flags = Self::empty();
        const_for!(i in 0..individual_flags.len() => {
            combined_flags = combined_flags.union(individual_flags[i]);
        });
        combined_flags
    }

    #[cfg(not(kompoz_av1_asm))]
    pub fn run_time_detect() -> Self {
        Self::empty()
    }

    #[cfg(kompoz_av1_asm)]
    pub fn run_time_detect() -> Self {
        let mut flags = Self::empty();

        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            if is_x86_feature_detected!("sse2") {
                flags |= Self::SSE2;
            }
            if is_x86_feature_detected!("ssse3") {
                flags |= Self::SSSE3;
            }
            if is_x86_feature_detected!("sse4.1") {
                flags |= Self::SSE41;
            }
            if is_x86_feature_detected!("avx2") {
                flags |= Self::AVX2;
            }
            if is_x86_feature_detected!("avx512f")
                && is_x86_feature_detected!("avx512cd")
                && is_x86_feature_detected!("avx512bw")
                && is_x86_feature_detected!("avx512dq")
                && is_x86_feature_detected!("avx512vl")
                && is_x86_feature_detected!("avx512vnni")
                && is_x86_feature_detected!("avx512ifma")
                && is_x86_feature_detected!("avx512vbmi")
                && is_x86_feature_detected!("avx512vbmi2")
                && is_x86_feature_detected!("avx512vpopcntdq")
                && is_x86_feature_detected!("avx512bitalg")
                && is_x86_feature_detected!("gfni")
                && is_x86_feature_detected!("vaes")
                && is_x86_feature_detected!("vpclmulqdq")
            {
                flags |= Self::AVX512ICL;
            }

            /// Detect Excavator, Zen, Zen+, Zen 2, Zen 3, Zen 3+, Zen 4.
            fn is_slow_gather() -> Option<()> {
                #[cfg(target_arch = "x86")]
                use std::arch::x86::__cpuid;
                #[cfg(target_arch = "x86_64")]
                use std::arch::x86_64::__cpuid;

                // Leaf 0: the vendor string in ebx, edx, ecx.
                let leaf0 = __cpuid(0);
                let mut vendor = [0u8; 12];
                vendor[0..4].copy_from_slice(&leaf0.ebx.to_le_bytes());
                vendor[4..8].copy_from_slice(&leaf0.edx.to_le_bytes());
                vendor[8..12].copy_from_slice(&leaf0.ecx.to_le_bytes());
                if &vendor != b"AuthenticAMD" || leaf0.eax < 1 {
                    return None;
                }
                // Leaf 1: the family (the base family plus the extended one when the base is 0xf).
                let eax = __cpuid(1).eax;
                let base_family = (eax >> 8) & 0xf;
                let family = if base_family == 0xf { base_family + ((eax >> 20) & 0xff) } else { base_family };
                (family <= 0x19).then_some(())
            }
            if flags.contains(Self::AVX2) && is_slow_gather().is_some() {
                flags |= Self::SLOW_GATHER;
            }
        }

        // (`std::arch::is_arm_feature_detected!` is unstable: the kernel's hardware capabilities are read as dav1d
        // does; elsewhere only what the target is compiled with, from `compile_time_detect`.)
        #[cfg(all(target_arch = "arm", any(target_os = "linux", target_os = "android")))]
        {
            const HWCAP_NEON: std::ffi::c_ulong = 1 << 12;
            const HWCAP_ASIMDDP: std::ffi::c_ulong = 1 << 24;
            const HWCAP_I8MM: std::ffi::c_ulong = 1 << 27;
            // SAFETY: `getauxval` only reads the process's auxiliary vector.
            let hwcap = unsafe { libc::getauxval(libc::AT_HWCAP) };
            if hwcap & HWCAP_NEON != 0 {
                flags |= Self::NEON;
            }
            if hwcap & HWCAP_ASIMDDP != 0 {
                flags |= Self::DOTPROD;
            }
            if hwcap & HWCAP_I8MM != 0 {
                flags |= Self::I8MM;
            }
        }

        #[cfg(target_arch = "aarch64")]
        {
            if std::arch::is_aarch64_feature_detected!("neon") {
                flags |= Self::NEON;
            }
            if std::arch::is_aarch64_feature_detected!("dotprod") {
                flags |= Self::DOTPROD;
            }
            if std::arch::is_aarch64_feature_detected!("i8mm") {
                flags |= Self::I8MM;
            }
            if std::arch::is_aarch64_feature_detected!("sve") {
                flags |= Self::SVE;
            }
            if std::arch::is_aarch64_feature_detected!("sve2") {
                flags |= Self::SVE2;
            }
        }

        flags
    }
}

/// The CPU's features, detected once (by [`rav1d_init_cpu`], when the first decoder opens) and read as the DSP
/// functions are chosen.
static RAV1D_CPU_FLAGS: AtomicU32 = AtomicU32::new(0);

#[inline(always)]
pub(crate) fn rav1d_get_cpu_flags() -> CpuFlags {
    let flags = RAV1D_CPU_FLAGS.load(Ordering::SeqCst);
    // Note that `bitflags!` `struct`s are `#[repr(transparent)]`.
    CpuFlags::from_bits_truncate(flags) | CpuFlags::compile_time_detect()
}

#[cold]
pub(crate) fn rav1d_init_cpu() {
    RAV1D_CPU_FLAGS.store(CpuFlags::run_time_detect().bits(), Ordering::SeqCst);
}

#[cold]
pub(crate) fn rav1d_num_logical_processors() -> NonZero<usize> {
    // (KompozR: the fast cores outside the web — a slow core's thread held the others back on a phone: 1080p at 151
    // frames a second on all 8 cores against 228 on its 6 fast ones)
    #[cfg(not(target_family = "wasm"))]
    return NonZero::new(kompoz_cpus::fast_cores()).unwrap_or(NonZero::new(1).unwrap());
    #[cfg(target_family = "wasm")]
    available_parallelism().unwrap_or(NonZero::new(1).unwrap())
}
