// The kompoz tool's actions (Tools, KompozR): New App, Add Library, Remove Library, Doctor, Package App. Each runs
// `kompoz` (KompozRTool.kt) in the selected file's app, its output in the Run tool window.
package com.plyg.kompozr

import com.intellij.execution.RunContentExecutor
import com.intellij.execution.configurations.GeneralCommandLine
import com.intellij.execution.process.KillableColoredProcessHandler
import com.intellij.execution.process.ProcessAdapter
import com.intellij.execution.process.ProcessEvent
import com.intellij.ide.impl.ProjectUtil
import com.intellij.notification.NotificationGroupManager
import com.intellij.notification.NotificationType
import com.intellij.openapi.actionSystem.ActionUpdateThread
import com.intellij.openapi.actionSystem.AnAction
import com.intellij.openapi.actionSystem.AnActionEvent
import com.intellij.openapi.actionSystem.CommonDataKeys
import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.project.Project
import com.intellij.openapi.ui.DialogWrapper
import com.intellij.openapi.ui.Messages
import com.intellij.openapi.util.SystemInfo
import com.intellij.ui.dsl.builder.bindSelected
import com.intellij.ui.dsl.builder.bindText
import com.intellij.ui.dsl.builder.panel
import java.io.File
import javax.swing.JComponent

object KompozRToolRunner {
    private fun platform() = when {
        SystemInfo.isWindows -> KompozRServer.Platform.WINDOWS
        SystemInfo.isMac -> KompozRServer.Platform.MAC
        else -> KompozRServer.Platform.OTHER
    }

    /** `kompoz <args>` run in `dir`, its output in the Run tool window; `done` with its exit code. */
    fun run(project: Project?, title: String, args: List<String>, dir: File?, done: (Int) -> Unit = {}) {
        val tool = KompozRTool.find(KompozRSettings.getInstance().toolPath, System.getenv(), platform())
        if (tool == null) {
            NotificationGroupManager.getInstance().getNotificationGroup("KompozR")
                .createNotification("kompoz not found", KompozRTool.notFoundMessage(), NotificationType.WARNING)
                .notify(project)
            return
        }
        if (dir == null) {
            Messages.showWarningDialog(project, "Open the app's project first.", "KompozR")
            return
        }
        val command = GeneralCommandLine(listOf(tool) + args).withWorkDirectory(dir).withParentEnvironmentType(GeneralCommandLine.ParentEnvironmentType.CONSOLE)
        val handler = KillableColoredProcessHandler(command)
        handler.addProcessListener(object : ProcessAdapter() {
            override fun processTerminated(event: ProcessEvent) {
                ApplicationManager.getApplication().invokeLater { done(event.exitCode) }
            }
        })
        if (project != null) {
            RunContentExecutor(project, handler).withTitle(title).withActivateToolWindow(true).run()
        } else {
            handler.startNotify()
        }
    }

    /** The selected file's app (its crate's folder), else the project's. */
    fun appFolder(e: AnActionEvent): File? {
        val file = e.getData(CommonDataKeys.VIRTUAL_FILE)?.takeIf { it.isInLocalFileSystem }?.let { File(it.path) }
        return KompozRTool.appFolder(file, e.project?.basePath?.let(::File))
    }
}

abstract class KompozRToolAction : AnAction() {
    override fun getActionUpdateThread() = ActionUpdateThread.BGT
}

/** Tools, KompozR, New App: `kompoz new`, then the app opened. */
class KompozRNewAppAction : KompozRToolAction() {
    private class Choices : DialogWrapper(true) {
        var name = "my-app"
        var folder = System.getProperty("user.home")
        var rust = false
        var android = false
        var web = false

        init {
            title = "New KompozR App"
            init()
        }

        override fun createCenterPanel(): JComponent = panel {
            row("Name:") { textField().bindText(::name).comment("Its crate's: lowercase letters, digits, - and _.") }
            row("Folder:") { textField().bindText(::folder).comment("The app is made in <folder>/<name>.") }
            row { checkBox("Its UI in Rust (else in Kotlin's syntax, src/app.kt)").bindSelected(::rust) }
            row { checkBox("With its Android project (android/)").bindSelected(::android) }
            row { checkBox("With its web page").bindSelected(::web) }
        }
    }

    override fun actionPerformed(e: AnActionEvent) {
        val project = e.project
        val choices = Choices()
        project?.basePath?.let { base -> File(base).parentFile?.let { choices.folder = it.path } }
        if (!choices.showAndGet()) return
        val name = choices.name.trim()
        KompozRTool.appNameProblem(name)?.let {
            Messages.showErrorDialog(project, it, "New KompozR App")
            return
        }
        val args = KompozRTool.newArguments(name, choices.folder, choices.rust, choices.android, choices.web)
        KompozRToolRunner.run(project, "kompoz new $name", args, File(choices.folder)) { code ->
            if (code == 0 && Messages.showYesNoDialog(project, "$name made. Open it?", "New KompozR App", null) == Messages.YES) {
                ProjectUtil.openOrImport(File(choices.folder, name).toPath())
            }
        }
    }
}

/** Tools, KompozR, Add Library / Remove Library: `kompoz add|remove` in the selected file's app. */
abstract class KompozRLibraryAction(private val verb: String) : KompozRToolAction() {
    override fun actionPerformed(e: AnActionEvent) {
        val project = e.project
        val prompt = if (verb == "add") {
            "The libraries to add (KompozR's: media, camera, icons…; a feature; or any crate, name@version):"
        } else {
            "The libraries to remove:"
        }
        val typed = Messages.showInputDialog(project, prompt, "KompozR: ${verb.replaceFirstChar(Char::uppercase)} Library", null) ?: return
        // (the prebuilt parts a library needs are downloaded only when the user says so here)
        val fetch = verb == "add" && Messages.showYesNoDialog(
            project,
            "Download and install the prebuilt parts these libraries need on this machine (GStreamer, WPE WebKit, libmpv…), where the system has none?",
            "KompozR: Add Library",
            null,
        ) == Messages.YES
        val args = KompozRTool.libraryArguments(verb, typed, fetch)
        if (args.isEmpty()) return
        KompozRToolRunner.run(project, "kompoz ${args.joinToString(" ")}", args, KompozRToolRunner.appFolder(e))
    }
}

class KompozRAddLibraryAction : KompozRLibraryAction("add")

class KompozRRemoveLibraryAction : KompozRLibraryAction("remove")

/** Tools, KompozR, Doctor: `kompoz doctor`, the toolchain's report and whether the app's packages go together. */
class KompozRDoctorAction : KompozRToolAction() {
    override fun actionPerformed(e: AnActionEvent) {
        KompozRToolRunner.run(e.project, "kompoz doctor", listOf("doctor"), KompozRToolRunner.appFolder(e))
    }
}

/** Tools, KompozR, Package App: `kompoz package <platform>` in the selected file's app. */
class KompozRPackageAction : KompozRToolAction() {
    override fun actionPerformed(e: AnActionEvent) {
        val project = e.project
        val options = KompozRTool.PLATFORMS.toTypedArray()
        val chosen = Messages.showChooseDialog(project, "Package the app for:", "KompozR: Package App", null, options, options[0])
        if (chosen < 0) return
        val check = Messages.showYesNoDialog(project, "Run each package as a user gets it (--check)?", "KompozR: Package App", null) == Messages.YES
        val args = KompozRTool.packageArguments(options[chosen], check)
        KompozRToolRunner.run(project, "kompoz ${args.joinToString(" ")}", args, KompozRToolRunner.appFolder(e))
    }
}
