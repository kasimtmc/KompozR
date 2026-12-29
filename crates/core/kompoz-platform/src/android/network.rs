//! What the app reads through Java on its worker threads (KompozContent, its threads attached to the VM; its HTTP is
//! the core HTTP layer's, KompozHttp: `kompoz_platform_sys::android::http`): a `content://` URI's bytes (or its file
//! descriptor: what `kompoz_graphics::image_size` reads an image's header from) through the ContentResolver and
//! what stamps them — kompoz-platform-sys's ([`kompoz_platform_sys::android::content`]: the KompozR libraries'
//! backends read with them too) —, and here the pictures our decoders lack (HEIF, AVIF) decoded by BitmapFactory
//! (KompozContent's `decodeImage`: the image loader's fallback decoder). BitmapFactory rather than ImageDecoder: that
//! one always turns a picture as its file says, where the loader does it as the request says; what else it does
//! better, animations, KompozR's decoders do, and both decode with the same codecs. KompozContent's methods are found
//! as the library loads (on the UI thread: a worker thread's class loader can't see the app's classes).
//!
//! (stage 20) And kompoz-ui's `ContentResolver.call` ([`AndroidContentResolver`]): another app's content provider's
//! method called through KompozContent's `callProvider` on the calling thread, its bundles crossing in
//! kompoz-platform-sys's `bundle_wire` format.

use super::jni::{Env, Global, MethodId, jvalue};
use super::log_error;
use kompoz_graphics::{ImageBitmap, ImageColors};
use kompoz_ui::platform::ImageRequestSize;
use std::sync::OnceLock;

pub use kompoz_platform_sys::android::content::read_content;
pub use kompoz_platform_sys::android::thread_env;

/// KompozContent's class and its `decodeImage`.
struct Decoder {
    class: Global,
    decode_image: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (never dropped: a static), so no thread deletes it while another uses it.
#[allow(unsafe_code)]
unsafe impl Send for Decoder {}
// SAFETY: as above; its method id is a plain identifier.
#[allow(unsafe_code)]
unsafe impl Sync for Decoder {}

static DECODER: OnceLock<Decoder> = OnceLock::new();

/// KompozContent's methods found (JNI_OnLoad, on the UI thread): its `content://` reads and KompozHttp's
/// (kompoz-platform-sys's), its `decodeImage` set as the image loader's fallback decoder.
pub(super) fn load(env: &Env<'_>) -> bool {
    if !kompoz_platform_sys::android::content::load(env) {
        return false;
    }
    kompoz_ui::content_resolver::set_content_resolver_backend(Some(std::sync::Arc::new(AndroidContentResolver)));
    kompoz_graphics::set_image_file_opener(Some(open_image_file));
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/KompozContent")?;
        let decode_image = env.static_method(&class, c"decodeImage", c"([BIIZII)[I")?;
        Some(Decoder { class: env.new_global(class.object())?, decode_image })
    })();
    let Some(decoder) = found else {
        log_error("kompoz: KompozContent's decodeImage isn't there: no BitmapFactory");
        return false;
    };
    let _ = DECODER.set(decoder);
    crate::image_loader::set_fallback_decoder(Some(decode));
    true
}

/// kompoz-ui's content resolver on Android: `ContentResolver.call(authority, method, arg, extras)` with the app's
/// context, on the calling thread (attached to the VM as it first calls), what Java throws read by its class.
struct AndroidContentResolver;

impl kompoz_ui::content_resolver::PlatformContentResolver for AndroidContentResolver {
    fn call(
        &self,
        authority: &str,
        method: &str,
        arg: Option<&str>,
        extras: Option<&kompoz_ui::content_resolver::BundleEntries>,
    ) -> Result<Option<kompoz_ui::content_resolver::BundleEntries>, kompoz_ui::content_resolver::ContentResolverError>
    {
        use kompoz_ui::content_resolver::ContentResolverError;
        match kompoz_platform_sys::android::content::call_provider(authority, method, arg, extras) {
            Some(Ok(answer)) => Ok(answer),
            Some(Err((class, message))) => {
                Err(ContentResolverError::of_exception(&class, message.as_deref().unwrap_or_default()))
            }
            None => Err(ContentResolverError::Provider {
                class: "IllegalStateException".into(),
                message: "kompoz: the provider's call didn't cross JNI (KompozContent's callProvider)".into(),
            }),
        }
    }
}

/// A `content://` URI's document for [`kompoz_graphics::image_size`]: its file descriptor where it can be seeked (an
/// image's header read without the rest), else (a pipe, a provider's stream) its bytes.
fn open_image_file(uri: &str) -> Option<Box<dyn kompoz_graphics::SeekRead>> {
    use std::io::Seek;
    if !uri.starts_with("content://") {
        return None;
    }
    if let Some(mut file) = kompoz_platform_sys::android::content::open_content(uri)
        && file.stream_position().is_ok()
    {
        return Some(Box::new(file));
    }
    read_content(uri).map(|bytes| Box::new(std::io::Cursor::new(bytes)) as Box<dyn kompoz_graphics::SeekRead>)
}

/// A picture BitmapFactory decodes (the formats ours lack), for `size` as the loader asks (scaled down by a power of
/// two as far as it allows, and as far as its most each way says).
fn decode(bytes: &[u8], size: ImageRequestSize) -> Option<(ImageBitmap, (i32, i32))> {
    let decoder = DECODER.get()?;
    let ints = (|| {
        let env = thread_env()?;
        let data = env.new_bytes(bytes)?;
        let args = [
            jvalue::from(data.object()),
            jvalue::from(size.width.max(0)),
            jvalue::from(size.height.max(0)),
            jvalue::from(size.fill),
            jvalue::from(size.max_width.max(0)),
            jvalue::from(size.max_height.max(0)),
        ];
        let result = env.call_static_object(decoder.class.object(), decoder.decode_image, &args)?;
        Some(env.ints(result.object()))
    })()?;
    image_of_ints(&ints)
}

/// BitmapFactory's answer as a bitmap and the picture's own size: `[width, height, colors, full width, full height]`,
/// then its straight pixels, sRGB as ARGB (colors 0) or Display P3 as the bitmap has them in memory (1: R, G, B, A
/// bytes).
fn image_of_ints(ints: &[i32]) -> Option<(ImageBitmap, (i32, i32))> {
    let [width, height, colors, full_width, full_height] = *ints.first_chunk::<5>()?;
    let pixels = &ints[5..];
    if width <= 0 || height <= 0 || pixels.len() < width as usize * height as usize {
        return None;
    }
    let full = (full_width.max(width), full_height.max(height));
    if colors == 1 {
        let rgba = pixels.iter().flat_map(|p| p.to_ne_bytes()).collect();
        return Some((ImageBitmap::from_pixels_in(width, height, rgba, Some(ImageColors::display_p3()))?, full));
    }
    let rgba = pixels.iter().flat_map(|&p| {
        let [a, r, g, b] = (p as u32).to_be_bytes();
        [r, g, b, a]
    });
    Some((ImageBitmap::from_pixels(width, height, rgba.collect())?, full))
}
