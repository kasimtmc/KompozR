//! The renderer's shaders (`shaders/*.slang`: the primitives, paths and effects, hwui's stretch, and video's), compiled
//! by `cargo xtask shaders` for every backend: SPIR-V 1.3 (Vulkan 1.1; without its debug instructions), MSL (Metal),
//! WGSL (WebGPU), HLSL (Direct3D 11) and (stage 20) GLSL ES 3.00 (OpenGL ES 3 / WebGL 2), committed in `generated/`
//! with what the generated module includes of them ([`ShaderSource`]s and each shader's version); and what the shaders
//! read, laid out as they read it ([`layout`]'s instances, uniforms and constants).
//!
//! A binary includes only the forms its target's backends read (803 KB for the first four, 134 KB of GLSL ES):
//! SPIR-V where Vulkan is (Linux, Android, Windows and the other Unixes), MSL on Apple's systems, WGSL on the web,
//! HLSL on Windows, GLSL ES on Linux, Android and the web only with the `gles` feature (which kompoz-gpu-gles, the
//! OpenGL ES backend, turns on: an app without it carries none). This crate's own tests have all five (they check
//! what the generator wrote).

#![deny(unsafe_code)]

#[rustfmt::skip]
mod generated;
pub mod layout;

pub use generated::*;
pub use layout::*;

use crate::device::ShaderCode;
use std::fmt;

/// One entry point's code on the target's backends (what a device's shader code is made from: [`ShaderSource::code`]):
/// SPIR-V as Slang wrote it (less its debug instructions) where Vulkan is, MSL source on Apple's systems, WGSL source
/// on the web, HLSL source (Direct3D 11's, compiled at run time) on Windows, GLSL ES source (OpenGL ES 3's) on Linux,
/// Android and the web with the `gles` feature; and its entry point's name (the same on every backend). The forms a
/// target's backends don't read aren't in its binary (this crate's tests have all five).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ShaderSource {
    #[cfg(any(test, not(any(target_family = "wasm", target_vendor = "apple"))))]
    pub spirv: &'static [u8],
    #[cfg(any(test, target_vendor = "apple"))]
    pub msl: &'static str,
    #[cfg(any(test, target_family = "wasm"))]
    pub wgsl: &'static str,
    #[cfg(any(test, windows))]
    pub hlsl: &'static str,
    #[cfg(any(test, all(feature = "gles", any(target_os = "linux", target_os = "android", target_family = "wasm"))))]
    pub glsl: &'static str,
    pub entry: &'static str,
}

/// What an entry point's SPIR-V called its interface (its inputs by location, its specialization constants, its
/// blocks and their members): the debug names `cargo xtask shaders` strips from the modules (the Android emulator's
/// SwiftShader refuses Slang's OpSource; no driver needs them), kept for the test that [`layout`] is the shaders'.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub struct InterfaceNames {
    /// (id, name).
    pub names: &'static [(u32, &'static str)],
    /// (struct id, member, name).
    pub members: &'static [(u32, u32, &'static str)],
}

/// The magic number a SPIR-V module starts with.
#[cfg(any(test, not(any(target_family = "wasm", target_vendor = "apple"))))]
const SPIRV_MAGIC: u32 = 0x0723_0203;

impl ShaderSource {
    /// The code a device makes its shader of: the forms the target's backends read.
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
            #[cfg(all(feature = "gles", any(target_os = "linux", target_os = "android", target_family = "wasm")))]
            glsl: self.glsl,
            // (Without the `gles` feature no GLSL ES is in the binary: no OpenGL ES backend reads it.)
            #[cfg(all(
                not(feature = "gles"),
                any(target_os = "linux", target_os = "android", target_family = "wasm")
            ))]
            glsl: "",
            entry: self.entry,
        }
    }

    /// Its SPIR-V as words (what Vulkan takes), read in the byte order its magic number says it was written in
    /// (Slang writes little-endian).
    #[cfg(any(test, not(any(target_family = "wasm", target_vendor = "apple"))))]
    pub fn spirv_words(&self) -> Vec<u32> {
        let big = self.spirv.get(..4) == Some(&SPIRV_MAGIC.to_be_bytes()[..]);
        let (words, _) = self.spirv.as_chunks::<4>();
        words.iter().map(|&b| if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) }).collect()
    }
}

impl fmt::Debug for ShaderSource {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "ShaderSource({}:", self.entry)?;
        #[cfg(any(test, not(any(target_family = "wasm", target_vendor = "apple"))))]
        write!(f, " {} B SPIR-V", self.spirv.len())?;
        #[cfg(any(test, target_vendor = "apple"))]
        write!(f, " {} B MSL", self.msl.len())?;
        #[cfg(any(test, target_family = "wasm"))]
        write!(f, " {} B WGSL", self.wgsl.len())?;
        #[cfg(any(test, windows))]
        write!(f, " {} B HLSL", self.hlsl.len())?;
        #[cfg(any(
            test,
            all(feature = "gles", any(target_os = "linux", target_os = "android", target_family = "wasm"))
        ))]
        write!(f, " {} B GLSL ES", self.glsl.len())?;
        write!(f, ")")
    }
}

/// All the shaders' code in eight bytes (of xtask's versions): a pipeline cache kept
/// for other code holds nothing these can use (and grows with each).
pub const VERSION: u64 = {
    let mut version = PRIMITIVES_VERSION;
    version = (version ^ PATH_VERSION).wrapping_mul(0x0000_0100_0000_01b3);
    version = (version ^ EFFECTS_VERSION).wrapping_mul(0x0000_0100_0000_01b3);
    version = (version ^ STRETCH_VERSION).wrapping_mul(0x0000_0100_0000_01b3);
    (version ^ VIDEO_VERSION).wrapping_mul(0x0000_0100_0000_01b3)
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_point_is_there_on_every_backend() {
        let all = [
            PRIMITIVES_VS,
            PRIMITIVES_VS_MESH,
            PRIMITIVES_FS,
            PATH_VS,
            PATH_FS,
            EFFECTS_VS,
            EFFECTS_FS,
            STRETCH_VS,
            STRETCH_FS,
            VIDEO_VS,
            VIDEO_FS,
            VIDEO_PRESENT,
        ];
        for s in all {
            let words = s.spirv_words();
            // SPIR-V 1.3, whole words.
            assert!(s.spirv.len() % 4 == 0 && words[0] == SPIRV_MAGIC && words[1] == 0x0001_0300, "{s:?}");
            assert!(s.msl.contains(s.entry) && s.wgsl.contains(&format!("fn {}(", s.entry)), "{s:?}");
            // WGSL bound as the WebGPU backend binds it.
            assert!(s.wgsl.starts_with("diagnostic(off, derivative_uniformity);\n"), "{s:?}");
            // HLSL as the Direct3D 11 backend compiles it: its uniforms at b0, no constant buffer of Slang's for the
            // specialization constants, no sampler handed to Load.
            assert!(s.hlsl.contains(&format!(" {}(", s.entry)) && !s.hlsl.contains("globalParams"), "{s:?}");
            assert!(!s.hlsl.contains("_sampler_0, int3("), "{s:?}");
            assert!(!s.hlsl.contains("cbuffer uniforms_0 : register(b1)"), "{s:?}");
            // GLSL ES as the OpenGL ES backend binds it: 3.00, its textures by slot, no sampler of Slang's names.
            assert!(s.glsl.starts_with("#version 300 es\n") && s.glsl.contains("void main()"), "{s:?}");
            assert!(!s.glsl.contains("layout(binding") && !s.glsl.contains("textureQueryLevels"), "{s:?}");
            for line in s.glsl.lines().filter(|l| l.starts_with("uniform highp sampler2D ")) {
                assert!(line.starts_with("uniform highp sampler2D kz_texture"), "{s:?}: {line}");
            }
            // No debug instructions (OpSource…OpLine, OpNoLine, OpModuleProcessed) nor NonSemantic sets.
            let mut at = 5;
            while at < words.len() {
                let (count, op) = ((words[at] >> 16) as usize, words[at] & 0xffff);
                assert!(!matches!(op, 2..=8 | 317 | 330), "{s:?}: opcode {op}");
                assert!(op != 11 || !s.spirv[4 * at + 8..].starts_with(b"NonSemantic."), "{s:?}");
                at += count.max(1);
            }
        }
        assert!(PRIMITIVES_FS.wgsl.contains("@binding(0) @group(0) var<uniform> "));
        assert!(PRIMITIVES_FS.wgsl.contains("@binding(11) @group(0) var texture5_texture_0 : texture_2d<f32>;"));
        assert!(PRIMITIVES_FS.wgsl.contains("@binding(12) @group(0) var texture5_sampler_0 : sampler;"));
        assert!(PRIMITIVES_FS.hlsl.contains("#define KOMPOZ_CONSTANT_5 int(0x1ff)"));
        assert!(PRIMITIVES_FS.hlsl.contains("Texture2D<float4 > texture5_texture_0 : register(t5);"));
        assert!(PRIMITIVES_VS.hlsl.contains(" : KZ11;") && !PRIMITIVES_VS.hlsl.contains(" : KZ12;"));
        assert_eq!([PRIMITIVES_VS.entry, PRIMITIVES_VS_MESH.entry, PRIMITIVES_FS.entry], ["vs", "vsMesh", "fs"]);
        let versions = [PRIMITIVES_VERSION, PATH_VERSION, EFFECTS_VERSION, STRETCH_VERSION, VIDEO_VERSION, VERSION];
        assert!(versions.iter().enumerate().all(|(i, v)| !versions[..i].contains(v)));
    }
}
