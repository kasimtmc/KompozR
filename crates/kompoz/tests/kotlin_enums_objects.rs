//! (stage 16) Kotlin's enum classes with state of their own and object expressions with members of their own,
//! through `kompoz!`: what Kotlin does with them, checked from Rust — an entry's `var` one cell every use of the entry
//! sees, the entries made once each in order at the class's first use (their arguments, constructors, initializers
//! and `init` blocks in Kotlin's order), entries' own members, the constructor an entry's arguments choose, overridden
//! properties; an object expression's state, its `init` blocks in order, the locals it captures shared with the
//! function as Kotlin's.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

// ---- enum_entries_with_state -------------------------------------------------------------------------------------

kompoz::kompoz! {
    val enumLog = mutableListOf<String>()

    enum class Light(val label: String, var count: Int = 0) {
        RED("kırmızı"),
        BLUE(3),
        GREEN("yeşil", 2) {
            val bonus = 10
            init {
                enumLog.add("GREEN kendi init $count")
                count += bonus
            }
            fun extra() = bonus + count
            override fun describe() = "$label+${extra()}"
        };

        val upper = label.uppercase()
        var seen = false

        init {
            enumLog.add("init $label $count")
            this.count += 1
        }

        constructor(code: Int) : this("kod$code") {
            enumLog.add("ikincil $code")
        }

        open fun describe() = "$label/$count/$upper"

        fun bump() {
            count++
            seen = true
        }
    }

    enum class Speed(val kmh: Int) {
        SLOW(10),
        FAST(100) {
            override val limit = 120
        },
        TURBO(200) {
            override val limit get() = kmh * 2
        };

        open val limit: Int = kmh + 5
    }

    enum class Shape {
        SQUARE {
            override val sides get() = 4
        },
        TRIANGLE {
            override val sides get() = 3
        };

        abstract val sides: Int
    }

    enum class Gauge(var level: Int) {
        LOW(1),
        HIGH(9) {
            override var level = 90
        };
    }

    fun logSize() = enumLog.size

    fun lightReport(): String {
        val start = Light.RED.count
        val first = enumLog.joinToString("; ")
        Light.RED.bump()
        Light.RED.bump()
        val again = Light.valueOf("RED")
        Light.BLUE.count += 5
        return "$start $first | ${again.count} ${Light.RED.seen} ${Light.GREEN.seen} | " +
            Light.entries.joinToString(" ") { it.describe() } + " | ${Light.BLUE.label}"
    }

    fun speedReport(): String =
        Speed.entries.joinToString(" ") { "${it.name}=${it.limit}" } + " " + Shape.entries.joinToString(" ") { "${it.sides}" }

    fun gaugeReport(): String {
        Gauge.HIGH.level = 91
        Gauge.LOW.level = 2
        return "${Gauge.LOW.level} ${Gauge.HIGH.level}"
    }
}

/// An entry's `var` is one cell (`Light.RED.bump()` seen by `Light.valueOf("RED")`), the entries made once, in
/// order, each its constructor's (a secondary one's after the primary it delegates to) then its body's own `init`.
fn enum_entries_with_state() {
    assert_eq!(
        light_report(),
        "1 init kırmızı 0; init kod3 0; ikincil 3; init yeşil 2; GREEN kendi init 3 | 3 true false | \
         kırmızı/3/KIRMIZI kod3/6/KOD3 yeşil+23 | kod3"
    );
    // (made once: a second report sees the same state, nothing logged again)
    assert_eq!(log_size(), 5);
}

/// Properties the entries override: a stored one each entry's own value, a getter one computed, the class's value
/// for the others; an abstract one; an overriding `var`'s own cell.
fn enum_overridden_properties() {
    assert_eq!(speed_report(), "SLOW=15 FAST=120 TURBO=400 4 3");
    assert_eq!(gauge_report(), "2 91");
}

// ---- object_expressions_with_state -------------------------------------------------------------------------------

kompoz::kompoz! {
    val objectLog = mutableListOf<String>()

    interface Counter {
        val count: Int
        var label: String
        fun bump(): Int
    }

    fun makeCounter(start: Int): Counter {
        var outside = 0
        val counter = object : Counter {
            override var count = start
            override var label = "sayaç"
            val step = 2
            init {
                objectLog.add("init1 $count $step")
            }
            override fun bump(): Int {
                count += step
                outside++
                return count
            }
            init {
                objectLog.add("init2 ${twice()}")
            }
            fun twice() = step * 2
        }
        counter.bump()
        objectLog.add("outside $outside")
        counter.bump()
        objectLog.add("outside $outside")
        counter.label = "yeni"
        return counter
    }

    fun counterReport(): String {
        val c = makeCounter(10)
        val first = c.count
        c.bump()
        return objectLog.joinToString("; ") + " | $first ${c.count} ${c.label}"
    }

    abstract class Plate(val name: String) {
        abstract val area: Int
        fun describe() = "$name:$area"
    }

    fun square(side: Int): Plate = object : Plate("kare") {
        val sides = 4
        override val area get() = side * side + sides - 4
    }

    interface Greeter {
        fun greet(): String
        fun bye(): String = "hoşça kal"
        val mood: String
    }

    class Polite : Greeter {
        override fun greet() = "merhaba"
        override fun bye() = "güle güle"
        override val mood = "sakin"
    }

    fun loud(g: Greeter, mark: String): Greeter = object : Greeter by g {
        override fun greet() = g.greet().uppercase() + mark
    }

    interface Loader {
        suspend fun load(key: String): String
    }

    fun loader(prefix: String): Loader = object : Loader {
        override suspend fun load(key: String) = prefix + key
    }

    interface Wrapper {
        fun <T> wrap(x: T): List<T>
    }

    fun repeater(times: Int, tag: String): Wrapper = object : Wrapper {
        val made = tag + "!"
        override fun <T> wrap(x: T): List<T> = (1..times).map { x }
    }

    fun wrapReport(): String {
        val r = repeater(3, "t")
        return r.wrap("a").joinToString("") + " " + repeater(2, "u").wrap(7).size
    }

    fun shapesReport(): String {
        val g = loud(Polite(), "!")
        return square(3).describe() + " " + g.greet() + " " + g.bye() + " " + g.mood
    }
}

/// An object expression's state: its `var` overrides and own properties made in order with its `init` blocks (one
/// calling its own function), its methods sharing them, and a captured `var` of the function shared with it.
fn object_expressions_with_state() {
    assert_eq!(counter_report(), "init1 10 2; init2 4; outside 1; outside 2 | 14 16 yeni");
}

/// An object expression extending an abstract class with a getter override, and one implementing an interface by
/// delegation (what it doesn't override the delegate's, a default method too).
fn object_expressions_by_delegation_and_getters() {
    assert_eq!(shapes_report(), "kare:9 MERHABA! güle güle sakin");
    let _ = loader("a");
    // (a generic function: the object a class of its own, given the parameters it uses)
    assert_eq!(wrap_report(), "aaa 2");
}

fn main() {
    common::run(&[
        ("enum_entries_with_state", enum_entries_with_state),
        ("enum_overridden_properties", enum_overridden_properties),
        ("object_expressions_with_state", object_expressions_with_state),
        ("object_expressions_by_delegation_and_getters", object_expressions_by_delegation_and_getters),
    ]);
}
