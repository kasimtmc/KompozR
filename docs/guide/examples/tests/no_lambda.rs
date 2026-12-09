//! (stage 18) The guide's Rust examples in Kotlin's lambda forms (the `#[kompozable]` body's sugar): no `||`, no
//! `move`, `content = { … }`, `on_click = count += 1`, `remember(mutable_state_of(0))`, and state variables (`let mut
//! count = remember(…)`: Kotlin's `var count by remember { … }`). The same checks as the guide's own forms pass.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

mod counter {
    use kompoz::prelude::*;

    #[kompozable]
    pub fn Counter() {
        let mut count = remember(mutable_state_of(0));
        Row(content = {
            Text(format!("Count: {count}"));
            Button(on_click = count += 1, content = { Text("Add") });
        });
    }

    // The handle kept (`let`, no `mut`): the braces alone.
    #[kompozable]
    pub fn CounterHandle() {
        let count = remember(mutable_state_of(0));
        Row(content = {
            Text(format!("Count: {}", count.get()));
            Button(on_click = { count.set(count.get() + 1) }, content = { Text("Add") });
        });
    }
}

mod effects {
    use kompoz::prelude::*;

    #[kompozable]
    pub fn Stopwatch() {
        let mut running = remember(mutable_state_of(false));
        let mut seconds = remember(mutable_state_of(0));
        LaunchedEffect(running, {
            while running {
                delay(1000).await;
                seconds += 1;
            }
        });
        let mut minutes = remember(derived_state_of(seconds / 60));
        Column(
            content = {
                Text(format!("{minutes} min {} s", seconds % 60));
                Button(on_click = running = !running, content = { Text(if running { "Stop" } else { "Start" }) });
            },
        );
    }
}

mod hoisting {
    use kompoz::prelude::*;

    #[kompozable]
    pub fn Stepper(value: i32, on_value_change: impl Fn(i32) + Clone + 'static) {
        Row(content = {
            Button(on_click = { on_value_change(value - 1) }, content = { Text("-") });
            Text(format!("{value}"));
            Button(on_click = { on_value_change(value + 1) }, content = { Text("+") });
        });
    }

    #[kompozable]
    pub fn Order() {
        let mut cups = remember_saveable(mutable_state_of(1));
        Column(
            content = {
                Stepper(value = cups, on_value_change = { cups = it.max(0) });
                Text(if cups == 0 { "No coffee".to_string() } else { format!("{cups} cups") });
            },
        );
    }
}

mod app {
    use kompoz::prelude::*;

    #[kompozable]
    pub fn App() {
        let mut count = remember(mutable_state_of(0));
        MaterialTheme(
            content = {
                Surface(
                    modifier = Modifier.fill_max_size(),
                    content = {
                        Column(
                            modifier = Modifier.fill_max_size().padding(24.dp()),
                            vertical_arrangement = Arrangement::spaced_by_aligned(16.dp(), Alignment::CenterVertically),
                            horizontal_alignment = Alignment::CenterHorizontally,
                            content = {
                                Text("Hello, KompozR!", style = MaterialTheme::typography().headline_medium);
                                Text(format!("Clicked {count} times"));
                                Button(on_click = count += 1, content = { Text("Click me") });
                            },
                        );
                    },
                );
            },
        );
    }
}

mod field {
    use kompoz::prelude::*;
    use std::rc::Rc;

    #[kompozable]
    pub fn NameField() {
        let mut name = remember(mutable_state_of(String::new()));
        Column(
            content = {
                StringOutlinedTextField(
                    name,
                    { name = it.chars().take(20).collect() },
                    label = Some(Rc::new(kompozable_lambda!(|| Text("Name")))),
                    single_line = true,
                );
                Text(format!("{} / 20", name.chars().count()));
                if !name.trim().is_empty() {
                    Text(format!("Hello, {name}"));
                }
            },
        );
    }
}

fn counter(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Count: 0").assert_exists();
    rule.on_node_with_text("Add").perform_click();
    rule.on_node_with_text("Add").perform_click();
    rule.on_node_with_text("Count: 2").assert_exists();
}

fn hoisting(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("1 cups").assert_exists();
    rule.on_node_with_text("+").perform_click();
    rule.on_node_with_text("2 cups").assert_exists();
    for _ in 0..3 {
        rule.on_node_with_text("-").perform_click();
    }
    rule.on_node_with_text("No coffee").assert_exists();
    rule.on_node_with_text("0").assert_exists();
}

fn stopwatch(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("0 min 0 s").assert_exists();
    rule.on_node_with_text("Start").perform_click();
    rule.main_clock().advance_time_by(61_500);
    rule.on_node_with_text("1 min 1 s").assert_exists();
    rule.on_node_with_text("Stop").perform_click();
    rule.main_clock().advance_time_by(5_000);
    rule.on_node_with_text("1 min 1 s").assert_exists();
}

fn app() {
    let rule = KompozTestRule::new(app::App);
    rule.on_node_with_text("Hello, KompozR!").assert_exists();
    rule.on_node_with_text("Clicked 0 times").assert_exists();
    rule.on_node_with_text("Click me").perform_click();
    rule.on_node_with_text("Clicked 1 times").assert_exists();
}

fn field() {
    let rule = KompozTestRule::new(field::NameField);
    rule.on_node_with_text("0 / 20").assert_exists();
    rule.on_node_with_text("Name").perform_text_input("Grace");
    rule.on_node_with_text("5 / 20").assert_exists();
    rule.on_node_with_text("Hello, Grace").assert_exists();
    rule.on_node_with_text("Grace").perform_text_input(" Brewster Murray Hopper");
    rule.on_node_with_text("20 / 20").assert_exists();
}

fn counter_variable() {
    counter(counter::Counter);
}
fn counter_handle() {
    counter(counter::CounterHandle);
}
fn hoisting_it() {
    hoisting(hoisting::Order);
}
fn effects_variables() {
    stopwatch(effects::Stopwatch);
}

guide_examples::checks!(counter_variable, counter_handle, hoisting_it, effects_variables, app, field);
