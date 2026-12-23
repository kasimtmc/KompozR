//! (stage 20) What an entry point's SPIR-V says of its interface, for the tests that a crate's Rust layouts are its
//! shaders' — this crate's ([`layout`](super::layout)) and a library's that draws through the renderer's plug-in path
//! with shaders of its own (kompoz-video's): the instance attributes by location, the uniform block's members by
//! offset, the specialization constants by id, named by the debug names `cargo xtask shaders` strips from the
//! module and writes beside it (`<SHADER>_NAMES`, under `cfg(test)` in the generated module).

use super::ShaderSource;
use std::collections::HashMap;

/// What an entry point's SPIR-V called its interface (its inputs by location, its specialization constants, its
/// blocks and their members): the debug names `cargo xtask shaders` strips from the modules (the Android emulator's
/// SwiftShader refuses Slang's OpSource; no driver needs them), kept for the tests that the layouts are the shaders'.
#[derive(Clone, Copy, Debug)]
pub struct InterfaceNames {
    /// (id, name).
    pub names: &'static [(u32, &'static str)],
    /// (struct id, member, name).
    pub members: &'static [(u32, u32, &'static str)],
}

/// What a SPIR-V module says of its interface: names, member names (its stripped debug names, kept beside it),
/// locations, member offsets, specialization ids.
#[derive(Default, Debug)]
pub struct Interface {
    names: HashMap<u32, String>,
    member_names: HashMap<(u32, u32), String>,
    locations: HashMap<u32, u32>,
    offsets: HashMap<(u32, u32), u32>,
    spec_ids: HashMap<u32, u32>,
}

// SPIR-V's opcodes and decorations read here.
const OP_DECORATE: u32 = 71;
const OP_MEMBER_DECORATE: u32 = 72;
const SPEC_ID: u32 = 1;
const LOCATION: u32 = 30;
const OFFSET: u32 = 35;

impl Interface {
    /// `shader`'s interface, named by `names` (its generated `<SHADER>_NAMES`).
    pub fn of(shader: &ShaderSource, names: InterfaceNames) -> Interface {
        let words = shader.spirv_words();
        let mut out = Interface {
            names: names.names.iter().map(|&(id, name)| (id, name.to_string())).collect(),
            member_names: names.members.iter().map(|&(id, member, name)| ((id, member), name.to_string())).collect(),
            ..Interface::default()
        };
        let mut at = 5;
        while at < words.len() {
            let (count, op) = ((words[at] >> 16) as usize, words[at] & 0xffff);
            let w = words.get(at + 1..at + count).unwrap_or(&[]);
            match op {
                OP_DECORATE if w.len() >= 3 && w[1] == LOCATION => {
                    out.locations.insert(w[0], w[2]);
                }
                OP_DECORATE if w.len() >= 3 && w[1] == SPEC_ID => {
                    out.spec_ids.insert(w[0], w[2]);
                }
                OP_MEMBER_DECORATE if w.len() >= 4 && w[2] == OFFSET => {
                    out.offsets.insert((w[0], w[1]), w[3]);
                }
                _ => {}
            }
            at += count.max(1);
        }
        out
    }

    /// The instance attributes' names (a vertex shader's `instance.<field>` inputs), in the order of their locations.
    ///
    /// # Panics
    /// Where their locations aren't 0, 1, 2… (each instance attribute one location, none missing).
    pub fn instance_fields(&self) -> Vec<String> {
        let mut fields: Vec<(u32, String)> = self
            .locations
            .iter()
            .filter_map(|(id, &location)| Some((location, self.names.get(id)?.strip_prefix("instance.")?.to_string())))
            .collect();
        fields.sort();
        assert!(
            fields.iter().enumerate().all(|(n, (location, _))| *location == n as u32),
            "instance attributes not at locations 0, 1, 2…: {fields:?}"
        );
        fields.into_iter().map(|(_, name)| name).collect()
    }

    /// The uniform block's members (`Uniforms`: Vulkan's push constants) by offset, in the shader's names; none
    /// where it has no such block.
    pub fn uniform_members(&self) -> Vec<(u32, String)> {
        let Some(block) = self.names.iter().find(|(_, n)| n.as_str() == "Uniforms_std430").map(|(&id, _)| id) else {
            return Vec::new();
        };
        let mut members: Vec<(u32, String)> = self
            .offsets
            .iter()
            .filter(|((ty, _), _)| *ty == block)
            .filter_map(|(&(_, member), &offset)| Some((offset, self.member_names.get(&(block, member))?.clone())))
            .collect();
        members.sort();
        members
    }

    /// The specialization constants' names by id.
    pub fn spec_ids(&self) -> Vec<(u32, String)> {
        let mut ids: Vec<(u32, String)> =
            self.spec_ids.iter().filter_map(|(id, &spec)| Some((spec, self.names.get(id)?.clone()))).collect();
        ids.sort();
        ids
    }
}

/// A uniform block of float4s as a shader lays it out: each field at 16 bytes after the one before, by its shader
/// name (`to_clip` as `toClip`: what [`Interface::uniform_members`] gives of a block laid out as the fields are).
pub fn laid_out(fields: &[&str]) -> Vec<(u32, String)> {
    fields.iter().enumerate().map(|(i, f)| (i as u32 * 16, shader_name(f))).collect()
}

/// `to_clip` as the shaders spell it (`toClip`; a name without underscores as it is).
pub fn shader_name(field: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in field.chars() {
        if c == '_' {
            upper = true;
        } else {
            out.push(if upper { c.to_ascii_uppercase() } else { c });
            upper = false;
        }
    }
    out
}
