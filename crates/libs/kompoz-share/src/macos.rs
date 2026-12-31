//! (stage 21) Sharing on macOS ([`SharingServicePicker`]): an `NSSharingServicePicker` of the files (file `NSURL`s)
//! and texts (`NSString`s), shown over the composition's window (else the key window) where the pointer is — the
//! button just clicked —, as the Finder's Share menu is. The picker is kept until the next one is shown (AppKit
//! doesn't keep it while it shows). An Objective-C exception AppKit throws on the way is caught and told as the
//! failure.
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{ShareBackend, ShareDone, ShareError, ShareRequest};
use kompoz_platform_sys::macos::exception;
use kompoz_ui::platform::NativeWindow;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSSharingServicePicker, NSView};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSURL};
use std::cell::RefCell;

pub(crate) struct SharingServicePicker;

kompoz_runtime::tls::thread_local! {
    /// The picker shown last (kept while it may show).
    static SHOWN: RefCell<Option<Retained<NSSharingServicePicker>>> = const { RefCell::new(None) };
}

/// The view the picker is shown over: the composition's window's content view, else the key window's.
fn view_of(mtm: MainThreadMarker, window: Option<NativeWindow>) -> Option<Retained<NSView>> {
    if let Some(NativeWindow::AppKit { ns_view }) = window {
        // SAFETY: the window's content view, alive while its window is (the composition's that shares), retained here
        // while the picker is made.
        if let Some(view) = unsafe { Retained::retain(ns_view as *mut NSView) } {
            return Some(view);
        }
    }
    NSApplication::sharedApplication(mtm).keyWindow().and_then(|w| w.contentView())
}

impl ShareBackend for SharingServicePicker {
    fn is_available(&self) -> bool {
        true
    }

    fn share(&self, request: ShareRequest, done: ShareDone) {
        let Some(mtm) = MainThreadMarker::new() else {
            return done(Err(ShareError::Failed("the share sheet asked for off the main thread".into())));
        };
        let Some(view) = view_of(mtm, request.window) else {
            return done(Err(ShareError::Failed("there is no window to show the share sheet over".into())));
        };
        let shown = exception::catch(|| {
            let mut items: Vec<Retained<AnyObject>> = Vec::new();
            for f in &request.files {
                let url = NSURL::fileURLWithPath(&NSString::from_str(&f.path.to_string_lossy()));
                items.push(Retained::into_super(Retained::into_super(url)));
            }
            for t in &request.texts {
                items.push(Retained::into_super(Retained::into_super(NSString::from_str(t))));
            }
            let items = NSArray::from_retained_slice(&items);
            // SAFETY: an array of the objects shared (NSURL, NSString), what the picker takes.
            let picker = unsafe { NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), &items) };
            // (where the pointer is in the view — the button just clicked —, else its middle)
            let bounds = view.bounds().standardize();
            let (low, high) = (bounds.min(), bounds.max());
            let inside = |p: &NSPoint| p.x >= low.x && p.x < high.x && p.y >= low.y && p.y < high.y;
            let at = view
                .window()
                .map(|w| view.convertPoint_fromView(w.mouseLocationOutsideOfEventStream(), None))
                .filter(inside)
                .unwrap_or(bounds.mid());
            let rect = NSRect::new(at, NSSize::new(1.0, 1.0));
            picker.showRelativeToRect_ofView_preferredEdge(rect, &view, NSRectEdge::MinY);
            SHOWN.with(|s| *s.borrow_mut() = Some(picker));
        });
        done(shown.map_err(|e| ShareError::Failed(format!("the share sheet couldn't be shown: {e}"))));
    }
}
