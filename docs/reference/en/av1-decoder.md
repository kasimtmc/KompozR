# The AV1 decoder

`kompoz-av1` is KompozR's AV1 decoder, ported from rav1d, which is a Rust port of dav1d. It decodes AV1 in software,
for devices whose platform has no AV1 decoder of its own. The video player uses it where the platform can't decode an AV1 video ([software video decoders](software-video-decoders.md#in-the-video-player)).

- It is stable Rust, on every platform. It uses dav1d's hand-written assembly on x86-64 (built with nasm) and on Arm
  (built with the C compiler), and Rust code where there is no assembler and on wasm32. On the web it decodes on threads in the threaded
  decoding module (`kompoz web build --threads`, a cross-origin isolated page) and on one thread in the app's own
  module, which has no shared memory.
- It gives frames as planar YUV in its own buffer: 8, 10 or 12 bits; 4:2:0, 4:2:2, 4:4:4 or monochrome. It also gives
  the colour description (with PQ and HLG), HDR10's metadata, and HDR10+'s, passed through. The frames are laid out
  for the GPU to take as they are, with no conversion on the CPU: the codec library `kompoz-media-codec-av1`
  describes one (`planar(frame)`, kompoz-video's `PlanarFrame`) and `.into_video_frame(&StreamHints::default())`
  (`kompoz_video::software`) makes it a `GpuVideoFrame`
  without a copy, its colours and HDR metadata with it, and the renderer draws every layout (monochrome as grey).
- It is bit-exact with dav1d. Its tests check this on dav1d's 792 test streams and on streams from libaom, SVT-AV1
  and rav1e.

## License

The decoder's code is under the BSD 2-Clause License: © VideoLAN and dav1d authors, and Internet Security Research
Group. Its assembly names its own authors. `x86inc.asm` is the x264 project's, under the ISC License. KompozR's
`NOTICE` has every text. An app that ships the decoder must keep these notices in its legal notices.

## Patents

AV1 is a patented format. What is known (December 2026):

- **The Alliance for Open Media Patent License 1.0** comes from AOMedia's members. It covers their patents that AV1
  needs, for any decoder that conforms to the AV1 specification, whoever wrote it, so it covers this one.
  - It asks two things in return. The licensee must license its own patents that AV1 needs on the same terms. And the
    license's text must go with the decoder: KompozR's `NOTICE` (and `crates/libs/kompoz-av1/PATENTS`), and an app's
    legal notices.
  - It ends for anyone who sues over those patents against an AV1 implementation.
- **Patent holders outside AOMedia are not bound by it.** Some of them license AV1 through Sisvel's AV1 pool, which
  charges makers of devices (phones, computers, TVs, set-top boxes) per device. Its terms say nothing about software
  or apps.
  - Dolby, one of its members, has sued device makers over AV1 and, in 2026, Snap, a streaming platform.
  - No court has ruled on whether these patents are needed for AV1.
- KompozR gives no patent license beyond these, and makes no promise about what may be claimed against an app that
  decodes AV1. An app that ships the decoder should weigh this as it weighs any codec it ships.
