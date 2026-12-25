// kompoz-lsp, KompozR's language server, in RustRover and CLion: started for .kr files and for Rust sources with
// kompoz! (or kompoz_file!) in them, with --no-rust-analyzer: the IDE has its own Rust. It answers for the Kotlin:
// the generator's errors on the Kotlin's lines (rustc's too, through its shadow-project bridge), hovers, completion,
// going to definitions, and its colors (semantic tokens) for the Kotlin, which the IDE asks for in these files.
// And for a Cargo.toml that names a KompozR package: the compatibility of the app's KompozR libraries, on their
// dependency lines, with the server's quick fixes under Alt+Enter.
package com.plyg.kompozr

import com.intellij.execution.configurations.GeneralCommandLine
import com.intellij.notification.NotificationAction
import com.intellij.notification.NotificationGroupManager
import com.intellij.notification.NotificationType
import com.intellij.openapi.diagnostic.logger
import com.intellij.openapi.editor.DefaultLanguageHighlighterColors
import com.intellij.openapi.editor.colors.TextAttributesKey
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.openapi.options.ShowSettingsUtil
import com.intellij.openapi.project.Project
import com.intellij.openapi.util.Key
import com.intellij.openapi.util.SystemInfo
import com.intellij.util.EnvironmentUtil
import com.intellij.openapi.vfs.VfsUtilCore
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.platform.lsp.api.Lsp4jClient
import com.intellij.platform.lsp.api.LspIntegrationProvider
import com.intellij.platform.lsp.api.LspServerNotificationsHandler
import com.intellij.platform.lsp.api.ProjectWideLspClientDescriptor
import com.intellij.platform.lsp.api.customization.LspCustomization
import com.intellij.platform.lsp.api.customization.LspSemanticTokensSupport
import com.intellij.openapi.components.service
import com.intellij.psi.PsiFile
import com.google.gson.JsonObject
import org.eclipse.lsp4j.jsonrpc.services.JsonNotification
import org.eclipse.lsp4j.services.LanguageServer
import java.io.File
import java.util.concurrent.ConcurrentHashMap

private val LOG = logger<KompozRLspIntegrationProvider>()

/**
 * Which files are kompoz-lsp's: .kr files (KompozR's Kotlin syntax; Android's real Kotlin, .kt, isn't the server's),
 * Rust sources with kompoz! in them, and manifests (Cargo.toml) that name a KompozR package.
 */
object KompozRSources {
    private val known = ConcurrentHashMap<String, Pair<Long, Boolean>>()  // by path: the text's stamp, the answer

    fun isKotlin(file: VirtualFile): Boolean = file.extension?.lowercase() == "kr"

    fun isManifest(file: VirtualFile): Boolean = KompozRServer.isManifest(file.name)

    /** A source with KompozR's Kotlin in it: the files whose colors and previews are the server's. */
    fun isSource(file: VirtualFile): Boolean {
        if (isKotlin(file)) return true
        if (file.extension?.lowercase() != "rs") return false
        return asked(file, KompozRServer::hasKompoz)
    }

    fun isKompozR(file: VirtualFile): Boolean =
        if (isManifest(file)) asked(file, KompozRServer::namesKompozR) else isSource(file)

    // (a file's text asked once for each of its states: the IDE asks of every file it shows)
    private fun asked(file: VirtualFile, question: (CharSequence) -> Boolean): Boolean {
        val document = FileDocumentManager.getInstance().getCachedDocument(file)
        val stamp = document?.modificationStamp ?: file.modificationStamp
        known[file.path]?.let { (at, answer) -> if (at == stamp) return answer }
        val text = document?.charsSequence ?: runCatching { VfsUtilCore.loadText(file) }.getOrNull() ?: return false
        return question(text).also { known[file.path] = stamp to it }
    }
}

class KompozRLspIntegrationProvider : LspIntegrationProvider {
    override fun fileOpened(project: Project, file: VirtualFile, clientStarter: LspIntegrationProvider.LspClientStarter) {
        if (!KompozRSources.isKompozR(file)) return
        val platform = when {
            SystemInfo.isWindows -> KompozRServer.Platform.WINDOWS
            SystemInfo.isMac -> KompozRServer.Platform.MAC
            else -> KompozRServer.Platform.OTHER
        }
        // (the user's shell's environment: an IDE started from the desktop has a PATH of its own, without ~/.cargo/bin)
        val found = KompozRServer.find(
            KompozRSettings.getInstance().serverPath, EnvironmentUtil.getEnvironmentMap(), project.basePath?.let(::File), platform,
        )
        val server = found.server
        if (server == null) {
            // (not started: the next file opened, after kompoz-lsp is installed, looks again)
            LOG.warn("KompozR: ${file.path}: no kompoz-lsp found (looked in ${found.looked.joinToString(", ")})")
            KompozRServerMissing.tell(project, found)
            return
        }
        LOG.info("KompozR: ${file.path}: $server for it")
        clientStarter.ensureClientStarted(KompozRLspClientDescriptor(project, server))
    }
}

/** No kompoz-lsp to start: said once a project is open (again after the settings are applied), with the way to them. */
object KompozRServerMissing {
    private val told = Key.create<Boolean>("com.plyg.kompozr.serverMissingTold")

    fun tell(project: Project, found: KompozRServer.Found) {
        if (project.getUserData(told) == true) return
        project.putUserData(told, true)
        NotificationGroupManager.getInstance().getNotificationGroup("KompozR")
            .createNotification("kompoz-lsp not found", KompozRServer.notFoundMessage(found), NotificationType.WARNING)
            .addAction(NotificationAction.createSimpleExpiring("Settings") {
                ShowSettingsUtil.getInstance().showSettingsDialog(project, KompozRConfigurable::class.java)
            })
            .notify(project)
    }

    fun forget(project: Project) = project.putUserData(told, null)
}

private class KompozRLspClientDescriptor(project: Project, private val server: String) : ProjectWideLspClientDescriptor(project, "KompozR") {
    override fun isSupportedFile(file: VirtualFile): Boolean = KompozRSources.isKompozR(file)

    override fun createCommandLine(): GeneralCommandLine {
        val settings = KompozRSettings.getInstance()
        val args = KompozRServer.arguments(settings.shadowEnabled, settings.shadowRustAnalyzerPath, settings.extraArguments())
        LOG.info("KompozR: starting $server ${args.joinToString(" ")}")
        return GeneralCommandLine(listOf(server) + args).withWorkDirectory(project.basePath)
    }

    // (stage 16 T1) The previews drawn as sources are saved (kompoz-lsp's `kompoz/previews`), for the preview pane.
    override fun createInitializationOptions(): Any = JsonObject().apply { addProperty("previews", true) }

    override fun createLsp4jClient(handler: LspServerNotificationsHandler): Lsp4jClient = KompozRLsp4jClient(handler, project)

    override val lsp4jServerClass: Class<out LanguageServer> = KompozRLanguageServer::class.java

    // (by the file's name: a .kr file is KompozR's Kotlin syntax, a TextMate one in these IDEs)
    override fun getLanguageId(file: VirtualFile): String = KompozRServer.languageId(file.name)

    // The server's colors for the Kotlin (its semantic tokens; none for the Rust, which is the IDE's), asked for in
    // the files it serves. An annotation (@Kompozable) as Kotlin colors one.
    override val lspCustomization = object : LspCustomization() {
        override val semanticTokensCustomizer = object : LspSemanticTokensSupport() {
            override fun shouldAskServerForSemanticTokens(psiFile: PsiFile): Boolean =
                psiFile.virtualFile?.let(KompozRSources::isSource) == true

            override fun getTextAttributesKey(tokenType: String, modifiers: List<String>): TextAttributesKey? =
                if (tokenType == "decorator") DefaultLanguageHighlighterColors.METADATA else super.getTextAttributesKey(tokenType, modifiers)
        }
    }
}

/** kompoz-lsp's own messages to it: `kompoz/renderPreviews { uri }` (a source's previews drawn now). */
interface KompozRLanguageServer : LanguageServer {
    @JsonNotification("kompoz/renderPreviews")
    fun renderPreviews(params: JsonObject)
}

/** The client side: kompoz-lsp's `kompoz/previews`, handed to the preview pane's service. */
class KompozRLsp4jClient(handler: LspServerNotificationsHandler, private val project: Project) : Lsp4jClient(handler) {
    @JsonNotification("kompoz/previews")
    fun previews(params: JsonObject) {
        val string = { o: JsonObject, key: String -> o.get(key)?.takeIf { it.isJsonPrimitive }?.asString }
        val int = { o: JsonObject, key: String -> o.get(key)?.takeIf { it.isJsonPrimitive }?.asInt ?: 0 }
        val uri = string(params, "uri") ?: return
        val items = params.getAsJsonArray("previews")?.mapNotNull { e ->
            val o = e.takeIf { it.isJsonObject }?.asJsonObject ?: return@mapNotNull null
            PreviewItem(
                id = string(o, "id") ?: "",
                name = string(o, "name") ?: "",
                line = int(o, "line"),
                png = string(o, "png") ?: "",
                width = int(o, "width"),
                height = int(o, "height"),
                error = string(o, "error"),
            )
        } ?: emptyList()
        project.service<KompozRPreviewService>().told(uri, string(params, "state") ?: "done", items, string(params, "error"))
    }
}
