# Lossless and DSD sound: ALAC, WavPack, Monkey's Audio, DSD (stage 21)

The music formats of a library that no platform plays everywhere have decoders of KompozR's own, in Rust, with no C code; they build with `cargo` alone on every platform KompozR runs on, the web included:

| Crate | Format | What is decoded | What isn't |
| --- | --- | --- | --- |
| `kompoz-alac` | ALAC (Apple Lossless) | 16, 20, 24 and 32 bits; 1 to 8 channels (WAVE's order); every frame Apple's ALAC specification (2011) describes; the magic cookie bare, in an `alac` atom, after a `frma` atom, with a `chan` atom | the coupling and program-configuration elements (CCE, PCE), which no encoder writes |
| `kompoz-wavpack` | WavPack 4 and 5 (`.wv`) | stream versions 0x402 to 0x410: lossless blocks of every mode (`-f`, `-h`, `-hh`, `-x1`…`-x6`), integers of 8 to 32 bits, 32-bit floats, 1 to many channels; hybrid files as their lossy part | the hybrid mode's correction file (`.wvc`: a hybrid file plays lossy, never the correction added); WavPack's DSD blocks (WavPack 5's `-dsd`); WavPack 3 and older; blocks of more than 2²⁰ samples |
| `kompoz-ape` | Monkey's Audio (`.ape`) | file versions 3.95 to 3.99 (3950–3990: what every Monkey's Audio from 3.99 to today's writes), every compression level (fast to insane), 8, 16 and 24 bits, mono and stereo | files older than 3.95; 32-bit files, files of more than two channels (newer encoders' extensions) |
| `kompoz-dsd` | DSD (1-bit, DSF and DSDIFF) | DSD64, DSD128, DSD256 and DSD512 of 44.1 kHz and 48 kHz families, 1 to 8 channels, converted to PCM | DST-compressed DSDIFF (a DST file is listed, not playable); native DSD output (DoP, ASIO): DSD always plays as PCM |

The containers are read by KompozR's own demuxer (`kompoz-media-engine`): AIFF and AIFF-C (PCM of 8 to 32 bits, `sowt`, `fl32`/`fl64`, μ-law and A-law), CAF (PCM, μ-law, A-law, ALAC), MP4 and Matroska (ALAC; Matroska's WavPack, its blocks' stripped headers made whole), WavPack's own `.wv` files, Monkey's Audio's `.ape` files (an ID3v2 tag before them passed over), DSF and DSDIFF. Each codec is a codec library of its own (`media-codecs-alac`, `media-codecs-wavpack`, `media-codecs-ape`, `media-codecs-dsd`; all in `media-codecs`): an app has only those it adds.

## DSD to PCM: the filter

A DSD stream is a 1-bit signal at 64 to 512 times 44.1 kHz whose noise was shaped above the audio band. `kompoz-dsd` turns it into PCM through a **linear-phase, multistage FIR decimator** whose every stage is a **Kaiser-windowed sinc** designed for **120 dB** of stopband attenuation:

- The first stage works on the bits themselves: its taps are summed eight bits at a time through byte look-up tables (one table per tap group and phase), and it decimates by 8. The next stages halve the rate, each a symmetric FIR whose stopband starts where its output's own aliases would fold into what is kept.
- Two output rates: **high** (the default), 176.4 kHz (DSD64 to DSD512 of the 44.1 kHz family; 192 kHz for the 48 kHz family), the passband flat to 40 kHz and everything above 68 kHz removed before it could fold back; **standard**, 88.2 kHz (96 kHz), flat to 30 kHz and closed at the output's Nyquist frequency. `kompoz_media_codec_dsd::set_pcm_rate(PcmRate::Standard)` chooses the latter for an app's players.
- Measured: the passband is flat within ±0.001 dB, every alias at or below −119 dB, the delay (linear phase: the same for every frequency) between 0.2 and 0.35 ms. A tone SoX's `sdm` modulator encoded at DSD64 comes back at −100 dB of noise (as ffmpeg's conversion of the same file), at DSD128 at −124 dB.
- The gain is unity: a bit of 1 is +1.0, so SACD's 0 dB reference (50 % modulation) is −6 dBFS of PCM, as in every DSD player that keeps the full modulation's headroom. Nothing is clipped.

## How they are checked

- **ALAC**: bit-exact against ffmpeg's decode (and the source) of streams ffmpeg's encoder writes into MP4 and CAF (16 and 24 bits, mono to 7.1, every compression level), and of those the tests' own encoder writes for what ffmpeg's doesn't (20 and 32 bits, escapes, shifts, every prediction mode), ffmpeg decoding them too.
- **WavPack**: bit-exact against `wvunpack` (WavPack 5.9) and ffmpeg over files `wavpack` makes in every mode, bit depth and channel count, floats included; hybrid files' lossy part the same samples as `wvunpack`'s.
- **Monkey's Audio**: no Monkey's Audio encoder is installed here, so the tests have their own (each stage the decoder's inverse); every file it writes is decoded by ffmpeg with its CRC check on and must give back the source; KompozR's decoder then gives ffmpeg's samples, every level, 8 to 24 bits, mono and stereo, versions 3950 to 3990.
- **DSD**: the filter's response measured stage by stage (passband, aliases, delay); files SoX makes from a tone (DSF and DSDIFF, DSD64 and DSD128) converted and the tone's level, frequency and the noise beside it measured, ffmpeg's conversion of the same file compared.
- **In the player**: tool-made AIFF, AIFF-C, CAF, M4A, Matroska, WavPack, Monkey's Audio, DSF and DSDIFF files play through KompozR's own engine with ffmpeg's samples (the lossless ones bit for bit), seeks land on their sample, damaged files never panic; fuzz targets for each decoder run weekly.

Streams are made by the encoders installed on the machine running the tests (ffmpeg, wavpack, SoX); nothing is downloaded.

## Using them

```rust
// ALAC: the magic cookie (MP4's alac atom, CAF's kuki chunk, Matroska's CodecPrivate), then one frame at a time.
let config = kompoz_alac::AlacConfig::parse(&cookie)?;
let mut alac = kompoz_alac::AlacDecoder::new(&config);
let mut out = Vec::new();
alac.decode(&frame, &mut out)?; // interleaved f32; decode_i32 for the exact integers

// WavPack: the blocks of one sample range, initial to final, each with its header.
let mut wavpack = kompoz_wavpack::WavPackDecoder::new();
wavpack.decode(&blocks, &mut out)?;

// Monkey's Audio: the file's header (from its "MAC "), then a frame as the engine's demuxer gives it.
let mut ape = kompoz_ape::ApeDecoder::new(&header)?;
ape.decode(&frame, &mut out)?;

// DSD: byte-interleaved, most significant bit first (DSF's blocks are reordered so by the demuxer).
let mut dsd = kompoz_dsd::DsdToPcm::new(2_822_400, 2, kompoz_dsd::PcmRate::High)?;
let frames = dsd.convert(&bytes, &mut out); // 176.4 kHz, interleaved f32
```

## In the players

Each platform plays these files through KompozR's own engine where its own can't, the sound on the platform's output (PulseAudio or PipeWire on Linux, WASAPI on Windows, Core Audio on macOS, the MediaCodec engine's output on Android, an `AudioContext` on the web): on Linux and Windows every AIFF, CAF, WavPack, Monkey's Audio and DSD file; on macOS WavPack, Monkey's Audio and DSD (AVFoundation plays AIFF, CAF and ALAC itself; ALAC with `PREFER` is KompozR's); on Android every file MediaExtractor doesn't read; on the web the files the browser can't play. ALAC in MP4 or Matroska is decoded inside GStreamer too (`kompozalacdec`, `kompozwavpackdec`), and by ExoPlayer's `KompozAudioRenderer` where Media3 reads the file. The tags of these files are `kompoz-audio-tags`' (APEv2 in WavPack and Monkey's Audio, ID3v2 in DSF and DSDIFF, CAF's `info` chunk read). See the [limits](../../limits.md#video-player).

## Licences and patents

The crates are KompozR's, under its licence. ALAC is Apple's open format (its specification and reference code published under the Apache License 2.0 in 2011); WavPack's and Monkey's Audio's formats are their authors' (David Bryant's; Matthew T. Ashland's), both open source; DSF is Sony's published format, DSDIFF Philips'. None of the formats carries a royalty. ffmpeg, `wvunpack` and SoX are only run by the tests to compare outputs.

## See also

- [Software sound decoders](software-sound-decoders.md) (Opus, Vorbis, FLAC, MPEG audio)
- [Software video decoders](software-video-decoders.md)
