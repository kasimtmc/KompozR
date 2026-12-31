// KompozR's media session on Android without AndroidX (stage 21; kompoz-media-session's android/session.rs's Kotlin
// half where the app hasn't Media3's, `:kompoz-media-session-media3`): the framework's own
// android.media.session.MediaSession (KompozPlatformMediaSession) — the lock screen, the quick settings' media
// controls, headsets' and Bluetooth's buttons — with a Notification.MediaStyle notification posted by a foreground
// service of type mediaPlayback while it plays (KompozMediaPlaybackService). A module of its own so that an app
// without the media session carries none of it: an app's Gradle project includes it as `:kompoz-media-session` (the
// showcase's settings.gradle.kts, what `cargo xtask new --android` writes). It plays through any engine (it mirrors
// the app's playback); KompozR's own MediaCodec engine needs nothing else.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.media.session"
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
    // KompozR's core module, the app's always (what every library's module compiles against); nothing else: the
    // framework's media session and notifications are Android's own.
    compileOnly(project(":kompoz"))

    // What the session shows, decided in plain Kotlin (KompozPlatformSessionRules), tested on the host:
    // `testDebugUnitTest`.
    testImplementation("junit:junit:4.13.2")
}
