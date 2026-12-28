// KompozR's picture-in-picture on Android (kompoz-pip's Android half): KompozPip, the activity into the system's
// picture-in-picture window with its parameters and actions. A module of its own beside the crate, so that an app
// without it carries none of it: an app's Gradle project includes it as `:kompoz-pip` (what `cargo xtask new
// --android` writes). (Whether the activity is in it, and its actions' presses, are told the app by the core.)

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.pip"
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
