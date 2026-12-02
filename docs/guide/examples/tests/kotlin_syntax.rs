//! The Kotlin-syntax part: a data class, a sealed interface, an extension function and a composable in Kotlin, and
//! the same written in Rust; both lists filtered the same. (The page's inline `kompoz!` program,
//! examples/kotlin_inline.rs, is built by `cargo test` as the crate's example.)

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/kotlin_syntax/tasks.kt");

    // (the test's side, in Kotlin too: three tasks, a filter by number)
    // (a `when` whose branches are different objects of the interface doesn't translate yet: returns instead)
    kompoz! {
        fun filterOf(which: Int): Filter {
            if (which == 0) return Filter.All
            if (which == 1) return Filter.Pending
            return Filter.Search("GUIDE")
        }

        @Composable
        fun TaskListCheck(which: Int) {
            val tasks = listOf(Task("Write the guide", done = true), Task("Translate it"), Task("Check the examples"))
            TaskList(tasks, filterOf(which))
        }
    }
}

#[path = "../rs/kotlin_syntax/tasks.rs"]
mod tasks;

/// The list under each filter: All, Pending, a search.
fn filters(list: impl Fn(i32) -> KompozTestRule) {
    let all = list(0);
    all.on_node_with_text("3 of 3").assert_exists();
    all.on_node_with_text("✓ Write the guide").assert_exists();
    let open = list(1);
    open.on_node_with_text("2 of 3").assert_exists();
    open.on_node_with_text("✓ Write the guide").assert_does_not_exist();
    let search = list(2);
    search.on_node_with_text("1 of 3").assert_exists();
}

fn tasks_kotlin() {
    filters(|which| KompozTestRule::new(kompozable_lambda!(move || kotlin::TaskListCheck(which))));
}
fn tasks_rust() {
    filters(|which| {
        let tasks = vec![
            tasks::Task { done: true, ..tasks::Task::new("Write the guide") },
            tasks::Task::new("Translate it"),
            tasks::Task::new("Check the examples"),
        ];
        let filter = match which {
            0 => tasks::Filter::All,
            1 => tasks::Filter::Pending,
            _ => tasks::Filter::Search("GUIDE".to_string()),
        };
        KompozTestRule::new(kompozable_lambda!(move || tasks::TaskList(tasks.clone(), filter.clone())))
    });
}

guide_examples::checks!(tasks_kotlin, tasks_rust);
