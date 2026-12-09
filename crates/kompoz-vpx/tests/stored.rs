//! The small streams kept in `tests/data` (made by libvpx's encoders through ffmpeg) against the MD5s of libvpx's
//! own decode of each frame, also kept there: these run with no ffmpeg installed.

mod common;

#[test]
fn stored_streams_match_libvpx() {
    let mut checked = 0;
    for entry in std::fs::read_dir(common::data_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "ivf") {
            let data = std::fs::read(&path).unwrap();
            let md5s: Vec<String> =
                std::fs::read_to_string(path.with_extension("md5")).unwrap().lines().map(str::to_owned).collect();
            common::check_md5s(&path, &data, &md5s);
            checked += 1;
        }
    }
    assert!(checked >= 5, "the stored streams are missing");
}
