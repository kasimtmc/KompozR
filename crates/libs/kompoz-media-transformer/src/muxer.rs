//! (stage 20) What writes an export (Media3's `Muxer.Factory`, `Transformer.Builder.setMuxerFactory`): an MP4 file
//! ([`InAppMp4Muxer`], the default), or fragmented MP4 ([`InAppFragmentedMp4Muxer`]) written piece by piece as the
//! export goes — to the file, and/or to a stream of the app's ([`Transformer::start_to_stream`]), so what is
//! written can be sent at once (a preview streamed over HTTP while it is made).
//!
//! ```ignore
//! let transformer = Transformer::Builder()
//!     .set_muxer_factory(InAppFragmentedMp4Muxer::Factory(1_000))
//!     .add_listener(listener)
//!     .build();
//! // each piece (the initialization segment, then each fragment) written whole and flushed as it is made
//! transformer.start_to_stream(composition, socket);
//! ```
//!
//! KompozR's muxers are the platform's (as its encoders are): Linux's and Android's fragments are KompozR's own muxer's
//! (kompoz-media-engine's `FragmentedMp4Muxer`, as Media3's is its own), Windows' Media Foundation's fragmented MP4
//! sink, macOS' AVAssetWriter's segments; an app doesn't make one of its own.
//!
//! [`Transformer::start_to_stream`]: crate::Transformer::start_to_stream

/// Media3's `Muxer.Factory`: what an export is written by, given to
/// [`set_muxer_factory`](crate::TransformerBuilder::set_muxer_factory) ([`InAppMp4Muxer::Factory`],
/// [`InAppFragmentedMp4Muxer::Factory`]; KompozR's muxers are the platform's: an app doesn't make one).
pub trait MuxerFactory: sealed::Sealed + std::fmt::Debug {
    /// The fragments' duration (µs) where it writes fragmented MP4, none for an MP4 file.
    fn fragment_duration_us(&self) -> Option<i64>;
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::InAppMp4MuxerFactory {}
    impl Sealed for super::InAppFragmentedMp4MuxerFactory {}
}

/// Media3's `InAppMp4Muxer`: an MP4 file, its index written as the export ends (the default; the platform's muxer
/// writes it: Android's MediaMuxer, GStreamer's mp4mux, Media Foundation's MP4 sink, AVAssetWriter).
#[derive(Clone, Copy, Debug)]
pub struct InAppMp4Muxer;

impl InAppMp4Muxer {
    /// Kotlin: `InAppMp4Muxer.Factory()`
    #[allow(non_snake_case)]
    pub fn Factory() -> InAppMp4MuxerFactory {
        InAppMp4MuxerFactory
    }
}

/// Media3's `InAppMp4Muxer.Factory`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InAppMp4MuxerFactory;

impl MuxerFactory for InAppMp4MuxerFactory {
    fn fragment_duration_us(&self) -> Option<i64> {
        None
    }
}

/// Media3's `InAppFragmentedMp4Muxer`: fragmented MP4 (ISO 14496-12's movie fragments, as CMAF and HLS's fMP4 hold
/// them), written as the export goes: the initialization segment (`ftyp`, `moov`), then fragments (`moof`, `mdat`)
/// of at least the fragment duration, each starting at a key frame (the video encoded with a key frame each
/// fragment duration). A player reads the file or stream as it grows; it has no index of its fragments (a player
/// seeks in it once it has it all, or the app starts another export from where it is asked:
/// `ClippingConfiguration`'s start, which starts from the key frame before it).
#[derive(Clone, Copy, Debug)]
pub struct InAppFragmentedMp4Muxer;

impl InAppFragmentedMp4Muxer {
    /// Media3's `FragmentedMp4Muxer.DEFAULT_FRAGMENT_DURATION_MS`: what a factory without a duration takes.
    pub const DEFAULT_FRAGMENT_DURATION_MS: i64 = 2_000;

    /// Fragments of `fragment_duration_ms` ([`TIME_UNSET`](crate::TIME_UNSET), Media3's `C.TIME_UNSET`, or 0 or less:
    /// the default, 2 s).
    ///
    /// Kotlin: `InAppFragmentedMp4Muxer.Factory(fragmentDurationMs: Long = TIME_UNSET)`
    #[allow(non_snake_case)]
    pub fn Factory(fragment_duration_ms: i64) -> InAppFragmentedMp4MuxerFactory {
        InAppFragmentedMp4MuxerFactory {
            fragment_duration_ms: if fragment_duration_ms > 0 {
                fragment_duration_ms
            } else {
                InAppFragmentedMp4Muxer::DEFAULT_FRAGMENT_DURATION_MS
            },
        }
    }
}

/// Media3's `InAppFragmentedMp4Muxer.Factory`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InAppFragmentedMp4MuxerFactory {
    /// The fragments' duration (ms).
    pub fragment_duration_ms: i64,
}

impl Default for InAppFragmentedMp4MuxerFactory {
    fn default() -> InAppFragmentedMp4MuxerFactory {
        InAppFragmentedMp4Muxer::Factory(InAppFragmentedMp4Muxer::DEFAULT_FRAGMENT_DURATION_MS)
    }
}

impl MuxerFactory for InAppFragmentedMp4MuxerFactory {
    fn fragment_duration_us(&self) -> Option<i64> {
        Some(self.fragment_duration_ms.saturating_mul(1000))
    }
}
