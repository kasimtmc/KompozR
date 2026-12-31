//! (stage 18) KompozR's threaded decoding module on the web: the decoding worker's side of kompoz-media's web
//! engines (its `kompoz_dw_*` exports, the decoders) and kompoz-thread's threads (`kompoz_thread_*`), built for
//! wasm32 with shared memory (`+atomics,+bulk-memory`: `kompoz web build --threads` puts it beside the
//! app's module as `decoder-threads.wasm`).
//!
//! The page's decoding worker loads it where the page is cross-origin isolated (`crossOriginIsolated`: served with
//! `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`), and then decodes AV1
//! and VP9 on several threads — Web Workers over the module's one memory; elsewhere it instantiates the app's own
//! module, decoding on its one thread. The app's module isn't built with shared memory: on the page's thread a
//! wait (a lock taken by another thread) would trap.

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
extern crate kompoz_media;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
extern crate kompoz_media_engine;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
extern crate kompoz_thread;

// (stage 20) The codec libraries the module was built with (the app's), anchored: the worker finds them through their
// linked section, as the app's module does.
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-av1"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_av1);
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-vpx"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_vpx);
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-theora"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_theora);
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-opus"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_opus);
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-vorbis"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_vorbis);
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-flac"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_flac);
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-mp3"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_mp3);
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-alac"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_alac);
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-wavpack"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_wavpack);
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-ape"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_ape);
#[cfg(all(target_family = "wasm", target_os = "unknown", feature = "kompoz-media-codec-dsd"))]
kompoz_media_codec::link_codecs!(kompoz_media_codec_dsd);
