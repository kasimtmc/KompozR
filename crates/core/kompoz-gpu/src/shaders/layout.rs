//! What the shaders read, laid out as they read it: the per-instance attributes of each
//! pipeline (one buffer, no per-vertex attributes: the vertex shaders build their quads from the vertex index), the
//! uniforms (Vulkan's push constants: float4s, then the stretch's floats, at most 128 bytes) and the primitives' specialization constants; and
//! their bytes, written float by float (no reinterpretation of memory: the GPU reads them in the CPU's byte order).

use kompoz_graphics::StretchUniforms;

/// What the GPU reads as it is: float4s, nothing between them.
pub trait GpuData {
    /// Its size in bytes (its shader struct's).
    const SIZE: usize;
    /// Appends its bytes to `out`, in the CPU's byte order.
    fn write_to(&self, out: &mut Vec<u8>);
}

/// The bytes of `items`, one after another (an instance buffer's, or a uniform block's).
pub fn bytes_of<T: GpuData>(items: &[T]) -> Vec<u8> {
    let mut out = Vec::with_capacity(items.len() * T::SIZE);
    for item in items {
        item.write_to(&mut out);
    }
    out
}

/// A struct of float4s that the GPU reads as it is, its fields in the shader's order.
macro_rules! float4s {
    ($(#[$meta:meta])* $name:ident { $($(#[$field_meta:meta])* $field:ident),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub struct $name {
            $($(#[$field_meta])* pub $field: [f32; 4],)*
        }

        impl $name {
            /// Its fields' names, in order: what the shader calls them.
            pub const FIELDS: &'static [&'static str] = &[$(stringify!($field)),*];
        }

        impl GpuData for $name {
            const SIZE: usize = $name::FIELDS.len() * 16;
            fn write_to(&self, out: &mut Vec<u8>) {
                $(for v in self.$field {
                    out.extend_from_slice(&v.to_ne_bytes());
                })*
            }
        }
    };
}

// ---- primitives.slang -------------------------------------------------------------------------------------------

/// A primitive's kind (`Prim::extra[2]`), as primitives.slang has them (see there for what each reads).
pub const FILL: i32 = 0;
pub const STROKE: i32 = 1;
pub const LINE: i32 = 2;
pub const ARC: i32 = 3;
pub const SHADOW: i32 = 4;
pub const GLYPH: i32 = 5;
pub const IMAGE: i32 = 6;
pub const LAYER: i32 = 7;
pub const PATH: i32 = 8;
pub const ELEVATION: i32 = 9;
pub const MESH: i32 = 10;

/// What covers a primitive (`Prim::paint[0]`): its color (0), or a paint.
pub const LINEAR: i32 = 1;
pub const RADIAL: i32 = 2;
pub const SWEEP: i32 = 3;
pub const IMAGE_PAINT: i32 = 4;
pub const COMPOSITE_PAINT: i32 = 5;

/// A primitive's flags (`Prim::extra[3]`), as primitives.slang reads them: a layer cut to a path's coverage mask
/// (texture1) rather than its rounded rect.
pub const FLAG_OUTLINE: i32 = 1;
/// A glyph's or an image's quad reaching past its texels, its edges anti-aliased (turned or in perspective).
pub const FLAG_EDGED: i32 = 2;
/// A path's paint where the pixel is in the path's own space (radii, uv and shape: the rows of the map there).
pub const FLAG_PAINT_MAPPED: i32 = 4;
/// A layer's alpha in its coverage (a backdrop drawn in place of what is there: Src, mixed by it).
pub const FLAG_MIXED: i32 = 8;
/// Not anti-aliased: coverage at the pixel's middle alone.
pub const FLAG_ALIASED: i32 = 16;
/// In perspective (its transform's w not the same everywhere).
pub const FLAG_PERSPECTIVE: i32 = 32;
/// An image's or a mask's texels fetched where it is placed in the source's own texels (a bitmap's drawing: the same
/// from one of its tiles as from one texture of all of it): uv in those texels, params.y the quality (0 bilinear, 1
/// cubic, 2 nearest, 3 from the mipmaps), params.zw where the texture starts in them.
pub const FLAG_IN_TEXELS: i32 = 64;
/// An image in colors of its own, made sRGB by the matrix in row color.x of the table.
pub const FLAG_COLORS: i32 = 128;
/// An image brightened by its gain map (texture1), on a target of half floats for an HDR display.
pub const FLAG_GAINMAP: i32 = 256;

/// Vertices a primitive's quad is drawn with (two triangles; `vs`), and a mesh's triangle (`vsMesh`).
pub const QUAD_VERTICES: u32 = 6;
pub const MESH_VERTICES: u32 = 3;

float4s! {
    /// One primitive, one instanced quad (primitives.slang's Instance): 12 float4s.
    Prim {
        /// The quad: x0, y0, x1, y1.
        bounds,
        shape,
        radii,
        /// Premultiplied.
        color,
        params,
        uv,
        /// a, b, c, d: x' = a x + c y + tx, y' = b x + d y + ty.
        xform,
        /// tx, ty, kind, flags.
        extra,
        paint,
        gradient,
        /// How many color filters, their row in the table; how many clips, their row.
        filter,
        /// g, h, i: the transform's w = g x + h y + i.
        projection,
    }
}

impl Default for Prim {
    /// Nothing, untransformed.
    fn default() -> Prim {
        Prim {
            bounds: [0.0; 4],
            shape: [0.0; 4],
            radii: [0.0; 4],
            color: [0.0; 4],
            params: [0.0; 4],
            uv: [0.0; 4],
            xform: [1.0, 0.0, 0.0, 1.0],
            extra: [0.0; 4],
            paint: [0.0; 4],
            gradient: [0.0; 4],
            filter: [0.0; 4],
            projection: [0.0, 0.0, 1.0, 0.0],
        }
    }
}

impl Prim {
    /// Its kind (extra.z).
    pub fn kind(&self) -> i32 {
        (self.extra[2] + 0.5) as i32
    }
    /// Its flags (extra.w).
    pub fn flags(&self) -> i32 {
        (self.extra[3] + 0.5) as i32
    }
}

float4s! {
    /// The primitives' uniforms (primitives.slang's Uniforms).
    PrimitiveUniforms {
        /// clip = position * to_clip.xy + to_clip.zw.
        to_clip,
        /// A texel's size in the coverage mask (xy), the table's (zw: z its width's inverse).
        texels,
        /// The blend mode (x), how the coverage goes in (y), a texel of the target's copy (zw).
        blend,
        /// The target's pixel (0, 0) in the drawing's pixels (xy: a bitmap's tile's corner); z: 1 for a bitmap's drawing (a
        /// pixel's place worked out from the pixel itself: the same in any tile).
        origin,
    }
}

/// The primitives' specialization constants (primitives.slang's KINDS to FLAGS, constant ids 0 to 5): what a pipeline's
/// batches need of the fragment shader. The default takes everything (the über-shader's).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PrimitiveConstants {
    /// The kinds drawn: bit 1 << kind.
    pub kinds: i32,
    /// The paints: bit 1 << paint kind (bit 0: the color alone).
    pub paints: i32,
    /// Cut by clips.
    pub clipped: i32,
    /// Through color filters.
    pub filtered: i32,
    /// How the coverage goes in; -1: as the uniforms' blend.y says.
    pub how: i32,
    /// The instances' flags that may be set.
    pub flags: i32,
}

impl Default for PrimitiveConstants {
    fn default() -> PrimitiveConstants {
        PrimitiveConstants { kinds: 0x7ff, paints: 0x3f, clipped: 1, filtered: 1, how: -1, flags: 0xff }
    }
}

impl PrimitiveConstants {
    /// Their names in the shader, by constant id.
    pub const NAMES: [&'static str; 6] = ["KINDS", "PAINTS", "CLIPPED", "FILTERED", "HOW", "FLAGS"];

    /// Their values by constant id.
    pub fn values(&self) -> [i32; 6] {
        [self.kinds, self.paints, self.clipped, self.filtered, self.how, self.flags]
    }
}

// ---- path.slang -------------------------------------------------------------------------------------------------

float4s! {
    /// One edge of a path in the coverage mask, and the path's part of the mask (path.slang's Instance).
    EdgeInstance {
        /// x0, y0, x1, y1.
        edge,
        /// The path's part of the mask: x0, y0, x1, y1.
        region,
        /// x: not anti-aliased (1); yz: where the mask's pixels are, less the drawing's the edge is in (whole pixels:
        /// the edge's coverage worked out in its own pixels, the same wherever its part of the mask is).
        mode,
    }
}

float4s! {
    /// The coverage pass's uniforms (path.slang's Uniforms).
    PathUniforms {
        /// clip = position * to_clip.xy + to_clip.zw.
        to_clip,
    }
}

// ---- effects.slang ----------------------------------------------------------------------------------------------

/// An effect pass (`EffectUniforms::params[0]`), as effects.slang has them.
pub const PREPARE: i32 = 0;
pub const GAUSS: i32 = 1;
pub const PROGRESSIVE: i32 = 2;

float4s! {
    /// What an effect pass draws (effects.slang's Instance).
    EffectInstance {
        /// x0, y0, x1, y1.
        rect,
    }
}

float4s! {
    /// An effect pass's uniforms (effects.slang's Uniforms): eight float4s, 128 bytes.
    EffectUniforms {
        /// clip = position * to_clip.xy + to_clip.zw.
        to_clip,
        /// The source texel a destination texel starts at: t * map.xy + map.zw.
        map,
        /// The source's own texels: x0, y0, x1, y1 (PROGRESSIVE: the bounds, in the destination's).
        valid,
        /// The pass, the tile mode, the axis (0 across, 1 down), sigma (PROGRESSIVE: the widest radius, px).
        params,
        /// GAUSS: how many texels each way (PROGRESSIVE: texels a px); a source texel's size (zw).
        extra,
        /// PROGRESSIVE: along a line (1), out from a center (2) or a mask (3); the stops' row, how many.
        mask,
        /// The line's start and end, or the center and how far out (texels from `origin`).
        geometry,
        /// Where the layer's top left is in the destination; a table texel's size (zw).
        origin,
    }
}

// ---- stretch.slang ----------------------------------------------------------------------------------------------

/// A stretch pass's uniforms (stretch.slang's Uniforms): four float4s, then hwui's stretch shader's sixteen floats
/// ([`StretchUniforms`]), 128 bytes. Its instance is an effect pass's ([`EffectInstance`]).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct StretchPassUniforms {
    /// clip = position * to_clip.xy + to_clip.zw.
    pub to_clip: [f32; 4],
    /// The layer's px (from its top left) a destination texel t's middle is at: (t + 0.5) * local.xy + local.zw.
    pub local: [f32; 4],
    /// The content's texture coordinates at a layer px p: p * source.xy + source.zw.
    pub source: [f32; 4],
    /// The content's texels' middles at its edges, in texture coordinates (what it is clamped to): x0, y0, x1, y1.
    pub edges: [f32; 4],
    /// hwui's, as StretchEffect::getShader sets them.
    pub stretch: StretchUniforms,
}

impl StretchPassUniforms {
    /// Its members' names in the shader, in order (each float4's, then each float's).
    pub const FIELDS: [&'static str; 20] = [
        "toClip",
        "local",
        "source",
        "edges",
        "uMaxStretchIntensity",
        "uStretchAffectedDistX",
        "uStretchAffectedDistY",
        "uDistanceStretchedX",
        "uDistanceStretchedY",
        "uInverseDistanceStretchedX",
        "uInverseDistanceStretchedY",
        "uDistDiffX",
        "uDistDiffY",
        "uScrollX",
        "uScrollY",
        "uOverscrollX",
        "uOverscrollY",
        "viewportWidth",
        "viewportHeight",
        "uInterpolationStrength",
    ];

    /// Its members' offsets in bytes, in order.
    pub fn offsets() -> [u32; 20] {
        std::array::from_fn(|i| if i < 4 { i as u32 * 16 } else { 64 + (i as u32 - 4) * 4 })
    }

    /// Its floats, in the shader's order.
    pub fn floats(&self) -> [f32; 32] {
        let mut out = [0.0; 32];
        for (i, v) in [self.to_clip, self.local, self.source, self.edges].into_iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&v);
        }
        out[16..].copy_from_slice(&self.stretch.values());
        out
    }
}

impl GpuData for StretchPassUniforms {
    const SIZE: usize = 128;
    fn write_to(&self, out: &mut Vec<u8>) {
        for v in self.floats() {
            out.extend_from_slice(&v.to_ne_bytes());
        }
    }
}

// ---- present.slang ----------------------------------------------------------------------------------------------

float4s! {
    /// The present pass's uniforms (present.slang's Uniforms): the window's frame encoded for its swapchain
    /// ([`Renderer::present_hdr`](crate::Renderer::present_hdr)). Its instance is an effect pass's ([`EffectInstance`]).
    PresentUniforms {
        /// clip = position * to_clip.xy + to_clip.zw.
        to_clip,
        /// The part of the frame shown: x, y, width, height (0..1).
        map,
        /// The encoding (0 scRGB, 1 linear with 1.0 SDR white, 2 HDR10's PQ, 3 as it is, 4 Display P3), SDR white
        /// (cd/m²), the quarter turns (clockwise), 0.
        encode,
    }
}

/// `to_clip` for a target `width` x `height` px (the shaders' positions are its pixels, y down): clip y down where
/// the backend's clip space is (Vulkan), else up.
pub fn to_clip(width: f32, height: f32, clip_y_down: bool) -> [f32; 4] {
    if clip_y_down { [2.0 / width, 2.0 / height, -1.0, -1.0] } else { [2.0 / width, -2.0 / height, -1.0, 1.0] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::{
        EFFECTS_FS, EFFECTS_FS_NAMES, EFFECTS_VS, EFFECTS_VS_NAMES, Interface, InterfaceNames, PATH_VS, PATH_VS_NAMES,
        PRESENT_FS, PRESENT_FS_NAMES, PRESENT_VS, PRESENT_VS_NAMES, PRIMITIVES_FS, PRIMITIVES_FS_NAMES, PRIMITIVES_VS,
        PRIMITIVES_VS_NAMES, STRETCH_FS, STRETCH_FS_NAMES, STRETCH_VS, STRETCH_VS_NAMES, ShaderSource, laid_out,
    };

    fn instance_fields((shader, names): (&ShaderSource, InterfaceNames)) -> Vec<String> {
        Interface::of(shader, names).instance_fields()
    }

    fn uniform_members((shader, names): (&ShaderSource, InterfaceNames)) -> Vec<(u32, String)> {
        Interface::of(shader, names).uniform_members()
    }

    #[test]
    #[cfg_attr(miri, ignore)] // (reads the shaders' SPIR-V: slow there, and what Miri checks is the bytes below)
    fn instances_and_uniforms_are_laid_out_as_the_shaders_read_them() {
        assert_eq!(instance_fields((&PRIMITIVES_VS, PRIMITIVES_VS_NAMES)), Prim::FIELDS);
        assert_eq!(instance_fields((&PATH_VS, PATH_VS_NAMES)), EdgeInstance::FIELDS);
        assert_eq!(instance_fields((&EFFECTS_VS, EFFECTS_VS_NAMES)), EffectInstance::FIELDS);
        assert_eq!(uniform_members((&PRIMITIVES_FS, PRIMITIVES_FS_NAMES)), laid_out(PrimitiveUniforms::FIELDS));
        assert_eq!(uniform_members((&PATH_VS, PATH_VS_NAMES)), laid_out(PathUniforms::FIELDS)); // (its fragment shader reads none)
        assert_eq!(uniform_members((&EFFECTS_FS, EFFECTS_FS_NAMES)), laid_out(EffectUniforms::FIELDS));
        assert_eq!(instance_fields((&STRETCH_VS, STRETCH_VS_NAMES)), EffectInstance::FIELDS);
        let stretch: Vec<(u32, String)> = StretchPassUniforms::offsets()
            .into_iter()
            .zip(StretchPassUniforms::FIELDS)
            .map(|(offset, name)| (offset, name.to_string()))
            .collect();
        assert_eq!(uniform_members((&STRETCH_FS, STRETCH_FS_NAMES)), stretch);
        assert_eq!(instance_fields((&PRESENT_VS, PRESENT_VS_NAMES)), EffectInstance::FIELDS);
        assert_eq!(uniform_members((&PRESENT_FS, PRESENT_FS_NAMES)), laid_out(PresentUniforms::FIELDS));
        // The specialization constants by id.
        let ids = Interface::of(&PRIMITIVES_FS, PRIMITIVES_FS_NAMES).spec_ids();
        let names: Vec<(u32, String)> =
            PrimitiveConstants::NAMES.iter().enumerate().map(|(n, &s)| (n as u32, s.to_string())).collect();
        assert_eq!(ids, names);
    }

    #[test]
    fn sizes_are_the_shaders() {
        assert_eq!(Prim::SIZE, 192);
        assert_eq!(EdgeInstance::SIZE, 48);
        assert_eq!(EffectInstance::SIZE, 16);
        assert_eq!(PrimitiveUniforms::SIZE, 64);
        assert_eq!(PathUniforms::SIZE, 16);
        assert_eq!(EffectUniforms::SIZE, 128); // (all that push constants hold)
        assert_eq!(StretchPassUniforms::SIZE, 128);
        assert_eq!(PresentUniforms::SIZE, 48);
        let stretched = StretchPassUniforms { local: [1.0, 2.0, 3.0, 4.0], ..StretchPassUniforms::default() };
        assert_eq!(bytes_of(&[stretched]).len(), 128);
        assert_eq!(stretched.floats()[4..8], [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(std::mem::size_of::<Prim>(), Prim::SIZE);
        assert_eq!(std::mem::size_of::<EffectUniforms>(), EffectUniforms::SIZE);
    }

    #[test]
    fn bytes_are_the_fields_floats_in_order() {
        let mut p = Prim { bounds: [1.0, 2.0, 3.0, 4.0], projection: [0.5, -0.25, 1.0, 0.0], ..Prim::default() };
        p.extra = [10.0, 20.0, PATH as f32, (FLAG_ALIASED | FLAG_PERSPECTIVE) as f32];
        let q = Prim { color: [0.25; 4], ..Prim::default() };
        let bytes = bytes_of(&[p, q]);
        assert_eq!(bytes.len(), 2 * Prim::SIZE);
        let floats: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|&b| f32::from_ne_bytes(b)).collect();
        assert_eq!(floats[0..4], [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(floats[24..28], [1.0, 0.0, 0.0, 1.0]); // xform: the identity
        assert_eq!(floats[28..32], [10.0, 20.0, 8.0, 48.0]);
        assert_eq!(floats[44..48], [0.5, -0.25, 1.0, 0.0]);
        assert_eq!(floats[48 + 12..48 + 16], [0.25; 4]);
        assert!(p.kind() == PATH && p.flags() == FLAG_ALIASED | FLAG_PERSPECTIVE);
        let e = EdgeInstance { edge: [0.5, 1.0, 2.5, 7.0], region: [0.0, 0.0, 8.0, 8.0], mode: [1.0, 0.0, 0.0, 0.0] };
        let floats: Vec<f32> = bytes_of(&[e]).as_chunks::<4>().0.iter().map(|&b| f32::from_ne_bytes(b)).collect();
        assert_eq!(floats, [0.5, 1.0, 2.5, 7.0, 0.0, 0.0, 8.0, 8.0, 1.0, 0.0, 0.0, 0.0]);
        assert!(bytes_of::<EffectInstance>(&[]).is_empty());
    }

    #[test]
    fn clip_space_is_the_targets() {
        // Its corners at clip's: (0, 0) top left, y down on Vulkan, up elsewhere.
        let at = |c: [f32; 4], x: f32, y: f32| (x * c[0] + c[2], y * c[1] + c[3]);
        let down = to_clip(200.0, 100.0, true);
        assert!(at(down, 0.0, 0.0) == (-1.0, -1.0) && at(down, 200.0, 100.0) == (1.0, 1.0));
        let up = to_clip(200.0, 100.0, false);
        assert!(at(up, 0.0, 0.0) == (-1.0, 1.0) && at(up, 200.0, 100.0) == (1.0, -1.0));
        assert_eq!(PrimitiveConstants::default().values(), [0x7ff, 0x3f, 1, 1, -1, 0xff]);
    }
}
