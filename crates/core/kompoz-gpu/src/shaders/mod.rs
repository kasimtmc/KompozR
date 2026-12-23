//! The renderer's shaders (`shaders/*.slang`: the primitives, paths and effects, hwui's stretch, and the window's
//! present), compiled by `cargo xtask shaders` for every backend: SPIR-V 1.3 (Vulkan 1.1; without its debug
//! instructions), MSL (Metal), WGSL (WebGPU), HLSL (Direct3D 11) and (stage 20) GLSL ES 3.00 (OpenGL ES 3 / WebGL 2),
//! committed in `generated/` with what the generated module includes of them ([`ShaderSource`]s and each shader's
//! version); and what the shaders read, laid out as they read it ([`layout`]'s instances, uniforms and constants).
//!
//! A build includes only the forms its target's backends read (the generated module includes each only there; the
//! others are empty): SPIR-V where Vulkan is (Linux, Android, Windows and the other Unixes), MSL on Apple's systems,
//! WGSL on the web, HLSL on Windows, GLSL ES on Linux, Android and the web only with the `gles` feature (which
//! kompoz-gpu-gles, the OpenGL ES backend, turns on: an app without it carries none). This crate's own tests include
//! and check all five.
//!
//! # A library's own shaders (stage 20)
//!
//! A KompozR library that draws on the GPU through the renderer's plug-in path (a
//! [`ContentDrawer`](crate::renderer::ContentDrawer) registered for its content's type) brings its shaders itself, so an app
//! that doesn't add it builds and carries none of them (kompoz-video's conversion of decoded frames is one):
//! - its sources in `<crate>/shaders/*.slang` (the conventions of this crate's: the uniforms a push-constant block
//!   named `Uniforms`, the textures `[[vk::binding(n, 0)]] Sampler2D` from binding 1, the instance's attributes from
//!   location 0, `SV_VulkanVertexID` under `KOMPOZ_SPIRV`), compiled by `cargo xtask shaders` (every crate of the
//!   workspace with a `shaders/` directory, or `cargo xtask shaders <crate's directory>`) into
//!   `<crate>/src/shaders/generated/`, committed: building the library needs no shader compiler, `--check` (CI) says
//!   when what is committed isn't what the sources compile to;
//! - the generated module's [`ShaderSource`] consts (each entry point named `<SHADER>_<ENTRY>`; each form included on
//!   the targets that read it and in the library's tests, empty elsewhere), each made a device's code by a static of
//!   its own (`static FRAGMENT: ShaderCode = VIDEO_FS.code();`): only the target's forms are in the binary, GLSL ES
//!   only where kompoz-gpu's `gles` feature is on (the app's choice, whatever the library's features);
//! - its pipelines made on its own state on each renderer ([`ContentContext::state`](crate::renderer::ContentContext::state),
//!   [`Device::create_pipeline`](crate::device::Device::create_pipeline) with a
//!   [`PipelineDesc`](crate::device::PipelineDesc) of those statics) and drawn by the passes it adds: nothing is
//!   registered with the core but the drawer. The device's pipeline cache keeps them with the renderer's (a driver
//!   checks a cached pipeline's code: a library's changed shader is a miss, never a wrong pipeline);
//! - its tests check every form ([`ShaderSource::check_forms`] over the generated `ENTRY_POINTS`) and its Rust layouts
//!   against the SPIR-V ([`Interface`] with the generated `<SHADER>_<ENTRY>_NAMES`, [`laid_out`]).

#![deny(unsafe_code)]

#[rustfmt::skip]
mod generated;
pub mod interface;
pub mod layout;

pub use generated::*;
pub use interface::*;
pub use layout::*;

use crate::device::ShaderCode;
use std::fmt;

/// One entry point's code in the forms `cargo xtask shaders` writes (a generated module's consts): SPIR-V as Slang
/// wrote it (less its debug instructions; Vulkan's), MSL source (Metal's), WGSL source (WebGPU's), HLSL source
/// (Direct3D 11's, compiled at run time), GLSL ES source (OpenGL ES 3's) — each where the target's backends read it
/// and in its crate's tests, empty elsewhere —; and its entry point's name (the same on every backend). What a
/// device's shader code is made from: [`ShaderSource::code`], which keeps only the forms the target's backends read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ShaderSource {
    pub spirv: &'static [u8],
    pub msl: &'static str,
    pub wgsl: &'static str,
    pub hlsl: &'static str,
    pub glsl: &'static str,
    pub entry: &'static str,
}

/// The magic number a SPIR-V module starts with.
const SPIRV_MAGIC: u32 = 0x0723_0203;

impl ShaderSource {
    /// The code a device makes its shader of: the forms the target's backends read (SPIR-V where Vulkan is, MSL on
    /// Apple's systems, WGSL on the web, HLSL on Windows, GLSL ES on Linux, Android and the web with the `gles`
    /// feature, empty without it). A const fn: a static made of it holds only those (the others, unreferenced, are in
    /// no binary).
    pub const fn code(self) -> ShaderCode {
        ShaderCode {
            #[cfg(not(any(target_family = "wasm", target_vendor = "apple")))]
            spirv: self.spirv,
            #[cfg(target_vendor = "apple")]
            msl: self.msl,
            #[cfg(target_family = "wasm")]
            wgsl: self.wgsl,
            #[cfg(windows)]
            hlsl: self.hlsl,
            // (Without the `gles` feature no GLSL ES is in the binary: no OpenGL ES backend reads it.)
            #[cfg(any(target_os = "linux", target_os = "android", target_family = "wasm"))]
            glsl: if cfg!(feature = "gles") { self.glsl } else { "" },
            entry: self.entry,
        }
    }

    /// Its SPIR-V as words (what Vulkan takes), read in the byte order its magic number says it was written in
    /// (Slang writes little-endian).
    pub fn spirv_words(&self) -> Vec<u32> {
        let big = self.spirv.get(..4) == Some(&SPIRV_MAGIC.to_be_bytes()[..]);
        let (words, _) = self.spirv.as_chunks::<4>();
        words.iter().map(|&b| if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) }).collect()
    }

    /// Whether every form is what `cargo xtask shaders` writes and the backends bind (a crate's test of its
    /// generated shaders): SPIR-V 1.3 in whole words without debug instructions nor NonSemantic sets; the entry point
    /// in the MSL, WGSL and HLSL; WGSL as the WebGPU backend binds it; HLSL as the Direct3D 11 backend compiles it (its
    /// uniforms at b0, no constant buffer of Slang's for specialization constants, no sampler handed to Load); GLSL ES
    /// 3.00 as the OpenGL ES backend binds it (its textures by slot, no binding layouts nor `textureQueryLevels`).
    pub fn check_forms(&self) -> Result<(), String> {
        let s = self;
        let fail = |what: &str| Err(format!("{s:?}: {what}"));
        let words = s.spirv_words();
        if !s.spirv.len().is_multiple_of(4) || words.len() < 5 || words[0] != SPIRV_MAGIC || words[1] != 0x0001_0300 {
            return fail("not SPIR-V 1.3 in whole words");
        }
        if !s.msl.contains(s.entry) || !s.wgsl.contains(&format!("fn {}(", s.entry)) {
            return fail("no entry point in the MSL or the WGSL");
        }
        if !s.wgsl.starts_with("diagnostic(off, derivative_uniformity);\n") {
            return fail("WGSL not bound as the WebGPU backend binds it");
        }
        if !s.hlsl.contains(&format!(" {}(", s.entry)) || s.hlsl.contains("globalParams") {
            return fail("HLSL without its entry point, or with Slang's constant buffer of specialization constants");
        }
        if s.hlsl.contains("_sampler_0, int3(") || s.hlsl.contains("cbuffer uniforms_0 : register(b1)") {
            return fail("HLSL with a sampler handed to Load, or its uniforms not at b0");
        }
        if !s.glsl.starts_with("#version 300 es\n") || !s.glsl.contains("void main()") {
            return fail("not GLSL ES 3.00");
        }
        if s.glsl.contains("layout(binding") || s.glsl.contains("textureQueryLevels") {
            return fail("GLSL ES with binding layouts or textureQueryLevels");
        }
        for line in s.glsl.lines().filter(|l| l.starts_with("uniform highp sampler2D ")) {
            if !line.starts_with("uniform highp sampler2D kz_texture") {
                return fail(&format!("a GLSL ES texture not named by its slot: {line}"));
            }
        }
        // No debug instructions (OpSource…OpLine, OpNoLine, OpModuleProcessed) nor NonSemantic sets.
        let mut at = 5;
        while at < words.len() {
            let (count, op) = ((words[at] >> 16) as usize, words[at] & 0xffff);
            if matches!(op, 2..=8 | 317 | 330) {
                return fail(&format!("SPIR-V debug instruction (opcode {op})"));
            }
            if op == 11 && s.spirv.get(4 * at + 8..).is_some_and(|rest| rest.starts_with(b"NonSemantic.")) {
                return fail("a NonSemantic instruction set");
            }
            at += count.max(1);
        }
        Ok(())
    }
}

impl fmt::Debug for ShaderSource {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "ShaderSource({}: {} B SPIR-V, {} B MSL, {} B WGSL, {} B HLSL, {} B GLSL ES)",
            self.entry,
            self.spirv.len(),
            self.msl.len(),
            self.wgsl.len(),
            self.hlsl.len(),
            self.glsl.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_point_is_there_on_every_backend() {
        assert_eq!(ENTRY_POINTS.len(), 11);
        for s in ENTRY_POINTS {
            if let Err(e) = s.check_forms() {
                panic!("{e}");
            }
        }
        assert!(PRIMITIVES_FS.wgsl.contains("@binding(0) @group(0) var<uniform> "));
        assert!(PRIMITIVES_FS.wgsl.contains("@binding(11) @group(0) var texture5_texture_0 : texture_2d<f32>;"));
        assert!(PRIMITIVES_FS.wgsl.contains("@binding(12) @group(0) var texture5_sampler_0 : sampler;"));
        assert!(PRIMITIVES_FS.hlsl.contains("#define KOMPOZ_CONSTANT_5 int(0x1ff)"));
        assert!(PRIMITIVES_FS.hlsl.contains("Texture2D<float4 > texture5_texture_0 : register(t5);"));
        assert!(PRIMITIVES_VS.hlsl.contains(" : KZ11;") && !PRIMITIVES_VS.hlsl.contains(" : KZ12;"));
        assert_eq!([PRIMITIVES_VS.entry, PRIMITIVES_VS_MESH.entry, PRIMITIVES_FS.entry], ["vs", "vsMesh", "fs"]);
        let versions = [PRIMITIVES_VERSION, PATH_VERSION, EFFECTS_VERSION, STRETCH_VERSION, PRESENT_VERSION, VERSION];
        assert!(versions.iter().enumerate().all(|(i, v)| !versions[..i].contains(v)));
        // A form that isn't what the generator writes: refused.
        let broken = ShaderSource { glsl: "#version 310 es\nvoid main() {}\n", ..PATH_FS };
        assert!(broken.check_forms().is_err());
    }

    #[test]
    fn code_is_the_targets_forms() {
        let code = PRESENT_FS.code();
        assert_eq!(code.entry, "fs");
        #[cfg(not(any(target_family = "wasm", target_vendor = "apple")))]
        assert_eq!(code.spirv, PRESENT_FS.spirv);
        #[cfg(windows)]
        assert_eq!(code.hlsl, PRESENT_FS.hlsl);
        #[cfg(any(target_os = "linux", target_os = "android", target_family = "wasm"))]
        assert_eq!(code.glsl, if cfg!(feature = "gles") { PRESENT_FS.glsl } else { "" });
    }
}
