// (stage 18) A DrawScope is a Density: its `density` is the Float, as Kotlin's; a smart cast in a safe call's arguments.
class Image(val n: Int) {
    fun gainmap(): Int = n * 2
    fun encodeJpeg(quality: Int): String = "jpeg$quality"
}

fun encoded(image: Image?): String? = image?.encodeJpeg(image.gainmap() + 1)

@Kompozable
fun Dense(seen: (Float, Float) -> Unit) {
    Canvas(Modifier.size(10.dp)) {
        val d: Float = density
        seen(d, density * 2f + this.density + 1.dp.toPx())
    }
}
