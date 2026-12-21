package dev.kompozr

import android.app.Activity
import android.content.pm.ApplicationInfo
import android.content.res.Configuration
import android.util.Log
import java.lang.reflect.Modifier
import java.util.Locale

/**
 * (stage 20) The R classes of an APK checked at run time, as the app's own code reads them: every `int` of
 * `<package>.R$<type>` for each package asked (KompozR's modules' and the libraries' they use) names a resource of
 * that type and name (its id is the one the APK's resources give it), and every string of `R$string` resolves in
 * every locale the APK has (kompoz-platform's 87 `values-*`). Asked by the launch intent's extra
 * `dev.kompozr.check.resources` (the packages, comma-separated) of a debuggable app only (`cargo xtask android
 * resources-check`): the verdict is logged under the tag `KompozR` as `resources check: ok …` or
 * `resources check: failed …`. An APK built without Gradle has R classes the kompoz tool wrote after aapt2 gave the
 * ids; one built with Gradle, AGP's: the check is the same.
 */
internal object KompozResourcesCheck {
    const val EXTRA = "dev.kompozr.check.resources"

    private val TYPES = listOf(
        "string", "plurals", "array", "drawable", "mipmap", "layout", "xml", "raw", "font", "color", "dimen",
        "integer", "bool", "id", "attr", "style", "anim", "animator", "interpolator", "menu", "transition", "fraction",
    )

    fun runIfAsked(activity: Activity) {
        val packages = activity.intent?.getStringExtra(EXTRA) ?: return
        if (activity.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0) return
        val failures = mutableListOf<String>()
        var resources = 0
        var strings = 0
        val locales = activity.assets.locales.filter { it.isNotEmpty() }.distinct()
        val localized = locales.map { tag ->
            val configuration = Configuration(activity.resources.configuration)
            configuration.setLocale(Locale.forLanguageTag(tag))
            activity.createConfigurationContext(configuration).resources
        }
        for (pkg in packages.split(',').map(String::trim).filter(String::isNotEmpty)) {
            var found = 0
            for (type in TYPES) {
                val r = try {
                    Class.forName("$pkg.R\$$type", true, activity.classLoader)
                } catch (_: ClassNotFoundException) {
                    continue
                }
                found++
                for (field in r.declaredFields) {
                    if (!Modifier.isStatic(field.modifiers) || field.type != Int::class.javaPrimitiveType) continue
                    val id = field.getInt(null)
                    resources++
                    try {
                        val name = activity.resources.getResourceEntryName(id)
                        val actual = activity.resources.getResourceTypeName(id)
                        // (a style's R field has `_` where its name has `.`)
                        if (name.replace('.', '_') != field.name || actual != type) {
                            failures += "$pkg.R.$type.${field.name} = 0x${id.toString(16)} is $actual/$name"
                        } else if (type == "string") {
                            activity.resources.getString(id)
                            for (res in localized) res.getString(id)
                            strings++
                        }
                    } catch (e: Exception) {
                        failures += "$pkg.R.$type.${field.name} = 0x${id.toString(16)}: $e"
                    }
                }
            }
            if (found == 0) failures += "$pkg: no R class"
        }
        if (failures.isEmpty()) {
            Log.i("KompozR", "resources check: ok: $resources resources of $packages, $strings strings in ${locales.size} locales")
        } else {
            for (f in failures.take(50)) Log.e("KompozR", "resources check: $f")
            Log.e("KompozR", "resources check: failed: ${failures.size} of $resources resources")
        }
    }
}
