//! (stage 16 K5) Kotlin's variance of every interface and plain class (composable, generic and member extension
//! members, API interfaces above it; base classes, delegations, delegated properties, inner and local classes), a lambda
//! given to a user interface's function-typed member sharing the locals, a generic user class's members typed through
//! its value's type arguments, a property of no written type, a constructor of written type arguments.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::runtime::kt::AutoCloseable;
use kompoz::test::KompozTestRule;

kompoz! {
    open class Animal(val name: String) {
        open fun sound() = "..."
    }

    class Dog(name: String) : Animal(name) {
        override fun sound() = "hav"
    }

    interface Source<out T> {
        val all: List<T>
        fun each(f: (T) -> Unit)
        fun first(): T
    }

    interface Runner {
        fun run(times: Int, f: (Int) -> Unit)
    }

    class Twice : Runner {
        override fun run(times: Int, f: (Int) -> Unit) {
            for (i in 0 until times) f(i)
        }
    }

    class Kennel : Source<Dog> {
        override val all = listOf(Dog("a"), Dog("b"))
        override fun each(f: (Dog) -> Unit) {
            for (d in all) f(d)
        }
        override fun first() = all[0]
    }

    class Holder<T, U>(val first: T) {
        val tag = "h"
        var count = 0
    }

    fun captured(): String {
        var sum = 0
        val names = mutableListOf<String>()
        val r: Runner = Twice()
        r.run(3) { sum += it }
        val s: Source<Animal> = Kennel()
        s.each { names.add(it.name + sum) }
        val k = Kennel()
        k.each { a -> names.add(a.sound()) }
        return "" + sum + " " + names
    }

    fun memberTypes(): String {
        val s: Source<Animal> = Kennel()
        val ns = s.all.map { it.name + it.sound() }
        val f = s.first().sound()
        return "" + ns + " " + f
    }

    fun untyped(): String {
        val h = Holder<Int, String>(4)
        h.count += 1
        return h.tag + h.first + h.count
    }

    interface Shelf<out T> {
        fun top(): T
        fun <R> mapped(f: (T) -> R): R
        fun String.tagged(): T
        val Int.nth: T
        fun label(): String = "raf"
        @Kompozable
        fun Show() {
            Text("raf " + label())
        }
    }

    class DogShelf : Shelf<Dog> {
        override fun top() = Dog("üst")
        override fun <R> mapped(f: (Dog) -> R): R = f(top())
        override fun String.tagged(): Dog = Dog(this + "!")
        override val Int.nth: Dog
            get() = Dog("d" + this)
        @Kompozable
        override fun Show() {
            Text("köpek rafı " + top().name)
        }
    }

    fun shelfLine(s: Shelf<Animal>): String {
        val tagged = with(s) { "x".tagged().name + " " + 3.nth.name }
        return s.top().sound() + " " + s.mapped { it.name + it.sound() } + " " + tagged + " " + s.label()
    }

    fun shelves(): String = shelfLine(DogShelf())

    interface Glow<out T> : Indication {
        fun tint(): T
    }

    class DogGlow : Glow<Dog> {
        override fun tint() = Dog("ışık")
        override fun equals(other: Any?) = other is DogGlow
        override fun hashCode() = 1
    }

    fun glowLine(g: Glow<Animal>): String {
        val i: Indication = g
        val again: Glow<Animal> = DogGlow()
        return g.tint().name + g.tint().sound() + " " + (g == again) + " " + (i is Indication)
    }

    fun glows(): String = glowLine(DogGlow())

    open class Base(val id: Int) {
        var touched = 0
        open fun touch(): Int {
            touched += 1
            return touched
        }
    }

    interface Feed<out T> {
        fun next(): T
    }

    class DogFeed : Feed<Dog> {
        var given = 0
        override fun next(): Dog {
            given += 1
            return Dog("f" + given)
        }
    }

    class Pen<out T>(val first: T, feed: Feed<T>) : Base(7), Feed<T> by feed {
        val lazyName: String by lazy { "tembel" }
        var counter by mutableStateOf(0)
        fun firstName(): String = first.toString()
    }

    fun penLine(p: Pen<Animal>): String {
        p.counter += 1
        return p.first.name + " " + p.next().name + " " + p.touch() + " " + p.id + " " + p.lazyName + " " + p.counter
    }

    fun pens(): String {
        val p = Pen(Dog("ilk"), DogFeed())
        val line = penLine(p)
        return line + " | " + p.touched + " " + p.counter + " " + p.next().name
    }

    open class Held<out T>(val held: T) {
        var reads = 0
    }

    class Crate<out T>(x: T) : Held<T>(x) {
        val lazyFirst: T by lazy { held }
    }

    fun crates(): String {
        val c = Crate(Dog("k"))
        val wide: Crate<Animal> = c
        wide.reads += 2
        return wide.held.name + wide.lazyFirst.name + wide.lazyFirst.sound() + " " + c.reads
    }

    class Framed<out T>(val item: T) : Shape {
        var asked = 0
        val described by lazy { "çerçeve " + asked }
        override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
            asked += 1
            return Outline.Rectangle(size.toRect())
        }
    }

    fun framed(): String {
        val f = Framed(Dog("ç"))
        val wide: Framed<Animal> = f
        val s: Shape = wide
        s.createOutline(Size(1f, 1f), LayoutDirection.Ltr, Density(1f))
        return wide.item.name + " " + f.asked + " " + wide.described
    }

    class Note(val text: String) : AutoCloseable {
        override fun close() {}
    }

    class Keeper<out T>(val item: T) : ViewModel() {
        var hits = 0
    }

    fun keepers(): String {
        val k = Keeper(Dog("vm"))
        val wide: Keeper<Animal> = k
        wide.hits += 1
        wide.addCloseable("not", Note("tut"))
        return wide.item.name + " " + k.hits + " " + k.getCloseable<Note>("not")?.text
    }

    class Outer(val tag: String) {
        inner class Inner<out T>(val item: T) {
            fun describe(): String = tag + ":" + item.toString()
        }
        fun make(d: Dog): Inner<Dog> = Inner(d)
    }

    fun inners(): String {
        val o = Outer("dış")
        val wide: Outer.Inner<Animal> = o.make(Dog("iç"))
        return wide.item.name + " " + wide.describe().startsWith("dış:")
    }

    fun locals(): String {
        var seen = 0
        class Local<out T>(val item: T) {
            fun saw(): Int {
                seen += 1
                return seen
            }
        }
        val l: Local<Animal> = Local(Dog("yerel"))
        return l.item.name + " " + l.saw() + " " + seen
    }

    @Kompozable
    fun Shelves() {
        val s: Shelf<Animal> = DogShelf()
        s.Show()
    }
}

fn lambdas_capturing_locals_given_to_interface_members() {
    assert_eq!(captured(), "3 [a3, b3, hav, hav]");
}

fn member_types_through_a_variant_view() {
    assert_eq!(member_types(), "[ahav, bhav] hav");
}

fn untyped_properties_hold_no_type_parameter() {
    assert_eq!(untyped(), "h41");
}

fn interfaces_of_every_member_kind_are_adapted() {
    assert_eq!(shelves(), "hav üsthav x! d3 raf");
    let rule = KompozTestRule::new(Shelves);
    rule.wait_for_idle();
    rule.on_node_with_text("köpek rafı üst").assert_exists();
}

fn plain_classes_of_every_shape_are_adapted() {
    assert_eq!(pens(), "ilk f1 1 7 tembel 1 | 1 1 f2");
    assert_eq!(inners(), "iç true");
    assert_eq!(crates(), "kkhav 2");
    // (an API base class's part, a ViewModel's: the object's own)
    assert_eq!(keepers(), "vm 1 tut");
    // (a thread-safe API interface's class: its adapter bound to this thread too, its initializer's lambda the object's)
    assert_eq!(framed(), "ç 1 çerçeve 1");
    assert_eq!(locals(), "yerel 1 1");
}

fn interfaces_under_the_api_are_adapted() {
    assert_eq!(glows(), "ışıkhav true true");
}

fn main() {
    common::run(&[
        ("interfaces_of_every_member_kind_are_adapted", interfaces_of_every_member_kind_are_adapted),
        ("interfaces_under_the_api_are_adapted", interfaces_under_the_api_are_adapted),
        ("plain_classes_of_every_shape_are_adapted", plain_classes_of_every_shape_are_adapted),
        ("lambdas_capturing_locals_given_to_interface_members", lambdas_capturing_locals_given_to_interface_members),
        ("member_types_through_a_variant_view", member_types_through_a_variant_view),
        ("untyped_properties_hold_no_type_parameter", untyped_properties_hold_no_type_parameter),
    ]);
}
