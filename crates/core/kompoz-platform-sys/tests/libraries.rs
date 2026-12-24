//! The libraries' registry as a program links it: a library of another crate (the fixture's) and one of this test's
//! own, gathered by the linker; the explicit ones added; the order their hooks run in; every entry point reached
//! more than once (each hook once per phase); a library added after its phases ran. One process, in sequence
//! (`harness = false`: the registry is the process's).

use kompoz_platform_sys::library::{self, Library, PlatformKind, Start, Stop};
use kompoz_platform_sys_fixture::{self as fixture, record, take_calls};

/// This test's own linked library: ranked before the others.
const OWN: &str = "kompoz-platform-sys-test";

fn own_register() {
    record(format!("{OWN}: register"));
}

fn own_start(start: &Start) {
    record(format!("{OWN}: start {:?}", start.platform));
}

fn own_stop(stop: &Stop) {
    record(format!("{OWN}: stop {:?}", stop.platform));
}

kompoz_platform_sys::library!(
    Library::new(OWN).rank(-1).on_register(own_register).on_start(own_start).on_stop(own_stop)
);

fn added_start(start: &Start) {
    record(format!("added: start {:?}", start.platform));
}

fn late_register() {
    record("late: register".to_string());
}

fn late_start(start: &Start) {
    record(format!("late: start {:?}", start.platform));
}

fn names(libraries: &[Library]) -> Vec<&'static str> {
    libraries.iter().map(Library::name).collect()
}

fn libraries_are_linked_ordered_and_run_once() {
    let (start, stop, slots) = library::linked_layout();
    println!("the libraries' section: {start:#x}..{stop:#x}, {slots} slots");

    // Both crates' libraries are linked (the linker's order is its own: compared sorted).
    let mut linked = names(&library::linked());
    linked.sort();
    assert_eq!(linked, [fixture::NAME, OWN], "the linked libraries");

    // Ordered by rank, then name; an explicit one (rank 0, "added" < the fixture's name) among them; its name once.
    library::add(Library::new("added").on_start(added_start));
    library::add(Library::new("added"));
    library::add(Library::new(fixture::NAME));
    assert_eq!(names(&library::libraries()), [OWN, "added", fixture::NAME], "the libraries in order");

    // The register phase from two entry points (App::run, then Android's runtime, say): each hook once.
    library::register_libraries();
    library::register_libraries();
    assert_eq!(
        take_calls(),
        [format!("{OWN}: register"), format!("{}: register", fixture::NAME)],
        "the register hooks, once"
    );

    // The platform starts, from two entry points: every start hook once, in order (register not again).
    library::start_libraries(Start::new(PlatformKind::Headless));
    library::start_libraries(Start::new(PlatformKind::Headless));
    assert_eq!(
        take_calls(),
        [
            format!("{OWN}: start Headless"),
            "added: start Headless".to_string(),
            format!("{}: start Headless", fixture::NAME),
        ],
        "the start hooks, once"
    );

    // One added after its phases ran: its register and start hooks at once.
    library::add(Library::new("late").on_register(late_register).on_start(late_start));
    assert_eq!(take_calls(), ["late: register", "late: start Headless"], "a library added late");

    // The platform stops: the stop hooks, in the reverse order (those without one skipped); a second stop nothing.
    library::stop_libraries(PlatformKind::Headless);
    library::stop_libraries(PlatformKind::Headless);
    assert_eq!(
        take_calls(),
        [format!("{}: stop Headless", fixture::NAME), format!("{OWN}: stop Headless")],
        "the stop hooks, once"
    );

    // Started again (a second platform in the process): the start hooks again, the late one among them; register
    // not again.
    library::start_libraries(Start::new(PlatformKind::Wayland));
    assert_eq!(
        take_calls(),
        [
            format!("{OWN}: start Wayland"),
            "added: start Wayland".to_string(),
            format!("{}: start Wayland", fixture::NAME),
            "late: start Wayland".to_string(),
        ],
        "the start hooks of a second start"
    );
    library::stop_libraries(PlatformKind::Wayland);
    take_calls();

    println!("libraries: passed");
}

fn main() {
    kompoz_test_runner::run(&[(
        "libraries_are_linked_ordered_and_run_once",
        libraries_are_linked_ordered_and_run_once,
    )]);
}
