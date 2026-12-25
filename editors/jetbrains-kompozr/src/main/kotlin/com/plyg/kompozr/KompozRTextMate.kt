// KompozR's Kotlin grammar for .kr files (KompozR's Kotlin syntax; the IDEs this plugin is for have no Kotlin of
// their own: a .kr file is a TextMate one). The bundle is a directory in the plugin's, textmate/kotlin (build.gradle.kts puts it there): the
// TextMate plugin reads bundles from directories, not from inside a jar.
package com.plyg.kompozr

import com.intellij.ide.plugins.DynamicPluginListener
import com.intellij.ide.plugins.IdeaPluginDescriptor
import com.intellij.ide.plugins.cl.PluginAwareClassLoader
import com.intellij.openapi.extensions.PluginDescriptor
import org.jetbrains.plugins.textmate.TextMateService
import org.jetbrains.plugins.textmate.api.TextMateBundleProvider
import org.jetbrains.plugins.textmate.api.TextMateBundleProvider.PluginBundle
import java.nio.file.Files

class KompozRTextMateBundles : TextMateBundleProvider {
    override fun getBundles(): List<PluginBundle> {
        if (unloading) return emptyList()
        val bundle = ownDescriptor()?.pluginPath?.resolve("textmate")?.resolve("kotlin") ?: return emptyList()
        return if (Files.isDirectory(bundle)) listOf(PluginBundle("Kotlin (KompozR)", bundle)) else emptyList()
    }

    companion object {
        /** Set as the plugin is unloaded: its bundle is none from then on (the TextMate plugin reads them again). */
        @Volatile
        var unloading = false

        // (the plugin's own descriptor, by the class loader the IDE gave it)
        fun ownDescriptor(): PluginDescriptor? =
            (KompozRTextMateBundles::class.java.classLoader as? PluginAwareClassLoader)?.pluginDescriptor
    }
}

/**
 * The TextMate plugin reads its bundles' providers once, as it starts, and not again when a plugin with one is
 * loaded or unloaded without a restart (installed, updated, turned on or off): its bundles are read again then, so
 * .kr files are highlighted as soon as this plugin is loaded, and are not any more once it is unloaded.
 */
class KompozRTextMateReload : DynamicPluginListener {
    override fun pluginLoaded(pluginDescriptor: IdeaPluginDescriptor) {
        if (!isThisPlugin(pluginDescriptor)) return
        KompozRTextMateBundles.unloading = false
        TextMateService.getInstance().reloadEnabledBundles()
    }

    override fun beforePluginUnload(pluginDescriptor: IdeaPluginDescriptor, isUpdate: Boolean) {
        if (!isThisPlugin(pluginDescriptor)) return
        // (its provider still registered here, and its classes loaded: it answers none from now on)
        KompozRTextMateBundles.unloading = true
        TextMateService.getInstance().reloadEnabledBundles()
    }

    private fun isThisPlugin(descriptor: IdeaPluginDescriptor): Boolean =
        descriptor.pluginId == KompozRTextMateBundles.ownDescriptor()?.pluginId
}
