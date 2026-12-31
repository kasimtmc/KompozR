// KompozR's content picker on Android (kompoz-content-picker's Android half): KompozContentPickerActivity, the
// activity other apps' GET_CONTENT and OPEN_DOCUMENT requests start, and its native side. A module of its own beside
// the crate, so that an app without it is offered to no app: an app's Gradle project includes it as
// `:kompoz-content-picker` where its build has the crate.

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.content.picker"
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
    // KompozR's core module, the app's always: its public API (KompozActivity, KompozRuntime, KompozFileProvider).
    compileOnly(project(":kompoz"))
}
