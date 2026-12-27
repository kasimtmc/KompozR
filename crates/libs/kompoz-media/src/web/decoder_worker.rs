//! (stage 18) The decoding of a picture KompozR shows, off the page's thread: a Web Worker (media.js's
//! `decoder-worker.js`) runs a second instance of the app's own module — the same decoders, the same demuxers, no
//! build of their own — whose exports here read the file, demux it and decode it, while the page's instance only
//! shows the frames it is sent at their times (media_software's `Remote`).
//!
//! - **Reading**: the file by ranges as the demuxer asks for its bytes ([`ranges`](super::ranges)): an HTTP URL by
//!   the worker's synchronous `Range` requests (a worker may wait; the page never does), a blob (a stored download, a
//!   file the app holds) by `FileReaderSync` slices. A seek far into a large file reads what is around it.
//! - **Decoding**: KompozR's decoders here (their planes sent to the page, transferred), or the browser's WebCodecs
//!   decoder in the worker fed the coded frames read here (its `VideoFrame`s transferred; an HDR or a deep one's
//!   planes copied out, its colours said, so that the renderer shows it as it shows KompozR's).
//! - **Sound** (stage 18): the sound KompozR plays decoded here too, its track read by ranges as a picture's file is
//!   (`kompoz_dw_sound_*`): each packet's samples sent to the page (a transferred `Float32Array`, with its time, rate
//!   and channels), whose `SoftwareSound` takes them as decoded packets and plays them on its `AudioContext`.
//! - **Adaptive streams**: their segments fetched by the page's stream player are sent here ([`kompoz_dw_feed`]),
//!   each demuxed with its initialization segment, their frames decoded in order.
//! - **The frames' description** ([`FrameHeader`]): what a frame of planes is, as the page's instance makes it a
//!   [`GpuVideoFrame`] again — its format, size, crop, turn, H.273's colour code points and HDR metadata, its planes'
//!   offsets and strides; media.js writes the same for WebCodecs' planes.

use kompoz_media_engine::{
    ChromaSiting, ColorPrimaries, ColorRange, ColorTransfer, DynamicHdr, GpuVideoFrame, HdrMetadata, PlaneLayout,
    SdrCurve, VideoBuffer, VideoColor, VideoPixelFormat, YCbCrMatrix,
};
use kompoz_video::software::StreamHints;

/// A frame of planes described (module docs): what [`encode`](FrameHeader::encode) writes and media.js's
/// `planesHeader` too.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FrameHeader {
    pub format: VideoPixelFormat,
    pub width: i32,
    pub height: i32,
    pub visible: (i32, i32, i32, i32),
    pub quarter_turns: i32,
    pub mirrored: bool,
    pub display: (i32, i32),
    /// H.273's code points (2: unspecified, the stream's hints then) and the range.
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
    pub full_range: bool,
    pub siting: Option<ChromaSiting>,
    pub hdr: Option<HdrMetadata>,
    pub dynamic_hdr: Option<DynamicHdr>,
    pub planes: Vec<PlaneLayout>,
}

/// The header's fixed part, bytes (then 8 a plane).
const FIXED: usize = 100;

impl FrameHeader {
    /// A frame of KompozR's decoders described.
    pub(crate) fn of(frame: &GpuVideoFrame) -> Option<FrameHeader> {
        let VideoBuffer::Planes { planes, .. } = &frame.buffer else { return None };
        let c = &frame.color;
        Some(FrameHeader {
            format: frame.format,
            width: frame.width,
            height: frame.height,
            visible: frame.visible,
            quarter_turns: frame.quarter_turns,
            mirrored: frame.mirrored,
            display: frame.display_size,
            primaries: primaries_code(c.primaries),
            transfer: transfer_code(c.transfer),
            matrix: matrix_code(c.matrix),
            full_range: c.range == ColorRange::Full,
            siting: Some(c.chroma_siting),
            hdr: c.hdr,
            dynamic_hdr: frame.dynamic_hdr,
            planes: planes.clone(),
        })
    }

    /// Its bytes (little-endian): version, format (its index in [`VideoPixelFormat::ALL`]), planes, flags (1
    /// mirrored, 2 full range, 4 siting said, 8 chroma centred horizontally, 16 with the top row, 32 HDR10's
    /// metadata, 64 dynamic HDR's); primaries, transfer, matrix, quarter turns; width, height, the visible part, the
    /// size shown (i32 each); HDR10's ten f32 (red, green, blue, white xy; mastering max, min), MaxCLL, MaxFALL;
    /// dynamic HDR's three f32 (scene peak, scene average, target display); each plane's offset and stride (u32).
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(FIXED + 8 * self.planes.len());
        let index = VideoPixelFormat::ALL.iter().position(|f| *f == self.format).unwrap_or(0) as u8;
        let mut flags = 0u8;
        flags |= self.mirrored as u8;
        flags |= (self.full_range as u8) << 1;
        if let Some(s) = self.siting {
            flags |= 4 | (s.horizontal_center as u8) << 3 | (s.vertical_top as u8) << 4;
        }
        flags |= (self.hdr.is_some() as u8) << 5 | (self.dynamic_hdr.is_some() as u8) << 6;
        out.extend([1, index, self.planes.len() as u8, flags]);
        out.extend([self.primaries, self.transfer, self.matrix, (self.quarter_turns & 3) as u8]);
        let (vx, vy, vw, vh) = self.visible;
        for v in [self.width, self.height, vx, vy, vw, vh, self.display.0, self.display.1] {
            out.extend(v.to_le_bytes());
        }
        let h = self.hdr.unwrap_or_default();
        for v in [
            h.red.0,
            h.red.1,
            h.green.0,
            h.green.1,
            h.blue.0,
            h.blue.1,
            h.white.0,
            h.white.1,
            h.max_mastering_luminance,
            h.min_mastering_luminance,
        ] {
            out.extend(v.to_le_bytes());
        }
        let d = self.dynamic_hdr.unwrap_or_default();
        for v in [
            h.max_content_light_level,
            h.max_frame_average_light_level,
            d.scene_peak_nits,
            d.scene_average_nits,
            d.target_display_nits,
        ] {
            out.extend(v.to_le_bytes());
        }
        debug_assert_eq!(out.len(), FIXED);
        for p in &self.planes {
            out.extend((p.offset as u32).to_le_bytes());
            out.extend((p.stride as u32).to_le_bytes());
        }
        out
    }

    pub(crate) fn decode(b: &[u8]) -> Option<FrameHeader> {
        let byte = |at: usize| b.get(at).copied();
        let int = |at: usize| Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
        let float = |at: usize| Some(f32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
        let word = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize);
        if byte(0)? != 1 {
            return None;
        }
        let format = *VideoPixelFormat::ALL.get(byte(1)? as usize)?;
        let count = byte(2)? as usize;
        let flags = byte(3)?;
        let hdr = (flags & 32 != 0)
            .then(|| -> Option<HdrMetadata> {
                Some(HdrMetadata {
                    red: (float(40)?, float(44)?),
                    green: (float(48)?, float(52)?),
                    blue: (float(56)?, float(60)?),
                    white: (float(64)?, float(68)?),
                    max_mastering_luminance: float(72)?,
                    min_mastering_luminance: float(76)?,
                    max_content_light_level: float(80)?,
                    max_frame_average_light_level: float(84)?,
                })
            })
            .flatten();
        let dynamic_hdr = (flags & 64 != 0)
            .then(|| -> Option<DynamicHdr> {
                Some(DynamicHdr {
                    scene_peak_nits: float(88)?,
                    scene_average_nits: float(92)?,
                    target_display_nits: float(96)?,
                })
            })
            .flatten();
        let planes = (0..count)
            .map(|i| Some(PlaneLayout { offset: word(FIXED + 8 * i)?, stride: word(FIXED + 8 * i + 4)? }))
            .collect::<Option<Vec<_>>>()?;
        Some(FrameHeader {
            format,
            width: int(8)?,
            height: int(12)?,
            visible: (int(16)?, int(20)?, int(24)?, int(28)?),
            display: (int(32)?, int(36)?),
            quarter_turns: byte(7)? as i32,
            mirrored: flags & 1 != 0,
            primaries: byte(4)?,
            transfer: byte(5)?,
            matrix: byte(6)?,
            full_range: flags & 2 != 0,
            siting: (flags & 4 != 0)
                .then_some(ChromaSiting { horizontal_center: flags & 8 != 0, vertical_top: flags & 16 != 0 }),
            hdr,
            dynamic_hdr,
            planes,
        })
    }

    /// The frame of its planes `data` for the renderer: what the header leaves unspecified from the stream's
    /// `hints` (its container's colours and HDR10 metadata), as KompozR's decoders do. None where the planes don't
    /// fit their bytes.
    pub(crate) fn into_frame(self, data: Vec<u8>, hints: &StreamHints) -> Option<GpuVideoFrame> {
        let (hp, ht, hm) = hints.h273.unwrap_or((2, 2, 2));
        let pick = |own: u8, hint: u8| if own == 2 { hint } else { own };
        let mut color = VideoColor::from_h273(
            pick(self.primaries, hp),
            pick(self.transfer, ht),
            pick(self.matrix, hm),
            self.full_range,
            self.visible.3,
        );
        color.chroma_siting = self.siting.or(hints.chroma_siting).unwrap_or(ChromaSiting::LEFT);
        color.hdr = self.hdr.or(hints.hdr);
        let buffer = VideoBuffer::Planes { data: Box::new(data), planes: self.planes };
        let mut frame = GpuVideoFrame::new(self.width, self.height, self.format, color, buffer, None);
        frame.visible = self.visible;
        frame.quarter_turns = self.quarter_turns;
        frame.mirrored = self.mirrored;
        frame.display_size = self.display;
        frame.dynamic_hdr = self.dynamic_hdr;
        frame.planes_fit().then_some(frame)
    }
}

/// H.273's ColourPrimaries code point of primaries (what [`VideoColor::from_h273`] reads back as them).
pub(crate) fn primaries_code(p: ColorPrimaries) -> u8 {
    match p {
        ColorPrimaries::Bt709 => 1,
        ColorPrimaries::Bt470M => 4,
        ColorPrimaries::Bt601_625 => 5,
        ColorPrimaries::Bt601_525 => 6,
        ColorPrimaries::Film => 8,
        ColorPrimaries::Bt2020 => 9,
        ColorPrimaries::Xyz => 10,
        ColorPrimaries::DciP3 => 11,
        ColorPrimaries::DisplayP3 => 12,
        ColorPrimaries::Ebu3213 => 22,
    }
}

/// H.273's TransferCharacteristics code point of a transfer (a log curve's, which no code names: SDR's).
pub(crate) fn transfer_code(t: ColorTransfer) -> u8 {
    match t {
        ColorTransfer::Sdr | ColorTransfer::Log(_) => 1,
        ColorTransfer::Pq => 16,
        ColorTransfer::Hlg => 18,
        ColorTransfer::Linear => 8,
        ColorTransfer::Curve(c) => match c {
            SdrCurve::Gamma22 => 4,
            SdrCurve::Gamma28 => 5,
            SdrCurve::Smpte240 => 7,
            SdrCurve::Log100 => 9,
            SdrCurve::Log316 => 10,
            SdrCurve::Xvycc => 11,
            SdrCurve::Bt1361 => 12,
            SdrCurve::Srgb => 13,
            SdrCurve::St428 => 17,
        },
    }
}

/// H.273's MatrixCoefficients code point of a matrix.
pub(crate) fn matrix_code(m: YCbCrMatrix) -> u8 {
    match m {
        YCbCrMatrix::Identity => 0,
        YCbCrMatrix::Bt709 => 1,
        YCbCrMatrix::Fcc => 4,
        YCbCrMatrix::Bt601 => 6,
        YCbCrMatrix::Smpte240 => 7,
        YCbCrMatrix::YCgCo => 8,
        YCbCrMatrix::Bt2020 => 9,
        YCbCrMatrix::Bt2020Constant => 10,
        YCbCrMatrix::St2085 => 11,
        YCbCrMatrix::ChromaticityDerived => 12,
        YCbCrMatrix::ChromaticityDerivedConstant => 13,
        YCbCrMatrix::ICtCp => 14,
        YCbCrMatrix::YCgCoRe => 16,
        YCbCrMatrix::YCgCoRo => 17,
    }
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod worker {
    //! The worker's instance's exports (`kompoz_dw_*`, called by decoder-worker.js only: the page's instance never
    //! calls them) and its imports (`web_dw_*`, media.js giving the page's instance stand-ins it never calls).

    #![allow(unsafe_code)]

    use super::super::ranges::{Got, RangeFile, RangeSource};
    use super::super::software::{codec_string, fit, shrink};
    use super::FrameHeader;
    use kompoz_media_engine::software_video::demux::VideoDemuxer;
    use kompoz_media_engine::software_video::sound::SoundDecoder;
    use kompoz_media_engine::software_video::{
        CodedFrame, CodedSource, DecodedFrame, SoftwareVideoDecoder, SourceNext, VideoCodec,
    };
    use kompoz_media_engine::{SeekMode, VideoBuffer};
    use std::cell::RefCell;
    use std::collections::{HashMap, VecDeque};

    mod imports {
        #[link(wasm_import_module = "kompoz")]
        unsafe extern "C" {
            pub(super) fn web_dw_read(source: u32, at: f64, length: f64) -> i32;
            pub(super) fn web_dw_frame(
                id: u32,
                pts: f64,
                header: *const u8,
                header_length: usize,
                data: *const u8,
                length: usize,
            );
            pub(super) fn web_dw_chunk(id: u32, key: u32, pts: f64, data: *const u8, length: usize);
            pub(super) fn web_dw_reply(data: *const u8, length: usize);
            pub(super) fn web_dw_pcm(id: u32, pts: f64, rate: u32, channels: u32, data: *const f32, length: usize);
        }
    }

    /// How far behind the clock decoding may fall before frames are passed over to the next key frame (the
    /// presenter's).
    const LATE_US: i64 = 500_000;

    /// The source `source`'s bytes at `at` (the worker's synchronous read: a range, the whole file, or nothing).
    fn read(source: u32, at: u64, length: u64) -> Got {
        // SAFETY: plain numbers; the import holds what it read (a flag byte, 0 a range, 1 the whole file; then the
        // bytes) as the glue's result and returns its length (negative: nothing).
        let got = kompoz_web::take_result(unsafe { imports::web_dw_read(source, at as f64, length as f64) });
        match got {
            Some(mut b) if !b.is_empty() => {
                let whole = b.remove(0) == 1;
                if whole { Got::Whole(b) } else { Got::Range(b) }
            }
            _ => Got::Failed,
        }
    }

    /// What the script is told of a stream opened: its codec string, and the container's H.273 colours where it says
    /// them (`codec<TAB>primaries,transfer,matrix`: WebCodecs' configuration's `colorSpace`, and whether its frames
    /// are copied out as planes — an HDR or wide one whose frames tell no colours of their own).
    fn codec_reply(codec: Option<&str>, hints: &kompoz_video::software::StreamHints) -> Vec<u8> {
        let mut text = codec.unwrap_or("").to_string();
        if let Some((p, t, m)) = hints.h273 {
            text.push_str(&format!("\t{p},{t},{m}"));
        }
        text.into_bytes()
    }

    fn reply(bytes: &[u8]) {
        // SAFETY: the import copies the slice's bytes.
        unsafe { imports::web_dw_reply(bytes.as_ptr(), bytes.len()) }
    }

    /// Frames for a stream fed its segments (an adaptive stream's): their frames in order, read as they come.
    #[derive(Default)]
    struct Fed {
        frames: VecDeque<CodedFrame>,
        ended: bool,
    }

    enum Source {
        File(Box<VideoDemuxer>),
        Fed(Fed),
    }

    impl Source {
        fn next(&mut self) -> SourceNext {
            match self {
                Source::File(d) => d.next(),
                Source::Fed(f) => match f.frames.pop_front() {
                    Some(frame) => SourceNext::Frame(frame),
                    None if f.ended => SourceNext::End,
                    None => SourceNext::Pending,
                },
            }
        }

        fn seek(&mut self, us: i64) -> Option<i64> {
            match self {
                Source::File(d) => d.seek(us),
                // (the stream player feeds the segment of the time from now on)
                Source::Fed(f) => {
                    f.frames.clear();
                    f.ended = false;
                    None
                }
            }
        }
    }

    /// A stream the worker decodes.
    struct Stream {
        source: Source,
        /// KompozR's decoder; none while WebCodecs decodes (the coded frames handed to the worker's script) or
        /// before a fed stream's first segment.
        decoder: Option<SoftwareVideoDecoder>,
        webcodecs: bool,
        threads: usize,
        hints: kompoz_video::software::StreamHints,
        /// The codec string WebCodecs takes for it (none: no browser's WebCodecs decodes it).
        codec: Option<String>,
        to_key: bool,
        ended: bool,
        now_us: Option<i64>,
        rate: f64,
        out: Vec<DecodedFrame>,
    }

    /// (stage 18) A sound the worker decodes for the page (its samples sent, the page playing them).
    struct Sound {
        demuxer: Box<VideoDemuxer>,
        decoder: SoundDecoder,
        out: Vec<f32>,
        ended: bool,
    }

    kompoz_runtime::tls::thread_local! {
        static STREAMS: RefCell<HashMap<u32, Stream>> = RefCell::new(HashMap::new());
        static SOUNDS: RefCell<HashMap<u32, Sound>> = RefCell::new(HashMap::new());
        /// The files read, by the script's source (one a file: a media's picture and sound share it), while read.
        static FILES: RefCell<HashMap<u32, std::sync::Weak<std::sync::Mutex<RangeFile>>>> =
            RefCell::new(HashMap::new());
    }

    /// A reader of the script's source `source` (`length` bytes) by ranges: its blocks shared with the other readers
    /// of it (a media's picture and sound read once).
    fn ranged(source: u32, length: f64) -> RangeSource {
        FILES.with(|f| {
            let mut f = f.borrow_mut();
            f.retain(|_, file| file.strong_count() > 0);
            if let Some(reader) = f.get(&source).and_then(RangeSource::of) {
                return reader;
            }
            let reader = RangeSource::new(length.max(0.0) as u64, Box::new(move |at, n| read(source, at, n)));
            f.insert(source, reader.file());
            reader
        })
    }

    /// The worker's instance starts: the glue's runtime (clocks, the panic hook writing to the console).
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_init() {
        kompoz_web::start();
    }

    /// The codec string of a demuxer's video, from its first key frame (it is sought back to the start then).
    fn codec_of(demuxer: &mut VideoDemuxer) -> Option<String> {
        let stream = demuxer.info().video.clone()?;
        let codec = stream.codec?;
        let mut first = Vec::new();
        for _ in 0..8 {
            match demuxer.next() {
                SourceNext::Frame(f) if f.key => {
                    first = f.data;
                    break;
                }
                SourceNext::Frame(_) => continue,
                _ => break,
            }
        }
        demuxer.seek(0);
        codec_string(codec, &stream.config, &first)
    }

    fn decoder_of(
        codec: VideoCodec,
        config: &[u8],
        hints: kompoz_video::software::StreamHints,
        threads: usize,
    ) -> Option<SoftwareVideoDecoder> {
        match SoftwareVideoDecoder::new(codec, config, hints, threads) {
            Ok(d) => Some(d),
            Err(e) => {
                kompoz_web::log(
                    kompoz_web::Level::Warning,
                    &format!("kompoz: media: KompozR's decoder of {codec:?}: {e}"),
                );
                None
            }
        }
    }

    /// Opens stream `id` of the file `source` (the worker's, `length` bytes): 1 if it is one KompozR reads with a
    /// video it decodes or WebCodecs may (its codec string replied: empty where WebCodecs has none), else 0.
    /// `threads`: KompozR's decoders' (0: one).
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_open(id: u32, source: u32, length: f64, threads: u32) -> u32 {
        let ranged = ranged(source, length);
        let Some(mut demuxer) = VideoDemuxer::open(Box::new(ranged)) else { return 0 };
        let Some(stream) = demuxer.info().video.clone() else { return 0 };
        if stream.codec.is_none() {
            return 0;
        }
        let codec_name = codec_of(&mut demuxer);
        reply(&codec_reply(codec_name.as_deref(), &stream.hints));
        STREAMS.with(|s| {
            s.borrow_mut().insert(
                id,
                Stream {
                    source: Source::File(Box::new(demuxer)),
                    decoder: None,
                    webcodecs: false,
                    threads: threads as usize,
                    hints: stream.hints,
                    codec: codec_name,
                    to_key: true,
                    ended: false,
                    now_us: None,
                    rate: 0.0,
                    out: Vec::new(),
                },
            )
        });
        1
    }

    /// Opens stream `id` fed its segments ([`kompoz_dw_feed`]).
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_open_fed(id: u32, threads: u32) {
        STREAMS.with(|s| {
            s.borrow_mut().insert(
                id,
                Stream {
                    source: Source::Fed(Fed::default()),
                    decoder: None,
                    webcodecs: false,
                    threads: threads as usize,
                    hints: Default::default(),
                    codec: None,
                    to_key: true,
                    ended: false,
                    now_us: None,
                    rate: 0.0,
                    out: Vec::new(),
                },
            )
        });
    }

    /// Which decoder decodes stream `id`: WebCodecs' (`webcodecs` 1: its coded frames handed to the script), else
    /// KompozR's (made now). 1 if it can.
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_use(id: u32, webcodecs: u32) -> u32 {
        STREAMS.with(|s| {
            let mut s = s.borrow_mut();
            let Some(st) = s.get_mut(&id) else { return 0 };
            st.webcodecs = webcodecs != 0;
            st.to_key = true;
            if st.webcodecs {
                st.decoder = None;
                return 1;
            }
            if st.decoder.is_some() {
                return 1;
            }
            let Source::File(d) = &st.source else { return 1 };
            let Some(v) = d.info().video.clone() else { return 0 };
            let Some(codec) = v.codec.filter(|c| c.decodes()) else { return 0 };
            st.decoder = decoder_of(codec, &v.config, v.hints, st.threads);
            st.decoder.is_some() as u32
        })
    }

    /// A segment of stream `id`'s (its initialization segment ahead of it: `length` bytes held as the glue's result
    /// by the script): its video's frames queued. `end`: the stream has no more after it. Its codec string replied
    /// (the first segment's: what WebCodecs is asked about). How many frames it had (-1: none read).
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_feed(id: u32, length: i32, end: u32) -> i32 {
        let bytes = kompoz_web::take_result(length).unwrap_or_default();
        STREAMS.with(|s| {
            let mut s = s.borrow_mut();
            let Some(st) = s.get_mut(&id) else { return -1 };
            let Source::Fed(fed) = &mut st.source else { return -1 };
            if end != 0 {
                fed.ended = true;
            }
            if bytes.is_empty() {
                return 0;
            }
            let Some(mut demuxer) = VideoDemuxer::open_bytes(bytes) else { return -1 };
            let Some(v) = demuxer.info().video.clone() else { return -1 };
            if st.codec.is_none() {
                st.hints = v.hints;
                st.codec = codec_of(&mut demuxer);
            }
            reply(&codec_reply(st.codec.as_deref(), &st.hints));
            if !st.webcodecs
                && st.decoder.is_none()
                && let Some(codec) = v.codec.filter(|c| c.decodes())
            {
                st.decoder = decoder_of(codec, &v.config, v.hints, st.threads);
            }
            let Source::Fed(fed) = &mut st.source else { return -1 };
            let mut n = 0;
            while let SourceNext::Frame(f) = demuxer.next() {
                fed.frames.push_back(f);
                n += 1;
            }
            n
        })
    }

    /// Stream `id` to `us`: its decoder forgets the stream, the source to the key frame at or before it (the next
    /// frame read is a key frame). The key frame's time (NaN: not known).
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_seek(id: u32, us: f64) -> f64 {
        STREAMS.with(|s| {
            let mut s = s.borrow_mut();
            let Some(st) = s.get_mut(&id) else { return f64::NAN };
            if let Some(d) = st.decoder.as_mut() {
                d.reset();
            }
            st.out.clear();
            st.to_key = true;
            st.ended = false;
            st.source.seek(us as i64).map_or(f64::NAN, |k| k as f64)
        })
    }

    /// The page's clock as stream `id`'s frames are shown (late frames passed over to the next key frame).
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_clock(id: u32, now_us: f64, rate: f64) {
        STREAMS.with(|s| {
            if let Some(st) = s.borrow_mut().get_mut(&id) {
                st.now_us = now_us.is_finite().then_some(now_us as i64);
                st.rate = rate;
            }
        })
    }

    /// A step of stream `id`'s decoding: a coded frame read and decoded (its frames sent to the script), or handed
    /// to the script's WebCodecs decoder. `ahead`: how many frames wait to be shown (none: a frame far behind the
    /// clock has the frames up to the next key frame passed over). 0: nothing to do now (a fed stream waits for its
    /// next segment), 1: a frame done, 2: the stream's end (every frame sent), 3: no such stream.
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_step(id: u32, ahead: u32) -> u32 {
        STREAMS.with(|s| {
            let mut s = s.borrow_mut();
            let Some(st) = s.get_mut(&id) else { return 3 };
            if st.ended {
                return 2;
            }
            let frame = match st.source.next() {
                SourceNext::Frame(f) => f,
                SourceNext::Pending => return 0,
                SourceNext::End => {
                    if let Some(d) = st.decoder.as_mut() {
                        d.drain(&mut st.out);
                    }
                    send(id, &mut st.out);
                    st.ended = true;
                    return 2;
                }
            };
            if !st.to_key
                && ahead == 0
                && !frame.key
                && let Some(now) = st.now_us
                && st.rate > 0.0
                && frame.pts_us < now - LATE_US
            {
                st.to_key = true;
            }
            if st.to_key {
                if !frame.key {
                    return 1;
                }
                st.to_key = false;
                if let Some(d) = st.decoder.as_mut() {
                    d.reset();
                }
            }
            if st.webcodecs {
                // SAFETY: the import copies the slice's bytes.
                unsafe {
                    imports::web_dw_chunk(
                        id,
                        frame.key as u32,
                        frame.pts_us as f64,
                        frame.data.as_ptr(),
                        frame.data.len(),
                    )
                };
                return 1;
            }
            let Some(d) = st.decoder.as_mut() else { return 1 };
            if let Err(e) = d.decode(&frame.data, frame.pts_us, &mut st.out) {
                kompoz_web::log(kompoz_web::Level::Warning, &format!("kompoz: media: decoder: {e}"));
                st.to_key = true;
            }
            send(id, &mut st.out);
            1
        })
    }

    /// The decoded frames sent to the script (each its header and its planes' bytes), let go of.
    fn send(id: u32, out: &mut Vec<DecodedFrame>) {
        for f in out.drain(..) {
            let Some(header) = FrameHeader::of(&f.frame) else { continue };
            let header = header.encode();
            let VideoBuffer::Planes { data, .. } = &f.frame.buffer else { continue };
            let data: &[u8] = (**data).as_ref();
            // SAFETY: the import copies both slices' bytes.
            unsafe {
                imports::web_dw_frame(id, f.pts_us as f64, header.as_ptr(), header.len(), data.as_ptr(), data.len())
            };
        }
    }

    /// Stream `id` has no more segments (a fed one).
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_end(id: u32) {
        STREAMS.with(|s| {
            if let Some(Stream { source: Source::Fed(f), .. }) = s.borrow_mut().get_mut(&id) {
                f.ended = true;
            }
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_close(id: u32) {
        let stream = STREAMS.with(|s| s.borrow_mut().remove(&id));
        drop(stream);
        let sound = SOUNDS.with(|s| s.borrow_mut().remove(&id));
        drop(sound);
    }

    /// (stage 18) Opens sound `id`: the track `track` (a `SoundStream`'s id) of the file `source` (`length` bytes),
    /// read by ranges, decoded by KompozR's decoders. 1 if it can.
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_sound_open(id: u32, source: u32, length: f64, track: f64) -> u32 {
        let ranged = ranged(source, length);
        let track = track as u64;
        let Some(demuxer) = VideoDemuxer::open_sound(Box::new(ranged), track) else { return 0 };
        let Some(stream) = demuxer.info().sound.iter().find(|s| s.id == track).cloned() else { return 0 };
        let Some(codec) = stream.codec.filter(|c| c.decodes()) else { return 0 };
        let decoder = match SoundDecoder::new(codec, &stream.config, stream.rate, stream.channels) {
            Ok(d) => d,
            Err(e) => {
                kompoz_web::log(kompoz_web::Level::Warning, &format!("kompoz: media: KompozR's sound decoder: {e}"));
                return 0;
            }
        };
        let sound = Sound { demuxer: Box::new(demuxer), decoder, out: Vec::new(), ended: false };
        SOUNDS.with(|s| s.borrow_mut().insert(id, sound));
        1
    }

    /// Sound `id` to `us` (the packet at or before it next; its decoder forgets the stream).
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_sound_seek(id: u32, us: f64) {
        SOUNDS.with(|s| {
            if let Some(sound) = s.borrow_mut().get_mut(&id) {
                sound.demuxer.seek(us.max(0.0) as i64);
                sound.decoder.reset();
                sound.ended = false;
            }
        })
    }

    /// A step of sound `id`'s decoding: a packet read and decoded, its samples (the padding at its end dropped)
    /// sent to the script with its time, the rate and the channels. 0: nothing to do now, 1: a packet done, 2: the
    /// stream's end, 3: no such sound.
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_sound_step(id: u32) -> u32 {
        SOUNDS.with(|s| {
            let mut s = s.borrow_mut();
            let Some(sound) = s.get_mut(&id) else { return 3 };
            if sound.ended {
                return 2;
            }
            let frame = match sound.demuxer.next() {
                SourceNext::Frame(f) => f,
                SourceNext::Pending => return 0,
                SourceNext::End => {
                    sound.ended = true;
                    return 2;
                }
            };
            sound.out.clear();
            let frames = match sound.decoder.decode(&frame.data, &mut sound.out) {
                Ok(n) => n,
                Err(e) => {
                    kompoz_web::log(kompoz_web::Level::Warning, &format!("kompoz: media: sound decoder: {e}"));
                    return 1;
                }
            };
            let (rate, channels) = (sound.decoder.sample_rate(), sound.decoder.channels().max(1));
            let discard =
                ((sound.demuxer.discard_us() * i64::from(rate) + 500_000) / 1_000_000).clamp(0, frames as i64);
            let frames = frames - discard as usize;
            if frames == 0 || rate == 0 {
                return 1;
            }
            let samples = &sound.out[..frames * channels];
            // SAFETY: the import copies the slice's samples.
            unsafe {
                imports::web_dw_pcm(id, frame.pts_us as f64, rate, channels as u32, samples.as_ptr(), samples.len())
            };
            1
        })
    }

    /// The frame at `us` of the file `source` (`length` bytes; `sync` 1: its key frame nearest `us`) decoded by
    /// KompozR's decoders, fitted to `max` (a thumbnail): replied as its width and height (u32 each) and RGBA. 1 if
    /// there is one.
    #[unsafe(no_mangle)]
    pub extern "C" fn kompoz_dw_thumbnail(source: u32, length: f64, us: f64, max: u32, sync: u32) -> u32 {
        let ranged = ranged(source, length);
        let mode = if sync != 0 { SeekMode::CLOSEST_SYNC } else { SeekMode::EXACT };
        let Some(frame) = kompoz_media_engine::software_video::decode_frame(Box::new(ranged), us as i64, mode) else {
            return 0;
        };
        let (w, h) = fit(frame.width, frame.height, max as i32);
        let rgba = if (w, h) == (frame.width, frame.height) {
            frame.rgba
        } else {
            shrink(&frame.rgba, frame.width, frame.height, w, h)
        };
        let mut out = Vec::with_capacity(8 + rgba.len());
        out.extend((w as u32).to_le_bytes());
        out.extend((h as u32).to_le_bytes());
        out.extend(rgba);
        reply(&out);
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> FrameHeader {
        FrameHeader {
            format: VideoPixelFormat::I010,
            width: 1920,
            height: 1088,
            visible: (0, 0, 1920, 1080),
            quarter_turns: 1,
            mirrored: true,
            display: (1080, 1920),
            primaries: 9,
            transfer: 16,
            matrix: 9,
            full_range: false,
            siting: Some(ChromaSiting::TOP_LEFT),
            hdr: Some(HdrMetadata {
                red: (0.708, 0.292),
                green: (0.17, 0.797),
                blue: (0.131, 0.046),
                white: (0.3127, 0.329),
                max_mastering_luminance: 1000.0,
                min_mastering_luminance: 0.0001,
                max_content_light_level: 1000.0,
                max_frame_average_light_level: 400.0,
            }),
            dynamic_hdr: Some(DynamicHdr {
                scene_peak_nits: 800.0,
                scene_average_nits: 120.0,
                target_display_nits: 1000.0,
            }),
            planes: vec![
                PlaneLayout { offset: 0, stride: 3840 },
                PlaneLayout { offset: 3840 * 1088, stride: 1920 },
                PlaneLayout { offset: 3840 * 1088 + 1920 * 544, stride: 1920 },
            ],
        }
    }

    #[test]
    fn a_frames_description_goes_and_comes_back() {
        let h = header();
        let bytes = h.encode();
        assert_eq!(bytes.len(), FIXED + 8 * 3);
        assert_eq!(FrameHeader::decode(&bytes), Some(h.clone()));
        let plain = FrameHeader { hdr: None, dynamic_hdr: None, siting: None, ..h };
        assert_eq!(FrameHeader::decode(&plain.encode()), Some(plain));
        assert_eq!(FrameHeader::decode(&[2, 0, 0]), None);
        assert_eq!(FrameHeader::decode(&bytes[..40]), None);
    }

    #[test]
    fn colours_are_the_frames_after_the_trip() {
        // (every colour a decoder makes from code points comes back the same from its codes)
        for p in [1, 4, 5, 6, 8, 9, 10, 11, 12, 22] {
            for t in [1, 4, 5, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18] {
                for m in [0, 1, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 16, 17] {
                    let c = VideoColor::from_h273(p, t, m, true, 1080);
                    let again = VideoColor::from_h273(
                        primaries_code(c.primaries),
                        transfer_code(c.transfer),
                        matrix_code(c.matrix),
                        true,
                        1080,
                    );
                    assert_eq!(c, again, "{p} {t} {m}");
                }
            }
        }
    }

    #[test]
    fn a_frame_of_planes_is_made_with_the_streams_hints() {
        let w = 4;
        let h = 2;
        let header = FrameHeader {
            format: VideoPixelFormat::I420,
            width: w,
            height: h,
            visible: (0, 0, w, h),
            quarter_turns: 0,
            mirrored: false,
            display: (w, h),
            primaries: 2,
            transfer: 2,
            matrix: 2,
            full_range: false,
            siting: None,
            hdr: None,
            dynamic_hdr: None,
            planes: vec![
                PlaneLayout { offset: 0, stride: 4 },
                PlaneLayout { offset: 8, stride: 2 },
                PlaneLayout { offset: 10, stride: 2 },
            ],
        };
        let hints = StreamHints { h273: Some((9, 16, 9)), ..Default::default() };
        let frame = header.clone().into_frame(vec![0; 12], &hints).expect("fits");
        assert_eq!(frame.color.transfer, ColorTransfer::Pq);
        assert_eq!(frame.color.primaries, ColorPrimaries::Bt2020);
        assert_eq!(frame.color.matrix, YCbCrMatrix::Bt2020);
        // (too few bytes: none)
        assert!(header.into_frame(vec![0; 11], &hints).is_none());
    }
}
