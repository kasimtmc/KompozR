// KompozR's intents on Android (kompoz-intent's Android half): KompozIntents, another app's activity started or
// resolved by an intent, and KompozIntentWire, the records an intent and a filter cross JNI as (kompoz-broadcast's
// module builds on them). A module of its own beside the crate, so that an app without intents carries none of it:
// an app's Gradle project includes it as `:kompoz-intent` (the showcase's settings.gradle.kts, what
// `cargo xtask new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.intent"
    compileSdk {
        version = release(36)
    }

    defaultConfig {
        minSdk = 29
        // The natives' classes are found by name from the app's library (FindClass): R8 keeps these classes'.
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    // KompozR's core module, the app's always: its public API (KompozRuntime's context, its file provider, the
    // bundles' format …).
    compileOnly(project(":kompoz"))

    // The format of what crosses JNI (KompozIntentWire: plain Kotlin, on the core's KompozBundleWire) tested on the
    // host: `testDebugUnitTest`, with the core module's classes (compileOnly isn't on the tests' classpath).
    testImplementation(project(":kompoz"))
    testImplementation("junit:junit:4.13.2")
}
