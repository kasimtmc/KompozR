// Microsoft Smooth Streaming for KompozR's media engine on Android (kompoz-media-smoothstreaming's Android half):
// Media3's Smooth Streaming module, found by ExoPlayer's DefaultMediaSourceFactory and DefaultDownloaderFactory on the
// classpath (Nucleus's media-smoothstreaming; Media3's own pattern). A module of its own so that an app playing no
// Smooth Streaming carries none of it: an app's Gradle project includes it as `:kompoz-media-smoothstreaming` beside
// `:kompoz-media-exoplayer` (the showcase's settings.gradle.kts, what `cargo xtask new --android` writes); without it,
// opening an `.ism/Manifest` fails saying the app has no Smooth Streaming.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.media.smoothstreaming"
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
    api("androidx.media3:media3-exoplayer-smoothstreaming:1.11.1")
}
