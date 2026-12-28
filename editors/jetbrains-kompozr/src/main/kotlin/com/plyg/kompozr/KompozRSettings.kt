// KompozR's settings (Settings, Tools, KompozR): the kompoz-lsp to run, its extra arguments, the shadow-project
// bridge, and the kompoz tool the actions run. Applied with another server or other arguments, they restart the
// servers of the open projects for their open files.
package com.plyg.kompozr

import com.intellij.openapi.components.PersistentStateComponent
import com.intellij.openapi.components.Service
import com.intellij.openapi.components.State
import com.intellij.openapi.components.Storage
import com.intellij.openapi.components.service
import com.intellij.openapi.options.BoundConfigurable
import com.intellij.openapi.project.ProjectManager
import com.intellij.ui.dsl.builder.COLUMNS_LARGE
import com.intellij.ui.dsl.builder.bindSelected
import com.intellij.ui.dsl.builder.bindText
import com.intellij.ui.dsl.builder.columns
import com.intellij.ui.dsl.builder.panel
import com.intellij.util.execution.ParametersListUtil

@Service(Service.Level.APP)
@State(name = "KompozRSettings", storages = [Storage("kompozr.xml")])
class KompozRSettings : PersistentStateComponent<KompozRSettings.Values> {
    class Values {
        var serverPath: String = ""
        var extraArgs: String = ""
        var shadowEnabled: Boolean = true
        var shadowRustAnalyzerPath: String = ""
        var toolPath: String = ""
    }

    private var values = Values()

    override fun getState(): Values = values

    override fun loadState(state: Values) {
        values = state
    }

    var serverPath: String
        get() = values.serverPath
        set(value) {
            values.serverPath = value.trim()
        }

    var extraArgs: String
        get() = values.extraArgs
        set(value) {
            values.extraArgs = value.trim()
        }

    var shadowEnabled: Boolean
        get() = values.shadowEnabled
        set(value) {
            values.shadowEnabled = value
        }

    var shadowRustAnalyzerPath: String
        get() = values.shadowRustAnalyzerPath
        set(value) {
            values.shadowRustAnalyzerPath = value.trim()
        }

    var toolPath: String
        get() = values.toolPath
        set(value) {
            values.toolPath = value.trim()
        }

    /** What the server is started with: applied changed, the servers are restarted (the tool's path isn't). */
    fun serverLaunch(): List<Any> = listOf(serverPath, extraArgs, shadowEnabled, shadowRustAnalyzerPath)

    /** The extra arguments as a command line's (quotes kept together). */
    fun extraArguments(): List<String> = ParametersListUtil.parse(extraArgs)

    companion object {
        fun getInstance(): KompozRSettings = service()
    }
}

class KompozRConfigurable : BoundConfigurable("KompozR") {
    override fun createPanel() = panel {
        val settings = KompozRSettings.getInstance()
        row("kompoz-lsp:") {
            textField()
                .bindText(settings::serverPath)
                .columns(COLUMNS_LARGE)
                .comment(
                    "Empty: KOMPOZ_LSP from the environment, else the newest kompoz-lsp built in the file's own Cargo workspace " +
                        "(its target/, CARGO_TARGET_DIR), else in the project's target directories, else kompoz-lsp on PATH, else in " +
                        "~/.cargo/bin or the platform's install directories. A relative path is the file's Cargo workspace's. A path " +
                        "set here or in KOMPOZ_LSP that isn't there is said so.",
                )
        }
        row("Extra arguments:") {
            expandableTextField()
                .bindText(settings::extraArgs)
                .columns(COLUMNS_LARGE)
                .comment("Given to kompoz-lsp after its own (--lsp --no-rust-analyzer: the IDE has its own Rust).")
        }
        row("kompoz tool:") {
            textField()
                .bindText(settings::toolPath)
                .columns(COLUMNS_LARGE)
                .comment(
                    "The kompoz tool the actions run (Tools, KompozR). Empty: KOMPOZ_TOOL from the environment, else kompoz on " +
                        "PATH, else in ~/.cargo/bin or the platform's install directories. Install: ${KompozRTool.INSTALL}",
                )
        }
        group("Shadow-Project Bridge") {
            row {
                checkBox("Enabled")
                    .bindSelected(settings::shadowEnabled)
                    .comment(
                        "A rust-analyzer over the Rust the Kotlin translates to, started when first needed: rustc's type " +
                            "errors and type-accurate hovers on the Kotlin's lines. Off: --no-shadow.",
                    )
            }
            row("rust-analyzer:") {
                textField()
                    .bindText(settings::shadowRustAnalyzerPath)
                    .columns(COLUMNS_LARGE)
                    .comment("The bridge's rust-analyzer (--shadow-rust-analyzer). Empty: kompoz-lsp's own choice, rust-analyzer on PATH.")
            }
        }
    }

    override fun apply() {
        val settings = KompozRSettings.getInstance()
        val before = settings.serverLaunch()
        super.apply()
        if (settings.serverLaunch() == before) return
        for (project in ProjectManager.getInstance().openProjects) {
            // (a kompoz-lsp still not found with the new settings is said again)
            if (!project.isDisposed) KompozRServerMissing.forget(project)
        }
        // (each project's servers stopped, then started for its open files: see KompozRLspReload)
        kompozrLspReload().restart()
    }
}
