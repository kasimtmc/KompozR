//! The page's calls the web platform makes, as imports of the web glue's module `kompoz` (kompoz-web; their
//! JavaScript is web.js beside this file), each wrapped safely: strings and bytes go in as a pointer and a length,
//! come back as the glue's result ([`kompoz_web::take_result`]); the page's objects (a paste's or a drop's data
//! transfer, an image being loaded) are the glue's handles.

#![allow(unsafe_code)]

use kompoz_web::{take_result, take_string};

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_start(canvas_id: *const u8, length: usize) -> u32;
        pub(super) fn web_state() -> i32;
        pub(super) fn web_events() -> i32;
        pub(super) fn web_request_frame();
        pub(super) fn web_wake_in(ms: f64);
        pub(super) fn web_ended(code: u32);
        pub(super) fn web_set_canvas_size(width: f64, height: f64);
        pub(super) fn web_set_title(title: *const u8, length: usize);
        pub(super) fn web_set_cursor(name: *const u8, length: usize);
        pub(super) fn web_fullscreen(on: u32);
        pub(super) fn web_pip_enter(width: f64, height: f64) -> u32;
        pub(super) fn web_pip_leave();
        pub(super) fn web_pip_auto(width: f64, height: f64);
        pub(super) fn web_pip_supported() -> u32;
        pub(super) fn web_text_input(
            active: u32,
            x: f64,
            y: f64,
            width: f64,
            height: f64,
            kind: *const u8,
            length: usize,
        );
        pub(super) fn web_text_set(text: *const u8, length: usize, start: u32, end: u32);
        pub(super) fn web_clip_begin();
        pub(super) fn web_clip_add(mime: *const u8, mime_length: usize, data: *const u8, length: usize);
        pub(super) fn web_clip_commit(in_event: u32);
        pub(super) fn web_transfer_items(transfer: u32) -> i32;
        pub(super) fn web_transfer_data(transfer: u32, item: u32) -> i32;
        pub(super) fn web_drag_out(actions: u32) -> u32;
        pub(super) fn web_drag_image(rgba: *const u8, length: usize, width: u32, height: u32, x: f64, y: f64);
        pub(super) fn web_open_uri(uri: *const u8, length: usize) -> u32;
        pub(super) fn web_vibrate(ms: u32);
        pub(super) fn web_can_vibrate() -> u32;
        pub(super) fn web_vibrate_pattern(numbers: *const u8, length: usize) -> u32;
        pub(super) fn web_keep_awake(on: u32);
        pub(super) fn web_notify(
            id: i32,
            title: *const u8,
            title_length: usize,
            body: *const u8,
            length: usize,
            silent: u32,
        );
        pub(super) fn web_notify_close(id: i32);
        pub(super) fn web_notify_end(id: i32);
        pub(super) fn web_notify_permission() -> u32;
        pub(super) fn web_notify_request(request: u32);
        pub(super) fn web_location_set(path: *const u8, length: usize);
        pub(super) fn web_storage_get(key: *const u8, length: usize) -> i32;
        pub(super) fn web_storage_set(key: *const u8, key_length: usize, data: *const u8, length: usize);
        pub(super) fn web_alert(message: *const u8, length: usize);
        pub(super) fn web_file_save(path: *const u8, path_length: usize, data: *const u8, length: usize);
        pub(super) fn web_file_pick(
            id: u32,
            kind: u32,
            accept: *const u8,
            accept_length: usize,
            multiple: u32,
            name: *const u8,
            name_length: usize,
        );
        pub(super) fn web_file_write(key: *const u8, key_length: usize, data: *const u8, length: usize);
        pub(super) fn web_file_folder(key: *const u8, key_length: usize, remove: u32);
        pub(super) fn web_text_measure(text: *const u8, length: usize, font: *const u8, font_length: usize) -> i32;
        pub(super) fn web_text_draw(
            text: *const u8,
            length: usize,
            font: *const u8,
            font_length: usize,
            width: u32,
            height: u32,
            x: f64,
            y: f64,
        ) -> i32;
        pub(super) fn web_image_load(
            url: *const u8,
            length: usize,
            width: u32,
            height: u32,
            fill: u32,
            exif: u32,
            max_width: u32,
            max_height: u32,
        ) -> u32;
        #[allow(clippy::too_many_arguments)]
        pub(super) fn web_image_decode(
            bytes: *const u8,
            length: usize,
            width: u32,
            height: u32,
            fill: u32,
            exif: u32,
            max_width: u32,
            max_height: u32,
        ) -> u32;
        pub(super) fn web_image_result(image: u32) -> i32;
        pub(super) fn web_aria(ops: *const u8, length: usize);
        pub(super) fn web_frame_new(id: u32) -> u32;
        pub(super) fn web_frame_drop(id: u32);
        pub(super) fn web_layer_new(id: u32) -> u32;
        pub(super) fn web_layer_drop(id: u32);
        #[allow(clippy::too_many_arguments)]
        pub(super) fn web_layer_set(
            id: u32,
            x: f64,
            y: f64,
            width: f64,
            height: f64,
            left: f64,
            top: f64,
            right: f64,
            bottom: f64,
            visible: u32,
        );
        #[allow(clippy::too_many_arguments)]
        pub(super) fn web_frame_set(
            id: u32,
            x: f64,
            y: f64,
            width: f64,
            height: f64,
            left: f64,
            top: f64,
            right: f64,
            bottom: f64,
            visible: u32,
        );
        pub(super) fn web_frame_load(id: u32, kind: u32, a: *const u8, a_length: usize, b: *const u8, b_length: usize);
        pub(super) fn web_frame_go(id: u32, what: u32);
        pub(super) fn web_frame_eval(id: u32, script: *const u8, length: usize, callback: u32);
        pub(super) fn web_frame_option(id: u32, name: *const u8, name_length: usize, value: *const u8, length: usize);
        pub(super) fn web_frame_state(id: u32) -> i32;
        pub(super) fn web_frame_scroll(id: u32) -> i32;
        pub(super) fn web_cookies() -> i32;
        pub(super) fn web_cookie_set(cookie: *const u8, length: usize);
        pub(super) fn web_dynamic_range_high() -> u32;
        pub(super) fn web_color_gamut_p3() -> u32;
    }
}

/// (stage 17 V7) Whether the display shows HDR (CSS's `(dynamic-range: high)`).
pub fn dynamic_range_high() -> bool {
    // SAFETY: a number.
    unsafe { imports::web_dynamic_range_high() != 0 }
}

/// Whether the display shows Display P3 (CSS's `(color-gamut: p3)`).
pub fn color_gamut_p3() -> bool {
    // SAFETY: a number.
    unsafe { imports::web_color_gamut_p3() != 0 }
}

// ---- WebViews' iframes ----------------------------------------------------------------------------------------------

/// A WebView's `<iframe>` (id `id`), laid over the canvas, hidden until placed; false if the page has no room for it.
pub fn frame_new(id: u32) -> bool {
    // SAFETY: a number.
    unsafe { imports::web_frame_new(id) != 0 }
}

/// The iframe `id` gone.
pub fn frame_drop(id: u32) {
    // SAFETY: a number.
    unsafe { imports::web_frame_drop(id) }
}

/// (stage 17 V7) A native layer's box (id `id`) under the canvas, hidden until placed; false without a canvas.
pub fn layer_new(id: u32) -> bool {
    // SAFETY: a number.
    unsafe { imports::web_layer_new(id) != 0 }
}

/// Where layer `id` is (px of the canvas's) and the part of it shown (px from its top left; none: hidden).
pub fn layer_set(id: u32, place: (f64, f64, f64, f64), visible: Option<(f64, f64, f64, f64)>) {
    let (x, y, w, h) = place;
    let (l, t, r, b) = visible.unwrap_or_default();
    // SAFETY: numbers.
    unsafe { imports::web_layer_set(id, x, y, w, h, l, t, r, b, visible.is_some() as u32) }
}

/// Layer `id`'s box taken out of the page.
pub fn layer_drop(id: u32) {
    // SAFETY: a number.
    unsafe { imports::web_layer_drop(id) }
}

/// Where the iframe `id` is (its top left and size, px of the canvas's) and the part of it shown (px from its top
/// left; none: hidden).
pub fn frame_set(id: u32, place: (f64, f64, f64, f64), visible: Option<(f64, f64, f64, f64)>) {
    let (x, y, w, h) = place;
    let (l, t, r, b) = visible.unwrap_or_default();
    // SAFETY: numbers.
    unsafe { imports::web_frame_set(id, x, y, w, h, l, t, r, b, visible.is_some() as u32) }
}

/// What the iframe `id` loads: `kind` 0 the URL `a`; 1 the HTML `a`, `b` its base URL, history URL and MIME type (a
/// line each, empty: none); 2 `b` (a form's body) posted to `a`; 3 the page's own navigation number `a`, let go; 4 the
/// saved history `a` ([`frame_state`]'s) restored, scrolled to `b` ("x,y").
pub fn frame_load(id: u32, kind: u32, a: &str, b: &str) {
    // SAFETY: a number, then each string's bytes at its pointer.
    unsafe { imports::web_frame_load(id, kind, a.as_ptr(), a.len(), b.as_ptr(), b.len()) }
}

/// The iframe `id` moved: 0 back, 1 forward, 2 reloaded, 3 stopped, 4 focused, 5 blurred.
pub fn frame_go(id: u32, what: u32) {
    // SAFETY: numbers.
    unsafe { imports::web_frame_go(id, what) }
}

/// `script` run in the iframe `id`'s page, its result recorded for `callback` (0: none).
pub fn frame_eval(id: u32, script: &str, callback: u32) {
    // SAFETY: numbers, and the script's bytes at its pointer.
    unsafe { imports::web_frame_eval(id, script.as_ptr(), script.len(), callback) }
}

/// The iframe `id`'s history as a saved state keeps it (JSON; empty: nothing shown yet).
pub fn frame_state(id: u32) -> String {
    // SAFETY: the import holds the text as the result and returns its length.
    take_string(unsafe { imports::web_frame_state(id) }).unwrap_or_default()
}

/// The iframe `id`'s page's scroll, px (another origin's page: none told, 0).
pub fn frame_scroll(id: u32) -> (i32, i32) {
    // SAFETY: the import holds the text as the result and returns its length.
    let text = take_string(unsafe { imports::web_frame_scroll(id) }).unwrap_or_default();
    let mut parts = text.split(',').map(|p| p.trim().parse().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

/// One of the iframe `id`'s scripts (`bridge`, `console`; empty: none) or its `settings`.
pub fn frame_option(id: u32, name: &str, value: &str) {
    // SAFETY: a number, then each string's bytes at its pointer.
    unsafe { imports::web_frame_option(id, name.as_ptr(), name.len(), value.as_ptr(), value.len()) }
}

/// The app's origin's cookies (`document.cookie`).
pub fn cookies() -> String {
    // SAFETY: the import holds the text as the result and returns its length.
    take_string(unsafe { imports::web_cookies() }).unwrap_or_default()
}

/// A cookie of the app's origin set (`document.cookie = …`: a Set-Cookie line).
pub fn cookie_set(cookie: &str) {
    // SAFETY: the line's bytes at its pointer.
    unsafe { imports::web_cookie_set(cookie.as_ptr(), cookie.len()) }
}

/// The page made ready for the app (once): its canvas (the element of id `canvas_id`, or one made to fill the page),
/// the hidden text area the keyboard types into, the page's listeners. False if the page has no room for it (no
/// document).
pub fn start(canvas_id: &str) -> bool {
    // SAFETY: the import reads `canvas_id.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_start(canvas_id.as_ptr(), canvas_id.len()) != 0 }
}

/// The page as it is now: `name=value` lines (the canvas's CSS size and the device pixel ratio, its pixels, the
/// media queries' answers, the focus, the visibility, the address's fragment).
pub fn state() -> String {
    // SAFETY: the import holds the lines as the result and returns their length.
    take_string(unsafe { imports::web_state() }).unwrap_or_default()
}

/// What the page's listeners gathered since last asked, a record a line (events.rs reads them), taken.
pub fn events() -> String {
    // SAFETY: the import holds the records as the result and returns their length.
    take_string(unsafe { imports::web_events() }).unwrap_or_default()
}

/// A turn of the loop at the display's next frame (requestAnimationFrame; one at a time).
pub fn request_frame() {
    // SAFETY: no arguments.
    unsafe { imports::web_request_frame() }
}

/// A turn of the loop in `ms` milliseconds (a timeout replacing the one before; negative: none).
pub fn wake_in(ms: f64) {
    // SAFETY: a number.
    unsafe { imports::web_wake_in(ms) }
}

/// The app ended with `code` (0: success): the page stops its loop and says so.
pub fn ended(code: u32) {
    // SAFETY: a number.
    unsafe { imports::web_ended(code) }
}

/// The canvas's size on the page, CSS pixels (0 by 0: the whole page, following it).
pub fn set_canvas_size(width: f64, height: f64) {
    // SAFETY: numbers.
    unsafe { imports::web_set_canvas_size(width, height) }
}

/// The document's title.
pub fn set_title(title: &str) {
    // SAFETY: the import reads `title.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_set_title(title.as_ptr(), title.len()) }
}

/// The canvas's cursor, by its CSS name.
pub fn set_cursor(name: &str) {
    // SAFETY: as above.
    unsafe { imports::web_set_cursor(name.as_ptr(), name.len()) }
}

/// (stage 19) The app into the browser's picture-in-picture window (Document Picture-in-Picture), `width` × `height`
/// CSS pixels (again while in it: that size): false if the browser has none.
pub fn pip_enter(width: f64, height: f64) -> bool {
    // SAFETY: numbers.
    unsafe { imports::web_pip_enter(width, height) != 0 }
}

/// Out of the picture-in-picture window.
pub fn pip_leave() {
    // SAFETY: no arguments.
    unsafe { imports::web_pip_leave() }
}

/// The browser's own entering of picture-in-picture (the media session's) at that size; 0 by 0: none.
pub fn pip_auto(width: f64, height: f64) {
    // SAFETY: numbers.
    unsafe { imports::web_pip_auto(width, height) }
}

/// Whether the browser has Document Picture-in-Picture.
pub fn pip_supported() -> bool {
    // SAFETY: no arguments.
    unsafe { imports::web_pip_supported() != 0 }
}

/// The page full screen (the Fullscreen API), or not.
pub fn fullscreen(on: bool) {
    // SAFETY: a number.
    unsafe { imports::web_fullscreen(on as u32) }
}

/// The hidden text area active (focused, over the field at `x, y, width, height` CSS pixels, its keyboard of kind
/// `kind`: `inputmode enterkeyhint autocapitalize autocorrect` separated by spaces) or not.
pub fn text_input(active: bool, area: (f64, f64, f64, f64), kind: &str) {
    let (x, y, w, h) = area;
    // SAFETY: numbers, and `kind.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_text_input(active as u32, x, y, w, h, kind.as_ptr(), kind.len()) }
}

/// The text area's text and selection (UTF-16 offsets, as the page counts them).
pub fn text_set(text: &str, start: u32, end: u32) {
    // SAFETY: the import reads `text.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_text_set(text.as_ptr(), text.len(), start, end) }
}

/// What goes on the clipboard: begun, each type added, then committed — into the copy or cut event being handled
/// (`in_event`), else through the asynchronous Clipboard API.
pub fn clip_begin() {
    // SAFETY: no arguments.
    unsafe { imports::web_clip_begin() }
}

pub fn clip_add(mime: &str, data: &[u8]) {
    // SAFETY: the import reads the two ranges, which are the string's and the slice's.
    unsafe { imports::web_clip_add(mime.as_ptr(), mime.len(), data.as_ptr(), data.len()) }
}

pub fn clip_commit(in_event: bool) {
    // SAFETY: a number.
    unsafe { imports::web_clip_commit(in_event as u32) }
}

/// A transfer's items (a paste's, a drop's: the page read them as they came): a line each, `kind\tmime\tname`
/// (`kind`: `string` or `file`).
pub fn transfer_items(transfer: u32) -> String {
    // SAFETY: the import holds the lines as the result and returns their length.
    take_string(unsafe { imports::web_transfer_items(transfer) }).unwrap_or_default()
}

/// Item `item`'s bytes (a string's as UTF-8, a file's as they are).
pub fn transfer_data(transfer: u32, item: u32) -> Option<Vec<u8>> {
    // SAFETY: the import holds the bytes as the result and returns their length.
    take_result(unsafe { imports::web_transfer_data(transfer, item) })
}

/// The icon the page's drag of the app's drag shows (`rgba`, unpremultiplied, `width` x `height` px; the pointer at
/// `x`, `y` in it), read back as the app's drag began: what its `dragstart` sets, once.
pub fn drag_image(rgba: &[u8], width: u32, height: u32, x: f64, y: f64) {
    // SAFETY: the import reads the slice's range; numbers.
    unsafe { imports::web_drag_image(rgba.as_ptr(), rgba.len(), width, height, x, y) }
}

/// The app's drag handed to the page's own drag and drop (what it carries: what `clip_add` gathered since
/// `clip_begin`; `actions`: a bit each for copy, move, link): whether the page took it — only while it handles the
/// `dragstart` of a press the browser begins a drag with.
pub fn drag_out(actions: u32) -> bool {
    // SAFETY: a number (the data is what clip_add gathered).
    unsafe { imports::web_drag_out(actions) != 0 }
}

/// `uri` opened in a new tab; whether the browser opened it (not: a pop-up blocked).
pub fn open_uri(uri: &str) -> bool {
    // SAFETY: the import reads `uri.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_open_uri(uri.as_ptr(), uri.len()) != 0 }
}

pub fn vibrate(ms: u32) {
    // SAFETY: a number.
    unsafe { imports::web_vibrate(ms) }
}

/// Whether the browser vibrates and the device is one held in the hand (its main pointer a finger: a computer's
/// browser has the function too, and no motor).
pub fn can_vibrate() -> bool {
    // SAFETY: no arguments.
    unsafe { imports::web_can_vibrate() != 0 }
}

/// Vibrates on, off, on, … for these milliseconds, in place of what vibrates (none: that stops); whether the browser
/// took it (it doesn't before the user touched the page).
pub fn vibrate_pattern(numbers: &[i32]) -> bool {
    let text = numbers.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
    // SAFETY: the import reads `text.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_vibrate_pattern(text.as_ptr(), text.len()) != 0 }
}

/// The app's notification `id` shown by the Notification API (where the user allowed it; in place of the one shown
/// under the same id, silently — no sound, no banner of its own — where `silent`; the page shows an id's at most once
/// a second, the last always); clicked, it is a `notification` record.
pub fn notify(id: i32, title: &str, body: &str, silent: bool) {
    // SAFETY: a number, each string's bytes at its pointer, a number.
    unsafe { imports::web_notify(id, title.as_ptr(), title.len(), body.as_ptr(), body.len(), silent as u32) }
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

/// The screen kept on (the Screen Wake Lock API, asked again as the page is shown), or not.
pub fn keep_awake(on: bool) {
    // SAFETY: a number.
    unsafe { imports::web_keep_awake(on as u32) }
}

/// The address's fragment set to `path` (history.replaceState: no new entry).
pub fn location_set(path: &str) {
    // SAFETY: the import reads `path.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_location_set(path.as_ptr(), path.len()) }
}

/// The session's storage's bytes under `key` (sessionStorage: kept across reloads of the tab).
pub fn storage_get(key: &str) -> Option<Vec<u8>> {
    // SAFETY: the import reads the key, holds the bytes as the result and returns their length (-1: none).
    take_result(unsafe { imports::web_storage_get(key.as_ptr(), key.len()) })
}

pub fn storage_set(key: &str, data: &[u8]) {
    // SAFETY: the import reads the two ranges, which are the string's and the slice's.
    unsafe { imports::web_storage_set(key.as_ptr(), key.len(), data.as_ptr(), data.len()) }
}

pub fn alert(message: &str) {
    // SAFETY: the import reads `message.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_alert(message.as_ptr(), message.len()) }
}

/// A file the app writes (a script's screenshot): handed to the page (a test runner's, or a download).
pub fn file_save(path: &str, data: &[u8]) {
    // SAFETY: the import reads the two ranges, which are the string's and the slice's.
    unsafe { imports::web_file_save(path.as_ptr(), path.len(), data.as_ptr(), data.len()) }
}

/// The browser's file dialog `id` (`kind` 0 files to open, 1 a folder, 2 where to save; `accept` its input's:
/// `.txt,.md`, `image/*`; `name` a save's): its answer comes as a `filepick` record.
pub fn file_pick(id: u32, kind: u32, accept: &str, multiple: bool, name: &str) {
    // SAFETY: numbers, then each string's bytes at its pointer.
    unsafe {
        imports::web_file_pick(id, kind, accept.as_ptr(), accept.len(), multiple as u32, name.as_ptr(), name.len())
    }
}

/// What the app wrote to a picked file (`key`: `<id>/<path>`): the user's file written through its handle, or
/// downloaded under its name.
pub fn file_write(key: &str, data: &[u8]) {
    // SAFETY: the import reads the two ranges, which are the string's and the slice's.
    unsafe { imports::web_file_write(key.as_ptr(), key.len(), data.as_ptr(), data.len()) }
}

/// A folder made in a picked folder (`remove`: an entry of one removed), through its handle where there is one.
pub fn file_folder(key: &str, remove: bool) {
    // SAFETY: the string's bytes at its pointer, then a number.
    unsafe { imports::web_file_folder(key.as_ptr(), key.len(), remove as u32) }
}

/// What the browser measures of `text` in CSS font `font`: its advance; its ink's left, right, ascent and descent
/// from the origin; the font's ascent and descent (seven numbers, a space between).
pub fn text_measure(text: &str, font: &str) -> String {
    // SAFETY: the import reads the two strings and holds its answer as the result.
    take_string(unsafe { imports::web_text_measure(text.as_ptr(), text.len(), font.as_ptr(), font.len()) })
        .unwrap_or_default()
}

/// `text` drawn by the browser in CSS font `font`, its origin at `x, y` of a `width` by `height` image: its pixels,
/// RGBA (straight alpha), the top row first.
pub fn text_draw(text: &str, font: &str, width: u32, height: u32, x: f64, y: f64) -> Option<Vec<u8>> {
    // SAFETY: the import reads the two strings and holds the pixels as the result.
    take_result(unsafe {
        imports::web_text_draw(text.as_ptr(), text.len(), font.as_ptr(), font.len(), width, height, x, y)
    })
}

/// An image fetched and decoded by the browser (createImageBitmap), for `width` by `height` (0: as it is; `fill`:
/// covering the box rather than fitting in it), its EXIF orientation applied as `exif` says (0: none; 1: JPEG's,
/// WebP's, HEIF's and AVIF's; 2: every format's), scaled down further while past `max_width` by `max_height` (0: no
/// limit that way): its load's number.
pub fn image_load(url: &str, width: u32, height: u32, fill: bool, exif: u32, max: (u32, u32)) -> u32 {
    // SAFETY: the import reads `url.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_image_load(url.as_ptr(), url.len(), width, height, fill as u32, exif, max.0, max.1) }
}

/// An image file's bytes decoded by the browser, as [`image_load`] does a URL's: its load's number.
pub fn image_decode(bytes: &[u8], width: u32, height: u32, fill: bool, exif: u32, max: (u32, u32)) -> u32 {
    // SAFETY: the import reads (copies) `bytes.len()` bytes at its pointer, which are the slice's.
    unsafe { imports::web_image_decode(bytes.as_ptr(), bytes.len(), width, height, fill as u32, exif, max.0, max.1) }
}

/// What load `image` gave: none while it is under way; `Some(None)` if it failed; else its width, height, the
/// picture's own (upright: before it was scaled) and RGBA pixels (the load forgotten once taken).
pub fn image_result(image: u32) -> Option<Option<(u32, u32, (u32, u32), Vec<u8>)>> {
    // SAFETY: the import holds a finished load's answer as the result: the width and height, the picture's own (u32,
    // little-endian) then the pixels; -2 while it is under way, -1 for a failure.
    let length = unsafe { imports::web_image_result(image) };
    match length {
        -2 => None,
        n if n < 0 => Some(None),
        n => {
            let bytes = take_result(n)?;
            if bytes.len() < 16 {
                return Some(None);
            }
            let at = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
            Some(Some((at(0), at(4), (at(8), at(12)), bytes[16..].to_vec())))
        }
    }
}

/// The ARIA mirror's operations (aria.rs's lines) done on the page's elements.
pub fn aria(ops: &str) {
    // SAFETY: the import reads `ops.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_aria(ops.as_ptr(), ops.len()) }
}

// ---- What the page calls (web.js, only between the module's own calls) ----

/// A turn of the loop: at an animation frame (`frame`, at `time` ms on the page's clock), or not.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_web_turn(frame: u32, time: f64) {
    super::run::turn(frame != 0, time);
}

/// A copy (`cut` 0) or cut (1) event: the app's copy goes into it.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_web_clipboard(cut: u32) {
    super::run::clipboard_event(cut != 0);
}

/// The page goes away: the app's state kept for the tab's next load.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_web_save() {
    super::run::save();
}

/// The browser begins a drag of a press at `x`, `y` (CSS pixels in the canvas): 1 if the app hands it its drag.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_web_drag_start(x: f64, y: f64) -> u32 {
    super::run::drag_start(x as f32, y as f32) as u32
}
