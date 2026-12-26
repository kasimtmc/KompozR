//! (stage 16 K4) `x::class` of a value held as an API interface (Shape, Painter, a Modifier.Node's node interface,
//! Indication, NavKey, Easing), run as Kotlin runs it: the object's own class — the API's class's name, a user's
//! class's Kotlin names —, two classes equal by the object's class, `is` as before; (stage 20) an API class Kotlin
//! names otherwise than Rust by the name its library registered by linking (`kt_renamed!`), whichever library.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;

kompoz! {
    data class Tri(val inset: Float = 0f) : Shape {
        override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline =
            Outline.Rectangle(size.toRect())
    }

    fun shapeName(shape: Shape): String = "${shape::class.simpleName}"

    fun shapes(): String {
        val rounded: Shape = RoundedCornerShape(4.dp)
        val circle: Shape = CircleShape
        val cut: Shape = CutCornerShape(2.dp)
        val tri: Shape = Tri()
        val all = listOf(rounded, circle, cut, tri)
        return "${rounded::class.simpleName} ${circle::class.simpleName} ${cut::class.simpleName} " +
            "${tri::class.simpleName} ${tri::class.qualifiedName} ${shapeName(Tri())} " +
            "${rounded::class == circle::class} ${rounded::class == cut::class} " +
            "${tri::class == Tri()::class} ${rounded::class == RoundedCornerShape(1.dp)::class} " +
            "${circle is RoundedCornerShape} ${cut is RoundedCornerShape} ${all.map { it::class.simpleName }}"
    }

    fun shapeQualifiedName(): String {
        val rounded: Shape = RoundedCornerShape(4.dp)
        return "${rounded::class.qualifiedName}"
    }

    // (stage 20) API classes Kotlin names otherwise than Rust: the names each library registered by linking
    fun renamedClasses(): String {
        val builder: Any = ImageVector.Builder("x", 1.dp, 1.dp, 1f, 1f)
        val trim = LineHeightStyle.Trim.Both
        val state: Any = Lifecycle.State.RESUMED
        return "${builder::class.simpleName} ${builder::class.qualifiedName} ${trim::class.simpleName} " +
            "${trim::class.qualifiedName} ${state::class.simpleName} ${state::class.qualifiedName}"
    }

    fun painters(): String {
        val p: Painter = ColorPainter(Color.Red)
        val q: Painter = ColorPainter(Color.Blue)
        return "${p::class.simpleName} ${p::class == q::class}"
    }

    class Dot : Modifier.Node(), DrawModifierNode {
        override fun ContentDrawScope.draw() {
            drawContent()
        }
    }

    class Ring : Modifier.Node(), DrawModifierNode {
        override fun ContentDrawScope.draw() {
            drawContent()
        }
    }

    fun nodes(): String {
        val d: DrawModifierNode = Dot()
        val r: DrawModifierNode = Ring()
        val m: Modifier.Node = Dot()
        return "${d::class.simpleName} ${r::class.simpleName} ${m::class.simpleName} ${d::class == r::class} " +
            "${d::class == m::class}"
    }

    object NoIndication : IndicationNodeFactory {
        override fun create(interactionSource: InteractionSource): DelegatableNode = Dot()
        override fun hashCode(): Int = -1
        override fun equals(other: Any?) = other === this
    }

    class DotIndication(val tag: String) : IndicationNodeFactory {
        override fun create(interactionSource: InteractionSource): DelegatableNode = Dot()
        override fun hashCode(): Int = tag.hashCode()
        override fun equals(other: Any?) = other is DotIndication && other.tag == tag
    }

    fun indications(): String {
        val none: Indication = NoIndication
        val dot: Indication = DotIndication("a")
        val r: Indication = ripple()
        return "${none::class.simpleName} ${dot::class.simpleName} ${dot::class.qualifiedName} " +
            "${r::class.simpleName} ${none::class == r::class} ${dot::class == DotIndication("b")::class}"
    }

    @Serializable data object Home : NavKey
    @Serializable data class Profile(val id: Int) : NavKey

    fun keys(): String {
        val home: NavKey = Home
        val a: NavKey = Profile(1)
        val b: NavKey = Profile(2)
        val e: Easing = LinearEasing
        val f: Easing = FastOutSlowInEasing
        return "${home::class.simpleName} ${a::class.simpleName} ${a::class == b::class} ${home::class == a::class} " +
            "${e::class.simpleName} ${e::class == f::class}"
    }
}

fn shapes_tell_their_class() {
    assert_eq!(
        shapes(),
        "RoundedCornerShape RoundedCornerShape CutCornerShape Tri Tri Tri true false true true true false \
         [RoundedCornerShape, RoundedCornerShape, CutCornerShape, Tri]"
    );
    // ((stage 18) the API's class: in its crate's package, as the Kotlin syntax imports it)
    assert_eq!(shape_qualified_name(), "dev.kompozr.graphics.RoundedCornerShape");
}

fn renamed_classes_have_kotlins_names() {
    assert_eq!(
        renamed_classes(),
        "Builder dev.kompozr.graphics.ImageVector.Builder Trim dev.kompozr.text.LineHeightStyle.Trim State \
         dev.kompozr.lifecycle.Lifecycle.State"
    );
}

fn painters_tell_their_class() {
    assert_eq!(painters(), "ColorPainter true");
}

fn modifier_nodes_tell_their_class() {
    assert_eq!(nodes(), "Dot Ring Dot false true");
}

fn indications_tell_their_class() {
    assert_eq!(indications(), "NoIndication DotIndication DotIndication RippleNodeFactory false true");
}

fn nav_keys_and_easings_tell_their_class() {
    assert_eq!(keys(), "Home Profile true false LinearEasing false");
}

fn main() {
    common::run(&[
        ("shapes_tell_their_class", shapes_tell_their_class),
        ("renamed_classes_have_kotlins_names", renamed_classes_have_kotlins_names),
        ("painters_tell_their_class", painters_tell_their_class),
        ("modifier_nodes_tell_their_class", modifier_nodes_tell_their_class),
        ("indications_tell_their_class", indications_tell_their_class),
        ("nav_keys_and_easings_tell_their_class", nav_keys_and_easings_tell_their_class),
    ]);
}
