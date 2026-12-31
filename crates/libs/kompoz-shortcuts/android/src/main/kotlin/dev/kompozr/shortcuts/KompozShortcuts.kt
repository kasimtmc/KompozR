package dev.kompozr.shortcuts

import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.net.Uri
import dev.kompozr.KompozRuntime

/**
 * Pinned shortcuts for KompozR's shortcuts library (kompoz-shortcuts, its android.rs the native side):
 * `ShortcutManager.requestPinShortcut` of an `ACTION_VIEW` intent of the shortcut's link to the app's launcher
 * activity (KompozActivity takes a VIEW intent's data as a deep link), its icon the PNG given (else the app's own);
 * [remove] disables it (a launcher keeps a pinned shortcut until the user removes it).
 *
 * A shortcut crosses JNI as texts each ended by a NUL (its id, short label, long label, icon's path, link); answers:
 * `ok`, `unsupported`, `not found`, or what failed.
 */
internal object KompozShortcuts {
    private fun context(): Context? = KompozRuntime.applicationContext

    private fun manager(): ShortcutManager? = context()?.getSystemService(ShortcutManager::class.java)

    @JvmStatic
    fun isRequestPinShortcutSupported(): Boolean = manager()?.isRequestPinShortcutSupported == true

    @JvmStatic
    fun requestPinShortcut(fields: ByteArray): ByteArray {
        val context = context() ?: return "unsupported".toByteArray()
        val manager = manager() ?: return "unsupported".toByteArray()
        if (!manager.isRequestPinShortcutSupported) return "unsupported".toByteArray()
        return try {
            val f = fields.toString(Charsets.UTF_8).split('\u0000')
            val (id, short, long, iconPath, link) = listOf(f[0], f[1], f[2], f[3], f[4])
            val launcher = context.packageManager.getLaunchIntentForPackage(context.packageName)?.component
            val intent = Intent(Intent.ACTION_VIEW, Uri.parse(link)).setPackage(context.packageName)
            if (launcher != null) intent.component = launcher
            val bitmap = if (iconPath.isNotEmpty()) BitmapFactory.decodeFile(iconPath) else null
            val icon = if (bitmap != null) {
                Icon.createWithBitmap(bitmap)
            } else {
                Icon.createWithResource(context, context.applicationInfo.icon)
            }
            val builder = ShortcutInfo.Builder(context, id).setShortLabel(short).setIcon(icon).setIntent(intent)
            if (long.isNotEmpty()) builder.setLongLabel(long)
            val info = builder.build()
            // (one of the same id already pinned: updated, the launcher shows it changed)
            if (manager.pinnedShortcuts.any { it.id == id }) {
                manager.enableShortcuts(listOf(id))
                manager.updateShortcuts(listOf(info))
            } else if (!manager.requestPinShortcut(info, null)) {
                return "unsupported".toByteArray()
            }
            "ok".toByteArray()
        } catch (e: Exception) {
            e.toString().toByteArray()
        }
    }

    @JvmStatic
    fun remove(id: ByteArray): ByteArray {
        val manager = manager() ?: return "unsupported".toByteArray()
        val name = id.toString(Charsets.UTF_8)
        if (manager.pinnedShortcuts.none { it.id == name }) return "not found".toByteArray()
        return try {
            manager.disableShortcuts(listOf(name))
            "ok".toByteArray()
        } catch (e: Exception) {
            e.toString().toByteArray()
        }
    }
}
