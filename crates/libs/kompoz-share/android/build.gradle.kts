// KompozR's sharing on Android (kompoz-share's Android half): KompozShare, the ACTION_SEND / ACTION_SEND_MULTIPLE
// intent of the files (KompozR's file provider's content:// URIs, read permission granted) and texts, and the system's
// chooser. A module of its own beside the crate, so that an app without sharing carries none of it: an app's Gradle
// project includes it as `:kompoz-share` (the showcase's settings.gradle.kts, what `cargo xtask new --android`
// writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.share"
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
    // KompozR's core module, the app's always: its public API (KompozRuntime's context and activity, its file
    // provider's URIs).
    compileOnly(project(":kompoz"))

    // The format of what crosses JNI (KompozShareWire: plain Kotlin) tested on the host: `testDebugUnitTest`.
    testImplementation("junit:junit:4.13.2")
}
