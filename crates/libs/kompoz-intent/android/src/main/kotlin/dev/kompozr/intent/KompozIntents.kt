package dev.kompozr.intent

import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.util.Log
import dev.kompozr.KompozBundles
import dev.kompozr.KompozFileProvider
import dev.kompozr.KompozRuntime
import java.io.File

/**
 * Another app's activity started or resolved by an intent for kompoz-intent (its Rust `android` module the native
 * side): [startActivity] (`Context.startActivity` with the app's activity, else its application context) and
 * [resolveActivity] (`PackageManager.resolveActivity` and `queryIntentActivities`, `MATCH_DEFAULT_ONLY`). The intent
 * crosses JNI as KompozIntentWire's bytes; a `file:` URI as its data is given as a `content:` URI of KompozR's file
 * provider, readable by the app started (`FLAG_GRANT_READ_URI_PERMISSION`), as Android lets no file URI leave an
 * app. Called from native code on the thread the app calls on (the UI thread).
 */
object KompozIntents {
    private const val TAG = "kompoz"

    private fun context(): Context? = KompozRuntime.activity ?: KompozRuntime.applicationContext

    /** The android.content.Intent of [f] (KompozIntentWire's), for [context]. */
    @JvmStatic
    fun toIntent(context: Context, f: KompozIntentWire.IntentFields): Intent {
        val intent = Intent()
        f.action?.let { intent.action = it }
        var flags = f.flags
        val uri = f.data?.let { text ->
            val parsed = Uri.parse(text)
            if (parsed.scheme == "file" && parsed.path != null) {
                flags = flags or Intent.FLAG_GRANT_READ_URI_PERMISSION
                KompozFileProvider.uriOf(context, File(parsed.path!!))
            } else {
                parsed
            }
        }
        when {
            uri != null && f.type != null -> intent.setDataAndType(uri, f.type)
            uri != null -> intent.data = uri
            f.type != null -> intent.type = f.type
        }
        f.pkg?.let { intent.`package` = it }
        f.component?.let { c -> ComponentName.unflattenFromString(c)?.let { intent.component = it } }
        intent.flags = flags
        for (c in f.categories) intent.addCategory(c)
        KompozBundles.toBundle(f.extras)?.let { intent.putExtras(it) }
        return intent
    }

    /** The intent's parts (KompozIntentWire's) of [intent]: what kompoz-broadcast hands its receivers. */
    @JvmStatic
    fun fieldsOf(intent: Intent) = KompozIntentWire.IntentFields(
        intent.action, intent.dataString, intent.type, intent.`package`, intent.component?.flattenToString(),
        intent.flags, intent.categories?.toList() ?: emptyList(), KompozBundles.toMap(intent.extras),
    )

    /** Starts the activity the intent [bytes] takes: "started", "no activity", or "failed: " and why not. */
    @JvmStatic
    fun startActivity(bytes: ByteArray): ByteArray {
        val answer = run {
            val context = context() ?: return@run "failed: no context"
            try {
                val intent = toIntent(context, KompozIntentWire.readIntent(bytes))
                context.startActivity(intent)
                "started"
            } catch (e: ActivityNotFoundException) {
                "no activity"
            } catch (e: RuntimeException) {
                Log.w(TAG, "kompoz-intent: the activity didn't start", e)
                "failed: $e"
            }
        }
        return answer.toByteArray(Charsets.UTF_8)
    }

    /**
     * What starting the intent [bytes] would do (KompozIntentWire's resolution): the one activity it would start, the
     * system's chooser where several take it and none is the default (resolveActivity then names the system's
     * resolver, not one of them), or none; with the activities that take it.
     */
    @JvmStatic
    fun resolveActivity(bytes: ByteArray): ByteArray {
        val context = context() ?: return KompozIntentWire.resolution(KompozIntentWire.NONE, null, emptyList())
        val pm = context.packageManager
        val intent = toIntent(context, KompozIntentWire.readIntent(bytes))
        val found = try {
            pm.queryIntentActivities(intent, PackageManager.MATCH_DEFAULT_ONLY)
        } catch (e: RuntimeException) {
            Log.w(TAG, "kompoz-intent: queryIntentActivities failed", e)
            emptyList()
        }
        val resolved = try {
            pm.resolveActivity(intent, PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo
        } catch (e: RuntimeException) {
            null
        }
        val resolvedName = resolved?.let { ComponentName(it.packageName, it.name) }
        val activities = found.mapNotNull { r ->
            val a = r.activityInfo ?: return@mapNotNull null
            val name = ComponentName(a.packageName, a.name)
            KompozIntentWire.Activity(name.flattenToString(), r.loadLabel(pm).toString(), name == resolvedName)
        }
        val default = activities.firstOrNull { it.isDefault }
        return when {
            default != null -> KompozIntentWire.resolution(KompozIntentWire.PACKAGE, default.component, activities)
            activities.isNotEmpty() -> KompozIntentWire.resolution(KompozIntentWire.CHOOSER, null, activities)
            // (an explicit component the query doesn't list, as one of the app's own)
            resolvedName != null ->
                KompozIntentWire.resolution(KompozIntentWire.PACKAGE, resolvedName.flattenToString(), activities)
            else -> KompozIntentWire.resolution(KompozIntentWire.NONE, null, activities)
        }
    }
}
