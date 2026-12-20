//! The first frame's headers: LAME's Xing ("Xing" in VBR, "Info" in CBR) with its extension, whose frame count,
//! byte count, seek table and encoder delay and padding must describe the stream LAME made.

mod common;

use common::{frames, lame_stream};
use kompoz_mp3::{FrameHeader, VbrInfo};

/// Checks a LAME stream's header against the stream and its source's length.
fn check(name: &str, src: (&str, u32, u32, f32), args: &[&str]) {
    let Some(path) = lame_stream(name, src, args) else { return };
    let data = std::fs::read(&path).unwrap();
    let frames = frames(&data);
    let info = VbrInfo::parse(frames[0]).unwrap_or_else(|| panic!("{name}: no Xing/Info header"));
    let header = FrameHeader::parse(frames[0]).unwrap();
    let audio_frames = frames.len() as u32 - 1;
    eprintln!("{name}: {info:?}", info = VbrInfo { toc: None, ..info.clone() });
    assert_eq!(info.frames, Some(audio_frames), "{name}: frame count");
    assert_eq!(info.bytes, Some(data.len() as u32), "{name}: byte count");
    let toc = info.toc.unwrap_or_else(|| panic!("{name}: no seek table"));
    assert!(toc[0] == 0 && toc.windows(2).all(|w| w[0] <= w[1]), "{name}: seek table");
    assert!(info.encoder_delay > 0, "{name}: encoder delay");
    // What remains after the delay and padding is the source.
    let samples = audio_frames as usize * header.samples - info.encoder_delay as usize - info.encoder_padding as usize;
    assert_eq!(samples, (src.1 as f32 * src.3) as usize, "{name}: samples after the delay and padding");
}

#[test]
fn lame_vbr_header() {
    check("vbr-v2", ("music", 44100, 2, 2.0), &["-V", "2"]);
    check("vbr-v6-lsf", ("music", 22050, 1, 2.0), &["-V", "6"]);
}

#[test]
fn lame_cbr_info_header() {
    check("cbr128", ("music", 44100, 2, 2.0), &["-b", "128", "--resample", "44.1", "-m", "j"]);
    check("abr128", ("music", 44100, 2, 2.0), &["--abr", "128"]);
}

#[test]
fn frames_without_header() {
    let Some(path) = lame_stream("cbr128", ("music", 44100, 2, 2.0), &["-b", "128", "--resample", "44.1", "-m", "j"])
    else {
        return;
    };
    let data = std::fs::read(&path).unwrap();
    for frame in &frames(&data)[1..10] {
        assert_eq!(VbrInfo::parse(frame), None);
    }
}
