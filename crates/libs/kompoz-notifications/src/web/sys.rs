//! The page's calls of the app's notifications on the web (the Notification API), as imports of the web glue's
//! module `kompoz` (their JavaScript is notifications.js beside this file, a part of the page's glue as the library
//! is linked).

#![allow(unsafe_code)]

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_notify(
            id: i32,
            title: *const u8,
            title_length: usize,
            body: *const u8,
            length: usize,
            silent: u32,
            icon: *const u8,
            icon_length: usize,
        );
        pub(super) fn web_notify_close(id: i32);
        pub(super) fn web_notify_end(id: i32);
        pub(super) fn web_notify_permission() -> u32;
        pub(super) fn web_notify_request(request: u32);
    }
}

/// The app's notification `id` shown by the Notification API (where the user allowed it; in place of the one shown
/// under the same id, silently — no sound, no banner of its own — where `silent`; the page shows an id's at most once
/// a second, the last always); clicked, it is a `notification` record. `icon`: its own picture's URL (empty: the
/// page's icon).
pub fn notify(id: i32, title: &str, body: &str, silent: bool, icon: &str) {
    // SAFETY: a number, each string's bytes at its pointer, a number.
    unsafe {
        imports::web_notify(
            id,
            title.as_ptr(),
            title.len(),
            body.as_ptr(),
            body.len(),
            silent as u32,
            icon.as_ptr(),
            icon.len(),
        )
    }
}

/// The app's notification `id` closed.
pub fn notify_close(id: i32) {
    // SAFETY: a number.
    unsafe { imports::web_notify_close(id) }
}

/// The app's long job shown under `id` ended: its notification's last state left shown a few seconds, then closed.
pub fn notify_end(id: i32) {
    // SAFETY: a number.
    unsafe { imports::web_notify_end(id) }
}

/// The Notification API's permission: 0 not asked, 1 granted, 2 denied, 3 no API (or none for pages: Chrome on
/// Android shows them only through a service worker).
pub fn notify_permission() -> u32 {
    // SAFETY: no arguments.
    unsafe { imports::web_notify_permission() }
}

/// The user asked for the permission (request `request`'s answer comes as a `notifypermission` record).
pub fn notify_request(request: u32) {
    // SAFETY: a number.
    unsafe { imports::web_notify_request(request) }
}
