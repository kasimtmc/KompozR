//! (stage 21) "Open with" on macOS ([`Workspace`]): NSWorkspace's apps for a file (`URLsForApplicationsToOpenURL`,
//! the default `URLForApplicationToOpenURL`) or a type (its `UTType`'s, `URLsForApplicationsToOpenContentType`),
//! each one's bundle identifier, display name and icon (`iconForFile`, drawn in pixels); files opened with one
//! (`openURLs:withApplicationAtURL:configuration:completionHandler:`), "make default"
//! (`setDefaultApplicationAtURL:toOpenContentType:completionHandler:`), and an open panel of the apps (in
//! /Applications, apps only, as the Finder's "Open With > Other…") whose choice opens the file.
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{AppIcon, AppInfo, OpenWithBackend, OpenWithError, OpenWithFeature};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{AllocAnyThread, MainThreadMarker, msg_send};
use objc2_app_kit::{
    NSBitmapImageRep, NSGraphicsContext, NSImage, NSModalResponseOK, NSOpenPanel, NSRunningApplication, NSWorkspace,
    NSWorkspaceOpenConfiguration,
};
use objc2_foundation::{NSArray, NSBundle, NSError, NSFileManager, NSPoint, NSRect, NSSize, NSString, NSURL};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long NSWorkspace may take to say it opened the files.
const TIMEOUT: Duration = Duration::from_secs(30);
/// The icons' size, pixels.
const ICON_SIZE: usize = 128;

pub(crate) struct Workspace;

fn url_of(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

/// The `UTType` of a MIME type (`UTType typeWithMIMEType:`), none where the system knows none.
fn content_type(mime_type: &str) -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"UTType")?;
    // SAFETY: UTType's class method, taking an NSString, answering a UTType or nil.
    unsafe { msg_send![class, typeWithMIMEType: &*NSString::from_str(mime_type)] }
}

fn error_text(error: *mut NSError) -> Option<String> {
    // SAFETY: a completion handler's error: nil, or an NSError alive for the call.
    unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string())
}

/// An app's bundle identifier (its path where it has none), its name, its icon.
fn app_of(url: &NSURL, default: Option<&NSURL>) -> Option<AppInfo> {
    let path = url.path()?.to_string();
    let id =
        NSBundle::bundleWithURL(url).and_then(|b| b.bundleIdentifier()).map(|s| s.to_string()).unwrap_or(path.clone());
    let name = NSFileManager::defaultManager().displayNameAtPath(&NSString::from_str(&path)).to_string();
    let name = name.strip_suffix(".app").unwrap_or(&name).to_string();
    let icon = pixels(&NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&path)));
    let is_default = default.is_some_and(|d| d.path().is_some_and(|p| p.to_string() == path));
    Some(AppInfo { id, name, icon, is_default })
}

/// An image drawn `ICON_SIZE` pixels square: its RGBA pixels, not premultiplied.
fn pixels(image: &NSImage) -> Option<AppIcon> {
    let size = ICON_SIZE as isize;
    let rgb = NSString::from_str("NSDeviceRGBColorSpace");
    // SAFETY: NSBitmapImageRep's initializer of a bitmap it allocates itself (no planes given), 8-bit RGBA,
    // premultiplied (what a graphics context draws into).
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            size,
            size,
            8,
            4,
            true,
            false,
            &rgb,
            size * 4,
            32,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    image.drawInRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(size as f64, size as f64)));
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    let data = rep.bitmapData();
    if data.is_null() {
        return None;
    }
    // SAFETY: the bitmap's data: `size` rows of `size * 4` bytes, alive as long as `rep`.
    let premultiplied = unsafe { std::slice::from_raw_parts(data, ICON_SIZE * ICON_SIZE * 4) };
    let mut rgba = Vec::with_capacity(premultiplied.len());
    for p in premultiplied.as_chunks::<4>().0.iter() {
        let a = p[3] as u32;
        let un = |c: u8| (c as u32 * 255 + a / 2).checked_div(a).map_or(0, |v| v.min(255) as u8);
        rgba.extend_from_slice(&[un(p[0]), un(p[1]), un(p[2]), p[3]]);
    }
    Some(AppIcon::Pixels { width: ICON_SIZE as u32, height: ICON_SIZE as u32, rgba })
}

/// The app of a bundle identifier (or the path an app without one is known by).
fn app_url(app_id: &str) -> Result<Retained<NSURL>, OpenWithError> {
    if app_id.starts_with('/') && Path::new(app_id).exists() {
        return Ok(url_of(Path::new(app_id)));
    }
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(app_id))
        .ok_or_else(|| OpenWithError::NoSuchApp(app_id.to_string()))
}

/// `paths` opened with the app at `app`, waiting for NSWorkspace to say it did.
fn open_at(app: &NSURL, paths: &[PathBuf]) -> Result<(), OpenWithError> {
    let urls: Vec<Retained<NSURL>> = paths.iter().map(|p| url_of(p)).collect();
    let urls = NSArray::from_retained_slice(&urls);
    let (tx, rx) = mpsc::channel();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let done = RcBlock::new(move |_: *mut NSRunningApplication, error: *mut NSError| {
        if let Some(tx) = tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(error_text(error));
        }
    });
    NSWorkspace::sharedWorkspace().openURLs_withApplicationAtURL_configuration_completionHandler(
        &urls,
        app,
        &NSWorkspaceOpenConfiguration::configuration(),
        Some(&done),
    );
    match rx.recv_timeout(TIMEOUT) {
        Ok(None) => Ok(()),
        Ok(Some(why)) => Err(OpenWithError::Failed(why)),
        Err(_) => Err(OpenWithError::Failed("NSWorkspace didn't say whether the app opened them".into())),
    }
}

impl OpenWithBackend for Workspace {
    fn is_available(&self, _: OpenWithFeature) -> bool {
        true
    }

    fn apps_for(&self, path: Option<&Path>, mime_type: &str) -> Result<Vec<AppInfo>, OpenWithError> {
        let ws = NSWorkspace::sharedWorkspace();
        let (urls, default): (Retained<NSArray<NSURL>>, Option<Retained<NSURL>>) = match path {
            Some(p) => {
                let url = url_of(p);
                (ws.URLsForApplicationsToOpenURL(&url), ws.URLForApplicationToOpenURL(&url))
            }
            None => {
                let Some(t) = content_type(mime_type) else { return Ok(Vec::new()) };
                // SAFETY: NSWorkspace's methods taking a UTType (macOS 12), answering an array of URLs, and a URL or
                // nil.
                unsafe {
                    (
                        msg_send![&*ws, URLsForApplicationsToOpenContentType: &*t],
                        msg_send![&*ws, URLForApplicationToOpenContentType: &*t],
                    )
                }
            }
        };
        let apps = urls.iter().filter_map(|u| app_of(&u, default.as_deref())).collect();
        Ok(crate::default_first(apps))
    }

    fn open_with(&self, app_id: &str, paths: &[PathBuf], _: &[String]) -> Result<(), OpenWithError> {
        open_at(&*app_url(app_id)?, paths)
    }

    fn choose_app_for(&self, path: &Path, _: &str) -> Result<(), OpenWithError> {
        // (the panel on the main thread, this thread waiting for its choice)
        let (tx, rx) = mpsc::channel::<Option<PathBuf>>();
        dispatch2::DispatchQueue::main().exec_async(move || {
            let Some(mtm) = MainThreadMarker::new() else { return };
            let panel = NSOpenPanel::openPanel(mtm);
            panel.setCanChooseFiles(true);
            panel.setCanChooseDirectories(false);
            panel.setAllowsMultipleSelection(false);
            panel.setDirectoryURL(Some(&url_of(Path::new("/Applications"))));
            if let Some(class) = AnyClass::get(c"UTType") {
                // SAFETY: UTType's class method answering the app bundles' type; NSSavePanel's
                // allowedContentTypes (macOS 11) set to it.
                unsafe {
                    let apps: Option<Retained<AnyObject>> =
                        msg_send![class, typeWithIdentifier: &*NSString::from_str("com.apple.application-bundle")];
                    if let Some(apps) = apps {
                        let types = NSArray::from_retained_slice(&[apps]);
                        let _: () = msg_send![&*panel, setAllowedContentTypes: &*types];
                    }
                }
            }
            let chosen = (panel.runModal() == NSModalResponseOK)
                .then(|| panel.URL().and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string())))
                .flatten();
            let _ = tx.send(chosen);
        });
        match rx.recv() {
            Ok(Some(app)) => open_at(&url_of(&app), &[path.to_path_buf()]),
            Ok(None) => Err(OpenWithError::Cancelled),
            Err(_) => Err(OpenWithError::Failed("the panel couldn't be shown".into())),
        }
    }

    fn set_default_app(&self, app_id: &str, mime_type: &str) -> Result<(), OpenWithError> {
        let app = app_url(app_id)?;
        let t = content_type(mime_type)
            .ok_or_else(|| OpenWithError::Failed(format!("the system knows no type {mime_type}")))?;
        let (tx, rx) = mpsc::channel();
        let tx = Arc::new(Mutex::new(Some(tx)));
        let done = RcBlock::new(move |error: *mut NSError| {
            if let Some(tx) = tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = tx.send(error_text(error));
            }
        });
        let ws = NSWorkspace::sharedWorkspace();
        // SAFETY: NSWorkspace's method (macOS 12) taking an app's URL, a UTType and a completion block.
        let _: () = unsafe {
            msg_send![&*ws, setDefaultApplicationAtURL: &*app, toOpenContentType: &*t, completionHandler: &*done]
        };
        match rx.recv_timeout(TIMEOUT) {
            Ok(None) => Ok(()),
            Ok(Some(why)) => Err(OpenWithError::Failed(why)),
            Err(_) => Err(OpenWithError::Failed("NSWorkspace didn't say whether it was made the default".into())),
        }
    }
}
