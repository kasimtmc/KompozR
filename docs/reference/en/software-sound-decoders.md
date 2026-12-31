# Software sound decoders: Opus, Vorbis, FLAC and MPEG audio

Where a platform has no decoder of its own for a sound's format, a player needs one in the app. KompozR has its own, written in Rust from the formats' specifications, with no C code and no other decoder's source in them; they build with `cargo` alone on every platform KompozR runs on, the web included:

| Crate | Format | Specification |
| --- | --- | --- |
| `kompoz-opus` | Opus: SILK, CELT and hybrid frames, every bandwidth, mono and stereo, multistream (channel mapping families 0, 1 and 255) | RFC 6716 with RFC 8251's corrections; RFC 7845 (Ogg), Matroska's and MP4's (`dOps`) mappings |
| `kompoz-vorbis` | Vorbis I: floors 0 and 1, residues 0, 1 and 2, every mapping and coupling | Xiph's Vorbis I specification |
| `kompoz-flac` | FLAC: every subframe (constant, verbatim, fixed, LPC), 4 to 32 bits, 1 to 8 channels, variable block sizes | RFC 9639 |
| `kompoz-mp3` | MPEG audio Layers I, II and III; MPEG-1, MPEG-2 (LSF) and MPEG-2.5; free format | ISO/IEC 11172-3, 13818-3 |

PCM (integer and float, little and big endian, A-law and μ-law) is converted by the player itself.

## How they are checked

- **FLAC**: the same samples as libFLAC's decoder, every frame's CRC and the stream's MD5 checked, over 200 streams made by `flac` and ffmpeg (every block size and bit depth, LPC orders, Rice parameters, wasted bits, variable block sizes).
- **Opus**: every packet's final range is libopus's (the decoder's state after the packet, a check the format gives), and the output passes RFC 8251's `opus_compare` measure against `opusdec` (libopus 1.6): SILK bit-exact, CELT and hybrid within the measure; loss concealment and FEC compared packet by packet with the installed libopus.
- **Vorbis**: within a float's rounding (6 × 10⁻⁷) of libvorbis, over streams made by `oggenc` and ffmpeg at every quality, mono to 8 channels; floor 0 streams made for the test.
- **MPEG audio**: with "full accuracy" as ISO/IEC 11172-4 defines it, against mpg123's decode, over more than 200 streams made by LAME, TwoLAME and ffmpeg (Layer I, which no installed encoder makes, by the tests' own): the three Layers and MPEG versions, mono, stereo, joint stereo with M/S and intensity, VBR, free format, CRCs.

The streams are made by the encoders installed on the machine running the tests; nothing is downloaded.

## Using them

```rust
// Opus: its identification header (OpusHead: an Ogg stream's first packet, Matroska's CodecPrivate; MP4's dOps).
let head = kompoz_opus::OpusHead::parse(&codec_private)?;
let mut opus = kompoz_opus::OpusDecoder::new(&head)?;
let mut out = Vec::new();
let frames = opus.decode(&packet, &mut out)?; // interleaved f32 at 48 kHz, the head's channels
opus.conceal(960, &mut out)?; // a lost packet's 20 ms
opus.decode_fec(&next_packet, 960, &mut out)?; // a lost packet from the next one's FEC

// Vorbis: its three headers (or Matroska's Xiph-laced CodecPrivate).
let mut vorbis = kompoz_vorbis::VorbisDecoder::new(&ident, &comment, &setup)?;
vorbis.decode(&packet, &mut out)?;

// FLAC: its STREAMINFO, then one frame at a time.
let (meta, _) = kompoz_flac::Metadata::parse_native(&file_head)?;
let mut flac = kompoz_flac::FlacDecoder::new(&meta.stream_info);
flac.decode(&frame, &mut out)?;

// MPEG audio: one frame at a time (the format, rate and channels from each frame's header).
let mut mp3 = kompoz_mp3::Mp3Decoder::new();
mp3.decode(&frame, &mut out)?;
```

Every decoder gives interleaved `f32` samples (FLAC also as `i32`: `decode_i32`), says its rate and channels, and is `reset` before a seek. A container's start and end trimming is the player's: Ogg's pre-skip and last granule position, Matroska's `CodecDelay` and `DiscardPadding`, MP4's edit list, LAME's encoder delay and padding.

## In the player

KompozR's own engine (`kompoz-media-engine`'s `software_video`) reads the sound of Matroska and WebM, Ogg, MP4 and QuickTime, native FLAC, MP3 and WAV (RIFF and RF64) files (and, stage 21, AIFF, CAF, WavPack, Monkey's Audio, DSF and DSDIFF: [lossless and DSD sound](lossless-sound-decoders.md)), decodes it on a thread of its own (on the web, in the decoding worker, which reads the file by ranges, its samples sent to the page), applies the session's effects (the equalizer, the loudness, the speed with the pitch kept or following it, the volume, the silences skipped) and plays it on the platform's output: Core Audio's default output unit on macOS, WASAPI's shared stream on Windows, kompoz-audio's PulseAudio output on Linux (PipeWire's pulse server too), the MediaCodec engine's output on Android, an `AudioContext` on the web; on the output device the app chose (`setPreferredAudioDevice`), the next item of a playlist joined to it gaplessly or crossfaded ([gapless playback and crossfades](gapless-playback.md)). The sound is the clock: the picture follows the frame being heard, as ExoPlayer's does, and a seek lands on the sample of its time.

The platforms' own engines run the same decoders inside them: as GStreamer elements (`kompozopusdec`, `kompozvorbisdec`, `kompozflacdec`, `kompozmpadec`), as a Media Foundation audio decoder transform, as ExoPlayer's `KompozAudioRenderer` (a Media3 extension renderer); AVFoundation, which takes no decoder, leaves a file whose sound AudioToolbox doesn't decode to KompozR's own engine where that engine plays all of it.

Which decoder plays a sound follows the player's `ExtensionRendererMode`, as for videos: the platform's first (`ON`, the default: KompozR's where the platform has none), KompozR's first (`PREFER`), or never KompozR's (`OFF`). See the [guide](../../guide/en/10-platform-services.md#sounds-kompozr-decodes-itself) for where each platform uses them, and the [limits](../../limits.md#video-player).

## Licences and patents

The crates are KompozR's, under its licence, with what they took from others named in KompozR's `NOTICE` file, which goes with any copy of them (an app's legal notices included):

- `kompoz-opus` follows RFC 6716's reference decoder and libopus 1.6 (the same code), and its tables are libopus's: BSD 3-Clause License (Xiph.Org, Skype Limited, Octasic, Jean-Marc Valin, Timothy B. Terriberry, CSIRO, Gregory Maxwell, Mark Borgerding, Erik de Castro Lopo, Mozilla, Amazon). Opus's royalty-free patent licences are those its licence file names.
- `kompoz-vorbis` follows the Vorbis I specification, and libvorbis 1.3.7 where its output is to match libvorbis's to rounding (floor curves, block overlap): BSD 3-Clause License (Xiph.Org Foundation).
- `kompoz-flac` (RFC 9639, RFC 1321) and `kompoz-mp3` (ISO/IEC 11172-3, ISO/IEC 13818-3) are written from the standards alone, their tables in the standards' own form or computed; libFLAC, FFmpeg and mpg123 are only run by the tests to compare outputs.

Opus, Vorbis and FLAC are royalty-free formats; the MPEG audio Layer III patents have expired everywhere (2017).

## See also

- [Software video decoders](software-video-decoders.md)
- [Lossless and DSD sound](lossless-sound-decoders.md) (stage 21: ALAC, WavPack, Monkey's Audio, DSD)
- [Gapless playback and crossfades](gapless-playback.md) (stage 21)
- [The AV1 decoder](av1-decoder.md)
