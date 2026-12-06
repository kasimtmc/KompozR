//! (stage 17 K11) A property and a function of one name (kt/k11_twins.kt), as Kotlin allows them: `x.label` reads the
//! property, `x.label()` calls the function — a class's constructor property, body property and `var` beside its
//! functions; an interface's, implemented and used through it; an open class's overridden below it (`super.kind()`),
//! an abstract class's; a data class's (its text, `copy`, `==`); extension properties and functions; an object's and a
//! companion's; an enum class's and its entries' bodies'; generic functions beside properties (`super.f(x)` of one
//! too); references to one of the two, picked by their expected types (`KProperty1`, `KFunction1`, a function type).
//! Rust's code calls the property by its name (`label()`, `set_count(v)`) and the function by an overload's
//! (`label_0()`, `size_int(1)`, `size_t(x)`).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;

kompoz_file!("tests/kt/k11_twins.kt");

fn a_class_s_twins() {
    assert_eq!(badges(), "ab fn ab 33 330 2 4 ab|fn ab|ab|fn ab|33|330|2|3 [ab:fn ab]");
    // (Rust's names: the property's own, the function an overload's)
    let b = Badge("cd", 1);
    assert_eq!(
        (b.label(), b.label_0(), b.count(), b.count_0(), b.size(), b.size_int(3)),
        ("cd".into(), "fn cd".into(), 1, 10, 2, 5)
    );
    b.set_count(4);
    assert_eq!((b.count(), b.count_0()), (4, 40));
}

fn through_an_interface() {
    assert_eq!(names(), "ada|person ada|ADA/person ada, r7|robot r7|beep R7/robot r7");
    let n: std::rc::Rc<dyn Named> = std::rc::Rc::new(Person("x"));
    assert_eq!((n.name(), n.name_0()), ("x".into(), "person x".into()));
}

fn open_and_abstract_classes() {
    assert_eq!(
        shapes(),
        "s|shape:s|s/shape:s, round|circle:round:shape:round|round/circle:round:shape:round, \
         square|shape:square|square/shape:square hit hithithit hit hithit"
    );
}

fn a_data_class_s() {
    assert_eq!(prices(), "3 3 try 4 try TRY try Price(amount=3, currency=try) true");
    let p = Price(7, "eur");
    assert_eq!((p.amount(), p.amount_0(), p.currency_boolean(true)), (7, "7 eur".into(), "EUR".into()));
}

fn extensions_of_one_name() {
    assert_eq!(extensions(), "x first y Tq title fn q");
}

fn objects_and_companions() {
    assert_eq!(objects(), "dark mode dark 5 5 6");
}

fn an_enum_class_s() {
    assert_eq!(levels(), "1/100, 5/500");
    // (entries' bodies: the property and the function each entry overrides, an entry's own pair, an entry's own
    // function beside the class's property)
    assert_eq!(tones(), "soft/fn soft, loud/LOUD 1/100, 30/31, 5/53");
    assert_eq!((Pace::RUN.step(), Pace::RUN.step_0(), Tone::LOUD.tone_0()), (30, 31, "LOUD".into()));
}

fn one_side_of_the_hierarchy() {
    assert_eq!(one_sided(), "Book: Dune Emma Book: Emma 7 admin#7/user#7 7");
    // (the interface's function under its own name, the class's under an overload's: one function)
    let b = Book("Iliad");
    let t: std::rc::Rc<dyn Titled> = std::rc::Rc::new(b.clone());
    assert_eq!((b.title(), b.title_0(), t.title()), ("Iliad".into(), "Book: Iliad".into(), "Book: Iliad".into()));
}

fn a_property_beside_a_base_s_function() {
    assert_eq!(
        middles(),
        "leaf leaf/mid leaf root/leaf leaf/mid leaf root/leaf leaf leaf/mid leaf root/leaf 3 item 3 200 done 200 \
         200done 200"
    );
    // (two traits' methods of one Rust name: Rust's code names the trait, as the Kotlin's translation does)
    let m: std::rc::Rc<dyn MidOpen> = std::rc::Rc::new(Leaf());
    assert_eq!((MidOpen::tag(&*m), RootOpen::tag(&*m)), ("leaf".into(), "leaf/mid leaf root/leaf".into()));
    assert_eq!(Leaf().tag_0(), "leaf/mid leaf root/leaf");
    assert_eq!(signals(), "9 loud 9/signal, signal");
}

fn objects_lambdas_and_nullables() {
    assert_eq!(anonymous(), "anon named anon ANON/named anon clicked go go m fn m null null wfn w330");
}

fn top_level_ones() {
    assert_eq!(top_level(), "hi hi!");
    assert_eq!(greeting_0(), "hi!");
}

fn generic_functions_beside_properties() {
    assert_eq!(generics(), "3 a:3 5 sized 1:5 9 sack sized z:9 2 low shelf q:2 4 true/4 2 ab72");
    // (the property under its name, the generic function under an overload's)
    let c = Crate(3);
    assert_eq!((c.size(), c.size_t("b")), (3, "b:3".into()));
}

fn references_to_one_of_the_two() {
    assert_eq!(references(), "a fn a a! a fn a top fn top a? b");
}

fn main() {
    common::run(&[
        ("a_class_s_twins", a_class_s_twins),
        ("through_an_interface", through_an_interface),
        ("open_and_abstract_classes", open_and_abstract_classes),
        ("a_data_class_s", a_data_class_s),
        ("extensions_of_one_name", extensions_of_one_name),
        ("objects_and_companions", objects_and_companions),
        ("an_enum_class_s", an_enum_class_s),
        ("one_side_of_the_hierarchy", one_side_of_the_hierarchy),
        ("a_property_beside_a_base_s_function", a_property_beside_a_base_s_function),
        ("objects_lambdas_and_nullables", objects_lambdas_and_nullables),
        ("top_level_ones", top_level_ones),
        ("generic_functions_beside_properties", generic_functions_beside_properties),
        ("references_to_one_of_the_two", references_to_one_of_the_two),
    ]);
}
