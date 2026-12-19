// KompozR's secret store on Android (kompoz-secrets's Android half): KompozSecrets, each secret a file of the app's
// encrypted with a key the Android Keystore keeps. A module of its own beside the crate, so that an app without the
// secret store carries none of it: an app's Gradle project includes it as `:kompoz-secrets` (the showcase's
// settings.gradle.kts, what `cargo xtask new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.secrets"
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
