// KompozR's "set as wallpaper" on Android (kompoz-wallpaper's Android half): KompozWallpaper, WallpaperManager's
// home and lock screen pictures. A module of its own beside the crate, so that an app without it carries none of it
// (nor its SET_WALLPAPER permission): an app's Gradle project includes it as `:kompoz-wallpaper` (the showcase's
// settings.gradle.kts, what `cargo xtask new --android` writes).

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.wallpaper"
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
    // KompozR's core module, the app's always: its public API (KompozRuntime's context).
    compileOnly(project(":kompoz"))
}
