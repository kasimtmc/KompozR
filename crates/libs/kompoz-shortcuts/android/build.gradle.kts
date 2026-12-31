// KompozR's pinned shortcuts on Android (kompoz-shortcuts' Android half): KompozShortcuts, ShortcutManager's pinned
// shortcuts. A module of its own beside the crate: an app's Gradle project includes it as `:kompoz-shortcuts` where
// its build has the crate.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.shortcuts"
    compileSdk {
        version = release(36)
    }

    defaultConfig {
        minSdk = 29
        // The native is registered by name from the app's library (RegisterNatives): R8 keeps these classes'.
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    // KompozR's core module, the app's always: its public API (KompozRuntime's context and activity).
    compileOnly(project(":kompoz"))
}
