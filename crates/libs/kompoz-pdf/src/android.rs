//! (stage 20) PDF pages on Android: KompozPdf (a Kotlin object of this crate's `android/` module) opens documents with
//! Android's `android.graphics.pdf.PdfRenderer` — a path, or a `content://` URI through the content resolver — and
//! renders their pages into ARGB_8888 bitmaps whose bytes (RGBA in memory) it returns. A document is a handle (a
//! positive number) KompozPdf keeps; a failed open a negative code, what [`error_of`] turns into a [`PdfError`] (plain
//! Rust, tested on every host).
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::PdfError;

// KompozPdf.open's codes for what failed.
pub const ERROR_IO: i64 = -1;
pub const ERROR_NOT_PDF: i64 = -2;
pub const ERROR_PASSWORD: i64 = -3;
pub const ERROR_UNSUPPORTED: i64 = -4;

/// The error of KompozPdf.open's negative `code`, with the exception's message it gave.
pub fn error_of(code: i64, message: String) -> PdfError {
    match code {
        ERROR_IO => PdfError::Io(message),
        ERROR_PASSWORD => PdfError::PasswordRequired,
        ERROR_UNSUPPORTED => PdfError::Unsupported(message),
        ERROR_NOT_PDF => PdfError::NotPdf(message),
        _ => PdfError::NotPdf(format!("KompozPdf's code {code}: {message}")),
    }
}

/// KompozPdf.render's mode of a [`PdfRenderMode`](crate::PdfRenderMode): PdfRenderer's `RENDER_MODE_FOR_DISPLAY` (1)
/// or `RENDER_MODE_FOR_PRINT` (2).
pub fn mode_code(mode: crate::PdfRenderMode) -> i32 {
    match mode {
        crate::PdfRenderMode::ForDisplay => 1,
        crate::PdfRenderMode::ForPrint => 2,
    }
}

#[cfg(target_os = "android")]
pub(crate) use java::{backend, load};

#[cfg(target_os = "android")]
mod java {
    use super::{error_of, mode_code};
    use crate::{PdfBackend, PdfBackendDocument, PdfEngine, PdfError, PdfRenderMode};
    use kompoz_platform_sys::android::jni::{Env, Global, JObject, MethodId, jvalue};
    use kompoz_platform_sys::android::{log_error, thread_env};
    use std::sync::{Arc, OnceLock};

    struct Java {
        class: Global,
        open: MethodId,
        last_error: MethodId,
        page_count: MethodId,
        page_size: MethodId,
        render: MethodId,
        close: MethodId,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"); this one is the process's for good (a static, never dropped).
    unsafe impl Send for Java {}
    // SAFETY: as above; its method ids are plain identifiers.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();

    /// KompozPdf found (JNI_OnLoad, on a thread whose class loader is the app's).
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/pdf/KompozPdf")?;
            Some(Java {
                open: env.static_method(&class, c"open", c"(Ljava/lang/String;Ljava/lang/String;)J")?,
                last_error: env.static_method(&class, c"lastError", c"()Ljava/lang/String;")?,
                page_count: env.static_method(&class, c"pageCount", c"(J)I")?,
                page_size: env.static_method(&class, c"pageSize", c"(JI)[F")?,
                render: env.static_method(&class, c"render", c"(JIIII)[B")?,
                close: env.static_method(&class, c"close", c"(J)V")?,
                class: env.new_global(class.object())?,
            })
        })();
        match found {
            Some(java) => {
                let _ = JAVA.set(java);
            }
            None => {
                log_error("kompoz: KompozPdf isn't there (the app's Gradle project lacks :kompoz-pdf): no PDF pages")
            }
        }
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        f(&thread_env()?, JAVA.get()?)
    }

    /// Android's PdfRenderer as the engine, if KompozPdf is there.
    pub(crate) fn backend() -> Result<Arc<dyn PdfBackend>, String> {
        JAVA.get().map(|_| Arc::new(AndroidPdf) as Arc<dyn PdfBackend>).ok_or_else(|| {
            "KompozPdf isn't there: the app's Gradle project doesn't include kompoz-pdf's module (:kompoz-pdf)".into()
        })
    }

    struct AndroidPdf;

    impl PdfBackend for AndroidPdf {
        fn engine(&self) -> PdfEngine {
            PdfEngine::Android
        }

        fn open(&self, source: &str, password: Option<&str>) -> Result<Box<dyn PdfBackendDocument>, PdfError> {
            let opened = with_java(|env, java| {
                let s = env.new_string(source)?;
                let p = match password {
                    Some(p) => Some(env.new_string(p)?),
                    None => None,
                };
                let null = JObject::null();
                let handle = env.call_static_long(
                    java.class.object(),
                    java.open,
                    &[jvalue::from(s.object()), jvalue::from(p.as_ref().map_or(null, |p| p.object()))],
                )?;
                if handle > 0 {
                    return Some(Ok(handle));
                }
                let message = env
                    .call_static_object(java.class.object(), java.last_error, &[])
                    .and_then(|m| env.string(m.object()))
                    .unwrap_or_default();
                Some(Err(error_of(handle, message)))
            })
            .unwrap_or_else(|| Err(PdfError::Unsupported("KompozPdf couldn't be called".into())))?;
            let page_count = with_java(|env, java| {
                env.call_static_int(java.class.object(), java.page_count, &[jvalue::from(opened)])
            })
            .unwrap_or(0);
            Ok(Box::new(Document { handle: opened, page_count }))
        }
    }

    struct Document {
        handle: i64,
        page_count: i32,
    }

    impl Drop for Document {
        fn drop(&mut self) {
            with_java(|env, java| {
                env.call_static_void(java.class.object(), java.close, &[jvalue::from(self.handle)]).then_some(())
            });
        }
    }

    impl PdfBackendDocument for Document {
        fn page_count(&self) -> i32 {
            self.page_count
        }

        fn page_size(&self, index: i32) -> Result<(f32, f32), PdfError> {
            with_java(|env, java| {
                let size = env.call_static_object(
                    java.class.object(),
                    java.page_size,
                    &[jvalue::from(self.handle), jvalue::from(index)],
                )?;
                match env.floats(size.object())[..] {
                    [w, h] => Some((w, h)),
                    _ => None,
                }
            })
            .ok_or_else(|| PdfError::NotPdf(format!("page {index}'s size couldn't be read")))
        }

        fn render(&self, index: i32, width: i32, height: i32, mode: PdfRenderMode) -> Result<Vec<u8>, PdfError> {
            with_java(|env, java| {
                let args = [
                    jvalue::from(self.handle),
                    jvalue::from(index),
                    jvalue::from(width),
                    jvalue::from(height),
                    jvalue::from(mode_code(mode)),
                ];
                let pixels = env.call_static_object(java.class.object(), java.render, &args)?;
                env.bytes(pixels.object())
            })
            .filter(|p| p.len() >= width as usize * height as usize * 4)
            .ok_or_else(|| PdfError::RenderFailed(format!("PdfRenderer couldn't render page {index}")))
        }
    }
}
