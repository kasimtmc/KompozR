package dev.kompozr.media

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.os.IBinder

/**
 * The media notification of the app's media session ([KompozMediaSession.current]) and the playback going on in the
 * background (Nucleus's NucleusPlaybackService, Media3's MediaSessionService): while the session plays, a foreground
 * service of type `mediaPlayback` showing a [Notification.MediaStyle] notification of the session (the shade's and
 * the lock screen's media controls, the quick settings' player); paused, the notification stays (dismissible) and the
 * service leaves the foreground; released, both go.
 *
 * Declared by `:kompoz-media`'s manifest (merged into the app's, with the FOREGROUND_SERVICE permissions): nothing to
 * add to an app. Its buttons come back here as intents and go to the session as the system's controls' do (its
 * controller), so every command takes one path.
 */
class KompozPlaybackService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        running = this
    }

    override fun onStartCommand(
        intent: Intent?,
        flags: Int,
        startId: Int,
    ): Int {
        val session = KompozMediaSession.current
        val controls = session?.session?.controller?.transportControls
        when (intent?.action) {
            ACTION_PLAY -> controls?.play()
            ACTION_PAUSE -> controls?.pause()
            ACTION_NEXT -> controls?.skipToNext()
            ACTION_PREVIOUS -> controls?.skipToPrevious()
            ACTION_STOP -> controls?.stop()
        }
        show(this)
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        if (running === this) running = null
        super.onDestroy()
    }

    /** As the session is now: in the foreground while it plays, its notification shown, or nothing. */
    private fun show(context: Context) {
        val session = KompozMediaSession.current
        if (session == null) {
            if (foregroundPromised) {
                // (released before the service started: the foreground Android was promised, given and left at once)
                foregroundPromised = false
                runCatching {
                    val placeholder = Notification.Builder(context, CHANNEL).setSmallIcon(android.R.drawable.ic_media_play).build()
                    startForeground(NOTIFICATION_ID, placeholder, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
                }
            }
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            return
        }
        val notification = notification(context, session)
        // (a service started with startForegroundService must go into the foreground at once, even if the session
        // paused meanwhile: it does, and leaves it below)
        val promised = foregroundPromised
        foregroundPromised = false
        if (session.playing || promised) {
            // (refused only where Android forbids a foreground service now: the notification is shown without it)
            val foreground =
                runCatching {
                    startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
                }
            if (foreground.isFailure) {
                context.getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification)
            }
        }
        if (!session.playing) {
            // (paused: out of the foreground — nothing where it wasn't —, the notification kept and dismissible)
            stopForeground(STOP_FOREGROUND_DETACH)
            context.getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification)
        }
    }

    companion object {
        private const val CHANNEL = "kompoz-media"
        private const val NOTIFICATION_ID = 0x6b6d
        private const val ACTION_PLAY = "dev.kompozr.media.PLAY"
        private const val ACTION_PAUSE = "dev.kompozr.media.PAUSE"
        private const val ACTION_NEXT = "dev.kompozr.media.NEXT"
        private const val ACTION_PREVIOUS = "dev.kompozr.media.PREVIOUS"
        private const val ACTION_STOP = "dev.kompozr.media.STOP"

        @Volatile private var running: KompozPlaybackService? = null

        /** startForegroundService was called: the service owes Android a startForeground. */
        @Volatile private var foregroundPromised = false

        /** The media notifications' channel (quiet: a player's notification makes no sound). */
        internal fun createChannel(context: Context) {
            val manager = context.getSystemService(NotificationManager::class.java) ?: return
            if (manager.getNotificationChannel(CHANNEL) == null) {
                val name = context.packageManager.getApplicationLabel(context.applicationInfo)
                manager.createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_LOW))
            }
        }

        /**
         * The session changed (main thread): the service started into the foreground as it starts playing, told
         * otherwise; the notification shown without it while paused, gone when the session is.
         */
        internal fun update(context: Context) {
            val service = running
            if (service != null) {
                service.show(service)
                return
            }
            val session = KompozMediaSession.current
            val manager = context.getSystemService(NotificationManager::class.java)
            when {
                session == null -> manager.cancel(NOTIFICATION_ID)
                session.playing ->
                    // (refused while the app can't start one — in the background without an exemption: the
                    // session's controls still work, without the service's notification)
                    runCatching {
                        foregroundPromised = true
                        context.startForegroundService(Intent(context, KompozPlaybackService::class.java))
                    }.onFailure { foregroundPromised = false }
                else -> manager.notify(NOTIFICATION_ID, notification(context, session))
            }
        }

        private fun action(
            context: Context,
            name: String,
            code: Int,
        ): PendingIntent =
            PendingIntent.getService(
                context,
                code,
                Intent(context, KompozPlaybackService::class.java).setAction(name),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )

        private fun button(
            context: Context,
            icon: Int,
            label: String,
            name: String,
            code: Int,
        ): Notification.Action =
            Notification.Action.Builder(Icon.createWithResource(context, icon), label, action(context, name, code)).build()

        @Suppress("MagicNumber")
        internal fun notification(
            context: Context,
            session: KompozMediaSession,
        ): Notification {
            val launch =
                context.packageManager.getLaunchIntentForPackage(context.packageName)?.let {
                    PendingIntent.getActivity(context, 0, it, PendingIntent.FLAG_IMMUTABLE)
                }
            val builder =
                Notification
                    .Builder(context, CHANNEL)
                    .setSmallIcon(android.R.drawable.ic_media_play)
                    .setContentTitle(session.title)
                    .setContentText(session.artist)
                    .setLargeIcon(session.artwork)
                    .setVisibility(Notification.VISIBILITY_PUBLIC)
                    .setOngoing(session.playing)
                    .setShowWhen(false)
                    .setContentIntent(launch)
                    .setDeleteIntent(action(context, ACTION_STOP, 5))
            builder.addAction(button(context, android.R.drawable.ic_media_previous, "Previous", ACTION_PREVIOUS, 1))
            if (session.playing) {
                builder.addAction(button(context, android.R.drawable.ic_media_pause, "Pause", ACTION_PAUSE, 2))
            } else {
                builder.addAction(button(context, android.R.drawable.ic_media_play, "Play", ACTION_PLAY, 3))
            }
            val compact =
                if (session.hasNext) {
                    builder.addAction(button(context, android.R.drawable.ic_media_next, "Next", ACTION_NEXT, 4))
                    intArrayOf(0, 1, 2)
                } else {
                    intArrayOf(0, 1)
                }
            builder.setStyle(
                Notification.MediaStyle().setMediaSession(session.session.sessionToken).setShowActionsInCompactView(*compact),
            )
            return builder.build()
        }
    }
}
