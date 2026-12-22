//! WebGL 2 on the web: the context's calls as imports of the web glue's module `kompoz` (kompoz-web; their
//! JavaScript is webgl.js), each wrapped. Objects are the glue's handles (u32, 0: none), released as they are
//! deleted; the context is a canvas's `webgl2` one (the page's canvas, or an `OffscreenCanvas` drawing only into
//! textures).

#![allow(unsafe_code)]

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn gl_context(canvas: u32, alpha: u32) -> u32;
        pub(super) fn gl_context_error() -> i32;
        pub(super) fn gl_canvas_layered(context: u32) -> u32;
        pub(super) fn gl_release(context: u32);
        pub(super) fn gl_extension(context: u32, name: *const u8, length: usize) -> u32;
        pub(super) fn gl_get_error(context: u32) -> u32;
        pub(super) fn gl_get_integer(context: u32, pname: u32) -> i32;
        pub(super) fn gl_get_string(context: u32, name: u32) -> i32;
        pub(super) fn gl_context_lost(context: u32) -> u32;
        pub(super) fn gl_canvas_size(context: u32, width: i32, height: i32);
        pub(super) fn gl_enable(context: u32, cap: u32, on: u32);
        pub(super) fn gl_viewport(context: u32, x: i32, y: i32, width: i32, height: i32);
        pub(super) fn gl_scissor(context: u32, x: i32, y: i32, width: i32, height: i32);
        pub(super) fn gl_clear_color(context: u32, r: f32, g: f32, b: f32, a: f32);
        pub(super) fn gl_clear(context: u32, mask: u32);
        pub(super) fn gl_color_mask(context: u32, r: u32, g: u32, b: u32, a: u32);
        pub(super) fn gl_blend(context: u32, sc: u32, dc: u32, sa: u32, da: u32, color: u32, alpha: u32);
        pub(super) fn gl_create(context: u32, kind: u32) -> u32;
        pub(super) fn gl_delete(context: u32, kind: u32, object: u32);
        pub(super) fn gl_active_texture(context: u32, unit: u32);
        pub(super) fn gl_bind_texture(context: u32, target: u32, texture: u32);
        pub(super) fn gl_tex_storage_2d(context: u32, target: u32, levels: i32, internal: u32, w: i32, h: i32);
        pub(super) fn gl_tex_sub_image_2d(
            context: u32,
            level: i32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            format: u32,
            ty: u32,
            pixels: *const u8,
            length: usize,
        );
        pub(super) fn gl_tex_sub_image_source(context: u32, source: u32, x: i32, y: i32) -> u32;
        pub(super) fn gl_tex_parameter(context: u32, target: u32, pname: u32, value: i32);
        pub(super) fn gl_pixel_store(context: u32, pname: u32, value: i32);
        pub(super) fn gl_generate_mipmap(context: u32, target: u32);
        pub(super) fn gl_sampler_parameter(context: u32, sampler: u32, pname: u32, value: i32);
        pub(super) fn gl_bind_sampler(context: u32, unit: u32, sampler: u32);
        pub(super) fn gl_bind_framebuffer(context: u32, target: u32, framebuffer: u32);
        pub(super) fn gl_framebuffer_texture_2d(context: u32, target: u32, attachment: u32, texture: u32, level: i32);
        pub(super) fn gl_check_framebuffer_status(context: u32, target: u32) -> u32;
        pub(super) fn gl_blit_framebuffer(context: u32, rects: *const i32, mask: u32, filter: u32);
        pub(super) fn gl_invalidate_framebuffer(context: u32, target: u32, attachment: u32);
        pub(super) fn gl_read_pixels(
            context: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            format: u32,
            ty: u32,
            out: *mut u8,
            length: usize,
        );
        pub(super) fn gl_bind_buffer(context: u32, target: u32, buffer: u32);
        pub(super) fn gl_buffer_data(context: u32, target: u32, size: usize, usage: u32);
        pub(super) fn gl_buffer_sub_data(context: u32, target: u32, offset: usize, data: *const u8, length: usize);
        pub(super) fn gl_bind_buffer_range(
            context: u32,
            target: u32,
            index: u32,
            buffer: u32,
            offset: usize,
            size: usize,
        );
        pub(super) fn gl_bind_vertex_array(context: u32, array: u32);
        pub(super) fn gl_enable_vertex_attrib_array(context: u32, index: u32);
        pub(super) fn gl_vertex_attrib_pointer(
            context: u32,
            index: u32,
            size: i32,
            ty: u32,
            integer: u32,
            stride: i32,
            offset: usize,
        );
        pub(super) fn gl_vertex_attrib_divisor(context: u32, index: u32, divisor: u32);
        pub(super) fn gl_compile_shader(context: u32, ty: u32, source: *const u8, length: usize) -> u32;
        pub(super) fn gl_link_program(context: u32, vertex: u32, fragment: u32) -> u32;
        pub(super) fn gl_use_program(context: u32, program: u32);
        pub(super) fn gl_uniform_blocks(context: u32, program: u32) -> u32;
        pub(super) fn gl_uniform_location(context: u32, program: u32, name: *const u8, length: usize) -> u32;
        pub(super) fn gl_uniform_1i(context: u32, location: u32, value: i32);
        pub(super) fn gl_uniform_block_binding(context: u32, program: u32, index: u32, binding: u32);
        pub(super) fn gl_draw_arrays_instanced(context: u32, mode: u32, first: i32, count: i32, instances: i32);
        pub(super) fn gl_fence(context: u32) -> u32;
        pub(super) fn gl_fence_signaled(context: u32, fence: u32) -> u32;
        pub(super) fn gl_flush(context: u32);
        pub(super) fn gl_finish(context: u32);
    }
}

use imports::*;

// The kinds of objects gl_create and gl_delete make and delete (webgl.js has the table).
const TEXTURE: u32 = 0;
const SAMPLER: u32 = 1;
const FRAMEBUFFER: u32 = 2;
const BUFFER: u32 = 3;
const VERTEX_ARRAY: u32 = 4;
const SHADER: u32 = 5;
const PROGRAM: u32 = 6;
const LOCATION: u32 = 7;
const SYNC: u32 = 8;

/// WebGL 2 on a canvas's context.
pub(crate) struct Gl {
    context: u32,
}

impl Drop for Gl {
    fn drop(&mut self) {
        // SAFETY: the context's handle, released once.
        unsafe { gl_release(self.context) };
    }
}

/// The glue's result (a string) after an import that held it.
fn take_string(length: i32) -> String {
    kompoz_web::take_string(length).unwrap_or_default()
}

macro_rules! call {
    ($f:ident($($arg:expr),* $(,)?)) => {
        // SAFETY: an import of plain values (handles, numbers); a wrong one is a WebGL error, not undefined behaviour.
        unsafe { $f($($arg),*) }
    };
}

impl Gl {
    /// The `webgl2` context of the canvas (the glue's handle; 0: an `OffscreenCanvas` of its own), its drawing
    /// buffer with alpha where `alpha` (premultiplied); why there is none (the browser's reason where it gives one:
    /// its `webglcontextcreationerror`'s message).
    pub(crate) fn new(canvas: u32, alpha: bool) -> Result<Gl, String> {
        let context = call!(gl_context(canvas, u32::from(alpha)));
        if context == 0 {
            let why = take_string(call!(gl_context_error()));
            let why = if why.is_empty() { String::new() } else { format!(": {why}") };
            return Err(format!("the browser has no WebGL 2 (or refused a context){why}"));
        }
        Ok(Gl { context })
    }

    /// Whether a native layer is under the context's canvas now (the page's `kompozLayers`, as WebGPU's canvas reads
    /// it): the frame's alpha shown then, its hole showing the layer.
    pub(crate) fn canvas_layered(&self) -> bool {
        call!(gl_canvas_layered(self.context)) != 0
    }

    /// Asks for an extension's features (WebGL's `getExtension`); whether it has them.
    pub(crate) fn enable_extension(&self, name: &str) -> bool {
        // SAFETY: the name's bytes, read during the call.
        unsafe { gl_extension(self.context, name.as_ptr(), name.len()) != 0 }
    }

    pub(crate) fn has_extension(&self, name: &str) -> bool {
        self.enable_extension(name)
    }

    pub(crate) fn get_error(&self) -> u32 {
        call!(gl_get_error(self.context))
    }

    pub(crate) fn get_integer(&self, pname: u32) -> i32 {
        call!(gl_get_integer(self.context, pname))
    }

    pub(crate) fn get_string(&self, name: u32) -> String {
        take_string(call!(gl_get_string(self.context, name)))
    }

    pub(crate) fn context_lost(&self) -> bool {
        call!(gl_context_lost(self.context)) != 0
    }

    /// The canvas's drawing buffer sized `width` × `height` (an `OffscreenCanvas`'s too).
    pub(crate) fn canvas_size(&self, width: i32, height: i32) {
        call!(gl_canvas_size(self.context, width, height));
    }

    pub(crate) fn enable(&self, cap: u32) {
        call!(gl_enable(self.context, cap, 1));
    }

    pub(crate) fn disable(&self, cap: u32) {
        call!(gl_enable(self.context, cap, 0));
    }

    pub(crate) fn viewport(&self, x: i32, y: i32, width: i32, height: i32) {
        call!(gl_viewport(self.context, x, y, width, height));
    }

    pub(crate) fn scissor(&self, x: i32, y: i32, width: i32, height: i32) {
        call!(gl_scissor(self.context, x, y, width, height));
    }

    pub(crate) fn clear_color(&self, r: f32, g: f32, b: f32, a: f32) {
        call!(gl_clear_color(self.context, r, g, b, a));
    }

    pub(crate) fn clear(&self, mask: u32) {
        call!(gl_clear(self.context, mask));
    }

    pub(crate) fn color_mask(&self, on: bool) {
        let v = u32::from(on);
        call!(gl_color_mask(self.context, v, v, v, v));
    }

    /// Only alpha written (on) or every channel.
    pub(crate) fn alpha_mask(&self, only_alpha: bool) {
        let c = u32::from(!only_alpha);
        call!(gl_color_mask(self.context, c, c, c, 1));
    }

    /// The blend unit's factors (source and destination color, source and destination alpha) and equations.
    pub(crate) fn blend(&self, factors: [u32; 4], color: u32, alpha: u32) {
        call!(gl_blend(self.context, factors[0], factors[1], factors[2], factors[3], color, alpha));
    }

    pub(crate) fn create_texture(&self) -> u32 {
        call!(gl_create(self.context, TEXTURE))
    }

    pub(crate) fn delete_texture(&self, name: u32) {
        call!(gl_delete(self.context, TEXTURE, name));
    }

    pub(crate) fn active_texture(&self, unit: u32) {
        call!(gl_active_texture(self.context, unit));
    }

    pub(crate) fn bind_texture(&self, target: u32, texture: u32) {
        call!(gl_bind_texture(self.context, target, texture));
    }

    pub(crate) fn tex_storage_2d(&self, target: u32, levels: i32, internal: u32, width: i32, height: i32) {
        call!(gl_tex_storage_2d(self.context, target, levels, internal, width, height));
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tex_sub_image_2d(
        &self,
        _target: u32,
        level: i32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        format: u32,
        ty: u32,
        pixels: &[u8],
    ) {
        // SAFETY: the bytes, read during the call (viewed as `ty`'s array by webgl.js).
        unsafe {
            gl_tex_sub_image_2d(self.context, level, x, y, width, height, format, ty, pixels.as_ptr(), pixels.len())
        };
    }

    /// The page's image `source` (a `<video>`'s frame: the glue's handle) into the bound texture at (x, y),
    /// premultiplied; whether it had one.
    pub(crate) fn tex_sub_image_source(&self, source: u32, x: i32, y: i32) -> bool {
        call!(gl_tex_sub_image_source(self.context, source, x, y)) != 0
    }

    pub(crate) fn tex_parameter(&self, target: u32, pname: u32, value: i32) {
        call!(gl_tex_parameter(self.context, target, pname, value));
    }

    pub(crate) fn pixel_store(&self, pname: u32, value: i32) {
        call!(gl_pixel_store(self.context, pname, value));
    }

    pub(crate) fn generate_mipmap(&self, target: u32) {
        call!(gl_generate_mipmap(self.context, target));
    }

    pub(crate) fn create_sampler(&self) -> u32 {
        call!(gl_create(self.context, SAMPLER))
    }

    pub(crate) fn delete_sampler(&self, name: u32) {
        call!(gl_delete(self.context, SAMPLER, name));
    }

    pub(crate) fn sampler_parameter(&self, sampler: u32, pname: u32, value: i32) {
        call!(gl_sampler_parameter(self.context, sampler, pname, value));
    }

    pub(crate) fn bind_sampler(&self, unit: u32, sampler: u32) {
        call!(gl_bind_sampler(self.context, unit, sampler));
    }

    pub(crate) fn create_framebuffer(&self) -> u32 {
        call!(gl_create(self.context, FRAMEBUFFER))
    }

    pub(crate) fn delete_framebuffer(&self, name: u32) {
        call!(gl_delete(self.context, FRAMEBUFFER, name));
    }

    pub(crate) fn bind_framebuffer(&self, target: u32, framebuffer: u32) {
        call!(gl_bind_framebuffer(self.context, target, framebuffer));
    }

    pub(crate) fn framebuffer_texture_2d(&self, target: u32, attachment: u32, texture: u32, level: i32) {
        call!(gl_framebuffer_texture_2d(self.context, target, attachment, texture, level));
    }

    pub(crate) fn check_framebuffer_status(&self, target: u32) -> u32 {
        call!(gl_check_framebuffer_status(self.context, target))
    }

    pub(crate) fn blit_framebuffer(&self, src: [i32; 4], dst: [i32; 4], mask: u32, filter: u32) {
        let rects = [src[0], src[1], src[2], src[3], dst[0], dst[1], dst[2], dst[3]];
        // SAFETY: eight integers, read during the call.
        unsafe { gl_blit_framebuffer(self.context, rects.as_ptr(), mask, filter) };
    }

    pub(crate) fn invalidate_framebuffer(&self, target: u32, attachment: u32) {
        call!(gl_invalidate_framebuffer(self.context, target, attachment));
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn read_pixels(&self, x: i32, y: i32, width: i32, height: i32, format: u32, ty: u32, out: &mut [u8]) {
        // SAFETY: the bytes, written during the call (viewed as `ty`'s array by webgl.js).
        unsafe { gl_read_pixels(self.context, x, y, width, height, format, ty, out.as_mut_ptr(), out.len()) };
    }

    pub(crate) fn create_buffer(&self) -> u32 {
        call!(gl_create(self.context, BUFFER))
    }

    pub(crate) fn delete_buffer(&self, name: u32) {
        call!(gl_delete(self.context, BUFFER, name));
    }

    pub(crate) fn bind_buffer(&self, target: u32, buffer: u32) {
        call!(gl_bind_buffer(self.context, target, buffer));
    }

    pub(crate) fn buffer_data(&self, target: u32, size: usize, usage: u32) {
        call!(gl_buffer_data(self.context, target, size, usage));
    }

    pub(crate) fn buffer_sub_data(&self, target: u32, offset: usize, data: &[u8]) {
        // SAFETY: the bytes, read during the call.
        unsafe { gl_buffer_sub_data(self.context, target, offset, data.as_ptr(), data.len()) };
    }

    pub(crate) fn bind_buffer_range(&self, target: u32, index: u32, buffer: u32, offset: usize, size: usize) {
        call!(gl_bind_buffer_range(self.context, target, index, buffer, offset, size));
    }

    pub(crate) fn create_vertex_array(&self) -> u32 {
        call!(gl_create(self.context, VERTEX_ARRAY))
    }

    pub(crate) fn delete_vertex_array(&self, name: u32) {
        call!(gl_delete(self.context, VERTEX_ARRAY, name));
    }

    pub(crate) fn bind_vertex_array(&self, array: u32) {
        call!(gl_bind_vertex_array(self.context, array));
    }

    pub(crate) fn enable_vertex_attrib_array(&self, index: u32) {
        call!(gl_enable_vertex_attrib_array(self.context, index));
    }

    pub(crate) fn vertex_attrib_pointer(&self, index: u32, size: i32, ty: u32, stride: i32, offset: usize) {
        call!(gl_vertex_attrib_pointer(self.context, index, size, ty, 0, stride, offset));
    }

    pub(crate) fn vertex_attrib_i_pointer(&self, index: u32, size: i32, ty: u32, stride: i32, offset: usize) {
        call!(gl_vertex_attrib_pointer(self.context, index, size, ty, 1, stride, offset));
    }

    pub(crate) fn vertex_attrib_divisor(&self, index: u32, divisor: u32) {
        call!(gl_vertex_attrib_divisor(self.context, index, divisor));
    }

    pub(crate) fn compile_shader(&self, ty: u32, source: &str) -> Result<u32, String> {
        // SAFETY: the source's bytes, read during the call.
        let shader = unsafe { gl_compile_shader(self.context, ty, source.as_ptr(), source.len()) };
        if shader == 0 {
            return Err(self.get_string(0));
        }
        Ok(shader)
    }

    pub(crate) fn delete_shader(&self, shader: u32) {
        call!(gl_delete(self.context, SHADER, shader));
    }

    pub(crate) fn link_program(&self, vertex: u32, fragment: u32) -> Result<u32, String> {
        let program = call!(gl_link_program(self.context, vertex, fragment));
        if program == 0 {
            return Err(self.get_string(0));
        }
        Ok(program)
    }

    pub(crate) fn delete_program(&self, program: u32) {
        call!(gl_delete(self.context, PROGRAM, program));
    }

    pub(crate) fn use_program(&self, program: u32) {
        call!(gl_use_program(self.context, program));
    }

    pub(crate) fn uniform_blocks(&self, program: u32) -> u32 {
        call!(gl_uniform_blocks(self.context, program))
    }

    /// A uniform's location (-1: none): the glue's handle, kept until [`release_location`](Gl::release_location).
    pub(crate) fn uniform_location(&self, program: u32, name: &str) -> i32 {
        // SAFETY: the name's bytes, read during the call.
        let location = unsafe { gl_uniform_location(self.context, program, name.as_ptr(), name.len()) };
        if location == 0 { -1 } else { location as i32 }
    }

    pub(crate) fn release_location(&self, location: i32) {
        if location > 0 {
            call!(gl_delete(self.context, LOCATION, location as u32));
        }
    }

    pub(crate) fn uniform_1i(&self, location: i32, value: i32) {
        if location > 0 {
            call!(gl_uniform_1i(self.context, location as u32, value));
        }
    }

    pub(crate) fn uniform_block_binding(&self, program: u32, index: u32, binding: u32) {
        call!(gl_uniform_block_binding(self.context, program, index, binding));
    }

    pub(crate) fn draw_arrays_instanced(&self, mode: u32, first: i32, count: i32, instances: i32) {
        call!(gl_draw_arrays_instanced(self.context, mode, first, count, instances));
    }

    pub(crate) fn fence(&self) -> usize {
        call!(gl_fence(self.context)) as usize
    }

    /// Whether a fence signaled (WebGL can't wait: asked, never waited for).
    pub(crate) fn wait_fence(&self, fence: usize, _nanos: u64) -> bool {
        call!(gl_fence_signaled(self.context, fence as u32)) != 0
    }

    pub(crate) fn delete_fence(&self, fence: usize) {
        call!(gl_delete(self.context, SYNC, fence as u32));
    }

    pub(crate) fn flush(&self) {
        call!(gl_flush(self.context));
    }

    pub(crate) fn finish(&self) {
        call!(gl_finish(self.context));
    }
}
