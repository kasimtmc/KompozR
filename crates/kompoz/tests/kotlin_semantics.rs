//! (stage 16 K3) Kotlin's semantics the syntax translated last, run as Kotlin runs them: local classes using their
//! function's locals (a `val`'s value, a `var` shared — what the class changes the function sees, and back —, a
//! delegated local, a local function, a loop's variable at each construction), a lambda given by name to a call with
//! defaults sharing the locals it changes.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::{KompozTestRule, has_text};

/// The text of the node whose text starts with `prefix`.
fn line(rule: &KompozTestRule, prefix: &str, expected: &str) {
    rule.on_node_with(has_text(prefix, true, false), false).assert_text_equals(&[expected]);
}

// ---- local classes capture their function's locals ---------------------------------------------------------------

kompoz! {
    fun localCaptures(base: Int): String {
        var count = 0
        val prefix = "p"
        fun twice(x: Int) = x * 2
        class Counter(val step: Int) {
            val start = count
            fun bump(): Int {
                count += step
                return count
            }
            fun label() = "$prefix$base:$count/${twice(step)}"
            fun next() = Counter(step + 1)
        }
        val c = Counter(2)
        c.bump()
        c.bump()
        count += 10
        val n = c.next()
        n.bump()
        return c.label() + " " + count + " " + n.start
    }

    fun dataAndOpen(tag: String): String {
        var made = 0
        data class Item(val id: Int) {
            init {
                made++
            }
            fun tagged() = "$tag$id"
        }
        open class Shape(val sides: Int) {
            open fun name() = "$tag-shape$sides"
        }
        class Square : Shape(4) {
            override fun name() = "$tag-square " + super.name()
        }
        val a = Item(1)
        val b = a.copy(id = 2)
        val same = Item(1) == a
        val shapes: List<Shape> = listOf(Shape(3), Square())
        return "${a.tagged()} ${b.tagged()} $same $a $made " + shapes.joinToString { it.name() }
    }

    fun eachConstruction(): String {
        val out = mutableListOf<String>()
        for (i in 1..3) {
            class Seen {
                fun show() = "s$i"
            }
            out.add(Seen().show())
        }
        val made = listOf("a", "b").map { word ->
            class Wrap {
                override fun toString() = "<$word>"
            }
            Wrap().toString()
        }
        return out.joinToString(",") + " " + made.joinToString("")
    }
}

fn local_classes_capture_their_functions_locals() {
    assert_eq!(local_captures(7), "p7:17/4 17 14");
    assert_eq!(data_and_open("t"), "t1 t2 true Item(id=1) 3 t-shape3, t-square t-shape4");
    assert_eq!(each_construction(), "s1,s2,s3 <a><b>");
}

// ---- object expressions of every kind, anywhere ------------------------------------------------------------------

kompoz! {
    interface Mapper {
        fun <T> wrap(x: T): List<T>
        fun Int.scaled(): Int
    }

    class Holder(val factor: Int) {
        // (in a member: a generic override and a member extension, a `var` and the member's object used)
        fun mapper(extra: Int): Mapper {
            var calls = 0
            return object : Mapper {
                override fun <T> wrap(x: T): List<T> {
                    calls++
                    return listOf(x, x)
                }
                override fun Int.scaled(): Int = this * factor + extra + calls
            }
        }
    }

    fun useMapper(): String {
        val m = Holder(3).mapper(1)
        val w = m.wrap("a")
        val s = with(m) { 2.scaled() }
        return "$w $s"
    }

    // (its own members used from outside, a `var` of the function changed, an inner class)
    fun counterObject(start: Int): String {
        var total = start
        val acc = object {
            var seen = 0
            fun add(n: Int) {
                total += n
                seen++
            }
            inner class Part(val k: Int) {
                fun show() = "part$k/$seen/$total"
            }
        }
        acc.add(2)
        acc.add(3)
        return "$total ${acc.seen} ${acc.Part(1).show()}"
    }

    // (a `var` overriding the base's `open val`)
    fun renamingType(): NavType<Int> = object : NavType<Int>(isNullableAllowed = false) {
        override var name = "count"
        override fun put(bundle: SavedState, key: String, value: Int) {
            name = "put $key"
            bundle.write { putInt(key, value) }
        }
        override fun get(bundle: SavedState, key: String): Int? = bundle.read { getInt(key) }
        override fun parseValue(value: String): Int = value.toInt()
        override fun serializeAsValue(value: Int): String = "$value"
    }
}

fn object_expressions_of_every_kind() {
    assert_eq!(use_mapper(), "[a, a] 8");
    assert_eq!(counter_object(10), "15 2 part1/2/15");
    let t = renaming_type();
    assert_eq!(t.name(), "count");
    let bundle = SavedState::new();
    t.parse_and_put(&bundle, "k", "4").unwrap();
    assert_eq!(t.name(), "put k");
    assert_eq!(t.get::<i32>(&bundle, "k"), Some(4));
}

// ---- lambdas given by name share what they change ----------------------------------------------------------------

kompoz! {
    inline fun withDefaults(times: Int = 2, before: () -> Unit = {}, block: () -> Unit) {
        before()
        repeat(times) { block() }
    }

    fun plainDefaults(times: Int = 2, before: () -> Unit = {}) {
        repeat(times) { before() }
    }

    @Composable
    fun ByName() {
        var count = 0
        withDefaults(times = 1, before = { count += 1 }) { count += 10 }
        plainDefaults(before = { count += 100 })
        var shown by remember { mutableStateOf("…") }
        LaunchedEffect(Unit) {
            var c = 0
            withDefaults(times = 3, before = { delay(1); c += 1 }) { c += 10 }
            shown = "eşzamansız $c"
        }
        Text("adla $count")
        Text(shown)
    }
}

fn lambdas_given_by_name_share_what_they_change() {
    let rule = KompozTestRule::new(ByName);
    rule.wait_for_idle();
    rule.main_clock().advance_time_by(1_000);
    rule.wait_for_idle();
    line(&rule, "adla", "adla 211");
    line(&rule, "eşzamansız", "eşzamansız 31");
}

// ---- classes' names, `super@Outer` -------------------------------------------------------------------------------

kompoz! {
    class Box
    class Outer {
        class Nested
    }
    interface Pet {
        fun name(): String
    }
    class Dog : Pet {
        override fun name() = "dog"
    }

    fun classNames(): String {
        class Local
        val o = object : Pet {
            override fun name() = "anon"
        }
        val any: Any = Box()
        val pet: Pet = Dog()
        val local: Any = Local()
        return "${Box::class.simpleName} ${Box::class.qualifiedName} ${Outer.Nested::class.simpleName} " +
            "${Outer.Nested::class.qualifiedName} ${Local::class.simpleName} ${Local::class.qualifiedName} " +
            "${any::class.simpleName} ${pet::class.qualifiedName} ${o::class.simpleName} ${local::class.simpleName}"
    }

    open class Named {
        open fun name(): String = "named"
    }

    class Shelf : Named() {
        override fun name(): String = "shelf"
        inner class Slot : Named() {
            override fun name(): String = "slot"
            fun all(): String = super@Shelf.name() + " " + super.name() + " " + this@Shelf.name() + " " + name()
        }
    }

    fun slotAll(): String = Shelf().Slot().all()
}

fn classes_names_and_labeled_super() {
    assert_eq!(class_names(), "Box Box Nested Outer.Nested Local null Box Dog null Local");
    assert_eq!(slot_all(), "named named shelf slot");
}

// ---- a generic composable member of an interface -----------------------------------------------------------------

kompoz! {
    interface Renderer {
        @Composable
        fun <T> Show(item: T, label: (T) -> String)

        @Composable
        fun <T> Twice(item: T, label: (T) -> String) {
            Show(item, label)
            Show(item, label)
        }
    }

    class Plain : Renderer {
        @Composable
        override fun <T> Show(item: T, label: (T) -> String) {
            Text("düz " + label(item))
        }
    }

    class Framed(val tag: String) : Renderer {
        @Composable
        override fun <T> Show(item: T, label: (T) -> String) {
            Text("[$tag " + label(item) + "]")
        }
    }

    @Composable
    fun Renderers() {
        val all: List<Renderer> = listOf(Plain(), Framed("ç"))
        Column {
            for (r in all) {
                r.Show(3) { "n$it" }
                r.Twice("s") { it + "!" }
            }
        }
    }
}

fn generic_composable_members_of_an_interface() {
    let rule = KompozTestRule::new(Renderers);
    rule.wait_for_idle();
    rule.on_node_with_text("düz n3").assert_exists();
    rule.on_all_nodes_with_text("düz s!").assert_count_equals(2);
    rule.on_node_with_text("[ç n3]").assert_exists();
    rule.on_all_nodes_with_text("[ç s!]").assert_count_equals(2);
}

// ---- a `return if … else if …` of an object's member: the function's declared type (C++ kompozc's 06a8bec) -------

kompoz! {
    sealed interface Verdict {
        object Reject : Verdict
        data class Modify(val to: String) : Verdict
        object Allow : Verdict
    }

    interface Interceptor {
        fun intercept(url: String): Verdict
    }

    fun interceptor(): Interceptor = object : Interceptor {
        override fun intercept(url: String): Verdict {
            return if (url.startsWith("x")) Verdict.Reject else if (url.startsWith("m")) Verdict.Modify(url + "!") else Verdict.Allow
        }
    }

    fun verdicts(): String {
        val i = interceptor()
        return listOf("x1", "m2", "a3").map {
            when (val v = i.intercept(it)) {
                is Verdict.Reject -> "ret"
                is Verdict.Modify -> v.to
                is Verdict.Allow -> "izin"
            }
        }.joinToString()
    }
}

fn returned_if_chains_take_the_declared_type() {
    assert_eq!(verdicts(), "ret, m2!, izin");
}

// ---- generic dispatch through an intermediate open class; a constructor's type argument from the type wanted ----

kompoz! {
    interface Wrapper {
        fun <T> wrap(x: T): String = "taban $x"
    }

    open class Middle : Wrapper {
        override fun <T> wrap(x: T): String = "orta $x"
    }

    class Leaf : Middle()

    class Leaf2 : Middle() {
        override fun <T> wrap(x: T): String = "yaprak $x"
    }

    class Bare : Wrapper

    fun dispatched(): String {
        val all: List<Wrapper> = listOf(Middle(), Leaf(), Leaf2(), Bare())
        return all.joinToString { it.wrap(1) } + " / " + Leaf().wrap("d")
    }

    interface Beast {
        fun sound(): String
    }

    class Hound : Beast {
        override fun sound() = "hav"
    }

    sealed class Keeping<out T> {
        data class Value<out T>(val v: T) : Keeping<T>()
        object Empty : Keeping<Nothing>()
    }

    class Cage<T>(val inside: T)

    fun kept(): String {
        val x: Keeping<Beast> = Keeping.Value(Hound())
        val y: Keeping<Beast> = Keeping.Empty
        val c: Cage<Beast> = Cage(Hound())
        val d = Cage<Beast>(Hound())
        val s = when (x) {
            is Keeping.Value -> x.v.sound()
            Keeping.Empty -> "-"
        }
        return "$s ${y == Keeping.Empty} ${c.inside.sound()} ${d.inside.sound()}"
    }
}

fn generic_dispatch_and_expected_type_arguments() {
    assert_eq!(dispatched(), "orta 1, orta 1, yaprak 1, taban 1 / orta d");
    assert_eq!(kept(), "hav true hav hav");
}

// ---- Modifier.Node's DelegatingNode, shouldAutoInvalidate, node, invalidations ---------------------------------

use kompoz::ui::draw::{ContentDrawScope, DrawModifierNode};

kompoz! {
    class NodeLog {
        var text = ""
        fun add(s: String) {
            text += s
        }
    }

    private class Painted(private val log: NodeLog) : Modifier.Node(), DrawModifierNode {
        override fun onAttach() {
            log.add("iç ")
        }

        override fun ContentDrawScope.draw() {
            drawContent()
            log.add("çizdi ")
        }
    }

    private class Delegator(private val log: NodeLog) : DelegatingNode() {
        override val shouldAutoInvalidate = false
        val painted = delegate(Painted(log))

        override fun onAttach() {
            log.add("dış:" + (node === this) + ":" + painted.isAttached + " ")
            invalidateMeasurement()
            invalidateSemantics()
            invalidatePlacement()
        }

        override fun onDetach() {
            log.add("ayrıldı ")
        }
    }

    data class Delegating(val log: NodeLog) : IndicationNodeFactory {
        override fun create(interactionSource: InteractionSource): DelegatableNode = Delegator(log)
    }

    @Composable
    fun DelegatedBox(log: NodeLog, shown: Boolean) {
        if (shown) {
            val source = remember { MutableInteractionSource() }
            Box(Modifier.size(40.dp).clickable(interactionSource = source, indication = Delegating(log)) { })
        }
    }
}

fn delegating_modifier_nodes() {
    let log = NodeLog();
    let shown = mutable_state_of(true);
    let rule = {
        let (log, shown) = (log.clone(), shown.clone());
        KompozTestRule::new(kompozable_lambda!(move || DelegatedBox(log.clone(), shown.get())))
    };
    rule.wait_for_idle();
    let _ = rule.draw();
    let text = log.text();
    assert!(text.contains("iç "), "{text}");
    assert!(text.contains("dış:true:true "), "{text}");
    assert!(text.contains("çizdi "), "{text}");
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(log.text().matches("ayrıldı ").count(), 1);
}

fn main() {
    common::run(&[
        ("local_classes_capture_their_functions_locals", local_classes_capture_their_functions_locals),
        ("object_expressions_of_every_kind", object_expressions_of_every_kind),
        ("lambdas_given_by_name_share_what_they_change", lambdas_given_by_name_share_what_they_change),
        ("classes_names_and_labeled_super", classes_names_and_labeled_super),
        ("generic_composable_members_of_an_interface", generic_composable_members_of_an_interface),
        ("returned_if_chains_take_the_declared_type", returned_if_chains_take_the_declared_type),
        ("generic_dispatch_and_expected_type_arguments", generic_dispatch_and_expected_type_arguments),
        ("delegating_modifier_nodes", delegating_modifier_nodes),
    ]);
}
