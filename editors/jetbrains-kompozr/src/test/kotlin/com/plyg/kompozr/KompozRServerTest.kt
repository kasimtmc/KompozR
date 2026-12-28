package com.plyg.kompozr

import com.google.gson.JsonParser
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class KompozRServerTest {
    @get:Rule
    val temp = TemporaryFolder()

    private fun built(file: File, millis: Long): File {
        file.parentFile.mkdirs()
        file.writeText("#!/bin/sh\n")
        file.setExecutable(true)
        file.setLastModified(millis)
        return file
    }

    @Test
    fun `the server runs without rust-analyzer, with the shadow bridge's or none, then the extra arguments`() {
        assertEquals(listOf("--lsp", "--no-rust-analyzer"), KompozRServer.arguments(true, "", emptyList()))
        assertEquals(
            listOf("--lsp", "--no-rust-analyzer", "--shadow-rust-analyzer", "/ra"),
            KompozRServer.arguments(true, " /ra ", emptyList()),
        )
        assertEquals(listOf("--lsp", "--no-rust-analyzer", "--no-shadow"), KompozRServer.arguments(false, "/ra", emptyList()))
        assertEquals(
            listOf("--lsp", "--no-rust-analyzer", "--log-file", "/tmp/a b.log"),
            KompozRServer.arguments(true, "", listOf("--log-file", "/tmp/a b.log")),
        )
    }

    @Test
    fun `Rust sources with kompoz are told from plain Rust`() {
        assertTrue(KompozRServer.hasKompoz("kompoz! {\n    fun A() {}\n}\n"))
        assertTrue(KompozRServer.hasKompoz("let p = kompoz![Text(\"a\")];"))
        assertTrue(KompozRServer.hasKompoz("kompoz::kompoz_file!(\"src/main.kr\");"))
        assertFalse(KompozRServer.hasKompoz("fn main() { println!(\"kompoz\"); }"))
        assertFalse(KompozRServer.hasKompoz("my_kompoz! {}"))
    }

    @Test
    fun `a Cargo toml that names a KompozR package is the server's, as TOML`() {
        assertTrue(KompozRServer.isManifest("Cargo.toml"))
        assertFalse(KompozRServer.isManifest("Cargo.lock"))
        assertFalse(KompozRServer.isManifest("rustfmt.toml"))
        assertTrue(KompozRServer.namesKompozR("[dependencies]\nkompoz = \"0.4\"\n"))
        assertTrue(KompozRServer.namesKompozR("[dependencies]\nkompoz-camera = { version = \"0.4\", optional = true }\n"))
        assertTrue(KompozRServer.namesKompozR("[dependencies.kompoz-camera]\nversion = \"0.4\"\n"))
        assertTrue(KompozRServer.namesKompozR("[dependencies]\nkompoz-camera.workspace = true\n"))
        assertTrue(KompozRServer.namesKompozR("[dependencies]\ncamera = { package = \"kompoz-camera\", version = \"0.4\" }\n"))
        assertTrue(KompozRServer.namesKompozR("[workspace.dependencies]\n\"kompoz\" = \"0.4\"\n"))
        assertFalse(KompozRServer.namesKompozR("[package]\nname = \"app\"\n\n[dependencies]\nserde = \"1\"\n"))
        assertFalse(KompozRServer.namesKompozR("[dependencies]\nmy-kompoz = \"1\"\nkompozer = \"1\"\n"))
        assertFalse(KompozRServer.namesKompozR("# about kompoz, a word in a comment's sentence\n"))
        assertEquals("toml", KompozRServer.languageId("Cargo.toml"))
        assertEquals("kompozr", KompozRServer.languageId("main.KR"))
        assertEquals("rust", KompozRServer.languageId("main.rs"))
    }

    private val linux = KompozRServer.Platform.OTHER

    @Test
    fun `kompoz-lsp is the newest built in a target, else on PATH, else in Cargo's bin, else none`() {
        val project = temp.newFolder("project")
        val home = temp.newFolder("home")
        // (the install directories the scratch's: the machine's own, /usr/local/bin, may have a kompoz-lsp)
        val installed = listOf(File(home, ".cargo/bin"), File(home, ".local/bin"))
        val env = mapOf("PATH" to File(temp.root, "none").path)
        val none = KompozRServer.find("", env, project, linux, installed)
        assertEquals(null, none.server)
        assertEquals(null, none.set)
        assertEquals(listOf(File(project, "target").path, "PATH") + installed.map { it.path }, none.looked)
        val message = KompozRServer.notFoundMessage(none)
        assertTrue(message, message.contains("Looked in: ${File(project, "target").path}, PATH, ${installed[0].path}"))
        assertTrue(message, message.contains("<code>cargo install --path editors/kompoz-lsp</code>") && message.contains("Settings, Tools, KompozR"))
        val local = built(File(home, ".local/bin/kompoz-lsp"), 1_000_000)
        assertEquals(local.path, KompozRServer.find("", env, project, linux, installed).server)
        val cargo = built(File(home, ".cargo/bin/kompoz-lsp"), 1_000_000)
        assertEquals(cargo.path, KompozRServer.find("", env, project, linux, installed).server)
        val bin = File(temp.root, "bin")
        val onPath = built(File(bin, "kompoz-lsp"), 1_000_000)
        val withPath = env + ("PATH" to "${File(temp.root, "none").path}:${bin.path}")
        assertEquals(onPath.path, KompozRServer.find("", withPath, project, linux, installed).server)
        // (kompoz-lsp.exe on Windows)
        assertEquals(null, KompozRServer.find("", withPath + ("PATH" to bin.path), project, KompozRServer.Platform.WINDOWS, installed).server)
        val debug = built(File(project, "target/debug/kompoz-lsp"), 2_000_000)
        assertEquals(debug.path, KompozRServer.find("", withPath, project, linux, installed).server)
        val release = built(File(project, "target/release/kompoz-lsp"), 3_000_000)
        assertEquals(release.path, KompozRServer.find("", env, project, linux, installed).server)
        // A custom profile's, and a target triple's profile's (cargo build --target).
        val profile = built(File(project, "target/release-lto/kompoz-lsp"), 4_000_000)
        assertEquals(profile.path, KompozRServer.find("", env, project, linux, installed).server)
        val triple = built(File(project, "target/x86_64-unknown-linux-gnu/release/kompoz-lsp"), 5_000_000)
        assertEquals(triple.path, KompozRServer.find("", env, project, linux, installed).server)
        // (not a triple's: a profile's own subdirectories are left alone; and not executable)
        built(File(project, "target/debug/deps/kompoz-lsp"), 9_000_000)
        assertEquals(triple.path, KompozRServer.find("", env, project, linux, installed).server)
        triple.setExecutable(false)
        assertEquals(profile.path, KompozRServer.find("", env, project, linux, installed).server)
        val shared = built(File(temp.root, "shared/debug/kompoz-lsp"), 6_000_000)
        assertEquals(shared.path, KompozRServer.find("", env + ("CARGO_TARGET_DIR" to File(temp.root, "shared").path), project, linux, installed).server)
    }

    @Test
    fun `one set in the settings or KOMPOZ_LSP is that one, where it is a program, else none, not another`() {
        val project = temp.newFolder("project")
        built(File(project, "target/debug/kompoz-lsp"), 1_000_000)
        val set = built(File(temp.root, "opt/kompoz-lsp"), 1_000_000)
        val bin = File(temp.root, "bin")
        val env = mapOf("PATH" to bin.path)
        fun find(setting: String, env: Map<String, String>) = KompozRServer.find(setting, env, project, linux, emptyList())
        assertEquals(set.path, find("", env + ("KOMPOZ_LSP" to set.path)).server)
        assertEquals(set.path, find(" ${set.path} ", env + ("KOMPOZ_LSP" to "/nowhere/kompoz-lsp")).server)
        val missing = find("", env + ("KOMPOZ_LSP" to "/nowhere/kompoz-lsp"))
        assertEquals(null, missing.server)
        assertEquals("KOMPOZ_LSP" to "/nowhere/kompoz-lsp", missing.set)
        assertTrue(KompozRServer.notFoundMessage(missing).startsWith("KOMPOZ_LSP is /nowhere/kompoz-lsp, which isn't there or isn't a program."))
        val plain = File(temp.root, "opt/plain").apply { writeText("") }
        assertEquals("Settings, Tools, KompozR" to plain.path, find(plain.path, env).set)
        // A relative path is the project's; a name is looked for on PATH.
        assertEquals(File(project, "target/debug/kompoz-lsp").path, find("target/debug/kompoz-lsp", env).server)
        assertEquals(null, find("kompoz-lsp", env).server)
        val onPath = built(File(bin, "kompoz-lsp"), 1_000_000)
        assertEquals(onPath.path, find("kompoz-lsp", env).server)
    }

    @Test
    fun `the target directories are the project's, its Cargo workspace's above, a Cargo project's in it, CARGO_TARGET_DIR's`() {
        val workspace = temp.newFolder("ws")
        File(workspace, "Cargo.toml").writeText("[workspace]\n")
        val member = File(workspace, "crates/app").apply { mkdirs() }
        val checkout = File(member, "kompozr").apply { mkdirs() }
        File(checkout, "Cargo.toml").writeText("[workspace]\n")
        File(member, "assets").mkdirs()  // (no Cargo.toml: not a project)
        assertEquals(
            listOf(File(member, "target"), File(workspace, "target"), File(checkout, "target")),
            KompozRServer.targetDirectories(emptyMap(), member),
        )
        assertEquals(listOf(File(workspace, "target"), File("/shared")), KompozRServer.targetDirectories(mapOf("CARGO_TARGET_DIR" to "/shared"), workspace))
        assertEquals(
            listOf(File(workspace, "target"), File(workspace, "out")),
            KompozRServer.targetDirectories(mapOf("CARGO_BUILD_TARGET_DIR" to "out"), workspace),
        )
        val inWorkspace = built(File(workspace, "target/debug/kompoz-lsp"), 1_000_000)
        assertEquals(inWorkspace.path, KompozRServer.find("", emptyMap(), member, linux, emptyList()).server)
        val inCheckout = built(File(checkout, "target/release/kompoz-lsp"), 2_000_000)
        assertEquals(inCheckout.path, KompozRServer.find("", emptyMap(), member, linux, emptyList()).server)
    }

    // editors/server-lookup.json: the rule both editors find kompoz-lsp by, and its cases, which the VS Code
    // extension's tests run too.
    @Test
    fun `kompoz-lsp is found for a file as editors' server-lookup json says`() {
        val cases = JsonParser.parseString(File("../server-lookup.json").readText()).asJsonObject.getAsJsonArray("cases")
        assertTrue(cases.size() > 0)
        for (element in cases) {
            val case = element.asJsonObject
            val name = case.get("name").asString
            val root = temp.newFolder()
            fun at(path: String) = File(root, path)
            for ((path, value) in case.getAsJsonObject("files").entrySet()) {
                val file = at(path)
                if (value.asJsonPrimitive.isNumber) {
                    built(file, value.asLong * 1000)
                } else {
                    file.parentFile.mkdirs()
                    file.writeText(value.asString)
                }
            }
            val env = buildMap {
                case.getAsJsonObject("env")?.entrySet()?.forEach { (k, v) -> put(k, at(v.asString).path) }
                case.getAsJsonObject("rawEnv")?.entrySet()?.forEach { (k, v) -> put(k, v.asString) }
                putIfAbsent("PATH", at("none").path)
            }
            val open = at(case.get("open").asString)
            val folder = case.getAsJsonArray("folders").firstOrNull()?.let { at(it.asString) }
            fun expected(key: String) = case.get(key).takeUnless { it.isJsonNull }?.let { at(it.asString).path }
            assertEquals(name, expected("workspace"), KompozRServer.workspaceOf(open)?.path)
            val setting = case.get("setting")?.asString ?: ""
            val found = KompozRServer.find(setting, env, KompozRServer.projectOf(open, folder), linux, emptyList(), file = open)
            assertEquals(name, expected("server"), found.server)
            case.getAsJsonArray("looked")?.let { looked ->
                assertEquals(name, looked.map { if (it.asString == "PATH") "PATH" else at(it.asString).path }, found.looked)
            }
        }
    }

    @Test
    fun `a file's server runs for its workspace, else the project it is in, else its own directory`() {
        val project = temp.newFolder("project")
        val nested = File(project, "checkout").apply { mkdirs() }
        File(nested, "Cargo.toml").writeText("[workspace]\n")
        assertEquals(nested, KompozRServer.rootOf(File(nested, "src/app.kr"), project))
        assertEquals(project, KompozRServer.rootOf(File(project, "ui/app.kr"), project))
        val elsewhere = temp.newFolder("notes")
        assertEquals(elsewhere, KompozRServer.rootOf(File(elsewhere, "a.kr"), project))
        assertEquals(null, KompozRServer.projectOf(File(elsewhere, "a.kr"), project))
        assertEquals(null, KompozRServer.projectOf(File(temp.root, "project-two/a.kr"), project))
    }

    @Test
    fun `the install directories are Cargo's first, then the platform's own`() {
        fun paths(env: Map<String, String>, platform: KompozRServer.Platform) = KompozRServer.installDirectories(env, platform).map { it.path }
        assertEquals(
            listOf("/h/.cargo/bin", "/h/.local/bin", "/h/.nix-profile/bin", "/usr/local/bin", "/home/linuxbrew/.linuxbrew/bin"),
            paths(mapOf("HOME" to "/h"), linux),
        )
        assertEquals(
            listOf("/i/bin", "/c/bin", "/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin", "/h/.local/bin"),
            paths(mapOf("HOME" to "/h", "CARGO_HOME" to "/c", "CARGO_INSTALL_ROOT" to "/i"), KompozRServer.Platform.MAC),
        )
        assertEquals(
            listOf("/u/.cargo/bin", "/u/scoop/shims", "/l/Microsoft/WinGet/Links"),
            paths(mapOf("USERPROFILE" to "/u", "LOCALAPPDATA" to "/l", "HOME" to "/h"), KompozRServer.Platform.WINDOWS),
        )
        assertEquals(listOf("/usr/local/bin", "/home/linuxbrew/.linuxbrew/bin"), paths(emptyMap(), linux))
    }

    @Test
    fun `a command is found on PATH when it is an executable file there`() {
        val bin = temp.newFolder("bin")
        val ra = built(File(bin, "rust-analyzer"), 1_000_000)
        File(bin, "plain").writeText("")
        assertEquals(ra.path, KompozRServer.onPath("rust-analyzer", mapOf("PATH" to "/nonexistent:${bin.path}"), false))
        assertEquals(null, KompozRServer.onPath("plain", mapOf("PATH" to bin.path), false))
        assertEquals(null, KompozRServer.onPath("rust-analyzer", emptyMap(), false))
    }
}
