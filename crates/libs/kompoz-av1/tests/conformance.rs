//! Conformance against dav1d's test data: each stream's frames' MD5 as dav1d's `--verify` checks it.
//!
//! `vectors` runs the few small libaom test vectors kept in tests/data (tests/data/vectors.tsv); `streams`, KompozR's
//! own small streams (tests/data/kompoz.tsv, made by tests/gen/make-streams.sh with libaom, SVT-AV1 and rav1e; their
//! MD5s FFmpeg's libdav1d's). `dav1d_test_data` (ignored: it needs the data, ~50 MB,
//! not kept here) runs every stream dav1d's test suite lists (tests/data/dav1d-test-data.tsv: path, MD5, film
//! grain, operating point, all layers, decoded frame types, frame limit) from a checkout of dav1d-test-data:
//!
//! ```sh
//! KOMPOZ_AV1_TEST_DATA=/path/to/dav1d-test-data cargo test --release -p kompoz-av1 --test conformance -- --ignored
//! ```
//!
//! (`KOMPOZ_AV1_THREADS` sets the decoder's threads, 1 by default as dav1d's tests do.)

mod common;

use std::path::Path;
use std::time::Instant;

use kompoz_av1::{Av1DecoderSettings, DecodeFrameType};

struct Case {
    path: String,
    md5: String,
    film_grain: bool,
    operating_point: u8,
    all_layers: bool,
    decode_frame_type: DecodeFrameType,
    limit: usize,
}

fn manifest(text: &str) -> Vec<Case> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Case {
                path: f[0].to_string(),
                md5: f[1].to_string(),
                film_grain: f[2] == "1",
                operating_point: f[3].parse().unwrap(),
                all_layers: f[4] == "1",
                decode_frame_type: match f[5] {
                    "intra" => DecodeFrameType::Intra,
                    "reference" => DecodeFrameType::Reference,
                    "key" => DecodeFrameType::Key,
                    _ => DecodeFrameType::All,
                },
                limit: f[6].parse().unwrap(),
            }
        })
        .collect()
}

fn settings(case: &Case, threads: u32) -> Av1DecoderSettings {
    Av1DecoderSettings {
        threads,
        film_grain: case.film_grain,
        operating_point: case.operating_point,
        all_layers: case.all_layers,
        decode_frame_type: case.decode_frame_type,
        ..Default::default()
    }
}

/// Runs `cases` from `root`: the failures.
fn run(root: &Path, cases: &[Case], threads: u32) -> Vec<String> {
    let mut failures = Vec::new();
    for case in cases {
        let file = std::fs::read(root.join(&case.path)).unwrap_or_else(|e| panic!("{}: {e}", case.path));
        let units = common::read_units(&file);
        match common::md5_of(&units, settings(case, threads), case.limit) {
            Ok((md5, _)) if md5 == case.md5 => {}
            Ok((md5, frames)) => {
                failures.push(format!("{}: md5 {md5} ({frames} frames), expected {}", case.path, case.md5))
            }
            Err(e) => failures.push(format!("{}: {e}", case.path)),
        }
    }
    failures
}

#[test]
fn vectors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let cases = manifest(&std::fs::read_to_string(root.join("vectors.tsv")).unwrap());
    assert!(!cases.is_empty());
    for threads in [1, 4] {
        let failures = run(&root, &cases, threads);
        assert!(failures.is_empty(), "{threads} threads:\n{}", failures.join("\n"));
    }
}

/// One small stream, one thread: what Miri runs (`cargo +nightly miri test -p kompoz-av1 --test conformance
/// one_stream`; the assembly is left out under Miri), over the decoder's unsafe code.
#[test]
fn one_stream() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let cases = manifest(&std::fs::read_to_string(root.join("vectors.tsv")).unwrap());
    let cases: Vec<Case> = cases.into_iter().filter(|c| c.path.ends_with("size-16x16.ivf")).collect();
    assert_eq!(cases.len(), 1);
    let failures = run(&root, &cases, 1);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The same stream on two threads (frame and tile threads, the frame's rows shared between them): under Miri, its
/// data race checks over the decoder's threads.
#[test]
fn one_stream_two_threads() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let cases = manifest(&std::fs::read_to_string(root.join("vectors.tsv")).unwrap());
    let cases: Vec<Case> = cases.into_iter().filter(|c| c.path.ends_with("size-16x16.ivf")).collect();
    assert_eq!(cases.len(), 1);
    let failures = run(&root, &cases, 2);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn streams() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let cases = manifest(&std::fs::read_to_string(root.join("kompoz.tsv")).unwrap());
    assert!(!cases.is_empty());
    for threads in [1, 4] {
        let failures = run(&root, &cases, threads);
        assert!(failures.is_empty(), "{threads} threads:\n{}", failures.join("\n"));
    }
}

#[test]
#[ignore = "needs dav1d-test-data: KOMPOZ_AV1_TEST_DATA=<dir>"]
fn dav1d_test_data() {
    let Ok(root) = std::env::var("KOMPOZ_AV1_TEST_DATA") else {
        panic!("set KOMPOZ_AV1_TEST_DATA to a dav1d-test-data checkout");
    };
    let threads = std::env::var("KOMPOZ_AV1_THREADS").map_or(1, |t| t.parse().unwrap());
    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/dav1d-test-data.tsv");
    let cases = manifest(&std::fs::read_to_string(manifest_path).unwrap());
    let start = Instant::now();
    let failures = run(Path::new(&root), &cases, threads);
    eprintln!(
        "dav1d-test-data: {} of {} streams bit-exact ({threads} threads, {:.1} s)",
        cases.len() - failures.len(),
        cases.len(),
        start.elapsed().as_secs_f64()
    );
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}

/// HDR10's description and metadata, as SVT-AV1 wrote them (tests/gen/make-streams.sh).
#[test]
fn hdr10_metadata() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/kompoz/svt-10bit-hdr10.ivf");
    let units = common::read_units(&std::fs::read(path).unwrap());
    let info = kompoz_av1::parse_sequence_header(&units[0]).unwrap();
    assert_eq!((info.bit_depth, info.monochrome, info.color.h273), (10, false, (9, 16, 9)));
    let mut frames = 0;
    common::decode(&units, Av1DecoderSettings::default(), |f| {
        frames += 1;
        assert_eq!(f.color.h273, (9, 16, 9));
        assert!(f.color.is_pq() && f.color.full_range);
        assert_eq!((f.bit_depth, f.subsampling.x, f.subsampling.y), (10, 1, 1));
        if f.keyframe {
            let m = f.mastering_display.expect("mastering display");
            assert!((m.max_luminance - 1000.0).abs() < 0.01, "{m:?}");
            assert!((m.min_luminance - 0.0001).abs() < 0.0001, "{m:?}");
            // Green, blue, red in the stream's options; red, green, blue in AV1's metadata.
            let close = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.001 && (a.1 - b.1).abs() < 0.001;
            assert!(close(m.primaries[0], (0.708, 0.292)) && close(m.white_point, (0.3127, 0.329)), "{m:?}");
            let c = f.content_light.expect("content light levels");
            assert_eq!((c.max_content_light_level, c.max_frame_average_light_level), (1000, 400));
        }
        let row = f.row_u16(0, 0).unwrap();
        assert_eq!(row.len(), f.width as usize);
    })
    .unwrap();
    assert!(frames > 0);
}
