package com.plyg.kompozr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class KompozRToolTest {
    @get:Rule
    val temp = TemporaryFolder()

    private fun program(file: File): File {
        file.parentFile.mkdirs()
        file.writeText("#!/bin/sh\n")
        file.setExecutable(true)
        return file
    }

    @Test
    fun `kompoz is the setting's, else KOMPOZ_TOOL's, else on PATH, else in Cargo's bin, else none`() {
        val root = temp.root
        val cargoBin = File(root, "home/.cargo/bin")
        val env = mapOf("PATH" to File(root, "bin").path)
        val other = KompozRServer.Platform.OTHER
        assertNull(KompozRTool.find("", env, other, listOf(cargoBin)))
        val installed = program(File(cargoBin, "kompoz"))
        assertEquals(installed.path, KompozRTool.find("", env, other, listOf(cargoBin)))
        val onPath = program(File(root, "bin/kompoz"))
        assertEquals(onPath.path, KompozRTool.find("", env, other, listOf(cargoBin)))
        val own = program(File(root, "own/kompoz"))
        assertEquals(own.path, KompozRTool.find("", env + ("KOMPOZ_TOOL" to own.path), other, listOf(cargoBin)))
        assertNull(KompozRTool.find(File(root, "missing/kompoz").path, env, other, listOf(cargoBin)))
    }

    @Test
    fun `the actions' arguments`() {
        assertEquals(listOf("new", "my-app", "--rust", "--path", "/w", "--android"), KompozRTool.newArguments("my-app", "/w", true, true, false))
        assertNull(KompozRTool.appNameProblem("my-app"))
        assertNotNull(KompozRTool.appNameProblem("My App"))
        assertNotNull(KompozRTool.appNameProblem("kompoz-x"))
        assertEquals(listOf("add", "media", "camera", "--no-fetch"), KompozRTool.libraryArguments("add", " media, camera ", false))
        assertEquals(listOf("add", "media", "--yes"), KompozRTool.libraryArguments("add", "media", true))
        assertEquals(listOf("remove", "camera"), KompozRTool.libraryArguments("remove", "camera", true))
        assertEquals(emptyList<String>(), KompozRTool.libraryArguments("add", "  ", true))
        assertEquals(listOf("package", "web", "--check"), KompozRTool.packageArguments("web", true))
    }

    @Test
    fun `the app's folder is the file's crate, else the project's`() {
        val app = File(temp.root, "app")
        File(app, "src").mkdirs()
        File(app, "Cargo.toml").writeText("[package]\n")
        assertEquals(app, KompozRTool.appFolder(File(app, "src/main.rs"), temp.root))
        val notes = File(temp.newFolder("notes"), "a.txt")
        assertEquals(temp.root, KompozRTool.appFolder(notes, temp.root))
    }
}
