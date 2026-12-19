//! The tests in a browser (`cargo xtask web-gpu-test`: tests/gpu/web/runner.js is the page's side): what the run
//! prints goes to the page (the glue's log, which the runner forwards), and its result to the runner.
//!
//! The tests read pixels back as they do natively, at once: WebGPU only maps a buffer asynchronously, so here, and
//! only here, the read waits for it through JSPI (JavaScript Promise Integration: the page calls `main` as a
//! promising function, and [`wait_for_gpu`] is a suspending import that returns once the page's pending mappings
//! settled). The device and the renderer read back asynchronously everywhere ([`Device::read_pixels_async`]); this
//! keeps the tests the same on every backend.
//!
//! [`Device::read_pixels_async`]: kompoz_gpu::device::Device::read_pixels_async

#![allow(unsafe_code)]

#[link(wasm_import_module = "kompoz")]
unsafe extern "C" {
    fn test_wait_for_gpu();
    fn test_finish(checks: u32, failures: u32);
}

/// Waits (the module suspended, the page going on) until the GPU work the page tracks settled, then hands the reads
/// their pixels.
pub fn wait_for_gpu() {
    // SAFETY: no arguments; the import suspends this call until the page's pending promises settle (JSPI), nothing
    // of Rust running meanwhile.
    unsafe { test_wait_for_gpu() };
    kompoz_gpu::device::webgpu::finish_reads();
}

/// The run's result, for the runner.
pub fn finish(checks: usize, failures: usize) {
    // SAFETY: numbers only.
    unsafe { test_finish(checks as u32, failures as u32) }
}
