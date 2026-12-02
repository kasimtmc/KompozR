//! (stage 16) Kotlin's statements and expressions the syntax translated last, run as Kotlin runs them: assignments and
//! increments through a safe call (`a?.b = v`, `a?.b += v`, `a?.b++`: nothing, the value not evaluated, where `a` is
//! null) and to a parenthesized place, a local function's `vararg`, any infix function (a local extension's, a generic
//! one's), an extension property of a function type, local classes in any block (a loop's, a lambda's, a local
//! function's, a member function's, an accessor's), class literals of values (`x::class`: the runtime class, an
//! object held by its interface its own class's), jumps out of an annotated lambda and an inline infix function's,
//! suspending lambdas given to the file's inline functions of every kind (an extension, a generic one, with defaults,
//! a vararg, a `suspend` one: their suspending twins). And C++ kompozc's parser points (0704e5d, 31a19ef, 34ef1e4):
//! arguments named by keywords (`default =`, `type =`), a receiver's member called over a local of its name
//! (`items(items.size) { … }`), `it` in a lambda taking no parameters being the enclosing lambda's, an object
//! expression's members a line each inside a call's parentheses.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::{KompozTestRule, has_text};

/// The text of the node whose text starts with `prefix`.
fn line(rule: &KompozTestRule, prefix: &str, expected: &str) {
    rule.on_node_with(has_text(prefix, true, false), false).assert_text_equals(&[expected]);
}

// ---- assignments and increments ----------------------------------------------------------------------------------

kompoz! {
    class Cell(var n: Int) {
        var label = "c"
    }

    class Holder(var cell: Cell?)

    data class Point(var x: Int, var y: Int)

    var evaluated = 0

    fun value(v: Int): Int {
        evaluated++
        return v
    }

    fun safeAssignments(present: Boolean): String {
        val c: Cell? = if (present) Cell(1) else null
        evaluated = 0
        c?.n = value(10)
        c?.n += value(5)
        c?.n++
        ++c?.n
        c?.label += "!"
        val old = c?.n++
        val new = ++c?.n
        val h: Holder? = if (present) Holder(Cell(7)) else null
        h?.cell?.n = 70
        h?.cell?.n -= 1
        val p: Point? = if (present) Point(1, 2) else null
        p?.x = 5
        p?.y++
        return "${c?.n} ${c?.label} $old $new ${h?.cell?.n} ${p?.x},${p?.y} $evaluated"
    }

    fun parenthesized(): String {
        var k = 1
        (k) = k + 3
        (k)++
        ++(k)
        val c = Cell(2)
        (c.n) = 3
        (c.n)++
        val xs = mutableListOf(1, 2)
        (xs[0]) = 9
        (xs[1])++
        return "$k ${c.n} $xs"
    }
}

fn assignments_and_increments_through_safe_calls() {
    assert_eq!(safe_assignments(true), "19 c! 17 19 69 5,3 2");
    assert_eq!(safe_assignments(false), "null null null null null null,null 0");
    assert_eq!(parenthesized(), "6 4 [9, 3]");
}

// ---- local functions' varargs, infix functions, function types' extension properties -----------------------------

kompoz! {
    infix fun <T> T.pairWith(other: T): List<T> = listOf(this, other)

    val ((Int) -> Int).atZero: Int
        get() = this(0)

    val (() -> String).shouted: String
        get() = this().uppercase() + "!"

    fun localVarargs(): String {
        fun join(separator: String, vararg parts: String): String = parts.joinToString(separator)
        fun sum(vararg xs: Int): Int {
            var total = 0
            for (x in xs) total += x
            return total
        }
        val more = intArrayOf(4, 5)
        return join("-", "a", "b", "c") + " " + sum(1, 2, *more, 3) + " [" + join(separator = "+") +
            "] " + sum()
    }

    fun infixes(a: Int): String {
        infix fun Int.minus2(o: Int) = this - o * 2
        val f = { x: Int -> x + 1 }
        val g: (Int) -> Int = { it * 3 + 2 }
        val h = { "merhaba" }
        return "${1 pairWith 2} ${"x" pairWith "y"} ${a minus2 3} ${f.atZero} ${g.atZero} ${h.shouted}"
    }
}

fn varargs_infixes_and_function_type_properties() {
    assert_eq!(local_varargs(), "a-b-c 15 [] 0");
    assert_eq!(infixes(10), "[1, 2] [x, y] 4 1 2 MERHABA!");
}

// ---- local classes in any block -----------------------------------------------------------------------------------

kompoz! {
    fun localClasses(xs: List<Int>): String {
        var out = ""
        for (x in xs) {
            class Twice(val v: Int) {
                fun get() = v * 2
            }
            out += Twice(x).get()
        }
        xs.forEach {
            data class Tag(val n: Int)
            out += " " + Tag(it)
        }
        fun helper(): Int {
            class Inner(val k: Int)
            return Inner(3).k
        }
        if (xs.isNotEmpty()) {
            class Shadow(val s: String)
            out += " " + Shadow("ilk").s
        }
        if (xs.size > 1) {
            class Shadow(val s: String, val t: String)
            out += " " + Shadow("iki", "!").t
        }
        return out + " " + helper()
    }

    class Maker {
        fun make(): Int {
            class Local(val a: Int) {
                fun plus(b: Int) = a + b
            }
            return Local(1).plus(2)
        }

        val described: String
            get() {
                class Part(val name: String)
                return Part("parça").name
            }
    }
}

fn local_classes_in_any_block() {
    assert_eq!(local_classes(ints(&[1, 2])), "24 Tag(n=1) Tag(n=2) ilk ! 3");
    assert_eq!(Maker().make(), 3);
    assert_eq!(Maker().described(), "parça");
}

fn ints(xs: &[i32]) -> Vec<i32> {
    xs.to_vec()
}

// ---- class literals of values -------------------------------------------------------------------------------------

kompoz! {
    interface Animal {
        fun sound(): String
    }

    class Dog : Animal {
        override fun sound() = "hav"
        fun me(): String = "${this::class.simpleName}"
    }

    class Cat : Animal {
        override fun sound() = "miyav"
    }

    fun classes(): String {
        val a: Animal = Dog()
        val b: Animal = Cat()
        val c: Animal = Dog()
        val s = "yazı"
        val any: Any = Cat()
        return "${a::class == c::class} ${a::class == b::class} ${a::class == Dog::class} ${s::class == String::class} " +
            "${b::class.simpleName} ${Dog().me()} ${any::class == Cat::class}"
    }
}

fn class_literals_of_values() {
    assert_eq!(classes(), "true false true true Cat Dog true");
}

// ---- jumps out of an annotated lambda, an inline infix function's ------------------------------------------------

kompoz! {
    inline infix fun Int.then(block: (Int) -> Int): Int = block(this)

    fun firstNegative(xs: List<Int>): Int {
        xs.forEach(@Suppress("UNUSED") { if (it < 0) return it })
        return 0
    }

    fun thenJumps(x: Int): Int {
        val y = x then { if (it < 0) return -100; it * 2 }
        return y + 1
    }

    fun breaks(xs: List<Int>): Int {
        var total = 0
        for (x in xs) {
            total += x then { if (it > 2) break; it }
        }
        return total
    }
}

fn jumps_out_of_annotated_and_infix_lambdas() {
    assert_eq!(first_negative(ints(&[3, -2, -5])), -2);
    assert_eq!(first_negative(ints(&[3])), 0);
    assert_eq!(then_jumps(4), 9);
    assert_eq!(then_jumps(-1), -100);
    assert_eq!(breaks(ints(&[1, 2, 3, 4])), 3);
}

// ---- suspending lambdas given to the file's inline functions of every kind -----------------------------------------

kompoz! {
    inline fun <T> measured(block: () -> T): T {
        val v = block()
        return v
    }

    inline fun Int.timesDo(block: (Int) -> Unit) {
        for (i in 0 until this) block(i)
    }

    inline fun withDefaults(times: Int = 2, before: () -> Unit = {}, block: () -> Unit) {
        before()
        repeat(times) { block() }
    }

    inline fun eachOf(vararg xs: Int, block: (Int) -> Unit) {
        for (x in xs) block(x)
    }

    suspend inline fun afterDelay(block: () -> String): String {
        delay(1)
        return block()
    }

    @Kompozable
    fun InlineTwins() {
        var shown by remember { mutableStateOf("…") }
        LaunchedEffect(Unit) {
            val m = measured {
                delay(5)
                7
            }
            var count = 0
            3.timesDo {
                delay(1)
                count += it
            }
            withDefaults { delay(1); count += 10 }
            // (by name: through the builder — what its lambdas change is the outer `var`s, shared (stage 16 K3))
            val added = mutableListOf<Int>()
            withDefaults(times = 1, before = { delay(1); added.add(100) }) { added.add(1000) }
            count += added.sum()
            eachOf(1, 2, 3) {
                delay(1)
                count += it * 10000
            }
            val s = afterDelay {
                delay(1)
                "son"
            }
            shown = "ikizler $m $count $s"
        }
        Text(shown)
    }
}

fn suspending_lambdas_of_the_files_inline_functions() {
    let rule = KompozTestRule::new(InlineTwins);
    rule.wait_for_idle();
    // (the coroutine's delays: the clock moved past them)
    rule.main_clock().advance_time_by(1_000);
    rule.wait_for_idle();
    line(&rule, "ikizler", "ikizler 7 61123 son");
}

// ---- C++ kompozc's parser points ------------------------------------------------------------------------------------

kompoz! {
    fun keywords(type: Int, default: Int = 2, match: String = "m", loop: Boolean = false): String =
        "anahtar $type $default $match $loop"

    interface Shape {
        fun area(): Int
        fun name(): String
    }

    fun describe(s: Shape) = "${s.name()} ${s.area()}"

    @Kompozable
    fun ParserPoints() {
        val items = listOf("a", "b", "c")
        Column {
            Text(keywords(type = 1, default = 3, match = "x", loop = true))
            Text(keywords(default = 5, type = 4))
            Text(describe(object : Shape {
                override fun area() = 6
                override fun name() = "kare"
            }))
            LazyColumn(Modifier.height(400.dp)) {
                items(items.size) {
                    Row {
                        Button(onClick = { println("tıklandı $it") }) { Text("düğme $it") }
                        Slot(content = { Text("yuva $it ${items[it]}") })
                    }
                }
            }
        }
    }

    @Kompozable
    fun Slot(content: @Kompozable () -> Unit) {
        content()
    }
}

fn kompozc_parser_points() {
    let rule = KompozTestRule::new(ParserPoints);
    rule.wait_for_idle();
    line(&rule, "anahtar 1", "anahtar 1 3 x true");
    line(&rule, "anahtar 4", "anahtar 4 5 m false");
    line(&rule, "kare", "kare 6");
    rule.on_node_with_text("düğme 2").assert_exists();
    line(&rule, "yuva 1", "yuva 1 b");
}

fn main() {
    common::run(&[
        ("assignments_and_increments_through_safe_calls", assignments_and_increments_through_safe_calls),
        ("varargs_infixes_and_function_type_properties", varargs_infixes_and_function_type_properties),
        ("local_classes_in_any_block", local_classes_in_any_block),
        ("class_literals_of_values", class_literals_of_values),
        ("jumps_out_of_annotated_and_infix_lambdas", jumps_out_of_annotated_and_infix_lambdas),
        ("suspending_lambdas_of_the_files_inline_functions", suspending_lambdas_of_the_files_inline_functions),
        ("kompozc_parser_points", kompozc_parser_points),
    ]);
}
