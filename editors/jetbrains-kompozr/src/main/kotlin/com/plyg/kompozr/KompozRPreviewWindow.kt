// The preview pane in RustRover and CLion: the "KompozR Previews" tool window, showing the selected editor's source's
// previews (#[preview], @Preview) as kompoz-lsp draws them on each save (its `kompoz/previews` notification, taken
// by KompozRLspClient), each under its name (clicked: its line), a build's errors or why a preview wasn't drawn in
// their place; it follows the editor from source to source, and its Refresh asks for them to be drawn again.
package com.plyg.kompozr

import com.intellij.icons.AllIcons
import com.intellij.openapi.Disposable
import com.intellij.openapi.actionSystem.AnAction
import com.intellij.openapi.actionSystem.AnActionEvent
import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.components.Service
import com.intellij.openapi.components.service
import com.intellij.openapi.fileEditor.FileEditorManager
import com.intellij.openapi.fileEditor.FileEditorManagerEvent
import com.intellij.openapi.fileEditor.FileEditorManagerListener
import com.intellij.openapi.fileEditor.OpenFileDescriptor
import com.intellij.openapi.project.DumbAware
import com.intellij.openapi.project.Project
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.openapi.wm.ToolWindow
import com.intellij.openapi.wm.ToolWindowFactory
import com.intellij.openapi.wm.ToolWindowManager
import com.intellij.platform.lsp.api.LspClientManager
import com.intellij.ui.components.JBLabel
import com.intellij.ui.components.JBScrollPane
import com.intellij.ui.components.ActionLink
import com.intellij.ui.content.ContentFactory
import com.intellij.util.ui.JBUI
import com.intellij.util.ui.UIUtil
import com.intellij.ui.scale.JBUIScale
import java.awt.BorderLayout
import java.awt.Image
import java.io.File
import javax.imageio.ImageIO
import javax.swing.BoxLayout
import javax.swing.ImageIcon
import javax.swing.JComponent
import javax.swing.JPanel
import javax.swing.JTextArea

const val PREVIEW_TOOL_WINDOW = "KompozR Previews"

/** The project's previews: the model, and the pane showing them (when its tool window has been made). */
@Service(Service.Level.PROJECT)
class KompozRPreviewService(private val project: Project) : Disposable {
    val model = KompozRPreviewModel()
    private var panel: KompozRPreviewPanel? = null

    fun attach(panel: KompozRPreviewPanel) {
        this.panel = panel
    }

    /** kompoz-lsp's `kompoz/previews` (on its client's thread). */
    fun told(uri: String, state: String, previews: List<PreviewItem>, error: String?) {
        model.update(uri, state, previews, error)
        ApplicationManager.getApplication().invokeLater({ panel?.changed(uri) }, project.disposed)
    }

    /** A source's previews drawn now (kompoz-lsp's `kompoz/renderPreviews`). */
    fun request(file: VirtualFile) {
        val clients = LspClientManager.getInstance(project).getClients(KompozRLspIntegrationProvider::class.java)
        val client = clients.firstOrNull() ?: return
        val uri = client.descriptor.getFileUri(file)
        client.sendNotification { (it as KompozRLanguageServer).renderPreviews(com.google.gson.JsonObject().apply { addProperty("uri", uri) }) }
    }

    /** The URI kompoz-lsp knows `file` by. */
    fun uriOf(file: VirtualFile): String? =
        LspClientManager.getInstance(project).getClients(KompozRLspIntegrationProvider::class.java).firstOrNull()?.descriptor?.getFileUri(file)

    override fun dispose() {
        panel = null
    }
}

class KompozRPreviewToolWindowFactory : ToolWindowFactory, DumbAware {
    override fun createToolWindowContent(project: Project, toolWindow: ToolWindow) {
        val panel = KompozRPreviewPanel(project)
        val content = ContentFactory.getInstance().createContent(panel.component, "", false)
        content.setDisposer(panel)
        toolWindow.contentManager.addContent(content)
        project.service<KompozRPreviewService>().attach(panel)
        val refresh = object : AnAction("Refresh", "Draw the previews again", AllIcons.Actions.Refresh) {
            override fun actionPerformed(e: AnActionEvent) = panel.refresh()
        }
        toolWindow.setTitleActions(listOf(refresh))
    }
}

class KompozRPreviewPanel(private val project: Project) : Disposable {
    private val list = JPanel().apply { layout = BoxLayout(this, BoxLayout.Y_AXIS); border = JBUI.Borders.empty(8) }
    val component: JComponent = JPanel(BorderLayout()).apply { add(JBScrollPane(list), BorderLayout.CENTER) }
    private var file: VirtualFile? = null

    init {
        project.messageBus.connect(this).subscribe(FileEditorManagerListener.FILE_EDITOR_MANAGER, object : FileEditorManagerListener {
            override fun selectionChanged(event: FileEditorManagerEvent) {
                event.newFile?.let(::follow)
            }
        })
        FileEditorManager.getInstance(project).selectedFiles.firstOrNull()?.let(::follow)
    }

    /** The selected editor's source shown (asked for when nothing was drawn of it yet). */
    fun follow(file: VirtualFile) {
        if (!KompozRSources.isKotlin(file) && file.extension?.lowercase() != "rs") return
        this.file = file
        render()
        val service = project.service<KompozRPreviewService>()
        val uri = service.uriOf(file)
        if (uri != null && service.model.get(uri) == null) service.request(file)
    }

    fun refresh() {
        file?.let { project.service<KompozRPreviewService>().request(it) }
    }

    fun changed(uri: String) {
        val file = file ?: return
        if (project.service<KompozRPreviewService>().uriOf(file) == uri) render()
    }

    private fun render() {
        list.removeAll()
        val file = file
        if (file == null) {
            list.add(JBLabel("Open a Rust or Kotlin source with previews."))
        } else {
            list.add(JBLabel(file.name).apply { font = font.deriveFont(font.size2D + 2f) })
            val service = project.service<KompozRPreviewService>()
            val source = service.uriOf(file)?.let(service.model::get)
            KompozRPreviewModel.status(source)?.let { list.add(note(it, source?.error != null)) }
            for (p in source?.previews ?: emptyList()) list.add(item(file, p))
        }
        list.revalidate()
        list.repaint()
    }

    private fun note(text: String, error: Boolean): JComponent = JTextArea(text).apply {
        isEditable = false
        lineWrap = true
        wrapStyleWord = true
        isOpaque = false
        foreground = if (error) UIUtil.getErrorForeground() else UIUtil.getContextHelpForeground()
        alignmentX = 0f
    }

    private fun item(file: VirtualFile, p: PreviewItem): JComponent {
        val box = JPanel().apply {
            layout = BoxLayout(this, BoxLayout.Y_AXIS)
            border = JBUI.Borders.empty(10, 0)
            alignmentX = 0f
            isOpaque = false
        }
        val name = ActionLink("${p.name}  (line ${p.line})") {
            OpenFileDescriptor(project, file, (p.line - 1).coerceAtLeast(0), 0).navigate(true)
        }.apply { alignmentX = 0f }
        box.add(name)
        if (p.error != null) {
            box.add(note(p.error, true))
        } else {
            // (read afresh: a PNG keeps its name as it is drawn again)
            val image = runCatching { ImageIO.read(File(p.png)) }.getOrNull()
            if (image == null) {
                box.add(note("${p.png}: not readable", true))
            } else {
                val (w, h) = KompozRPreviewModel.shownSize(image.width, image.height, JBUIScale.scale(1f))
                box.add(JBLabel(ImageIcon(image.getScaledInstance(w, h, Image.SCALE_SMOOTH))).apply { alignmentX = 0f })
            }
        }
        return box
    }

    override fun dispose() {}
}

/** Tools, KompozR: Show Previews: the pane shown, the selected source's previews drawn now. */
class KompozRShowPreviewsAction : AnAction(), DumbAware {
    override fun actionPerformed(e: AnActionEvent) {
        val project = e.project ?: return
        val window = ToolWindowManager.getInstance(project).getToolWindow(PREVIEW_TOOL_WINDOW) ?: return
        window.show {
            FileEditorManager.getInstance(project).selectedFiles.firstOrNull()?.let { project.service<KompozRPreviewService>().request(it) }
        }
    }

    override fun getActionUpdateThread() = com.intellij.openapi.actionSystem.ActionUpdateThread.BGT
}
