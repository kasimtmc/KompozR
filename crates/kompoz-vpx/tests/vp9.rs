//! VP9 conformance: streams libvpx's encoder makes with many settings (all four profiles, every bit depth and
//! subsampling, tiles, lossless, alt-ref superframes, resizing...), decoded bit-exactly as libvpx does.

mod common;

use common::{conformance, craft, vpxenc_conformance};

const SRC: &[&str] = &["-f", "lavfi", "-i", "testsrc2=s=176x144:r=30:d=1"];
const MOVING: &[&str] =
    &["-f", "lavfi", "-i", "testsrc2=s=200x120:r=30:d=1", "-vf", "rotate=0.07*t,noise=alls=8:allf=t"];
const VP9: &[&str] = &["-c:v", "libvpx-vp9", "-cpu-used", "4", "-deadline", "good"];

fn vp9<'a>(src: &'a [&'a str], rest: &'a [&'a str]) -> Vec<&'a str> {
    src.iter().chain(VP9).chain(rest).copied().collect()
}

fn lavfi(spec: &str) -> Vec<String> {
    ["-f", "lavfi", "-i", spec].iter().map(|s| s.to_string()).collect()
}

fn with<'a>(a: &'a [String], rest: &'a [&'a str]) -> Vec<&'a str> {
    a.iter().map(String::as_str).chain(VP9.iter().copied()).chain(rest.iter().copied()).collect()
}

#[test]
fn intra_only_keyframe() {
    conformance("vp9-key", &vp9(&["-f", "lavfi", "-i", "testsrc2=s=176x144:r=30:d=0.04"], &["-b:v", "300k"]));
}

#[test]
fn default_settings() {
    conformance("vp9-default", &vp9(SRC, &["-b:v", "300k"]));
}

#[test]
fn moving_noisy() {
    conformance("vp9-moving", &vp9(MOVING, &["-b:v", "400k"]));
}

#[test]
fn low_bitrate_small_blocks() {
    conformance("vp9-lowrate", &vp9(MOVING, &["-b:v", "40k"]));
}

#[test]
fn high_quality() {
    conformance("vp9-hq", &vp9(MOVING, &["-crf", "4", "-b:v", "0"]));
}

#[test]
fn odd_size() {
    let src = lavfi("testsrc2=s=99x37:r=30:d=1");
    conformance("vp9-odd", &with(&src, &["-b:v", "200k"]));
}

#[test]
fn tiny_size() {
    let src = lavfi("testsrc2=s=6x4:r=30:d=0.5");
    conformance("vp9-tiny", &with(&src, &["-b:v", "20k"]));
}

#[test]
fn lossless() {
    conformance("vp9-lossless", &vp9(MOVING, &["-lossless", "1"]));
}

#[test]
fn alt_ref_superframes() {
    conformance(
        "vp9-altref",
        &vp9(
            MOVING,
            &["-b:v", "300k", "-auto-alt-ref", "1", "-lag-in-frames", "16", "-pass", "2", "-passlogfile", "{passlog}"],
        ),
    );
}

#[test]
fn error_resilient() {
    conformance("vp9-errres", &vp9(MOVING, &["-b:v", "300k", "-error-resilient", "1"]));
}

#[test]
fn frame_parallel() {
    conformance("vp9-fpar", &vp9(MOVING, &["-b:v", "300k", "-frame-parallel", "1"]));
}

#[test]
fn realtime() {
    conformance(
        "vp9-rt",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=200x120:r=30:d=1",
            "-vf",
            "rotate=0.07*t",
            "-c:v",
            "libvpx-vp9",
            "-deadline",
            "realtime",
            "-cpu-used",
            "8",
            "-b:v",
            "200k",
        ],
    );
}

#[test]
fn segmentation_variance_aq() {
    conformance("vp9-aq1", &vp9(MOVING, &["-b:v", "300k", "-aq-mode", "1"]));
}

#[test]
fn segmentation_complexity_aq() {
    conformance("vp9-aq2", &vp9(MOVING, &["-b:v", "300k", "-aq-mode", "2"]));
}

#[test]
fn segmentation_cyclic_refresh() {
    conformance(
        "vp9-aq3",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=200x120:r=30:d=1",
            "-vf",
            "rotate=0.07*t",
            "-c:v",
            "libvpx-vp9",
            "-deadline",
            "realtime",
            "-cpu-used",
            "6",
            "-b:v",
            "200k",
            "-aq-mode",
            "3",
        ],
    );
}

#[test]
fn sharpness() {
    conformance("vp9-sharp", &vp9(MOVING, &["-b:v", "150k", "-sharpness", "7"]));
}

#[test]
fn keyframes_often() {
    conformance("vp9-kf", &vp9(MOVING, &["-b:v", "300k", "-g", "4"]));
}

#[test]
fn tile_columns() {
    let src = lavfi("testsrc2=s=1100x72:r=30:d=0.3");
    conformance("vp9-tiles", &with(&src, &["-b:v", "500k", "-tile-columns", "2", "-threads", "4"]));
}

#[test]
fn tile_rows_and_columns() {
    let src = lavfi("testsrc2=s=600x300:r=30:d=0.3");
    conformance("vp9-tilerows", &with(&src, &["-b:v", "500k", "-tile-columns", "1", "-tile-rows", "2"]));
}

#[test]
fn profile1_422() {
    conformance("vp9-422", &vp9(MOVING, &["-b:v", "300k", "-pix_fmt", "yuv422p"]));
}

#[test]
fn profile1_444() {
    conformance("vp9-444", &vp9(MOVING, &["-b:v", "300k", "-pix_fmt", "yuv444p"]));
}

#[test]
fn profile1_440() {
    conformance("vp9-440", &vp9(MOVING, &["-b:v", "300k", "-pix_fmt", "yuv440p"]));
}

#[test]
fn profile1_rgb() {
    conformance("vp9-rgb", &vp9(MOVING, &["-b:v", "300k", "-pix_fmt", "gbrp"]));
}

#[test]
fn profile2_10bit() {
    conformance("vp9-10bit", &vp9(MOVING, &["-b:v", "300k", "-pix_fmt", "yuv420p10le"]));
}

#[test]
fn profile2_12bit() {
    conformance("vp9-12bit", &vp9(MOVING, &["-b:v", "300k", "-pix_fmt", "yuv420p12le"]));
}

#[test]
fn profile2_10bit_lossless() {
    conformance("vp9-10bit-lossless", &vp9(MOVING, &["-lossless", "1", "-pix_fmt", "yuv420p10le"]));
}

#[test]
fn profile3_422_10bit() {
    conformance("vp9-422-10bit", &vp9(MOVING, &["-b:v", "300k", "-pix_fmt", "yuv422p10le"]));
}

#[test]
fn profile3_444_12bit() {
    conformance("vp9-444-12bit", &vp9(MOVING, &["-b:v", "300k", "-pix_fmt", "yuv444p12le"]));
}

#[test]
fn profile3_440_10bit() {
    conformance("vp9-440-10bit", &vp9(MOVING, &["-b:v", "300k", "-pix_fmt", "yuv440p10le"]));
}

#[test]
fn profile2_12bit_altref() {
    conformance(
        "vp9-12bit-altref",
        &vp9(
            MOVING,
            &[
                "-b:v",
                "200k",
                "-pix_fmt",
                "yuv420p12le",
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

const VPX_SRC: &[&str] =
    &["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=2", "-vf", "rotate=0.07*t,noise=alls=12:allf=t"];

#[test]
fn dynamic_resize_scaled_references() {
    // libvpx's realtime rate control scales the picture down (640x360, 480x270, 320x180) when the rate is too low:
    // inter frames predicted from references of another size.
    vpxenc_conformance(
        "vp9-resize",
        &["-f", "lavfi", "-i", "testsrc2=s=640x360:r=30:d=6", "-vf", "rotate=0.07*t,noise=alls=20:allf=t"],
        &[
            "--rt",
            "--lag-in-frames=0",
            "--cpu-used=8",
            "--end-usage=cbr",
            "--target-bitrate=40",
            "--resize-allowed=1",
            "--buf-sz=1000",
            "--buf-initial-sz=500",
            "--buf-optimal-sz=600",
        ],
    );
}

#[test]
fn fixed_internal_resize() {
    vpxenc_conformance(
        "vp9-resize-fixed",
        VPX_SRC,
        &["--good", "--cpu-used=4", "--target-bitrate=200", "--resize-width=240", "--resize-height=136"],
    );
}

#[test]
fn multi_layer_alt_ref() {
    vpxenc_conformance(
        "vp9-multiarf",
        VPX_SRC,
        &["--good", "--cpu-used=4", "--passes=2", "--target-bitrate=200", "--auto-alt-ref=6", "--lag-in-frames=25"],
    );
}

#[test]
fn best_quality_two_pass() {
    vpxenc_conformance(
        "vp9-best",
        &["-f", "lavfi", "-i", "testsrc2=s=160x96:r=30:d=0.5", "-vf", "rotate=0.1*t"],
        &["--best", "--passes=2", "--target-bitrate=150"],
    );
}

/// An error-resilient stream with hidden intra-only frames spliced in (made from its key frame), shown later by
/// show_existing_frame and used as references by the inter frames after them.
fn intra_only(name: &str, pix_fmt: &str, profile: u8, refresh: u8, reset: Option<u32>) {
    let Some(path) = common::stream(
        &format!("vp9-io-base-{pix_fmt}"),
        &vp9(
            MOVING,
            &[
                "-b:v",
                "300k",
                "-pix_fmt",
                pix_fmt,
                "-error-resilient",
                "1",
                "-auto-alt-ref",
                "0",
                "-lag-in-frames",
                "0",
            ],
        ),
    ) else {
        return;
    };
    let (header, packets) = craft::packets(&std::fs::read(path).unwrap());
    assert!(craft::is_key(&packets[0]));
    let io = craft::key_to_intra_only(&packets[0], refresh, reset);
    let mut out = packets[..10].to_vec();
    out.push(io.clone());
    out.extend_from_slice(&packets[10..20]);
    out.push(craft::show_existing(profile, refresh.trailing_zeros() as u8));
    out.push(io);
    out.extend_from_slice(&packets[20..]);
    common::check_crafted(name, &craft::ivf(&header, &out));
}

#[test]
fn intra_only_profile0_refresh_last() {
    intra_only("vp9-io-p0-last", "yuv420p", 0, 0b0000_0001, Some(3));
}

#[test]
fn intra_only_profile0_refresh_golden_reset2() {
    intra_only("vp9-io-p0-golden", "yuv420p", 0, 0b0000_0110, Some(2));
}

#[test]
fn intra_only_profile0_no_reset() {
    intra_only("vp9-io-p0-noreset", "yuv420p", 0, 0b0000_0001, Some(0));
}

#[test]
fn intra_only_profile0_error_resilient() {
    intra_only("vp9-io-p0-errres", "yuv420p", 0, 0b0000_0101, None);
}

#[test]
fn intra_only_profile1_444() {
    intra_only("vp9-io-p1", "yuv444p", 1, 0b0000_0011, Some(3));
}

#[test]
fn intra_only_profile2_10bit() {
    intra_only("vp9-io-p2", "yuv420p10le", 2, 0b0000_0001, Some(3));
}

#[test]
fn intra_only_profile3_422_12bit() {
    intra_only("vp9-io-p3", "yuv422p12le", 3, 0b1000_0001, Some(3));
}

/// Key frames that change the picture's size and format mid-stream. FFmpeg converts frames after a format change
/// (and some size changes) to the first frame's, so the reference is each part's own libvpx decode: a key frame
/// resets all of a decoder's state, so the parts decode alike alone and spliced.
#[test]
fn key_frame_size_and_format_changes() {
    let parts = [
        ("vp9-sz-a", "testsrc2=s=176x144:r=30:d=0.3", "yuv420p"),
        ("vp9-sz-b", "testsrc2=s=99x61:r=30:d=0.3", "yuv420p"),
        ("vp9-sz-c", "testsrc2=s=320x96:r=30:d=0.3", "yuv444p"),
        ("vp9-sz-d", "testsrc2=s=64x64:r=30:d=0.3", "yuv420p10le"),
        ("vp9-sz-e", "testsrc2=s=176x144:r=30:d=0.3", "yuv420p"),
    ];
    let mut header = Vec::new();
    let mut all = Vec::new();
    let mut md5s = Vec::new();
    for (name, spec, pix) in parts {
        let src = lavfi(spec);
        let Some(path) = common::stream(name, &with(&src, &["-b:v", "200k", "-pix_fmt", pix])) else { return };
        md5s.extend(common::reference_md5s(&path, true));
        let (h, packets) = craft::packets(&std::fs::read(path).unwrap());
        if header.is_empty() {
            header = h;
        }
        all.extend(packets);
    }
    let data = craft::ivf(&header, &all);
    common::check_md5s(std::path::Path::new("vp9-size-changes"), &data, &md5s);
}
