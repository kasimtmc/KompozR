// Lookahead animations of bounds in a Kotlin file of its own (kompoz_file!): `animateContentSize()`, and a box in a
// `LookaheadScope { }` gliding with `Modifier.animateBounds(this@LookaheadScope, …)`, as Compose writes them.
package com.example.bounds

import plyg.kompozr.animation.*
import plyg.kompozr.foundation.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

@Kompozable
fun Growing(big: MutableState<Boolean>) {
    Box(modifier = Modifier.testTag("büyüyen").animateContentSize()) {
        Box(modifier = Modifier.size(if (big.value) 200.dp else 100.dp))
    }
}

@Kompozable
fun Gliding(right: MutableState<Boolean>) {
    LookaheadScope {
        Box(
            modifier = Modifier.size(300.dp, 200.dp),
            contentAlignment = if (right.value) Alignment.BottomEnd else Alignment.TopStart,
        ) {
            Box(
                modifier = Modifier
                    .animateBounds(this@LookaheadScope, boundsTransform = BoundsTransform { _, _ -> tween(400, easing = LinearEasing) })
                    .size(40.dp)
                    .testTag("kayan"),
            )
        }
    }
}
