// kompoz-lsp, the server the plugin starts: where it is, the arguments it is given, and which files it is for. Plain
// Kotlin (no IntelliJ classes), for the unit tests; KompozRLsp.kt and KompozRSettings.kt pass the IDE's state in.
package com.plyg.kompozr

import java.io.File
import java.util.concurrent.ConcurrentHashMap

object KompozRServer {
    private val kompoz = Regex("""\bkompoz(?:_file)?!""")

    /** Whether a Rust source has KompozR's Kotlin in it (a kompoz! block, a kompoz_file!). */
    fun hasKompoz(text: CharSequence): Boolean = kompoz.containsMatchIn(text)

    private val kompozPackage = Regex("""(^|[\s.\[{,])kompoz(-[A-Za-z0-9_-]+)?\s*[=.\]]|["']kompoz(-[A-Za-z0-9_-]+)?["']""", RegexOption.MULTILINE)

    /** Whether a file is a package's manifest: by its name. */
    fun isManifest(name: String): Boolean = name == "Cargo.toml"

    /**
     * Whether a manifest names a KompozR package (kompoz, kompoz-camera …): as a dependency's key, a table's name or
     * a renamed dependency's `package`. kompoz-lsp checks such a manifest's KompozR packages for going together.
     */
    fun namesKompozR(text: CharSequence): Boolean = kompozPackage.containsMatchIn(text)

    /** The language the server is told a file is in, by its name: a manifest's, a .kr file's, else Rust. */
    fun languageId(name: String): String = when {
        isManifest(name) -> "toml"
        name.substringAfterLast('.', "").lowercase() == "kr" -> "kompozr"
        else -> "rust"
    }

    /**
     * kompoz-lsp's arguments: --lsp, and --no-rust-analyzer (the IDE has its own Rust); the shadow-project bridge's
     * rust-analyzer (--shadow-rust-analyzer PATH, when one is set) or no bridge (--no-shadow); then the extra
     * arguments.
     */
    fun arguments(shadow: Boolean, shadowRustAnalyzer: String, extraArgs: List<String>): List<String> = buildList {
        add("--lsp")
        add("--no-rust-analyzer")
        if (!shadow) add("--no-shadow")
        else if (shadowRustAnalyzer.isNotBlank()) addAll(listOf("--shadow-rust-analyzer", shadowRustAnalyzer.trim()))
        addAll(extraArgs)
    }

    /** The platforms whose install directories differ (installDirectories). */
    enum class Platform { WINDOWS, MAC, OTHER }

    /**
     * Where kompoz-lsp was looked for, and what was found: the kompoz-lsp to start (none when it wasn't found:
     * nothing is started then); the one asked for in the settings or in KOMPOZ_LSP, by which, when it isn't there or
     * isn't a program; the places looked in, in order, for the notification that it wasn't found.
     */
    data class Found(val server: String?, val set: Pair<String, String>? = null, val looked: List<String> = emptyList())

    /**
     * Where kompoz-lsp is for a file (editors/server-lookup.json is the rule, and the cases both editors' tests run):
     * the setting; else KOMPOZ_LSP from the environment (a set one that isn't there is none: the one asked for, not
     * another; a relative path is the file's Cargo workspace's, else the project's); else the newest built in the
     * file's own Cargo workspace (workspaceOf, workspaceTargets); else the newest built in a target directory of the
     * project (targetDirectories, builtIn; projectDir is none for a file outside the project, as LightEdit's are);
     * else kompoz-lsp on PATH; else in a directory programs are installed in that an IDE started from the desktop may
     * not have on its PATH (installDirectories: ~/.cargo/bin first; the tests pass their own); else none.
     */
    fun find(
        setting: String,
        env: Map<String, String>,
        projectDir: File?,
        platform: Platform,
        installed: List<File> = installDirectories(env, platform),
        file: File? = null,
    ): Found {
        val windows = platform == Platform.WINDOWS
        val name = if (windows) "kompoz-lsp.exe" else "kompoz-lsp"
        val workspace = file?.let(::workspaceOf)
        val set = setting.trim().takeIf { it.isNotEmpty() }?.let { "Settings, Tools, KompozR" to it }
            ?: env["KOMPOZ_LSP"]?.trim()?.takeIf { it.isNotEmpty() }?.let { "KOMPOZ_LSP" to it }
        if (set != null) {
            val server = executable(set.second, env, workspace ?: projectDir, windows, installed)
            return if (server != null) Found(server) else Found(null, set, listOf("${set.first} (${set.second})"))
        }
        val own = workspace?.let { workspaceTargets(env, it) }.orEmpty()
        val project = targetDirectories(env, projectDir).filter { it !in own }
        val looked = (own + project).map { it.path } + "PATH" + installed.map { it.path }
        for (targets in listOf(own, project)) {
            targets.mapNotNull { builtIn(it, name) }.maxByOrNull { it.lastModified() }?.let { return Found(it.path, looked = looked) }
        }
        val server = onPath(name, env, windows) ?: installed.map { File(it, name) }.firstOrNull(::isProgram)?.path
        return Found(server, looked = looked)
    }

    private val workspaceTable = Regex("""(?m)^\s*\[workspace[.\]]""")
    private val packageWorkspace = Regex("""(?m)^\s*workspace\s*=\s*["']([^"']+)["']""")

    /** A Cargo.toml as the workspace lookup reads it: its stamp (modification time, size), a [workspace] table, package.workspace. */
    private data class Manifest(val stamp: Pair<Long, Long>, val workspace: Boolean, val named: String?)

    private val manifests = ConcurrentHashMap<String, Manifest>()  // by path

    // (read again only when it changed: the IDE asks which client a file is for often)
    private fun manifest(file: File): Manifest? {
        if (!file.isFile) return null
        val stamp = file.lastModified() to file.length()
        manifests[file.path]?.let { if (it.stamp == stamp) return it }
        val text = runCatching { file.readText() }.getOrNull() ?: return null
        return Manifest(stamp, workspaceTable.containsMatchIn(text), packageWorkspace.find(text)?.groupValues?.get(1))
            .also { manifests[file.path] = it }
    }

    /**
     * A file's Cargo workspace: the nearest directory above it whose Cargo.toml has a [workspace] table (or the one its
     * package's package.workspace names), else the nearest one with a Cargo.toml (a package of its own), else none.
     */
    fun workspaceOf(file: File): File? {
        var pkg: File? = null
        for (dir in generateSequence(file.absoluteFile.parentFile) { it.parentFile }) {
            val manifest = manifest(File(dir, "Cargo.toml")) ?: continue
            if (manifest.workspace) return dir
            if (pkg == null) {
                if (manifest.named != null) return File(dir, manifest.named).normalize()
                pkg = dir
            }
        }
        return pkg
    }

    /** The project's directory where the file is in it, else none (a file opened from elsewhere, LightEdit's). */
    fun projectOf(file: File, projectDir: File?): File? =
        projectDir?.takeIf { file.absoluteFile.toPath().normalize().startsWith(it.absoluteFile.toPath().normalize()) }

    /**
     * The root a file's server runs for (one server for each, with its own kompoz-lsp: a checkout nested in the
     * project has its own): the file's Cargo workspace, else the project's directory where the file is in it, else
     * the file's own directory.
     */
    fun rootOf(file: File, projectDir: File?): File =
        workspaceOf(file) ?: projectOf(file, projectDir) ?: file.absoluteFile.parentFile

    /** A Cargo workspace's own target directories: its target/, CARGO_TARGET_DIR's (a relative one the workspace's). */
    fun workspaceTargets(env: Map<String, String>, workspace: File): List<File> {
        val targets = LinkedHashSet<File>()
        targets.add(File(workspace, "target"))
        cargoTargetDir(env)?.let { dir -> targets.add(File(dir).let { if (it.isAbsolute) it else File(workspace, dir) }) }
        return targets.toList()
    }

    private fun cargoTargetDir(env: Map<String, String>): String? =
        (env["CARGO_TARGET_DIR"]?.takeIf { it.isNotBlank() } ?: env["CARGO_BUILD_TARGET_DIR"])?.trim()?.takeIf { it.isNotEmpty() }

    // A path as it is (a relative one from the directory given: the file's workspace, else the project's, where the
    // server runs), where it is a program; a name on PATH or in the install directories (on Windows with .exe added,
    // as the server's own name has it).
    private fun executable(command: String, env: Map<String, String>, base: File?, windows: Boolean, installed: List<File>): String? {
        if (command.contains('/') || command.contains('\\')) {
            val file = File(command).let { if (it.isAbsolute || base == null) it else File(base, command) }
            return file.takeIf(::isProgram)?.path
        }
        val name = if (windows && !command.lowercase().endsWith(".exe")) "$command.exe" else command
        return onPath(name, env, windows) ?: installed.map { File(it, name) }.firstOrNull(::isProgram)?.path
    }

    private fun isProgram(file: File): Boolean = file.isFile && file.canExecute()

    private fun subdirectories(dir: File): List<File> = dir.listFiles(File::isDirectory)?.sortedBy { it.name }.orEmpty()

    /**
     * The Cargo target directories kompoz-lsp may be built in: the project's target/; the target/ of the Cargo
     * workspace the project is in (an ancestor with a Cargo.toml: a member crate opened on its own); the target/ of a
     * Cargo project directly in it (KompozR's repository checked out in it, a submodule); and CARGO_TARGET_DIR's (or
     * CARGO_BUILD_TARGET_DIR's), absolute or the project's.
     */
    fun targetDirectories(env: Map<String, String>, projectDir: File?): List<File> {
        val targets = LinkedHashSet<File>()
        if (projectDir != null) {
            targets.add(File(projectDir, "target"))
            generateSequence(projectDir.absoluteFile.parentFile) { it.parentFile }
                .filter { File(it, "Cargo.toml").isFile }
                .forEach { targets.add(File(it, "target")) }
            subdirectories(projectDir).filter { File(it, "Cargo.toml").isFile }.forEach { targets.add(File(it, "target")) }
        }
        cargoTargetDir(env)?.let { dir ->
            val file = File(dir)
            if (file.isAbsolute) targets.add(file) else projectDir?.let { targets.add(File(it, dir)) }
        }
        return targets.toList()
    }

    /**
     * The newest kompoz-lsp built in a target directory: in a profile's directory (debug, release, a custom
     * profile's), or in one under a target triple's (cargo build --target: target/<triple>/<profile>; a triple has
     * dashes in its name, so a profile's own subdirectories, deps/ and build/, are left alone).
     */
    fun builtIn(target: File, name: String): File? =
        subdirectories(target)
            .flatMap { dir -> listOf(File(dir, name)) + if (dir.name.contains('-')) subdirectories(dir).map { File(it, name) } else emptyList() }
            .filter(::isProgram)
            .maxByOrNull { it.lastModified() }

    /**
     * The directories programs are installed in that an IDE started from the desktop may not have on its PATH (a
     * shell's profile adds them): Cargo's (CARGO_INSTALL_ROOT's bin, CARGO_HOME's, else ~/.cargo/bin: where cargo
     * install puts kompoz-lsp), then the platform's own: ~/.local/bin, Nix's profile, /usr/local/bin and Homebrew's
     * on Linux; Homebrew's (Apple silicon's, Intel's), MacPorts' and ~/.local/bin on macOS; Scoop's shims and
     * WinGet's links on Windows.
     */
    fun installDirectories(env: Map<String, String>, platform: Platform): List<File> {
        fun value(key: String) = env[key]?.trim()?.takeIf { it.isNotEmpty() }
        val home = value(if (platform == Platform.WINDOWS) "USERPROFILE" else "HOME")
        val dirs = LinkedHashSet<File>()
        value("CARGO_INSTALL_ROOT")?.let { dirs.add(File(it, "bin")) }
        (value("CARGO_HOME") ?: home?.let { File(it, ".cargo").path })?.let { dirs.add(File(it, "bin")) }
        when (platform) {
            Platform.WINDOWS -> {
                home?.let { dirs.add(File(File(it, "scoop"), "shims")) }
                value("LOCALAPPDATA")?.let { dirs.add(File(File(File(it, "Microsoft"), "WinGet"), "Links")) }
            }
            Platform.MAC -> {
                listOf("/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin").forEach { dirs.add(File(it)) }
                home?.let { dirs.add(File(File(it, ".local"), "bin")) }
            }
            Platform.OTHER -> {
                home?.let {
                    dirs.add(File(File(it, ".local"), "bin"))
                    dirs.add(File(File(it, ".nix-profile"), "bin"))
                }
                listOf("/usr/local/bin", "/home/linuxbrew/.linuxbrew/bin").forEach { dirs.add(File(it)) }
            }
        }
        return dirs.toList()
    }

    /** What the notification says when kompoz-lsp isn't found: where it was looked for, how to install it or set it. */
    fun notFoundMessage(found: Found): String {
        val what = "KompozR's language server, kompoz-lsp, answers for the Kotlin in kompoz! blocks and .kr files."
        val install = "Install it with <code>cargo install --path editors/kompoz-lsp</code> in KompozR's repository (or build it " +
            "there with <code>cargo build -p kompoz-lsp</code>), then open the file again; or set its path in Settings, Tools, KompozR."
        val set = found.set
        return if (set != null) {
            "${escape(set.first)} is ${escape(set.second)}, which isn't there or isn't a program. $what $install"
        } else {
            "$what Looked in: ${found.looked.joinToString(", ", transform = ::escape)}. $install"
        }
    }

    // (the notification's content is HTML)
    private fun escape(text: String) = text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")

    /** The file a command of this name (a file name: kompoz-lsp.exe on Windows) runs from PATH, if there is one. */
    fun onPath(name: String, env: Map<String, String>, windows: Boolean): String? {
        val path = env["PATH"] ?: env["Path"] ?: return null
        return path.split(if (windows) ';' else ':')
            .filter { it.isNotBlank() }
            .map { File(it, name) }
            .firstOrNull { it.isFile && it.canExecute() }
            ?.path
    }
}
