// KompozR's PDF pages on Android (kompoz-pdf's Android half): KompozPdf, Android's PdfRenderer. A module of its own
// beside the crate, so that an app without PDF pages carries none of it: an app's Gradle project includes it as
// `:kompoz-pdf` (the showcase's settings.gradle.kts, what `cargo xtask new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.pdf"
    compileSdk {
        version = release(36)
    }

    defaultConfig {
        minSdk = 29
        // The class is found by name from the app's library (FindClass): R8 keeps it and its methods.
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
