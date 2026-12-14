//! (Linux) mpv's OpenGL renderer drawing frames for KompozR, on an EGL context without a window:
//!
//! - into dmabufs (`dmabuf`): GL textures exported as dmabufs (`EGL_MESA_image_dma_buf_export`) on the renderer's
//!   own GPU (the EGL device of its DRM render node), in a format and modifier KompozR's renderer imports — mpv's
//!   picture never leaves the GPU (its hardware decoding, its scalers, KompozR compositing it as any content);
//! - else read back (`glReadPixels`) into memory the renderer uploads: one copy, still mpv's GPU decoding and
//!   scaling (any GPU's EGL, Mesa's software one included).

use crate::egl::{self, Context, EGLDevice, EGLDisplay, EGLImage};
use crate::ffi::{self, mpv_opengl_fbo, mpv_opengl_init_params, mpv_render_param};
use crate::render::{Drawn, Placement, Pool, Shared, Target, aligned_stride, memory_frame, next_buffer_id, rgb_color};
use kompoz_graphics::video::{DmaBufPlane, GpuVideoFrame, VideoBuffer, VideoPixelFormat, drm, video_imports};
use std::ffi::{CStr, c_void};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A dmabuf's descriptors, closed when the last frame holding them is let go of.
struct Fds(#[allow(dead_code)] Vec<OwnedFd>);

/// A texture mpv draws into, exported as a dmabuf.
struct Buffer {
    texture: u32,
    framebuffer: u32,
    image: EGLImage,
    fds: Arc<Fds>,
    planes: Vec<DmaBufPlane>,
    fourcc: u32,
    modifier: u64,
    id: u64,
    busy: Arc<AtomicBool>,
}

/// How many dmabufs a target draws into in turn (one shown, one on its way, one drawn).
const BUFFERS: usize = 3;

pub(crate) struct FramesTarget {
    ctx: Context,
    dmabuf: bool,
    shared: Arc<Shared>,
    init: mpv_opengl_init_params,
    buffers: Vec<Buffer>,
    size: (i32, i32),
    /// A read back's texture and framebuffer, and their size.
    plain: Option<(u32, u32, i32, i32)>,
    pool: Pool,
    flip: i32,
    fbo: mpv_opengl_fbo,
}

/// The renderer's GPU's EGL device (by its DRM render node), if EGL can tell.
fn renderer_device(egl: &egl::Egl) -> Option<EGLDevice> {
    let (major, minor) = video_imports().drm_render_node?;
    let (query, string) = (egl.QueryDevicesEXT?, egl.QueryDeviceStringEXT?);
    let mut devices: [EGLDevice; 16] = [std::ptr::null_mut(); 16];
    let mut count = 0;
    // SAFETY: room for 16 devices.
    if unsafe { query(16, devices.as_mut_ptr(), &mut count) } == 0 {
        return None;
    }
    devices[..count.clamp(0, 16) as usize].iter().copied().find(|&device| {
        // SAFETY: a device EGL gave; its string EGL's.
        let path = unsafe { string(device, egl::EGL_DRM_RENDER_NODE_FILE_EXT) };
        if path.is_null() {
            return false;
        }
        // SAFETY: as above.
        let path = unsafe { CStr::from_ptr(path) };
        // SAFETY: a zeroed stat buffer stat fills.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: a NUL-terminated path and a stat buffer.
        if unsafe { libc::stat(path.as_ptr(), &mut st) } != 0 {
            return false;
        }
        i64::from(libc::major(st.st_rdev)) == major && i64::from(libc::minor(st.st_rdev)) == minor
    })
}

/// A display on the renderer's GPU, else (`any`) one without a window system, else the first device's.
fn display(egl: &egl::Egl, any: bool) -> Result<EGLDisplay, String> {
    let get = egl.GetPlatformDisplayEXT.ok_or("EGL has no eglGetPlatformDisplayEXT")?;
    let none = [egl::EGL_NONE];
    if let Some(device) = renderer_device(egl) {
        // SAFETY: a device EGL gave.
        let d = unsafe { get(egl::EGL_PLATFORM_DEVICE_EXT, device, none.as_ptr()) };
        if !d.is_null() {
            return Ok(d);
        }
    }
    if !any {
        return Err("no EGL device of the renderer's GPU".into());
    }
    // SAFETY: Mesa's surfaceless platform takes the default display.
    let d = unsafe { get(egl::EGL_PLATFORM_SURFACELESS_MESA, std::ptr::null_mut(), none.as_ptr()) };
    if !d.is_null() {
        return Ok(d);
    }
    let (query, mut devices, mut count) = (egl.QueryDevicesEXT.ok_or("no EGL display")?, [std::ptr::null_mut(); 1], 0);
    // SAFETY: room for one device.
    if unsafe { query(1, devices.as_mut_ptr(), &mut count) } != 0 && count > 0 {
        // SAFETY: a device EGL gave.
        let d = unsafe { get(egl::EGL_PLATFORM_DEVICE_EXT, devices[0], none.as_ptr()) };
        if !d.is_null() {
            return Ok(d);
        }
    }
    Err("no EGL display".into())
}

/// Whether KompozR's renderer imports dmabufs of this format and modifier as RGBA.
fn imported(fourcc: u32, modifier: u64) -> bool {
    video_imports().dmabuf_formats.contains(&(fourcc, modifier)) && drm::fits(fourcc, VideoPixelFormat::Rgba8)
}

impl FramesTarget {
    /// A target drawing into dmabufs (`dmabuf`) or read back, on this thread; why not where it can't.
    pub(crate) fn new(dmabuf: bool, shared: Arc<Shared>) -> Result<FramesTarget, String> {
        FramesTarget::open(dmabuf, shared, true)
    }

    /// The same, the renderer's imports checked (`check`) or not (a test's look at what the driver exports).
    pub(crate) fn open(dmabuf: bool, shared: Arc<Shared>, check: bool) -> Result<FramesTarget, String> {
        let what = if dmabuf { "OpenGL into dmabufs" } else { "OpenGL read back" };
        let egl = egl::egl().map_err(|e| format!("{what}: {e}"))?;
        if check && dmabuf && video_imports().dmabuf_formats.is_empty() {
            return Err(format!("{what}: the renderer imports no dmabufs"));
        }
        let display = display(egl, !dmabuf).map_err(|e| format!("{what}: {e}"))?;
        let mut ctx = Context::new(egl, display, false).map_err(|e| format!("{what}: {e}"))?;
        ctx.make_current(std::ptr::null_mut()).map_err(|e| format!("{what}: {e}"))?;
        let target = FramesTarget {
            ctx,
            dmabuf,
            shared,
            init: mpv_opengl_init_params {
                get_proc_address: Some(egl::get_proc_address),
                get_proc_address_ctx: std::ptr::null_mut(),
            },
            buffers: Vec::new(),
            size: (0, 0),
            plain: None,
            pool: Pool::new(),
            flip: 0,
            fbo: mpv_opengl_fbo { fbo: 0, w: 0, h: 0, internal_format: 0 },
        };
        if dmabuf {
            let ok = ["EGL_MESA_image_dma_buf_export", "EGL_KHR_gl_texture_2D_image"]
                .iter()
                .all(|e| Context::has_extension(egl, target.ctx.display, e));
            if !ok || egl.CreateImageKHR.is_none() || egl.ExportDMABUFImageMESA.is_none() {
                return Err(format!("{what}: EGL can't export textures as dmabufs"));
            }
            // (one exported to see that the renderer imports what this driver gives)
            if !check {
                return Ok(target);
            }
            let (fourcc, modifier) = target.exported_format(64, 64).map_err(|e| format!("{what}: {e}"))?;
            if !imported(fourcc, modifier) {
                return Err(format!(
                    "{what}: the renderer doesn't import the driver's format ({fourcc:#x}, modifier {modifier:#x})"
                ));
            }
        }
        Ok(target)
    }

    /// The DRM format and modifier this driver exports a texture of this size in (the modifier may depend on the
    /// size: Intel's compression, for one).
    pub(crate) fn exported_format(&self, w: i32, h: i32) -> Result<(u32, u64), String> {
        let probe = self.buffer(w, h)?;
        let format = (probe.fourcc, probe.modifier);
        self.free(probe);
        Ok(format)
    }

    /// A texture of this size and its framebuffer.
    fn texture(&self, w: i32, h: i32) -> Result<(u32, u32), String> {
        let gl = self.ctx.gl();
        let (mut texture, mut framebuffer) = (0u32, 0u32);
        // SAFETY: GL calls with the context current on this thread; the texture's storage allocated, not filled.
        unsafe {
            while (gl.GetError)() != 0 {}
            (gl.GenTextures)(1, &mut texture);
            (gl.BindTexture)(egl::GL_TEXTURE_2D, texture);
            (gl.TexParameteri)(egl::GL_TEXTURE_2D, egl::GL_TEXTURE_MIN_FILTER, egl::GL_LINEAR);
            (gl.TexParameteri)(egl::GL_TEXTURE_2D, egl::GL_TEXTURE_MAG_FILTER, egl::GL_LINEAR);
            (gl.TexImage2D)(
                egl::GL_TEXTURE_2D,
                0,
                egl::GL_RGBA8 as i32,
                w,
                h,
                0,
                egl::GL_RGBA,
                egl::GL_UNSIGNED_BYTE,
                std::ptr::null(),
            );
            (gl.BindTexture)(egl::GL_TEXTURE_2D, 0);
            (gl.GenFramebuffers)(1, &mut framebuffer);
            (gl.BindFramebuffer)(egl::GL_FRAMEBUFFER, framebuffer);
            (gl.FramebufferTexture2D)(egl::GL_FRAMEBUFFER, egl::GL_COLOR_ATTACHMENT0, egl::GL_TEXTURE_2D, texture, 0);
            let status = (gl.CheckFramebufferStatus)(egl::GL_FRAMEBUFFER);
            (gl.BindFramebuffer)(egl::GL_FRAMEBUFFER, 0);
            if status != egl::GL_FRAMEBUFFER_COMPLETE {
                let error = (gl.GetError)();
                (gl.DeleteFramebuffers)(1, &framebuffer);
                (gl.DeleteTextures)(1, &texture);
                return Err(format!("an incomplete framebuffer (status {status:#x}, GL error {error:#x})"));
            }
        }
        Ok((texture, framebuffer))
    }

    /// A texture of this size exported as a dmabuf.
    fn buffer(&self, w: i32, h: i32) -> Result<Buffer, String> {
        let egl = self.ctx.egl;
        let (texture, framebuffer) = self.texture(w, h)?;
        let fail = |why: String| {
            let gl = self.ctx.gl();
            // SAFETY: the objects made above, on this thread.
            unsafe {
                (gl.DeleteFramebuffers)(1, &framebuffer);
                (gl.DeleteTextures)(1, &texture);
            }
            Err(why)
        };
        let (Some(create), Some(query), Some(export)) =
            (egl.CreateImageKHR, egl.ExportDMABUFImageQueryMESA, egl.ExportDMABUFImageMESA)
        else {
            return fail("no dmabuf export".into());
        };
        let none = [egl::EGL_NONE];
        // SAFETY: the context's texture, named as EGL_KHR_gl_texture_2D_image asks.
        let image = unsafe {
            create(
                self.ctx.display,
                self.ctx.context,
                egl::EGL_GL_TEXTURE_2D,
                texture as usize as *mut c_void,
                none.as_ptr(),
            )
        };
        if image.is_null() {
            return fail("eglCreateImage of a texture failed".into());
        }
        let (mut fourcc, mut planes, mut modifiers) = (0i32, 0i32, [0u64; 4]);
        // SAFETY: an image of this display; room for its modifiers (one per plane, at most 4).
        let queried = unsafe { query(self.ctx.display, image, &mut fourcc, &mut planes, modifiers.as_mut_ptr()) };
        let (mut fds, mut strides, mut offsets) = ([-1i32; 4], [0i32; 4], [0i32; 4]);
        // SAFETY: as above; room for 4 planes' descriptors, strides and offsets.
        let exported = queried != 0
            && (1..=4).contains(&planes)
            && unsafe { export(self.ctx.display, image, fds.as_mut_ptr(), strides.as_mut_ptr(), offsets.as_mut_ptr()) }
                != 0;
        let n = planes.clamp(0, 4) as usize;
        // SAFETY: the descriptors the export opened for us (each owned once; -1 skipped).
        let owned: Vec<OwnedFd> =
            fds[..n].iter().filter(|&&fd| fd >= 0).map(|&fd| unsafe { OwnedFd::from_raw_fd(fd) }).collect();
        if !exported || owned.len() != n {
            if let Some(destroy) = egl.DestroyImageKHR {
                // SAFETY: the image made above.
                unsafe { destroy(self.ctx.display, image) };
            }
            return fail("the texture couldn't be exported as a dmabuf".into());
        }
        let planes = (0..n)
            .map(|i| DmaBufPlane { fd: owned[i].as_raw_fd(), offset: offsets[i] as u64, stride: strides[i] as u64 })
            .collect();
        Ok(Buffer {
            texture,
            framebuffer,
            image,
            fds: Arc::new(Fds(owned)),
            planes,
            fourcc: fourcc as u32,
            modifier: modifiers[0],
            id: next_buffer_id(),
            busy: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Lets go of a buffer's GL objects (its dmabuf stays while a frame of it does).
    fn free(&self, buffer: Buffer) {
        let gl = self.ctx.gl();
        // SAFETY: the buffer's objects, made on this thread, released once.
        unsafe {
            (gl.DeleteFramebuffers)(1, &buffer.framebuffer);
            (gl.DeleteTextures)(1, &buffer.texture);
            if let Some(destroy) = self.ctx.egl.DestroyImageKHR {
                destroy(self.ctx.display, buffer.image);
            }
        }
    }

    /// The parameters of a draw into `framebuffer` of this size (pointing into the target).
    fn params(&mut self, framebuffer: u32, w: i32, h: i32) -> [mpv_render_param; 3] {
        self.fbo = mpv_opengl_fbo { fbo: framebuffer as i32, w, h, internal_format: egl::GL_RGBA8 as i32 };
        // (rows top first, what KompozR's renderer reads: mpv draws into an FBO unflipped — its picture's top row
        // GL's row 0, the first in the texture's memory and in what glReadPixels returns; flipped is for a
        // window's framebuffer, whose row 0 is its bottom)
        self.flip = 0;
        [
            mpv_render_param {
                type_: ffi::MPV_RENDER_PARAM_OPENGL_FBO,
                data: (&mut self.fbo as *mut mpv_opengl_fbo).cast(),
            },
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_FLIP_Y, data: (&mut self.flip as *mut i32).cast() },
            mpv_render_param::END,
        ]
    }

    fn draw_dmabuf(&mut self, w: i32, h: i32, render: &mut dyn FnMut(&mut [mpv_render_param]) -> bool) -> Drawn {
        if self.size != (w, h) {
            for buffer in std::mem::take(&mut self.buffers) {
                self.free(buffer);
            }
            let mut failed = None;
            for _ in 0..BUFFERS {
                match self.buffer(w, h) {
                    Ok(b) if imported(b.fourcc, b.modifier) => self.buffers.push(b),
                    Ok(b) => {
                        failed = Some(format!(
                            "the renderer doesn't import the driver's format at {w}×{h} ({:#x}, modifier {:#x})",
                            b.fourcc, b.modifier
                        ));
                        self.free(b);
                        break;
                    }
                    Err(e) => {
                        failed = Some(e);
                        break;
                    }
                }
            }
            self.size = (w, h);
            if let Some(why) = failed.filter(|_| self.buffers.is_empty()) {
                // No dmabuf at this size: read back from here on (said as the backend).
                self.dmabuf = false;
                let mut c = self.shared.control.lock();
                c.backend = Some(Ok(format!("{} ({why})", self.name())));
                c.generation += 1;
                Shared::wake_ui(&mut c);
                drop(c);
                return self.draw_read_back(w, h, render);
            }
        }
        let Some(index) = self.buffers.iter().position(|b| !b.busy.load(Ordering::Acquire)) else {
            return if self.buffers.is_empty() { Drawn::Nothing } else { Drawn::Busy };
        };
        let framebuffer = self.buffers[index].framebuffer;
        let mut params = self.params(framebuffer, w, h);
        if !render(&mut params) {
            return Drawn::Nothing;
        }
        // (done drawing before another API reads it: no fence goes with a dmabuf here)
        // SAFETY: with the context current.
        unsafe { (self.ctx.gl().Finish)() };
        let b = &self.buffers[index];
        b.busy.store(true, Ordering::Release);
        let (busy, fds, shared) = (b.busy.clone(), b.fds.clone(), self.shared.clone());
        let release = Box::new(move || {
            drop(fds);
            busy.store(false, Ordering::Release);
            shared.signal.notify_all();
        });
        let buffer = VideoBuffer::DmaBuf { planes: b.planes.clone(), fourcc: b.fourcc, modifier: b.modifier };
        let mut frame = GpuVideoFrame::new(w, h, VideoPixelFormat::Rgba8, rgb_color(), buffer, Some(release));
        frame.buffer_id = Some(b.id);
        Drawn::Frame(Arc::new(frame))
    }

    fn draw_read_back(&mut self, w: i32, h: i32, render: &mut dyn FnMut(&mut [mpv_render_param]) -> bool) -> Drawn {
        if self.plain.is_none_or(|(_, _, pw, ph)| (pw, ph) != (w, h)) {
            if let Some((texture, framebuffer, _, _)) = self.plain.take() {
                let gl = self.ctx.gl();
                // SAFETY: the objects made before, on this thread.
                unsafe {
                    (gl.DeleteFramebuffers)(1, &framebuffer);
                    (gl.DeleteTextures)(1, &texture);
                }
            }
            match self.texture(w, h) {
                Ok((t, f)) => self.plain = Some((t, f, w, h)),
                Err(_) => return Drawn::Nothing,
            }
        }
        let Some((_, framebuffer, _, _)) = self.plain else { return Drawn::Nothing };
        let mut params = self.params(framebuffer, w, h);
        if !render(&mut params) {
            return Drawn::Nothing;
        }
        let stride = aligned_stride(w);
        let (mut bytes, offset) = self.pool.take(stride, h as usize);
        let gl = self.ctx.gl();
        // SAFETY: GL calls with the context current; the memory holds `h` rows of `stride` bytes from `offset`.
        unsafe {
            (gl.BindFramebuffer)(egl::GL_FRAMEBUFFER, framebuffer);
            (gl.PixelStorei)(egl::GL_PACK_ALIGNMENT, 4);
            (gl.PixelStorei)(egl::GL_PACK_ROW_LENGTH, (stride / 4) as i32);
            let at = bytes.bytes_mut()[offset..].as_mut_ptr();
            (gl.ReadPixels)(0, 0, w, h, egl::GL_RGBA, egl::GL_UNSIGNED_BYTE, at.cast());
            (gl.PixelStorei)(egl::GL_PACK_ROW_LENGTH, 0);
            (gl.BindFramebuffer)(egl::GL_FRAMEBUFFER, 0);
        }
        Drawn::Frame(Arc::new(memory_frame(w, h, bytes, offset, stride)))
    }
}

impl Target for FramesTarget {
    fn name(&self) -> String {
        let api = if self.ctx.es { "OpenGL ES" } else { "OpenGL" };
        if self.dmabuf { format!("{api} into dmabufs") } else { format!("{api} read back") }
    }

    fn create_params(&mut self) -> Vec<mpv_render_param> {
        vec![
            mpv_render_param {
                type_: ffi::MPV_RENDER_PARAM_API_TYPE,
                data: ffi::MPV_RENDER_API_TYPE_OPENGL.as_ptr() as *mut c_void,
            },
            mpv_render_param {
                type_: ffi::MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: (&mut self.init as *mut mpv_opengl_init_params).cast(),
            },
        ]
    }

    fn draw(&mut self, placement: &Placement, render: &mut dyn FnMut(&mut [mpv_render_param]) -> bool) -> Drawn {
        let (w, h) = (placement.width, placement.height);
        if w <= 0 || h <= 0 {
            return Drawn::Nothing;
        }
        if self.dmabuf { self.draw_dmabuf(w, h, render) } else { self.draw_read_back(w, h, render) }
    }
}

impl Drop for FramesTarget {
    fn drop(&mut self) {
        for buffer in std::mem::take(&mut self.buffers) {
            self.free(buffer);
        }
        if let Some((texture, framebuffer, _, _)) = self.plain.take() {
            let gl = self.ctx.gl();
            // SAFETY: the objects made before, on this thread.
            unsafe {
                (gl.DeleteFramebuffers)(1, &framebuffer);
                (gl.DeleteTextures)(1, &texture);
            }
        }
    }
}
