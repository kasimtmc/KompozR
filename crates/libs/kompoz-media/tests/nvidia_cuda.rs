//! (stage 20) NVIDIA's decoders' frames on the GPU without a copy through the CPU: GStreamer's NVIDIA decoders
//! (`nvh264dec`, `nvh265dec`) give their frames in CUDA's memory to a renderer on the NVIDIA GPU (Vulkan, made here on
//! the discrete GPU), which has CUDA copy them into images of its own inside the GPU. Checked: the frames come so
//! (`VideoBuffer::Cuda`), each drawn is copied once by CUDA (never read back), the picture drawn is the frame's (the
//! same as its planes read back and converted on the CPU), at 8 bits (NV12: `tests/media/clip.mp4`) and 10 (P010: a
//! clip made here with `nvh265enc`), and a playing video's frames go through the renderer's few image sets in turn.
//!
//! `KOMPOZ_CUDA_MEASURE=<video>` (`KOMPOZ_CUDA_MEASURE_SECONDS`, 10 by default) plays a video instead, drawing each
//! frame as a window would, and says the process's CPU time and what the frames were: run once with `KOMPOZ_NO_CUDA=1`
//! (the frames in memory, as before) and once without, to compare.
//!
//! Skipped (saying why) without GStreamer, an NVIDIA GPU with its Vulkan driver exporting to CUDA, CUDA, or
//! GStreamer's NVIDIA decoders; `KOMPOZ_CUDA_REQUIRED=1` makes that a failure. One thread, in sequence.

// (stage 20) KompozR's own decoders, as an app that added them links them.
kompoz_media_codec::link_codecs!(
    kompoz_media_codec_av1,
    kompoz_media_codec_vpx,
    kompoz_media_codec_theora,
    kompoz_media_codec_opus,
    kompoz_media_codec_vorbis,
    kompoz_media_codec_flac,
    kompoz_media_codec_mp3,
    kompoz_media_codec_alac,
    kompoz_media_codec_wavpack,
    kompoz_media_codec_ape,
    kompoz_media_codec_dsd,
);

#[cfg(target_os = "linux")]
#[path = "media_common/mod.rs"]
mod common;

#[cfg(target_os = "linux")]
mod linux {
    use super::common::{PAUSE, PLAY, Player, gpu_draw, gpu_picture_of, next_gpu_frame};
    use kompoz_media::linux::player::{GstEngine, cuda_frames_copied};
    use kompoz_media_engine::engine::PlaybackEngine;
    use kompoz_media_engine::*;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    pub fn engine() -> Rc<dyn PlaybackEngine> {
        Rc::new(GstEngine::new(false, Some("fakeaudiosink")))
    }

    /// Whether GStreamer has the element `name`.
    pub fn has_element(name: &str) -> bool {
        std::process::Command::new("gst-inspect-1.0").args(["--exists", name]).status().is_ok_and(|s| s.success())
    }

    /// A 10-bit HEVC clip (1 s of SMPTE bars, 320 × 240) made with NVIDIA's encoder into the test's temporary
    /// directory, once; none where it can't be made.
    pub fn p010_clip() -> Option<PathBuf> {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-cuda-fixtures");
        std::fs::create_dir_all(&dir).ok()?;
        let clip = dir.join("p010.mp4");
        if clip.is_file() {
            return Some(clip);
        }
        let pipeline = format!(
            "videotestsrc num-buffers=30 pattern=smpte ! video/x-raw,format=P010_10LE,width=320,height=240,\
             framerate=30/1 ! nvh265enc ! h265parse ! mp4mux ! filesink location={}",
            clip.display()
        );
        let made = std::process::Command::new("gst-launch-1.0")
            .args(["-q", "-e"])
            .args(pipeline.split(' '))
            .status()
            .is_ok_and(|s| s.success());
        if !made {
            let _ = std::fs::remove_file(&clip);
        }
        made.then_some(clip)
    }

    /// How far the GPU's picture of `frame` (copied by CUDA into the renderer's images) is from its planes read back
    /// and converted on the CPU: the largest difference of a channel, and how many pixels differ by more than 1.
    fn drawn_against_read_back(frame: &Arc<GpuVideoFrame>) -> (i32, usize) {
        let (w, h, gpu) = gpu_picture_of(frame).expect("the frame drawn");
        let (cw, ch, cpu) = kompoz_video::cpu::to_rgba(frame, Default::default()).expect("the frame read back");
        assert_eq!((w, h), (cw, ch));
        let mut worst = 0;
        let mut off = 0;
        for (g, c) in gpu.chunks(4).zip(cpu.chunks(4)) {
            let d = (0..3).map(|i| (g[i] as i32 - c[i] as i32).abs()).max().unwrap_or(0);
            worst = worst.max(d);
            off += (d > 1) as usize;
        }
        (worst, off)
    }

    /// A paused video's first frame comes in CUDA's memory, is copied by CUDA once however often it is drawn, and
    /// shows what it holds.
    pub fn a_frame_is_copied_inside_the_gpu(file: &Path, format: VideoPixelFormat) {
        let t = Player::new(engine());
        t.open(&file.display().to_string(), PAUSE);
        assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
        assert_eq!(t.player.error(), None);
        let output = t.player.video_output().expect("a video output");
        let frame = next_gpu_frame(&t, &output, Duration::from_secs(10), |_| true).expect("a frame");
        println!("  {}: {frame:?}", file.display());
        assert!(matches!(frame.buffer, VideoBuffer::Cuda { .. }), "in CUDA's memory: {frame:?}");
        assert_eq!(frame.format, format);
        let before = cuda_frames_copied();
        let (worst, off) = drawn_against_read_back(&frame);
        println!("  drawn against read back: {worst} at most, {off} pixels off by more than 1");
        assert_eq!(cuda_frames_copied(), before + 1, "copied by CUDA once (not read back)");
        assert!(worst <= 2 && off * 1000 <= (frame.width * frame.height) as usize, "the picture is the frame's");
        // (drawn again — a paused video's frame each time the window draws —: from the images it is in)
        let (worst, _) = drawn_against_read_back(&frame);
        assert!(worst <= 2);
        assert_eq!(cuda_frames_copied(), before + 1, "drawn again without another copy");
    }

    /// A playing video's frames each copied once, through the renderer's image sets in turn (more frames than sets),
    /// each picture its frame's.
    pub fn a_playing_videos_frames_go_through_the_image_sets(file: &Path) {
        let t = Player::new(engine());
        t.open(&file.display().to_string(), PLAY);
        assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
        let output = t.player.video_output().expect("a video output");
        let before = cuda_frames_copied();
        let mut drawn = 0;
        let end = Instant::now() + Duration::from_secs(10);
        while drawn < 40 && Instant::now() < end {
            let Some(frame) = next_gpu_frame(&t, &output, Duration::from_secs(2), |_| true) else { break };
            assert!(matches!(frame.buffer, VideoBuffer::Cuda { .. }), "{frame:?}");
            if drawn % 8 == 0 {
                let (worst, _) = drawn_against_read_back(&frame);
                assert!(worst <= 2, "frame {drawn}: {worst} off");
            } else {
                gpu_draw(&frame, false).expect("drawn");
            }
            drawn += 1;
        }
        println!("  {drawn} frames drawn, {} copied", cuda_frames_copied() - before);
        assert!(drawn >= 20, "frames came: {drawn}");
        assert_eq!(cuda_frames_copied() - before, drawn as u64, "each copied once");
    }

    /// The process's CPU time (user and system), in seconds.
    fn cpu_time() -> f64 {
        #[repr(C)]
        struct Rusage {
            utime: [i64; 2],
            stime: [i64; 2],
            rest: [i64; 14],
        }
        unsafe extern "C" {
            fn getrusage(who: i32, usage: *mut Rusage) -> i32;
        }
        let mut u = Rusage { utime: [0; 2], stime: [0; 2], rest: [0; 14] };
        // SAFETY: getrusage(RUSAGE_SELF) writes the struct (struct rusage's layout on 64-bit Linux).
        unsafe { getrusage(0, &mut u) };
        let t = |v: [i64; 2]| v[0] as f64 + v[1] as f64 / 1e6;
        t(u.utime) + t(u.stime)
    }

    /// `KOMPOZ_CUDA_MEASURE`: a video played for a while, each frame drawn (not read back), the CPU time said.
    pub fn measure(file: &Path, seconds: u64) {
        let t = Player::new(engine());
        t.open(&file.display().to_string(), PLAY);
        assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
        let output = t.player.video_output().expect("a video output");
        // (the first frame, and the decoder's start, before measuring)
        let first = next_gpu_frame(&t, &output, Duration::from_secs(10), |_| true).expect("a frame");
        gpu_draw(&first, false);
        let copied = cuda_frames_copied();
        let (cpu, start) = (cpu_time(), Instant::now());
        let mut drawn = 0u64;
        while start.elapsed() < Duration::from_secs(seconds) {
            if let Some(frame) = next_gpu_frame(&t, &output, Duration::from_millis(500), |_| true) {
                gpu_draw(&frame, false);
                drawn += 1;
            }
        }
        let (cpu, wall) = (cpu_time() - cpu, start.elapsed().as_secs_f64());
        println!(
            "measured {}: {first:?}; {drawn} frames drawn in {wall:.1} s ({:.1}/s), {} copied by CUDA; CPU {cpu:.2} s \
             = {:.1} % of a core",
            file.display(),
            drawn as f64 / wall,
            cuda_frames_copied() - copied,
            cpu / wall * 100.0
        );
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    {
        use linux::*;
        kompoz_runtime::set_ui_thread();
        let required = std::env::var("KOMPOZ_CUDA_REQUIRED").is_ok_and(|v| v == "1");
        let skip = |why: &str| {
            if required {
                eprintln!("NVIDIA's CUDA frames are required (KOMPOZ_CUDA_REQUIRED=1): {why}");
                std::process::exit(1);
            }
            println!("skipped: {why}");
        };
        if !kompoz_media::linux::player::gstreamer_available() {
            return skip("no GStreamer with playbin3");
        }
        // (the renderer on the discrete GPU: the NVIDIA one where there is one)
        kompoz_gpu::device::set_gpu_priority(kompoz_gpu::device::GpuPriority::Discrete);
        if !common::start_gpu() {
            return skip("no GPU");
        }
        // (measured on whatever GPU draws: `KOMPOZ_GPU_DEVICE=Intel` measures a hybrid laptop's default)
        if let Ok(file) = std::env::var("KOMPOZ_CUDA_MEASURE") {
            let seconds = std::env::var("KOMPOZ_CUDA_MEASURE_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
            return measure(std::path::Path::new(&file), seconds);
        }
        if kompoz_video::video_imports().cuda_device_uuid.is_none() {
            return skip("no NVIDIA GPU whose Vulkan driver exports images to CUDA");
        }
        if !has_element("nvh264dec") {
            return skip("GStreamer has no NVIDIA decoders (gst-plugins-bad's nvcodec, with CUDA)");
        }
        let clip = common::fixtures().join("clip.mp4");
        let tests: Vec<(&str, Box<dyn Fn()>)> = vec![
            (
                "an_nv12_frame_is_copied_inside_the_gpu",
                Box::new({
                    let clip = clip.clone();
                    move || a_frame_is_copied_inside_the_gpu(&clip, kompoz_media_engine::VideoPixelFormat::Nv12)
                }),
            ),
            (
                "a_p010_frame_is_copied_inside_the_gpu",
                Box::new(|| match p010_clip() {
                    Some(p010) => a_frame_is_copied_inside_the_gpu(&p010, kompoz_media_engine::VideoPixelFormat::P010),
                    None => println!("  (no 10-bit HEVC clip: nvh265enc couldn't make one)"),
                }),
            ),
            (
                "a_playing_videos_frames_go_through_the_image_sets",
                Box::new(move || a_playing_videos_frames_go_through_the_image_sets(&clip)),
            ),
        ];
        common::run(tests);
    }
}
