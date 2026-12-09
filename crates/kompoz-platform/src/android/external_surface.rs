//! (stage 17 A1) The external surfaces' engine on Android (kompoz-foundation's `AndroidExternalSurface` and
//! `AndroidEmbeddedExternalSurface`): KompozExternalSurface (a SurfaceView of its own in the activity's window, laid
//! out where the composable is, at its z order; KompozView made translucent and put over the surfaces behind it while
//! there are any) and KompozEmbeddedSurface (a SurfaceTexture whose frames come back as RGBA, drawn by KompozR) —
//! Kotlin classes of this crate's `android/` module. Their surfaces' coming, changes and going are told to the
//! composable as they happen, on the UI thread (what the app's callbacks do runs before Android's callbacks return:
//! it stops drawing into a surface before `surfaceDestroyed` does): a surface as its `ANativeWindow *` (a reference
//! of ours, released once the app was told it went) and its `android.view.Surface` (a global reference, the same).
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::app::VM;
use super::jni::{Env, Global, JNIEnv, JObject, MethodId, jint, jlong, jvalue, native};
use super::log_error;
use super::natives::{env, guard};
use super::ndk::NativeWindow;
use kompoz_foundation::external_surface::{
    AndroidExternalSurfaceZOrder, AndroidSurface, ExternalSurfaceConfig, ExternalSurfaceEngine, ExternalSurfaceEvents,
    ExternalSurfaceKind, set_external_surface_factory,
};
use kompoz_graphics::IntRect;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::rc::Rc;
use std::sync::OnceLock;

/// One of the two classes and its methods.
struct Class {
    class: Global,
    make: MethodId,
    configure: MethodId,
    place: MethodId,
    destroy: MethodId,
}

/// KompozExternalSurface's and KompozEmbeddedSurface's.
struct Java {
    composited: Class,
    embedded: Class,
}

// SAFETY: global references are valid on every thread (JNI's "global references ... can be used across threads"),
// these the process's for good (a static, never dropped); the method ids are plain identifiers. Only the UI thread
// calls through them.
unsafe impl Send for Java {}
// SAFETY: as above.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// A surface the app was given: what it is made of, kept until the app was told it went.
struct Given {
    _window: NativeWindow,
    _surface: Global,
}

kompoz_runtime::tls::thread_local! {
    /// The engines' composables, by their ids (what the Kotlin classes' natives are given).
    static ENGINES: RefCell<HashMap<jlong, ExternalSurfaceEvents>> = RefCell::new(HashMap::new());
    /// The surfaces given now, by their engines' ids.
    static GIVEN: RefCell<HashMap<jlong, Given>> = RefCell::new(HashMap::new());
    static NEXT: Cell<jlong> = const { Cell::new(1) };
}

fn next_id() -> jlong {
    NEXT.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    })
}

/// The classes found and their natives registered (JNI_OnLoad, on the UI thread, where the app's classes are), the
/// engine maker set; logged if they aren't there (the composables then show nothing).
pub(super) fn load(env: &Env<'_>) {
    let class = |name: &CStr, frame: bool| -> Option<Class> {
        let class = env.find_class(name)?;
        let m = |name: &CStr, signature: &CStr| env.method(&class, name, signature);
        let made = Class {
            make: env.static_method(
                &class,
                c"make",
                if frame {
                    c"(J)Ldev/kompozr/KompozEmbeddedSurface;"
                } else {
                    c"(J)Ldev/kompozr/KompozExternalSurface;"
                },
            )?,
            configure: m(c"configure", c"(ZIIIZ)V")?,
            place: m(c"place", c"(IIIIZIIII)V")?,
            destroy: m(c"destroy", c"()V")?,
            class: env.new_global(class.object())?,
        };
        let mut natives = vec![
            native(c"nativeCreated", c"(JLandroid/view/Surface;II)V", native_created as *mut c_void),
            native(c"nativeChanged", c"(JII)V", native_changed as *mut c_void),
            native(c"nativeDestroyed", c"(J)V", native_destroyed as *mut c_void),
        ];
        if frame {
            natives.push(native(c"nativeFrame", c"(JLjava/nio/ByteBuffer;III)V", native_frame as *mut c_void));
        }
        env.register_natives(&class, &natives).then_some(made)
    };
    let found = (|| {
        Some(Java {
            composited: class(c"dev/kompozr/KompozExternalSurface", false)?,
            embedded: class(c"dev/kompozr/KompozEmbeddedSurface", true)?,
        })
    })();
    let Some(java) = found else {
        log_error("kompoz: KompozExternalSurface isn't there: external surfaces show nothing");
        return;
    };
    let _ = JAVA.set(java);
    set_external_surface_factory(Some(Rc::new(|kind: ExternalSurfaceKind, events: ExternalSurfaceEvents| {
        AndroidSurfaceEngine::new(kind, events).map(|e| Box::new(e) as Box<dyn ExternalSurfaceEngine>)
    })));
}

/// The UI thread's env and the classes.
fn java() -> Option<(Env<'static>, &'static Java)> {
    Some((VM.get()?.env()?, JAVA.get()?))
}

/// An external surface composable's view (or SurfaceTexture).
struct AndroidSurfaceEngine {
    id: jlong,
    kind: ExternalSurfaceKind,
    object: Global,
}

impl AndroidSurfaceEngine {
    fn new(kind: ExternalSurfaceKind, events: ExternalSurfaceEvents) -> Option<AndroidSurfaceEngine> {
        let (env, java) = java()?;
        let class = Self::class_of(java, kind);
        let id = next_id();
        let object = env.call_static_object(class.class.object(), class.make, &[id.into()])?;
        let object = env.new_global(object.object())?;
        ENGINES.with(|e| e.borrow_mut().insert(id, events));
        Some(AndroidSurfaceEngine { id, kind, object })
    }

    fn class_of(java: &Java, kind: ExternalSurfaceKind) -> &Class {
        match kind {
            ExternalSurfaceKind::Composited => &java.composited,
            ExternalSurfaceKind::Embedded => &java.embedded,
        }
    }

    fn call(&self, method: impl FnOnce(&Class) -> MethodId, args: &[jvalue]) {
        if let Some((env, java)) = java() {
            env.call_void(self.object.object(), method(Self::class_of(java, self.kind)), args);
        }
    }
}

impl Drop for AndroidSurfaceEngine {
    fn drop(&mut self) {
        // (its surface destroyed as its view goes: the app told through the natives, before they're forgotten)
        self.call(|c| c.destroy, &[]);
        ENGINES.with(|e| e.borrow_mut().remove(&self.id));
        GIVEN.with(|g| g.borrow_mut().remove(&self.id));
    }
}

/// A z order's code (KompozExternalSurface's `Z_*`).
fn z_code(z: AndroidExternalSurfaceZOrder) -> jint {
    match z {
        AndroidExternalSurfaceZOrder::Behind => 0,
        AndroidExternalSurfaceZOrder::MediaOverlay => 1,
        AndroidExternalSurfaceZOrder::OnTop => 2,
    }
}

impl ExternalSurfaceEngine for AndroidSurfaceEngine {
    fn configure(&mut self, c: &ExternalSurfaceConfig) {
        let args = [
            jvalue::from(c.is_opaque),
            jvalue::from(c.surface_size.width),
            jvalue::from(c.surface_size.height),
            jvalue::from(z_code(c.z_order)),
            jvalue::from(c.is_secure),
        ];
        self.call(|c| c.configure, &args);
    }

    fn place(&mut self, bounds: IntRect, visible: Option<IntRect>) {
        let v = visible.unwrap_or_default();
        let args = [
            jvalue::from(bounds.left),
            jvalue::from(bounds.top),
            jvalue::from(bounds.right - bounds.left),
            jvalue::from(bounds.bottom - bounds.top),
            jvalue::from(visible.is_some()),
            jvalue::from(v.left),
            jvalue::from(v.top),
            jvalue::from(v.right),
            jvalue::from(v.bottom),
        ];
        self.call(|c| c.place, &args);
    }
}

fn events(id: jlong) -> Option<ExternalSurfaceEvents> {
    ENGINES.with(|e| e.borrow().get(&id).cloned())
}

/// `nativeCreated(id, surface, width, height)`: the composable's surface made.
extern "system" fn native_created(raw: *mut JNIEnv, _: JObject, id: jlong, surface: JObject, w: jint, h: jint) {
    guard("KompozExternalSurface.nativeCreated", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        let Some(events) = events(id) else { return };
        let (Some(window), Some(global)) = (NativeWindow::from_surface(&env, surface), env.new_global(surface)) else {
            log_error("kompoz: an external surface's window couldn't be had");
            return;
        };
        let vm = VM.get().map_or(0, |vm| vm.address());
        let given = AndroidSurface::new(window.address(), global.object().raw() as usize, vm);
        GIVEN.with(|g| g.borrow_mut().insert(id, Given { _window: window, _surface: global }));
        events.created(given, w, h);
    })
}

/// `nativeChanged(id, width, height)`: its size changed.
extern "system" fn native_changed(_: *mut JNIEnv, _: JObject, id: jlong, w: jint, h: jint) {
    guard("KompozExternalSurface.nativeChanged", (), || {
        if let Some(events) = events(id) {
            events.changed(w, h);
        }
    })
}

/// `nativeDestroyed(id)`: it goes (the app stops drawing into it before this returns); then let go of.
extern "system" fn native_destroyed(_: *mut JNIEnv, _: JObject, id: jlong) {
    guard("KompozExternalSurface.nativeDestroyed", (), || {
        if let Some(events) = events(id) {
            events.destroyed();
        }
        GIVEN.with(|g| g.borrow_mut().remove(&id));
    })
}

/// `nativeFrame(id, pixels, width, height, rowStride)`: an embedded surface's newest frame (premultiplied RGBA).
extern "system" fn native_frame(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    pixels: JObject,
    w: jint,
    h: jint,
    stride: jint,
) {
    guard("KompozEmbeddedSurface.nativeFrame", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        let Some(events) = events(id) else { return };
        let Some(data) = env.direct_buffer(pixels) else { return };
        let (w, h, stride) = (w.max(0) as usize, h.max(0) as usize, stride.max(0) as usize);
        if w == 0 || h == 0 || stride < w * 4 || data.len() < stride * (h - 1) + w * 4 {
            return;
        }
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            rgba[y * w * 4..(y + 1) * w * 4].copy_from_slice(&data[y * stride..y * stride + w * 4]);
        }
        events.frame(w as i32, h as i32, &rgba);
    })
}
