// Media3's ExoPlayer as KompozR's media engine on Android (kompoz-media-exoplayer's android/player.rs's Kotlin half):
// one player per opened source, its frames drawn into RGBA or handed over as hardware buffers for KompozR to draw,
// KompozR's own decoders as its renderers, the offline downloads. A module of its own (stage 20) so that an app with
// the media library but without ExoPlayer carries no AndroidX and no Media3 (kompoz-media's own MediaCodec engine
// plays there): an app's Gradle project includes it as `:kompoz-media-exoplayer` (the showcase's
// settings.gradle.kts, what `cargo xtask new --android` writes); without it the MediaCodec engine plays.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.media.exoplayer"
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
    // ExoPlayer, its HTTP and file sources and its disk cache (the media's database): progressive media (MP4,
    // Matroska/WebM, Ogg, MP3, FLAC, WAV, …) as Android's decoders play them; the adaptive streams' modules
    // (`:kompoz-media-hls`, `-dash`, `-smoothstreaming`) add their formats beside it.
    implementation("androidx.media3:media3-exoplayer:1.11.1")
    implementation("androidx.media3:media3-datasource:1.11.1")
    implementation("androidx.media3:media3-database:1.11.1")

    // (stage 18) The players' lifecycle (KompozPlayerHandover: plain Kotlin) tested on the host: `testDebugUnitTest`.
    testImplementation("junit:junit:4.13.2")
}
