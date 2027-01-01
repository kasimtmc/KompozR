# Software video decoders: VP8 and VP9

Where a platform has no decoder of its own for a video's format, a player needs one in the app. KompozR has its own, written in Rust from the formats' specifications: `kompoz-vpx` decodes VP8 (RFC 6386) and VP9 (the VP9 Bitstream & Decoding Process Specification). No C code and no other decoder's source are in it; it builds with `cargo` alone on every platform KompozR runs on, the web included.

## What they decode

- **VP8**: every feature of the format: key and inter frames, golden and alt-ref references with sign bias, segmentation, token partitions, the normal and simple loop filters, all four versions. VP8's alpha (WebM's `BlockAdditional`) is a second VP8 stream: decode it with a second decoder.
- **VP9**: profiles 0 to 3: 8, 10 and 12 bits; 4:2:0, 4:2:2, 4:4:0 and 4:4:4 (and sRGB, stored as G, B, R planes); every intra and inter mode, compound prediction, references of another size (scaled prediction), segmentation, the loop filter, lossless frames, tiles, superframes (hidden alt-ref frames), `show_existing_frame`, intra-only frames, size and format changes.

Both are bit-exact with libvpx, the formats' reference decoder: the tests encode streams with libvpx's encoder (through ffmpeg and `vpxenc`, with many settings) and check every decoded frame's MD5 against libvpx's own decode. Small streams with their MD5s are kept in the repository, so part of the check runs without ffmpeg.

## Using them

```rust
let mut decoder = kompoz_vpx::Vp9Decoder::new(); // or Vp8Decoder::new()
for packet in packets {
    // One container packet (a superframe is one packet) in, at most one frame to show out.
    if let Some(frame) = decoder.decode(&packet)? {
        // frame.data: the three planes' bytes in one shared buffer; frame.planes[i]: offset, stride, size.
    }
}
// At the end of the stream: the frames a frame-parallel VP9 decoder still holds.
while let Some(frame) = decoder.flush() { /* as above */ }
decoder.reset(); // after a seek: the next frame must be a key frame
```

VP9's `new()` decodes frame-parallel (below) when the machine has two threads or more, and so gives each frame a packet or two late. A player that pairs frames with presentation times passes each packet's time as its tag, `decode_tagged(&packet, pts)` and `flush_tagged()`, and gets each frame back with the time of the packet that showed it.

A `Frame` is planar Y'CbCr, top row first: 8-bit samples one byte each, 10- and 12-bit ones two (little-endian, the value in the low bits). Its planes are what a GPU video frame takes as they are, with no colour conversion on the CPU. It also says the bit depth, the subsampling, the colour space (with its ITU-T H.273 code points), whether the range is full, the size VP9 asks the picture be shown at, and whether it is a key frame. Cloning a frame is cheap (the buffer is shared); the decoder reuses a buffer once no frame holds it. An empty packet (a frame the encoder dropped) gives the last frame again, marked `repeated`.

Both decoders use threads (`Vp9Decoder::with_threads(n)` and `Vp8Decoder::with_threads(n)` set how many, 1 keeps all on the caller's thread; `new()` chooses, up to 8). A decoder keeps its threads from frame to frame: started anew for every frame, threads began on a phone's slow cores and were slower together than one thread. `new()` and the player take as many threads as the machine has fast cores (`kompoz_cpus::fast_cores()`: a phone's or a hybrid CPU's slow cores left out), VP8 at most 4. On a phone with six fast cores of eight (1080p): VP8 with one token partition decoded at 135 frames a second on 4 threads, 47-60 on 6 and 32-37 on 8 (a frame's threads wait for each other, and past four the rows' hand-offs cost more than they bring), with eight partitions at 94-98, 96-115 and 88-93; VP9 frame-parallel (`Vp9Decoder::new()`) at 116, 156-158 and 146-155; AV1 at 234, 290-296 and 279-281 (SVT-AV1's stream: 184-190, 228-236 and 151-153). VP9 decodes a frame's tile columns on separate threads, superblock row by row; with more threads than tile columns (libvpx's row multithreading), each tile column's thread only parses its blocks and every thread reconstructs superblock rows as they get parsed, several rows at once. VP8 decodes on the caller's thread, or, when the stream has several token partitions and there are four threads or more, half the threads decode macroblock rows at once (one a partition at most), as libvpx does. `Vp9Decoder::with_frame_parallel(n)` also overlaps frames, as libvpx's frame workers do: the decoder keeps `n - 1` threads, the caller's thread parses each frame and hands it to them, and they reconstruct and filter its superblock rows while the frames before it are still being reconstructed. Each prediction waits until the rows of its reference it reads are final (filtered, the row below too). A frame still decoded keeps its samples in superblock rows, each tile column's share its own buffer. The thread working on a share owns it; once the row is final it is published read-only for the frames predicting from it, and copied into the frame's buffer. A thread waiting for a reference's rows meanwhile does the older frames' work, so no thread waits for work nobody does. It decodes two frames at once (three from six threads), so it holds one frame back (two from six threads): `decode` returns a frame an earlier packet showed, `flush` gives the rest at the end of the stream, and `reset` stops what is being decoded. `Vp9Decoder::with_threads_auto(n)`, which `new()` uses, decodes this way from two threads, the faster way in what was measured (below). `with_threads(n)` keeps the plain decoding, a frame in, its picture out, and `is_frame_parallel()` says which way a decoder works. Both hand each decoded row to the loop filter, which runs on the other threads at the same time as a wavefront of rows (each row at most at the block behind the one the row above has finished, as libvpx's threads do), so the frame's filtering overlaps its decoding. Every thread count gives the same, bit-exact frames. The loop filters work a whole edge of a superblock (macroblock) at once, every sample with its own filter, as libvpx's SIMD filters do. The hot loops are written so the compiler vectorizes them; on x86-64 a copy built for AVX2 runs where the CPU has it, AArch64 uses NEON, and on the web WebAssembly's SIMD is used when the app is built with `-C target-feature=+simd128`.

Speed in frames a second on 1, 2, 4 and 8 threads (VP9 frame-parallel from 2 threads, as `new()` decodes; plain `with_threads` in brackets). On a desktop x86-64 (16 threads, AVX2) while the machine was busy with other work: 1080p VP9 with 4 tile columns 60, 94, 151, 206 (plain 93, 147, 158); with one tile column 74, 118, 165, 170 (plain 116, 149, 148); 4K with 4 tile columns 20, 30, 43, 61 (plain 30, 40, 60), with one 19, 27, 37, 57 (plain 30, 38, 54); 1080p VP8 with one token partition 152, 161, 212, 203, with eight 104, 131, 167, 217. On a phone (Snapdragon 8 Gen 3, 8 cores, its fastest core capped at 2.25 to 2.75 GHz by the phone's power and thermal limits): 1080p VP9 with 4 tile columns 47, 56, 111, 147 (plain 25, 41, 34); with one tile column 57, 66, 105, 123 (plain 27, 30, 36); 4K with 4 tile columns 16, 23, 38, 50 (plain 16, 24, 18), with one 10, 18, 34, 46 (plain 13, 13, 14). The phone's plain numbers were measured with threads started for every frame, slower than one thread because such a thread begins on a slow core (VP8 with eight partitions likewise: 44 fps on one thread, 32, 26, 30 on 2, 4, 8); the decoders keep their threads from frame to frame, as frame-parallel decoding does, and the numbers with kept threads are those of the paragraph above. A platform decoder, where there is one, is still the first choice.

## Showing the frames

A `Frame` becomes a frame for the video renderer without a copy. The codec library `kompoz-media-codec-vpx` describes it (`planar(frame)`: kompoz-video's `PlanarFrame`, `kompoz_video::software`), and `into_video_frame(&hints)` makes that a `GpuVideoFrame` that holds the decoder's buffer until the renderer is done with it, after which the decoder reuses it. `StreamHints` carries what the container says and the bitstream doesn't: VP8 and VP9 give no colour primaries or transfer (WebM's `Colour` element may), no chroma siting and no pixel aspect ratio. The renderer draws every layout the decoders give (4:2:0, 4:2:2, 4:4:0 and 4:4:4 at 8, 10 and 12 bits, and sRGB's G, B, R planes), converting to RGB on the GPU in whatever matrix H.273 names (BT.2020's constant luminance, ICtCp and YCgCo-R included), and showing it in whatever primaries and transfer H.273 names (XYZ, DCI-P3, sRGB's, the log curves, xvYCC's and the rest included). The video player uses them where the platform can't decode a video: below.

```rust
use kompoz_video::software::StreamHints;

if let Some(frame) = decoder.decode(&packet)? {
    // BT.709's primaries, transfer and matrix, as the container says.
    let hints = StreamHints { h273: Some((1, 1, 1)), ..StreamHints::default() };
    if let Some(video) = kompoz_media_codec_vpx::planar(frame).into_video_frame(&hints) {
        bitmap.show_video_frame(std::sync::Arc::new(video));
    }
}
```

## In the video player

Every platform's player uses `kompoz-av1`, `kompoz-vpx` and `kompoz-theora` where its own decoders can't decode a
video, as `ExtensionRendererMode` says (`create_media_playback_state(extension_renderer_mode = …)`, Kotlin's
`extensionRendererMode`; Media3's `EXTENSION_RENDERER_MODE_OFF`, `_ON`, `_PREFER`): `OFF` the platform's decoders
only; `ON` (the default) KompozR's where the platform has no decoder of the video's codec, profile or depth; `PREFER`
KompozR's for every video they decode. `MediaTrack.playable` (Kotlin's `playable`) is true where either decoder
takes the track under the mode.

The player has those of KompozR's decoders the app added: each codec family is a codec library of its own,
`kompoz-media-codec-av1` (AV1), `kompoz-media-codec-vpx` (VP8 and VP9) and `kompoz-media-codec-theora` (Theora) —
and for sound `-opus`, `-vorbis`, `-flac`, `-mp3`, `-alac`, `-wavpack`, `-ape` and `-dsd` —, the umbrella's features `media-codecs-av1`, `media-codecs-vpx`,
`media-codecs-theora` … (`media-codecs` all of them). `media` alone has none: an app builds, waits for and ships only
the decoders it added (AV1's assembly needs nasm to build). A codec library adds its codecs by being linked: it puts
itself into a linked section of the program that the engine reads (kompoz-media-codec's registry), with no hook and
nothing run at start — the web's decoding worker finds them as the page does. The umbrella anchors the ones its
features add; an app on the crates directly anchors those it added once, with
`kompoz_media_codec::link_codecs!(kompoz_media_codec_vpx, kompoz_media_codec_opus)`, and where its program has no
linked section (a static library handed to another linker) registers them with each crate's `register()`. A codec no
library is linked for is not KompozR's: its tracks are `playable` only where the platform decodes them. The threaded
decoding module of a cross-origin isolated page (`decoder-threads.wasm`) is built with the codec libraries the app
links.

How each engine places them:

- **GStreamer (Linux)**: `kompozav1dec`, `kompozvp9dec`, `kompozvp8dec` and `kompoztheoradec`, `GstVideoDecoder`
  subclasses registered in the process as GStreamer loads, ranked above every decoder. Each opens only where its session
  uses it (`PREFER`; `ON` where no other decoder of rank marginal or more takes the codec, `GST_PLUGIN_FEATURE_RANK`
  applied), else decodebin3 takes the next; a pipeline not a player's (a thumbnail's) is `ON`. Their frames go out as
  decoded, their planes wrapped with a video meta and each carrying a meta of KompozR's (registered as
  `GstKompozColorMetaAPI`) with the frame's own layout, colours and dynamic HDR metadata, which the app sink reads: every
  layout (4:4:0 and 12-bit grey as they are, under the nearest format GStreamer names) and every H.273 colour,
  GStreamer's colorimetry or not. Where the element after them doesn't announce that meta (or video metas) in its
  allocation query, the frames are converted to a format GStreamer names. Colours and HDR10's metadata are in their caps
  too. matroskademux drops WebM's BlockAdditional: each VP9 frame's HDR10+ is read beside it from the file by
  KompozR's container index (local files).
- **ExoPlayer (Android)**: `KompozVideoRenderer`, placed as `DefaultRenderersFactory` places extension renderers (`OFF`
  0, `ON` 1, `PREFER` 2) after or before `MediaCodecVideoRenderer`. Its frames go to the session's output, or, with a
  native SurfaceView, to a layer of KompozR's in the view's window (as the MediaCodec engine's). VP9's HDR10+ comes
  with each sample from Media3's Matroska extractor (its supplemental data: WebM's BlockAdditional).
- **MediaCodec (Android)**: the device's decoder counts only if MediaCodecList lists the track's profile (AV1 Main10 for
  10 bits, VP9 profiles 1 to 3); else KompozR's decoder, its frames timed against the sound's clock. Theora, which
  MediaExtractor doesn't read, is demuxed by KompozR, and so is an Ogg's Vorbis or Opus beside it (decoded by
  KompozR's; `OFF` plays none of it: a codec error). ExoPlayer hands such files to this engine, `OFF` too. A Matroska
  or WebM file's picture decoded by KompozR is demuxed by KompozR too: VP9's HDR10+ in WebM's BlockAdditional comes
  with its frames (MediaExtractor gives none on some devices). Elsewhere a key-frame seek lands on the last key frame
  before the target as the bitstream marks it (MediaExtractor lands on the cue point). With a native SurfaceView the frames go to a child surface of its
  window (`ASurfaceControl`): 4:2:0 as decoded where Android's data spaces name the colours (HDR10's static metadata
  beside it), else — and when a colour transform, a look or a scene's dynamic HDR needs it — drawn by KompozR's renderer
  on the GPU into the layer's buffer (sRGB; scRGB or, from Android 14, extended range tone mapped to the display's
  headroom), its buffers pooled.
- **Media Foundation (Windows)**: a decoder transform of KompozR's registered in the process (`MFTRegisterLocal`) for
  the codecs Windows has none of (`ON`) or for all three (`PREFER`, ahead of Windows') while any engine wants it. The
  mode is each player's: the session's media engine extension makes its media sources and tags their media types with
  the session, and the transform refuses a type whose session's mode doesn't use it (the topology takes the next
  decoder). Each decoded frame is handed to its session by its time and shown as decoded: KompozR's colours, layouts and
  dynamic HDR metadata, not the media engine's RGB conversion of the samples it outputs — in a native
  DirectComposition layer too, where KompozR's renderer draws it into a texture shared with the engine's device that is
  copied into the layer's swapchain (scRGB on an HDR monitor). VP9's HDR10+, which Media Foundation's sources drop, is
  read beside each frame by KompozR's container index (local files). Thumbnails of files KompozR's demuxer reads are
  decoded by KompozR's decoder when the mode uses it.
- **AVFoundation (macOS)**: the item's video track disabled where VideoToolbox can't decode it
  (`VTIsHardwareDecodeSupported`, the profile and depth), the picture decoded by KompozR in step with the item's time.
- **The web**: WebCodecs where the browser has the codec, else KompozR's decoders, both in a decoding worker (a
  second instance of the app's module in a Web Worker): it reads the file by HTTP range requests (a stored
  download's from Cache Storage, a blob's by slices), demuxes and decodes it off the page's thread, and posts the
  frames back (WebCodecs' `VideoFrame`s transferred; KompozR's planes, and WebCodecs' HDR, wide-gamut or 10/12-bit
  frames copied as planes with their H.273 colours and HDR metadata, in transferred buffers). The `<video>` plays
  the sound where it can (an `<audio>` element in its place once KompozR shows the picture, so the browser decodes
  no video it doesn't show). HLS and DASH renditions the browser's Media Source Extensions don't take (or any KompozR
  decodes, in `PREFER`) go through the same pipeline: KompozR's stream player feeds their segments to the worker, the
  sound staying the element's buffer's.
- **Headless**: KompozR's own engine.

On the web the decoders run on threads where the page is cross-origin isolated (`crossOriginIsolated`). The worker
then loads the threaded decoding module, `decoder-threads.wasm`: kompoz-web-decoder (the worker's side of the web
platform and the decoders) built for wasm32 with shared memory (`+atomics,+bulk-memory`, its own std).
`kompoz web build --threads` puts it beside the app's module, and `web serve --threads` or
`dev web --threads` serve the page isolated; `kompoz package web --threads` puts it in the static page's archive,
for a hosting that serves the page isolated. It is built of what the app links: kompoz-web-decoder from the KompozR
the app takes kompoz-media from, with the codec libraries the app links (an app without kompoz-media gets none: it
has nothing to decode). Without `--threads` no page has it, and a page served isolated without it decodes on the
worker's one thread. The decoders' threads (`kompoz-thread`, std's threads natively) are
Workers running the same module over the same memory, each with its own stack and thread-locals. They are started
before the decoders that use them, because a Worker starts only once its maker is back in its event loop. A decoder
takes as many threads as the machine's cores and the free threads allow, at most 8. The app's own module is not
built this way: on the page's thread a wait for a lock would trap. Elsewhere, and where the module can't be loaded,
the worker decodes with the app's module on its one thread. Measured in Chrome on a desktop x86-64 (16 threads), a
release build decoding a 1080p VP9 clip flat out (`cargo xtask web media-check`'s benchmark): 29.8 frames a second on
the worker's one thread, 110.8 on 8 threads; the page's thread kept its 10 ms timer within 11 ms meanwhile.

To host an app this way, serve every file of the page (the page, its scripts, the modules, the worker's script) with:

```text
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

Every resource the page loads from another origin must then allow it: with CORS (KompozR's own reads ask with CORS)
or with `Cross-Origin-Resource-Policy: cross-origin` (needed for what an element loads without CORS, such as a
`<video>`'s sound from another server). A page opened in a popup from another origin loses its `window.opener`.

Where the platform can't read the container, `kompoz_media_engine::software_video`'s own engine plays the picture:
its demuxers (Matroska and WebM, MP4 and fragmented MP4, Ogg, IVF), a presenter on worker threads (four frames ahead,
dropping to the next key frame when more than half a second late, as Media3 does), exact seeks (the key frame
before, then decoding up to the target) and key-frame seeks. `SoftwareEngine::plays_file` says whether it plays a
file.

## Licences and patents

This is not legal advice.

**Copyright.** `kompoz-vpx` is KompozR's own code under KompozR's licence (Apache-2.0). It contains no third-party code (libvpx was used only as the tests' reference), so it adds nothing to the NOTICE an app carries.

**VP8.** Google's patent grant shipped with libvpx (the WebM Project's "Additional IP Rights Grant") covers Google's patents for Google's own implementation; our decoder is a separate implementation of the same format, so it is not plainly within that grant's wording. In 2013 Google took a licence from MPEG LA under the patents of 11 holders that may be essential to VP8, and offers it to any VP8 user, whatever the implementation, as the **VP8 Patent Cross-License Agreement** (https://www.webmproject.org/cross-license/). It is not automatic: each company accepts it for itself, at no charge, in return for licensing its own VP8-necessary patents alike. An app maker shipping VP8 decoding may sign it.

**VP9.** Google's grant again covers Google's patents for libvpx as Google distributes it. A patent pool, Sisvel's VP9 programme, licenses patents of other holders that it says are essential to VP9; it charges makers of consumer devices per device, excludes components, and says nothing about software, apps or browsers. No court has ruled on the essentiality of those patents. Browsers and players have shipped VP9 software decoders for years without a published software royalty demand, but no written exemption for software exists either. KompozR does not indemnify app makers; one that needs certainty should get a lawyer's opinion.

## See also

- [The known limits](../../limits.md#video-player) of each platform's video player.
- The crate's API documentation: `cargo doc -p kompoz-vpx --open`.
