//! (stage 17 V6a) macOS's HTTP client for the media modules (kompoz-media-engine's `MediaHttp`: the downloads, the
//! bridge's segments, a manifest read): `NSURLSession`'s shared session, a data task per request with its headers and
//! byte range, waited for on the calling thread (a worker's: the downloads', the loopback server's) — the system's own
//! client, its proxies, certificates and HTTP/2 included.
//!
//! The only `unsafe` code of it is here, each block saying why it holds.

#![allow(unsafe_code)]

use block2::RcBlock;
use kompoz_media_engine::http::{HttpResponse, MediaHttp};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;
use std::ffi::{CStr, c_char, c_void};
use std::sync::mpsc;
use std::time::Duration;

/// macOS's client.
pub struct NsHttp;

/// An `NSString`'s text (none for nil).
///
/// # Safety
/// `s` is nil or an `NSString`.
unsafe fn text(s: *mut AnyObject) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: the caller says it is an NSString; UTF8String's C string lives as long as the autorelease pool.
    let c: *const c_char = unsafe { msg_send![s, UTF8String] };
    // SAFETY: a NUL-terminated string when not null.
    (!c.is_null()).then(|| unsafe { CStr::from_ptr(c) }.to_string_lossy().into_owned())
}

impl MediaHttp for NsHttp {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, Option<u64>)>,
    ) -> Result<HttpResponse, String> {
        let (sender, answer) = mpsc::channel::<Result<HttpResponse, String>>();
        autoreleasepool(|_| -> Result<(), String> {
            let done = RcBlock::new(move |data: *mut AnyObject, response: *mut AnyObject, error: *mut AnyObject| {
                // SAFETY: Foundation's completion arguments: an NSError or nil, an NSHTTPURLResponse (an
                // NSURLResponse) or nil, NSData or nil; read here, on the session's queue, before it returns.
                let result = unsafe {
                    if !error.is_null() {
                        let description: *mut AnyObject = msg_send![error, localizedDescription];
                        Err(text(description).unwrap_or_else(|| "the request failed".into()))
                    } else if response.is_null() {
                        Err("no response".into())
                    } else {
                        let status: isize = msg_send![response, statusCode];
                        let header = |name: &str| -> Option<String> {
                            let v: *mut AnyObject =
                                msg_send![response, valueForHTTPHeaderField: &*NSString::from_str(name)];
                            text(v)
                        };
                        let final_url: *mut AnyObject = msg_send![response, URL];
                        let final_url = if final_url.is_null() {
                            None
                        } else {
                            let s: *mut AnyObject = msg_send![final_url, absoluteString];
                            text(s)
                        };
                        let body = if data.is_null() {
                            Vec::new()
                        } else {
                            let bytes: *const c_void = msg_send![data, bytes];
                            let length: usize = msg_send![data, length];
                            if bytes.is_null() || length == 0 {
                                Vec::new()
                            } else {
                                std::slice::from_raw_parts(bytes.cast::<u8>(), length).to_vec()
                            }
                        };
                        let mut found = Vec::new();
                        for name in ["content-range", "content-length", "content-type"] {
                            if let Some(v) = header(name) {
                                found.push((name.to_string(), v));
                            }
                        }
                        Ok(crate::media_streams::response(status as i64, body, &found, final_url))
                    }
                };
                let _ = sender.send(result);
            });
            // SAFETY: NSURL's and NSMutableURLRequest's constructors and setters with their documented argument
            // types (NSStrings, a double); NSURLSession's shared session and a data task of the request with a
            // completion block of (NSData *, NSURLResponse *, NSError *), copied by Foundation; the task resumed.
            unsafe {
                let nsurl: Option<Retained<AnyObject>> =
                    msg_send![class!(NSURL), URLWithString: &*NSString::from_str(url)];
                let nsurl = nsurl.ok_or_else(|| format!("{url}: not a URL"))?;
                let request: Retained<AnyObject> = msg_send![class!(NSMutableURLRequest), requestWithURL: &*nsurl];
                let _: () = msg_send![&*request, setTimeoutInterval: 60.0f64];
                let mut all: Vec<(String, String)> = headers.to_vec();
                if let Some((first, last)) = range {
                    all.push((
                        "Range".into(),
                        format!("bytes={first}-{}", last.map(|l| l.to_string()).unwrap_or_default()),
                    ));
                }
                for (name, value) in &all {
                    let _: () = msg_send![
                        &*request,
                        setValue: &*NSString::from_str(value),
                        forHTTPHeaderField: &*NSString::from_str(name)
                    ];
                }
                let session: Retained<AnyObject> = msg_send![class!(NSURLSession), sharedSession];
                let task: Retained<AnyObject> =
                    msg_send![&*session, dataTaskWithRequest: &*request, completionHandler: &*done];
                let _: () = msg_send![&*task, resume];
            }
            Ok(())
        })?;
        answer.recv_timeout(Duration::from_secs(90)).map_err(|_| format!("{url}: no answer in 90 s"))?
    }
}
