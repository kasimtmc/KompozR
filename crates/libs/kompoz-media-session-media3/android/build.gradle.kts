// KompozR's media session on Android through Media3 (kompoz-media-session-media3's module, which kompoz-media-session's
// `media3` feature adds: android/session.rs's Kotlin half then): Media3's MediaLibrarySession with the app's browsable
// library (KompozMediaSession, KompozMediaLibrary, LibraryNode), the playback service publishing it
// (KompozPlaybackService: the media notification, background playback, Android Auto, Wear OS, the system's playback
// resumption), the artwork provider and the library's check. A module of its own so that an app without it carries
// no AndroidX (stage 21: its media session is then `:kompoz-media-session`'s, the framework's): an app's Gradle
// project includes it as `:kompoz-media-session-media3`, as cargo says the app links this crate (the showcase's
// settings.gradle.kts, what `cargo xtask new --android` writes). It plays through any engine (its player mirrors the
// app's playback); only the playback resumption with the app's process gone plays through an ExoPlayer of the
// service's own.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.media.session.media3"
    compileSdk {
        version = release(36)
    }

    defaultConfig {
        minSdk = 29
        // The natives are registered by name from the app's library (RegisterNatives): R8 keeps these classes'.
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    // (stage 20) KompozR's core module, the app's always: KompozArtworkProvider starts the app's library through its
    // KompozRuntime (a process started for a browser) and downloads a URL's artwork through the core HTTP layer.
    compileOnly(project(":kompoz"))
    // (stage 21) The framework session's module, always beside this one (kompoz-media-session's own): a dependency
    // of this one, so that this manifest's removal of its service applies to it (a manifest's markers act on those
    // merged below it); its classes not used.
    implementation(project(":kompoz-media-session"))
    // Media3's session (MediaLibraryService, MediaLibrarySession, its media button receiver) and ExoPlayer (the
    // service's own player for the playback resumption).
    implementation("androidx.media3:media3-exoplayer:1.11.1")
    implementation("androidx.media3:media3-session:1.11.1")
}
