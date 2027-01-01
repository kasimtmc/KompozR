# Fragmented MP4 exports

What the media transformer writes when its muxer factory is `InAppFragmentedMp4Muxer::Factory(…)` (Media3's
`Transformer.Builder.setMuxerFactory`), and how an app sends it while it is made. The guide's "Editing and exporting
video" shows the API. Türkçesi: [fragmented-mp4.md](../tr/fragmented-mp4.md).

## The output

ISO 14496-12's movie fragments, as CMAF and HLS's fMP4 hold them:

- **The initialization segment**: `ftyp`, then `moov` with a track per kind (video, sound), its sample entry (`avc1`
  with `avcC`, `hvc1` with `hvcC`, `mp4a` with its AudioSpecificConfig, `Opus` with `dOps`) and `mvex`. Its tracks
  have no samples.
- **Fragments**: `moof` (`mfhd`, a `traf` per track: `tfhd`, `tfdt`, `trun`), then `mdat`. Each fragment's video
  starts at a key frame. A fragment lasts at least the factory's duration (a twentieth short counts, for times
  rounded to pictures), or more where the encoder put its key frame later; the export asks the encoder for a key frame
  each fragment duration. The last fragment is shorter.
- Pictures reordered by B-frames (KompozR's own muxer, Android's and Linux's): decoded at their shown times in
  order, as Media3's muxer decodes them, and each shown after it is decoded — the composition offsets raised by the
  first fragment's deepest reordering, the video track's edit list (`elst`) starting there, so the first picture is
  shown at 0. Media3's writes negative offsets instead; both are ISO 14496-12's, but a decoder can't take a picture
  before its decoding time, so each reader shifts negative offsets its own way (GStreamer's `qtdemux` by each run's
  most negative one), where an edit list says the same to every reader.
- The stream has no index of its fragments (no `sidx`, no `mfra`). The file KompozR's own muxer writes (Android,
  Linux) ends with one, an `mfra` (each track's `tfra`: each fragment's offset and first sample's time, then its
  `mfro`), as FFmpeg's and GStreamer's muxers end a fragmented file: what a reader of the file seeks by (GStreamer's
  `qtdemux` otherwise looks for the fragments one by one, and a flushing seek landing as it looks has it read the next
  fragment's samples from the wrong place). A player reads a stream from its start and seeks in it once it has it all,
  or not at all (ExoPlayer plays a stream of it as unseekable). To let a viewer seek in a
  stream, the app starts another export from the position asked for: a clip's start
  (`ClippingConfiguration::set_start_position_ms`) begins at the key frame before it on every platform, so the new
  export's first fragment comes as fast as from the media's start.

## The pieces

`start` writes into the file; `start_to_stream(composition, stream)` writes into an `impl Write + Send` of the app's;
`start_to_file_and_stream` into both, the same bytes (the file then has its index after them, where KompozR's muxer
writes it). The stream gets **pieces**: the initialization segment (up to
the end of `moov`), then each fragment (`moof` and `mdat`), each in one `write_all` followed by a `flush`, on the
export's thread, as soon as it is complete. A piece is never cut: a server can send each as one chunk of a chunked
HTTP response, a WebSocket message or a channel's message, and a receiver can feed each to a player (Media Source
Extensions' `appendBuffer`, ExoPlayer's progressive source over the HTTP stream).

- A stream whose `write` blocks holds the export back (the encoders wait): a slow client slows the export, and nothing
  piles up in memory.
- A stream that fails (the client gone) ends the export with `ERROR_CODE_MUXING_FAILED`, its message the stream's
  error; the file, if any, is deleted. `cancel()` stops it the same way, telling no listener.
- Where the platform's writer goes back to fix bytes it already wrote (Windows' sink), the file gets the fix; the
  stream, which already has those bytes, doesn't (its pieces stay as they were sent, a valid fragmented MP4).

## Each platform's writer

| Platform | Writer | Fragments start at |
|---|---|---|
| Android | KompozR's own muxer (kompoz-media-engine's `FragmentedMp4Muxer`) over MediaCodec's encoded samples; the sound encoder's priming in the track's edit list | a key frame each fragment duration (`i-frame-interval`) |
| Linux | KompozR's own muxer over GStreamer's encoded streams (taken from app sinks after `h264parse`, `h265parse`, `aacparse`, `opusparse`) | a key frame each fragment duration (the encoder's GOP) |
| Windows | Media Foundation's fragmented MP4 sink (`MFTranscodeContainerType_FMPEG4`) writing into a byte stream of the export's | each key frame (the encoder's GOP: `CODECAPI_AVEncMPVGOPSize`) |
| macOS 11 and later | AVAssetWriter's segment output (`initWithContentType:`, Apple's HLS profile, `preferredOutputSegmentInterval`) handing its segments to a delegate | each segment interval, at a key frame |
| Web | none: the web has no media export | |

MediaMuxer and GStreamer's `mp4mux` write no fragments an app can have as they are made, so Android and Linux use
KompozR's own muxer, as Media3's `InAppFragmentedMp4Muxer` is Media3's own. On macOS before 11 a fragmented export
fails, saying it needs macOS 11.

## A web page

A browser has no export (no encoder the transformer drives). What a page could do with what it has: WebCodecs'
`VideoEncoder` and `AudioEncoder` give encoded chunks, which KompozR's own muxer (the same as Android's and
Linux's) could put into fragments. KompozR doesn't wire them: `Transformer::is_supported()` is false on the web, and an export there fails at once, the listener's `on_error` getting `ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED` (the platform has no media export).
