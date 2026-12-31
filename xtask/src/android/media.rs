//! `cargo xtask android media-check`: the media player's engines on Android (Media3's ExoPlayer through
//! kompoz-media-exoplayer's KompozMediaPlayer, KompozR's own MediaCodec engine) checked on a device or an emulator: the
//! showcase's app installed and started with its media check asked for (a file `kompoz-media-check` in its files:
//! examples/showcase/src/media_check.rs), its bundled clips played, its log followed until the check says "passed" or
//! "FAILED". Beside them, a fixture made here with ffmpeg (3 s of VP8 with a key frame every 500 ms, two Vorbis tones
//! in English and French, Turkish SubRip subtitles, in Matroska: nothing downloaded) pushed into its files (subtitle
//! cues, a key-frame seek), and an HTTP server of this task's own serving it through `adb reverse` (127.0.0.1 on the
//! device, cleartext the showcase allows for it alone), refusing any request without the header `X-Kompoz-Check: v2`
//! (the headers on every request: the media's and each range the player reads).
//!
//! The media session and library (stage 17 V6b, V6c): the app's own steps drive its Media3 session through the
//! system's media session service and browse and play its library through a browser bound to its playback service
//! (examples/showcase/src/media_check/session.rs); here, before them, what browsers in other apps find — the service
//! listed by the device for the framework's and Media3's browser actions (as Android Auto looks for media apps), and
//! the APK's manifest giving Android Auto's description (aapt2 of the SDK's build tools); after them, the app's
//! process gone, a play key (`input keyevent KEYCODE_MEDIA_PLAY`, a headset's) resuming playback through Media3's
//! media button receiver: the session seen playing the item played last (`dumpsys media_session`).
//!
//! Adaptive streams and downloads (stage 17 V6a): a second server of this task's own serves kompoz-platform's stream
//! fixtures (tests/media/streams/: HLS, DASH, Smooth Streaming; made by its make.sh) through `adb reverse` too, with
//! the same header asked for (the downloads' requests carry it as the players' do), each file answered
//! [`STREAM_DELAY`] late so that a download runs long enough to be paused; the app's request `GET /__stop` stops it
//! (examples/showcase/src/media_check/streams_android.rs: then the stored streams play with no server).
//!
//! The engine (stage 17 V8): `--engine mediacodec` runs the check on KompozR's own MediaCodec engine (a file
//! `kompoz-media-engine` in the app's files says it), `--engine exoplayer` on ExoPlayer's; CI runs both.
//!
//! A live stream (stage 20): a third server of this task's own serves a fragmented MP4 made here with ffmpeg (H.264
//! and AAC, a fragment every 500 ms) as a live encoder's server does — in chunks, with no length and no ranges, each
//! fragment sent as its time comes, the connection closed at its end — and fails the check for any request asking for
//! a range: the app plays it as it arrives, its duration unknown and not seekable, to its end.

use super::{Options, adb, adb_output, quoted};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const PACKAGE: &str = "dev.kompozr.showcase";
/// The playback service (`:kompoz-media-session`'s), as the device names it.
const SERVICE: &str = "dev.kompozr.showcase/dev.kompozr.media.session.media3.KompozPlaybackService";
/// The browsers' actions it answers.
const BROWSER_ACTIONS: [&str; 2] =
    ["android.media.browse.MediaBrowserService", "androidx.media3.session.MediaLibraryService"];
const ACTIVITY: &str = "dev.kompozr.showcase/.MainActivity";
/// The header the server asks for, as the check sends it.
const HEADER: (&str, &str) = ("x-kompoz-check", "v2");
/// How late the stream server answers each file.
const STREAM_DELAY: Duration = Duration::from_millis(120);

/// What a server serves: the fixture at every path, or a folder's files by their paths, or (stage 20) a fragmented
/// MP4 at every path as a live stream (in chunks, no length, no ranges, a fragment every [`LIVE_FRAGMENT`]).
pub(crate) enum Files {
    One(Vec<u8>),
    Folder(PathBuf),
    Live(Vec<u8>),
}

/// (stage 20) How long each fragment of the live fixture is, and how long after the one before it is sent.
const LIVE_FRAGMENT: Duration = Duration::from_millis(500);

/// A served file's type, by its name (Media3 reads the manifests' by their URIs; the segments' sniffed).
fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, e)| e) {
        Some("m3u8") => "application/vnd.apple.mpegurl",
        Some("mpd") => "application/dash+xml",
        Some("mp4" | "m4s") => "video/mp4",
        Some("ts") => "video/mp2t",
        Some("vtt") => "text/vtt",
        _ if path.ends_with("/Manifest") => "text/xml",
        _ => "application/octet-stream",
    }
}

/// A request's path (`%XX` decoded) as a file under `root`: none outside it. A first folder named `~…` is a copy of the
/// root under another URL: Media3's cache is keyed by URL, so the HLS and DASH fixtures (one set of segments) would
/// share their stored segments, and removing one download would take the other's.
fn file_of(root: &Path, target: &str) -> Option<PathBuf> {
    let path = target.split(['?', '#']).next()?.trim_start_matches('/');
    let path = match path.split_once('/') {
        Some((copy, rest)) if copy.starts_with('~') => rest,
        _ => path,
    };
    let bytes = path.as_bytes();
    let (mut decoded, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    let path = String::from_utf8(decoded).ok()?;
    if path.is_empty() || path.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
        return None;
    }
    Some(root.join(path))
}

/// (stage 17 V9) The advanced-colour fixtures the check plays: a camera's log, Dolby Vision profile 5, HDR10+.
const ADVANCED: [&str; 3] = ["log.webm", "dv-p5.mp4", "hdr10plus.mp4"];

/// The fixture (see above), made with ffmpeg into `dir` once.
fn fixture(dir: &Path) -> Result<PathBuf, String> {
    let out = dir.join("kompoz-media-fixture.mkv");
    if out.is_file() {
        return Ok(out);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let srt = dir.join("kompoz-media-fixture.srt");
    std::fs::write(&srt, "1\n00:00:00,500 --> 00:00:01,500\nMerhaba\n\n2\n00:00:02,000 --> 00:00:02,800\nDünya\n")
        .map_err(|e| format!("{}: {e}", srt.display()))?;
    let made = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error"])
        .args(["-f", "lavfi", "-i", "smptebars=size=320x240:rate=30:duration=3"])
        .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3"])
        .args(["-f", "lavfi", "-i", "sine=frequency=880:sample_rate=48000:duration=3"])
        .arg("-i")
        .arg(&srt)
        .args(["-map", "0:v", "-map", "1:a", "-map", "2:a", "-map", "3:s"])
        .args(["-c:v", "libvpx", "-g", "15", "-keyint_min", "15", "-b:v", "300k"])
        .args(["-c:a", "libvorbis", "-ac", "2", "-c:s", "srt"])
        .args(["-metadata:s:a:0", "language=eng", "-metadata:s:a:1", "language=fra", "-metadata:s:s:0", "language=tur"])
        .arg(&out)
        .status()
        .map_err(|e| format!("ffmpeg (the fixture's maker): {e}"))?;
    if !made.success() {
        let _ = std::fs::remove_file(&out);
        return Err(format!("ffmpeg: {made}"));
    }
    Ok(out)
}

/// (stage 20) The live fixture (see above): 4 s of H.264 and AAC in a fragmented MP4 whose header tells no samples
/// and no duration (`empty_moov`), a fragment at each key frame ([`LIVE_FRAGMENT`] apart), made with ffmpeg into
/// `dir` once.
fn live_fixture(dir: &Path) -> Result<PathBuf, String> {
    let out = dir.join("kompoz-media-live.mp4");
    if out.is_file() {
        return Ok(out);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let made = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error"])
        .args(["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=30:duration=4"])
        .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=4"])
        .args(["-c:v", "libx264", "-profile:v", "baseline", "-pix_fmt", "yuv420p", "-g", "15", "-keyint_min", "15"])
        .args(["-sc_threshold", "0", "-c:a", "aac", "-ac", "2", "-b:a", "96k"])
        .args(["-movflags", "+frag_keyframe+empty_moov+default_base_moof", "-f", "mp4"])
        .arg(&out)
        .status()
        .map_err(|e| format!("ffmpeg (the live fixture's maker): {e}"))?;
    if !made.success() {
        let _ = std::fs::remove_file(&out);
        return Err(format!("ffmpeg: {made}"));
    }
    Ok(out)
}

/// (stage 20) Where a fragmented MP4's fragments start: the offsets of its `moof` boxes.
fn fragment_starts(mp4: &[u8]) -> Vec<usize> {
    let (mut starts, mut at) = (Vec::new(), 0usize);
    while at + 8 <= mp4.len() {
        let size = u32::from_be_bytes([mp4[at], mp4[at + 1], mp4[at + 2], mp4[at + 3]]) as usize;
        if &mp4[at + 4..at + 8] == b"moof" {
            starts.push(at);
        }
        if size < 8 {
            break;
        }
        at += size;
    }
    starts
}

/// (stage 20) The live fixture sent as a live encoder's server sends it: its header and first fragment at once, each
/// next fragment [`LIVE_FRAGMENT`] later, each as a chunk; the terminating chunk at its end. False if the peer left.
fn send_live(mut stream: &TcpStream, mp4: &[u8]) -> bool {
    let mut cuts = fragment_starts(mp4);
    cuts.retain(|&c| c > 0);
    cuts.push(mp4.len());
    let mut from = 0;
    for (i, &to) in cuts.iter().enumerate().skip(1) {
        if i > 1 {
            std::thread::sleep(LIVE_FRAGMENT);
        }
        let part = &mp4[from..to];
        let sent = stream.write_all(format!("{:x}\r\n", part.len()).as_bytes()).is_ok()
            && stream.write_all(part).is_ok()
            && stream.write_all(b"\r\n").is_ok()
            && stream.flush().is_ok();
        if !sent {
            return false;
        }
        from = to;
    }
    stream.write_all(b"0\r\n\r\n").is_ok()
}

/// (stage 18) The fixtures of KompozR's own decoders in the engines (examples/showcase/src/media_check/own.rs): the
/// frame-numbered clips of kompoz-platform's tests/media/make-software.sh, and made here with ffmpeg once into
/// `dir` (nothing downloaded) the same pictures as Theora in Matroska, VP9 profile 2 and 10-bit AV1, a VP9 picture
/// with Vorbis (English) and Opus (French) tracks, 6 s of a 440 Hz tone in each sound codec, and an Opus with a
/// silence in it (2 s of tone, 3 s of silence, 3 s of tone); and make-advanced.sh's HDR10+ clip as VP9 in WebM.
fn own_fixtures(workspace: &Path, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let media = workspace.join("crates/libs/kompoz-media/tests/media");
    for name in ["sw-theora.ogv", "sw-vp9.webm", "sw-vp8.webm", "sw-av1.mkv"] {
        std::fs::copy(media.join(name), dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
    }
    // (make-software.sh's picture)
    let pic = "color=c=black:s=160x96:r=10:d=2,drawbox=x=0:y=0:w=40:h=48:c=white:t=fill,\
               drawbox=x=40:y=0:w=40:h=48:c=yellow:t=fill,drawbox=x=80:y=0:w=40:h=48:c=lime:t=fill,\
               drawbox=x=120:y=0:w=40:h=48:c=red:t=fill,format=yuv420p,\
               geq=lum='if(between(Y\\,64\\,87)*lt(X\\,8*(N+1))\\,235\\,p(X\\,Y))':cb='p(X\\,Y)':cr='p(X\\,Y)'";
    let pic10 = format!("{pic},format=yuv420p10le");
    let tone = |seconds: u32| format!("sine=f=440:d={seconds}:r=48000");
    let vp9 = ["-c:v", "libvpx-vp9", "-g", "10", "-b:v", "200k", "-deadline", "realtime", "-cpu-used", "8"];
    let made: [(&str, Vec<String>); 10] = [
        (
            "sw-theora.mkv",
            args(&[
                &["-f", "lavfi", "-i", pic, "-f", "lavfi", "-i", &tone(2)][..],
                &["-c:v", "libtheora", "-g", "10", "-q:v", "7", "-c:a", "libvorbis", "-q:a", "0"],
            ]),
        ),
        ("sw-vp9-p2.webm", args(&[&["-f", "lavfi", "-i", &pic10][..], &vp9, &["-profile:v", "2"]])),
        (
            "sw-av1-10.mkv",
            args(&[
                &["-f", "lavfi", "-i", &pic10][..],
                &["-c:v", "libaom-av1", "-g", "10", "-cpu-used", "8", "-crf", "30"],
            ]),
        ),
        (
            "sw-tracks.mkv",
            args(&[
                &["-f", "lavfi", "-i", pic, "-f", "lavfi", "-i", &tone(2)][..],
                &["-f", "lavfi", "-i", "sine=f=880:d=2:r=48000", "-map", "0:v", "-map", "1:a", "-map", "2:a"],
                &vp9,
                &[
                    "-c:a:0",
                    "libvorbis",
                    "-c:a:1",
                    "libopus",
                    "-metadata:s:a:0",
                    "language=eng",
                    "-metadata:s:a:1",
                    "language=fra",
                ],
            ]),
        ),
        ("sw-tone.ogg", args(&[&["-f", "lavfi", "-i", &tone(6)][..], &["-c:a", "libvorbis"]])),
        ("sw-tone.opus", args(&[&["-f", "lavfi", "-i", &tone(6)][..], &["-c:a", "libopus"]])),
        ("sw-tone.flac", args(&[&["-f", "lavfi", "-i", &tone(6)][..], &["-c:a", "flac"]])),
        ("sw-tone.mp3", args(&[&["-f", "lavfi", "-i", &tone(6)][..], &["-c:a", "libmp3lame"]])),
        ("sw-tone.mp2", args(&[&["-f", "lavfi", "-i", &tone(6)][..], &["-c:a", "mp2"]])),
        (
            "sw-gap.opus",
            args(&[
                &["-f", "lavfi", "-i", &tone(8)][..],
                &["-af", "volume='if(between(t,2,5),0,1)':eval=frame", "-c:a", "libopus"],
            ]),
        ),
    ];
    // (VP9 with HDR10+ in WebM's BlockAdditional, FFmpeg's libvpx-vp9 carrying make-advanced.sh's HDR10+ HEVC's)
    let hdr10plus = media.join("hdr10plus.mp4").to_string_lossy().into_owned();
    let vp9_hdr10plus: (&str, Vec<String>) = (
        "sw-vp9-hdr10plus.webm",
        args(&[
            &["-i", &hdr10plus][..],
            &["-c:v", "libvpx-vp9", "-profile:v", "2", "-pix_fmt", "yuv420p10le"],
            &["-deadline", "realtime", "-cpu-used", "8"],
        ]),
    );
    for (name, args) in made.into_iter().chain([vp9_hdr10plus]) {
        let out = dir.join(name);
        if out.is_file() {
            continue;
        }
        let status = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error"])
            .args(&args)
            .arg(&out)
            .status()
            .map_err(|e| format!("ffmpeg ({name}): {e}"))?;
        if !status.success() {
            let _ = std::fs::remove_file(&out);
            return Err(format!("ffmpeg ({name}): {status}"));
        }
    }
    Ok(())
}

fn args(parts: &[&[&str]]) -> Vec<String> {
    parts.iter().flat_map(|p| p.iter().map(|a| a.to_string())).collect()
}

/// The format the app's log is read in: each line's time in microseconds since 1970, its process and thread.
const LOG_FORMAT: [&str; 6] = ["-v", "threadtime", "-v", "epoch", "-v", "usec"];

/// The main log buffer's size as `logcat -G` takes it (`256K`, `16M`), from `logcat -g`; None where it isn't said.
fn log_buffer(o: &Options) -> Option<String> {
    let out = adb_output(o, &["logcat", "-b", "main", "-g"], None).ok()?;
    buffer_size(&String::from_utf8_lossy(&out))
}

/// `main: ring buffer is 256 KiB (…)` (or `256Kb`, `2 MiB`) as `256K`, `2M`.
fn buffer_size(said: &str) -> Option<String> {
    let rest = said.split_once("ring buffer is ")?.1;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let unit = rest[digits.len()..].trim_start().chars().next()?;
    let n: u64 = digits.parse().ok()?;
    match unit.to_ascii_uppercase() {
        'K' => Some(format!("{n}K")),
        'M' => Some(format!("{n}M")),
        'B' if n >= 1024 => Some(format!("{}K", n / 1024)),
        _ => None,
    }
}

/// A line of [`LOG_FORMAT`]'s time: microseconds since 1970.
fn micros(line: &str) -> Option<u64> {
    let (seconds, fraction) = line.split_whitespace().next()?.split_once('.')?;
    let fraction = format!("{fraction:0<6}");
    Some(seconds.parse::<u64>().ok()? * 1_000_000 + fraction.get(..6)?.parse::<u64>().ok()?)
}

/// The streamed copy of the app's log and the device's dump of it at the end, as one log in the order of the lines'
/// times: either copy may lack lines the other has (a streaming reader's lines skipped, the buffer's oldest pruned),
/// and a line written after another — the step's line before its player is made, its decoder's after — has a later
/// time whichever copy it came from.
fn merged(streamed: &str, dumped: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut lines: Vec<(u64, usize, &str)> = Vec::new();
    for line in streamed.lines().chain(dumped.lines()) {
        let line = line.trim_end();
        if let Some(t) = micros(line)
            && seen.insert(line)
        {
            lines.push((t, lines.len(), line));
        }
    }
    lines.sort_unstable();
    lines.iter().map(|(_, _, l)| format!("{l}\n")).collect()
}

/// (stage 18) The own decoders' steps held to what each expected (`own #<n>: <file> <mode>: expect …` in the app's
/// log, numbered from 1, then the engines' "KompozR's <mime> decoder (…)" lines until the next step): what each
/// step's decoders were. A step's number missing is a line the log lost, said as such: its decoders would be the step
/// before's.
fn own_decoders_as_expected(log: &str) -> Result<Vec<String>, String> {
    let mut steps: Vec<(String, String, Vec<String>)> = Vec::new();
    for line in log.lines() {
        if let Some((_, step)) = line.split_once("media check: own #") {
            let (n, step) = step.split_once(": ").unwrap_or((step, ""));
            let n: usize = n.trim().parse().map_err(|_| format!("a step's number unread: {line}"))?;
            if n != steps.len() + 1 {
                return Err(format!(
                    "the log lost the line of KompozR's own decoders' step {} (the next read is step {n}: {step}); \
                     its decoders can't be told from the step before's",
                    steps.len() + 1
                ));
            }
            let (what, expect) = step.split_once(": expect ").unwrap_or((step, ""));
            steps.push((what.trim().to_string(), expect.trim().to_string(), Vec::new()));
        } else if let Some((_, decoder)) = line.split_once("media player: KompozR's ")
            && let Some(step) = steps.last_mut()
        {
            step.2.push(decoder.trim().to_string());
        }
    }
    if steps.is_empty() {
        return Err("no step of KompozR's own decoders in the log".into());
    }
    let mut said = Vec::new();
    for (what, expect, decoders) in steps {
        let wrong = match expect.as_str() {
            "KompozR's" => decoders.is_empty(),
            "the device's" => !decoders.is_empty(),
            _ => false,
        };
        if wrong {
            return Err(format!("{what}: {expect} expected, KompozR's decoders: {decoders:?}"));
        }
        if !expect.is_empty() {
            said.push(format!("{what}: {expect} ({})", decoders.join(", ")));
        }
    }
    Ok(said)
}

/// What the server saw: requests served, and refused (no header); (stage 20) and asking for a range.
#[derive(Default)]
pub(crate) struct Seen {
    served: AtomicUsize,
    refused: AtomicUsize,
    ranged: AtomicUsize,
}

/// A request's range (`bytes=a-` or `bytes=a-b`) within `len` bytes: its first and last byte.
fn range(header: &str, len: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    let (a, b) = spec.split_once('-')?;
    let start: u64 = a.trim().parse().ok()?;
    let end = if b.trim().is_empty() { len.checked_sub(1)? } else { b.trim().parse::<u64>().ok()?.min(len - 1) };
    (start <= end && end < len).then_some((start, end))
}

/// One connection: answered, then ended the way a peer expects ([`crate::web::end_connection`]).
fn serve(stream: TcpStream, files: &Files, seen: &Seen, stop: &AtomicBool) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    answer(&stream, files, seen, stop);
    crate::web::end_connection(&stream);
}

/// A connection's request read, the file's bytes (or the range asked for) sent if it has the header; a folder's
/// server stops on `/__stop`.
fn answer(stream: &TcpStream, files: &Files, seen: &Seen, stop: &AtomicBool) {
    let mut reader = BufReader::new(stream);
    let mut stream = stream;
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.is_empty() {
        return;
    }
    let head = line.starts_with("HEAD ");
    let preflight = line.starts_with("OPTIONS ");
    let target = line.split_whitespace().nth(1).unwrap_or("/").to_string();
    let (mut has_header, mut asked) = (false, None);
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = h.split_once(':') {
            let name = name.trim().to_ascii_lowercase();
            if name == HEADER.0 && value.trim() == HEADER.1 {
                has_header = true;
            } else if name == "range" {
                asked = Some(value.trim().to_string());
            }
        }
    }
    // (the web's check asks from the page's origin: CORS, its header allowed by a preflight, the ranges' answers
    // readable)
    if preflight {
        let _ = stream.write_all(
            b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: *\r\n\
              Access-Control-Allow-Methods: GET, HEAD\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    if !has_header {
        seen.refused.fetch_add(1, Ordering::Relaxed);
        let _ = stream.write_all(
            b"HTTP/1.1 403 Forbidden\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    seen.served.fetch_add(1, Ordering::Relaxed);
    if asked.is_some() {
        seen.ranged.fetch_add(1, Ordering::Relaxed);
    }
    // (stage 20) A live stream: in chunks, no length, no ranges (a request with one is counted: the check fails)
    if let Files::Live(mp4) = files {
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\n\
              Access-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        );
        if !head {
            send_live(stream, mp4);
        }
        return;
    }
    let empty = b"HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let (body, kind) = match files {
        Files::One(body) => (std::borrow::Cow::Borrowed(body.as_slice()), "video/x-matroska"),
        Files::Live(_) => return,
        Files::Folder(_) if target == "/__stop" => {
            stop.store(true, Ordering::Relaxed);
            let _ = stream.write_all(empty);
            return;
        }
        Files::Folder(root) => match file_of(root, &target).and_then(|f| std::fs::read(f).ok()) {
            Some(body) => {
                std::thread::sleep(STREAM_DELAY);
                (std::borrow::Cow::Owned(body), content_type(&target))
            }
            None => {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                return;
            }
        },
    };
    let len = body.len() as u64;
    if len == 0 {
        let _ = stream.write_all(empty);
        return;
    }
    let (status, start, end) = match asked.as_deref().and_then(|r| range(r, len)) {
        Some((a, b)) => ("206 Partial Content", a, b),
        None => ("200 OK", 0, len - 1),
    };
    let mut response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\n\
         Access-Control-Expose-Headers: Content-Range, Content-Length\r\nContent-Length: {}\r\n",
        end - start + 1
    );
    if status.starts_with("206") {
        response.push_str(&format!("Content-Range: bytes {start}-{end}/{len}\r\n"));
    }
    response.push_str("Connection: close\r\n\r\n");
    let _ = stream.write_all(response.as_bytes());
    if !head {
        let _ = stream.write_all(&body[start as usize..=end as usize]);
    }
}

/// The server, on a port of its own on 127.0.0.1, until `stop` (its listener closed then: nothing answers); its port.
pub(crate) fn server(files: Files, seen: Arc<Seen>, stop: Arc<AtomicBool>) -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("the HTTP server: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let files = Arc::new(files);
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let (files, seen, stop) = (files.clone(), seen.clone(), stop.clone());
                    std::thread::spawn(move || serve(stream, &files, &seen, &stop));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    });
    Ok(port)
}

/// `command` run by `sh` as the showcase app, its output.
fn run_as(o: &Options, command: &str) -> Result<Vec<u8>, String> {
    adb_output(o, &["shell", "run-as", PACKAGE, "sh", "-c", &quoted(command)], None)
}

/// The check's result in the app's log, if it has one.
fn verdict(log: &str) -> Option<Result<(), String>> {
    if log.contains("kompoz: media check: passed") {
        Some(Ok(()))
    } else if log.contains("kompoz: media check: FAILED") || log.contains("kompoz: a panic in") {
        Some(Err("the check failed".into()))
    } else {
        None
    }
}

pub(super) fn run(workspace: &Path, o: &Options) -> Result<(), String> {
    super::ci::boot(o)?;
    // (a phone's settings — its rotation, its screen kept on, its animations — are its owner's: it is only woken)
    if super::phone::emulator(o) {
        super::ci::prepare(o)?;
    } else {
        adb(o, &["shell", "input", "keyevent", "KEYCODE_WAKEUP"])?;
    }
    let abi =
        String::from_utf8_lossy(&adb_output(o, &["shell", "getprop ro.product.cpu.abi"], None)?).trim().to_string();
    let apk = match &o.apk {
        Some(apk) => apk.clone(),
        None => super::build(workspace, &Options { abis: vec![abi], ..o.clone() })?,
    };
    let fixture = fixture(&workspace.join("target/android-media"))?;
    let own = workspace.join("target/android-media/own");
    own_fixtures(workspace, &own)?;
    let body = std::fs::read(&fixture).map_err(|e| format!("{}: {e}", fixture.display()))?;
    let (seen, stop) = (Arc::new(Seen::default()), Arc::new(AtomicBool::new(false)));
    let port = server(Files::One(body), seen.clone(), stop.clone())?;
    let streams = workspace.join("crates/libs/kompoz-media/tests/media/streams");
    if !streams.join("hls-master.m3u8").is_file() {
        return Err(format!("no stream fixtures in {} (its make.sh makes them)", streams.display()));
    }
    let (stream_seen, stream_stop) = (Arc::new(Seen::default()), Arc::new(AtomicBool::new(false)));
    let stream_port = server(Files::Folder(streams), stream_seen.clone(), stream_stop.clone())?;
    let live = live_fixture(&workspace.join("target/android-media"))?;
    let live = std::fs::read(&live).map_err(|e| format!("{}: {e}", live.display()))?;
    if fragment_starts(&live).len() < 4 {
        return Err("the live fixture has too few fragments".into());
    }
    let (live_seen, live_stop) = (Arc::new(Seen::default()), Arc::new(AtomicBool::new(false)));
    let live_port = server(Files::Live(live), live_seen.clone(), live_stop.clone())?;
    // (the main log buffer large enough for the whole run, nothing of it pruned; the device's own size back after)
    let buffer = log_buffer(o);
    if buffer.is_some() {
        let _ = adb(o, &["logcat", "-b", "main", "-G", "16M"]);
    }
    let result = (|| {
        adb(o, &["reverse", &format!("tcp:{port}"), &format!("tcp:{port}")])?;
        adb(o, &["reverse", &format!("tcp:{stream_port}"), &format!("tcp:{stream_port}")])?;
        adb(o, &["reverse", &format!("tcp:{live_port}"), &format!("tcp:{live_port}")])?;
        adb(o, &["install", "-r", "-t", &apk.to_string_lossy()])?;
        adb(o, &["shell", "am", "force-stop", PACKAGE])?;
        browsers_find(o, &apk)?;
        adb(o, &["push", &fixture.to_string_lossy(), "/data/local/tmp/kompoz-media-fixture.mkv"])?;
        // (stage 17 V9) The advanced-colour fixtures (tests/media/make-advanced.sh's), in the app's files.
        let media = workspace.join("crates/libs/kompoz-media/tests/media");
        for clip in ADVANCED {
            adb(o, &["push", &media.join(clip).to_string_lossy(), &format!("/data/local/tmp/kompoz-{clip}")])?;
            run_as(o, &format!("mkdir -p files/advanced && cp /data/local/tmp/kompoz-{clip} files/advanced/{clip}"))?;
        }
        run_as(o, "echo $PWD/files/advanced/ > files/kompoz-media-advanced")?;
        // (stage 18) KompozR's own decoders' fixtures, in the app's files.
        adb(o, &["push", &own.to_string_lossy(), "/data/local/tmp/kompoz-own"])?;
        run_as(
            o,
            "rm -rf files/own && cp -r /data/local/tmp/kompoz-own files/own && echo $PWD/files/own/ > files/kompoz-media-own",
        )?;
        run_as(
            o,
            &format!(
                "mkdir -p files && cp /data/local/tmp/kompoz-media-fixture.mkv files/ && \
                 echo http://127.0.0.1:{port} > files/kompoz-media-server && \
                 echo http://127.0.0.1:{stream_port} > files/kompoz-media-streams && \
                 echo http://127.0.0.1:{live_port} > files/kompoz-media-live && \
                 echo {engine} > files/kompoz-media-engine && touch files/kompoz-media-check",
                engine = o.engine.as_deref().unwrap_or("")
            ),
        )?;
        // (the emulator's frames go through memory, its driver misreading its decoders' buffers: ExoPlayer's run imports
        // them all the same there, so that the import is checked; its own engine's run checks the colours)
        let import = if o.engine.as_deref() == Some("exoplayer") { "1" } else { "''" };
        adb(o, &["shell", "setprop", "debug.kompoz.hardware_buffers", import])?;
        adb(o, &["logcat", "-c"])?;
        // (the app's log kept from its start: a long run's first lines may leave the device's buffer — so the main
        // buffer is made large for the run, and a copy streamed beside it)
        let kept = std::env::temp_dir().join(format!("kompoz-media-log-{}.txt", std::process::id()));
        let file = std::fs::File::create(&kept).map_err(|e| format!("{}: {e}", kept.display()))?;
        let mut logcat = super::adb_command(o)
            .args(["logcat"])
            .args(LOG_FORMAT)
            .args(["-s", "kompoz:*"])
            .stdout(file)
            .spawn()
            .map_err(|e| format!("adb logcat: {e}"))?;
        adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
        let followed = follow(o);
        let _ = logcat.kill();
        let _ = logcat.wait();
        let streamed = std::fs::read_to_string(&kept).unwrap_or_default();
        let _ = std::fs::remove_file(&kept);
        followed?;
        let mut dump = vec!["logcat", "-d"];
        dump.extend(LOG_FORMAT);
        dump.extend(["-s", "kompoz:*"]);
        let dumped = String::from_utf8_lossy(&adb_output(o, &dump, None).unwrap_or_default()).into_owned();
        let log = merged(&streamed, &dumped);
        for step in own_decoders_as_expected(&log)? {
            println!("media check: {step}");
        }
        // (stage 20) The live stream asked for, never by a range (Media3 asks for none of an unseekable stream)
        let (served, ranged) = (live_seen.served.load(Ordering::Relaxed), live_seen.ranged.load(Ordering::Relaxed));
        if served == 0 || ranged > 0 {
            return Err(format!("the live server served {served} requests, {ranged} of them asking for a range"));
        }
        println!("media check: the live server served {served} requests, none asking for a range");
        resumed_by_play_key(o)
    })();
    let _ = adb(o, &["shell", "setprop", "debug.kompoz.hardware_buffers", "''"]);
    if let Some(size) = &buffer {
        let _ = adb(o, &["logcat", "-b", "main", "-G", size]);
    }
    stop.store(true, Ordering::Relaxed);
    stream_stop.store(true, Ordering::Relaxed);
    live_stop.store(true, Ordering::Relaxed);
    println!(
        "media check: the server served {} requests with the header, refused {} without it; the stream server {} and {}",
        seen.served.load(Ordering::Relaxed),
        seen.refused.load(Ordering::Relaxed),
        stream_seen.served.load(Ordering::Relaxed),
        stream_seen.refused.load(Ordering::Relaxed)
    );
    if let Some(out) = &o.out {
        let _ = std::fs::create_dir_all(out);
        let log = adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default();
        let name = match &o.engine {
            Some(engine) => format!("logcat-media-{engine}.txt"),
            None => "logcat-media.txt".into(),
        };
        let _ = std::fs::write(out.join(name), log);
    }
    let _ = run_as(
        o,
        "rm -f files/kompoz-media-check files/kompoz-media-server files/kompoz-media-streams files/kompoz-media-live \
         files/kompoz-media-fixture.mkv \
         files/kompoz-media-engine files/kompoz-media-advanced files/kompoz-media-own && rm -rf files/advanced files/own",
    );
    let _ = adb(o, &["shell", "rm", "-rf", "/data/local/tmp/kompoz-own"]);
    let _ = adb(o, &["shell", "rm", "-f", "/data/local/tmp/kompoz-media-fixture.mkv"]);
    for clip in ADVANCED {
        let _ = adb(o, &["shell", "rm", "-f", &format!("/data/local/tmp/kompoz-{clip}")]);
    }
    let _ = adb(o, &["reverse", "--remove", &format!("tcp:{port}")]);
    let _ = adb(o, &["reverse", "--remove", &format!("tcp:{stream_port}")]);
    let _ = adb(o, &["reverse", "--remove", &format!("tcp:{live_port}")]);
    let _ = adb(o, &["shell", "am", "force-stop", PACKAGE]);
    result
}

/// What media browsers in other apps find of the installed app: its playback service for each browser action, and
/// Android Auto's description in its manifest (the meta-data naming `@xml/kompoz_automotive_app_desc`, whose
/// `<uses name="media">` says a media app).
fn browsers_find(o: &Options, apk: &Path) -> Result<(), String> {
    for action in BROWSER_ACTIONS {
        let found = adb_output(o, &["shell", "cmd", "package", "query-services", "--components", "-a", action], None)?;
        if !lists(&String::from_utf8_lossy(&found), SERVICE) {
            return Err(format!("no {SERVICE} for {action}: {}", String::from_utf8_lossy(&found)));
        }
    }
    let Some(tools) = super::newest_build_tools(&super::sdk().join("build-tools")) else {
        println!("media check: no Android build tools: Android Auto's description in the manifest not checked");
        return Ok(());
    };
    let dump = |file: &str| -> Result<String, String> {
        let out = Command::new(tools.join("aapt2"))
            .args(["dump", "xmltree", "--file", file])
            .arg(apk)
            .output()
            .map_err(|e| format!("aapt2: {e}"))?;
        if !out.status.success() {
            return Err(format!("aapt2 dump {file}: {}", String::from_utf8_lossy(&out.stderr)));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let manifest = dump("AndroidManifest.xml")?;
    let description = dump("res/xml/kompoz_automotive_app_desc.xml")?;
    if !manifest.contains("com.google.android.gms.car.application") || !description.contains("\"media\"") {
        return Err(format!("Android Auto's description isn't in the manifest:\n{manifest}\n{description}"));
    }
    println!(
        "media check: browsers find {SERVICE} ({}), Android Auto's description in the manifest",
        BROWSER_ACTIONS.join(", ")
    );
    Ok(())
}

/// The app's process gone (the app sent home, then killed: not force-stopped, which would keep broadcasts from it),
/// a play key pressed: Media3's receiver starts the playback service, whose session plays the item the check played
/// last (the library's playback resumption), until the system's media session service sees it play; paused again.
fn resumed_by_play_key(o: &Options) -> Result<(), String> {
    adb(o, &["shell", "input", "keyevent", "KEYCODE_HOME"])?;
    let alive = || adb_output(o, &["shell", "pidof", PACKAGE], None).is_ok_and(|p| !p.trim_ascii().is_empty());
    let started = Instant::now();
    while alive() {
        if started.elapsed() < Duration::from_secs(10) {
            adb(o, &["shell", "am", "kill", PACKAGE])?;
        } else {
            // `am kill` kills only what the system counts as cached ("Not killing cached processes" otherwise, as
            // seen on CI's emulator after the stream steps): the debuggable app's process killed as itself, as the
            // system kills one for memory (not force-stopped: its broadcasts still come).
            let pid = adb_output(o, &["shell", "pidof", PACKAGE], None).unwrap_or_default();
            let pid = String::from_utf8_lossy(&pid).trim().to_string();
            if !pid.is_empty() {
                let _ = run_as(o, &format!("kill -9 {pid}"));
            }
        }
        if started.elapsed() > Duration::from_secs(20) {
            return Err("the app's process didn't go".into());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    adb(o, &["shell", "input", "keyevent", "KEYCODE_MEDIA_PLAY"])?;
    let started = Instant::now();
    loop {
        let dump = String::from_utf8_lossy(&adb_output(o, &["shell", "dumpsys", "media_session"], None)?).into_owned();
        if let Some(what) = playing(&dump, PACKAGE) {
            println!("media check: a play key with the app's process gone resumed playback: {what}");
            let _ = adb(o, &["shell", "input", "keyevent", "KEYCODE_MEDIA_PAUSE"]);
            return if what.contains("Ezgi") {
                Ok(())
            } else {
                Err(format!("resumed {what}, not the item played last"))
            };
        }
        if started.elapsed() > Duration::from_secs(30) {
            return Err(format!("the play key resumed nothing; the media sessions:\n{dump}"));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// `dumpsys media_session`'s session of `package`, if one plays or has played (its position moved: the showcase's
/// tune is 3 s, over between two looks): its metadata's description. (The app's process was gone before the key:
/// a session of it now is one the key made.)
fn playing(dump: &str, package: &str) -> Option<String> {
    // (the sessions' stack, after the media button receiver's and session's lines, which name the package too)
    let header = format!(" {package}/");
    let mut lines =
        dump.lines().skip_while(|l| !l.trim_start().starts_with("Sessions Stack")).skip_while(|l| !l.contains(&header));
    let first = lines.next()?;
    let indent = first.len() - first.trim_start().len();
    let block: Vec<&str> =
        lines.take_while(|l| l.trim().is_empty() || l.len() - l.trim_start().len() > indent).collect();
    let plays = block.iter().any(|l| {
        let Some(state) = l.trim().strip_prefix("state=PlaybackState {state=") else { return false };
        let position = state.split_once("position=").and_then(|(_, p)| p.split(',').next()?.parse::<i64>().ok());
        state.starts_with("PLAYING(3)") || state.starts_with("3,") || position.is_some_and(|p| p > 0)
    });
    let description = block.iter().find_map(|l| l.trim().split_once("description=").map(|(_, d)| d.to_string()));
    plays.then(|| description.unwrap_or_default())
}

/// Whether `query-services --components`'s output lists `component`.
fn lists(output: &str, component: &str) -> bool {
    output.lines().any(|l| l.trim() == component)
}

/// How long the check may go without a step's line before it is called stalled (a step's own wait is five minutes at
/// most: the session's player's start on a busy emulator).
const STALL: Duration = Duration::from_secs(300);

/// The app's log followed to the check's verdict (or the app's end without one, or the timeout): [`STALL`] without a
/// step's line in it, or the task's timeout in all (the check grew with stage 18's own decoders' steps: about two
/// minutes more on an emulator, the whole run over five minutes on a busy one).
fn follow(o: &Options) -> Result<(), String> {
    let started = Instant::now();
    let (mut steps, mut stepped) = (0, Instant::now());
    loop {
        let log = String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-s", "kompoz:*"], None)?).into_owned();
        let now = log.matches("kompoz: media check: ").count();
        if now != steps {
            (steps, stepped) = (now, Instant::now());
        }
        if let Some(result) = verdict(&log) {
            for line in log.lines().filter(|l| l.contains("media check") || l.contains("media player")) {
                println!("{line}");
            }
            return result.map_err(|e| format!("{e}; its log:\n{log}"));
        }
        let alive = adb_output(o, &["shell", "pidof", PACKAGE], None).is_ok_and(|p| !p.trim_ascii().is_empty());
        if !alive && started.elapsed() > Duration::from_secs(5) {
            let all = adb_output(o, &["logcat", "-d", "-v", "threadtime", "-s", "AndroidRuntime:E", "kompoz:*"], None)
                .unwrap_or_default();
            return Err(format!("the app ended without a verdict; its log:\n{}", String::from_utf8_lossy(&all)));
        }
        if stepped.elapsed() > STALL {
            return Err(format!("no step in {STALL:?}, no verdict; its log:\n{log}"));
        }
        if started.elapsed() > o.timeout {
            return Err(format!("no verdict in {:?}; its log:\n{log}", o.timeout));
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_playing_session_is_read_from_dumpsys() {
        let dump = "  Last MediaButtonReceiver: MBR {componentName=ComponentInfo{dev.kompozr.showcase/x.Receiver}}\n  \
                    Media button session is dev.kompozr.showcase/androidx.media3.session.id.kompoz-media (userId=0)\n\
                    Sessions Stack - have 2 sessions:\n  \
                    kompoz-media dev.kompozr.showcase/androidx.media3.session.id.kompoz-media (userId=0)\n    \
                    package=dev.kompozr.showcase\n    active=true\n    \
                    state=PlaybackState {state=PLAYING(3), position=12, buffered position=0, speed=1.0}\n    \
                    metadata: size=6, description=Ezgi, KompozR, null\n  \
                    other com.example/x (userId=0)\n    state=PlaybackState {state=PLAYING(3), position=0}\n";
        assert_eq!(playing(dump, PACKAGE).as_deref(), Some("Ezgi, KompozR, null"));
        // (over: stopped where it ended)
        let ended = dump.replacen("state=PLAYING(3), position=12", "state=STOPPED(1), position=3022", 1);
        assert_eq!(playing(&ended, PACKAGE).as_deref(), Some("Ezgi, KompozR, null"));
        let not_yet = dump.replacen("state=PLAYING(3), position=12", "state=BUFFERING(6), position=0", 1);
        assert_eq!(playing(&not_yet, PACKAGE), None);
        assert_eq!(playing("Sessions Stack - have 0 sessions:\n", PACKAGE), None);
    }

    #[test]
    fn the_service_is_found_by_its_component() {
        let output =
            "dev.kompozr.other/.Player\ndev.kompozr.showcase/dev.kompozr.media.session.media3.KompozPlaybackService\n";
        assert!(lists(output, SERVICE));
        assert!(!lists("No services found\n", SERVICE));
        assert!(!lists("dev.kompozr.showcase/dev.kompozr.media.session.media3.KompozPlaybackServiceX\n", SERVICE));
    }

    #[test]
    fn the_own_decoders_steps_are_held_to_what_they_expect() {
        let log = "I/kompoz: media check: own #1: a.webm PREFER: expect KompozR's\n\
                   I/kompoz: media player: KompozR's video/x-vnd.on2.vp9 decoder (ExoPlayer)\n\
                   I/kompoz: media check: frame 0\n\
                   I/kompoz: media check: own #2: a.webm ON: expect the device's\n\
                   I/kompoz: media check: own #3: b.mkv ON: expect either\n\
                   I/kompoz: media player: KompozR's video/av01 decoder (MediaCodec engine)\n\
                   I/kompoz: media check: own: done\n\
                   I/kompoz: media player: KompozR's audio/opus decoder (ExoPlayer)\n";
        let said = own_decoders_as_expected(log).unwrap();
        assert_eq!(said.len(), 3);
        assert!(said[0].starts_with("a.webm PREFER: KompozR's (video/x-vnd.on2.vp9"));
        let wrong = log.replace("a.webm ON: expect the device's", "a.webm ON: expect KompozR's");
        assert!(own_decoders_as_expected(&wrong).is_err());
        let wrong = log.replace("b.mkv ON: expect either", "b.mkv ON: expect the device's");
        assert!(own_decoders_as_expected(&wrong).is_err());
        assert!(own_decoders_as_expected("I/kompoz: media check: passed\n").is_err());
        // (a step's line lost: said as such, not its decoders given to the step before — run 51160047367's flake)
        let lost = log.replace("I/kompoz: media check: own #2: a.webm ON: expect the device's\n", "");
        assert!(
            own_decoders_as_expected(&lost).unwrap_err().contains("lost the line of KompozR's own decoders' step 2")
        );
    }

    #[test]
    fn the_two_copies_of_the_log_make_one_in_time_order() {
        // (run 51160047367: the streamed copy without the step's line, which the dump has)
        let step = "1766439470.724000  3567  3567 I kompoz  : kompoz: media check: own #23: sw-vp9-p2.webm PREFER: \
                    expect KompozR's";
        let decoder = "1766439470.781000  3567  4371 I kompoz  : kompoz: media player: KompozR's video/x-vnd.on2.vp9 \
                       decoder (ExoPlayer)";
        let before = "1766439470.187000  3567  3567 I kompoz  : kompoz: media check: own #22: sw-av1.mkv OFF: expect \
                      the device's";
        let streamed = format!("--------- beginning of main\n{before}\n{decoder}\n");
        let dumped = format!("{before}\n{step}\n{decoder}\n");
        assert_eq!(merged(&streamed, &dumped), format!("{before}\n{step}\n{decoder}\n"));
        // (and the other way round: the dump's oldest lines pruned, the stream has them)
        assert_eq!(merged(&dumped, &format!("{decoder}\n")), format!("{before}\n{step}\n{decoder}\n"));
        assert_eq!(micros("  1766439470.5  1  2 I kompoz: x"), Some(1_766_439_470_500_000));
        assert_eq!(micros("--------- beginning of main"), None);
    }

    #[test]
    fn the_log_buffers_size_is_read() {
        assert_eq!(
            buffer_size("main: ring buffer is 256 KiB (85 KiB consumed, 85 KiB readable), max entry is 5120 B"),
            Some("256K".into())
        );
        assert_eq!(buffer_size("main: ring buffer is 2Mb (1Mb consumed), max entry is 5120b"), Some("2M".into()));
        assert_eq!(buffer_size("main: ring buffer is 262144 B (…)"), Some("256K".into()));
        assert_eq!(buffer_size("logcat: unknown"), None);
    }

    #[test]
    fn the_checks_log_says_how_it_went() {
        assert_eq!(verdict("I kompoz: media check: ready: 4010 ms\n"), None);
        assert_eq!(verdict("I kompoz: media check: passed\n"), Some(Ok(())));
        assert!(verdict("E kompoz: media check: FAILED: no frame\n").is_some_and(|r| r.is_err()));
    }

    #[test]
    fn a_folders_files_are_found_by_their_paths() {
        let root = Path::new("/s");
        assert_eq!(file_of(root, "/hls-master.m3u8"), Some(root.join("hls-master.m3u8")));
        assert_eq!(
            file_of(root, "/smooth.ism/QualityLevels%28250000%29/Fragments(video=0)?x=1"),
            Some(root.join("smooth.ism/QualityLevels(250000)/Fragments(video=0)"))
        );
        assert_eq!(file_of(root, "/~dash/v120-0.m4s"), Some(root.join("v120-0.m4s")));
        assert_eq!(file_of(root, "/../outside"), None);
        assert_eq!(file_of(root, "/a//b"), None);
        assert_eq!(file_of(root, "/"), None);
        assert_eq!(content_type("/smooth.ism/Manifest"), "text/xml");
        assert_eq!(content_type("/dash.mpd"), "application/dash+xml");
    }

    #[test]
    fn the_stream_server_serves_its_folder_until_asked_to_stop() {
        let dir = std::env::temp_dir().join(format!("kompoz-media-streams-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("smooth.ism")).unwrap();
        std::fs::write(dir.join("smooth.ism/Manifest"), b"<SmoothStreamingMedia/>").unwrap();
        let (seen, stop) = (Arc::new(Seen::default()), Arc::new(AtomicBool::new(false)));
        let port = server(Files::Folder(dir.clone()), seen.clone(), stop.clone()).unwrap();
        let get = |path: &str| {
            let mut s = TcpStream::connect(("127.0.0.1", port))?;
            write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\nX-Kompoz-Check: v2\r\n\r\n")?;
            let mut out = Vec::new();
            s.read_to_end(&mut out)?;
            Ok::<_, std::io::Error>(out)
        };
        let manifest = get("/smooth.ism/Manifest").unwrap();
        assert!(manifest.starts_with(b"HTTP/1.1 200") && manifest.ends_with(b"<SmoothStreamingMedia/>"));
        assert!(get("/missing.mpd").unwrap().starts_with(b"HTTP/1.1 404"));
        assert!(get("/__stop").unwrap().starts_with(b"HTTP/1.1 200"));
        std::thread::sleep(Duration::from_millis(200));
        assert!(get("/smooth.ism/Manifest").is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ranges_are_served_as_asked() {
        assert_eq!(range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(range("bytes=90-200", 100), Some((90, 99)));
        assert_eq!(range("bytes=100-", 100), None);
        assert_eq!(range("items=0-1", 100), None);
    }

    #[test]
    fn the_server_refuses_a_request_without_the_header() {
        let (seen, stop) = (Arc::new(Seen::default()), Arc::new(AtomicBool::new(false)));
        let port = server(Files::One((0u8..100).collect()), seen.clone(), stop.clone()).unwrap();
        let get = |extra: &str| {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(s, "GET /clip.mkv HTTP/1.1\r\nHost: x\r\n{extra}\r\n").unwrap();
            let mut out = Vec::new();
            s.read_to_end(&mut out).unwrap();
            out
        };
        let refused = get("");
        assert!(refused.starts_with(b"HTTP/1.1 403"));
        let part = get("X-Kompoz-Check: v2\r\nRange: bytes=10-12\r\n");
        assert!(part.starts_with(b"HTTP/1.1 206"));
        assert!(part.ends_with(&[10, 11, 12]));
        stop.store(true, Ordering::Relaxed);
        assert_eq!((seen.served.load(Ordering::Relaxed), seen.refused.load(Ordering::Relaxed)), (1, 1));
    }

    /// (stage 20) The live server: its fixture in chunks, a fragment at a time [`LIVE_FRAGMENT`] apart, no length, no
    /// ranges; a request asking for one counted.
    #[test]
    fn the_live_server_sends_its_fragments_in_chunks_as_their_time_comes() {
        let boxed = |kind: &[u8; 4], body: &[u8]| {
            let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
            b.extend_from_slice(kind);
            b.extend_from_slice(body);
            b
        };
        let mut mp4 = [boxed(b"ftyp", b"isom"), boxed(b"moov", &[1; 20])].concat();
        for i in 0..3u8 {
            mp4.extend(boxed(b"moof", &[i; 12]));
            mp4.extend(boxed(b"mdat", &[i; 30]));
        }
        assert_eq!(fragment_starts(&mp4), vec![40, 98, 156]);
        let (seen, stop) = (Arc::new(Seen::default()), Arc::new(AtomicBool::new(false)));
        let port = server(Files::Live(mp4.clone()), seen.clone(), stop.clone()).unwrap();
        let get = |extra: &str| {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(s, "GET /live.mp4?start_ms=0 HTTP/1.1\r\nHost: x\r\nX-Kompoz-Check: v2\r\n{extra}\r\n").unwrap();
            let started = Instant::now();
            let mut out = Vec::new();
            s.read_to_end(&mut out).unwrap();
            (out, started.elapsed())
        };
        let (out, took) = get("");
        assert!(took >= LIVE_FRAGMENT * 2, "sent in {took:?}");
        let end = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&out[..end]).to_ascii_lowercase();
        assert!(head.starts_with("http/1.1 200") && head.contains("transfer-encoding: chunked"), "{head}");
        assert!(!head.contains("content-length") && !head.contains("accept-ranges"), "{head}");
        // (the chunks: the header with the first fragment, then one a fragment)
        let (mut decoded, mut sizes, mut i) = (Vec::new(), Vec::new(), end + 4);
        loop {
            let line = out[i..].windows(2).position(|w| w == b"\r\n").unwrap();
            let size = usize::from_str_radix(std::str::from_utf8(&out[i..i + line]).unwrap(), 16).unwrap();
            i += line + 2;
            if size == 0 {
                break;
            }
            decoded.extend_from_slice(&out[i..i + size]);
            sizes.push(size);
            i += size + 2;
        }
        assert_eq!(decoded, mp4);
        assert_eq!(sizes, vec![98, 58, 58]);
        let _ = get("Range: bytes=10-\r\n");
        stop.store(true, Ordering::Relaxed);
        assert_eq!((seen.served.load(Ordering::Relaxed), seen.ranged.load(Ordering::Relaxed)), (2, 1));
    }
}
