// (stage 19) KompozR's own motion components (kompoz-motion, not Compose's: Kotlin's package dev.kompozr.motion):
// animated progress indicators beside Material's, determinate (a progress to set) and indeterminate; animated slider
// thumbs in a slider's thumb slot — a sun whose rays turn and pulse (their count, length and motion to pick), a
// rippling halo, a turning Material shape that morphs while held —, each growing while it is held; and marks on a
// track without steps (SliderDefaults.MarkedTrack), the value still moving freely. Where the system's animations are
// off, each stands still in its resting pose.

import dev.kompozr.motion.*

@Kompozable
fun MotionIndicatorsSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var progress by remember { mutableStateOf(0.62f) }
    Section("Hareketli göstergeler · KompozR'ın kendi") {
        Text("Material'ın göstergelerinin yanında KompozR'ın kendileri: belirli (ilerlemesi verilen) ve belirsiz, " +
                 "temanın renkleriyle.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("İlerleme %${(progress * 100).roundToInt()}", modifier = Modifier.width(110.dp), style = typography.bodyMedium)
            Slider(value = progress, onValueChange = { progress = it }, modifier = Modifier.weight(1f))
        }
        Text("Çizgili", style = typography.titleSmall)
        StripedLinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth())
        StripedLinearProgressIndicator(modifier = Modifier.fillMaxWidth())
        Text("Parçalı", style = typography.titleSmall)
        SegmentedLinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth())
        SegmentedLinearProgressIndicator(modifier = Modifier.fillMaxWidth(), segments = 8)
        Text("Nabız", style = typography.titleSmall)
        PulsingLinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth())
        PulsingLinearProgressIndicator(modifier = Modifier.fillMaxWidth())
        Text("Renk geçişli halka ve noktalar", style = typography.titleSmall)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp),
                itemVerticalAlignment = Alignment.CenterVertically) {
            GradientCircularProgressIndicator(progress = { progress })
            GradientCircularProgressIndicator()
            GradientCircularProgressIndicator(progress = { progress }, modifier = Modifier.size(56.dp), strokeWidth = 8.dp,
                                              color = cs.tertiary, tailColor = cs.secondary)
            DotsProgressIndicator(progress = { progress })
            DotsProgressIndicator()
            DotsProgressIndicator(count = 5, color = cs.tertiary, dotSize = 10.dp)
        }
    }
}

@Kompozable
fun MotionThumbsSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var motion by remember { mutableStateOf(SunRayMotion.RotateAndPulse) }
    var rays by remember { mutableStateOf(8f) }
    var rayLength by remember { mutableStateOf(4f) }
    val sun = rememberSliderState(value = 45f, trackRange = 0f..100f)
    val sunSource = remember { MutableInteractionSource() }
    val halo = rememberSliderState(value = 0.3f)
    val haloSource = remember { MutableInteractionSource() }
    val range = rememberRangeSliderState(startValue = 25f, endValue = 70f, trackRange = 0f..100f)
    val from = remember { MutableInteractionSource() }
    val to = remember { MutableInteractionSource() }
    Section("Hareketli slider imleçleri · SunThumb, HaloThumb, MorphThumb") {
        Text("Slider'ın thumb yuvasına: basılı tutulunca büyürler (güneşin ışınları uzar); sistemin animasyonları " +
                 "kapalıyken dururlar.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        Text("Güneş: %${sun.value.roundToInt()}", style = typography.titleSmall)
        Slider(state = sun, onValueChange = { sun.value = it }, modifier = Modifier.fillMaxWidth(), interactionSource = sunSource,
               thumb = { SunThumb(sunSource, rayCount = rays.roundToInt(), rayLength = rayLength.dp, rayMotion = motion) },
               track = { SliderDefaults.Track(sliderState = it) })
        val motions = listOf(SunRayMotion.Static, SunRayMotion.Rotate, SunRayMotion.Pulse, SunRayMotion.RotateAndPulse)
        val names = listOf("Sabit", "Dönen", "Nabız", "Dönen ve nabız")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (i in 0 until 4) FilterChip(selected = motion == motions[i], onClick = { motion = motions[i] }, label = { Text(names[i]) })
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Işın: ${rays.roundToInt()}", modifier = Modifier.width(120.dp), style = typography.bodyMedium)
            Slider(value = rays, onValueChange = { rays = it }, valueRange = 4f..16f, steps = 11, modifier = Modifier.weight(1f))
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Uzunluk: ${rayLength.roundToInt()} dp", modifier = Modifier.width(120.dp), style = typography.bodyMedium)
            Slider(value = rayLength, onValueChange = { rayLength = it }, valueRange = 2f..6f, steps = 3, modifier = Modifier.weight(1f))
        }
        Text("Hale", style = typography.titleSmall)
        Slider(state = halo, onValueChange = { halo.value = it }, modifier = Modifier.fillMaxWidth(), interactionSource = haloSource,
               thumb = { HaloThumb(haloSource) },
               track = { SliderDefaults.Track(sliderState = it) })
        Text("Biçim değiştiren: %${range.startValue.roundToInt()}–%${range.endValue.roundToInt()}", style = typography.titleSmall)
        RangeSlider(state = range, onValueChange = { range.startValue = it.start; range.endValue = it.endInclusive },
                    modifier = Modifier.fillMaxWidth(), startThumbInteractionSource = from, endThumbInteractionSource = to,
                    startThumb = { MorphThumb(from) },
                    endThumb = { MorphThumb(to, shape = MaterialShapes.Clover4Leaf, pressedShape = MaterialShapes.Flower) },
                    track = { SliderDefaults.Track(rangeSliderState = it) })
    }
}

@Kompozable
fun TrackMarksSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val even = rememberSliderState(value = 35f, trackRange = 0f..100f)
    val tempo = rememberSliderState(value = 104f, trackRange = 40f..200f)
    val range = rememberRangeSliderState(startValue = 18f, endValue = 24f, trackRange = 10f..30f)
    Section("İzde işaretler · SliderDefaults.MarkedTrack") {
        Text("Adımsız bir izde işaretler: değer yine serbestçe kayar (Compose'un SliderDefaults.Track'i değişmez; " +
                 "bu, KompozR'ın kendi eki).",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        Text("Eşit aralıklı dört işaret: %${even.value.roundToInt()}", style = typography.titleSmall)
        Slider(state = even, onValueChange = { even.value = it }, modifier = Modifier.fillMaxWidth(),
               track = { SliderDefaults.MarkedTrack(it, SliderMarks.evenly(4)) })
        Text("Tempo ${tempo.value.roundToInt()} — Largo, Andante, Allegro, Presto", style = typography.titleSmall)
        Slider(state = tempo, onValueChange = { tempo.value = it }, modifier = Modifier.fillMaxWidth(),
               track = {
                   SliderDefaults.MarkedTrack(it, SliderMarks.values(listOf(60f, 90f, 130f, 170f), 40f..200f),
                                              drawMark = { offset, color -> drawCircle(color, radius = 3.dp.toPx(), center = offset) })
               })
        Text("Konfor aralığı ${range.startValue.roundToInt()}–${range.endValue.roundToInt()} °C", style = typography.titleSmall)
        RangeSlider(state = range, onValueChange = { range.startValue = it.start; range.endValue = it.endInclusive },
                    modifier = Modifier.fillMaxWidth(),
                    track = { SliderDefaults.MarkedTrack(it, SliderMarks.at(0.25f, 0.5f, 0.75f)) })
    }
}
