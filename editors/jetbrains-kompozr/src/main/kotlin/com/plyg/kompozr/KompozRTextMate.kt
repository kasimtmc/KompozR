// KompozR's Kotlin grammar for .kr files (KompozR's Kotlin syntax; the IDEs this plugin is for have no Kotlin of
// their own: a .kr file is a TextMate one). The bundle is a directory in the plugin's, textmate/kotlin (build.gradle.kts puts it there): the
// TextMate plugin reads bundles from directories, not from inside a jar.
package com.plyg.kompozr

import com.intellij.ide.plugins.cl.PluginAwareClassLoader
import com.intellij.openapi.extensions.PluginDescriptor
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
        /**
         * Set as the plugin is unloaded: its bundle is none from then on. The TextMate plugin reads its bundles'
         * providers once, as it starts, and not again when a plugin with one is loaded or unloaded without a
         * restart: KompozRDynamicLoad has it read them again then.
         */
        @Volatile
        var unloading = false

        // (the plugin's own descriptor, by the class loader the IDE gave it)
        fun ownDescriptor(): PluginDescriptor? =
            (KompozRTextMateBundles::class.java.classLoader as? PluginAwareClassLoader)?.pluginDescriptor
    }
}
