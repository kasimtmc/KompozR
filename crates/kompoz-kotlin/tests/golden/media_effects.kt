// (stage 18) Media3's effect classes where Kotlin takes their interface: `Effect` (HslAdjustment, Presentation,
// OverlayEffect…), `TextureOverlay` (TextOverlay, BitmapOverlay) — Rust's conversions, the index's `SUBTYPES`.
import com.google.common.collect.ImmutableList
import plyg.kompozr.media.effect.Effect
import plyg.kompozr.media.effect.HslAdjustment
import plyg.kompozr.media.effect.OverlayEffect
import plyg.kompozr.media.effect.Presentation
import plyg.kompozr.media.effect.ScaleAndRotateTransformation
import plyg.kompozr.media.effect.StaticOverlaySettings
import plyg.kompozr.media.effect.TextOverlay
import plyg.kompozr.media.effect.TextureOverlay

// (a list of them, its type written)
fun grey(): List<Effect> = listOf<Effect>(HslAdjustment.Builder().adjustSaturation(-100f).build())

// (one class's elements where the result's a list of the interface; several classes', their common interface)
fun effectsOf(choice: Int): List<Effect> = when (choice) {
    1 -> listOf(HslAdjustment.Builder().adjustSaturation(-100f).build())
    2 -> listOf(
        ScaleAndRotateTransformation.Builder().setRotationDegrees(10f).build(),
        OverlayEffect(listOf(TextOverlay.createStaticTextOverlay(
            "KompozR", StaticOverlaySettings.Builder().setBackgroundFrameAnchor(0f, -0.7f).build()))),
    )
    else -> listOf()
}

// (a list of several classes' without a type: of their common interface)
fun mixed() = listOf(Presentation.createForHeight(720), HslAdjustment.Builder().adjustHue(30f).build())

// (a value, a result, the branches of an `if`)
fun one(flat: Boolean): Effect = if (flat) Presentation.createForHeight(480) else HslAdjustment.Builder().build()

fun shown(): Effect {
    val e: Effect = Presentation.createForHeight(360)
    val maybe: Effect? = HslAdjustment.Builder().build()
    return e
}

// (an argument of the file's own function)
fun count(effect: Effect): Int = 1

fun counted(): Int = count(Presentation.createForHeight(240))

// (an overlay where a `TextureOverlay` is taken)
fun overlay(): TextureOverlay = TextOverlay.createStaticTextOverlay("A", StaticOverlaySettings.Builder().build())

// (Guava's `ImmutableList`, as Media3's samples make their lists)
fun guava(): ImmutableList<Effect> = ImmutableList.of(Presentation.createForHeight(720), HslAdjustment.Builder().build())

// (a variable's new value, a class's property, a top-level one)
fun changed(grey: Boolean): Effect {
    var e: Effect = Presentation.createForHeight(360)
    if (grey) e = HslAdjustment.Builder().build()
    return e
}

class Holder(val effect: Effect = Presentation.createForHeight(720)) {
    val other: Effect = HslAdjustment.Builder().build()
}

val topLevel: Effect = Presentation.createForHeight(1080)

// (a mutable list of the interface given one)
fun added(): MutableList<Effect> {
    val l = mutableListOf<Effect>()
    l.add(Presentation.createForHeight(720))
    return l
}

// (of the umbrella's prelude: `Effects` of an `EditedMediaItem`)
fun effects() = Effects(listOf(), listOf(Presentation.createForHeight(720), HslAdjustment.Builder().build()))
