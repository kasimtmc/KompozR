package dev.kompozr.media.session

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.session.MediaSession
import android.os.IBinder

/**
 * The framework session's media notification and background playback (stage 21; `:kompoz-media-session`'s, without
 * AndroidX): a [Notification.MediaStyle] notification of the session's token — the lock screen's and the quick
 * settings' media controls, its buttons previous, play or pause and next sending the session's commands —, posted by
 * this service as a foreground service of type `mediaPlayback` while the session plays (the app's playback goes on in
 * the background), left as a plain notification while it is paused (play from it again), gone with the session.
 *
 * Declared by `:kompoz-media-session`'s manifest (merged into the app's, with the foreground service permissions),
 * not exported; removed by `:kompoz-media-session-media3`'s, whose Media3 service is the session's there.
 */
class KompozMediaPlaybackService : Service() {
    override fun onCreate() {
        super.onCreate()
        running = this
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(
        intent: Intent?,
        flags: Int,
        startId: Int,
    ): Int {
        when (intent?.action) {
            null -> foreground()
            else -> command(intent.action)?.let { KompozPlatformSessions.command(it) }
        }
        return START_NOT_STICKY
    }

    /** The app gone from the recent apps: the service goes too unless something plays. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        if (KompozPlatformSessions.shown?.playing != true) stopSelf()
    }

    override fun onDestroy() {
        if (running === this) running = null
        super.onDestroy()
    }

    /**
     * In the foreground with the notification while the session plays; else the notification left as it is (a
     * service started for the foreground goes there first in any case: the system asks it to, even when the session
     * paused meanwhile).
     */
    private fun foreground() {
        val notification = notification ?: return stopSelf()
        startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        if (KompozPlatformSessions.shown?.playing != true) stopForeground(STOP_FOREGROUND_DETACH)
    }

    private fun follow() {
        if (KompozPlatformSessions.shown?.playing == true) {
            foreground()
        } else {
            stopForeground(STOP_FOREGROUND_DETACH)
        }
    }

    companion object {
        private const val NOTIFICATION_ID = 0x6b6d73
        private const val CHANNEL = "kompozr.media"
        private const val ACTION = "dev.kompozr.media.session.action."

        /** The service while it runs. */
        private var running: KompozMediaPlaybackService? = null

        /** The notification shown now (none: none is). */
        private var notification: Notification? = null

        private fun command(action: String?): Int? = action?.removePrefix(ACTION)?.toIntOrNull()

        /** The notification of `state` posted: by the service in the foreground while it plays, else as it is. */
        internal fun update(
            context: Context,
            state: KompozPlatformSessionRules.Shown,
            token: MediaSession.Token,
        ) {
            val manager = context.getSystemService(NotificationManager::class.java) ?: return
            if (manager.getNotificationChannel(CHANNEL) == null) {
                val name = context.applicationInfo.loadLabel(context.packageManager)
                manager.createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_LOW))
            }
            val built = build(context, state, token)
            notification = built
            val service = running
            when {
                service != null -> service.follow()
                state.playing -> start(context, manager, built)
                else -> manager.notify(NOTIFICATION_ID, built)
            }
            if (service != null) manager.notify(NOTIFICATION_ID, built)
        }

        /** The service started for the foreground (refused from the background on Android 12 and later: the
         *  notification shown alone then). */
        private fun start(
            context: Context,
            manager: NotificationManager,
            built: Notification,
        ) {
            try {
                context.startForegroundService(Intent(context, KompozMediaPlaybackService::class.java))
            } catch (_: IllegalStateException) {
                // (ForegroundServiceStartNotAllowedException: the app in the background)
                manager.notify(NOTIFICATION_ID, built)
            }
        }

        /** The session gone: the notification and the service too. */
        internal fun stop(context: Context) {
            notification = null
            context.getSystemService(NotificationManager::class.java)?.cancel(NOTIFICATION_ID)
            running?.let {
                it.stopForeground(STOP_FOREGROUND_REMOVE)
                it.stopSelf()
            }
        }

        private fun build(
            context: Context,
            state: KompozPlatformSessionRules.Shown,
            token: MediaSession.Token,
        ): Notification {
            val buttons = KompozPlatformSessionRules.buttons(state)
            val builder =
                Notification
                    .Builder(context, CHANNEL)
                    .setSmallIcon(context.applicationInfo.icon)
                    .setContentTitle(state.title)
                    .setContentText(state.artist)
                    .setLargeIcon(KompozPlatformSessions.artwork)
                    .setVisibility(Notification.VISIBILITY_PUBLIC)
                    .setOnlyAlertOnce(true)
                    .setShowWhen(false)
                    .setOngoing(state.playing)
            context.packageManager.getLaunchIntentForPackage(context.packageName)?.let {
                builder.setContentIntent(PendingIntent.getActivity(context, 0, it, PendingIntent.FLAG_IMMUTABLE))
            }
            buttons.forEach { builder.addAction(action(context, it)) }
            // (the compact view: all of them, three at most)
            val compact = IntArray(buttons.size) { it }
            return builder.setStyle(Notification.MediaStyle().setMediaSession(token).setShowActionsInCompactView(*compact)).build()
        }

        private fun action(
            context: Context,
            command: Int,
        ): Notification.Action {
            val (icon, title) =
                when (command) {
                    KompozPlatformMediaSession.PREVIOUS -> android.R.drawable.ic_media_previous to R.string.kompoz_media_previous
                    KompozPlatformMediaSession.PAUSE -> android.R.drawable.ic_media_pause to R.string.kompoz_media_pause
                    KompozPlatformMediaSession.NEXT -> android.R.drawable.ic_media_next to R.string.kompoz_media_next
                    else -> android.R.drawable.ic_media_play to R.string.kompoz_media_play
                }
            val intent = Intent(context, KompozMediaPlaybackService::class.java).setAction(ACTION + command)
            val pending = PendingIntent.getService(context, command, intent, PendingIntent.FLAG_IMMUTABLE)
            return Notification.Action.Builder(Icon.createWithResource(context, icon), context.getString(title), pending).build()
        }
    }
}
