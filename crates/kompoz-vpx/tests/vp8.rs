//! VP8 conformance: streams libvpx's encoder makes with many settings, decoded bit-exactly as libvpx does.

mod common;

use common::conformance;

const SRC: &[&str] = &["-f", "lavfi", "-i", "testsrc2=s=176x144:r=30:d=1"];

fn args<'a>(src: &'a [&'a str], rest: &'a [&'a str]) -> Vec<&'a str> {
    src.iter().chain(rest).copied().collect()
}

#[test]
fn default_settings() {
    conformance("vp8-default", &args(SRC, &["-c:v", "libvpx", "-b:v", "300k"]));
}

#[test]
fn noisy_moving() {
    conformance(
        "vp8-noisy",
        &args(
            &["-f", "lavfi", "-i", "testsrc2=s=192x112:r=30:d=1"],
            &["-vf", "rotate=0.05*t,noise=alls=10:allf=t", "-c:v", "libvpx", "-b:v", "500k"],
        ),
    );
}

#[test]
fn odd_size() {
    conformance(
        "vp8-odd",
        &args(&["-f", "lavfi", "-i", "testsrc2=s=99x37:r=30:d=1"], &["-c:v", "libvpx", "-b:v", "200k"]),
    );
}

#[test]
fn tiny_size() {
    conformance(
        "vp8-tiny",
        &args(&["-f", "lavfi", "-i", "testsrc2=s=8x6:r=30:d=0.5"], &["-c:v", "libvpx", "-b:v", "20k"]),
    );
}

#[test]
fn alt_ref_two_pass() {
    conformance(
        "vp8-altref",
        &args(
            SRC,
            &[
                "-c:v",
                "libvpx",
                "-b:v",
                "300k",
                "-auto-alt-ref",
                "1",
                "-lag-in-frames",
                "16",
                "-pass",
                "2",
                "-passlogfile",
                "{passlog}",
            ],
        ),
    );
}

#[test]
fn token_partitions() {
    conformance("vp8-partitions", &args(SRC, &["-c:v", "libvpx", "-b:v", "400k", "-slices", "8"]));
}

#[test]
fn version_1_bilinear_simple_filter() {
    conformance("vp8-version1", &args(SRC, &["-c:v", "libvpx", "-b:v", "300k", "-profile:v", "1"]));
}

#[test]
fn version_2() {
    conformance("vp8-version2", &args(SRC, &["-c:v", "libvpx", "-b:v", "300k", "-profile:v", "2"]));
}

#[test]
fn version_3_full_pixel() {
    conformance("vp8-version3", &args(SRC, &["-c:v", "libvpx", "-b:v", "300k", "-profile:v", "3"]));
}

#[test]
fn sharpness() {
    conformance("vp8-sharpness", &args(SRC, &["-c:v", "libvpx", "-b:v", "150k", "-sharpness", "6"]));
}

#[test]
fn high_quality() {
    conformance("vp8-q0", &args(SRC, &["-c:v", "libvpx", "-qmin", "0", "-qmax", "0", "-b:v", "5M"]));
}

#[test]
fn low_quality() {
    conformance("vp8-q63", &args(SRC, &["-c:v", "libvpx", "-qmin", "60", "-qmax", "63", "-b:v", "20k"]));
}

#[test]
fn realtime_segmentation() {
    // Real-time mode refreshes the background cyclically through segmentation.
    conformance(
        "vp8-realtime",
        &args(
            &["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=2"],
            &["-c:v", "libvpx", "-deadline", "realtime", "-cpu-used", "8", "-b:v", "200k", "-error-resilient", "1"],
        ),
    );
}

#[test]
fn temporal_layers() {
    // Temporal scalability: golden / alt-ref refreshes, copies and sign biases in a pattern.
    conformance(
        "vp8-temporal",
        &args(
            SRC,
            &[
                "-c:v",
                "libvpx",
                "-b:v",
                "300k",
                "-ts-parameters",
                "ts_number_layers=3:ts_target_bitrate=100,200,300:ts_rate_decimator=4,2,1:ts_periodicity=4:ts_layer_id=0,2,1,2:ts_layering_mode=3",
            ],
        ),
    );
}

#[test]
fn static_threshold_and_noise() {
    conformance(
        "vp8-static",
        &args(SRC, &["-c:v", "libvpx", "-b:v", "200k", "-static-thresh", "300", "-noise-sensitivity", "2"]),
    );
}

#[test]
fn keyframes_often() {
    conformance("vp8-gop", &args(SRC, &["-c:v", "libvpx", "-b:v", "300k", "-g", "5"]));
}
