//! (stage 20) This library's shaders (`shaders/video.slang`: a decoder's frame made RGB), compiled by `cargo xtask
//! shaders` for every backend as kompoz-gpu's are and committed in `generated/` — this crate's own, so an app without
//! video carries none of them: kompoz-gpu's [`ShaderSource`]s, made a device's code by their `code()` (only the forms
//! the target's backends read; GLSL ES only with kompoz-gpu's `gles`), drawn by this library's plug-in
//! ([`draw`](crate::draw)).

#![deny(unsafe_code)]

// (Each shader's version and the list of entry points are for the tests; kompoz-gpu's pipeline caches check a
// pipeline's code themselves.)
#[rustfmt::skip]
#[allow(dead_code)]
mod generated;

pub(crate) use generated::{VIDEO_FS, VIDEO_VS};

#[cfg(test)]
mod tests {
    use super::generated::*;
    use crate::draw::VideoPassUniforms;
    use kompoz_gpu::shaders::{EffectInstance, Interface, laid_out};

    #[test]
    fn every_entry_point_is_there_on_every_backend() {
        assert_eq!(ENTRY_POINTS.map(|s| s.entry), ["vs", "fs"]);
        for s in ENTRY_POINTS {
            if let Err(e) = s.check_forms() {
                panic!("{e}");
            }
        }
        const { assert!(VIDEO_VERSION != 0 && VERSION != VIDEO_VERSION) };
    }

    #[test]
    #[cfg_attr(miri, ignore)] // (reads the shaders' SPIR-V: slow there)
    fn uniforms_are_laid_out_as_the_shader_reads_them() {
        assert_eq!(Interface::of(&VIDEO_VS, VIDEO_VS_NAMES).instance_fields(), EffectInstance::FIELDS);
        assert_eq!(Interface::of(&VIDEO_FS, VIDEO_FS_NAMES).uniform_members(), laid_out(&VideoPassUniforms::FIELDS));
        assert_eq!(VideoPassUniforms::default().floats().len() * 4, 128);
    }

    #[test]
    fn code_is_the_targets_forms() {
        let code = VIDEO_FS.code();
        assert_eq!(code.entry, "fs");
        #[cfg(not(any(target_family = "wasm", target_vendor = "apple")))]
        assert_eq!(code.spirv, VIDEO_FS.spirv);
    }
}
