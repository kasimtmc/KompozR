// Animations in a Kotlin file of its own (kompoz_file!): a color Animatable, an AnimationState flung along a decay,
// the suspend `animate` of any type, a MutatorMutex, as Compose writes them.
package com.example.animation

import plyg.kompozr.animation.*
import plyg.kompozr.runtime.*

val Fade: AnimationSpec<Color> = tween(durationMillis = 100, easing = LinearEasing)

@Kompozable
fun Tint(seen: (Color) -> Unit) {
    val color = remember { Animatable(Color.Black) }
    LaunchedEffect(Unit) {
        color.animateTo(Color.White, Fade)
    }
    seen(color.value)
    Box(Modifier.testTag("tint").size(10.dp).background(color.value))
}

@Kompozable
fun Flung(result: (Float, Float) -> Unit) {
    LaunchedEffect(Unit) {
        val state = AnimationState(initialValue = 0f, initialVelocity = 420f)
        state.animateDecay(exponentialDecay())
        result(state.value, state.velocity)
    }
}

@Kompozable
fun Path2D(points: (Offset) -> Unit) {
    LaunchedEffect(Unit) {
        animate(
            Offset.VectorConverter,
            initialValue = Offset.Zero,
            targetValue = Offset(30f, 60f),
            animationSpec = tween(48, easing = LinearEasing),
        ) { value, _ ->
            points(value)
        }
    }
}

@Kompozable
fun Mutations(log: (String) -> Unit) {
    val mutex = remember { MutatorMutex() }
    val scope = rememberCoroutineScope()
    LaunchedEffect(Unit) {
        scope.launch {
            mutex.mutate(MutatePriority.UserInput) {
                log("drag")
                delay(100)
                log("drag done")
            }
        }
        scope.launch {
            mutex.mutate {
                log("animation")
            }
        }
    }
}
