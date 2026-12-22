//! OpenGL ES 3.0 natively: the driver's functions (libGLESv2's, else EGL's `eglGetProcAddress`), looked up once a
//! context is current, called through [`Gl`]'s methods on the thread the context is current on.

#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char, c_void};
use std::marker::PhantomData;

/// The functions' table: each field the C function of its name, whose signature is the field's (gl3.h).
macro_rules! functions {
    ($($field:ident: $name:literal fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Functions {
            $($field: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
        }

        impl Functions {
            /// Each function looked up by `lookup`; the first missing one is the error.
            fn load(lookup: &dyn Fn(&CStr) -> Option<*mut c_void>) -> Result<Functions, String> {
                Ok(Functions {
                    $($field: {
                        let p = lookup($name).ok_or_else(|| format!("OpenGL ES has no {}", $name.to_string_lossy()))?;
                        // SAFETY: the driver's function of that name, whose C signature is the field's (gl3.h); a
                        // function pointer is a pointer's size.
                        unsafe { std::mem::transmute_copy::<*mut c_void, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(&p) }
                    },)*
                })
            }
        }
    };
}

functions! {
    GetError: c"glGetError" fn() -> u32;
    GetIntegerv: c"glGetIntegerv" fn(u32, *mut i32);
    GetString: c"glGetString" fn(u32) -> *const u8;
    GetStringi: c"glGetStringi" fn(u32, u32) -> *const u8;
    Enable: c"glEnable" fn(u32);
    Disable: c"glDisable" fn(u32);
    Viewport: c"glViewport" fn(i32, i32, i32, i32);
    Scissor: c"glScissor" fn(i32, i32, i32, i32);
    ClearColor: c"glClearColor" fn(f32, f32, f32, f32);
    Clear: c"glClear" fn(u32);
    ColorMask: c"glColorMask" fn(u8, u8, u8, u8);
    BlendFuncSeparate: c"glBlendFuncSeparate" fn(u32, u32, u32, u32);
    BlendEquationSeparate: c"glBlendEquationSeparate" fn(u32, u32);
    GenTextures: c"glGenTextures" fn(i32, *mut u32);
    DeleteTextures: c"glDeleteTextures" fn(i32, *const u32);
    ActiveTexture: c"glActiveTexture" fn(u32);
    BindTexture: c"glBindTexture" fn(u32, u32);
    TexStorage2D: c"glTexStorage2D" fn(u32, i32, u32, i32, i32);
    TexSubImage2D: c"glTexSubImage2D" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
    TexParameteri: c"glTexParameteri" fn(u32, u32, i32);
    PixelStorei: c"glPixelStorei" fn(u32, i32);
    GenerateMipmap: c"glGenerateMipmap" fn(u32);
    GenSamplers: c"glGenSamplers" fn(i32, *mut u32);
    DeleteSamplers: c"glDeleteSamplers" fn(i32, *const u32);
    SamplerParameteri: c"glSamplerParameteri" fn(u32, u32, i32);
    BindSampler: c"glBindSampler" fn(u32, u32);
    GenFramebuffers: c"glGenFramebuffers" fn(i32, *mut u32);
    DeleteFramebuffers: c"glDeleteFramebuffers" fn(i32, *const u32);
    BindFramebuffer: c"glBindFramebuffer" fn(u32, u32);
    FramebufferTexture2D: c"glFramebufferTexture2D" fn(u32, u32, u32, u32, i32);
    CheckFramebufferStatus: c"glCheckFramebufferStatus" fn(u32) -> u32;
    BlitFramebuffer: c"glBlitFramebuffer" fn(i32, i32, i32, i32, i32, i32, i32, i32, u32, u32);
    InvalidateFramebuffer: c"glInvalidateFramebuffer" fn(u32, i32, *const u32);
    ReadPixels: c"glReadPixels" fn(i32, i32, i32, i32, u32, u32, *mut c_void);
    CopyTexSubImage2D: c"glCopyTexSubImage2D" fn(u32, i32, i32, i32, i32, i32, i32, i32);
    GenBuffers: c"glGenBuffers" fn(i32, *mut u32);
    DeleteBuffers: c"glDeleteBuffers" fn(i32, *const u32);
    BindBuffer: c"glBindBuffer" fn(u32, u32);
    BufferData: c"glBufferData" fn(u32, isize, *const c_void, u32);
    BufferSubData: c"glBufferSubData" fn(u32, isize, isize, *const c_void);
    BindBufferRange: c"glBindBufferRange" fn(u32, u32, u32, isize, isize);
    GenVertexArrays: c"glGenVertexArrays" fn(i32, *mut u32);
    DeleteVertexArrays: c"glDeleteVertexArrays" fn(i32, *const u32);
    BindVertexArray: c"glBindVertexArray" fn(u32);
    EnableVertexAttribArray: c"glEnableVertexAttribArray" fn(u32);
    VertexAttribPointer: c"glVertexAttribPointer" fn(u32, i32, u32, u8, i32, *const c_void);
    VertexAttribIPointer: c"glVertexAttribIPointer" fn(u32, i32, u32, i32, *const c_void);
    VertexAttribDivisor: c"glVertexAttribDivisor" fn(u32, u32);
    CreateShader: c"glCreateShader" fn(u32) -> u32;
    ShaderSource: c"glShaderSource" fn(u32, i32, *const *const c_char, *const i32);
    CompileShader: c"glCompileShader" fn(u32);
    GetShaderiv: c"glGetShaderiv" fn(u32, u32, *mut i32);
    GetShaderInfoLog: c"glGetShaderInfoLog" fn(u32, i32, *mut i32, *mut c_char);
    DeleteShader: c"glDeleteShader" fn(u32);
    CreateProgram: c"glCreateProgram" fn() -> u32;
    AttachShader: c"glAttachShader" fn(u32, u32);
    LinkProgram: c"glLinkProgram" fn(u32);
    GetProgramiv: c"glGetProgramiv" fn(u32, u32, *mut i32);
    GetProgramInfoLog: c"glGetProgramInfoLog" fn(u32, i32, *mut i32, *mut c_char);
    DeleteProgram: c"glDeleteProgram" fn(u32);
    UseProgram: c"glUseProgram" fn(u32);
    GetUniformLocation: c"glGetUniformLocation" fn(u32, *const c_char) -> i32;
    Uniform1i: c"glUniform1i" fn(i32, i32);
    UniformBlockBinding: c"glUniformBlockBinding" fn(u32, u32, u32);
    DrawArraysInstanced: c"glDrawArraysInstanced" fn(u32, i32, i32, i32);
    FenceSync: c"glFenceSync" fn(u32, u32) -> *mut c_void;
    ClientWaitSync: c"glClientWaitSync" fn(*mut c_void, u32, u64) -> u32;
    DeleteSync: c"glDeleteSync" fn(*mut c_void);
    Flush: c"glFlush" fn();
    Finish: c"glFinish" fn();
}

const COMPILE_STATUS: u32 = 0x8B81;
const LINK_STATUS: u32 = 0x8B82;
const INFO_LOG_LENGTH: u32 = 0x8B84;

/// A GL call of the table's. Every one is made on the thread whose current context the table was looked up with
/// ([`Gl`] isn't `Send`), with plain values GL checks itself (a wrong one is a GL error, not undefined behaviour);
/// the calls that take pointers are written out where they are, each saying why its pointers hold.
macro_rules! gl {
    ($self:ident.$f:ident($($arg:expr),* $(,)?)) => {
        // SAFETY: as the macro says: the context is current on this thread, the arguments plain values.
        unsafe { ($self.f.$f)($($arg),*) }
    };
}

/// OpenGL ES 3.0 on the context current on this thread when it was made.
pub(crate) struct Gl {
    f: Functions,
    extensions: Vec<String>,
    // (Its context is current on this thread only.)
    _thread: PhantomData<*const ()>,
}

impl Gl {
    /// The functions of the context current on this thread: from `library` (libGLESv2's symbols), else through
    /// `proc_address` (eglGetProcAddress).
    pub(crate) fn load(
        library: &dyn Fn(&CStr) -> Option<*mut c_void>,
        proc_address: &dyn Fn(&CStr) -> Option<*mut c_void>,
    ) -> Result<Gl, String> {
        let f = Functions::load(&|name| library(name).or_else(|| proc_address(name)))?;
        let mut gl = Gl { f, extensions: Vec::new(), _thread: PhantomData };
        let count = gl.get_integer(super::NUM_EXTENSIONS).max(0) as u32;
        gl.extensions = (0..count)
            .filter_map(|i| {
                let p = gl!(gl.GetStringi(super::EXTENSIONS, i));
                // SAFETY: GL's string (NUL-terminated, alive with the context), copied at once.
                (!p.is_null()).then(|| unsafe { CStr::from_ptr(p.cast()) }.to_string_lossy().into_owned())
            })
            .collect();
        Ok(gl)
    }

    /// Whether the context has the extension (`EXT_color_buffer_float`).
    pub(crate) fn has_extension(&self, name: &str) -> bool {
        self.extensions.iter().any(|e| e == name)
    }

    /// Asks for an extension's features by WebGL's name (`EXT_color_buffer_float`, WebGL's `getExtension`):
    /// natively they are on where the driver has them (named `GL_EXT_…`).
    pub(crate) fn enable_extension(&self, name: &str) -> bool {
        self.has_extension(&format!("GL_{name}"))
    }

    pub(crate) fn get_error(&self) -> u32 {
        gl!(self.GetError())
    }

    pub(crate) fn get_integer(&self, pname: u32) -> i32 {
        let mut value = 0;
        // SAFETY: the context is current; GL writes one integer for the single-valued names asked here.
        unsafe { (self.f.GetIntegerv)(pname, &mut value) };
        value
    }

    pub(crate) fn get_string(&self, name: u32) -> String {
        let p = gl!(self.GetString(name));
        if p.is_null() {
            return String::new();
        }
        // SAFETY: GL's string (NUL-terminated, alive with the context), copied at once.
        unsafe { CStr::from_ptr(p.cast()) }.to_string_lossy().into_owned()
    }

    pub(crate) fn enable(&self, cap: u32) {
        gl!(self.Enable(cap));
    }

    pub(crate) fn disable(&self, cap: u32) {
        gl!(self.Disable(cap));
    }

    pub(crate) fn viewport(&self, x: i32, y: i32, width: i32, height: i32) {
        gl!(self.Viewport(x, y, width, height));
    }

    pub(crate) fn scissor(&self, x: i32, y: i32, width: i32, height: i32) {
        gl!(self.Scissor(x, y, width, height));
    }

    pub(crate) fn clear_color(&self, r: f32, g: f32, b: f32, a: f32) {
        gl!(self.ClearColor(r, g, b, a));
    }

    pub(crate) fn clear(&self, mask: u32) {
        gl!(self.Clear(mask));
    }

    pub(crate) fn color_mask(&self, on: bool) {
        let v = u8::from(on);
        gl!(self.ColorMask(v, v, v, v));
    }

    /// Only alpha written (on) or every channel.
    pub(crate) fn alpha_mask(&self, only_alpha: bool) {
        let c = u8::from(!only_alpha);
        gl!(self.ColorMask(c, c, c, 1));
    }

    /// The blend unit's factors (source and destination color, source and destination alpha) and equations.
    pub(crate) fn blend(&self, factors: [u32; 4], color: u32, alpha: u32) {
        gl!(self.BlendFuncSeparate(factors[0], factors[1], factors[2], factors[3]));
        gl!(self.BlendEquationSeparate(color, alpha));
    }

    pub(crate) fn create_texture(&self) -> u32 {
        let mut name = 0;
        // SAFETY: the context is current; GL writes one name.
        unsafe { (self.f.GenTextures)(1, &mut name) };
        name
    }

    pub(crate) fn delete_texture(&self, name: u32) {
        // SAFETY: the context is current; GL reads one name.
        unsafe { (self.f.DeleteTextures)(1, &name) };
    }

    pub(crate) fn active_texture(&self, unit: u32) {
        gl!(self.ActiveTexture(super::TEXTURE0 + unit));
    }

    pub(crate) fn bind_texture(&self, target: u32, texture: u32) {
        gl!(self.BindTexture(target, texture));
    }

    pub(crate) fn tex_storage_2d(&self, target: u32, levels: i32, internal: u32, width: i32, height: i32) {
        gl!(self.TexStorage2D(target, levels, internal, width, height));
    }

    /// Texels into a region of the bound texture's `level` (rows as the unpack state says).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tex_sub_image_2d(
        &self,
        target: u32,
        level: i32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        format: u32,
        ty: u32,
        pixels: &[u8],
    ) {
        // SAFETY: the context is current; the caller sized `pixels` for the region as the unpack state reads it
        // (rows of UNPACK_ROW_LENGTH texels, the last one whole), which GL reads during the call only.
        unsafe { (self.f.TexSubImage2D)(target, level, x, y, width, height, format, ty, pixels.as_ptr().cast()) };
    }

    pub(crate) fn tex_parameter(&self, target: u32, pname: u32, value: i32) {
        gl!(self.TexParameteri(target, pname, value));
    }

    pub(crate) fn pixel_store(&self, pname: u32, value: i32) {
        gl!(self.PixelStorei(pname, value));
    }

    pub(crate) fn generate_mipmap(&self, target: u32) {
        gl!(self.GenerateMipmap(target));
    }

    pub(crate) fn create_sampler(&self) -> u32 {
        let mut name = 0;
        // SAFETY: the context is current; GL writes one name.
        unsafe { (self.f.GenSamplers)(1, &mut name) };
        name
    }

    pub(crate) fn delete_sampler(&self, name: u32) {
        // SAFETY: the context is current; GL reads one name.
        unsafe { (self.f.DeleteSamplers)(1, &name) };
    }

    pub(crate) fn sampler_parameter(&self, sampler: u32, pname: u32, value: i32) {
        gl!(self.SamplerParameteri(sampler, pname, value));
    }

    pub(crate) fn bind_sampler(&self, unit: u32, sampler: u32) {
        gl!(self.BindSampler(unit, sampler));
    }

    pub(crate) fn create_framebuffer(&self) -> u32 {
        let mut name = 0;
        // SAFETY: the context is current; GL writes one name.
        unsafe { (self.f.GenFramebuffers)(1, &mut name) };
        name
    }

    pub(crate) fn delete_framebuffer(&self, name: u32) {
        // SAFETY: the context is current; GL reads one name.
        unsafe { (self.f.DeleteFramebuffers)(1, &name) };
    }

    pub(crate) fn bind_framebuffer(&self, target: u32, framebuffer: u32) {
        gl!(self.BindFramebuffer(target, framebuffer));
    }

    pub(crate) fn framebuffer_texture_2d(&self, target: u32, attachment: u32, texture: u32, level: i32) {
        gl!(self.FramebufferTexture2D(target, attachment, super::TEXTURE_2D, texture, level));
    }

    pub(crate) fn check_framebuffer_status(&self, target: u32) -> u32 {
        gl!(self.CheckFramebufferStatus(target))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn blit_framebuffer(&self, src: [i32; 4], dst: [i32; 4], mask: u32, filter: u32) {
        gl!(self.BlitFramebuffer(src[0], src[1], src[2], src[3], dst[0], dst[1], dst[2], dst[3], mask, filter));
    }

    pub(crate) fn invalidate_framebuffer(&self, target: u32, attachment: u32) {
        // SAFETY: the context is current; GL reads one attachment.
        unsafe { (self.f.InvalidateFramebuffer)(target, 1, &attachment) };
    }

    /// The read framebuffer's pixels of a region into `out` (as the pack state writes them).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn read_pixels(&self, x: i32, y: i32, width: i32, height: i32, format: u32, ty: u32, out: &mut [u8]) {
        // SAFETY: the context is current; the caller sized `out` for the region in `format` and `ty` with the pack
        // state's rows (PACK_ALIGNMENT 1), which GL writes during the call only.
        unsafe { (self.f.ReadPixels)(x, y, width, height, format, ty, out.as_mut_ptr().cast()) };
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn copy_tex_sub_image_2d(&self, x: i32, y: i32, sx: i32, sy: i32, width: i32, height: i32) {
        gl!(self.CopyTexSubImage2D(super::TEXTURE_2D, 0, x, y, sx, sy, width, height));
    }

    pub(crate) fn create_buffer(&self) -> u32 {
        let mut name = 0;
        // SAFETY: the context is current; GL writes one name.
        unsafe { (self.f.GenBuffers)(1, &mut name) };
        name
    }

    pub(crate) fn delete_buffer(&self, name: u32) {
        // SAFETY: the context is current; GL reads one name.
        unsafe { (self.f.DeleteBuffers)(1, &name) };
    }

    pub(crate) fn bind_buffer(&self, target: u32, buffer: u32) {
        gl!(self.BindBuffer(target, buffer));
    }

    /// The bound buffer's storage, `size` bytes undefined.
    pub(crate) fn buffer_data(&self, target: u32, size: usize, usage: u32) {
        gl!(self.BufferData(target, size as isize, std::ptr::null(), usage));
    }

    pub(crate) fn buffer_sub_data(&self, target: u32, offset: usize, data: &[u8]) {
        // SAFETY: the context is current; GL copies `data` (its length given) during the call.
        unsafe { (self.f.BufferSubData)(target, offset as isize, data.len() as isize, data.as_ptr().cast()) };
    }

    pub(crate) fn bind_buffer_range(&self, target: u32, index: u32, buffer: u32, offset: usize, size: usize) {
        gl!(self.BindBufferRange(target, index, buffer, offset as isize, size as isize));
    }

    pub(crate) fn create_vertex_array(&self) -> u32 {
        let mut name = 0;
        // SAFETY: the context is current; GL writes one name.
        unsafe { (self.f.GenVertexArrays)(1, &mut name) };
        name
    }

    pub(crate) fn delete_vertex_array(&self, name: u32) {
        // SAFETY: the context is current; GL reads one name.
        unsafe { (self.f.DeleteVertexArrays)(1, &name) };
    }

    pub(crate) fn bind_vertex_array(&self, array: u32) {
        gl!(self.BindVertexArray(array));
    }

    pub(crate) fn enable_vertex_attrib_array(&self, index: u32) {
        gl!(self.EnableVertexAttribArray(index));
    }

    /// An attribute of floats at `offset` in the bound array buffer (an offset, not a pointer: a buffer is bound).
    pub(crate) fn vertex_attrib_pointer(&self, index: u32, size: i32, ty: u32, stride: i32, offset: usize) {
        gl!(self.VertexAttribPointer(index, size, ty, 0, stride, offset as *const c_void));
    }

    /// An attribute of integers at `offset` in the bound array buffer.
    pub(crate) fn vertex_attrib_i_pointer(&self, index: u32, size: i32, ty: u32, stride: i32, offset: usize) {
        gl!(self.VertexAttribIPointer(index, size, ty, stride, offset as *const c_void));
    }

    pub(crate) fn vertex_attrib_divisor(&self, index: u32, divisor: u32) {
        gl!(self.VertexAttribDivisor(index, divisor));
    }

    /// A shader of `source` compiled: its name, or its info log.
    pub(crate) fn compile_shader(&self, ty: u32, source: &str) -> Result<u32, String> {
        let shader = gl!(self.CreateShader(ty));
        if shader == 0 {
            return Err("glCreateShader failed".into());
        }
        let pointer = source.as_ptr().cast::<c_char>();
        let length = source.len() as i32;
        // SAFETY: the context is current; one string, its pointer and length valid during the call (GL copies it).
        unsafe { (self.f.ShaderSource)(shader, 1, &pointer, &length) };
        gl!(self.CompileShader(shader));
        let mut ok = 0;
        // SAFETY: the context is current; GL writes one integer.
        unsafe { (self.f.GetShaderiv)(shader, COMPILE_STATUS, &mut ok) };
        if ok != 0 {
            return Ok(shader);
        }
        let mut length = 0;
        // SAFETY: as above.
        unsafe { (self.f.GetShaderiv)(shader, INFO_LOG_LENGTH, &mut length) };
        let mut log = vec![0u8; length.max(1) as usize];
        // SAFETY: the context is current; GL writes at most `log.len()` bytes into it.
        unsafe { (self.f.GetShaderInfoLog)(shader, log.len() as i32, std::ptr::null_mut(), log.as_mut_ptr().cast()) };
        gl!(self.DeleteShader(shader));
        Err(String::from_utf8_lossy(&log).trim_end_matches('\0').trim().to_string())
    }

    pub(crate) fn delete_shader(&self, shader: u32) {
        gl!(self.DeleteShader(shader));
    }

    /// A program of the two shaders linked: its name, or its info log.
    pub(crate) fn link_program(&self, vertex: u32, fragment: u32) -> Result<u32, String> {
        let program = gl!(self.CreateProgram());
        if program == 0 {
            return Err("glCreateProgram failed".into());
        }
        gl!(self.AttachShader(program, vertex));
        gl!(self.AttachShader(program, fragment));
        gl!(self.LinkProgram(program));
        let mut ok = 0;
        // SAFETY: the context is current; GL writes one integer.
        unsafe { (self.f.GetProgramiv)(program, LINK_STATUS, &mut ok) };
        if ok != 0 {
            return Ok(program);
        }
        let mut length = 0;
        // SAFETY: as above.
        unsafe { (self.f.GetProgramiv)(program, INFO_LOG_LENGTH, &mut length) };
        let mut log = vec![0u8; length.max(1) as usize];
        // SAFETY: the context is current; GL writes at most `log.len()` bytes into it.
        unsafe { (self.f.GetProgramInfoLog)(program, log.len() as i32, std::ptr::null_mut(), log.as_mut_ptr().cast()) };
        gl!(self.DeleteProgram(program));
        Err(String::from_utf8_lossy(&log).trim_end_matches('\0').trim().to_string())
    }

    pub(crate) fn delete_program(&self, program: u32) {
        gl!(self.DeleteProgram(program));
    }

    pub(crate) fn use_program(&self, program: u32) {
        gl!(self.UseProgram(program));
    }

    /// The program's count of active uniform blocks.
    pub(crate) fn uniform_blocks(&self, program: u32) -> u32 {
        let mut count = 0;
        // SAFETY: the context is current; GL writes one integer.
        unsafe { (self.f.GetProgramiv)(program, super::ACTIVE_UNIFORM_BLOCKS, &mut count) };
        count.max(0) as u32
    }

    /// A uniform's location (-1: the program has none of that name).
    pub(crate) fn uniform_location(&self, program: u32, name: &str) -> i32 {
        let Ok(name) = CString::new(name) else { return -1 };
        // SAFETY: the context is current; a NUL-terminated name, read during the call.
        unsafe { (self.f.GetUniformLocation)(program, name.as_ptr()) }
    }

    /// (A location is GL's number: nothing to let go of.)
    pub(crate) fn release_location(&self, _location: i32) {}

    pub(crate) fn uniform_1i(&self, location: i32, value: i32) {
        gl!(self.Uniform1i(location, value));
    }

    pub(crate) fn uniform_block_binding(&self, program: u32, index: u32, binding: u32) {
        gl!(self.UniformBlockBinding(program, index, binding));
    }

    pub(crate) fn draw_arrays_instanced(&self, mode: u32, first: i32, count: i32, instances: i32) {
        gl!(self.DrawArraysInstanced(mode, first, count, instances));
    }

    /// A fence after what was recorded so far (0: none could be made).
    pub(crate) fn fence(&self) -> usize {
        gl!(self.FenceSync(super::SYNC_GPU_COMMANDS_COMPLETE, 0)) as usize
    }

    /// Waits up to `nanos` for a fence; whether the wait is over (signaled, or failed: a wait that failed —
    /// GL_WAIT_FAILED, no context current — never ends by waiting again).
    pub(crate) fn wait_fence(&self, fence: usize, nanos: u64) -> bool {
        let r = gl!(self.ClientWaitSync(fence as *mut c_void, super::SYNC_FLUSH_COMMANDS_BIT, nanos));
        r != super::TIMEOUT_EXPIRED
    }

    pub(crate) fn delete_fence(&self, fence: usize) {
        gl!(self.DeleteSync(fence as *mut c_void));
    }

    pub(crate) fn flush(&self) {
        gl!(self.Flush());
    }

    pub(crate) fn finish(&self) {
        gl!(self.Finish());
    }

    /// Whether the context was lost (natively: EGL tells, as a swap fails).
    pub(crate) fn context_lost(&self) -> bool {
        false
    }
}
