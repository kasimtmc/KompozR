package dev.kompozr.pip

import android.annotation.TargetApi
import android.app.Activity
import android.app.Application
import android.app.PendingIntent
import android.app.PictureInPictureParams
import android.app.RemoteAction
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Resources
import android.graphics.Rect
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.util.Rational
import dev.kompozr.KompozActivity
import dev.kompozr.KompozRuntime
import java.nio.ByteBuffer
import java.security.SecureRandom

/**
 * KompozR's picture-in-picture on Android (kompoz-pip's Kotlin half; stage 20 U2: out of the core's KompozWindow):
 * the app's activity ([KompozRuntime.activity]) into the system's picture-in-picture window, its parameters set
 * (Android's PictureInPictureParams: aspect ratio, source rect hint, auto-enter, seamless resize, title, actions),
 * its actions' presses (their PendingIntents' are broadcasts to this object's own receiver, not exported, each with a
 * token of the process's) handed to the app through the activity ([KompozActivity.pictureInPictureAction]), and
 * entering it by itself as the user leaves the app where the parameters say so and the system doesn't (before
 * Android 12). Whether the activity is in it is the core's to tell (KompozActivity's `onPictureInPictureModeChanged`).
 *
 * Its methods `enter`, `setParams` and `maxActions` are the library's to call (by name, from the native side, on the
 * main thread).
 */
internal object KompozPip {
    /** The parameters as last given (what entering by itself on an older Android enters with). */
    private var params: PictureInPictureParams? = null
    private var autoEnter = false

    private val token = SecureRandom().nextLong()

    /** The activity listened to (its receiver registered, its leaving followed), and its receiver. */
    private var followed: KompozActivity? = null
    private var receiver: BroadcastReceiver? = null

    private fun actionName(activity: Activity) = activity.packageName + ".KOMPOZ_PICTURE_IN_PICTURE_ACTION"

    /** The app's activity, listened to for its actions' presses and its user's leaving (until it is destroyed). */
    private fun activity(): KompozActivity? {
        val activity = KompozRuntime.activity ?: return null
        if (followed !== activity) follow(activity)
        return activity
    }

    private fun follow(activity: KompozActivity) {
        unfollow()
        followed = activity
        receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (intent.getLongExtra(EXTRA_TOKEN, 0L) != token) return
                followed?.pictureInPictureAction(intent.getLongExtra(EXTRA_ACTION, 0L))
            }
        }.also {
            val filter = IntentFilter(actionName(activity))
            if (Build.VERSION.SDK_INT >= 33) activity.registerReceiver(it, filter, Context.RECEIVER_NOT_EXPORTED)
            else activity.registerReceiver(it, filter)
        }
        activity.userLeaveHintListener = Runnable {
            if (Build.VERSION.SDK_INT < 31 && autoEnter) params?.let { enter(activity, it) }
        }
        activity.application.registerActivityLifecycleCallbacks(Destroyed)
    }

    private fun unfollow() {
        val activity = followed ?: return
        receiver?.let { activity.unregisterReceiver(it) }
        receiver = null
        activity.userLeaveHintListener = null
        activity.application.unregisterActivityLifecycleCallbacks(Destroyed)
        followed = null
    }

    /** The activity followed destroyed: no longer listened to. */
    private object Destroyed : Application.ActivityLifecycleCallbacks {
        override fun onActivityDestroyed(activity: Activity) {
            if (activity === followed) unfollow()
        }

        override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {}
        override fun onActivityStarted(activity: Activity) {}
        override fun onActivityResumed(activity: Activity) {}
        override fun onActivityPaused(activity: Activity) {}
        override fun onActivityStopped(activity: Activity) {}
        override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
    }

    /** Picture-in-picture entered with these parameters (the native side's encoding): whether the system did. */
    @JvmStatic
    fun enter(encoded: ByteArray): Boolean {
        val activity = activity() ?: return false
        val p = decode(activity, encoded) ?: return false
        params = p
        return enter(activity, p)
    }

    private fun enter(activity: Activity, p: PictureInPictureParams): Boolean = try {
        val entered = activity.enterPictureInPictureMode(p)
        if (!entered) Log.w("kompoz", "picture-in-picture refused by the system (the activity not resumed, or leaving it)")
        entered
    } catch (e: RuntimeException) { // (IllegalStateException: not resumed, or no supportsPictureInPicture in the manifest)
        Log.w("kompoz", "picture-in-picture refused: $e")
        false
    }

    /** The activity's picture-in-picture parameters from now on. */
    @JvmStatic
    fun setParams(encoded: ByteArray) {
        val activity = activity() ?: return
        val p = decode(activity, encoded) ?: return
        params = p
        try {
            activity.setPictureInPictureParams(p)
        } catch (e: RuntimeException) {
            Log.w("kompoz", "picture-in-picture parameters refused: $e")
        }
    }

    /** How many actions the system's window shows. */
    @JvmStatic
    fun maxActions(): Int = try {
        KompozRuntime.activity?.maxNumPictureInPictureActions ?: 0
    } catch (e: RuntimeException) {
        0
    }

    // ---- The parameters (kompoz-pip's encoding, src/encoding.rs) ----

    /** The parameters the native side encoded (null: not readable; logged). */
    private fun decode(activity: Activity, encoded: ByteArray): PictureInPictureParams? = try {
        val b = ByteBuffer.wrap(encoded)
        val flags = b.int
        val aspect = Rational(b.int, b.int)
        val expanded = Rational(b.int, b.int)
        val hint = Rect(b.int, b.int, b.int, b.int)
        val title = string(b)
        val subtitle = string(b)
        val actions = (0 until b.int).map { action(activity, b) }
        val close = if (flags and HAS_CLOSE != 0) action(activity, b) else null
        val builder = PictureInPictureParams.Builder()
        if (flags and HAS_ASPECT != 0) builder.setAspectRatio(clamped(aspect))
        if (flags and HAS_HINT != 0) builder.setSourceRectHint(hint)
        if (flags and HAS_ACTIONS != 0) builder.setActions(actions)
        autoEnter = flags and AUTO_ENTER != 0
        if (Build.VERSION.SDK_INT >= 31) {
            if (flags and AUTO_ENTER_SET != 0) Api31.autoEnter(builder, autoEnter)
            if (flags and SEAMLESS_SET != 0) Api31.seamless(builder, flags and SEAMLESS != 0)
        }
        if (Build.VERSION.SDK_INT >= 33) {
            if (flags and HAS_EXPANDED != 0) Api33.expanded(builder, expanded)
            if (flags and HAS_TITLE != 0) Api33.title(builder, title)
            if (flags and HAS_SUBTITLE != 0) Api33.subtitle(builder, subtitle)
            if (close != null) Api33.close(builder, close)
        }
        builder.build()
    } catch (e: RuntimeException) {
        Log.w("kompoz", "picture-in-picture parameters not readable: $e")
        null
    }

    /** An aspect ratio Android takes (1:2.39 to 2.39:1: it throws for one outside). */
    private fun clamped(r: Rational): Rational {
        val v = r.toFloat()
        return when {
            r.isNaN || r.isInfinite || r.isZero -> Rational(1, 1)
            v > MAX_ASPECT -> Rational(239, 100)
            v < 1 / MAX_ASPECT -> Rational(100, 239)
            else -> r
        }
    }

    private fun string(b: ByteBuffer): String {
        val bytes = ByteArray(b.int)
        b.get(bytes)
        return bytes.toString(Charsets.UTF_8)
    }

    private fun action(activity: Activity, b: ByteBuffer): RemoteAction {
        val id = b.long
        val flags = b.int
        val title = string(b)
        val description = string(b)
        val icon = when (b.int) {
            ICON_DATA -> {
                val data = ByteArray(b.int)
                b.get(data)
                Icon.createWithData(data, 0, data.size)
            }
            else -> resourceIcon(activity, string(b), string(b))
        }
        val intent = Intent(actionName(activity)).setPackage(activity.packageName)
            .putExtra(EXTRA_ACTION, id).putExtra(EXTRA_TOKEN, token)
        val pending = PendingIntent.getBroadcast(
            activity, (id and 0x7fffffff).toInt(), intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        return RemoteAction(icon, title, description, pending).apply {
            isEnabled = flags and ACTION_ENABLED != 0
            setShouldShowIcon(flags and ACTION_SHOWS_ICON != 0)
        }
    }

    /** A drawable of `pkg` by its name ("android": the system's; else an installed package's, the app's own). */
    private fun resourceIcon(activity: Activity, pkg: String, name: String): Icon {
        val resources = if (pkg == "android") Resources.getSystem() else activity.packageManager.getResourcesForApplication(pkg)
        var id = resources.getIdentifier(name, "drawable", pkg)
        if (id == 0) id = resources.getIdentifier(name, "mipmap", pkg)
        if (id == 0) throw IllegalArgumentException("no drawable $name in $pkg")
        return Icon.createWithResource(pkg, id)
    }

    @TargetApi(31)
    private object Api31 {
        fun autoEnter(b: PictureInPictureParams.Builder, on: Boolean) {
            b.setAutoEnterEnabled(on)
        }

        fun seamless(b: PictureInPictureParams.Builder, on: Boolean) {
            b.setSeamlessResizeEnabled(on)
        }
    }

    @TargetApi(33)
    private object Api33 {
        fun expanded(b: PictureInPictureParams.Builder, r: Rational) {
            b.setExpandedAspectRatio(r)
        }

        fun title(b: PictureInPictureParams.Builder, t: String) {
            b.setTitle(t)
        }

        fun subtitle(b: PictureInPictureParams.Builder, t: String) {
            b.setSubtitle(t)
        }

        fun close(b: PictureInPictureParams.Builder, a: RemoteAction) {
            b.setCloseAction(a)
        }
    }

    private const val EXTRA_ACTION = "dev.kompozr.action"
    private const val EXTRA_TOKEN = "dev.kompozr.token"
    private const val MAX_ASPECT = 2.39f

    // The encoding's flags (src/encoding.rs').
    private const val HAS_ASPECT = 1
    private const val HAS_EXPANDED = 2
    private const val HAS_HINT = 4
    private const val AUTO_ENTER_SET = 8
    private const val AUTO_ENTER = 16
    private const val SEAMLESS_SET = 32
    private const val SEAMLESS = 64
    private const val HAS_TITLE = 128
    private const val HAS_SUBTITLE = 256
    private const val HAS_CLOSE = 512
    private const val HAS_ACTIONS = 1024
    private const val ACTION_ENABLED = 1
    private const val ACTION_SHOWS_ICON = 2
    private const val ICON_DATA = 0
}
