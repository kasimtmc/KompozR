//! Decoded video drawn by the GPU renderer through kompoz-video's plug-in, on a real device (moved from
//! kompoz-gpu's tests/gpu with the video in stage 20): one device made without a window (drawing only into textures:
//! lavapipe in CI), every test run on it in sequence on this thread; each check counted, the run failing if any
//! failed. The decoders' fixtures are tests/video (KompozR's own AV1, VP9 and Theora decoders' frames against
//! FFmpeg's, the H.273 matrices against zimg's).
//!
//!   KOMPOZ_GPU_REQUIRED=1        no device is a failure (CI), not a skip
//!   KOMPOZ_GPU_VALIDATION=1      the validation layer on: any error it reports is a failure
//!   KOMPOZ_GPU_DEVICE=<part>     the GPU whose name has it ("Intel", "RTX", "llvmpipe")
//!   KOMPOZ_GOLDEN_UPDATE=1       writes the pictures anew (look at them before committing them)
//!   KOMPOZ_GOLDEN_DIR=<dir>      the pictures from there
//!
//! On lavapipe, as CI runs it:
//!   VK_DRIVER_FILES=$(ls /usr/share/vulkan/icd.d/lvp_icd*.json | head -1) KOMPOZ_GPU_VALIDATION=1 \
//!   KOMPOZ_GPU_REQUIRED=1 cargo test -p kompoz-video --features av1,vpx,theora --test gpu
//! Arguments name the tests to run (those whose names have one of them): `cargo test -p kompoz-video --features av1,vpx,theora --test gpu --
//! readback`.
//!
//! In a browser, on WebGPU (tests/gpu/web.rs): `cargo xtask web-gpu-test [--firefox] [names…]` builds this for the
//! web and runs it in headless Chrome (SwiftShader's WebGPU) or Firefox, the variables above and the names
//! (`KOMPOZ_GPU_TESTS=a,b`) in the page's query.

use std::sync::atomic::{AtomicUsize, Ordering};

static CHECKS: AtomicUsize = AtomicUsize::new(0);
static FAILURES: AtomicUsize = AtomicUsize::new(0);

/// A line of the run's output: printed natively; on the web the page's (the web's std prints nowhere).
macro_rules! println {
    () => {
        $crate::say(String::new())
    };
    ($($arg:tt)*) => {
        $crate::say(format!($($arg)*))
    };
}

fn say(line: String) {
    #[cfg(not(target_family = "wasm"))]
    std::println!("{line}");
    #[cfg(target_family = "wasm")]
    kompoz_web::log(kompoz_web::Level::Info, &line);
}

/// A check, counted; where it fails, what failed (and the message, if given) is printed and the run fails.
macro_rules! check {
    ($condition:expr) => {
        check!($condition, "")
    };
    ($condition:expr, $($message:tt)+) => {{
        $crate::CHECKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let held: bool = $condition;
        if !held {
            $crate::FAILURES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            println!("  {}:{}: check!({}) failed", file!(), line!(), stringify!($condition));
            let message = format!($($message)+);
            if !message.is_empty() {
                println!("{message}");
            }
        }
    }};
}

// (kompoz-gpu's harness, of which these tests use a part)
#[allow(dead_code)]
mod harness;
mod software_video;
mod video;
mod video_matrices;
#[cfg(target_family = "wasm")]
mod web;

use harness::Gpu;
use kompoz_gpu::device::Device;

/// Tests on the one device.
const ON_THE_DEVICE: &[(&str, fn(&mut Gpu))] = &[
    ("ycbcr_frames_are_made_rgb", video::ycbcr_frames_are_made_rgb),
    ("grey_frames_of_every_depth_are_alike", video::grey_frames_of_every_depth_are_alike),
    ("chroma_is_sampled_at_its_siting", video::chroma_is_sampled_at_its_siting),
    ("frames_are_turned_and_in_their_channels_order", video::frames_are_turned_and_in_their_channels_order),
    ("hdr_frames_are_tone_mapped_for_sdr", video::hdr_frames_are_tone_mapped_for_sdr),
    ("hdr_frames_keep_their_range_for_hdr", video::hdr_frames_keep_their_range_for_hdr),
    ("hdr_frames_are_encoded_for_the_display", video::hdr_frames_are_encoded_for_the_display),
    ("frames_go_back_once_the_gpu_is_done", video::frames_go_back_once_the_gpu_is_done),
    ("av1_frames_match_ffmpeg", software_video::av1_frames_match_ffmpeg),
    ("vp9_frames_match_ffmpeg", software_video::vp9_frames_match_ffmpeg),
    ("theora_frames_match_ffmpeg", software_video::theora_frames_match_ffmpeg),
    ("every_h273_matrix_matches_zimg", video_matrices::every_h273_matrix_matches_zimg),
    ("every_h273_primaries_and_transfer_matches_zimg", video_matrices::every_h273_primaries_and_transfer_matches_zimg),
    (
        "colour_transforms_and_dynamic_metadata_match_the_model",
        video::colour_transforms_and_dynamic_metadata_match_the_model,
    ),
    ("layer_buffers_get_the_frame_as_the_window_draws_it", video::layer_buffers_get_the_frame_as_the_window_draws_it),
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    ("dmabuf_frames_are_imported", video::dmabuf_frames_are_imported),
];

/// Tests that make devices of their own (none here).
const ON_THEIR_OWN: &[(&str, fn())] = &[];

/// Runs a test under its deadline (kompoz-test-runner's): failed if it panicked or one of its checks did.
fn run<T>(tests: &kompoz_test_runner::Run, name: &str, test: impl FnOnce() -> T) {
    let failures = FAILURES.load(Ordering::Relaxed);
    let ran = tests.under_deadline(name, test);
    if ran.is_err() {
        FAILURES.fetch_add(1, Ordering::Relaxed);
    }
    let failed = ran.is_err() || FAILURES.load(Ordering::Relaxed) != failures;
    println!("{} {name}", if failed { "FAILED" } else { "ok    " });
}

fn main() {
    #[cfg(target_family = "wasm")]
    kompoz_web::start();
    // (The tests named: natively by the arguments; on the web by the page's KOMPOZ_GPU_TESTS=a,b.)
    let runner = kompoz_test_runner::Runner::new();
    #[cfg(target_family = "wasm")]
    let runner = runner.filters(
        kompoz_runtime::environment::var("KOMPOZ_GPU_TESTS")
            .map(|names| names.split(',').filter(|n| !n.is_empty()).map(str::to_string).collect())
            .unwrap_or_default(),
    );
    let tests = runner.start();
    match Gpu::start(None) {
        Err(why) => {
            println!("skipped: {why}");
            if kompoz_gpu::device::gpu_required() {
                FAILURES.fetch_add(1, Ordering::Relaxed);
            }
            return finish();
        }
        Ok(mut g) => {
            println!("device: {}", g.device.device_name());
            for (name, test) in ON_THE_DEVICE.iter().filter(|(name, _)| tests.selects(name)) {
                run(&tests, name, || test(&mut g));
            }
            // (Counted with KOMPOZ_GPU_VALIDATION=1; WebGPU always validates.)
            let errors = g.device.validation_errors();
            check!(errors == 0, "  {errors} validation errors");
        }
    }
    for (name, test) in ON_THEIR_OWN.iter().filter(|(name, _)| tests.selects(name)) {
        run(&tests, name, test);
    }
    finish();
}

/// The checks and failures said, and the run's exit status theirs (on the web: told the page, which has no exit).
fn finish() {
    let (checks, failures) = (CHECKS.load(Ordering::Relaxed), FAILURES.load(Ordering::Relaxed));
    println!("{checks} checks, {failures} failed");
    #[cfg(not(target_family = "wasm"))]
    std::process::exit(if failures == 0 { 0 } else { 1 });
    #[cfg(target_family = "wasm")]
    web::finish(checks, failures);
}
