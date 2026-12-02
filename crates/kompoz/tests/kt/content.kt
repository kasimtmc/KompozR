// Receiving content in a Kotlin file of its own (kompoz_file!), as Compose writes it: receivers inside receivers
// (the nearest first, what it leaves to the one around it), each taking the items it wants with `consume`; and the
// clipboard through LocalClipboard's suspending getClipEntry/setClipEntry from a coroutine, its entry made of text.
package com.example.content

import kotlinx.coroutines.launch
import plyg.kompozr.foundation.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

@Kompozable
fun NestedReceivers(log: (String) -> Unit) {
    Box(
        modifier = Modifier.size(200.dp).contentReceiver { content ->
            log("dış ${content.clipEntry.itemCount}")
            content.consume { item -> item.text() != null }
        },
    ) {
        Box(
            modifier = Modifier.size(100.dp).contentReceiver { content ->
                log("iç ${content.clipEntry.itemCount} ${content.hasMediaType(MediaType.Image)}")
                content.consume { item -> item.hasMimeType("image/*") }
            },
        )
    }
}

@Kompozable
fun ClipboardButtons() {
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    var pasted by remember { mutableStateOf("") }
    Column {
        Text("kopyala", modifier = Modifier.clickable {
            scope.launch { clipboard.setClipEntry(ClipEntry.withPlainText("panodan")) }
        })
        Text("yapıştır", modifier = Modifier.clickable {
            scope.launch { pasted = clipboard.getClipEntry()?.readPlainText() ?: "" }
        })
        Text("pano: $pasted")
    }
}
