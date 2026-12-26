// KompozR's wallpaper colors on Android (kompoz-wallpaper-color-scheme's Android half): KompozWallpaperColorScheme, the
// wallpaper's colors as WallpaperManager picks them, followed. A module of its own beside the crate, so that an app
// without them carries none of it: an app's Gradle project includes it as `:kompoz-wallpaper-color-scheme` (what
// `cargo xtask new --android` writes). (The system's own colors, Android 12's, are the core's.)

plugins {
    id("com.android.library")
}

android {
    namespace = "dev.kompozr.wallpaper.color.scheme"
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
