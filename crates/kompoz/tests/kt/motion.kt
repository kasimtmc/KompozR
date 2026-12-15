// (stage 19) KompozR's own motion components in Kotlin's syntax, imported from their own package
// (dev.kompozr.motion): the animated indicators determinate and not, the animated thumbs in a slider's thumb slot,
// and the marks on a track without steps.

import dev.kompozr.motion.*

@Kompozable
fun MotionIndicators(progress: Float) {
    Column(modifier = Modifier.testTag("indicators")) {
        StripedLinearProgressIndicator(progress = { progress }, modifier = Modifier.testTag("striped"))
        StripedLinearProgressIndicator(modifier = Modifier.testTag("pole"), stripeColor = Color.White.copy(alpha = 0.4f))
        SegmentedLinearProgressIndicator(progress = { progress }, modifier = Modifier.testTag("segments"), segments = 4)
        SegmentedLinearProgressIndicator(modifier = Modifier.testTag("segments-wave"), segments = 6)
        PulsingLinearProgressIndicator(progress = { progress }, modifier = Modifier.testTag("pulsing"))
        PulsingLinearProgressIndicator(modifier = Modifier.testTag("breathing"), trackColor = MotionIndicatorDefaults.trackColor())
        GradientCircularProgressIndicator(progress = { progress }, modifier = Modifier.testTag("ring"))
        GradientCircularProgressIndicator(modifier = Modifier.testTag("comet"), sweepAngle = 270f)
        DotsProgressIndicator(progress = { progress }, modifier = Modifier.testTag("dots"), count = 4)
        DotsProgressIndicator(modifier = Modifier.testTag("dots-wave"), color = MotionIndicatorDefaults.color())
    }
}

@Kompozable
fun MotionSliders() {
    val sun = remember { MutableInteractionSource() }
    val halo = remember { MutableInteractionSource() }
    val from = remember { MutableInteractionSource() }
    val to = remember { MutableInteractionSource() }
    val level = rememberSliderState(value = 30f, trackRange = 0f..100f)
    val half = rememberSliderState(value = 0.5f)
    val range = rememberRangeSliderState(startValue = 20f, endValue = 60f, trackRange = 0f..100f)
    Column {
        Slider(state = level, onValueChange = { level.value = it }, modifier = Modifier.testTag("sun-slider"), interactionSource = sun,
               thumb = { SunThumb(sun, rayCount = 12, rayMotion = SunRayMotion.Rotate, modifier = Modifier.testTag("sun")) },
               track = { s -> SliderDefaults.MarkedTrack(s, SliderMarks.evenly(4)) })
        Text("seviye: ${level.value.toInt()}")
        Slider(state = half, onValueChange = { half.value = it }, modifier = Modifier.testTag("halo-slider"), interactionSource = halo,
               thumb = { HaloThumb(halo, modifier = Modifier.testTag("halo")) },
               track = { s -> SliderDefaults.MarkedTrack(s, SliderMarks.at(0.25f, 0.8f), drawMark = { offset, color -> drawCircle(color, radius = 3.dp.toPx(), center = offset) }) })
        RangeSlider(state = range, onValueChange = { range.startValue = it.start; range.endValue = it.endInclusive }, modifier = Modifier.testTag("morph-range"),
                    startThumbInteractionSource = from, endThumbInteractionSource = to,
                    startThumb = { MorphThumb(from, modifier = Modifier.testTag("morph")) },
                    endThumb = { MorphThumb(to, shape = MaterialShapes.Clover4Leaf, pressedShape = MaterialShapes.Flower, rotates = false) },
                    track = { s -> SliderDefaults.MarkedTrack(s, SliderMarks.values(listOf(25f, 50f, 75f), 0f..100f)) })
        Text("aralık: ${range.startValue.toInt()}–${range.endValue.toInt()}")
    }
}

fun marksOf(count: Int): String = SliderMarks.evenly(count).fractions().joinToString()
