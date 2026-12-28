// Stage 16: enum classes with state of their own — `var` properties (one cell per entry), stored body properties made
// once per entry, `init` blocks and secondary constructors in Kotlin's order, entry bodies with properties, functions
// and `init` blocks of their own, properties the entries override.

enum class Light(val label: String, var count: Int = 0) {
    RED("kırmızı"),
    BLUE(3),
    GREEN("yeşil", 2) {
        val bonus = 10
        init { count += bonus }
        fun extra() = bonus + count
        override fun describe() = "$label+${extra()}"
    };

    val upper = label.uppercase()
    var seen = false

    init {
        this.count += 1
    }

    constructor(code: Int) : this("kod$code")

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

enum class Bad : Base

open class Base
