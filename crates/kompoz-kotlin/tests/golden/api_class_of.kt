// (stage 16 K4) `x::class` of a value held as an API interface's trait object: its object's class (`KClass::of_value`
// of the object, `&*a`), as Kotlin's; a concrete value's and `this`'s as before.

data class Tri(val inset: Float = 0f) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline =
        Outline.Rectangle(size.toRect())
}

@Serializable data object Home : NavKey

class Dot : Modifier.Node(), DrawModifierNode {
    override fun ContentDrawScope.draw() {
        drawContent()
    }
    fun me() = this::class.simpleName
}

fun shapeName(shape: Shape): String? = shape::class.simpleName

fun names(): String {
    val a: Shape = RoundedCornerShape(4.dp)
    val c: Shape = Tri()
    val p: Painter = ColorPainter(Color.Red)
    val k: NavKey = Home
    val n: DrawModifierNode = Dot()
    val m: Modifier.Node = Dot()
    val e: Easing = LinearEasing
    return "${a::class.simpleName} ${c::class.qualifiedName} ${p::class.simpleName} ${k::class.simpleName} " +
        "${n::class.simpleName} ${m::class.simpleName} ${e::class.simpleName} ${shapeName(CircleShape)} " +
        "${a::class == RoundedCornerShape(1.dp)::class} ${a::class == c::class} ${c is Tri}"
}
