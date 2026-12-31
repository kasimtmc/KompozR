//! (stage 21) KompozR's media session on Android through Media3: the `:kompoz-media-session-media3` Gradle module this
//! crate carries (its `android/` folder), which kompoz-media-session's `media3` feature adds to an app — Media3's
//! `MediaLibrarySession` (KompozMediaSession, KompozMediaLibrary, LibraryNode) with Media3's media notification, the
//! app's browsable library for Android Auto, Android Automotive, Wear OS and the system's playback resumption (its
//! playback service, KompozPlaybackService, and Media3's media button receiver), and the artwork provider those
//! browsers read the library's pictures through.
//!
//! Its Rust is kompoz-media-session's (its android/session.rs finds these classes as the app's library loads and
//! uses them before the framework's own session, `:kompoz-media-session`'s KompozPlatformMediaSession, whose service
//! this module's manifest removes). Without the feature an app carries no AndroidX: its session is the framework's
//! (`android.media.session.MediaSession`), with no browsable library (docs/limits.md).
//!
//! The umbrella's `media-exoplayer` feature turns it on where the app has the media session (`media-control`):
//! ExoPlayer is Media3's already; `media-session-media3` turns it on for KompozR's own engine.
