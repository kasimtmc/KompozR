package dev.kompozr

import android.Manifest
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import android.util.Log

/**
 * The app's own notifications for KompozR's NotificationManager (kompoz-ui's notifications; kompoz-platform's
 * android::notifications its native side): the framework's NotificationManager with the app's channels, each
 * notification's buttons a broadcast to [Receiver] told back to the app ([nativeOnAction]), the notification itself
 * opening the app (its launch activity; KompozActivity tells the app it was clicked), progress bars, updates in place
 * under the app's ids (only the first alerts), POST_NOTIFICATIONS asked on Android 13+ through [Permission] (a
 * transparent activity of its own), and the long jobs' foreground service ([JobService]).
 *
 * What the app's manifest declares: POST_NOTIFICATIONS (Android 13+: without it nothing is shown), and for its long
 * jobs FOREGROUND_SERVICE and FOREGROUND_SERVICE_DATA_SYNC (without them a job runs, shown by a plain notification,
 * and may be stopped with the app's process while the user is elsewhere). This module's manifest declares the
 * service, the receiver and the activity.
 *
 * Texts cross JNI as UTF-8 byte arrays; a notification's buttons as one, `id \u0000 title \u0000 …`. A button pressed
 * before the app's library is loaded (its process started again for it) waits for it ([attached]).
 */
internal object KompozNotifications {
    private const val TAG = "kompoz"
    private const val DEFAULT_CHANNEL = "dev.kompozr.default"
    private const val CANCEL_ACTION = "dev.kompozr.cancel"
    private const val ACTION = "dev.kompozr.NOTIFICATION_ACTION"
    private const val EXTRA_ID = "dev.kompozr.notification.id"
    private const val EXTRA_ACTION = "dev.kompozr.notification.action"
    /** The app's own small icon for its notifications: a drawable named by this meta-data of its application. */
    private const val ICON_META_DATA = "dev.kompozr.notification_icon"

    // Flags of [notify] (kompoz-platform's android::notifications's).
    private const val ONGOING = 1
    private const val HAS_PROGRESS = 2
    private const val INDETERMINATE = 4

    // KompozR's ForegroundServiceType, in its order.
    private const val SHORT_SERVICE = 1

    private const val NO_PERMISSION = "kompoz: notifications need " +
        "<uses-permission android:name=\"android.permission.POST_NOTIFICATIONS\" /> in the app's AndroidManifest.xml"

    /** The native side is there (its natives registered): actions go to it at once. */
    @Volatile
    private var attachedToNative = false
    /** Actions that came before (id, action). */
    private val waiting = ArrayList<Pair<Int, String>>()

    /** The jobs running (id → their notification, their service type), in the order they started. */
    private val jobs = LinkedHashMap<Int, Pair<Notification, Int>>()
    private var service: JobService? = null
    /** The job whose notification the service is in the foreground with. */
    private var foregroundId = 0

    @JvmStatic external fun nativeOnAction(id: Int, action: ByteArray)
    @JvmStatic external fun nativeOnPermission(request: Long, granted: Boolean)
    @JvmStatic external fun nativeOnTimeout()

    private fun context(): Context? = KompozFiles.context
    private fun manager(context: Context) = context.getSystemService(NotificationManager::class.java)

    /** The native side is there: what waited for it told. */
    @JvmStatic
    fun attached() {
        val told = synchronized(waiting) {
            attachedToNative = true
            ArrayList(waiting).also { waiting.clear() }
        }
        for ((id, action) in told) nativeOnAction(id, action.toByteArray())
    }

    /** What the user did with notification `id` (`action` empty: the notification itself clicked). */
    fun action(id: Int, action: String) {
        val now = synchronized(waiting) {
            if (!attachedToNative) waiting.add(id to action)
            attachedToNative
        }
        if (now) nativeOnAction(id, action.toByteArray())
    }

    /** An intent that opened the app (KompozActivity's): one of a notification's, told. */
    fun opened(intent: Intent?) {
        val id = intent?.takeIf { it.hasExtra(EXTRA_ID) }?.getIntExtra(EXTRA_ID, 0) ?: return
        intent.removeExtra(EXTRA_ID) // (told once: not again as the activity is made again)
        action(id, "")
    }

    /** Whether the user lets the app notify (Android 13+: POST_NOTIFICATIONS granted, too). */
    @JvmStatic
    fun enabled(): Boolean {
        val context = context() ?: return false
        if (Build.VERSION.SDK_INT >= 33 &&
            context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) return false
        return manager(context)?.areNotificationsEnabled() == true
    }

    /** Asks for POST_NOTIFICATIONS where it isn't granted (Android 13+): the answer to nativeOnPermission. */
    @JvmStatic
    fun requestPermission(request: Long) {
        val activity = KompozFiles.activity.get()
        if (Build.VERSION.SDK_INT < 33 || enabled() || activity == null) {
            nativeOnPermission(request, enabled())
            return
        }
        if (!declared(activity, Manifest.permission.POST_NOTIFICATIONS)) {
            Log.e(TAG, NO_PERMISSION)
            nativeOnPermission(request, false)
            return
        }
        activity.startActivity(Intent(activity, Permission::class.java).putExtra("request", request))
        @Suppress("DEPRECATION")
        activity.overridePendingTransition(0, 0)
    }

    private fun declared(context: Context, permission: String): Boolean = try {
        @Suppress("DEPRECATION")
        val info = context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
        info.requestedPermissions?.contains(permission) == true
    } catch (e: PackageManager.NameNotFoundException) {
        false
    }

    /** Channel `id` made (made again: its name and description changed). */
    @JvmStatic
    fun createChannel(id: ByteArray, name: ByteArray, importance: Int, description: ByteArray) {
        val context = context() ?: return
        val levels = intArrayOf(NotificationManager.IMPORTANCE_MIN, NotificationManager.IMPORTANCE_LOW,
                                NotificationManager.IMPORTANCE_DEFAULT, NotificationManager.IMPORTANCE_HIGH)
        val channel = NotificationChannel(id.utf8(), name.utf8(), levels[importance.coerceIn(0, 3)])
        description.utf8().takeIf { it.isNotEmpty() }?.let { channel.description = it }
        manager(context)?.createNotificationChannel(channel)
    }

    private fun ByteArray.utf8() = toString(Charsets.UTF_8)

    /** The channel a notification goes in: the app's default made as it is first used. */
    private fun channel(context: Context, id: String): String {
        if (id.isNotEmpty() && id != DEFAULT_CHANNEL) return id
        val manager = manager(context) ?: return DEFAULT_CHANNEL
        if (manager.getNotificationChannel(DEFAULT_CHANNEL) == null) {
            val label = context.applicationInfo.loadLabel(context.packageManager).toString()
            manager.createNotificationChannel(NotificationChannel(DEFAULT_CHANNEL, label, NotificationManager.IMPORTANCE_DEFAULT))
        }
        return DEFAULT_CHANNEL
    }

    private fun smallIcon(context: Context): Int {
        val meta = try {
            @Suppress("DEPRECATION")
            context.packageManager.getApplicationInfo(context.packageName, PackageManager.GET_META_DATA).metaData
        } catch (e: PackageManager.NameNotFoundException) {
            null
        }
        return meta?.getInt(ICON_META_DATA, 0)?.takeIf { it != 0 } ?: R.drawable.kompoz_notification
    }

    private fun requestCode(id: Int, action: String) = 31 * id + action.hashCode()

    /** The notification as the app gives it. */
    private fun build(context: Context, id: Int, title: ByteArray, text: ByteArray, channel: ByteArray,
                      actions: ByteArray, progress: Int, max: Int, flags: Int): Notification {
        val builder = Notification.Builder(context, channel(context, channel.utf8()))
            .setSmallIcon(smallIcon(context))
            .setContentTitle(title.utf8())
            .setContentText(text.utf8())
            .setStyle(Notification.BigTextStyle().bigText(text.utf8()))
            .setOnlyAlertOnce(true)
            .setOngoing(flags and ONGOING != 0)
            .setAutoCancel(flags and ONGOING == 0)
        if (flags and HAS_PROGRESS != 0) builder.setProgress(max, progress, flags and INDETERMINATE != 0)
        if (Build.VERSION.SDK_INT >= 31 && flags and ONGOING != 0) {
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        }
        context.packageManager.getLaunchIntentForPackage(context.packageName)?.let { launch ->
            launch.putExtra(EXTRA_ID, id).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
            builder.setContentIntent(PendingIntent.getActivity(context, requestCode(id, ""), launch,
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
        }
        val parts = actions.utf8().split('\u0000')
        for (i in 0 until parts.size / 2) {
            val (action, label) = parts[2 * i] to parts[2 * i + 1]
            val intent = Intent(context, Receiver::class.java).setAction(ACTION)
                .putExtra(EXTRA_ID, id).putExtra(EXTRA_ACTION, action)
            val pending = PendingIntent.getBroadcast(context, requestCode(id, action), intent,
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val text = label.ifEmpty { if (action == CANCEL_ACTION) context.getString(android.R.string.cancel) else action }
            builder.addAction(Notification.Action.Builder(null as Icon?, text, pending).build())
        }
        return builder.build()
    }

    /** Notification `id` shown, in place of the one shown under it. */
    @JvmStatic
    fun notify(id: Int, title: ByteArray, text: ByteArray, channel: ByteArray, actions: ByteArray, progress: Int,
               max: Int, flags: Int) {
        val context = context() ?: return
        val notification = build(context, id, title, text, channel, actions, progress, max, flags)
        synchronized(jobs) { jobs[id]?.let { jobs[id] = notification to it.second } }
        post(context, id, notification)
    }

    private fun post(context: Context, id: Int, notification: Notification) {
        if (!enabled()) {
            if (Build.VERSION.SDK_INT >= 33 && !declared(context, Manifest.permission.POST_NOTIFICATIONS)) Log.e(TAG, NO_PERMISSION)
            return
        }
        try {
            manager(context)?.notify(id, notification)
        } catch (e: RuntimeException) { // (a SecurityException as the permission is taken away meanwhile)
            Log.w(TAG, "notifications: $e")
        }
    }

    /** Notification `id` taken away. */
    @JvmStatic
    fun cancel(id: Int) {
        context()?.let { manager(it)?.cancel(id) }
    }

    /** A long job starts, shown by its notification: the foreground service runs while it does. */
    @JvmStatic
    fun startJob(id: Int, title: ByteArray, text: ByteArray, channel: ByteArray, actions: ByteArray, progress: Int,
                 max: Int, flags: Int, type: Int) {
        val context = context() ?: return
        val notification = build(context, id, title, text, channel, actions, progress, max, flags or ONGOING)
        val running = synchronized(jobs) {
            jobs[id] = notification to type
            service
        }
        if (running != null) {
            running.foreground()
            post(context, id, notification)
            return
        }
        try {
            context.startForegroundService(Intent(context, JobService::class.java))
        } catch (e: RuntimeException) { // (ForegroundServiceStartNotAllowedException: the app is in the background)
            Log.w(TAG, "kompoz: the long job's foreground service couldn't start ($e): it runs without it")
        }
        post(context, id, notification)
    }

    /** The long job `id` ended: its notification taken away, the service stopped with the last. */
    @JvmStatic
    fun stopJob(id: Int) {
        val running = synchronized(jobs) {
            jobs.remove(id)
            service
        }
        running?.foreground()
        cancel(id)
    }

    /** The service in the foreground with a running job's notification, or stopped with none left. */
    private fun JobService.foreground() {
        val next = synchronized(jobs) {
            jobs.entries.firstOrNull { it.key == foregroundId } ?: jobs.entries.firstOrNull()
        }
        if (next == null) {
            stopForeground(Service.STOP_FOREGROUND_REMOVE)
            stopSelf()
            return
        }
        val (notification, type) = next.value
        val serviceType = when {
            type == SHORT_SERVICE && Build.VERSION.SDK_INT >= 34 -> ServiceInfo.FOREGROUND_SERVICE_TYPE_SHORT_SERVICE
            else -> ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
        }
        try {
            startForeground(next.key, notification, serviceType)
            foregroundId = next.key
        } catch (e: RuntimeException) { // (a SecurityException: the app's manifest lacks the permissions)
            Log.e(TAG, "kompoz: a long job's foreground service needs <uses-permission android:name=" +
                "\"android.permission.FOREGROUND_SERVICE\" /> and <uses-permission android:name=" +
                "\"android.permission.FOREGROUND_SERVICE_DATA_SYNC\" /> in the app's AndroidManifest.xml ($e); " +
                "the job runs without it")
            stopSelf()
        }
    }

    /** The service that runs while the app's long jobs do (`dataSync`; `shortService` for short ones on Android 14). */
    class JobService : Service() {
        override fun onBind(intent: Intent?): IBinder? = null

        override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
            synchronized(jobs) { service = this }
            foreground()
            return START_NOT_STICKY
        }

        /** Android 14's shortService ran out of time: the jobs cancelled. */
        override fun onTimeout(startId: Int) = timedOut()

        /** Android 15's: dataSync's six hours of the day used up. */
        override fun onTimeout(startId: Int, fgsType: Int) = timedOut()

        private fun timedOut() {
            Log.w(TAG, "kompoz: the system stopped the long jobs' foreground service (its time limit): jobs cancelled")
            nativeOnTimeout()
            synchronized(jobs) { jobs.clear() }
            stopForeground(Service.STOP_FOREGROUND_REMOVE)
            stopSelf()
        }

        override fun onDestroy() {
            synchronized(jobs) { if (service === this) service = null }
            super.onDestroy()
        }
    }

    /** A notification's button pressed. */
    class Receiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != ACTION) return
            action(intent.getIntExtra(EXTRA_ID, 0), intent.getStringExtra(EXTRA_ACTION) ?: return)
        }
    }

    /** A transparent activity asking for POST_NOTIFICATIONS, its answer told (finishing at once). */
    class Permission : Activity() {
        private var request = 0L

        override fun onCreate(savedInstanceState: Bundle?) {
            super.onCreate(savedInstanceState)
            request = intent.getLongExtra("request", 0)
            if (savedInstanceState == null && Build.VERSION.SDK_INT >= 33) {
                requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
            }
        }

        override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
            super.onRequestPermissionsResult(requestCode, permissions, grantResults)
            val granted = grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED
            nativeOnPermission(request, granted && enabled())
            request = 0
            finish()
            @Suppress("DEPRECATION")
            overridePendingTransition(0, 0)
        }

        override fun onDestroy() {
            if (request != 0L && isFinishing) nativeOnPermission(request, enabled()) // (gone without an answer)
            super.onDestroy()
        }
    }
}
