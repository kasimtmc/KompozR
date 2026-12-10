use kompoz::prelude::*;

// Typed routes: a destination is a type deriving Route, its arguments its fields.
#[derive(Route, Clone, PartialEq, Debug)]
pub struct Home;

#[derive(Route, Clone, PartialEq, Debug)]
pub struct Profile {
    pub id: i32,
}

#[kompozable]
pub fn AppNavigation() {
    let nav = remember_nav_controller();
    // (NavHost_of: the NavHost whose start destination is a typed route; NavHost takes a route's text)
    NavHost_of(
        nav.clone(),
        Home,
        builder = |graph: &mut NavGraphBuilder| {
            // (a destination's closure, given to a plain method, is Rust's own: `move`, its own handle)
            let to_profile = nav.clone();
            graph.kompozable_of::<Home>(move |_, _| {
                Button(on_click = { to_profile.navigate(Profile { id: 7 }) }, content = { Text("Open profile 7") });
            });
            let back = nav.clone();
            graph.kompozable_of::<Profile>(move |_, entry: NavBackStackEntry| {
                let profile = entry.to_route::<Profile>();
                Column(
                    content = {
                        Text(format!("Profile {}", profile.id));
                        Button(
                            on_click = {
                                back.pop_back_stack();
                            },
                            content = { Text("Back") },
                        );
                    },
                );
            });
        },
    );
}
