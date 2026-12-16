use kompoz::Icons;
use kompoz::prelude::*;
use std::rc::Rc;

// An app's shell that scales smoothly: a bar on a narrow window, a rail on a wider one where the screen fits beside
// it, the change gliding; the window can't be made smaller than the screen needs (its labels on one line, its cards
// whole, the button not over them).
#[kompozable]
pub fn SmoothShell(on_add: impl Fn() + Clone + 'static) {
    let mut tab = remember(mutable_state_of(0));
    SmoothScaling(
        content = {
            // (the items take the same type: the suite's bar items or rail items)
            let kind = smooth_navigation_suite_type();
            NavigationSuiteScaffold(
                navigation_suite_type = kind,
                navigation_items = {
                    let tabs = [
                        ("Inbox", Icons::Filled::Email()),
                        ("Starred", Icons::Filled::Star()),
                        ("Settings", Icons::Filled::Settings()),
                    ];
                    for (i, (label, icon)) in tabs.into_iter().enumerate() {
                        NavigationSuiteItem(
                            selected = tab == i,
                            on_click = {
                                tab = i;
                            },
                            icon = { VectorIcon(icon.clone(), None) },
                            label = Some(Rc::new(move || Text(label)) as Rc<dyn Fn()>),
                            navigation_suite_type = kind,
                        );
                    }
                },
                content = {
                    Scaffold(
                        floating_action_button = {
                            FloatingActionButton(
                                on_click = on_add.clone(),
                                content = { VectorIcon(Icons::Filled::Add(), Some("Add".to_string())) },
                            );
                        },
                        content = |padding: PaddingValues| {
                            Column(
                                modifier = Modifier
                                    .fill_max_size()
                                    .vertical_scroll(&remember_scroll_state())
                                    .padding_values(padding)
                                    .padding(16.dp()),
                                vertical_arrangement = Arrangement::spaced_by(16.dp()),
                                content = {
                                    Text(
                                        "Three messages, one of them starred and two unread",
                                        style = MaterialTheme::typography().title_medium,
                                    );
                                    for n in 1..=3 {
                                        Card(
                                            modifier = Modifier.fill_max_width().height(120.dp()),
                                            content =
                                                { Text(format!("Message {n}"), modifier = Modifier.padding(16.dp())) },
                                        );
                                    }
                                },
                            );
                        },
                    );
                },
            );
        },
    );
}
