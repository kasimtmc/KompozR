// What this plugin does as it is loaded or unloaded without a restart (installed, updated, turned on or off): the
// TextMate bundles read again, kompoz-lsp started for the files already open, and stopped before the plugin goes.
package com.plyg.kompozr

import com.intellij.ide.plugins.DynamicPluginListener
import com.intellij.ide.plugins.IdeaPluginDescriptor
import com.intellij.openapi.application.ReadAction
import com.intellij.openapi.components.serviceIfCreated
import com.intellij.openapi.fileEditor.FileEditorManager
import com.intellij.openapi.progress.ProgressManager
import com.intellij.openapi.project.Project
import com.intellij.openapi.project.ProjectManager
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.platform.lsp.api.LspClientDescriptor
import com.intellij.platform.lsp.api.LspClientManager
import com.intellij.platform.lsp.api.LspIntegrationProvider
import com.intellij.util.concurrency.AppExecutorUtil
import org.jetbrains.plugins.textmate.TextMateService

/**
 * The platform asks an LSP provider about a file as it is opened or selected, and about the open files as a project
 * opens; a provider loaded later is asked about the files already open only through `startClientsIfNeeded`, which
 * the LSP client manager calls when the extension is added if that manager exists already (it is made as a project
 * opens only when some provider is installed then) and which passes over open files outside the project's content.
 * In RustRover 2026.3 a dynamic load asked this plugin about no open file: `.kr` files kept the TextMate colors
 * alone, without kompoz-lsp's, its errors or its completion, until another file was opened or the IDE restarted.
 * So the provider is asked here about every open file of every open project, as the platform asks it about a file
 * opened, and the clients it asks for are started (`LspClientManager.ensureClientStarted`: one for each server,
 * however often asked). Once a server runs, the platform gives it the open files it takes and highlights them again
 * with its semantic tokens. Files opened afterwards are the platform's own (its file editor listener asks every
 * provider loaded, making the manager when needed).
 *
 * Unloaded, the clients are stopped first, while the plugin's classes are still loaded: no server is left running,
 * and none holds the plugin's class loader (the platform also stops them as the extension is removed, when its
 * manager exists).
 */
class KompozRDynamicLoad : DynamicPluginListener {
    override fun pluginLoaded(pluginDescriptor: IdeaPluginDescriptor) {
        if (!isThisPlugin(pluginDescriptor)) return
        KompozRTextMateBundles.unloading = false
        TextMateService.getInstance().reloadEnabledBundles()
        kompozrLspReload().loaded()
    }

    override fun beforePluginUnload(pluginDescriptor: IdeaPluginDescriptor, isUpdate: Boolean) {
        if (!isThisPlugin(pluginDescriptor)) return
        kompozrLspReload().unloading()
        // (its provider still registered here, and its classes loaded: it answers none from now on)
        KompozRTextMateBundles.unloading = true
        TextMateService.getInstance().reloadEnabledBundles()
    }

    private fun isThisPlugin(descriptor: IdeaPluginDescriptor): Boolean =
        descriptor.pluginId == KompozRTextMateBundles.ownDescriptor()?.pluginId
}

/** [KompozRLspReload] over the IDE: its open projects and files, the provider the platform registered. */
fun kompozrLspReload() = KompozRLspReload<Project, VirtualFile, LspClientDescriptor>(
    projects = { ProjectManager.getInstance().openProjects.filter { !it.isDisposed && !it.isDefault } },
    openFiles = { project -> FileEditorManager.getInstance(project).openFiles.toList() },
    fileOpened = { project, file, start ->
        ProgressManager.checkCanceled()
        provider()?.fileOpened(project, file, object : LspIntegrationProvider.LspClientStarter {
            override fun ensureClientStarted(descriptor: LspClientDescriptor) = start(descriptor)
        })
    },
    identity = { descriptor -> descriptor.roots.map { it.path } },
    // (the provider asks for a file under a read lock, off the UI thread, as the platform asks it: started after)
    inBackground = { project, ask, then ->
        ReadAction.nonBlocking<List<LspClientDescriptor>> { ask() }
            .expireWith(project)
            .submit(AppExecutorUtil.getAppExecutorService())
            .onSuccess { then(it) }
    },
    start = { project, descriptor ->
        if (!project.isDisposed) {
            LspClientManager.getInstance(project).ensureClientStarted(KompozRLspIntegrationProvider::class.java, descriptor)
        }
    },
    // (no manager made for a project that has none: it has no clients)
    stop = { project -> project.serviceIfCreated<LspClientManager>()?.stopClients(KompozRLspIntegrationProvider::class.java) },
)

// (the instance the platform registered)
private fun provider(): LspIntegrationProvider? =
    LspIntegrationProvider.EP_NAME.findExtension(KompozRLspIntegrationProvider::class.java)

/**
 * A load's, an unload's and the settings' work with the language server, over its seams (the IDE's in
 * [kompozrLspReload], the tests' own): loaded, each open project's open files given to the provider ([fileOpened],
 * in the background [inBackground] gives), the clients it asks for started once each ([identity]: a client's roots);
 * unloading, each open project's clients stopped; restarted (Settings, Tools, KompozR applied with another server
 * or its arguments), each open project's clients stopped, then started again for its open files as a load starts
 * them — not by the platform's `stopAndRestartClientsIfNeeded`, whose start is the same filtered pass that skips
 * the open files outside the project's content (a `.kr` file kept without its server). The start comes after the
 * stop: the platform starts a client asked for after a stop (its stop stamp), never one asked for before it.
 */
class KompozRLspReload<P, F, D>(
    private val projects: () -> List<P>,
    private val openFiles: (P) -> List<F>,
    private val fileOpened: (P, F, (D) -> Unit) -> Unit,
    private val identity: (D) -> Any,
    private val inBackground: (P, () -> List<D>, (List<D>) -> Unit) -> Unit,
    private val start: (P, D) -> Unit,
    private val stop: (P) -> Unit,
) {
    fun loaded() {
        for (project in projects()) {
            inBackground(project, { clientsFor(project) }) { clients -> clients.forEach { start(project, it) } }
        }
    }

    fun unloading() = projects().forEach(stop)

    fun restart() {
        for (project in projects()) {
            stop(project)
            inBackground(project, { clientsFor(project) }) { clients -> clients.forEach { start(project, it) } }
        }
    }

    /** The clients a project's open files ask for, each once, in the order first asked. */
    fun clientsFor(project: P): List<D> {
        val clients = LinkedHashMap<Any, D>()
        for (file in openFiles(project)) fileOpened(project, file) { clients.putIfAbsent(identity(it), it) }
        return clients.values.toList()
    }
}
