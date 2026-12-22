//! macOS's file dialogs: an NSOpenPanel for files and folders, an NSSavePanel,
//! a sheet of the app's window where there is one (free-standing otherwise); the files they offer as uniform types
//! (the request's extensions', or images and movies), FileKit's title as the panel's message, its macOS settings
//! (new folders, aliases resolved); `done` called on the main thread with the paths chosen, or with the Objective-C
//! exception AppKit threw on the way as the dialog's error (`exception`: none reaches Rust). UTType's class is
//! reached through the runtime (UniformTypeIdentifiers linked: objc2's bindings of it aren't among our crates).

#![allow(unsafe_code)]

use crate::file_dialog::{FileDialogDone, FileDialogKind, FileDialogRequest, FileDialogResult, FileKitTypeKind};
use block2::RcBlock;
use kompoz_platform_sys::macos::exception;
use kompoz_ui::platform::NativeWindow;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{NSModalResponse, NSModalResponseOK, NSOpenPanel, NSSavePanel, NSView, NSWindow};
use objc2_foundation::{NSArray, NSString, NSURL};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[link(name = "UniformTypeIdentifiers", kind = "framework")]
unsafe extern "C" {}

kompoz_runtime::tls::thread_local! {
    /// The panels open now (the main thread's), until they close.
    static SHOWN: RefCell<Vec<Retained<NSSavePanel>>> = const { RefCell::new(Vec::new()) };
}

/// The panels open now, the last shown last (tests end their sheets with OK or Cancel).
#[doc(hidden)]
pub fn shown_panels() -> Vec<Retained<NSSavePanel>> {
    SHOWN.with(|s| s.borrow().clone())
}

/// Shows the panel `r` asks for over the app's window `window` names (its content view's window: a sheet of it), on
/// the main thread (off it: the dialog's error).
pub(crate) fn show_over(window: Option<NativeWindow>, r: &FileDialogRequest, done: FileDialogDone) {
    let Some(mtm) = MainThreadMarker::new() else {
        return done(FileDialogResult::failed("kompoz: a file dialog asked for off the main thread"));
    };
    let view = match window {
        // SAFETY: the window's content view, alive while its window is (the app's: the launcher is composed in it),
        // retained here while the panel is made.
        Some(NativeWindow::AppKit { ns_view }) => unsafe { Retained::retain(ns_view as *mut NSView) },
        _ => None,
    };
    let window = view.as_ref().and_then(|v| v.window());
    show(mtm, window.as_deref(), r, done)
}

/// Shows the panel `r` asks for, a sheet of `window` where one is given; `done` called on the main thread once it
/// closes. An Objective-C exception AppKit throws on the way (making the panel, showing it, reading what was chosen)
/// is caught (`exception`) and handed to `done` as the dialog's error: none unwinds into the app.
pub fn show(mtm: MainThreadMarker, window: Option<&NSWindow>, r: &FileDialogRequest, done: FileDialogDone) {
    // (shared by the completion handler and the failure below: whichever comes first answers)
    let done = Rc::new(Cell::new(Some(done)));
    let answer = |done: &Cell<Option<FileDialogDone>>, result: FileDialogResult| {
        if let Some(done) = done.take() {
            done(result);
        }
    };
    let before = SHOWN.with(|s| s.borrow().len());
    let shown = exception::catch(|| {
        let (panel, open) = made(mtm, r);
        let answered = panel.clone();
        let theirs = done.clone();
        let finish = RcBlock::new(move |response: NSModalResponse| {
            SHOWN.with(|s| s.borrow_mut().retain(|p| !std::ptr::eq(Retained::as_ptr(p), Retained::as_ptr(&answered))));
            let chosen = exception::catch(|| {
                let mut files = Vec::new();
                if response == NSModalResponseOK {
                    match &open {
                        Some(open) => {
                            files.extend(open.URLs().iter().filter_map(|url| url.path()).map(|p| p.to_string()))
                        }
                        None => files.extend(answered.URL().and_then(|url| url.path()).map(|p| p.to_string())),
                    }
                }
                files
            });
            answer(
                &theirs,
                match chosen {
                    Ok(files) => FileDialogResult::chosen(files),
                    Err(e) => FileDialogResult::failed(format!("kompoz: macOS's file panel gave no answer ({e})")),
                },
            );
        });
        SHOWN.with(|s| s.borrow_mut().push(panel.clone()));
        match window {
            Some(window) => panel.beginSheetModalForWindow_completionHandler(window, &finish),
            None => panel.beginWithCompletionHandler(&finish),
        }
        panel
    });
    if let Err(e) = shown {
        // (a panel that threw as it was shown is let go: it won't answer)
        SHOWN.with(|s| s.borrow_mut().truncate(before));
        answer(&done, FileDialogResult::failed(format!("kompoz: macOS's file panel couldn't be shown ({e})")));
    }
}

/// The panel `r` asks for, set up (an NSOpenPanel too, for its URLs, where it is one).
fn made(mtm: MainThreadMarker, r: &FileDialogRequest) -> (Retained<NSSavePanel>, Option<Retained<NSOpenPanel>>) {
    let open = (r.kind != FileDialogKind::SaveFile).then(|| NSOpenPanel::openPanel(mtm));
    let panel: Retained<NSSavePanel> = match &open {
        Some(open) => {
            open.setCanChooseFiles(r.kind == FileDialogKind::OpenFiles);
            open.setCanChooseDirectories(r.kind == FileDialogKind::OpenDirectory);
            open.setAllowsMultipleSelection(r.kind == FileDialogKind::OpenFiles && r.multiple);
            if let Some(resolves) = r.mac_os.resolves_aliases {
                open.setResolvesAliases(resolves);
            }
            Retained::into_super(open.clone())
        }
        None => {
            let save = NSSavePanel::savePanel(mtm);
            save.setNameFieldStringValue(&NSString::from_str(&r.save_name()));
            save.setAllowsOtherFileTypes(true);
            save
        }
    };
    panel.setCanCreateDirectories(r.mac_os.can_create_directories);
    // (FileKit's title: the panel's message)
    if let Some(title) = &r.title {
        panel.setMessage(Some(&NSString::from_str(title)));
    }
    if !r.directory.is_empty() {
        let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&r.directory), true);
        panel.setDirectoryURL(Some(&url));
    }
    let types = content_types(r);
    if !types.is_empty() {
        let types = NSArray::from_retained_slice(&types);
        // SAFETY: NSSavePanel's `allowedContentTypes` (macOS 11) takes an array of UTTypes, which these are.
        let _: () = unsafe { msg_send![&*panel, setAllowedContentTypes: &*types] };
    }
    (panel, open)
}

/// The uniform types the panel offers: the extensions' (those the system knows), or images and movies; none: any
/// file.
fn content_types(r: &FileDialogRequest) -> Vec<Retained<AnyObject>> {
    let Some(class) = AnyClass::get(c"UTType") else { return Vec::new() };
    let by_extension = |extensions: &[String]| -> Vec<Retained<AnyObject>> {
        extensions
            .iter()
            .filter_map(|e| {
                // SAFETY: UTType's `typeWithFilenameExtension:` (nil where the system knows none).
                unsafe { msg_send![class, typeWithFilenameExtension: &*NSString::from_str(e)] }
            })
            .collect()
    };
    let by_identifier = |identifiers: &[&str]| -> Vec<Retained<AnyObject>> {
        identifiers
            .iter()
            .filter_map(|id| {
                // SAFETY: UTType's `typeWithIdentifier:` (UTTypeImage's and UTTypeMovie's identifiers).
                unsafe { msg_send![class, typeWithIdentifier: &*NSString::from_str(id)] }
            })
            .collect()
    };
    match r.kind {
        FileDialogKind::SaveFile => by_extension(&r.allowed_extensions),
        FileDialogKind::OpenFiles => match r.r#type.kind {
            FileKitTypeKind::File => by_extension(&r.r#type.extensions),
            FileKitTypeKind::Image => by_identifier(&["public.image"]),
            FileKitTypeKind::Video => by_identifier(&["public.movie"]),
            FileKitTypeKind::ImageAndVideo => by_identifier(&["public.image", "public.movie"]),
        },
        FileDialogKind::OpenDirectory => Vec::new(),
    }
}
