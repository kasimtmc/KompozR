// KompozR's sound output on Android (kompoz-audio's Android half): KompozAudioDevices, AudioManager's output devices,
// their changes (an AudioDeviceCallback) and Android 14's preferred mixer attributes. The sound itself is AAudio's,
// from Rust; this module is only the devices'. A module of its own beside the crate, so that an app without
// kompoz-audio carries none of it: an app's Gradle project includes it as `:kompoz-audio` (the showcase's
// settings.gradle.kts, what `cargo xtask new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.audio"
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
    // KompozR's core module, the app's always: its public API (KompozRuntime's context …).
    compileOnly(project(":kompoz"))
}
