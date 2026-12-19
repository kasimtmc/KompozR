// KompozR's haptics engine on Android (kompoz-haptics's Android half): KompozHaptics, the device's vibrator for
// HapticEngine's effects and patterns. A module of its own beside the crate, so that an app without the engine carries
// none of it: an app's Gradle project includes it as `:kompoz-haptics` (the showcase's settings.gradle.kts, what
// `cargo xtask new --android` writes). (LocalHapticFeedback, the system's own feedback by its meaning, is the core's.)

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.haptics"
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
    // KompozR's core module, the app's always: its public API (KompozRuntime's context and activity …).
    compileOnly(project(":kompoz"))
}
