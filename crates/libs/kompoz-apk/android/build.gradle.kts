// KompozR's APK files on Android (kompoz-apk's Android half): KompozApk, an APK's details read through
// PackageManager. A module of its own beside the crate (no permission of its own; the install's is
// :kompoz-package-installer's, with the crate's feature `install`): an app's Gradle project includes it as
// `:kompoz-apk` where its build has the crate.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.apk"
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
