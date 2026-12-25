package com.plyg.kompozr

import org.junit.Assert.assertEquals
import org.junit.Test

class KompozRDynamicLoadTest {
    // A client as the provider asks for one: its root.
    private data class Client(val root: String)

    private class Ide(val open: Map<String, List<String>>) {
        val asked = mutableListOf<Pair<String, String>>()
        val started = mutableListOf<Pair<String, Client>>()
        val stopped = mutableListOf<String>()
        var background = 0

        // (the provider: a .kr file, or a Rust source, asks for its workspace's client, the first path segment)
        val reload = KompozRLspReload<String, String, Client>(
            projects = { open.keys.toList() },
            openFiles = { open.getValue(it) },
            fileOpened = { project, file, start ->
                asked += project to file
                if (file.endsWith(".kr") || file.endsWith(".rs")) start(Client(file.substringBefore('/')))
            },
            identity = { it.root },
            inBackground = { _, ask, then -> background++; then(ask()) },
            start = { project, client -> started += project to client },
            stop = { stopped += it },
        )
    }

    @Test
    fun `loaded, every open file of every open project is given to the provider and its clients started once each`() {
        val ide = Ide(
            mapOf(
                "app" to listOf("app/src/counter.kr", "app/README.md", "app/src/main.rs", "nested/src/list.kr"),
                "other" to listOf("other/src/lib.rs"),
                "empty" to emptyList(),
            ),
        )
        ide.reload.loaded()
        assertEquals(
            listOf(
                "app" to "app/src/counter.kr", "app" to "app/README.md", "app" to "app/src/main.rs",
                "app" to "nested/src/list.kr", "other" to "other/src/lib.rs",
            ),
            ide.asked,
        )
        // (the files of one workspace ask for its client once; a nested checkout's for its own)
        assertEquals(
            listOf("app" to Client("app"), "app" to Client("nested"), "other" to Client("other")),
            ide.started,
        )
        assertEquals(3, ide.background)
        assertEquals(emptyList<String>(), ide.stopped)
    }

    @Test
    fun `a project whose open files are none of KompozR's starts nothing`() {
        val ide = Ide(mapOf("plain" to listOf("plain/Cargo.lock", "plain/notes.txt")))
        ide.reload.loaded()
        assertEquals(2, ide.asked.size)
        assertEquals(emptyList<Pair<String, Client>>(), ide.started)
    }

    @Test
    fun `unloading stops the clients of every open project, and starts none`() {
        val ide = Ide(mapOf("app" to listOf("app/src/counter.kr"), "other" to emptyList()))
        ide.reload.unloading()
        assertEquals(listOf("app", "other"), ide.stopped)
        assertEquals(emptyList<Pair<String, String>>(), ide.asked)
        assertEquals(emptyList<Pair<String, Client>>(), ide.started)
    }
}
