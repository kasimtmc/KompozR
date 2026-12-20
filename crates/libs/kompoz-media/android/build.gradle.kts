// KompozR's media engine on Android (kompoz-media's android/player.rs's Kotlin half): Media3's ExoPlayer,
// one player per opened source, its frames drawn into RGBA for KompozR to draw. A module of its own beside `:kompoz`,
// so that an app without media carries no ExoPlayer: an app's Gradle project includes it as `:kompoz-media`
// (examples/showcase/android's settings.gradle.kts, what `cargo xtask new --android` writes); without it opening a
// media says the engine isn't in the app.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.media"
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
    // (stage 20) KompozR's core module, the app's always: KompozMediaCodecSupport (the NDK MediaCodec engine's Java
    // side, here since media left the core) reads `content://` media through its KompozContent.
    compileOnly(project(":kompoz"))
    // ExoPlayer, its HTTP and file sources and its disk cache (the media's database): progressive media (MP4,
    // Matroska/WebM, Ogg, MP3, FLAC, WAV, …) as Android's decoders play them.
    implementation("androidx.media3:media3-exoplayer:1.11.1")
    implementation("androidx.media3:media3-datasource:1.11.1")
    implementation("androidx.media3:media3-database:1.11.1")
    implementation("androidx.media3:media3-session:1.11.1")

    // (stage 18) The players' lifecycle (KompozPlayerHandover: plain Kotlin) tested on the host: `testDebugUnitTest`.
    testImplementation("junit:junit:4.13.2")
}
