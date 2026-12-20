//! (stage 19) The cameras on macOS: AVFoundation's capture session, its video data output giving 32BGRA pixel buffers
//! to a delegate of this crate's on a serial dispatch queue of the camera's own. The permission is the system's (TCC):
//! asked with `+[AVCaptureDevice requestAccessForMediaType:completionHandler:]`, which an app bundle may only do when
//! its Info.plist says why (`NSCameraUsageDescription`; without it the system ends the app, so it isn't asked then:
//! the camera is unavailable and the log says why).
//!
//! An FFI module: messages to AVFoundation and CoreMedia's functions; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{
    CameraError, CameraEvent, CameraFacing, CameraFrame, CameraPermission, CameraRequest, CameraSession, CameraSink,
    PlatformCamera, bgra_to_rgba,
};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use kompoz_graphics::ImageBitmap;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSBundle, NSError, NSNumber, NSString, NSURL};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeVideo: &'static NSString;
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CMTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetImageBuffer(buffer: *mut c_void) -> *mut c_void;
    fn CMSampleBufferGetPresentationTimeStamp(buffer: *mut c_void) -> CMTime;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: &'static NSString;
    fn CVPixelBufferLockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferUnlockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferGetBaseAddress(buffer: *mut c_void) -> *mut c_void;
    fn CVPixelBufferGetBytesPerRow(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetWidth(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetHeight(buffer: *mut c_void) -> usize;
}

/// kCVPixelFormatType_32BGRA ('BGRA').
const BGRA: u32 = u32::from_be_bytes(*b"BGRA");
/// kCVPixelBufferLock_ReadOnly.
const READ_ONLY: u64 = 1;

// AVAuthorizationStatus.
const NOT_DETERMINED: isize = 0;
const RESTRICTED: isize = 1;
const DENIED: isize = 2;
const AUTHORIZED: isize = 3;

/// AVAuthorizationStatus as a camera permission.
fn permission_of(status: isize) -> CameraPermission {
    match status {
        AUTHORIZED => CameraPermission::Granted,
        NOT_DETERMINED => CameraPermission::NotDetermined,
        // (macOS asks once: a denial is changed in System Settings only)
        DENIED => CameraPermission::DeniedPermanently,
        RESTRICTED => CameraPermission::DeniedPermanently,
        _ => CameraPermission::Unavailable,
    }
}

fn device_class() -> Option<&'static AnyClass> {
    AnyClass::get(c"AVCaptureDevice")
}

fn video() -> &'static NSString {
    // SAFETY: AVFoundation's constant string (the framework is linked), valid for the process.
    unsafe { AVMediaTypeVideo }
}

/// Whether the system may be asked: an app bundle needs `NSCameraUsageDescription` (a bare program, as `cargo run`
/// runs it, is its terminal's to answer for).
fn may_ask() -> bool {
    let bundle = NSBundle::mainBundle();
    if !bundle.bundlePath().to_string().ends_with(".app") {
        return true;
    }
    let key = NSString::from_str("NSCameraUsageDescription");
    // SAFETY: NSBundle's objectForInfoDictionaryKey:, an object or nil.
    let why: Option<Retained<AnyObject>> = unsafe { msg_send![&*bundle, objectForInfoDictionaryKey: &*key] };
    if why.is_none() {
        kompoz_platform_sys::system::log("kompoz: the camera needs NSCameraUsageDescription in the app's Info.plist");
    }
    why.is_some()
}

/// The capture device for `facing`: the default video device (a Mac's camera faces the user), else any.
fn device(facing: CameraFacing) -> Option<Retained<AnyObject>> {
    let class = device_class()?;
    // AVCaptureDevicePosition: back 1, front 2.
    let position: isize = match facing {
        CameraFacing::Back => 1,
        CameraFacing::Front => 2,
        CameraFacing::External => 0,
    };
    // SAFETY: AVCaptureDevice's class methods: a device or nil, an array of devices.
    unsafe {
        if position != 0 {
            let devices: Option<Retained<AnyObject>> = msg_send![class, devicesWithMediaType: video()];
            if let Some(devices) = devices {
                let count: usize = msg_send![&*devices, count];
                for i in 0..count {
                    let d: Retained<AnyObject> = msg_send![&*devices, objectAtIndex: i];
                    let p: isize = msg_send![&*d, position];
                    if p == position {
                        return Some(d);
                    }
                }
            }
        }
        msg_send![class, defaultDeviceWithMediaType: video()]
    }
}

kompoz_runtime::tls::thread_local! {
    // (the main thread's: the answers come back there)
    static PENDING: RefCell<HashMap<u64, Box<dyn FnOnce(CameraPermission)>>> = RefCell::default();
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

struct MacCamera;

/// The cameras (AVFoundation's, where there is one).
pub fn camera() -> Option<Rc<dyn PlatformCamera>> {
    device_class().map(|_| Rc::new(MacCamera) as Rc<dyn PlatformCamera>)
}

impl PlatformCamera for MacCamera {
    fn permission(&self) -> CameraPermission {
        let Some(class) = device_class() else { return CameraPermission::Unavailable };
        if device(CameraFacing::Front).is_none() {
            return CameraPermission::Unavailable;
        }
        // SAFETY: +[AVCaptureDevice authorizationStatusForMediaType:], an NSInteger.
        let status: isize = unsafe { msg_send![class, authorizationStatusForMediaType: video()] };
        let permission = permission_of(status);
        if permission == CameraPermission::NotDetermined && !may_ask() {
            return CameraPermission::Unavailable;
        }
        permission
    }

    fn request_permission(&self, done: Box<dyn FnOnce(CameraPermission)>) {
        let now = self.permission();
        let Some(class) = device_class().filter(|_| now == CameraPermission::NotDetermined) else {
            done(now);
            return;
        };
        let id = NEXT.with(|n| n.replace(n.get() + 1));
        PENDING.with(|p| p.borrow_mut().insert(id, done));
        let handler = RcBlock::new(move |granted: Bool| {
            let permission =
                if granted.as_bool() { CameraPermission::Granted } else { CameraPermission::DeniedPermanently };
            DispatchQueue::main().exec_async(move || {
                if let Some(done) = PENDING.with(|p| p.borrow_mut().remove(&id)) {
                    done(permission);
                }
            });
        });
        // SAFETY: +[AVCaptureDevice requestAccessForMediaType:completionHandler:], the block copied by the system and
        // called once on a queue of its own (what it holds is an id).
        unsafe {
            let _: () = msg_send![class, requestAccessForMediaType: video(), completionHandler: &*handler];
        }
    }

    fn open_settings(&self) -> bool {
        let page = NSString::from_str("x-apple.systempreferences:com.apple.preference.security?Privacy_Camera");
        NSURL::URLWithString(&page).is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
    }

    fn start(&self, request: &CameraRequest, sink: CameraSink) -> Result<Box<dyn CameraSession>, CameraError> {
        match self.permission() {
            CameraPermission::Granted => {}
            CameraPermission::Unavailable => return Err(CameraError::NotAvailable),
            _ => return Err(CameraError::PermissionDenied),
        }
        let device = device(request.facing).ok_or(CameraError::NotAvailable)?;
        let mirrored = request.facing != CameraFacing::Back;
        let (Some(session_class), Some(input_class), Some(output_class)) = (
            AnyClass::get(c"AVCaptureSession"),
            AnyClass::get(c"AVCaptureDeviceInput"),
            AnyClass::get(c"AVCaptureVideoDataOutput"),
        ) else {
            return Err(CameraError::NotAvailable);
        };
        let queue = DispatchQueue::new("kompoz-camera", DispatchQueueAttr::SERIAL);
        let delegate = Delegate::new(sink, mirrored);
        // SAFETY: AVFoundation's own messages on objects made here; the input's error written as an autoreleased
        // NSError; the dispatch queue passed as the object it is (retained by the output).
        unsafe {
            let session: Retained<AnyObject> = msg_send![session_class, new];
            let mut error: Option<Retained<NSError>> = None;
            let input: Option<Retained<AnyObject>> =
                msg_send![input_class, deviceInputWithDevice: &*device, error: &mut error];
            let Some(input) = input else {
                let why = error.map(|e| e.localizedDescription().to_string()).unwrap_or_default();
                return Err(CameraError::Failed(why));
            };
            let can: bool = msg_send![&*session, canAddInput: &*input];
            if !can {
                return Err(CameraError::InUse);
            }
            let _: () = msg_send![&*session, addInput: &*input];
            // (the preset nearest the size asked for)
            let preset = if request.width.max(request.height) > 1280 {
                "AVCaptureSessionPreset1920x1080"
            } else if request.width.max(request.height) > 640 {
                "AVCaptureSessionPreset1280x720"
            } else {
                "AVCaptureSessionPreset640x480"
            };
            let preset = NSString::from_str(preset);
            let can: bool = msg_send![&*session, canSetSessionPreset: &*preset];
            if can {
                let _: () = msg_send![&*session, setSessionPreset: &*preset];
            }
            let output: Retained<AnyObject> = msg_send![output_class, new];
            let format = NSNumber::new_u32(BGRA);
            let settings: Retained<AnyObject> = msg_send![
                AnyClass::get(c"NSDictionary").ok_or(CameraError::NotAvailable)?,
                dictionaryWithObject: &*format,
                forKey: kCVPixelBufferPixelFormatTypeKey,
            ];
            let _: () = msg_send![&*output, setVideoSettings: &*settings];
            let _: () = msg_send![&*output, setAlwaysDiscardsLateVideoFrames: true];
            let queue_object = &*queue as *const DispatchQueue as *const AnyObject;
            let _: () = msg_send![&*output, setSampleBufferDelegate: &*delegate, queue: queue_object];
            let can: bool = msg_send![&*session, canAddOutput: &*output];
            if !can {
                return Err(CameraError::Failed("the camera's output wasn't added".into()));
            }
            let _: () = msg_send![&*session, addOutput: &*output];
            // (startRunning blocks: on the camera's queue)
            let running = Shared(session.clone());
            queue.exec_async(move || {
                let running = running;
                let _: () = msg_send![&*running.0, startRunning];
            });
            Ok(Box::new(Running { session, output, queue, _delegate: delegate }))
        }
    }
}

/// An object sent to the camera's queue (AVCaptureSession is thread-safe).
struct Shared(Retained<AnyObject>);

// SAFETY: AVCaptureSession's start and stop may be called from any thread (Apple's guide calls them on a queue).
unsafe impl Send for Shared {}

struct Running {
    session: Retained<AnyObject>,
    output: Retained<AnyObject>,
    queue: DispatchRetained<DispatchQueue>,
    _delegate: Retained<Delegate>,
}

impl CameraSession for Running {}

impl Drop for Running {
    fn drop(&mut self) {
        let session = Shared(self.session.clone());
        // SAFETY: the output's delegate taken away, then the session stopped on the camera's queue and waited for:
        // no frame comes after.
        unsafe {
            let none: *const AnyObject = std::ptr::null();
            let _: () = msg_send![&*self.output, setSampleBufferDelegate: none, queue: none];
        }
        self.queue.exec_sync(move || {
            let session = session;
            // SAFETY: AVCaptureSession's stopRunning.
            unsafe {
                let _: () = msg_send![&*session.0, stopRunning];
            }
        });
    }
}

pub struct DelegateIvars {
    sink: CameraSink,
    mirrored: bool,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the delegate implements no Drop.
    #[unsafe(super(NSObject))]
    #[name = "KompozCameraDelegate"]
    #[ivars = DelegateIvars]
    pub struct Delegate;

    impl Delegate {
        /// A frame (on the camera's queue): its BGRA pixels become its picture and luminance, to the sink.
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn output(&self, _output: &AnyObject, sample: *mut c_void, _connection: &AnyObject) {
            if let Some(frame) = frame_of(sample, self.ivars().mirrored) {
                (self.ivars().sink)(CameraEvent::Frame(frame));
            }
        }
    }
);

impl Delegate {
    fn new(sink: CameraSink, mirrored: bool) -> Retained<Delegate> {
        let this = Delegate::alloc().set_ivars(DelegateIvars { sink, mirrored });
        // SAFETY: NSObject's `init` on a freshly allocated object with its ivars set.
        unsafe { msg_send![super(this), init] }
    }
}

fn frame_of(sample: *mut c_void, mirrored: bool) -> Option<CameraFrame> {
    if sample.is_null() {
        return None;
    }
    // SAFETY: the sample buffer AVFoundation calls the delegate with, alive during the call; its pixel buffer locked
    // read-only while its rows are copied, unlocked after.
    unsafe {
        let buffer = CMSampleBufferGetImageBuffer(sample);
        if buffer.is_null() {
            return None;
        }
        let at = CMSampleBufferGetPresentationTimeStamp(sample);
        if CVPixelBufferLockBaseAddress(buffer, READ_ONLY) != 0 {
            return None;
        }
        let (w, h, stride) =
            (CVPixelBufferGetWidth(buffer), CVPixelBufferGetHeight(buffer), CVPixelBufferGetBytesPerRow(buffer));
        let base = CVPixelBufferGetBaseAddress(buffer) as *const u8;
        let mut rgba = Vec::new();
        if !base.is_null() && w > 0 && h > 0 && stride >= w * 4 {
            rgba.reserve_exact(w * h * 4);
            for y in 0..h {
                rgba.extend_from_slice(std::slice::from_raw_parts(base.add(y * stride), w * 4));
            }
        }
        CVPixelBufferUnlockBaseAddress(buffer, READ_ONLY);
        if rgba.is_empty() {
            return None;
        }
        let mut luminance = vec![0u8; w * h];
        bgra_to_rgba(&mut rgba, &mut luminance);
        let nanos = if at.timescale > 0 { (at.value as i128 * 1_000_000_000 / at.timescale as i128) as i64 } else { 0 };
        Some(CameraFrame {
            width: w as i32,
            height: h as i32,
            rotation_degrees: 0,
            mirrored,
            luminance: luminance.into(),
            image: ImageBitmap::from_pixels(w as i32, h as i32, rgba),
            timestamp_nanos: nanos,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_systems_answers_are_told_apart() {
        assert_eq!(permission_of(AUTHORIZED), CameraPermission::Granted);
        assert_eq!(permission_of(NOT_DETERMINED), CameraPermission::NotDetermined);
        assert_eq!(permission_of(DENIED), CameraPermission::DeniedPermanently);
        assert_eq!(BGRA, 0x4247_5241);
    }
}
