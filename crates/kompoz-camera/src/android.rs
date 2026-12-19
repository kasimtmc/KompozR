//! (stage 19) The cameras on Android: KompozCamera (a Kotlin object of this crate's `android/` module, the Gradle
//! module :kompoz-camera) streams Camera2's YUV_420_888 frames from its own thread; the CAMERA permission is the app's
//! run-time permissions' (the core's: read and asked through its public
//! [`permissions_backend`](kompoz_ui::permissions::permissions_backend)); each frame's planes become here its
//! luminance and an RGBA picture. What its codes mean is plain Rust, tested on every host.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::CameraError;

/// What KompozCamera's `nativeOnError` says, with its text.
pub fn error_of(code: i32, message: String) -> CameraError {
    match code {
        0 => CameraError::NotAvailable,
        1 => CameraError::PermissionDenied,
        2 => CameraError::InUse,
        3 => CameraError::Disconnected,
        _ => CameraError::Failed(message),
    }
}

/// A camera facing's code for KompozCamera's `start`.
pub fn facing_code(facing: crate::CameraFacing) -> i32 {
    match facing {
        crate::CameraFacing::Back => 0,
        crate::CameraFacing::Front => 1,
        crate::CameraFacing::External => 2,
    }
}

#[cfg(target_os = "android")]
pub(crate) use java::{camera, load};

#[cfg(target_os = "android")]
mod java {
    use super::{error_of, facing_code};
    use crate::{
        CameraError, CameraEvent, CameraFrame, CameraPermission, CameraRequest, CameraSession, CameraSink,
        PlatformCamera, yuv420_to_rgba,
    };
    use kompoz_graphics::ImageBitmap;
    use kompoz_platform_sys::android::jni::{
        Env, Global, JNIEnv, JObject, MethodId, Vm, jboolean, jint, jlong, jvalue, native,
    };
    use kompoz_platform_sys::android::{VM, env, guard, log_error};
    use kompoz_ui::permissions::{ManifestPermission, PermissionAnswer, PermissionStatus, permissions_backend};
    use std::cell::{Cell, OnceCell, RefCell};
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::rc::Rc;
    use std::sync::Mutex;

    /// KompozCamera's class and its static methods.
    struct Java {
        class: Global,
        has_camera: MethodId,
        start: MethodId,
        stop: MethodId,
    }

    kompoz_runtime::tls::thread_local! {
        // (the UI thread's: the library loads, the app asks and the permission's answer comes there)
        static JAVA: OnceCell<Java> = const { OnceCell::new() };
        static PENDING: RefCell<HashMap<jlong, Box<dyn FnOnce(CameraPermission)>>> = RefCell::default();
        static NEXT: Cell<jlong> = const { Cell::new(1) };
    }

    /// The cameras streaming, by id: their sinks (frames come on each camera's thread).
    static SINKS: Mutex<Option<HashMap<jlong, CameraSink>>> = Mutex::new(None);

    fn sink_of(id: jlong) -> Option<CameraSink> {
        SINKS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&id).cloned()
    }

    /// KompozCamera found and its natives registered (JNI_OnLoad); logged if it isn't there (no camera then).
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/camera/KompozCamera")?;
            let java = Java {
                has_camera: env.static_method(&class, c"hasCamera", c"()Z")?,
                start: env.static_method(&class, c"start", c"(JIII)Z")?,
                stop: env.static_method(&class, c"stop", c"(J)V")?,
                class: env.new_global(class.object())?,
            };
            let natives = [
                native(
                    c"nativeOnFrame",
                    c"(JIILjava/nio/ByteBuffer;ILjava/nio/ByteBuffer;Ljava/nio/ByteBuffer;IIIZJ)V",
                    native_on_frame as *mut c_void,
                ),
                native(c"nativeOnError", c"(JI[B)V", native_on_error as *mut c_void),
            ];
            env.register_natives(&class, &natives).then_some(java)
        })();
        match found {
            Some(java) => JAVA.with(|j| drop(j.set(java))),
            None => log_error("kompoz: KompozCamera isn't there: no camera"),
        }
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        let env = VM.get().and_then(Vm::env)?;
        JAVA.with(|j| f(&env, j.get()?))
    }

    /// Android's cameras (where KompozCamera is there).
    pub(crate) fn camera() -> Option<Rc<dyn PlatformCamera>> {
        JAVA.with(|j| j.get().is_some()).then(|| Rc::new(AndroidCamera) as Rc<dyn PlatformCamera>)
    }

    struct AndroidCamera;

    impl PlatformCamera for AndroidCamera {
        /// None without a camera; else the CAMERA permission as the app's run-time permissions read it (not declared in
        /// the merged manifest: unavailable, and the log says why).
        fn permission(&self) -> CameraPermission {
            let there = with_java(|env, java| Some(env.call_static_boolean(java.class.object(), java.has_camera, &[])));
            if there != Some(true) {
                return CameraPermission::Unavailable;
            }
            permissions_backend().map_or(CameraPermission::Unavailable, |b| {
                crate::camera_permission(b.status(ManifestPermission::CAMERA))
            })
        }

        /// Asked as the app's other run-time permissions are (their dialog), the answer on the UI thread (where the
        /// run-time permissions' answers come); not asked where there is no camera or it is granted.
        fn request_permission(&self, done: Box<dyn FnOnce(CameraPermission)>) {
            let now = self.permission();
            let Some(backend) = permissions_backend()
                .filter(|_| !matches!(now, CameraPermission::Granted | CameraPermission::Unavailable))
            else {
                return done(now);
            };
            let id = NEXT.with(|n| n.replace(n.get() + 1));
            PENDING.with(|p| p.borrow_mut().insert(id, done));
            let answer = PermissionAnswer::new(move |given: Option<Vec<PermissionStatus>>| {
                let status = given.and_then(|s| s.first().copied()).unwrap_or_else(|| {
                    permissions_backend()
                        .map_or(PermissionStatus::Unavailable, |b| b.status(ManifestPermission::CAMERA))
                });
                if let Some(done) = PENDING.with(|p| p.borrow_mut().remove(&id)) {
                    done(crate::camera_permission(status));
                }
            });
            backend.request(&[ManifestPermission::CAMERA.to_string()], answer);
        }

        fn open_settings(&self) -> bool {
            kompoz_ui::permissions::permissions_backend().is_some_and(|p| p.open_app_settings(Box::new(|| {})))
        }

        fn start(&self, request: &CameraRequest, sink: CameraSink) -> Result<Box<dyn CameraSession>, CameraError> {
            let id = NEXT.with(|n| n.replace(n.get() + 1));
            SINKS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(id, sink);
            let args = [
                jvalue::from(id),
                jvalue::from(facing_code(request.facing)),
                jvalue::from(request.width),
                jvalue::from(request.height),
            ];
            let started = with_java(|env, java| Some(env.call_static_boolean(java.class.object(), java.start, &args)));
            if started != Some(true) {
                remove(id);
                return Err(CameraError::NotAvailable);
            }
            Ok(Box::new(Session(id)))
        }
    }

    fn remove(id: jlong) {
        if let Some(sinks) = SINKS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            sinks.remove(&id);
        }
    }

    /// A camera streaming; dropped, KompozCamera stops it (waiting for its thread) and its sink goes.
    struct Session(jlong);

    impl CameraSession for Session {}

    impl Drop for Session {
        fn drop(&mut self) {
            let id = self.0;
            with_java(|env, java| {
                env.call_static_void(java.class.object(), java.stop, &[jvalue::from(id)]).then_some(())
            });
            remove(id);
        }
    }

    extern "system" fn native_on_error(raw: *mut JNIEnv, _: JObject, id: jlong, code: jint, message: JObject) {
        guard("KompozCamera.nativeOnError", (), || {
            // SAFETY: the env of this native call.
            let env = unsafe { env(raw) };
            if let Some(sink) = sink_of(id) {
                sink(CameraEvent::Error(error_of(code, env.utf8(message).unwrap_or_default())));
            }
        });
    }

    /// A frame's planes (on the camera's thread): its luminance and its picture, to the camera's sink.
    #[allow(clippy::too_many_arguments)]
    extern "system" fn native_on_frame(
        raw: *mut JNIEnv,
        _: JObject,
        id: jlong,
        width: jint,
        height: jint,
        y: JObject,
        y_stride: jint,
        u: JObject,
        v: JObject,
        uv_stride: jint,
        uv_pixel_stride: jint,
        rotation: jint,
        mirrored: jboolean,
        timestamp: jlong,
    ) {
        guard("KompozCamera.nativeOnFrame", (), || {
            let Some(sink) = sink_of(id) else { return };
            // SAFETY: the env of this native call.
            let env = unsafe { env(raw) };
            let (Some(yb), Some(ub), Some(vb)) = (env.direct_buffer(y), env.direct_buffer(u), env.direct_buffer(v))
            else {
                return;
            };
            let (w, h, ys) = (width.max(0) as usize, height.max(0) as usize, y_stride.max(0) as usize);
            if w == 0 || h == 0 || yb.len() < ys * (h - 1) + w {
                return;
            }
            let mut luminance = Vec::with_capacity(w * h);
            for row in 0..h {
                luminance.extend_from_slice(&yb[row * ys..row * ys + w]);
            }
            let mut rgba = vec![0u8; w * h * 4];
            yuv420_to_rgba(w, h, yb, ys, ub, vb, uv_stride.max(0) as usize, uv_pixel_stride.max(1) as usize, &mut rgba);
            let image = ImageBitmap::from_pixels(width, height, rgba);
            sink(CameraEvent::Frame(CameraFrame {
                width,
                height,
                rotation_degrees: rotation,
                mirrored: mirrored != 0,
                luminance: luminance.into(),
                image,
                timestamp_nanos: timestamp,
            }));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kompoz_cameras_codes_are_told_apart() {
        assert_eq!(error_of(2, "x".into()), CameraError::InUse);
        assert_eq!(error_of(9, "why".into()), CameraError::Failed("why".into()));
    }
}
