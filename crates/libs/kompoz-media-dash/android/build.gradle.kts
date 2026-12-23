// MPEG-DASH for KompozR's media engine on Android (kompoz-media-dash's Android half): Media3's DASH module, found by
// ExoPlayer's DefaultMediaSourceFactory and DefaultDownloaderFactory on the classpath (Nucleus's media-dash; Media3's
// own pattern). A module of its own so that an app playing no DASH carries none of it: an app's Gradle project
// includes it as `:kompoz-media-dash` beside `:kompoz-media-exoplayer` (the showcase's settings.gradle.kts, what
// `cargo xtask new --android` writes); without it, opening an `.mpd` fails saying the app has no DASH.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.media.dash"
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
    api("androidx.media3:media3-exoplayer-dash:1.11.1")
}
