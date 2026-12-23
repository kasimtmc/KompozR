// Animated vectors in a Kotlin file of its own (kompoz_file!): Compose's AnimatedVectorSample — an image toggled
// between its start and its end by a click — its image read from its XML (Compose's animatedVectorResource waits
// for KompozR's resources: fromAnimatedVectorXml gives Kotlin's Result), and a read that fails, as Kotlin reads a
// Result.
package com.example.animatedvector

import dev.kompozr.animation.graphics.AnimatedImageVector
import dev.kompozr.animation.graphics.rememberAnimatedVectorPainter
import dev.kompozr.foundation.Image
import dev.kompozr.foundation.clickable
import dev.kompozr.foundation.size
import dev.kompozr.graphics.dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.ui.VectorPainter

@Kompozable
fun AnimatedVectorSample(xml: String, seen: (Boolean, VectorPainter) -> Unit) {
    val image = remember(xml) { AnimatedImageVector.fromAnimatedVectorXml(xml).getOrThrow() }
    var atEnd by remember { mutableStateOf(false) }
    val painter = rememberAnimatedVectorPainter(image, atEnd)
    seen(atEnd, painter)
    Image(
        painter = painter,
        contentDescription = "Your content description",
        modifier = Modifier.size(64.dp).clickable { atEnd = !atEnd },
    )
}

@Kompozable
fun ReadOrNot(xml: String, seen: (Boolean, String?, Int) -> Unit) {
    val read = AnimatedImageVector.fromAnimatedVectorXml(xml)
    val duration = read.getOrNull()?.totalDuration ?: -1
    seen(read.isSuccess, read.exceptionOrNull()?.toString(), duration)
}
