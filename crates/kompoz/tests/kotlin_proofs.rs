//! (stage 18) What the open-items audit couldn't decide from the notes, settled by running it as Kotlin runs it.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

// ---- a value's `::class` and Kotlin's names of classes -------------------------------------------------------------

mod class_names {
    use kompoz::prelude::*;
    kompoz! {
        class Box

        fun names(): String {
            val shape: Shape = RoundedCornerShape(4.dp)
            val any: Any = Box()
            val n: Any = 1
            val s: Any = "a"
            val f: Any = 1.5f
            return "${shape::class.simpleName} ${shape::class.qualifiedName} ${any::class.simpleName} " +
                "${any::class.qualifiedName} ${n::class.simpleName} ${n::class.qualifiedName} ${s::class.simpleName} " +
                "${s::class.qualifiedName} ${f::class.simpleName} ${Int::class.qualifiedName} ${String::class.simpleName}"
        }

        fun others(): String {
            val d: Any = 2.seconds
            val p: Any = PaddingValues(1.dp)
            return "${d::class.simpleName} ${d::class.qualifiedName} ${p::class.qualifiedName} " +
                "${Shape::class.qualifiedName} ${Modifier.Node::class.qualifiedName}"
        }
    }
}

fn class_names_are_kotlin_s() {
    assert_eq!(
        class_names::names(),
        "RoundedCornerShape plyg.kompozr.graphics.RoundedCornerShape Box Box Int kotlin.Int String kotlin.String \
         Float kotlin.Int String"
    );
    // (Kotlin's own, the JVM's, the API's in its package, one Kotlin names otherwise by its name there)
    assert_eq!(
        class_names::others(),
        "Duration kotlin.time.Duration plyg.kompozr.foundation.PaddingValues plyg.kompozr.graphics.Shape \
         plyg.kompozr.ui.Modifier.Node"
    );
}

// ---- `super@Outer.f()` -----------------------------------------------------------------------------------------------

mod labelled_super {
    use kompoz::prelude::*;
    kompoz! {
        open class Base {
            open fun name(): String = "base"
        }

        open class Other {
            open fun name(): String = "other"
        }

        class Shelf : Base() {
            override fun name(): String = "shelf"
            inner class Slot : Other() {
                override fun name(): String = "slot"
                fun all(): String = super@Shelf.name() + " " + super.name() + " " + super@Slot.name() + " " +
                    this@Shelf.name() + " " + name()
            }
        }

        fun slotAll(): String = Shelf().Slot().all()
    }
}

fn labelled_super_calls_the_outer_s_base() {
    assert_eq!(labelled_super::slot_all(), "base other other shelf slot");
}

// ---- lambdas given by name to a builder call -------------------------------------------------------------------------

mod by_name {
    use kompoz::prelude::*;
    kompoz! {
        @Kompozable
        fun Twice(before: () -> Unit, label: String = "", after: () -> Unit = {}) {
            before()
            before()
            after()
            Text(label)
        }

        @Kompozable
        fun Counted(seen: (Int) -> Unit) {
            var count = 0
            Twice(before = { count += 1 }, after = { count += 10 })
            Twice(label = "x", before = { count += 100 })
            seen(count)
        }
    }
}

fn lambdas_by_name_share_the_function_s_vars() {
    let seen = std::rc::Rc::new(std::cell::Cell::new(0));
    let s = seen.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = s.clone();
        by_name::Counted(move |n| s.set(n))
    }));
    rule.wait_for_idle();
    assert_eq!(seen.get(), 212);
}

// ---- smart casts inside a safe call's own arguments ------------------------------------------------------------------

mod safe_call_cast {
    use kompoz::prelude::*;
    kompoz! {
        class Image(val n: Int) {
            fun gainmap(): Int = n * 2
            fun encodeJpeg(quality: Int): String = "jpeg$quality"
        }

        fun f(x: Int): Int = x + 1

        fun encoded(image: Image?): String? = image?.encodeJpeg(f(image.gainmap()))
    }
}

fn a_safe_call_s_arguments_see_its_receiver_cast() {
    assert_eq!(safe_call_cast::encoded(Some(safe_call_cast::Image(3))).as_deref(), Some("jpeg7"));
    assert_eq!(safe_call_cast::encoded(None), None);
}

// ---- a DrawScope's `density` -----------------------------------------------------------------------------------------

mod draw_density {
    use kompoz::prelude::*;
    kompoz! {
        @Kompozable
        fun Dense(seen: (Float, Float, Float) -> Unit) {
            Canvas(Modifier.size(10.dp)) {
                val d: Float = density
                seen(d, density * 2f, 1.dp.toPx() + fontScale)
            }
        }
    }
}

fn a_draw_scope_s_density_is_a_float() {
    let seen = std::rc::Rc::new(std::cell::Cell::new((0.0, 0.0, 0.0)));
    let s = seen.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = s.clone();
        draw_density::Dense(move |a, b, c| s.set((a, b, c)))
    }));
    rule.draw();
    let (a, b, c) = seen.get();
    assert_eq!((a, b, c), (1.0, 2.0, 2.0));
}

fn main() {
    common::run(&[
        ("class_names_are_kotlin_s", class_names_are_kotlin_s),
        ("labelled_super_calls_the_outer_s_base", labelled_super_calls_the_outer_s_base),
        ("lambdas_by_name_share_the_function_s_vars", lambdas_by_name_share_the_function_s_vars),
        ("a_safe_call_s_arguments_see_its_receiver_cast", a_safe_call_s_arguments_see_its_receiver_cast),
        ("a_draw_scope_s_density_is_a_float", a_draw_scope_s_density_is_a_float),
    ]);
}
