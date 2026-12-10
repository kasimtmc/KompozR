//! Streams encoded by libvorbis (and ffmpeg's own Vorbis encoder), decoded by ours and by libvorbis, compared
//! sample by sample.

mod common;

fn check(name: &str, args: &[&str]) {
    let Some(path) = common::stream(name, args) else { return };
    let (decoder, ours) = common::decode_file(&path);
    let reference = common::reference(&path);
    let c = common::compare(&ours, &reference, decoder.channels());
    println!(
        "{name}: {} ch {} Hz, {} frames (offset {}), max difference {:.3e}, SNR {:.1} dB, peak {:.3}",
        decoder.channels(),
        decoder.sample_rate(),
        c.frames,
        c.offset,
        c.max_difference,
        c.snr,
        c.peak
    );
    assert!(c.max_difference < 1e-5, "{name}: max difference {}", c.max_difference);
}

#[test]
fn sine_mono() {
    check("sine-mono", &["-f", "lavfi", "-i", "sine=f=440:d=1", "-c:a", "libvorbis"]);
}
