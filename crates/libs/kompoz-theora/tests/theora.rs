//! Conformance: streams made by libtheora (through FFmpeg), decoded here and compared, frame by frame, bit for bit
//! with the reference decoder's output: libtheora's for the checked-in streams (tests/data), FFmpeg's own Theora
//! decoder for the wider set made at test time when `ffmpeg` is installed (skipped otherwise). FFmpeg's decoder is
//! bit-exact with libtheora's on one thread only: with frame threads (its default) it now and then reads a
//! reference frame's rows before they are decoded (FFmpeg 9.1; seen in 4:2:0 and 4:4:4 streams of large motion: a
//! few blocks of garbage, different from run to run), so it is run with `-threads 1`. Every generated stream is
//! the same from run to run (the random sources seeded, the encoder bit-exact).

use std::path::{Path, PathBuf};
use std::process::Command;

use kompoz_theora::ogg::OggReader;
use kompoz_theora::{Error, Frame, PixelFormat, TheoraDecoder};

fn decode_file(ogv: &[u8]) -> (TheoraDecoder, Vec<Frame>) {
    let mut ogg = OggReader::new();
    ogg.push(ogv);
    let (serial, headers) = ogg.theora_headers().expect("a Theora stream");
    let mut decoder = TheoraDecoder::new(headers.iter().map(|h| h.as_slice())).expect("headers");
    let mut frames = Vec::new();
    while let Some(packet) = ogg.next_packet() {
        if packet.serial == serial {
            frames.push(decoder.decode(&packet.data).unwrap_or_else(|e| panic!("frame {}: {e}", frames.len())));
        }
    }
    (decoder, frames)
}

/// Decodes `ogv` and compares every frame with `reference` (raw planar frames, FFmpeg's `rawvideo`).
fn check(name: &str, ogv: &[u8], reference: &[u8]) {
    let (_, frames) = decode_file(ogv);
    assert!(!frames.is_empty(), "{name}: no frames");
    let frame_size = frames[0].to_packed_visible().len();
    assert_eq!(reference.len(), frame_size * frames.len(), "{name}: the reference has another number of frames");
    for (i, (frame, expected)) in frames.iter().zip(reference.chunks(frame_size)).enumerate() {
        let got = frame.to_packed_visible();
        if got != expected {
            let first = got.iter().zip(expected).position(|(a, b)| a != b).unwrap();
            let differing = got.iter().zip(expected).filter(|(a, b)| a != b).count();
            panic!(
                "{name}: frame {i} ({}) differs at byte {first} of {frame_size} ({differing} bytes differ)",
                if frame.keyframe { "key" } else { "inter" }
            );
        }
    }
}

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

#[test]
fn checked_in_streams_match_the_reference() {
    let mut count = 0;
    for entry in std::fs::read_dir(data_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "ogv") {
            let reference = std::fs::read(path.with_extension("yuv")).unwrap();
            check(&path.display().to_string(), &std::fs::read(&path).unwrap(), &reference);
            count += 1;
        }
    }
    assert!(count > 0);
}

#[test]
fn headers_are_read() {
    let ogv = std::fs::read(data_dir().join("odd-33x17-444.ogv")).unwrap();
    let (decoder, frames) = decode_file(&ogv);
    let info = decoder.info();
    assert_eq!((info.frame_width, info.frame_height), (48, 32));
    assert_eq!((info.picture_width, info.picture_height, info.picture_x, info.picture_y), (33, 17, 0, 0));
    assert_eq!(info.pixel_format, PixelFormat::Yuv444);
    assert_eq!(decoder.comments().vendor, "ffmpeg");
    assert_eq!(decoder.comments().get("ENCODER"), Some("Lavc libtheora"));
    let frame = &frames[0];
    assert!(frame.keyframe);
    assert_eq!((frame.width, frame.height), (48, 32));
    assert_eq!(frame.planes[1].width, 48);
    assert_eq!(frame.pixel_aspect, info.pixel_aspect);
}

/// Whether FFmpeg (with libtheora) is installed.
fn ffmpeg() -> bool {
    Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("libtheora"))
}

/// Encodes a test picture with libtheora and decodes it with FFmpeg: (ogv, raw frames).
fn make_stream(
    dir: &Path,
    name: &str,
    source: &str,
    size: (u32, u32),
    pix_fmt: &str,
    args: &[&str],
) -> (Vec<u8>, Vec<u8>) {
    let ogv = dir.join(format!("{name}.ogv"));
    let yuv = dir.join(format!("{name}.yuv"));
    let status = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", source])
        .args(["-vf", &format!("scale={}:{}", size.0, size.1), "-pix_fmt", pix_fmt, "-c:v", "libtheora"])
        .args(["-fflags", "+bitexact"])
        .args(args)
        .arg(&ogv)
        .status()
        .unwrap();
    assert!(status.success(), "{name}: encoding failed");
    let status = Command::new("ffmpeg")
        // (One thread: FFmpeg's frame threads aren't bit-exact; see the module's documentation.)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-threads", "1", "-i"])
        .arg(&ogv)
        .args(["-f", "rawvideo", "-pix_fmt", pix_fmt])
        .arg(&yuv)
        .status()
        .unwrap();
    assert!(status.success(), "{name}: FFmpeg's decode failed");
    (std::fs::read(&ogv).unwrap(), std::fs::read(&yuv).unwrap())
}

#[test]
fn generated_streams_match_ffmpeg() {
    if !ffmpeg() {
        eprintln!("ffmpeg with libtheora isn't installed: skipped");
        return;
    }
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("theora");
    std::fs::create_dir_all(&dir).unwrap();
    let moving = "testsrc2=size=320x240:rate=25";
    let noisy = "testsrc2=size=320x240:rate=25,noise=alls=40:allf=t";
    let mandel = "mandelbrot=size=320x240:rate=25";
    // (cellauto's and life's first rows/cells are random unless seeded.)
    let scrolling = "cellauto=s=320x240:rate=25:rule=110:seed=1,scroll=h=0.037:v=-0.029";
    let shaking = "life=s=320x240:mold=10:rate=25:ratio=0.5:seed=5:death_color=#C83232:life_color=#00ff00,\
                   scroll=h=0.043:v=0.051";
    let wobbling = "testsrc2=s=320x240:rate=25,crop=w=200:h=150:x='60+50*sin(n*1.3)':y='45+40*cos(n*0.9)'";
    let cases: &[(&str, &str, (u32, u32), &str, &[&str])] = &[
        ("scrolling", scrolling, (320, 240), "yuv420p", &["-frames:v", "30", "-q:v", "6", "-g", "100"]),
        ("shaking", shaking, (320, 240), "yuv444p", &["-frames:v", "30", "-q:v", "6", "-g", "100"]),
        ("shaking-420", shaking, (320, 240), "yuv420p", &["-frames:v", "30", "-q:v", "2", "-g", "100"]),
        ("shaking-odd-422", shaking, (93, 61), "yuv422p", &["-frames:v", "24", "-q:v", "6", "-g", "100"]),
        ("wobbling-444", wobbling, (176, 144), "yuv444p", &["-frames:v", "24", "-q:v", "9", "-g", "50"]),
        ("420-q6", moving, (320, 240), "yuv420p", &["-frames:v", "30", "-q:v", "6", "-g", "12"]),
        ("422-q6", moving, (320, 240), "yuv422p", &["-frames:v", "30", "-q:v", "6", "-g", "12"]),
        ("444-q6", moving, (320, 240), "yuv444p", &["-frames:v", "30", "-q:v", "6", "-g", "12"]),
        ("420-q0", moving, (176, 144), "yuv420p", &["-frames:v", "30", "-q:v", "0", "-g", "250"]),
        ("420-q10", moving, (176, 144), "yuv420p", &["-frames:v", "30", "-q:v", "10", "-g", "250"]),
        ("420-intra", moving, (176, 144), "yuv420p", &["-frames:v", "10", "-q:v", "7", "-g", "1"]),
        ("420-noise", noisy, (320, 240), "yuv420p", &["-frames:v", "20", "-q:v", "8", "-g", "50"]),
        ("444-noise", noisy, (200, 120), "yuv444p", &["-frames:v", "20", "-q:v", "4", "-g", "50"]),
        ("420-bitrate", mandel, (320, 240), "yuv420p", &["-frames:v", "40", "-b:v", "200k", "-g", "100"]),
        ("422-bitrate", mandel, (256, 192), "yuv422p", &["-frames:v", "40", "-b:v", "150k", "-g", "100"]),
        ("odd-420", moving, (71, 37), "yuv420p", &["-frames:v", "20", "-q:v", "5", "-g", "8"]),
        ("odd-422", moving, (93, 61), "yuv422p", &["-frames:v", "20", "-q:v", "5", "-g", "8"]),
        ("odd-444", moving, (55, 129), "yuv444p", &["-frames:v", "20", "-q:v", "5", "-g", "8"]),
        // (FFmpeg's decoder refuses frames one macro block wide.)
        ("tiny", moving, (24, 24), "yuv420p", &["-frames:v", "10", "-q:v", "5", "-g", "4"]),
        ("speed0", moving, (320, 240), "yuv420p", &["-frames:v", "25", "-q:v", "5", "-speed_level", "0"]),
        ("speed2", moving, (320, 240), "yuv420p", &["-frames:v", "25", "-q:v", "5", "-speed_level", "2"]),
        ("wide", moving, (1000, 56), "yuv420p", &["-frames:v", "10", "-q:v", "5", "-g", "5"]),
    ];
    for (name, source, size, pix_fmt, args) in cases {
        let (ogv, yuv) = make_stream(&dir, name, source, *size, pix_fmt, args);
        check(name, &ogv, &yuv);
    }
}

#[test]
fn damaged_frames_are_refused_without_panicking() {
    let ogv = std::fs::read(data_dir().join("odd-35x19-420.ogv")).unwrap();
    let mut ogg = OggReader::new();
    ogg.push(&ogv);
    let (serial, headers) = ogg.theora_headers().unwrap();
    let packets: Vec<Vec<u8>> =
        std::iter::from_fn(|| ogg.next_packet()).filter(|p| p.serial == serial).map(|p| p.data).collect();
    // A small xorshift: the same damage every run.
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..300 {
        let mut decoder = TheoraDecoder::new(headers.iter().map(|h| h.as_slice())).unwrap();
        for packet in &packets {
            let mut packet = packet.clone();
            match random() % 4 {
                0 => {}
                1 => packet.truncate(random() as usize % (packet.len() + 1)),
                _ => {
                    for _ in 0..1 + random() % 8 {
                        let at = random() as usize % packet.len().max(1);
                        if let Some(byte) = packet.get_mut(at) {
                            *byte ^= 1 << (random() % 8);
                        }
                    }
                }
            }
            let _ = decoder.decode(&packet);
        }
    }
}

/// The fuzzer's timeout (the weekly run's first, 2026-12): a 48 × 1045104 frame (its headers say so) whose key frames
/// are packets of 470 bytes. Their tokens were read on past the packet's end, as zeros, for every one of the frame's
/// 1.2 million blocks (111 million bits; 9 s a frame with AddressSanitizer): now refused a little past the end. And
/// a frame larger than the decoder's limit is refused with the headers.
#[test]
fn a_frame_whose_data_ends_early_is_refused() {
    let ogv = std::fs::read(data_dir().join("fuzz/tall-frame-short-packet.ogv")).unwrap();
    let mut ogg = OggReader::new();
    ogg.push(&ogv);
    let (serial, headers) = ogg.theora_headers().unwrap();
    let mut decoder = TheoraDecoder::new(headers.iter().map(|h| h.as_slice())).unwrap();
    assert_eq!((decoder.info().frame_width, decoder.info().frame_height), (48, 1045104));
    let packet = std::iter::from_fn(|| ogg.next_packet()).find(|p| p.serial == serial).unwrap();
    assert_eq!(packet.data.len(), 470);
    assert_eq!(decoder.decode(&packet.data).unwrap_err(), Error::Corrupt("the frame's data ends early"));

    let refused = |limit| TheoraDecoder::with_frame_size_limit(headers.iter().map(|h| h.as_slice()), limit).err();
    let too_large = Some(Error::BadHeader("the frame is larger than the decoder's limit"));
    assert_eq!(refused(48 * 1045104 - 1), too_large);
    assert_eq!(refused(48 * 1045104), None);
    // The largest frame the header can declare, 1048560 × 1048560 (its macro blocks 65535 each way).
    let mut info = headers[0].clone();
    info[10..14].copy_from_slice(&[0xff; 4]);
    let largest = [info.as_slice(), &headers[1], &headers[2]];
    assert_eq!(TheoraDecoder::new(largest).err(), too_large);
}

/// Decoding speed at 1080p (`cargo test --release -p kompoz-theora --test theora -- --ignored --nocapture`).
#[test]
#[ignore]
fn speed_1080p() {
    if !ffmpeg() {
        eprintln!("ffmpeg with libtheora isn't installed: skipped");
        return;
    }
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("theora");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, args) in [("1080p-q6", ["-q:v", "6"]), ("1080p-8M", ["-b:v", "8M"])] {
        let ogv = dir.join(format!("{name}.ogv"));
        if !ogv.exists() {
            let status = Command::new("ffmpeg")
                .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
                .arg("testsrc2=size=1920x1080:rate=30,noise=alls=12:allf=t")
                .args(["-frames:v", "120", "-pix_fmt", "yuv420p", "-c:v", "libtheora", "-g", "60"])
                .args(args)
                .arg(&ogv)
                .status()
                .unwrap();
            assert!(status.success());
        }
        let data = std::fs::read(&ogv).unwrap();
        let mut ogg = OggReader::new();
        ogg.push(&data);
        let (serial, headers) = ogg.theora_headers().unwrap();
        let packets: Vec<Vec<u8>> =
            std::iter::from_fn(|| ogg.next_packet()).filter(|p| p.serial == serial).map(|p| p.data).collect();
        // The best of five runs (the machine may be busy).
        let mut seconds = f64::MAX;
        for _ in 0..5 {
            let mut decoder = TheoraDecoder::new(headers.iter().map(|h| h.as_slice())).unwrap();
            let start = std::time::Instant::now();
            for packet in &packets {
                decoder.decode(packet).unwrap();
            }
            seconds = seconds.min(start.elapsed().as_secs_f64());
        }
        let bits = data.len() as f64 * 8.0 / (packets.len() as f64 / 30.0);
        println!(
            "{name}: {} frames in {seconds:.3} s: {:.1} frames/s ({:.1} Mbit/s stream)",
            packets.len(),
            packets.len() as f64 / seconds,
            bits / 1e6
        );
    }
}
