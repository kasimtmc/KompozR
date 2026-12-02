// A local computed where it is read, in a Kotlin file of its own (kompoz_file!): Compose's way to have an animated
// color followed by the composables reading it alone — `LocalTint providesComputed { color.value }`, the State read in
// the computation, where the local is read — and a computed default reading the density there.
package com.example.locals

import plyg.kompozr.animation.*
import plyg.kompozr.graphics.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

val LocalTint = compositionLocalOf { Color.Black }

val LocalHairline = compositionLocalWithComputedDefaultOf { with(LocalDensity.currentValue) { 10.dp.toPx() } }

@Kompozable
fun TintReader(read: (Color) -> Unit) {
    read(LocalTint.current)
}

@Kompozable
fun Tinted(on: Boolean, tick: Int, composed: (Int) -> Unit, read: (Color) -> Unit) {
    composed(tick)
    val color = animateColorAsState(if (on) Color.White else Color.Black, tween(160, easing = LinearEasing))
    CompositionLocalProvider(LocalTint providesComputed { color.value }) {
        TintReader(read)
    }
}

@Kompozable
fun Hairlines(seen: (Float) -> Unit) {
    seen(LocalHairline.current)
    CompositionLocalProvider(LocalDensity provides Density(2f)) {
        seen(LocalHairline.current)
    }
}
