//! (stage 18) The threads of KompozR's software decoders (kompoz-av1, kompoz-vpx): [`Builder`], [`JoinHandle`] and
//! [`available_parallelism`], as std's.
//!
//! Natively they are std's own. On the web, the decoding worker's threaded module (wasm32 built with shared memory,
//! the `atomics` target feature: `cargo xtask web build --threads`, loaded where the page is cross-origin isolated)
//! has no `std::thread::spawn` — wasm32-unknown-unknown has no threads of its own. Its threads are Web Workers the
//! decoding worker started, each an instance of the same module over the same memory with a stack and thread-locals
//! of its own, waiting in `kompoz_thread_main` for a job: a spawn hands one of them its closure, and when the
//! closure returns the worker waits for the next (its stack and thread-locals kept from job to job). They are
//! started before they are needed — a Worker starts only once the thread that made it is back in its event loop,
//! so a thread waiting for one it just made would wait forever — and [`available_parallelism`] counts those free:
//! a decoder sized by it gets its threads.

#[cfg(not(all(target_family = "wasm", target_os = "unknown", target_feature = "atomics")))]
pub use std::thread::{Builder, JoinHandle, available_parallelism};

#[cfg(all(target_family = "wasm", target_os = "unknown", target_feature = "atomics"))]
mod web;
#[cfg(all(target_family = "wasm", target_os = "unknown", target_feature = "atomics"))]
pub use web::{Builder, JoinHandle, available_parallelism};
