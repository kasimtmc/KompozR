// HLS for KompozR's media engine on Android (kompoz-media-hls's Android half): Media3's HLS module, found by ExoPlayer's
// DefaultMediaSourceFactory and DefaultDownloaderFactory on the classpath (Nucleus's media-hls; Media3's own pattern).
// A module of its own so that an app playing no HLS carries none of it: an app's Gradle project includes it as
// `:kompoz-media-hls` beside `:kompoz-media-exoplayer` (the showcase's settings.gradle.kts, what `cargo xtask new
// --android` writes); without it, opening an `.m3u8` fails saying the app has no HLS.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.media.hls"
    compileSdk {
        version = release(36)
    }

    defaultConfig {
        minSdk = 29
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    api("androidx.media3:media3-exoplayer-hls:1.11.1")
}
