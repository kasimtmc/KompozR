//! Objective-C exceptions caught where AppKit may throw them (`exception.m`, built by build.rs). Rust can't catch a
//! foreign exception: it may unwind through Rust frames, but a `catch_unwind` it reaches (a test harness's, a
//! thread's) aborts the process ("Rust cannot catch foreign exceptions"), the exception's reason never said. Calls
//! that can throw run inside `catch`, and what was thrown comes back as an error naming it (its name and reason),
//! for the caller to report.

#![allow(unsafe_code)]

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel};
use objc2_foundation::NSString;
use std::ffi::c_void;

unsafe extern "C-unwind" {
    /// `body(context)`, an Objective-C exception thrown out of it returned retained (nil: none).
    fn kompoz_objc_try(body: unsafe extern "C-unwind" fn(*mut c_void), context: *mut c_void) -> *mut AnyObject;
}

/// An Objective-C exception caught: the object thrown (an NSException, or whatever was thrown).
pub struct Exception(pub Retained<AnyObject>);

impl std::fmt::Display for Exception {
    /// `name: reason` for an NSException; the object's description otherwise.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let e = &*self.0;
        let text = |selector| -> Option<String> {
            // SAFETY: NSObject's `respondsToSelector:`, then the selector (`name`, `reason`, `description`: each an
            // NSString or nil) sent only where it is answered.
            unsafe {
                let answers: bool = msg_send![e, respondsToSelector: selector];
                if !answers {
                    return None;
                }
                let s: Option<Retained<NSString>> = msg_send![e, performSelector: selector];
                s.map(|s| s.to_string())
            }
        };
        match (text(sel!(name)), text(sel!(reason))) {
            (Some(name), Some(reason)) => write!(f, "{name}: {reason}"),
            (Some(name), None) => f.write_str(&name),
            _ => f.write_str(&text(sel!(description)).unwrap_or_else(|| "an Objective-C exception".into())),
        }
    }
}

impl std::fmt::Debug for Exception {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Exception({self})")
    }
}

/// `f`'s result, or the Objective-C exception thrown out of it (a panic of `f`'s goes on as a panic: it unwinds
/// through the Objective-C frame, whose `@catch (id)` takes only Objective-C exceptions; no `catch_unwind` may be
/// on the way, which aborts on a foreign exception instead of letting it pass).
pub fn catch<R, F: FnOnce() -> R>(f: F) -> Result<R, Exception> {
    struct Call<F, R> {
        f: Option<F>,
        out: Option<R>,
    }
    unsafe extern "C-unwind" fn body<F: FnOnce() -> R, R>(context: *mut c_void) {
        // SAFETY: `context` is the `Call` below, alive and borrowed by no one else across `kompoz_objc_try`.
        let call = unsafe { &mut *(context as *mut Call<F, R>) };
        if let Some(f) = call.f.take() {
            call.out = Some(f());
        }
    }
    let mut call = Call { f: Some(f), out: None };
    // SAFETY: `body::<F, R>` takes the `Call` it is given, which lives across the call.
    let thrown = unsafe { kompoz_objc_try(body::<F, R>, &mut call as *mut Call<F, R> as *mut c_void) };
    // SAFETY: a retained object (kompoz_objc_try's), now ours; nil where nothing was thrown.
    if let Some(thrown) = unsafe { Retained::from_raw(thrown) } {
        return Err(Exception(thrown));
    }
    Ok(call.out.take().expect("kompoz: kompoz_objc_try returned without calling its body or catching what it threw"))
}
