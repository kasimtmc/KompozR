// KompozR's own media engine on Android (kompoz-media's android/mediacodec's Java side): KompozMediaCodecSupport —
// a `content://` URI's descriptor, HTTP reads, the audio focus, the device's decoders asked about. No AndroidX and no
// Media3: an app with the media library and nothing else ships only this (stage 20: ExoPlayer is the
// kompoz-media-exoplayer library's, `:kompoz-media-exoplayer`). An app's Gradle project includes it as
// `:kompoz-media` (examples/showcase/android's settings.gradle.kts, what `cargo xtask new --android` writes); without
// it `content://` media and the audio focus are off, as the log says.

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
    // (stage 20) KompozR's core module, the app's always: KompozMediaCodecSupport reads the application's context
    // through its KompozRuntime.
    compileOnly(project(":kompoz"))
}
