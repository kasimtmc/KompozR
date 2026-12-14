//! KompozR's platform on the web (C++'s web_platform, on our own JavaScript glue: kompoz-web, and web.js beside
//! this file): the app in the page's canvas, drawn with WebGPU; its loop on the page's animation frames.
//!
//! - **The loop.** The program's `main` starts the app and returns (the page lives on; nothing ends a web module);
//!   the app's cores live in a thread local, and the page calls in: a turn ([`turn`]) at each animation frame it
//!   asked for (requestAnimationFrame) — the page's events gathered since handed to the cores, then a frame of each
//!   core that wants one, paced by the display (frames only while the page is shown, as the browser runs animation
//!   frames) —, and at a timeout for what is due later (a coroutine's delay), when the hosts' waker asks, when work
//!   the page did for the app settled (a buffer read back, an image decoded). The page's listeners only gather
//!   (web.js's records, [`events`]); nothing in Rust runs inside Rust.
//! - **The canvas** fills the page (or is as big as the app makes it: `set_window_size`, a script's `resize`), its
//!   pixels the CSS pixels times the device pixel ratio (its device-pixel content box where the browser tells it),
//!   watched as the page resizes, zooms or moves to another screen.
//! - **Input**: pointer events (a mouse's buttons with its capture, fingers by their pointer ids, a pen's contact,
//!   pressure, barrel buttons and eraser, and its hovering), the wheel (a touchpad's pinch comes as Ctrl+wheel: the
//!   app zooms), keys by their codes and what they type ([`keys`]); typing through a hidden text area holding the
//!   focused field's text ([`ime`]: input methods' compositions as the field's composing text, their surrounding
//!   text, a phone keyboard's corrections and deletions).
//! - **The clipboard** both ways ([`clipboard`]): Ctrl+C and Ctrl+X answered in the page's copy and cut events,
//!   Ctrl+V held back until the paste event brought what the clipboard holds (as C++ did), a copy of the app's own
//!   through the Clipboard API; drops of files and text in, the app's drags out where the browser lets a page begin
//!   one (a drag of a press the app's drag within it took first: a long press's).
//! - **The page**: the cursor, the theme, reduced motion (animations end at once) and the pointer's precision from
//!   media queries, the screen's safe area, the title, full screen, links opened in a new tab, vibration, the
//!   screen kept on (Wake Lock), the address's fragment as the shown screen's path and a deep link (C++'s), the
//!   focus and the visibility as the app's lifecycle, the app's state kept across reloads of the tab
//!   (sessionStorage, written as the page goes or hides: a process death's restore), screenshots handed to the page
//!   (a download, or a test runner).
//! - **Text and images** (W2): the bundled Noto Sans (Regular, Medium, Bold) as the default family, what no font
//!   has drawn by the browser ([`text`]: its canvas 2D, emoji in colour); images from http(s) fetched and decoded by
//!   the browser ([`images`]), the app's own by its decoders; files dropped or pasted, and assets the app embeds,
//!   read from memory ([`files`]).
//!
//! - **Media** ([`media_player`]): the media player's engine, an HTML `<video>` per session, its frames copied into
//!   the app's WebGPU content on the GPU.
//!
//! - **Screen readers** ([`aria`]): the semantics tree mirrored as the page's elements over the canvas, with ARIA's
//!   roles, names and states, kept as the tree changes; what a screen reader does there (activating, the focus, a
//!   slider's keys, a scroll, a custom action, a selection in a field) the nodes' semantics actions; the text area
//!   the field's element while it is typed into. `KOMPOZ_ARIA=0` turns it off.

// (Off the web only the host's tests build this module: its parts that are plain Rust, what the page's calls use
// of them unused there.)
#![cfg_attr(not(all(target_family = "wasm", target_os = "unknown")), allow(dead_code))]

mod aria;
mod clipboard;
// (stage 18: KompozR's decoding of a picture in a worker of its own, the file read by ranges)
mod decoder_worker;
mod events;
pub mod files;
// (FileKit's picked files and their dialogs: the store everywhere, the page's calls on the web.)
mod filekit;
mod haptics;
mod ime;
mod keys;
mod media_downloads;
mod media_player;
// (stage 18: the picture of a media the browser doesn't decode, decoded by KompozR)
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub mod media_session;
mod media_software;
mod media_stream;
mod page;
mod ranges;
// (KompozR's own sound: its device the page's; when a playing sound is taken as unheard plain Rust, the host's tests
// build it)
mod sound_output;
pub mod text;

// (What talks to the page: on the web only.)
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod images;
// (stage 19: the app's notifications: the Notification API's)
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod notifications;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod run;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod shell;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod sys;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod webview;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod window;

pub use files::embed_assets;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub use run::PLATFORM;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(crate) use run::STATE_KEY;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub use window::WebWindow;
