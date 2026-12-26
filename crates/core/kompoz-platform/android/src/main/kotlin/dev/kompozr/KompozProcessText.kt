package dev.kompozr

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.content.pm.ResolveInfo
import android.os.Build
import android.os.Bundle
import android.util.Log
import java.lang.ref.WeakReference

/**
 * (stage 20) Other apps' actions on a selected text (kompoz-ui's PlatformContextMenu `processTextActions` and
 * `processText`; kompoz-platform's android::text_input their native side): the activities that take
 * `ACTION_PROCESS_TEXT` for plain text — Translate, a dictionary's, … —, listed as Compose's text menus list them
 * (Android 6 on; those the app may start: its own, or exported ones whose permission it holds; the app's manifest
 * declares the query, merged from this library's), each one's label and component name; and one run on a
 * selection.
 *
 * A read-only text's action is started as Compose starts it (nothing comes back). An editable text's is started for
 * its result from a transparent activity of this library's ([Request]), as Android's text views start it: the text
 * it gives back (`EXTRA_PROCESS_TEXT`) is told to the app ([KompozView.processTextResult]), which puts it in place
 * of the selection.
 */
internal object KompozProcessText {
    private const val TAG = "kompoz"
    private const val EXTRA_ID = "dev.kompozr.processtext.id"
    private const val EXTRA_COMPONENT = "dev.kompozr.processtext.component"
    private const val EXTRA_TEXT = "dev.kompozr.processtext.text"
    private const val PROCESS = 1

    /** The view whose app ran the action awaited, and the action's number. */
    private var waiting: WeakReference<KompozView>? = null
    private var waitingId = 0L

    /** The actions' labels and component names, one after another (none before Android 6). */
    fun actions(context: Context): Array<String> {
        if (Build.VERSION.SDK_INT < 23) return emptyArray()
        val packageManager = context.packageManager
        val out = ArrayList<String>()
        for (info in query(packageManager)) {
            val activity = info.activityInfo ?: continue
            if (!permitted(context, activity)) continue
            out += info.loadLabel(packageManager).toString()
            out += ComponentName(activity.packageName, activity.name).flattenToString()
        }
        return out.toTypedArray()
    }

    private fun intent(): Intent = Intent(Intent.ACTION_PROCESS_TEXT).setType("text/plain")

    private fun query(packageManager: PackageManager): List<ResolveInfo> =
        if (Build.VERSION.SDK_INT >= 33) {
            packageManager.queryIntentActivities(intent(), PackageManager.ResolveInfoFlags.of(0))
        } else {
            @Suppress("DEPRECATION")
            packageManager.queryIntentActivities(intent(), 0)
        }

    /** Whether the app may start `activity` (Compose's `hasPermission`). */
    private fun permitted(context: Context, activity: ActivityInfo): Boolean =
        context.packageName == activity.packageName ||
            (activity.exported && (activity.permission == null ||
                context.checkSelfPermission(activity.permission) == PackageManager.PERMISSION_GRANTED))

    /** The intent that runs `component` on `text`. */
    private fun processIntent(component: ComponentName, text: String, readOnly: Boolean): Intent =
        intent().setComponent(component)
            .putExtra(Intent.EXTRA_PROCESS_TEXT, text)
            .putExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, readOnly)

    /**
     * Runs action `component` on `text` for the app of `view`: whether it started. An `editable` text's result comes
     * to the view's app with `id` ([KompozView.processTextResult]).
     */
    fun run(view: KompozView, id: Long, component: String, text: String, editable: Boolean): Boolean {
        if (Build.VERSION.SDK_INT < 23) return false
        val name = ComponentName.unflattenFromString(component) ?: return false
        val context = view.context
        val activity = context as? Activity ?: KompozRuntime.activity
        if (!editable || activity == null || activity.isFinishing) {
            val intent = processIntent(name, text, readOnly = true)
            if (context !is Activity) intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            return start(name) { context.startActivity(intent) }
        }
        waiting = WeakReference(view)
        waitingId = id
        val request = Intent(activity, Request::class.java)
            .putExtra(EXTRA_ID, id)
            .putExtra(EXTRA_COMPONENT, component)
            .putExtra(EXTRA_TEXT, text)
        if (!start(name) { activity.startActivity(request) }) return false
        @Suppress("DEPRECATION")
        activity.overridePendingTransition(0, 0)
        return true
    }

    /** Starts what `block` starts: whether it did (an app gone, not allowed, the text too long to send: logged). */
    private inline fun start(component: ComponentName, block: () -> Unit): Boolean = try {
        block()
        true
    } catch (e: RuntimeException) {
        Log.w(TAG, "kompoz: ${component.flattenToShortString()} didn't start: $e")
        false
    }

    /** Action `id` gave back `text`: to its view's app, where it is still the one awaited. */
    private fun result(id: Long, text: String) {
        if (id != waitingId) return
        val view = waiting?.get()
        waiting = null
        view?.processTextResult(id, text)
    }

    /**
     * The transparent activity that runs an editable text's action for its result, finishing as the result comes
     * (made again meanwhile, the screen turned: the result still comes to it).
     */
    class Request : Activity() {
        override fun onCreate(savedInstanceState: Bundle?) {
            super.onCreate(savedInstanceState)
            if (savedInstanceState != null) return // (the action's activity is still up: its result comes here)
            val name = intent.getStringExtra(EXTRA_COMPONENT)?.let(ComponentName::unflattenFromString)
            val text = intent.getStringExtra(EXTRA_TEXT)
            if (name == null || text == null) return done()
            val action = processIntent(name, text, readOnly = false)
            val started = start(name) {
                @Suppress("DEPRECATION")
                startActivityForResult(action, PROCESS)
            }
            if (!started) done()
        }

        @Deprecated("Deprecated in Java")
        override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
            @Suppress("DEPRECATION")
            super.onActivityResult(requestCode, resultCode, data)
            if (requestCode != PROCESS) return
            val text = data?.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)
            if (resultCode == RESULT_OK && text != null) result(intent.getLongExtra(EXTRA_ID, 0), text.toString())
            done()
        }

        private fun done() {
            finish()
            @Suppress("DEPRECATION")
            overridePendingTransition(0, 0)
        }
    }
}
