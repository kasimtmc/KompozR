// KompozR's notifications on Android (kompoz-notifications' Android half): KompozNotifications, its buttons' receiver,
// the long jobs' foreground service and the notification's small icon. A module of its own beside the crate, so that
// an app without notifications carries none of it (nor POST_NOTIFICATIONS and the foreground service's permissions):
// an app's Gradle project includes it as `:kompoz-notifications` (the showcase's settings.gradle.kts, what
// `cargo xtask new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.notifications"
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
