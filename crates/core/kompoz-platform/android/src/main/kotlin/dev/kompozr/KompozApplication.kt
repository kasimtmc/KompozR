package dev.kompozr

import android.app.Application

/**
 * (stage 19) An application whose process starts KompozR at once ([KompozRuntime.ensureStarted]), before any of its
 * components: the app's process hook (`android_app!`'s `process = …`) runs then, whatever the process was started
 * for. Optional: an app without it starts KompozR as its activity, service or the notifications' receiver needs it.
 * Named in the manifest (`<application android:name="dev.kompozr.KompozApplication">`), or extended by the app's own.
 */
open class KompozApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        KompozRuntime.ensureStarted(this)
    }
}
