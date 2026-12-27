//! (stage 16 K3) Kotlin's read-only collections as Kotlin holds them — references to the caller's object, never
//! copies —, run as Kotlin runs them: a `MutableMap`'s `keys`/`values`/`entries` live views (removing a key through
//! `keys` removes its entry), a `Set`/`Map`/`List` parameter, result or `val` holding a mutable one seen changing
//! (`is MutableList` true of it, changed through `as MutableList`), a top-level `val x: List<T>` of a mutable list,
//! an extension property of a read-only collection on a mutable one, `x is MutableList<*>` of a value of `Any`,
//! `MutableCollection`/`MutableIterable` parameters, a map's entries by Kotlin's names (`entry.key`, `entry.value`,
//! `forEach { it.key }`, `for ((k, v) in map)`).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;

kompoz! {
    // ---- a MutableMap's views ----

    fun mapViews(): String {
        val m = mutableMapOf("a" to 1)
        val ks = m.keys
        val vs = m.values
        val es = m.entries
        m["b"] = 2
        val removed = m.keys.remove("a")
        val missing = m.keys.remove("z")
        m["c"] = 3
        var out = ""
        for (e in es) out += e.key + "=" + e.value + ";"
        return "$ks $vs ${es.size} $removed $missing $m $out"
    }

    // ---- read-only parameters, results and vals: the caller's object ----

    fun keep(xs: List<Int>): List<Int> = xs

    fun grow(xs: List<Int>): Boolean {
        if (xs is MutableList) {
            xs.add(xs.size + 1)
            return true
        }
        return false
    }

    fun describe(s: Set<String>, m: Map<String, Int>): String =
        "${s.size} ${m.size} ${"a" in s} ${m["a"]} ${m.keys} ${m.values}"

    fun views(): String {
        val src = mutableListOf(1)
        val kept = keep(src)
        src.add(2)
        val grew = grow(src)
        val notGrown = grow(listOf(7))
        val ms = mutableSetOf("a")
        val mm = mutableMapOf("a" to 1)
        val keepSet: Set<String> = ms
        val keepMap: Map<String, Int> = mm
        ms.add("b")
        mm["b"] = 2
        return "$kept ${kept is MutableList} $grew $notGrown $src | $keepSet $keepMap | " +
            describe(ms, mm) + " | " + describe(setOf("x"), mapOf("x" to 9))
    }

    val shared = mutableListOf(1)
    val seen: List<Int> = shared

    fun topLevel(): String {
        shared.add(2)
        return "$seen ${seen.size}"
    }

    // ---- extension properties, `is` of `Any`, MutableCollection ----

    val List<Int>.total: Int get() = sum()
    val Set<String>.joined: String get() = joinToString("+")

    fun extensions(): String {
        val xs = mutableListOf(1, 2)
        val v: List<Int> = xs
        val s = mutableSetOf("p", "q")
        return "${xs.total} ${v.total} ${listOf(5).total} ${s.joined}"
    }

    fun kinds(x: Any): String =
        "${x is MutableList<*>} ${x is List<*>} ${x is Set<*>} ${x is MutableMap<*, *>} ${x is Map<*, *>}"

    fun count(c: MutableCollection<Int>, i: MutableIterable<Int>, r: Collection<Int>): Int {
        c.add(10)
        var n = 0
        for (x in i) n += x
        return c.size + r.size + n
    }

    // ---- a map's entries by Kotlin's names ----

    fun entries(): String {
        val m = mapOf("x" to 1, "y" to 2)
        var out = ""
        m.forEach { out += it.key + it.value }
        for (e in m.entries) out += e.key
        out += m.entries.map { it.value }.sum()
        for ((k, v) in m) out += "$k$v"
        val mm = mutableMapOf("z" to 3)
        mm.forEach { (k, v) -> out += "$k$v" }
        for (e in mm) out += e.key + e.value
        return out
    }
}

kompoz! {
    // ---- (stage 16 K4) MutableMap.MutableEntry: setValue writes through to the map ----

    fun takesEntry(e: MutableMap.MutableEntry<String, Int>, by: Int): Int = e.setValue(e.value + by)

    fun readsEntry(e: Map.Entry<String, Int>): String = e.key + e.value

    fun mutableEntries(): String {
        val m = mutableMapOf("a" to 1, "b" to 2)
        for (e in m.entries) e.setValue(e.value * 10)
        for (e in m) {
            if (e.key == "a") e.setValue(e.value + 1)
        }
        val first: MutableMap.MutableEntry<String, Int> = m.entries.first()
        val old = first.setValue(7)
        val was = takesEntry(m.entries.last(), 5)
        m["a"] = 8
        val now = first.value
        val text = "" + first
        var sum = 0
        for ((_, v) in m) sum += v
        val state = mutableStateMapOf("x" to 1)
        for (e in state.entries) e.setValue(e.value + 41)
        return "$m $old $was $now $text $sum ${state["x"]} ${readsEntry(first)} ${first == m.entries.first()}"
    }

    // ---- (stage 20) Java's ArrayList constructors: empty, of a capacity, a copy of a collection ----

    fun arrayLists(names: List<String>): String {
        val empty = ArrayList<String>()
        empty.add("a")
        val typed: ArrayList<Int> = ArrayList()
        typed.add(1)
        val sized = ArrayList<String>(16)
        sized.add("b")
        val copy = ArrayList(names)
        copy.add("c")
        val again = ArrayList(copy)
        again.removeAt(0)
        val ofSet = ArrayList(setOf(3, 4, 3))
        val made = arrayListOf(1, 2)
        made.addAll(ofSet)
        return "$empty $typed $sized $copy $again $ofSet $made ${names.size} ${copy == again}"
    }

    // ---- (stage 20) Java's HashSet, LinkedHashSet, HashMap and LinkedHashMap constructors ----

    fun hashCollections(names: List<String>, ages: Map<String, Int>): String {
        val empty = HashSet<String>()
        empty.add("a")
        val typed: LinkedHashSet<Int> = LinkedHashSet()
        typed.add(1)
        val loaded = LinkedHashSet<String>(8, 0.5f)
        loaded.add("l")
        val copy = HashSet(names)
        copy.add("z")
        val linked = LinkedHashSet(copy)
        val map = HashMap<String, Int>()
        map["x"] = 1
        val sizedMap: LinkedHashMap<String, Int> = LinkedHashMap(4)
        sizedMap["y"] = 2
        val loadedMap = HashMap<String, Int>(16, 0.75f)
        val mapCopy = HashMap(ages)
        mapCopy["c"] = 3
        val linkedCopy = LinkedHashMap(mapCopy)
        linkedCopy.remove("a")
        return "$empty $typed $loaded $copy $linked $map $sizedMap ${loadedMap.size} $mapCopy $linkedCopy ${ages.size}"
    }

    fun badLoadFactor(): String =
        try {
            HashMap<String, Int>(4, 0f).size.toString()
        } catch (e: IllegalArgumentException) {
            "IllegalArgumentException: ${e.message}"
        }

    fun negativeCapacity(): String =
        try {
            ArrayList<Int>(-1).size.toString()
        } catch (e: IllegalArgumentException) {
            "IllegalArgumentException: ${e.message}"
        }

    // ---- an access-ordered LinkedHashMap, and the LRU cache of a subclass's removeEldestEntry ----

    fun lruMaps(): String {
        val recent = LinkedHashMap<String, Int>(16, 0.75f, true)
        recent["a"] = 1
        recent["b"] = 2
        recent["a"]
        recent.containsKey("b")
        val cache = object : LinkedHashMap<String, Int>(16, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Int>?): Boolean = size > 2
        }
        cache["x"] = 1
        cache["y"] = 2
        cache["x"]
        cache["z"] = 3
        val bounded: MutableMap<String, Int> = object : LinkedHashMap<String, Int>(4) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Int>?): Boolean {
                return size > 1 && eldest?.key == "drop"
            }
        }
        bounded["drop"] = 0
        bounded["keep"] = 1
        bounded["more"] = 2
        return "$recent $cache $bounded"
    }

    class LruCache(private val max: Int) : LinkedHashMap<String, Int>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Int>?): Boolean = size > max
    }

    fun lruClass(): String {
        val cache: MutableMap<String, Int> = LruCache(2)
        cache["a"] = 1
        cache["b"] = 2
        cache["a"]
        cache["c"] = 3
        cache.getOrPut("a") { 0 }
        cache["d"] = 4
        return "$cache"
    }
}

fn mutable_maps_views_are_live() {
    assert_eq!(map_views(), "[b, c] [2, 3] 2 true false {b=2, c=3} b=2;c=3;");
}

fn read_only_collections_are_the_callers() {
    assert_eq!(
        views(),
        "[1, 2, 3] true true false [1, 2, 3] | [a, b] {a=1, b=2} | 2 2 true 1 [a, b] [1, 2] | 1 1 false null [x] [9]"
    );
    assert_eq!(top_level(), "[1, 2] 2");
    // (a Rust caller gives a `Vec`: the view of it)
    assert_eq!(keep(vec![4, 5]).to_vec(), vec![4, 5]);
}

fn extensions_kinds_and_mutable_collections() {
    assert_eq!(extensions(), "3 3 5 p+q");
    let list: std::rc::Rc<dyn kompoz::runtime::kt::KtObject> =
        std::rc::Rc::new(kompoz::runtime::kt::mutable_list_of([1]));
    let vec: std::rc::Rc<dyn kompoz::runtime::kt::KtObject> = std::rc::Rc::new(vec![1]);
    let map: std::rc::Rc<dyn kompoz::runtime::kt::KtObject> =
        std::rc::Rc::new(kompoz::runtime::kt::mutable_map_of([kompoz::runtime::kt::to(1, 2)]));
    assert_eq!(kinds(list), "true true false false false");
    assert_eq!(kinds(vec), "false true false false false");
    assert_eq!(kinds(map), "false false false true true");
    let c = kompoz::runtime::kt::mutable_list_of([1, 2]);
    assert_eq!(count(c.clone(), kompoz::runtime::kt::mutable_list_of([3, 4]), vec![1]), 3 + 1 + 7);
    assert_eq!(c.to_vec(), vec![1, 2, 10]);
}

fn mutable_entries_write_through() {
    assert_eq!(mutable_entries(), "{a=8, b=25} 11 20 8 a=8 33 42 a8 true");
}

fn array_list_constructors() {
    // (a copy: changing it leaves the list it was made of as it was)
    let names = kompoz::runtime::kt::mutable_list_of(["x".to_string(), "y".to_string()]);
    assert_eq!(array_lists(names.clone()), "[a] [1] [b] [x, y, c] [y, c] [3, 4] [1, 2, 3, 4] 2 false");
    assert_eq!(names.to_vec(), vec!["x".to_string(), "y".to_string()]);
    assert_eq!(negative_capacity(), "IllegalArgumentException: Illegal Capacity: -1");
}

fn hash_collection_constructors() {
    let names = kompoz::runtime::kt::mutable_list_of(["x".to_string(), "y".to_string(), "x".to_string()]);
    let ages = kompoz::runtime::kt::mutable_map_of([("a".to_string(), 1), ("b".to_string(), 2)]);
    assert_eq!(
        hash_collections(names.clone(), ages.clone()),
        "[a] [1] [l] [x, y, z] [x, y, z] {x=1} {y=2} 0 {a=1, b=2, c=3} {b=2, c=3} 2"
    );
    // (copies: the originals as they were)
    assert_eq!(names.size(), 3);
    assert_eq!(ages.size(), 2);
    assert_eq!(bad_load_factor(), "IllegalArgumentException: Illegal load factor: 0.0");
}

fn access_ordered_linked_hash_maps() {
    assert_eq!(lru_maps(), "{b=2, a=1} {x=1, z=3} {keep=1, more=2}");
    assert_eq!(lru_class(), "{a=1, d=4}");
}

fn map_entries_by_kotlins_names() {
    assert_eq!(entries(), "x1y2xy3x1y2z3z3");
}

fn main() {
    common::run(&[
        ("mutable_maps_views_are_live", mutable_maps_views_are_live),
        ("read_only_collections_are_the_callers", read_only_collections_are_the_callers),
        ("extensions_kinds_and_mutable_collections", extensions_kinds_and_mutable_collections),
        ("map_entries_by_kotlins_names", map_entries_by_kotlins_names),
        ("mutable_entries_write_through", mutable_entries_write_through),
        ("array_list_constructors", array_list_constructors),
        ("hash_collection_constructors", hash_collection_constructors),
        ("access_ordered_linked_hash_maps", access_ordered_linked_hash_maps),
    ]);
}
