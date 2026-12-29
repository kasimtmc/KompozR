// KompozR's app updater on Android (kompoz-updater's Android half): KompozUpdater, the APK's install through the
// system's PackageInstaller, and its receiver. A module of its own beside the crate, so that an app without the
// updater carries none of it (nor REQUEST_INSTALL_PACKAGES, which Google Play restricts: a store flavor builds
// without the `updater` feature): an app's Gradle project includes it as `:kompoz-updater` (the showcase's
// settings.gradle.kts, what `kompoz new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.updater"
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
