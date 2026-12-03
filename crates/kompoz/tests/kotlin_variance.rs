//! (stage 16 K4) Kotlin's declaration-site variance of the user's interfaces and plain classes, run as Kotlin runs
//! it: a `Source<Dog>` where a `Source<Animal>` is taken (a `val`'s type, a parameter, a result, a list's element), a
//! `Sink<Animal>` where a `Sink<Dog>` is (`in T`), a class implementing the interface of its own arguments, a plain
//! class of `out T`. The object seen so is its adapter (codegen's `variance`): its members the object's (a `var`
//! changed through it changes the object), its results mapped (`out`), its arguments mapped back (`in`), its `==`,
//! `toString()`, class and casts the object's; only `===` tells them apart (the adapter isn't the object).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;

kompoz! {
    open class Animal(val name: String) {
        open fun sound() = "..."
        override fun toString() = name
    }

    class Dog(name: String) : Animal(name) {
        override fun sound() = "hav"
    }

    interface Named {
        val label: String
    }

    interface Source<out T> : Named {
        fun next(): T
        val all: List<T>
        val maybe: T?
        var count: Int
        fun each(f: (T) -> Unit)
        fun pick(n: Int): T = if (n > 0) next() else next()
    }

    interface Sink<in T> {
        fun put(x: T): String
        fun putAll(xs: List<T>): Int
    }

    class Kennel : Source<Dog> {
        override val label = "kulübe"
        override fun next() = Dog("karabaş")
        override val all = listOf(Dog("a"), Dog("b"))
        override val maybe: Dog? = null
        override var count = 0
        override fun each(f: (Dog) -> Unit) {
            count += 1
            f(Dog("c"))
        }
        override fun toString() = "Kennel($count)"
    }

    class Names : Sink<Animal> {
        override fun put(x: Animal) = "ad " + x.name
        override fun putAll(xs: List<Animal>) = xs.size
    }

    var lastSeen = ""

    fun names(s: Source<Animal>): String {
        val all: List<Animal> = s.all
        var out = s.label + ":" + s.next().sound() + " " + all.map { it.name } + " " + s.maybe + " " + s.pick(1).name
        s.each { a: Animal -> lastSeen = a.name + a.sound() }
        out += " " + lastSeen
        s.count += 10
        return out
    }

    fun widened(): Source<Animal> = Kennel()

    fun interfaces(): String {
        val k = Kennel()
        val own: Source<Dog> = k
        val wide: Source<Animal> = own
        val line = names(k) + " | " + names(own) + " | " + widened().next().name
        val dogs: Sink<Dog> = Names()
        val list: List<Source<Animal>> = listOf(own, Kennel())
        return line + " | " + k.count + " " + wide.count + " " + dogs.put(Dog("x")) + " " + dogs.putAll(listOf(Dog("y"))) +
            " " + list.size + " " + (wide == own) + " " + (own == wide) + " " + (wide === own) + " " + wide +
            " " + (wide is Kennel) + " " + (wide as? Kennel)?.count + " " + wide::class.simpleName
    }
}

kompoz! {
    class Crate<out T>(val item: T, var note: String) {
        private val made = note.length
        var opened = 0
        fun get(): T {
            opened += 1
            return item
        }
        fun items(): List<T> = listOf(item, item)
        fun <R> mapped(f: (T) -> R): R = f(item)
        fun label() = "$note/$made/$opened"
    }

    class Judge<in T>(val limit: Int) {
        var asked: Int = 0
        fun accepts(x: T): Boolean {
            asked += 1
            return x.toString().length > limit
        }
    }

    fun crateName(c: Crate<Animal>): String = c.get().name + c.get().sound()

    fun plainClasses(): String {
        val dogs = Crate(Dog("kara"), "köpek")
        val animals: Crate<Animal> = dogs
        val line = crateName(dogs) + " " + animals.items().map { it.name } + " " + animals.mapped { it.sound() }
        animals.note = "hayvan"
        val judge = Judge<Animal>(9)
        val dogJudge: Judge<Dog> = judge
        val yes = dogJudge.accepts(Dog("karabaşlarımız"))
        val no = dogJudge.accepts(Dog("x"))
        return line + " " + dogs.note + " " + dogs.opened + " " + animals.label() + " " + (animals == dogs) +
            " " + (animals === dogs) + " " + (animals.hashCode() == dogs.hashCode()) + " " + animals::class.simpleName + " " + yes + " " +
            no + " " + judge.asked + " " + dogJudge.limit
    }
}

fn plain_classes_are_seen_as_their_wider_types() {
    assert_eq!(plain_classes(), "karahav [kara, kara] hav hayvan 2 hayvan/5/2 true false true Crate true false 2 9");
}

fn interfaces_are_seen_as_their_wider_types() {
    assert_eq!(
        interfaces(),
        "kulübe:hav [a, b] null karabaş chav | kulübe:hav [a, b] null karabaş chav | karabaş | 22 22 ad x 1 2 \
         true true false Kennel(22) true 22 Kennel"
    );
}

fn main() {
    common::run(&[
        ("interfaces_are_seen_as_their_wider_types", interfaces_are_seen_as_their_wider_types),
        ("plain_classes_are_seen_as_their_wider_types", plain_classes_are_seen_as_their_wider_types),
    ]);
}
