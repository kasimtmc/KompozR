//! (stage 19) The cameras on Windows: Media Foundation's video capture sources, read by a source reader that converts
//! their frames to RGB32 (its video processing on), synchronously on a thread of the camera's own. Whether the app may
//! use a camera is the privacy setting's ("Let desktop apps access your camera"): a source that refuses to start says
//! so (E_ACCESSDENIED), and the settings page it is changed on opens from [`PlatformCamera::open_settings`].
//!
//! An FFI module: COM's calls are unsafe; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{
    CameraError, CameraEvent, CameraFacing, CameraFrame, CameraPermission, CameraRequest, CameraSession, CameraSink,
    PlatformCamera, bgra_to_rgba,
};
use ::windows::Win32::Foundation::E_ACCESSDENIED;
use ::windows::Win32::Media::MediaFoundation::*;
use ::windows::Win32::System::Com::CoTaskMemFree;
use ::windows::Win32::UI::Shell::ShellExecuteW;
use ::windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use ::windows::core::PCWSTR;
use kompoz_graphics::ImageBitmap;
use kompoz_platform_sys::windows::media_foundation::media_foundation;
use kompoz_platform_sys::windows::sys::wide;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

/// The capture sources' activation objects.
fn sources() -> Vec<IMFActivate> {
    if media_foundation().is_err() {
        return Vec::new();
    }
    // SAFETY: an attribute store asking for video capture sources; the array MFEnumDeviceSources gives is taken
    // over (each pointer once) and freed with CoTaskMemFree.
    unsafe {
        let mut attributes = None;
        if MFCreateAttributes(&mut attributes, 1).is_err() {
            return Vec::new();
        }
        let Some(attributes) = attributes else { return Vec::new() };
        if attributes
            .SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)
            .is_err()
        {
            return Vec::new();
        }
        let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0u32;
        if MFEnumDeviceSources(&attributes, &mut list, &mut count).is_err() || list.is_null() {
            return Vec::new();
        }
        let out = (0..count as usize).filter_map(|i| std::ptr::read(list.add(i))).collect();
        CoTaskMemFree(Some(list as *const _));
        out
    }
}

/// Windows' cameras.
struct WindowsCamera;

/// The cameras (Media Foundation's, where it is there).
pub fn camera() -> Option<Rc<dyn PlatformCamera>> {
    Some(Rc::new(WindowsCamera))
}

impl PlatformCamera for WindowsCamera {
    /// There is no prompt: granted until a source refuses (the privacy setting), which [`start`](Self::start) says.
    fn permission(&self) -> CameraPermission {
        if sources().is_empty() { CameraPermission::Unavailable } else { CameraPermission::Granted }
    }

    fn open_settings(&self) -> bool {
        let (verb, page) = (wide("open"), wide("ms-settings:privacy-webcam"));
        // SAFETY: the strings live through the call; no window, parameters or directory.
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb.as_ptr()),
                PCWSTR(page.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        result.0 as isize > 32
    }

    fn start(&self, request: &CameraRequest, sink: CameraSink) -> Result<Box<dyn CameraSession>, CameraError> {
        let request = *request;
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let (ready_to, ready) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("kompoz-camera".into())
            .spawn(move || match Reader::open(&request) {
                Ok(reader) => {
                    let _ = ready_to.send(Ok(()));
                    reader.run(&s, &sink);
                }
                Err(e) => {
                    let _ = ready_to.send(Err(e));
                }
            })
            .map_err(|e| CameraError::Failed(e.to_string()))?;
        match ready.recv() {
            Ok(Ok(())) => Ok(Box::new(Running { stop, thread: Some(thread) })),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err(CameraError::Failed("the camera's thread ended".into())),
        }
    }
}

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

/// A capture source and its reader, giving RGB32.
struct Reader {
    source: IMFMediaSource,
    reader: IMFSourceReader,
    width: usize,
    height: usize,
    stride: i32,
    mirrored: bool,
}

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

fn error_of(e: ::windows::core::Error) -> CameraError {
    if e.code() == E_ACCESSDENIED {
        CameraError::PermissionDenied
    } else if e.code() == MF_E_HW_MFT_FAILED_START_STREAMING || e.code() == MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED {
        CameraError::InUse
    } else if e.code() == MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED {
        CameraError::Disconnected
    } else {
        CameraError::Failed(e.to_string())
    }
}

impl Reader {
    fn open(request: &CameraRequest) -> Result<Reader, CameraError> {
        let sources = sources();
        if sources.is_empty() {
            return Err(CameraError::NotAvailable);
        }
        // (a front camera is the first a laptop lists; any other the rest: there is no facing to ask)
        let index = match request.facing {
            CameraFacing::Front => 0,
            _ => sources.len().min(2) - 1,
        };
        let mirrored = request.facing != CameraFacing::Back || sources.len() == 1;
        // SAFETY: COM calls on objects this thread made (the process is in the MTA: media_foundation()), their out
        // values written by them.
        unsafe {
            let source: IMFMediaSource = sources[index].ActivateObject().map_err(error_of)?;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 1).map_err(error_of)?;
            let attributes = attributes.ok_or(CameraError::NotAvailable)?;
            attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).map_err(error_of)?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, &attributes).map_err(error_of)?;
            // The native type nearest the size asked for.
            let want = request.width as i64 * request.height as i64;
            let mut best: Option<(i64, IMFMediaType)> = None;
            let mut i = 0;
            while let Ok(t) = reader.GetNativeMediaType(VIDEO, i) {
                i += 1;
                let Ok(size) = t.GetUINT64(&MF_MT_FRAME_SIZE) else { continue };
                let (w, h) = ((size >> 32) as i64, (size & 0xFFFF_FFFF) as i64);
                let d = (w * h - want).abs();
                if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    best = Some((d, t));
                }
            }
            if let Some((_, native)) = &best {
                let _ = reader.SetCurrentMediaType(VIDEO, None, native);
            }
            let rgb = MFCreateMediaType().map_err(error_of)?;
            rgb.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(error_of)?;
            rgb.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(error_of)?;
            reader.SetCurrentMediaType(VIDEO, None, &rgb).map_err(error_of)?;
            let current = reader.GetCurrentMediaType(VIDEO).map_err(error_of)?;
            let size = current.GetUINT64(&MF_MT_FRAME_SIZE).map_err(error_of)?;
            let (width, height) = ((size >> 32) as usize, (size & 0xFFFF_FFFF) as usize);
            let stride = current.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32).unwrap_or(width as i32 * 4);
            if width == 0 || height == 0 {
                return Err(CameraError::Failed("the camera has no frame size".into()));
            }
            Ok(Reader { source, reader, width, height, stride, mirrored })
        }
    }

    fn run(self, stop: &AtomicBool, sink: &CameraSink) {
        let (w, h) = (self.width, self.height);
        while !stop.load(Ordering::Acquire) {
            let (mut flags, mut at) = (0u32, 0i64);
            let mut sample: Option<IMFSample> = None;
            // SAFETY: a synchronous read of the reader's video stream, its out values written.
            let read =
                unsafe { self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)) };
            if let Err(e) = read {
                sink(CameraEvent::Error(error_of(e)));
                return;
            }
            if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 {
                sink(CameraEvent::Error(CameraError::Disconnected));
                return;
            }
            let Some(sample) = sample else { continue };
            let mut rgba = vec![0u8; w * h * 4];
            // SAFETY: the sample's buffer locked while its bytes are copied, unlocked after.
            let copied = unsafe {
                let Ok(buffer) = sample.ConvertToContiguousBuffer() else { continue };
                let (mut data, mut length) = (std::ptr::null_mut(), 0u32);
                if buffer.Lock(&mut data, None, Some(&mut length)).is_err() {
                    continue;
                }
                let bytes = std::slice::from_raw_parts(data as *const u8, length as usize);
                let row = w * 4;
                let stride = self.stride.unsigned_abs() as usize;
                let ok = stride >= row && bytes.len() >= stride * (h - 1) + row;
                if ok {
                    for y in 0..h {
                        // (a negative stride: the rows bottom up)
                        let from = if self.stride < 0 { (h - 1 - y) * stride } else { y * stride };
                        rgba[y * row..(y + 1) * row].copy_from_slice(&bytes[from..from + row]);
                    }
                }
                let _ = buffer.Unlock();
                ok
            };
            if !copied {
                continue;
            }
            let mut luminance = vec![0u8; w * h];
            bgra_to_rgba(&mut rgba, &mut luminance);
            sink(CameraEvent::Frame(CameraFrame {
                width: w as i32,
                height: h as i32,
                rotation_degrees: 0,
                mirrored: self.mirrored,
                luminance: luminance.into(),
                image: ImageBitmap::from_pixels(w as i32, h as i32, rgba),
                timestamp_nanos: at * 100,
            }));
        }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: the source this reader read, shut down once as it goes.
        unsafe {
            let _ = self.source.Shutdown();
        }
    }
}
