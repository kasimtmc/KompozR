// Adapted from rav1d's build.rs (https://github.com/memorysafety/rav1d, commit
// 2e7216c20ac2a75de204d6c8d7268b75a45959b4); changed for KompozR (see README.md).
// Copyright © 2023-2024, VideoLAN, dav1d authors, and Internet Security Research Group
// SPDX-License-Identifier: BSD-2-Clause (see LICENSE)

// The decoder's assembly (dav1d's, as rav1d builds it): nasm for x86, the C compiler's assembler for Arm. Built only
// with the `asm` feature, on the architectures it is written for; when it can't be built (no nasm, no assembler for
// the target, a cross check without the target's toolchain) the crate is built with its Rust code alone: the
// `kompoz_av1_asm` cfg says whether the assembly is there, never a failed build.
//
// Adapted from rav1d's build.rs (BSD-2-Clause; see LICENSE and NOTICE).

fn main() {
    println!("cargo:rustc-check-cfg=cfg(kompoz_av1_asm)");
    println!("cargo:rustc-check-cfg=cfg(kompoz_av1_asm_dotprod)");
    println!("cargo:rustc-check-cfg=cfg(kompoz_av1_asm_i8mm)");
    println!("cargo:rustc-check-cfg=cfg(kompoz_av1_asm_sve2)");
    println!("cargo:rerun-if-env-changed=KOMPOZ_AV1_NO_ASM");
    #[cfg(feature = "asm")]
    asm::main();
}

#[cfg(feature = "asm")]
mod asm {
    use std::collections::HashSet;
    use std::fmt::Display;
    use std::path::PathBuf;
    use std::str::FromStr;
    use std::{env, fs};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Arch {
        X86(ArchX86),
        Arm(ArchArm),
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum ArchX86 {
        X86_32,
        X86_64,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum ArchArm {
        Arm32,
        Arm64,
    }

    impl FromStr for Arch {
        type Err = String;

        fn from_str(arch: &str) -> Result<Self, Self::Err> {
            Ok(match arch {
                "x86" => Self::X86(ArchX86::X86_32),
                "x86_64" => Self::X86(ArchX86::X86_64),
                "arm" => Self::Arm(ArchArm::Arm32),
                "aarch64" => Self::Arm(ArchArm::Arm64),
                _ => return Err(format!("unexpected arch: {arch}")),
            })
        }
    }

    struct Define {
        name: &'static str,
        value: String,
    }

    impl Define {
        fn new(name: &'static str, value: impl Display) -> Self {
            Self { name, value: value.to_string() }
        }

        fn bool(name: &'static str, value: bool) -> Self {
            Self::new(name, value as u8)
        }
    }

    pub fn main() {
        // Miri interprets Rust alone (no assembly), so under it (`cargo miri` sets `cfg(miri)`) the Rust code is
        // what is built and checked, with no KOMPOZ_AV1_NO_ASM needed.
        if env::var_os("KOMPOZ_AV1_NO_ASM").is_some() || env::var_os("CARGO_CFG_MIRI").is_some() {
            return;
        }
        let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
        // Nothing to build on other architectures (wasm32, riscv, ...): the Rust code alone.
        let Ok(arch) = arch.parse::<Arch>() else {
            return;
        };
        match build(arch) {
            Ok(()) => {
                println!("cargo:rustc-cfg=kompoz_av1_asm");
                if arch == Arch::Arm(ArchArm::Arm64) {
                    println!("cargo:rustc-cfg=kompoz_av1_asm_dotprod");
                    println!("cargo:rustc-cfg=kompoz_av1_asm_i8mm");
                    println!("cargo:rustc-cfg=kompoz_av1_asm_sve2");
                }
            }
            Err(e) => {
                // A cross check without the target's toolchain is expected to fall back: only a native build says so.
                if env::var("TARGET").ok() == env::var("HOST").ok() {
                    println!(
                        "cargo:warning=kompoz-av1: the assembly could not be built ({e}); the decoder is built \
                         with its Rust code alone (slower). Install nasm (x86) or a C compiler for the target \
                         (Arm) for the assembly."
                    );
                }
            }
        }
    }

    fn build(arch: Arch) -> Result<(), String> {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let os = env::var("CARGO_CFG_TARGET_OS").unwrap();
        let vendor = env::var("CARGO_CFG_TARGET_VENDOR").unwrap();
        let pointer_width = env::var("CARGO_CFG_TARGET_POINTER_WIDTH").unwrap();
        let features = env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();
        let os = os.as_str();
        let vendor = vendor.as_str();
        let pointer_width = pointer_width.as_str();
        let features = features.split(',').collect::<HashSet<_>>();

        let mut defines = Vec::new();
        let mut define = |define: Define| defines.push(define);

        define(Define::bool("CONFIG_ASM", true));
        define(Define::bool("CONFIG_LOG", true));

        if vendor == "apple" || (os == "windows" && matches!(arch, Arch::X86(ArchX86::X86_32))) {
            define(Define::bool("PREFIX", true));
        }

        // The assembly's symbols are KompozR's own (`kompoz_av1_*`), so they never meet a libdav1d's (`dav1d_*`)
        // linked into the same program.
        if matches!(arch, Arch::X86(..)) {
            define(Define::new("private_prefix", "kompoz_av1"));
        }
        if matches!(arch, Arch::Arm(..)) {
            define(Define::new("PRIVATE_PREFIX", "kompoz_av1_"));
        }

        if let Arch::X86(arch) = arch {
            define(Define::bool("ARCH_X86_32", arch == ArchX86::X86_32));
            define(Define::bool("ARCH_X86_64", arch == ArchX86::X86_64));
        }
        if let Arch::Arm(arch) = arch {
            define(Define::bool("ARCH_ARM", arch == ArchArm::Arm32));
            define(Define::bool("ARCH_AARCH64", arch == ArchArm::Arm64));

            if arch == ArchArm::Arm64 {
                define(Define::bool("HAVE_DOTPROD", true));
                define(Define::bool("HAVE_I8MM", true));
                define(Define::bool("HAVE_SVE2", true));
            }
        }

        if let Arch::X86(arch) = arch {
            let stack_alignment =
                if arch == ArchX86::X86_64 || os == "linux" || os == "android" || vendor == "apple" { 16 } else { 4 };
            define(Define::new("STACK_ALIGNMENT", stack_alignment));
        }

        if matches!(arch, Arch::X86(..)) {
            define(Define::bool("PIC", true));
            // SSE code as (128-bit) AVX when the target is compiled with AVX, as dav1d does.
            define(Define::bool("FORCE_VEX_ENCODING", features.contains("avx")));
        }

        let use_nasm = matches!(arch, Arch::X86(..));
        let define_prefix = if use_nasm { "%" } else { " #" };
        let config_contents = defines
            .iter()
            .map(|Define { name, value }| format!("{define_prefix}define {name} {value}"))
            .collect::<Vec<_>>()
            .join("\n");
        let config_file_name = if use_nasm { "config.asm" } else { "config.h" };
        fs::write(out_dir.join(config_file_name), config_contents).map_err(|e| e.to_string())?;

        // Note that avx* is never (at runtime) supported on x86.
        let x86_generic = &["cdef_sse", "itx_sse", "msac", "pal", "refmvs"][..];
        let x86_64_generic = &["cdef_avx2", "itx_avx2", "itx_avx512"][..];
        let x86_bpc8 = &["filmgrain_sse", "ipred_sse", "loopfilter_sse", "looprestoration_sse", "mc_sse"][..];
        let x86_64_bpc8 = &[
            "cdef_avx512",
            "filmgrain_avx2",
            "filmgrain_avx512",
            "ipred_avx2",
            "ipred_avx512",
            "loopfilter_avx2",
            "loopfilter_avx512",
            "looprestoration_avx2",
            "looprestoration_avx512",
            "mc_avx2",
            "mc_avx512",
        ][..];
        let x86_bpc16 = &[
            "cdef16_sse",
            "filmgrain16_sse",
            "ipred16_sse",
            "itx16_sse",
            "loopfilter16_sse",
            "looprestoration16_sse",
            "mc16_sse",
            // (avx2 shouldn't be in x86, but a const the sse code uses is defined in the avx2 file.)
            "ipred16_avx2",
        ][..];
        let x86_64_bpc16 = &[
            "cdef16_avx2",
            "cdef16_avx512",
            "filmgrain16_avx2",
            "filmgrain16_avx512",
            "ipred16_avx512",
            "itx16_avx2",
            "itx16_avx512",
            "loopfilter16_avx2",
            "loopfilter16_avx512",
            "looprestoration16_avx2",
            "looprestoration16_avx512",
            "mc16_avx2",
            "mc16_avx512",
        ][..];

        let arm_generic = &["itx", "msac", "refmvs", "looprestoration_common"][..];
        let arm_dotprod = &["mc_dotprod"][..];
        let arm_sve_bpc16 = &["mc16_sve"][..];
        let arm_bpc8 = &["cdef", "filmgrain", "ipred", "loopfilter", "looprestoration", "mc"][..];
        let arm_bpc16 = &["cdef16", "filmgrain16", "ipred16", "itx16", "loopfilter16", "looprestoration16", "mc16"][..];

        let x86_all = &[
            x86_generic,
            #[cfg(feature = "bitdepth_8")]
            x86_bpc8,
            #[cfg(feature = "bitdepth_16")]
            x86_bpc16,
        ][..];
        let x86_64_all = &[
            x86_generic,
            x86_64_generic,
            #[cfg(feature = "bitdepth_8")]
            x86_bpc8,
            #[cfg(feature = "bitdepth_8")]
            x86_64_bpc8,
            #[cfg(feature = "bitdepth_16")]
            x86_bpc16,
            #[cfg(feature = "bitdepth_16")]
            x86_64_bpc16,
        ][..];
        let arm_all = &[
            arm_generic,
            #[cfg(feature = "bitdepth_8")]
            arm_bpc8,
            #[cfg(feature = "bitdepth_16")]
            arm_bpc16,
        ][..];
        let arm64_all = &[
            arm_generic,
            arm_dotprod,
            #[cfg(feature = "bitdepth_16")]
            arm_sve_bpc16,
            #[cfg(feature = "bitdepth_8")]
            arm_bpc8,
            #[cfg(feature = "bitdepth_16")]
            arm_bpc16,
        ][..];

        let asm_file_names = match arch {
            Arch::X86(ArchX86::X86_32) => x86_all,
            Arch::X86(ArchX86::X86_64) => x86_64_all,
            Arch::Arm(ArchArm::Arm32) => arm_all,
            Arch::Arm(ArchArm::Arm64) => arm64_all,
        };

        let asm_file_dir = match arch {
            Arch::X86(..) => ["x86", "."],
            Arch::Arm(..) => ["arm", pointer_width],
        };
        let asm_extension = if use_nasm { "asm" } else { "S" };

        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        println!("cargo:rerun-if-changed=src/x86");
        println!("cargo:rerun-if-changed=src/arm");
        println!("cargo:rerun-if-changed=src/ext");
        let asm_file_paths = asm_file_names
            .iter()
            .flat_map(|a| *a)
            .map(|file_name| {
                let mut path = [&["src"], &asm_file_dir[..], &[file_name]].into_iter().flatten().collect::<PathBuf>();
                path.set_extension(asm_extension);
                manifest_dir.join(path)
            })
            .collect::<Vec<_>>();

        let lib_name = "kompoz_av1_asm";

        if use_nasm {
            let mut nasm = nasm_rs::Build::new();
            nasm.min_version(2, 14, 0);
            nasm.files(&asm_file_paths);
            nasm.flag(&format!("-I{}/", out_dir.to_str().unwrap()));
            nasm.flag(&format!("-I{}/", manifest_dir.join("src").to_str().unwrap()));
            let objects = nasm.compile_objects().map_err(|e| format!("nasm: {e}"))?;
            // (cc finds the target's archiver.)
            let mut cc = cc::Build::new();
            cc.cargo_warnings(false);
            for o in objects {
                cc.object(o);
            }
            cc.try_compile(lib_name).map_err(|e| e.to_string())?;
        } else {
            let mut cc = cc::Build::new();
            cc.cargo_warnings(false);
            if arch == Arch::Arm(ArchArm::Arm64) {
                cc.flag("-march=armv8.6-a+sve2");
            }
            cc.files(&asm_file_paths)
                .include(&manifest_dir)
                .include(&out_dir)
                .debug(false)
                .try_compile(lib_name)
                .map_err(|e| e.to_string())?;
        }
        // (`try_compile` has told cargo to link the archive.)
        Ok(())
    }
}
