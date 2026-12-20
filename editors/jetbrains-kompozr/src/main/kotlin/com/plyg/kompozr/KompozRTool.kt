// The kompoz tool (KompozR's command line, its own repository: kompoz-tool), which the plugin's actions run: a new
// app, a library added or removed, the toolchain's report, a package made. Where it is and the arguments each action
// gives it. Plain Kotlin (no IntelliJ classes), for the unit tests; KompozRToolActions.kt asks the user and runs it.
package com.plyg.kompozr

import java.io.File

object KompozRTool {
    /** How to install the tool, for the notification when it isn't found. */
    const val INSTALL = "cargo install --locked --git https://github.com/kasimtmc/kompoz-tool kompoz-tool"

    /**
     * Where `kompoz` is: the setting (a path, or a name looked for as below); else KOMPOZ_TOOL from the environment;
     * else `kompoz` on PATH; else in the install directories (~/.cargo/bin first: cargo install puts it there).
     */
    fun find(
        setting: String,
        env: Map<String, String>,
        platform: KompozRServer.Platform,
        installed: List<File> = KompozRServer.installDirectories(env, platform),
    ): String? {
        val windows = platform == KompozRServer.Platform.WINDOWS
        val asked = setting.trim().ifEmpty { env["KOMPOZ_TOOL"]?.trim().orEmpty() }
        if (asked.contains('/') || asked.contains('\\')) return File(asked).takeIf { it.isFile && it.canExecute() }?.path
        val name = asked.ifEmpty { "kompoz" }.let { if (windows && !it.lowercase().endsWith(".exe")) "$it.exe" else it }
        return KompozRServer.onPath(name, env, windows)
            ?: installed.map { File(it, name) }.firstOrNull { it.isFile && it.canExecute() }?.path
    }

    fun notFoundMessage(): String =
        "KompozR's actions run the kompoz tool, which wasn't found (Settings, Tools, KompozR; KOMPOZ_TOOL; PATH; " +
            "~/.cargo/bin). Install it with <code>$INSTALL</code>."

    /** Why a name isn't one `kompoz new` takes (a crate's: lowercase letters, digits, - and _, a letter first). */
    fun appNameProblem(name: String): String? = when {
        !Regex("^[a-z][a-z0-9_-]*$").matches(name) -> "A crate's name: lowercase letters, digits, - and _, a letter first."
        name == "kompoz" || name.startsWith("kompoz-") || name.startsWith("kompoz_") -> "kompoz… names are KompozR's own."
        else -> null
    }

    fun newArguments(name: String, folder: String, rust: Boolean, android: Boolean, web: Boolean): List<String> = buildList {
        addAll(listOf("new", name, if (rust) "--rust" else "--kotlin", "--path", folder))
        if (android) add("--android")
        if (web) add("--web")
    }

    /**
     * `kompoz add|remove` of the names typed (separated by spaces or commas); with `fetch` the prebuilt parts the
     * libraries need are fetched without asking again (`--yes`: the dialog asked), else not (`--no-fetch`).
     */
    fun libraryArguments(verb: String, typed: String, fetch: Boolean): List<String> {
        val names = typed.split(Regex("[\\s,]+")).filter { it.isNotBlank() }
        if (names.isEmpty()) return emptyList()
        return buildList {
            add(verb)
            addAll(names)
            if (verb == "add") add(if (fetch) "--yes" else "--no-fetch")
        }
    }

    val PLATFORMS = listOf("linux", "windows", "macos", "android", "web")

    fun packageArguments(platform: String, check: Boolean): List<String> =
        if (check) listOf("package", platform, "--check") else listOf("package", platform)

    /** The folder an action runs in: the file's crate (the nearest folder up with a Cargo.toml), else the project's. */
    fun appFolder(file: File?, projectDir: File?): File? =
        generateSequence(file?.let { if (it.isDirectory) it else it.parentFile }) { it.parentFile }
            .firstOrNull { File(it, "Cargo.toml").isFile }
            ?: projectDir
}
