//! KompozR's cameras, a KompozR library (stage 19; its own crate from stage 20): the device's cameras for the app's own
//! use: their frames, each as a picture to show and its luminance to
//! read (a QR scanner's preview and what it decodes: kompoz-qr's `QrScanner`), and the permission to use them.
//! [`LocalCamera`]'s [`Camera`] tells whether the app may use a camera ([`permission`](Camera::permission)), asks the
//! user ([`request_permission`](Camera::request_permission), suspending), opens the system's settings where only they
//! can allow it, and starts a camera ([`start`](Camera::start)): frames come from the camera's own thread until the
//! [`CameraSession`] it returns is dropped.
//!
//! This library's own backends, set by its installer as the platform starts: Android (`android`, with the Kotlin half
//! in this crate's `android/` Gradle module, :kompoz-camera): Camera2 (`android.permission.CAMERA`, a dangerous
//! permission declared by the module, the user asked at run time through the core's run-time permissions). Linux
//! (`linux`): V4L2's capture devices (`/dev/video*`; their permission is the device file's). Windows (`windows`): Media
//! Foundation's video capture sources (the privacy setting "Let desktop apps access your camera"). macOS (`macos`):
//! AVFoundation's capture session (the app's Info.plist says why, `NSCameraUsageDescription`; the user is asked once).
//! Not available on the web and headless (see docs/limits.md). A test sets its own ([`set_camera_backend`]).
//!
//! (stage 20 U2) A KompozR library: the umbrella `kompoz` links it (`kompoz::camera`); an app on the crates directly
//! names it once: `kompoz_platform::link_libraries!(kompoz_camera);`. Where the platform asks for the camera itself
//! (a desktop), the core's run-time permissions ask this library: its installer sets the CAMERA permission's
//! [`PermissionProvider`](kompoz_ui::permissions::PermissionProvider). On Android the camera's permission is the core's
//! run-time permissions' own. What the core keeps is whether a device has a camera at all (the media query's
//! `hasCamera`, probed by the platform), not the camera.

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]
// (Compose's names: `LocalCamera`)
#![allow(non_upper_case_globals)]

#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_graphics::ImageBitmap;
use kompoz_runtime::KompozitionLocal;
use kompoz_ui::permissions::{ManifestPermission, PermissionProvider, PermissionStatus, set_permission_provider};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

kompoz_runtime::tls::thread_local! {
    /// The platform's cameras (its installer's: on the UI thread), made as they are first asked for.
    static SYSTEM: Cell<Option<fn() -> Option<Rc<dyn PlatformCamera>>>> = const { Cell::new(None) };
    /// A test's, in place of the platform's.
    static BACKEND: RefCell<Option<Rc<dyn PlatformCamera>>> = const { RefCell::new(None) };
}

/// The library's installer: the platform's cameras as a platform starts (on its UI thread), and the CAMERA
/// permission's provider where the platform asks for it itself. None on the web and the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg_attr(target_family = "wasm", allow(unused_imports))] // (none on the web)
    use kompoz_platform_sys::library::PlatformKind;
    let system: Option<fn() -> Option<Rc<dyn PlatformCamera>>> = match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => Some(linux::camera),
        #[cfg(windows)]
        PlatformKind::Windows => Some(windows::camera),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => Some(macos::camera),
        #[cfg(target_os = "android")]
        PlatformKind::Android => Some(android::camera),
        _ => None,
    };
    SYSTEM.with(|s| s.set(system));
    set_permission_provider(ManifestPermission::CAMERA, Some(Rc::new(CameraPermissionProvider)));
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-camera").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-camera").on_start(start));

/// The cameras in place of the platform's on this thread (a test's; none: the platform's again); the CAMERA
/// permission's provider set too (a desktop's run-time permissions ask them).
pub fn set_camera_backend(backend: Option<Rc<dyn PlatformCamera>>) {
    BACKEND.with(|b| *b.borrow_mut() = backend);
    set_permission_provider(ManifestPermission::CAMERA, Some(Rc::new(CameraPermissionProvider)));
}

/// The cameras of this thread: a test's, else the platform's.
pub fn camera_backend() -> Option<Rc<dyn PlatformCamera>> {
    BACKEND.with(|b| b.borrow().clone()).or_else(|| SYSTEM.with(Cell::get).and_then(|system| system()))
}

/// The CAMERA permission where the platform asks for it itself (a desktop's): the cameras' own.
struct CameraPermissionProvider;

impl PermissionProvider for CameraPermissionProvider {
    fn status(&self) -> PermissionStatus {
        camera_backend().map_or(PermissionStatus::Unavailable, |c| camera_status(c.permission()))
    }
    fn request(&self, done: Box<dyn FnOnce(PermissionStatus) + Send>) {
        match camera_backend() {
            Some(c) => c.request_permission(Box::new(move |p| done(camera_status(p)))),
            None => done(PermissionStatus::Unavailable),
        }
    }
    fn open_settings(&self) -> bool {
        camera_backend().is_some_and(|c| c.open_settings())
    }
}

/// A camera's permission as a permission's status.
pub fn camera_status(permission: CameraPermission) -> PermissionStatus {
    use CameraPermission as C;
    match permission {
        C::Granted => PermissionStatus::Granted,
        C::NotDetermined => PermissionStatus::NotDetermined,
        C::Denied => PermissionStatus::Denied,
        C::DeniedPermanently => PermissionStatus::DeniedPermanently,
        C::Unavailable => PermissionStatus::Unavailable,
    }
}

/// A permission's status as a camera's permission.
pub fn camera_permission(status: PermissionStatus) -> CameraPermission {
    use CameraPermission as C;
    match status {
        PermissionStatus::Granted => C::Granted,
        PermissionStatus::NotDetermined => C::NotDetermined,
        PermissionStatus::Denied => C::Denied,
        PermissionStatus::DeniedPermanently => C::DeniedPermanently,
        PermissionStatus::Unavailable => C::Unavailable,
    }
}

/// Which way a camera looks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CameraFacing {
    /// Away from the user (a phone's main camera); where there is none, any.
    #[default]
    Back,
    /// At the user (a phone's selfie camera, a laptop's webcam).
    Front,
    /// Plugged in (a USB webcam).
    External,
}

/// Whether the app may use the cameras.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CameraPermission {
    /// It may.
    Granted,
    /// The user wasn't asked yet: [`Camera::request_permission`] asks.
    #[default]
    NotDetermined,
    /// The user said no, and may be asked again; the system suggests saying why first (Android's rationale).
    Denied,
    /// The user said no for good (or a policy did): only the system's settings can allow it
    /// ([`Camera::open_settings`]).
    DeniedPermanently,
    /// There is no camera here (or the platform has none for the app).
    Unavailable,
}

impl CameraPermission {
    pub fn is_granted(&self) -> bool {
        *self == CameraPermission::Granted
    }
}

/// What a camera is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CameraRequest {
    pub facing: CameraFacing,
    /// The frames' size wanted, px (the nearest the camera has is taken; as the sensor sees, before its rotation).
    pub width: i32,
    pub height: i32,
}

impl Default for CameraRequest {
    /// The back camera at 1280 × 720 (enough to read a code across a room, light enough to convert at 30 fps).
    fn default() -> CameraRequest {
        CameraRequest { facing: CameraFacing::Back, width: 1280, height: 720 }
    }
}

/// A camera's frame.
#[derive(Clone)]
pub struct CameraFrame {
    /// Its size as the sensor sees it, px.
    pub width: i32,
    pub height: i32,
    /// How far it is turned clockwise to stand as the screen shows (0, 90, 180, 270).
    pub rotation_degrees: i32,
    /// Whether it is shown mirrored (a camera that looks at the user, as a mirror).
    pub mirrored: bool,
    /// Each pixel's luminance, row by row (`width` bytes a row): what a decoder reads.
    pub luminance: Arc<[u8]>,
    /// The frame to show (none: a platform that gives the luminance alone).
    pub image: Option<ImageBitmap>,
    /// When the camera took it, ns (on a clock of the platform's).
    pub timestamp_nanos: i64,
}

impl fmt::Debug for CameraFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CameraFrame({}x{}, {}°, mirrored={})", self.width, self.height, self.rotation_degrees, self.mirrored)
    }
}

/// Why a camera couldn't give frames.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CameraError {
    /// There is no camera (of that facing, or at all), or the platform has none for the app.
    NotAvailable,
    /// The app may not use it ([`CameraPermission`]).
    PermissionDenied,
    /// Another app (or the system) holds it.
    InUse,
    /// It went away (unplugged) or the system closed it.
    Disconnected,
    /// What the platform says went wrong otherwise.
    Failed(String),
}

impl fmt::Display for CameraError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CameraError::NotAvailable => f.write_str("there is no camera"),
            CameraError::PermissionDenied => f.write_str("the app may not use the camera"),
            CameraError::InUse => f.write_str("the camera is in use"),
            CameraError::Disconnected => f.write_str("the camera went away"),
            CameraError::Failed(why) => write!(f, "the camera failed: {why}"),
        }
    }
}

/// What a started camera tells: a frame, or that it stopped giving them.
#[derive(Clone, Debug)]
pub enum CameraEvent {
    Frame(CameraFrame),
    Error(CameraError),
}

/// Where a camera's events go, called on the camera's own thread (one at a time; slow work there drops frames, never
/// queues them).
pub type CameraSink = Arc<dyn Fn(CameraEvent) + Send + Sync>;

/// A camera giving frames; dropped, it stops (and its sink is called no more once `drop` returns).
pub trait CameraSession {}

/// A platform's cameras, on the UI thread.
pub trait PlatformCamera {
    /// Whether the app may use them.
    fn permission(&self) -> CameraPermission;
    /// Asks the user (the system's dialog), `done` given the answer on the UI thread; where nothing can be asked, at
    /// once with [`permission`](Self::permission)'s.
    fn request_permission(&self, done: Box<dyn FnOnce(CameraPermission)>) {
        done(self.permission());
    }
    /// Opens the system's settings where the app's camera permission is changed: whether it could.
    fn open_settings(&self) -> bool {
        false
    }
    /// Starts the camera `request` asks for, its events given to `sink`; what it returns stops it as it is dropped.
    /// An error at once where it can't start (later ones come through `sink`).
    fn start(&self, request: &CameraRequest, sink: CameraSink) -> Result<Box<dyn CameraSession>, CameraError>;
}

/// The device's cameras ([`LocalCamera`]'s): the platform's (this library's backend), else a test's
/// ([`with_backend`](Self::with_backend)).
#[derive(Clone, Default)]
pub struct Camera {
    backend: Option<Rc<dyn PlatformCamera>>,
}

impl PartialEq for Camera {
    fn eq(&self, other: &Camera) -> bool {
        match (&self.backend, &other.backend) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

impl fmt::Debug for Camera {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Camera").field("backend", &self.backend.is_some()).finish()
    }
}

impl Camera {
    /// These cameras given by `backend` (a test's), not the platform's.
    pub fn with_backend(backend: Rc<dyn PlatformCamera>) -> Camera {
        Camera { backend: Some(backend) }
    }

    fn platform(&self) -> Option<Rc<dyn PlatformCamera>> {
        self.backend.clone().or_else(camera_backend)
    }

    /// Whether the platform has cameras for the app at all.
    pub fn is_available(&self) -> bool {
        self.platform().is_some()
    }

    /// Whether the app may use the cameras ([`Unavailable`](CameraPermission::Unavailable) where there are none).
    pub fn permission(&self) -> CameraPermission {
        self.platform().map_or(CameraPermission::Unavailable, |c| c.permission())
    }

    /// Asks the user for the cameras (the system's dialog, where the platform has one) and waits for the answer.
    pub async fn request_permission(&self) -> CameraPermission {
        let Some(camera) = self.platform() else { return CameraPermission::Unavailable };
        let channel = kompoz_coroutines::Channel::<CameraPermission>::unlimited();
        let to = channel.clone();
        camera.request_permission(Box::new(move |answer| {
            let _ = to.try_send(answer);
        }));
        channel.receive().await.unwrap_or(CameraPermission::Unavailable)
    }

    /// Opens the system's settings where the app's camera permission is changed: whether it could.
    pub fn open_settings(&self) -> bool {
        self.platform().is_some_and(|c| c.open_settings())
    }

    /// Starts a camera, its events given to `sink` on the camera's thread, until what it returns is dropped.
    pub fn start(&self, request: &CameraRequest, sink: CameraSink) -> Result<Box<dyn CameraSession>, CameraError> {
        match self.platform() {
            Some(c) => c.start(request, sink),
            None => Err(CameraError::NotAvailable),
        }
    }
}

/// The device's cameras: the platform's (this library's backend, set as the platform starts).
pub static LocalCamera: KompozitionLocal<Camera> = KompozitionLocal::new_static(Camera::default);

/// A camera given by its frames (a test's, a recording's): what [`PlatformCamera::start`] gives is fed to `frames`,
/// which the caller drives.
pub struct CameraFeed {
    sink: CameraSink,
}

impl CameraFeed {
    pub fn new(sink: CameraSink) -> CameraFeed {
        CameraFeed { sink }
    }
    /// Gives the camera's sink an event.
    pub fn send(&self, event: CameraEvent) {
        (self.sink)(event);
    }
}

impl CameraSession for CameraFeed {}

/// Pixels of planar YUV 4:2:0 (a camera's: Android's YUV_420_888, NV12, NV21, I420) as straight RGBA (BT.601, video
/// range), `out` `width × height × 4` bytes. `u` and `v` are the chroma planes (the same plane, one byte apart, for
/// NV12 and NV21), each sample `pixel_stride` bytes from the next and `uv_stride` from the row below.
#[allow(clippy::too_many_arguments)]
pub fn yuv420_to_rgba(
    width: usize,
    height: usize,
    y: &[u8],
    y_stride: usize,
    u: &[u8],
    v: &[u8],
    uv_stride: usize,
    pixel_stride: usize,
    out: &mut [u8],
) {
    for row in 0..height {
        let yr = &y[row * y_stride..];
        let cr = (row / 2) * uv_stride;
        let o = &mut out[row * width * 4..(row + 1) * width * 4];
        for col in 0..width {
            let c = cr + (col / 2) * pixel_stride;
            let (yy, uu, vv) =
                (yr[col] as i32, u.get(c).copied().unwrap_or(128) as i32, v.get(c).copied().unwrap_or(128) as i32);
            let px = yuv_pixel(yy, uu, vv);
            o[col * 4..col * 4 + 4].copy_from_slice(&px);
        }
    }
}

/// Packed YUV 4:2:2 (YUYV: a webcam's own format) as straight RGBA and its luminance.
pub fn yuyv_to_rgba(width: usize, height: usize, yuyv: &[u8], stride: usize, out: &mut [u8], luminance: &mut [u8]) {
    for row in 0..height {
        let src = &yuyv[row * stride..];
        for pair in 0..width / 2 {
            let s = &src[pair * 4..pair * 4 + 4];
            let (y0, u, y1, v) = (s[0] as i32, s[1] as i32, s[2] as i32, s[3] as i32);
            let i = row * width + pair * 2;
            luminance[i] = s[0];
            luminance[i + 1] = s[2];
            out[i * 4..i * 4 + 4].copy_from_slice(&yuv_pixel(y0, u, v));
            out[i * 4 + 4..i * 4 + 8].copy_from_slice(&yuv_pixel(y1, u, v));
        }
    }
}

/// One pixel of BT.601 video-range YUV as opaque RGBA.
#[inline]
fn yuv_pixel(y: i32, u: i32, v: i32) -> [u8; 4] {
    let c = (y - 16).max(0) * 298;
    let (d, e) = (u - 128, v - 128);
    let clamp = |x: i32| ((x + 128) >> 8).clamp(0, 255) as u8;
    [clamp(c + 409 * e), clamp(c - 100 * d - 208 * e), clamp(c + 516 * d), 255]
}

/// Straight BGRA (a desktop camera's) as RGBA in place, and its luminance.
pub fn bgra_to_rgba(pixels: &mut [u8], luminance: &mut [u8]) {
    for (p, l) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(luminance.iter_mut()) {
        p.swap(0, 2);
        *l = ((77 * p[0] as u32 + 150 * p[1] as u32 + 29 * p[2] as u32) >> 8) as u8;
        p[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_cross_over() {
        for c in [CameraPermission::Granted, CameraPermission::Denied, CameraPermission::Unavailable] {
            assert_eq!(camera_permission(camera_status(c)), c);
        }
    }

    #[test]
    fn yuv_converts_as_bt601_says() {
        assert_eq!(yuv_pixel(235, 128, 128), [255, 255, 255, 255]);
        assert_eq!(yuv_pixel(16, 128, 128), [0, 0, 0, 255]);
        let red = yuv_pixel(81, 90, 240);
        assert!(red[0] > 250 && red[1] < 5 && red[2] < 5, "{red:?}");
        let mut out = vec![0u8; 2 * 2 * 4];
        let mut lum = vec![0u8; 4];
        yuyv_to_rgba(2, 2, &[235, 128, 16, 128, 16, 128, 235, 128], 4, &mut out, &mut lum);
        assert_eq!(lum, [235, 16, 16, 235]);
        assert_eq!(&out[..4], &[255, 255, 255, 255]);
    }
}
