//! The small streams kept in `tests/data` (made by libvpx's encoders through ffmpeg) against the MD5s of libvpx's
//! own decode of each frame, also kept there: these run with no ffmpeg installed.

mod common;

/// The streams Miri decodes (a packet takes it some 20 seconds): VP8, and VP9 at 10 bits (its 16-bit samples).
#[cfg(miri)]
const MIRI_STREAMS: &[&str] = &["vp8-altref-64x48.ivf", "vp9-p2-lossless-10bit-40x24.ivf"];

#[test]
fn stored_streams_match_libvpx() {
    let mut checked = 0;
    for entry in std::fs::read_dir(common::data_dir()).unwrap() {
        let path = entry.unwrap().path();
        #[cfg(miri)]
        if !path.file_name().is_some_and(|n| MIRI_STREAMS.iter().any(|m| n == *m)) {
            continue;
        }
        if path.extension().is_some_and(|e| e == "ivf") {
            let data = std::fs::read(&path).unwrap();
            let md5s: Vec<String> =
                std::fs::read_to_string(path.with_extension("md5")).unwrap().lines().map(str::to_owned).collect();
            common::check_md5s(&path, &data, &md5s);
            checked += 1;
        }
    }
    assert!(checked >= if cfg!(miri) { 2 } else { 5 }, "the stored streams are missing");
}
