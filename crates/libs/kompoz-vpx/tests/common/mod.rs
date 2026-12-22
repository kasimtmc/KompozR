//! The conformance tests' helpers: streams made with the installed ffmpeg (libvpx's encoders), libvpx's own decode
//! of them (ffmpeg's `framemd5` of every shown frame), and a check that ours is the same, frame by frame.
//! Without ffmpeg (or without its libvpx) the generated-stream tests pass with a note, skipped.

#![allow(dead_code)]

pub mod craft;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use kompoz_vpx::ivf::IvfReader;
use kompoz_vpx::{Frame, Vp8Decoder, Vp9Decoder};

/// Whether ffmpeg with libvpx's encoders and decoders is installed.
pub fn ffmpeg() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let Ok(out) = Command::new("ffmpeg").args(["-hide_banner", "-encoders"]).output() else { return false };
        let encoders = String::from_utf8_lossy(&out.stdout);
        let Ok(out) = Command::new("ffmpeg").args(["-hide_banner", "-decoders"]).output() else { return false };
        let decoders = String::from_utf8_lossy(&out.stdout);
        encoders.contains("libvpx-vp9") && decoders.contains("libvpx-vp9") && decoders.contains(" libvpx ")
    })
}

/// A name for a file being made, unique to this call (tests making the same stream at once each write their
/// own, then rename it into place).
fn part_name(name: &str, ext: &str) -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    format!("{name}.{}-{}.part.{ext}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-vpx-streams");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The data directory of the streams kept in the repository.
pub fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

/// A stream made (once, then kept in the target directory) by `ffmpeg <args> <name>.ivf`; `None` without ffmpeg.
/// `{passlog}` in the arguments is replaced by a two-pass log file's prefix.
pub fn stream(name: &str, args: &[&str]) -> Option<PathBuf> {
    if !ffmpeg() {
        eprintln!("ffmpeg with libvpx is not installed: {name} skipped");
        return None;
    }
    let path = dir().join(format!("{name}.ivf"));
    if path.exists() {
        return Some(path);
    }
    let tmp = dir().join(part_name(name, "ivf"));
    let passlog = dir().join(part_name(name, "passlog"));
    let passlog = passlog.to_str().unwrap();
    let args: Vec<String> = args.iter().map(|a| a.replace("{passlog}", passlog)).collect();
    // Two passes if asked for: "-pass 2" in the arguments means run "-pass 1" first.
    if args.iter().any(|a| a == "2") && args.windows(2).any(|w| w[0] == "-pass" && w[1] == "2") {
        let mut first: Vec<String> = args.clone();
        for i in 0..first.len() - 1 {
            if first[i] == "-pass" {
                first[i + 1] = "1".into();
            }
        }
        let status = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(&first)
            .args(["-f", "null", "-"])
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg's first pass of {name} failed");
    }
    let status = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(&args)
        .args(["-f", "ivf"])
        .arg(&tmp)
        .status()
        .unwrap();
    assert!(status.success(), "ffmpeg failed to make {name}");
    std::fs::rename(&tmp, &path).unwrap();
    Some(path)
}

/// Whether libvpx's own `vpxenc` is installed (for settings ffmpeg does not pass on, such as dynamic resizing).
pub fn vpxenc() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| Command::new("vpxenc").arg("--help").output().is_ok())
}

/// A stream made (once) by `vpxenc <args>` from a Y4M source `ffmpeg <src>` makes; `None` without both tools.
pub fn vpxenc_stream(name: &str, src: &[&str], args: &[&str]) -> Option<PathBuf> {
    if !ffmpeg() || !vpxenc() {
        eprintln!("ffmpeg or vpxenc is not installed: {name} skipped");
        return None;
    }
    let path = dir().join(format!("{name}.ivf"));
    if path.exists() {
        return Some(path);
    }
    let y4m = dir().join(part_name(name, "y4m"));
    let status = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(src)
        .args(["-strict", "-1", "-f", "yuv4mpegpipe"])
        .arg(&y4m)
        .status()
        .unwrap();
    assert!(status.success(), "ffmpeg failed to make {name}'s source");
    let tmp = dir().join(part_name(name, "ivf"));
    let out = Command::new("vpxenc")
        .args(["--codec=vp9", "--ivf", "-q"])
        .args(args)
        .arg("-o")
        .arg(&tmp)
        .arg(&y4m)
        .output()
        .unwrap();
    assert!(out.status.success(), "vpxenc failed to make {name}: {}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_file(&y4m);
    std::fs::rename(&tmp, &path).unwrap();
    Some(path)
}

/// Generates (if needed, with vpxenc) and checks one stream.
pub fn vpxenc_conformance(name: &str, src: &[&str], args: &[&str]) {
    if let Some(path) = vpxenc_stream(name, src, args) {
        check(&path);
    }
}

/// Saves a stream built by the test (always anew, with no cached reference decode) and checks it.
pub fn check_crafted(name: &str, data: &[u8]) {
    let path = dir().join(format!("{name}.ivf"));
    std::fs::write(&path, data).unwrap();
    let _ = std::fs::remove_file(path.with_extension("md5"));
    check(&path);
}

/// libvpx's decode of a stream: each shown frame's MD5 (ffmpeg's framemd5, the decoder's own pixel format).
pub fn reference_md5s(path: &Path, vp9: bool) -> Vec<String> {
    let cache = path.with_extension("md5");
    if let Ok(text) = std::fs::read_to_string(&cache) {
        return text.lines().map(str::to_owned).collect();
    }
    let decoder = if vp9 { "libvpx-vp9" } else { "libvpx" };
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-c:v", decoder, "-i"])
        .arg(path)
        .args(["-fps_mode", "passthrough", "-noautoscale", "-f", "framemd5", "-"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ffmpeg failed to decode {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    let md5s: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.rsplit(',').next().map(|s| s.trim().to_owned()))
        .collect();
    std::fs::write(&cache, md5s.join("\n")).unwrap();
    md5s
}

/// The thread counts every stream is decoded with (each must give the same frames).
#[cfg(not(miri))]
pub const THREADS: &[usize] = &[1, 2, 3, 4, 8];
/// Under Miri (thousands of times slower), one thread and two: the workers' jobs, their hand-overs and the frame's
/// rows shared between threads are all still taken.
#[cfg(miri)]
pub const THREADS: &[usize] = &[1, 2];

/// The packets decoded of each stream: all of them; under Miri the first two (a key frame and an inter frame), each
/// one's frame still checked against libvpx's.
#[cfg(not(miri))]
pub const PACKETS: usize = usize::MAX;
#[cfg(miri)]
pub const PACKETS: usize = 2;

/// Decodes a whole IVF file with ours: every shown frame.
pub fn decode_all(data: &[u8]) -> Vec<Frame> {
    decode_all_with(data, 8)
}

/// Decodes a whole IVF file with ours on (at most) `threads` threads: every shown frame.
pub fn decode_all_with(data: &[u8], threads: usize) -> Vec<Frame> {
    decode_all_mode(data, threads, false)
}

/// Decodes a whole IVF file with ours on (at most) `threads` threads, VP9 frame-parallel if `frame_parallel`:
/// every shown frame (the ones held back at the end too).
pub fn decode_all_mode(data: &[u8], threads: usize, frame_parallel: bool) -> Vec<Frame> {
    let reader = IvfReader::new(data).unwrap();
    let vp9 = &reader.header.fourcc == b"VP90";
    let mut frames = Vec::new();
    let mut vp8 = Vp8Decoder::with_threads(threads);
    let mut vp9d =
        if frame_parallel { Vp9Decoder::with_frame_parallel(threads) } else { Vp9Decoder::with_threads(threads) };
    for (i, packet) in reader.enumerate().take(PACKETS) {
        let packet = packet.unwrap();
        let out = if vp9 { vp9d.decode(packet.data) } else { vp8.decode(packet.data) };
        match out {
            Ok(Some(frame)) => frames.push(frame),
            Ok(None) => {}
            Err(e) => panic!("packet {i}: {e}"),
        }
    }
    while let Some(frame) = vp9d.flush() {
        frames.push(frame);
    }
    frames
}

/// Checks ours against libvpx's decode, frame by frame.
pub fn check(path: &Path) {
    let data = std::fs::read(path).unwrap();
    let vp9 = &data[8..12] == b"VP90";
    let expected = reference_md5s(path, vp9);
    check_md5s(path, &data, &expected);
}

/// Checks ours against a list of expected frame MD5s, decoding with each of [`THREADS`].
pub fn check_md5s(path: &Path, data: &[u8], expected: &[String]) {
    let vp9 = &data[8..12] == b"VP90";
    // Every thread count, and for VP9 frame-parallel too (on more than one thread).
    let modes =
        THREADS.iter().map(|&t| (t, false)).chain(THREADS.iter().filter(|&&t| vp9 && t > 1).map(|&t| (t, true)));
    for (threads, frame_parallel) in modes {
        let frames = decode_all_mode(data, threads, frame_parallel);
        for (i, (frame, want)) in frames.iter().zip(expected).enumerate() {
            let got = md5_hex(&frame.to_packed_visible());
            assert_eq!(
                &got,
                want,
                "{}: frame {i} ({}x{}, {} bits; {threads} threads, frame-parallel {frame_parallel}) differs from libvpx's",
                path.display(),
                frame.width,
                frame.height,
                frame.bit_depth
            );
        }
        let expected_len = if PACKETS == usize::MAX { expected.len() } else { frames.len().max(1) };
        assert_eq!(
            frames.len(),
            expected_len,
            "{}: frame count ({threads} threads, frame-parallel {frame_parallel})",
            path.display()
        );
    }
}

/// Generates (if needed) and checks one stream.
pub fn conformance(name: &str, args: &[&str]) {
    if let Some(path) = stream(name, args) {
        check(&path);
    }
}

// MD5 (RFC 1321), for comparing frames with ffmpeg's framemd5.
pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14,
        20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6,
        10, 15, 21,
    ];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let mut h: [u32; 4] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let (mut a, mut b, mut c, mut d) = (h[0], h[1], h[2], h[3]);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
    }
    h.iter().flat_map(|v| v.to_le_bytes()).map(|b| format!("{b:02x}")).collect()
}

#[test]
fn md5_known() {
    assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(md5_hex(b"The quick brown fox jumps over the lazy dog"), "9e107d9d372bb6826bd81d3542a419d6");
}
