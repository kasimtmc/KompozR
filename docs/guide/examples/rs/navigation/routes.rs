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
        builder = move |graph: &mut NavGraphBuilder| {
            let to_profile = nav.clone();
            graph.kompozable_of::<Home>(move |_, _| {
                let nav = to_profile.clone();
                Button(on_click = move || nav.navigate(Profile { id: 7 }), content = || Text("Open profile 7"));
            });
            let back = nav.clone();
            graph.kompozable_of::<Profile>(move |_, entry: NavBackStackEntry| {
                let profile = entry.to_route::<Profile>();
                let nav = back.clone();
                Column(
                    content = move || {
                        Text(format!("Profile {}", profile.id));
                        let nav = nav.clone();
                        Button(
                            on_click = move || {
                                nav.pop_back_stack();
                            },
                            content = || Text("Back"),
                        );
                    },
                );
            });
        },
    );
}
