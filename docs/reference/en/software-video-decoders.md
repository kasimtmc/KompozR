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
decoder.reset(); // after a seek: the next frame must be a key frame
```

A `Frame` is planar Y'CbCr, top row first: 8-bit samples one byte each, 10- and 12-bit ones two (little-endian, the value in the low bits). Its planes are what a GPU video frame takes as they are, with no colour conversion on the CPU. It also says the bit depth, the subsampling, the colour space (with its ITU-T H.273 code points), whether the range is full, the size VP9 asks the picture be shown at, and whether it is a key frame. Cloning a frame is cheap (the buffer is shared); the decoder reuses a buffer once no frame holds it. An empty packet (a frame the encoder dropped) gives the last frame again, marked `repeated`.

Both decoders use threads (`Vp9Decoder::with_threads(n)` and `Vp8Decoder::with_threads(n)` set how many, `new()` takes the machine's cores up to 8; 1 keeps all on the caller's thread). VP9 decodes a frame's tile columns on separate threads, superblock row by row; with more threads than tile columns (libvpx's row multithreading), each tile column's thread only parses its blocks and every thread reconstructs superblock rows as they get parsed, several rows at once. VP8 decodes on the caller's thread, or, when the stream has several token partitions and there are four threads or more, half the threads decode macroblock rows at once (one a partition at most), as libvpx does. `Vp9Decoder::with_frame_parallel(n)` also overlaps frames, as libvpx's frame-parallel mode does: a frame is reconstructed and filtered while the next one is parsed. It holds one frame back (`decode` returns the previous packet's frame; call `flush` until it returns `None` at the end of the stream; `reset` drops what is held), so it is an option, off by default. Both hand each decoded row to the loop filter, which runs on the other threads at the same time as a wavefront of rows (each row at most at the block behind the one the row above has finished, as libvpx's threads do), so the frame's filtering overlaps its decoding. Every thread count gives the same, bit-exact frames. The loop filters work a whole edge of a superblock (macroblock) at once, every sample with its own filter, as libvpx's SIMD filters do. The hot loops are written so the compiler vectorizes them; on x86-64 a copy built for AVX2 runs where the CPU has it, AArch64 uses NEON, and on the web WebAssembly's SIMD is used when the app is built with `-C target-feature=+simd128`.

Speed, measured on a desktop x86-64 (16 threads, AVX2) while the machine was busy with other work, in frames a second on 1, 2, 4 and 8 threads: 1080p VP9 with 4 tile columns 60, 100, 132, 163 (10-bit: 59, 99, 180, 168); with one tile column 77, 130, 172, 178; 1080p VP8 with one token partition 152, 161, 212, 203, with eight 104, 131, 167, 217. A phone decodes slower; a platform decoder, where there is one, is still the first choice.

## Showing the frames

A `Frame` becomes a frame for the video renderer without a copy. With kompoz-graphics' `vpx` feature, the `SoftwareFrame` trait (`kompoz_graphics::video::software`) gives `frame.into_video_frame(&hints)`: a `GpuVideoFrame` that holds the decoder's buffer until the renderer is done with it, after which the decoder reuses it. `StreamHints` carries what the container says and the bitstream doesn't: VP8 and VP9 give no colour primaries or transfer (WebM's `Colour` element may), no chroma siting and no pixel aspect ratio. The renderer draws every layout the decoders give (4:2:0, 4:2:2, 4:4:0 and 4:4:4 at 8, 10 and 12 bits, and sRGB's G, B, R planes), converting to RGB on the GPU in whatever matrix H.273 names (BT.2020's constant luminance, ICtCp and YCgCo-R included), and showing it in whatever primaries and transfer H.273 names (XYZ, DCI-P3, sRGB's, the log curves, xvYCC's and the rest included). The video player uses them where the platform can't decode a video: below.

```rust
use kompoz_graphics::video::software::{SoftwareFrame, StreamHints};

if let Some(frame) = decoder.decode(&packet)? {
    // BT.709's primaries, transfer and matrix, as the container says.
    let hints = StreamHints { h273: Some((1, 1, 1)), ..StreamHints::default() };
    if let Some(video) = frame.into_video_frame(&hints) {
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
takes the track under the mode. How each engine places them:

- **GStreamer (Linux)**: `kompozav1dec`, `kompozvp9dec`, `kompozvp8dec` and `kompoztheoradec`, `GstVideoDecoder`
  subclasses registered in the process as GStreamer loads, ranked above every decoder. Each opens only where its
  session uses it (`PREFER`; `ON` where no other decoder of rank marginal or more takes the codec,
  `GST_PLUGIN_FEATURE_RANK` applied), else decodebin3 takes the next; a pipeline not a player's (a thumbnail's) is
  `ON`. Their frames go out as decoded, their planes wrapped with a video meta, and the app sink takes 4:2:0, 4:2:2
  and 4:4:4 at 8, 10 and 12 bits, planar G'B'R' and grey as they are; 4:4:0 and 12-bit grey, which GStreamer has no
  format for, are given as 4:4:4 and 4:2:0. Colours and HDR10's metadata are in their caps.
- **ExoPlayer (Android)**: `KompozVideoRenderer`, placed as `DefaultRenderersFactory` places extension renderers
  (`OFF` 0, `ON` 1, `PREFER` 2) after or before `MediaCodecVideoRenderer`.
- **MediaCodec (Android)**: the device's decoder counts only if MediaCodecList lists the track's profile (AV1 Main10
  for 10 bits, VP9 profiles 1 to 3); else KompozR's decoder, its frames timed against the sound's clock. Theora,
  which MediaExtractor doesn't read, is demuxed by KompozR.
- **Media Foundation (Windows)**: a decoder transform of KompozR's registered in the process (`MFTRegisterLocal`) for
  the codecs Windows has none of (`ON`) or for all three (`PREFER`, ahead of Windows'); the registration is the
  process's.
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
