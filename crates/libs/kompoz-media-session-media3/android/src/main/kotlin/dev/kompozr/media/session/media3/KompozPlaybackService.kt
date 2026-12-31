package dev.kompozr.media.session.media3

import android.content.Intent
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession

/**
 * The app's media session published to the system (Nucleus's NucleusPlaybackService, Media3's
 * [MediaLibraryService]): the media notification — Media3's own, its buttons the session's commands — and playback
 * going on in the background (a foreground service of type `mediaPlayback` while the session plays, which Media3
 * starts and leaves), and the app's library for the system's media browsers: Android Auto, Android Automotive, Wear
 * OS, the system's playback resumption ([KompozMediaLibrary]).
 *
 * Declared by `:kompoz-media-session`'s manifest (merged into the app's, with the foreground service permissions),
 * exported with Media3's and the framework's browser service actions, as browsers in other apps find it; an app opts
 * into Android Auto with one meta-data line of its own (docs/limits.md).
 */
@OptIn(UnstableApi::class)
class KompozPlaybackService : MediaLibraryService() {
    override fun onCreate() {
        super.onCreate()
        // (an idle session, nothing to play, shows no notification)
        setShowNotificationForIdlePlayer(SHOW_NOTIFICATION_FOR_IDLE_PLAYER_NEVER)
        KompozMediaLibrary.serviceCreated(this)
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession =
        KompozMediaLibrary.sessionForService()

    /** The app gone from the recent apps: the service goes too unless something plays. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        if (!KompozMediaLibrary.playing()) stopSelf()
    }

    override fun onDestroy() {
        KompozMediaLibrary.serviceDestroyed(this)
        super.onDestroy()
    }

    /** The app left: the service stays only while a browser is bound or something plays. */
    internal fun stopWhenIdle() {
        if (!isPlaybackOngoing) stopSelf()
    }
}
