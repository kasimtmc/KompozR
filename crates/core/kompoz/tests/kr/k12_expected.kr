// (stage 17 K12) A collection literal's type from where it goes, as Kotlin infers it: a declared type, a parameter's, a
// function's result, an `if`'s or a lambda's of one; else its elements' nearest common type.

open class Animal(val name: String) {
    open fun sound() = "..."
}

class Dog(name: String) : Animal(name) {
    override fun sound() = "woof"
}

class Cow(name: String) : Animal(name) {
    override fun sound() = "moo"
}

interface Pet {
    fun pet(): String
}

class Cat(val n: String) : Pet {
    override fun pet() = "purr $n"
}

class Puppy(name: String) : Animal(name), Pet {
    override fun pet() = "lick $name"
}

fun names(xs: List<Animal>): String = xs.joinToString(",") { it.name }

fun animalSet(xs: Set<Animal>): Int = xs.size

fun animalMap(m: Map<String, Animal>): String = m.values.joinToString(",") { it.sound() }

fun make(f: () -> Animal): String = f().name

fun mixed(): List<Animal> = listOf(Dog("a"), Cow("b"))

fun mixedPets(): List<Pet> = listOf(Cat("t"), Puppy("p"))

fun pick(flag: Boolean): Animal = if (flag) Dog("d") else Cow("c")

fun block(flag: Boolean): List<Animal> {
    if (flag) return listOf(Cow("x"), Dog("y"))
    return emptyList()
}

fun expected(flag: Boolean): String {
    val xs: List<Animal> = listOf(Dog("a"), Cow("b"))
    val ys: List<Any> = listOf(1, "a", Dog("d"))
    val arr: Array<Animal> = arrayOf(Dog("a"), Cow("b"))
    val ml: MutableList<Animal> = mutableListOf(Dog("m"))
    ml.add(Cow("c"))
    val e: List<Animal> = emptyList()
    val a: Animal = if (flag) Dog("x") else Cow("y")
    val l: List<Animal> = if (flag) listOf(Dog("x")) else listOf(Cow("y"), Dog("z"))
    val w: Animal = when (xs.size) {
        2 -> Dog("two")
        else -> Cow("other")
    }
    val f: () -> Animal = { Dog("l") }
    val g: () -> List<Animal> = { listOf(Dog("a"), Cow("b")) }
    val nl: List<List<Animal>> = listOf(listOf(Dog("a")), listOf(Cow("b")))
    val nn: List<Animal?> = listOf(Dog("a"), null)
    val s: Set<Animal> = setOf(Dog("s"), Cow("t"))
    val m: Map<String, Animal> = mapOf("a" to Dog("a"), "b" to Cow("b"))
    val inferred = listOf(Dog("i"), Cow("j"))
    return listOf(
        names(xs), ys.size.toString(), names(arr.toList()), names(ml), e.size.toString(), a.name, names(l), w.name,
        f().name, names(g()), nl.size.toString(), nn.size.toString(), s.size.toString(), animalMap(m), names(inferred),
        names(listOf(Dog("p"), Cow("q"))), animalSet(setOf(Dog("a"), Cow("b"))).toString(),
        animalMap(mapOf("k" to Dog("k"), "c" to Cow("c"))), make { Dog("q") }, names(mixed()),
        mixedPets().joinToString(",") { it.pet() }, pick(flag).name, names(block(flag))
    ).joinToString(" ")
}
