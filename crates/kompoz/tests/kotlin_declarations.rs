//! (stage 16) Kotlin's declarations the syntax translates since stage 16, run as Kotlin runs them: `tailrec`
//! functions (a loop: a deep recursion takes no stack), extensions of nullable and function types, `protected`
//! members (their class's and subclasses'), `inline class`, `expect`/`actual`, `external` (a Rust function of the
//! module), composable members of generic, open and interface classes, member extensions, constructors delegating
//! to `super`, nested types.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

// ---- tailrec -----------------------------------------------------------------------------------------------------

kompoz! {
    tailrec fun gcd(a: Int, b: Int): Int = if (b == 0) a else gcd(b, a % b)

    tailrec fun sumDown(n: Long, acc: Long = 0L): Long {
        if (n == 0L) return acc
        return sumDown(n - 1L, acc + n)
    }

    // (a `Unit` one: its last statement the tail call; `step` defaulted anew each time)
    tailrec fun countInto(log: MutableList<Int>, n: Int, step: Int = 1) {
        if (n <= 0) return
        log.add(n)
        countInto(log, n - step)
    }

    class Digits(val base: Int) {
        tailrec fun count(n: Int, acc: Int = 1): Int = if (n < base) acc else count(n / base, acc + 1)
    }
}

fn tailrec_functions() {
    assert_eq!(gcd(1071, 462), 21);
    // (a million calls deep: Kotlin's loop, no stack overflow)
    assert_eq!(named_args!(sum_down(1_000_000_i64)), 500_000_500_000_i64);
    let log = kompoz::runtime::kt::MutableList::<i32>::new();
    named_args!(count_into(log.clone(), 3));
    assert_eq!(log.to_vec(), vec![3, 2, 1]);
    assert_eq!(named_args!(Digits(10).count(12345)), 5);
}

// ---- extensions of nullable and function types -------------------------------------------------------------------

kompoz! {
    fun String?.orDash(): String = if (this == null) "-" else this

    fun String?.size(): Int = this?.length ?: 0

    fun String?.describe(): String {
        if (this != null) return "metin $this"
        return "yok"
    }

    fun (() -> Int).twice(): Int = this() + this()

    fun ((Int) -> Int).applyTo(x: Int): Int = this(this(x))

    fun nullableTexts(s: String?): String = "${s.orDash()} ${"x".orDash()} ${s.size()} ${s.describe()} ${"y".describe()}"

    fun functionTexts(): String {
        val f = { 21 }
        val g: (Int) -> Int = { it * 3 }
        return "${f.twice()} ${g.applyTo(2)}"
    }
}

fn extensions_of_nullable_and_function_types() {
    assert_eq!(nullable_texts(None::<String>), "- x 0 yok metin y");
    assert_eq!(nullable_texts(Some("abc".to_string())), "abc x 3 metin abc metin y");
    assert_eq!(function_texts(), "42 18");
}

// ---- protected, inline class, expect/actual, external ---------------------------------------------------------------

/// The Rust function Kotlin's `external fun scaled` is.
fn scaled(x: i32) -> i32 {
    x * 10
}

kompoz! {
    open class Meter {
        protected var stride = 2
        protected fun advance(n: Int) = n + stride
        fun walk(n: Int) = advance(n)
    }

    class DoubleMeter : Meter() {
        fun widen() { stride = stride * 2 }
        fun leap(n: Int) = advance(advance(n))
    }

    inline class Cents(val amount: Int)

    expect fun platformName(): String
    actual fun platformName(): String = "kompoz"

    external fun scaled(x: Int): Int

    fun declarationTexts(): String {
        val m = DoubleMeter()
        val before = m.walk(1)
        m.widen()
        return "$before ${m.walk(1)} ${m.leap(1)} ${Cents(5)} ${Cents(5) == Cents(5)} ${platformName()} ${scaled(4)}"
    }
}

fn protected_inline_expect_external() {
    assert_eq!(declaration_texts(), "3 5 9 Cents(amount=5) true kompoz 40");
}

// ---- composable members of generic, interface and open classes ---------------------------------------------------

kompoz! {
    class Holder<T>(val value: T) {
        @Kompozable
        fun Show(prefix: String) {
            Text("$prefix $value")
        }

        @Kompozable
        fun <R> ShowMapped(f: (T) -> R) {
            val r: R = f(value)
            Text("eşlenen $r")
        }
    }

    interface Screen {
        val title: String

        @Kompozable
        fun Content()

        // (a body of the interface's: its object Kotlin's virtual call has)
        @Kompozable
        fun Header(suffix: String) {
            Text("$title$suffix")
        }
    }

    class Home(override val title: String) : Screen {
        @Kompozable
        override fun Content() {
            Header("!")
            Text("ev içeriği")
        }
    }

    class About : Screen {
        override val title = "hakkında"

        @Kompozable
        override fun Content() {
            Header("?")
        }

        @Kompozable
        override fun Header(suffix: String) {
            Text("başlık $title$suffix")
        }
    }

    open class Card(val label: String) {
        @Kompozable
        open fun Body() {
            Text("kart $label")
        }

        @Kompozable
        fun Framed() {
            Row {
                Text("[")
                Body()
                Text("]")
            }
        }
    }

    class RedCard(label: String) : Card(label) {
        @Kompozable
        override fun Body() {
            Text("kırmızı $label")
        }
    }

    @Kompozable
    fun Screens() {
        val screens: List<Screen> = listOf(Home("ana"), About())
        val cards: List<Card> = listOf(Card("düz"), RedCard("kırmızı kart"))
        Column {
            Holder(3).Show("sayı")
            Holder("a").ShowMapped { it + "b" }
            for (s in screens) s.Content()
            for (c in cards) c.Framed()
        }
    }
}

fn composable_members_of_generic_interface_and_open_classes() {
    let rule = KompozTestRule::new(Screens);
    for text in ["sayı 3", "eşlenen ab", "ana!", "ev içeriği", "başlık hakkında?", "kart düz", "kırmızı kırmızı kart"]
    {
        rule.on_node_with_text(text).assert_exists();
    }
}

// ---- member extensions, an interface's `var` with accessors ---------------------------------------------------------

kompoz! {
    class Spot2(val x: Int, val y: Int)

    class Scaler(val factor: Int) {
        fun Spot2.scaled(): Spot2 = Spot2(x * factor, y * factor)

        fun String?.orFactor(): Int = if (this == null) factor else this.length

        fun applyTo(p: Spot2, s: String?): String {
            val q = p.scaled()
            return "${q.x},${q.y} ${s.orFactor()} ${"abc".orFactor()}"
        }
    }

    interface Formatter {
        val unit: String
        fun Int.formatted(): String = "$this $unit"
        fun Int.short(): String
        val Int.doubled: Int
        fun show(n: Int): String = n.formatted() + "/" + n.short() + "/" + n.doubled
    }

    class Meters : Formatter {
        override val unit = "metre"
        override fun Int.short(): String = "${this}m"
        override val Int.doubled: Int get() = this * 2
    }

    interface Tally {
        val log: MutableList<Int>
        var total: Int
            get() = log.sum()
            set(value) { log.add(value - log.sum()) }
    }

    class ListTally : Tally {
        override val log: MutableList<Int> = mutableListOf(1, 2)
    }

    fun extensionTexts(): String {
        val t: Tally = ListTally()
        t.total = 10
        t.total += 5
        return "${Scaler(3).applyTo(Spot2(1, 2), null)} | ${Meters().show(4)} | ${t.total} ${t.log}"
    }
}

fn member_extensions_and_interface_accessors() {
    assert_eq!(extension_texts(), "3,6 3 3 | 4 metre/4m/8 | 15 [1, 2, 7, 5]");
}

// ---- constructors delegating to `super` --------------------------------------------------------------------------

kompoz! {
    val madeLog = mutableListOf<String>()

    open class Shape(val tag: String) {
        init { madeLog.add("shape $tag") }
    }

    // (no primary constructor: each secondary one makes the superclass's part first, then the class's initializers
    // run, then its own body — Kotlin's order)
    class Circle : Shape {
        val extra: String = "ek"
        init { madeLog.add("circle init $extra $tag") }

        constructor(n: Int) : super("n$n") {
            madeLog.add("ctor int $n")
        }

        constructor(s: String) : super(s.uppercase()) {
            madeLog.add("ctor str $s")
        }

        constructor() : this(7) {
            madeLog.add("ctor none")
        }
    }

    class Counted {
        var n = 1
        constructor(x: Int) {
            n = x
        }
    }

    fun superTexts(): String {
        val a = Circle(2)
        val b = Circle("ab")
        val c = Circle()
        return "${a.tag} ${b.tag} ${c.tag} ${Counted(5).n} | ${madeLog.joinToString("; ")}"
    }

    // (an open class made by secondary constructors: its own objects and a subclass's super call through them)
    val trail = mutableListOf<String>()

    open class Middle : Shape {
        val size: Int = 3
        init { trail.add("middle init $size") }

        constructor(n: Int) : super("m$n") {
            trail.add("middle int $n")
        }

        constructor(s: String, k: Int) : this(k) {
            trail.add("middle str $s")
        }
    }

    class Leaf(x: Int) : Middle("yaprak", x) {
        init { trail.add("leaf init") }
    }

    fun openTexts(): String {
        val a = Middle(1)
        val b = Leaf(2)
        return "${a.tag} ${b.tag} ${b.size} | ${trail.joinToString("; ")}"
    }
}

fn constructors_delegating_to_super() {
    assert_eq!(
        super_texts(),
        "n2 AB n7 5 | shape n2; circle init ek n2; ctor int 2; shape AB; circle init ek AB; ctor str ab; shape n7; \
         circle init ek n7; ctor int 7; ctor none"
    );
    assert_eq!(
        open_texts(),
        "m1 m2 3 | middle init 3; middle int 1; middle init 3; middle int 2; middle str yaprak; leaf init"
    );
}

// ---- a generic sealed class's cases of other type arguments --------------------------------------------------------

kompoz! {
    sealed class Outcome<out T> {
        abstract val label: String
        data class Done<out T>(val value: T) : Outcome<T>() {
            override val label = "bitti"
        }
        // (cases whose type parameters aren't the sealed class's arguments as they are)
        data class Many<T>(val items: List<T>) : Outcome<List<T>>() {
            override val label = "çok"
        }
        data class Tagged<T, U>(val value: T, val tag: U) : Outcome<T>() {
            override val label = "etiketli"
        }
    }

    fun describe(o: Outcome<List<Int>>): String = when (o) {
        is Outcome.Done -> "done ${o.value}"
        is Outcome.Many -> "many ${o.items.size} ${o.label}"
        is Outcome.Tagged<*, *> -> "tagged ${o.label}"
    }

    fun outcomeTexts(): String {
        val a: Outcome<List<Int>> = Outcome.Many(listOf(1, 2, 3))
        val b: Outcome<List<Int>> = Outcome.Done(listOf(4))
        val c: Outcome<Int> = Outcome.Tagged(5, "x")
        val many = a as? Outcome.Many<Int>
        return "${describe(a)} | ${describe(b)} | ${c.label} $c ${many?.items} ${a == Outcome.Many(listOf(1, 2, 3))}"
    }
}

fn generic_sealed_cases_of_other_arguments() {
    assert_eq!(outcome_texts(), "many 3 çok | done [4] | etiketli Tagged(value=5, tag=x) [1, 2, 3] true");
}

// ---- nested types --------------------------------------------------------------------------------------------------

kompoz! {
    // (a nested class's own name is seen inside its outer class only: `Stroke(…)` outside is the API's — C++ kompozc's
    // 6bc4fbf point)
    sealed class RatingStyle {
        data class Stroke(val width: Float) : RatingStyle()
        data class Fill(val alpha: Float) : RatingStyle()

        fun thin(): RatingStyle = Stroke(1f)
    }

    fun drawnCap(): Boolean {
        val s = Stroke(width = 3f, cap = StrokeCap.Round)
        return s == s
    }

    fun firstEntry(m: Map<String, Int>): Map.Entry<String, Int> = m.entries.first()

    fun styleTexts(m: Map<String, Int>): String {
        val n = m.size + 1
        val s: RatingStyle.Stroke = RatingStyle.Stroke(width = 2f)
        return "${s.width} ${RatingStyle.Fill(0.5f)} ${RatingStyle.Fill(1f).thin()} $n"
    }
}

fn nested_types() {
    let map: kompoz::runtime::kt::KtMap<String, i32> =
        [("a".to_string(), 1), ("b".to_string(), 2)].into_iter().collect();
    assert_eq!(style_texts(map), "2.0 Fill(alpha=0.5) Stroke(width=1.0) 3");
    assert!(drawn_cap(), "the API's Stroke");
    let map: kompoz::runtime::kt::KtMap<String, i32> = [("a".to_string(), 1)].into_iter().collect();
    assert_eq!(first_entry(map), ("a".to_string(), 1));
}

// ---- Parcelable's other forms ------------------------------------------------------------------------------------

kompoz! {
    // (Java's form: the companion's `@JvmField val CREATOR`, an object of `Parcelable.Creator`)
    data class Spot(val x: Int, val label: String) : Parcelable {
        override fun describeContents(): Int = 0

        override fun writeToParcel(dest: Parcel, flags: Int) {
            dest.writeInt(x)
            dest.writeString(label)
        }

        companion object {
            @JvmField
            val CREATOR = object : Parcelable.Creator<Spot?> {
                override fun createFromParcel(source: Parcel): Spot? = Spot(source.readInt(), "${source.readString()}!")

                override fun newArray(size: Int): Array<Spot?> = arrayOfNulls(size)
            }
        }
    }

    // ((stage 16 K3) a creator of non-null values, `Parcelable.Creator<Mark>`: its `newArray` an `Array<Mark?>`)
    data class Mark(val n: Int) : Parcelable {
        override fun describeContents(): Int = 0

        override fun writeToParcel(dest: Parcel, flags: Int) {
            dest.writeInt(n)
        }

        companion object CREATOR : Parcelable.Creator<Mark> {
            override fun createFromParcel(source: Parcel): Mark = Mark(source.readInt() * 10)

            override fun newArray(size: Int): Array<Mark?> = arrayOfNulls(size)
        }
    }

    data class Pin(val n: Int) : Parcelable {
        override fun describeContents(): Int = 0

        override fun writeToParcel(dest: Parcel, flags: Int) {
            dest.writeInt(n)
        }

        companion object {
            @JvmField
            val CREATOR = object : Parcelable.Creator<Pin> {
                override fun createFromParcel(source: Parcel): Pin = Pin(source.readInt() + 1)

                override fun newArray(size: Int): Array<Pin?> = arrayOfNulls(size)
            }
        }
    }

    // (no `CREATOR`: written, but Android can't read it back)
    data class Lost(val n: Int) : Parcelable {
        override fun describeContents(): Int = 0

        override fun writeToParcel(dest: Parcel, flags: Int) {
            dest.writeInt(n)
        }
    }
}

fn parcelable_creators() {
    let saved = Saveable::save(&Spot(4, "a"));
    assert_eq!(<Spot as Saveable>::restore(&saved), Some(Spot(4, "a!")));
    assert_eq!(<Mark as Saveable>::restore(&Saveable::save(&Mark(3))), Some(Mark(30)));
    assert_eq!(<Pin as Saveable>::restore(&Saveable::save(&Pin(3))), Some(Pin(4)));
    assert_eq!(Mark::Companion.new_array(2), vec![None, None]);
    let saved = Saveable::save(&Lost(1));
    let thrown = common::thrown(|| <Lost as Saveable>::restore(&saved));
    assert!(
        thrown
            .as_deref()
            .is_some_and(|t| t.contains("Parcelable protocol requires a Parcelable.Creator object called CREATOR")),
        "{thrown:?}"
    );
}

fn main() {
    common::run(&[
        ("tailrec_functions", tailrec_functions),
        ("extensions_of_nullable_and_function_types", extensions_of_nullable_and_function_types),
        ("protected_inline_expect_external", protected_inline_expect_external),
        ("parcelable_creators", parcelable_creators),
        ("nested_types", nested_types),
        ("generic_sealed_cases_of_other_arguments", generic_sealed_cases_of_other_arguments),
        ("constructors_delegating_to_super", constructors_delegating_to_super),
        ("member_extensions_and_interface_accessors", member_extensions_and_interface_accessors),
        (
            "composable_members_of_generic_interface_and_open_classes",
            composable_members_of_generic_interface_and_open_classes,
        ),
    ]);
}
