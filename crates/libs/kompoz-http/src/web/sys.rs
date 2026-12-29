//! http.js's imports.

mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_http_start(
            id: u32,
            method: *const u8,
            method_length: usize,
            url: *const u8,
            url_length: usize,
            headers: *const u8,
            headers_length: usize,
            body: *const u8,
            body_length: usize,
            has_body: u32,
            follow_redirects: u32,
            credentials: u32,
        );
        pub(super) fn web_http_read(id: u32);
        pub(super) fn web_http_take(id: u32) -> i32;
        pub(super) fn web_http_cancel(id: u32);
        pub(super) fn web_http_random(pointer: *mut u8, length: usize) -> u32;
    }
}

/// A `fetch` started as call `id`: its method, URL, headers (`name\tvalue` lines), body, whether redirects are
/// followed (else a redirect fails the call: the browser shows the page none of it), and its credentials (0
/// `same-origin`, 1 `omit`, 2 `include`).
pub(super) fn start(
    id: u32,
    method: &str,
    url: &str,
    headers: &str,
    body: Option<&[u8]>,
    follow_redirects: bool,
    credentials: u32,
) {
    let b = body.unwrap_or(&[]);
    // SAFETY: the import copies the strings' and the body's bytes before it returns; the rest are numbers.
    unsafe {
        imports::web_http_start(
            id,
            method.as_ptr(),
            method.len(),
            url.as_ptr(),
            url.len(),
            headers.as_ptr(),
            headers.len(),
            b.as_ptr(),
            b.len(),
            u32::from(body.is_some()),
            u32::from(follow_redirects),
            credentials,
        )
    }
}

/// The next part of call `id`'s body asked for (a `data`, `end` or `error` record answers).
pub(super) fn read(id: u32) {
    // SAFETY: a number.
    unsafe { imports::web_http_read(id) }
}

/// What call `id`'s last record left held: its head, or its part.
pub(super) fn take(id: u32) -> Option<Vec<u8>> {
    // SAFETY: a number; the length is the glue's held result's.
    kompoz_web::take_result(unsafe { imports::web_http_take(id) })
}

/// Call `id` aborted (its fetch's controller), forgotten.
pub(super) fn cancel(id: u32) {
    // SAFETY: a number.
    unsafe { imports::web_http_cancel(id) }
}

/// `buf` filled with the Web Crypto API's random bytes: whether it was (the page has the API).
pub(super) fn random(buf: &mut [u8]) -> bool {
    // SAFETY: the import writes `buf.len()` bytes at its pointer before it returns, nothing else.
    unsafe { imports::web_http_random(buf.as_mut_ptr(), buf.len()) == 1 }
}
