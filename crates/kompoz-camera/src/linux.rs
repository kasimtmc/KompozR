//! (stage 19) The cameras on Linux: V4L2's capture devices (`/dev/video*`), streamed through buffers mapped from the
//! driver (YUYV, which every UVC webcam gives, else Motion JPEG decoded by KompozR's own decoder), on a thread of the
//! camera's own. There is no prompt: whether the app may use a camera is its device file's permission (the `video`
//! group, or the seat's ACL that logind gives the user at the machine). A sandboxed app (Flatpak) sees the devices only
//! with `--device=all`; the PipeWire camera portal isn't used (see docs/limits.md).
//!
//! An FFI module: what the kernel's ioctls take is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{
    CameraError, CameraEvent, CameraFrame, CameraPermission, CameraRequest, CameraSession, CameraSink, PlatformCamera,
    yuyv_to_rgba,
};
use kompoz_graphics::ImageBitmap;
use std::ffi::c_void;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

// ---- linux/videodev2.h ------------------------------------------------------------------------------------------------

const fn ioc(dir: u32, nr: u32, size: usize) -> libc::c_ulong {
    ((dir << 30) | ((size as u32) << 16) | ((b'V' as u32) << 8) | nr) as libc::c_ulong
}
const WRITE: u32 = 1;
const READ: u32 = 2;

const V4L2_BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const V4L2_MEMORY_MMAP: u32 = 1;
const V4L2_FIELD_ANY: u32 = 0;
const fn fourcc(s: &[u8; 4]) -> u32 {
    s[0] as u32 | (s[1] as u32) << 8 | (s[2] as u32) << 16 | (s[3] as u32) << 24
}
const YUYV: u32 = fourcc(b"YUYV");
const MJPG: u32 = fourcc(b"MJPG");

#[repr(C)]
#[derive(Clone, Copy)]
struct PixFormat {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    bytesperline: u32,
    sizeimage: u32,
    colorspace: u32,
    private: u32,
    flags: u32,
    ycbcr_enc: u32,
    quantization: u32,
    xfer_func: u32,
}

#[repr(C)]
union FormatUnion {
    pix: PixFormat,
    raw: [u8; 200],
    // (the kernel's union holds pointers: its alignment)
    _align: [*const c_void; 25],
}

#[repr(C)]
struct Format {
    kind: u32,
    fmt: FormatUnion,
}

#[repr(C)]
struct RequestBuffers {
    count: u32,
    kind: u32,
    memory: u32,
    capabilities: u32,
    flags: u8,
    reserved: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Timecode {
    kind: u32,
    flags: u32,
    frames: u8,
    seconds: u8,
    minutes: u8,
    hours: u8,
    userbits: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
union BufferM {
    offset: u32,
    userptr: libc::c_ulong,
    planes: *mut c_void,
    fd: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Buffer {
    index: u32,
    kind: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    timestamp: libc::timeval,
    timecode: Timecode,
    sequence: u32,
    memory: u32,
    m: BufferM,
    length: u32,
    reserved2: u32,
    request_fd: i32,
}

const VIDIOC_S_FMT: libc::c_ulong = ioc(READ | WRITE, 5, std::mem::size_of::<Format>());
const VIDIOC_REQBUFS: libc::c_ulong = ioc(READ | WRITE, 8, std::mem::size_of::<RequestBuffers>());
const VIDIOC_QUERYBUF: libc::c_ulong = ioc(READ | WRITE, 9, std::mem::size_of::<Buffer>());
const VIDIOC_QBUF: libc::c_ulong = ioc(READ | WRITE, 15, std::mem::size_of::<Buffer>());
const VIDIOC_DQBUF: libc::c_ulong = ioc(READ | WRITE, 17, std::mem::size_of::<Buffer>());
const VIDIOC_STREAMON: libc::c_ulong = ioc(WRITE, 18, std::mem::size_of::<i32>());
const VIDIOC_STREAMOFF: libc::c_ulong = ioc(WRITE, 19, std::mem::size_of::<i32>());

fn zeroed_buffer(index: u32) -> Buffer {
    // SAFETY: v4l2_buffer is plain data; all zeroes is a valid one to fill.
    let mut b: Buffer = unsafe { std::mem::zeroed() };
    b.index = index;
    b.kind = V4L2_BUF_TYPE_VIDEO_CAPTURE;
    b.memory = V4L2_MEMORY_MMAP;
    b
}

/// An ioctl on `fd` with `arg`, retried while a signal interrupts it.
fn xioctl<T>(fd: &OwnedFd, request: libc::c_ulong, arg: &mut T) -> std::io::Result<()> {
    loop {
        // SAFETY: `request` is one of the V4L2 requests above, whose argument is a `T` of the kernel's layout.
        let r = unsafe { libc::ioctl(fd.as_raw_fd(), request as _, arg as *mut T) };
        if r != -1 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() != Some(libc::EINTR) {
            return Err(e);
        }
    }
}

// ---- The cameras ------------------------------------------------------------------------------------------------------

/// The capture devices, by their number.
fn devices() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir("/dev") else { return Vec::new() };
    let mut out: Vec<(u32, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n = name.strip_prefix("video")?.parse::<u32>().ok()?;
            Some((n, e.path()))
        })
        .collect();
    out.sort();
    out.into_iter().map(|(_, p)| p).collect()
}

fn open(path: &PathBuf) -> std::io::Result<OwnedFd> {
    let f = std::fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(path)?;
    Ok(f.into())
}

/// The first device that captures video, opened; the error of the last one tried where none could be.
fn open_capture() -> Result<OwnedFd, CameraError> {
    let mut error = CameraError::NotAvailable;
    for path in devices() {
        match open(&path) {
            Ok(fd) => {
                use std::os::fd::AsFd;
                if kompoz_platform_sys::linux::sys::v4l2_captures_video(fd.as_fd()).unwrap_or(false) {
                    return Ok(fd);
                }
            }
            Err(e) if e.raw_os_error() == Some(libc::EACCES) => error = CameraError::PermissionDenied,
            Err(e) if e.raw_os_error() == Some(libc::EBUSY) => error = CameraError::InUse,
            Err(_) => {}
        }
    }
    Err(error)
}

/// Linux's cameras.
pub struct LinuxCamera;

/// The cameras, where there are capture devices at all.
pub fn camera() -> Option<Rc<dyn PlatformCamera>> {
    Some(Rc::new(LinuxCamera))
}

impl PlatformCamera for LinuxCamera {
    fn permission(&self) -> CameraPermission {
        let paths = devices();
        if paths.is_empty() {
            return CameraPermission::Unavailable;
        }
        let mut denied = false;
        for path in paths {
            match open(&path) {
                Ok(_) => return CameraPermission::Granted,
                Err(e) => denied |= e.raw_os_error() == Some(libc::EACCES),
            }
        }
        if denied { CameraPermission::DeniedPermanently } else { CameraPermission::Unavailable }
    }

    fn start(&self, request: &CameraRequest, sink: CameraSink) -> Result<Box<dyn CameraSession>, CameraError> {
        let fd = open_capture()?;
        let stream = Stream::new(fd, request).map_err(|e| match e.raw_os_error() {
            Some(libc::EBUSY) => CameraError::InUse,
            Some(libc::EACCES) => CameraError::PermissionDenied,
            _ => CameraError::Failed(e.to_string()),
        })?;
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let thread = std::thread::Builder::new()
            .name("kompoz-camera".into())
            .spawn(move || stream.run(&s, &sink))
            .map_err(|e| CameraError::Failed(e.to_string()))?;
        Ok(Box::new(Running { stop, thread: Some(thread) }))
    }
}

/// A camera streaming on its thread.
struct Running {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl CameraSession for Running {}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A buffer mapped from the driver.
struct Mapped {
    ptr: *mut c_void,
    len: usize,
}

/// A device set up to stream: its format and its buffers.
struct Stream {
    fd: OwnedFd,
    width: usize,
    height: usize,
    stride: usize,
    format: u32,
    buffers: Vec<Mapped>,
}

// SAFETY: the mappings are the stream's own, used by the one thread it moves to.
unsafe impl Send for Stream {}

impl Stream {
    fn new(fd: OwnedFd, request: &CameraRequest) -> std::io::Result<Stream> {
        let mut chosen = None;
        for format in [YUYV, MJPG] {
            // SAFETY: v4l2_format is plain data.
            let mut f: Format = unsafe { std::mem::zeroed() };
            f.kind = V4L2_BUF_TYPE_VIDEO_CAPTURE;
            f.fmt.pix = PixFormat {
                width: request.width.max(1) as u32,
                height: request.height.max(1) as u32,
                pixelformat: format,
                field: V4L2_FIELD_ANY,
                // SAFETY: the rest of v4l2_pix_format zeroed, as the kernel takes it.
                ..unsafe { std::mem::zeroed() }
            };
            xioctl(&fd, VIDIOC_S_FMT, &mut f)?;
            // SAFETY: S_FMT filled the union's pix (a capture format).
            let pix = unsafe { f.fmt.pix };
            if pix.pixelformat == format {
                chosen = Some(pix);
                break;
            }
        }
        let Some(pix) = chosen else {
            return Err(std::io::Error::other("the camera gives neither YUYV nor Motion JPEG"));
        };
        let mut req = RequestBuffers {
            count: 4,
            kind: V4L2_BUF_TYPE_VIDEO_CAPTURE,
            memory: V4L2_MEMORY_MMAP,
            capabilities: 0,
            flags: 0,
            reserved: [0; 3],
        };
        xioctl(&fd, VIDIOC_REQBUFS, &mut req)?;
        let mut buffers = Vec::new();
        for i in 0..req.count {
            let mut b = zeroed_buffer(i);
            xioctl(&fd, VIDIOC_QUERYBUF, &mut b)?;
            // SAFETY: mapping the driver's buffer `i` at the offset it told (QUERYBUF), shared and read only.
            let ptr = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    b.length as usize,
                    libc::PROT_READ,
                    libc::MAP_SHARED,
                    fd.as_raw_fd(),
                    b.m.offset as libc::off_t,
                )
            };
            if ptr == libc::MAP_FAILED {
                return Err(std::io::Error::last_os_error());
            }
            buffers.push(Mapped { ptr, len: b.length as usize });
            xioctl(&fd, VIDIOC_QBUF, &mut b)?;
        }
        let mut kind = V4L2_BUF_TYPE_VIDEO_CAPTURE as i32;
        xioctl(&fd, VIDIOC_STREAMON, &mut kind)?;
        let stride = if pix.bytesperline > 0 { pix.bytesperline as usize } else { pix.width as usize * 2 };
        Ok(Stream {
            fd,
            width: pix.width as usize,
            height: pix.height as usize,
            stride,
            format: pix.pixelformat,
            buffers,
        })
    }

    /// Frames to `sink` until `stop`.
    fn run(self, stop: &AtomicBool, sink: &CameraSink) {
        let (w, h) = (self.width, self.height);
        while !stop.load(Ordering::Acquire) {
            let mut poll = libc::pollfd { fd: self.fd.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: one pollfd of the stream's open fd.
            let r = unsafe { libc::poll(&mut poll, 1, 100) };
            if r <= 0 {
                continue;
            }
            if poll.revents & (libc::POLLERR | libc::POLLHUP) != 0 {
                sink(CameraEvent::Error(CameraError::Disconnected));
                return;
            }
            let mut b = zeroed_buffer(0);
            if let Err(e) = xioctl(&self.fd, VIDIOC_DQBUF, &mut b) {
                if e.raw_os_error() == Some(libc::EAGAIN) {
                    continue;
                }
                sink(CameraEvent::Error(match e.raw_os_error() {
                    Some(libc::ENODEV) | Some(libc::EIO) => CameraError::Disconnected,
                    _ => CameraError::Failed(e.to_string()),
                }));
                return;
            }
            let Some(mapped) = self.buffers.get(b.index as usize) else { continue };
            let used = (b.bytesused as usize).min(mapped.len);
            // SAFETY: the dequeued buffer's mapping, the driver's until it is queued again below.
            let data = unsafe { std::slice::from_raw_parts(mapped.ptr as *const u8, used) };
            let frame = self.frame(data, w, h);
            let nanos = b.timestamp.tv_sec * 1_000_000_000 + b.timestamp.tv_usec * 1000;
            let _ = xioctl(&self.fd, VIDIOC_QBUF, &mut b);
            if let Some((luminance, image, fw, fh)) = frame {
                sink(CameraEvent::Frame(CameraFrame {
                    width: fw as i32,
                    height: fh as i32,
                    rotation_degrees: 0,
                    mirrored: true,
                    luminance: luminance.into(),
                    image,
                    timestamp_nanos: nanos,
                }));
            }
        }
    }

    /// A buffer's frame: its luminance, its picture and size.
    fn frame(&self, data: &[u8], w: usize, h: usize) -> Option<(Vec<u8>, Option<ImageBitmap>, usize, usize)> {
        if self.format == YUYV {
            if data.len() < self.stride * (h - 1) + w * 2 {
                return None;
            }
            let mut rgba = vec![0u8; w * h * 4];
            let mut lum = vec![0u8; w * h];
            yuyv_to_rgba(w, h, data, self.stride, &mut rgba, &mut lum);
            let image = ImageBitmap::from_pixels(w as i32, h as i32, rgba);
            return Some((lum, image, w, h));
        }
        let image = kompoz_graphics::decode_to_image_bitmap(data)?;
        let (iw, ih) = (image.width() as usize, image.height() as usize);
        let lum = luminance_of(&image.pixels(), iw * ih);
        Some((lum, Some(image), iw, ih))
    }
}

/// The luminance of straight RGBA pixels (BT.601's weights).
fn luminance_of(rgba: &[u8], n: usize) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .take(n)
        .map(|p| ((77 * p[0] as u32 + 150 * p[1] as u32 + 29 * p[2] as u32) >> 8) as u8)
        .collect()
}

impl Drop for Stream {
    fn drop(&mut self) {
        let mut kind = V4L2_BUF_TYPE_VIDEO_CAPTURE as i32;
        let _ = xioctl(&self.fd, VIDIOC_STREAMOFF, &mut kind);
        for m in &self.buffers {
            // SAFETY: a mapping of this stream's, unmapped once.
            unsafe { libc::munmap(m.ptr, m.len) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_structures_are_the_kernels() {
        if cfg!(target_pointer_width = "64") {
            assert_eq!(std::mem::size_of::<Format>(), 208);
            assert_eq!(std::mem::size_of::<Buffer>(), 88);
            assert_eq!(VIDIOC_S_FMT, 0xC0D0_5605);
            assert_eq!(VIDIOC_QBUF, 0xC058_560F);
            assert_eq!(VIDIOC_DQBUF, 0xC058_5611);
        }
        assert_eq!(std::mem::size_of::<RequestBuffers>(), 20);
        assert_eq!(VIDIOC_REQBUFS, 0xC014_5608);
        assert_eq!(VIDIOC_STREAMON, 0x4004_5612);
    }
}
