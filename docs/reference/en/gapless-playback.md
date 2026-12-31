# Gapless playback and crossfades

(stage 21) A playlist of sound files plays as one recording where it was one: the next item is opened ahead and its first sample follows the last one's last sample, with nothing between them. What makes it hard is that most encoders add sound that isn't the recording's: an MP3 or AAC encoder starts with silence the decoder needs to warm up (the *encoder delay*, 576 samples and more for LAME, 1024 or 2112 for AAC) and fills the last frame up with more (the *padding*); Opus starts with a pre-skip. Played as decoded, a cut between two files becomes a click of silence.

## What says the delay and the padding

| Format | Where it is said |
| --- | --- |
| MP3 | LAME's tag in the Xing or Info header of the first frame (its delay and padding, 12 bits each), the decoder's own 529 samples added |
| MP4, M4A (AAC, MP3, ALAC, Opus) | the sound track's edit list (`elst`: its media time is the delay, its length the samples); Android's MediaExtractor also reads iTunes' `iTunSMPB` comment |
| Ogg Opus | `OpusHead`'s pre-skip; the last page's granule position says where the sound ends |
| Ogg Vorbis, Ogg FLAC | the last page's granule position |
| Matroska, WebM | `CodecDelay` and the last block's `DiscardPadding` |
| FLAC, WAV, AIFF, CAF, WavPack, Monkey's Audio | nothing to trim: their samples are exact |

## Who trims what

- **KompozR's own engine** (`kompoz-media-engine`'s, the desktop's and the web's player for what it decodes): its demuxers give each packet its time with the delay before zero and the stream its end, the decoder's samples are cut to them, and the next item queued ahead goes on in the same sound feed. Its test cuts a sweep into three files at samples no codec's frame lines up with, encodes them with FFmpeg (FLAC, WAV, MP3 with LAME's header, Ogg Vorbis, Opus, MP4, Matroska) and checks that what is played is the three parts' samples, as many as they have, one after the other.
- **Android's MediaCodec engine**: MediaExtractor reads the delay and the padding (`encoder-delay`, `encoder-padding`); KompozR drops them itself (the decoder is given neither, not to drop them twice), the delay by its frames as the track is decoded from its start, the padding held back until the end comes. The next local item's decoder is opened ahead and its sound written into the same AAudio stream after the last one's; the item changes as its first frame is heard. Tested on the host (the trimming and the timeline), not on a device.
- **GStreamer's engine** (Linux): playbin3 queues the next item (`about-to-finish`) and its decoders trim what GStreamer reads: the lossless formats exactly, Vorbis and AAC within a sample; mpegaudioparse reads no LAME header, so an MP3's delay and padding stay in (KompozR's own engine plays them trimmed). Tested by playing a playlist into a file and counting its samples.
- **Media Foundation** (Windows) plays one source at a time: the next item is opened ahead and swapped in at the end, not gapless. **AVFoundation** (macOS) queues it in its queue player.

A video item is never joined: it opens as before.

## Crossfades

`MediaPlaybackState.crossfade` overlaps the items instead: `MediaCrossfade { duration_ms, curve }` — Kotlin's `MediaCrossfade(durationMs, curve = CrossfadeCurve.EQUAL_POWER)` —, at most `MAX_CROSSFADE_MS` (12 s); none, the default, is gapless. The curves:

| Curve | Ending item's gain at *x* (0 to 1) | Next item's gain |
| --- | --- | --- |
| `EQUAL_POWER` (the default) | cos(*x*·π/2) | sin(*x*·π/2) |
| `LINEAR` | 1 − *x* | *x* |

The equal-power curve keeps the loudness even through the overlap (the gains' squares add up to one), as music players do; the linear one dips in the middle. KompozR's own engine mixes the two items' samples along the curve, the overlap ending exactly where the first item ends (tested sample by sample). Where the engine can't overlap two items (`PlaybackSession::set_crossfade` false: Android's engines, GStreamer, Media Foundation, AVFoundation), the player plays the next item in a session of its own over the end of the current one, both volumes stepped along the curve every 20 ms. The item changes as the next one starts to be heard.

## Android's media session

The playlist shown in the system's controls is kompoz-media-session's, on Android either of two:

- the framework's own `android.media.session.MediaSession` (`:kompoz-media-session`, no AndroidX): the lock screen, the quick settings' media controls, headsets' and Bluetooth's buttons, the metadata and the artwork, a `Notification.MediaStyle` notification posted by a `mediaPlayback` foreground service while it plays;
- Media3's session (`:kompoz-media-session-media3`, kompoz-media-session's `media3` feature: the umbrella's `media-session-media3`, which `media-exoplayer` turns on with `media-control`), with the browsable library for Android Auto, Wear OS and the system's playback resumption.

`is_media_session_available()` and `is_media_library_available()` say what the platform shows. See the [limits](../../limits.md) for what each leaves out.

## See also

- [Software sound decoders](software-sound-decoders.md)
- [Lossless and DSD sound](lossless-sound-decoders.md)
