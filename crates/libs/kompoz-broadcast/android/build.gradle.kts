// KompozR's broadcast receivers on Android (kompoz-broadcast's Android half): KompozBroadcasts, a BroadcastReceiver
// registered with the app's context for each receiver the app's Rust registers, its onReceive answered by the Rust
// receiver there and then. A module of its own beside the crate, so that an app without broadcast receivers carries
// none of it: an app's Gradle project includes it as `:kompoz-broadcast` (the showcase's settings.gradle.kts, what
// `cargo xtask new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.broadcast"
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
    // kompoz-intent's module (the crate's dependency, so an app with this module has it): KompozIntentWire's
    // intents and filters, KompozIntents' reading of an android.content.Intent.
    compileOnly(project(":kompoz-intent"))

    // The format of what crosses JNI (KompozBroadcastWire: plain Kotlin, on the core's KompozBundleWire) tested on the
    // host: `testDebugUnitTest`, with the core module's classes (compileOnly isn't on the tests' classpath).
    testImplementation(project(":kompoz"))
    testImplementation(project(":kompoz-intent"))
    testImplementation("junit:junit:4.13.2")
}
