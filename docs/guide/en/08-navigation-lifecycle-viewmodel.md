# 8. Navigation, lifecycle and ViewModel

## Navigation

`kompoz-navigation` (the `navigation` feature) is Navigation 2.10's Compose side: `NavHost`, `NavController`, typed routes, arguments, deep links, nested graphs, transitions with the predictive back gesture. A route is a class (Kotlin's `@Serializable`; in Rust, a type deriving `Route`), its arguments its properties.

<!-- example: kr/navigation/routes.kr -->
```kotlin
package guide.navigation

import kotlinx.serialization.Serializable
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.navigation.NavHost
import dev.kompozr.navigation.kompozable
import dev.kompozr.navigation.rememberNavController
import dev.kompozr.navigation.toRoute
import dev.kompozr.runtime.*

// Typed routes: a destination is a class, its arguments its properties.
@Serializable
object Home

@Serializable
data class Profile(val id: Int)

@Kompozable
fun AppNavigation() {
    val nav = rememberNavController()
    NavHost(navController = nav, startDestination = Home) {
        kompozable<Home> {
            Button(onClick = { nav.navigate(Profile(id = 7)) }) { Text("Open profile 7") }
        }
        kompozable<Profile> { entry ->
            val profile = entry.toRoute<Profile>()
            Column {
                Text("Profile ${profile.id}")
                Button(onClick = { nav.popBackStack() }) { Text("Back") }
            }
        }
    }
}
```

<!-- example: rs/navigation/routes.rs -->
```rust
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
```

In Rust a `NavHost` whose start is a typed route is `NavHost_of`, and Kotlin's `composable<T> { }` is `graph.kompozable_of::<T>(…)`. Routes made of text (`"profile/{id}"`) are there too, as in Compose.

A destination's deep links (`deepLinks = listOf(navDeepLink<Profile>(basePath = "kompoz://profile"))`) open it when the app is started with one: the program's argument on the desktop (`my-app kompoz://profile/7`), the page's fragment on the web (`…/#kompoz://profile/7`), an intent's data on Android (its activity's intent filter for the scheme). `nav.deepLinkTo(Profile(7))` (Rust: `deep_link_to`) builds that link from a route, its arguments filled in, and `androidIntentUri(link, applicationId)` and `webAddress(page, link)` write it as Android's intent (for a notification's `PendingIntent`) and the web's address. `navigateUp()` goes up as Compose's does on Android: with one destination on the stack (the app opened at it, or the stack popped to it), to the start of its nearest graph that doesn't start with it.

Navigation 3 (`kompoz-navigation3`, the `navigation3` feature: navigation3 1.2 and lifecycle-viewmodel-navigation3) is there as well: a back stack you own (`rememberNavBackStack`), `NavDisplay`, `entryProvider`, scenes and their strategies (a single pane and dialogs come with it; an app writes its own `SceneStrategy`, a list-detail or a bottom sheet one, as in Compose). Entry decorators keep each entry's state while it is on the back stack: `rememberSaveableStateHolderNavEntryDecorator()` its `rememberSaveable` state, `rememberViewModelStoreNavEntryDecorator()` its view models, and `rememberRetainedValuesStoreNavEntryDecorator()` what it `retain`s (the decorator of Navigation 3's retain recipe, come with KompozR: a player or a cache lives on, the same object, while another entry is above it, and is retired once its entry is popped). Back and forward events, with the predictive back gesture, go through `kompoz-navigationevent`'s dispatcher: its `NavigationBackHandler`, and activity-compose's `BackHandler` and `PredictiveBackHandler` (in `kompoz-ui`).

## ViewModel and lifecycle

A `ViewModel` holds a screen's state outside the composition: it outlives recompositions and configuration changes, and its `SavedStateHandle` survives the process being ended. `viewModel()` gives the one of the current owner (a navigation entry, or the app), made the first time.

<!-- example: kr/navigation/viewmodel.kr -->
```kotlin
package guide.navigation

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import dev.kompozr.foundation.*
import dev.kompozr.lifecycle.ViewModel
import dev.kompozr.lifecycle.collectAsStateWithLifecycle
import dev.kompozr.lifecycle.viewModel
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

// The screen's state lives in a ViewModel: it outlives recompositions and the screen's configuration changes.
class CartViewModel : ViewModel() {
    private val _items = MutableStateFlow(listOf<String>())
    val items: StateFlow<List<String>> = _items.asStateFlow()

    fun add(item: String) {
        _items.update { it + item }
    }
}

@Kompozable
fun CartScreen(vm: CartViewModel = viewModel()) {
    val items by vm.items.collectAsStateWithLifecycle()
    Column {
        Text("${items.size} in the cart")
        Button(onClick = { vm.add("Apple") }) { Text("Add an apple") }
    }
}
```

A Rust ViewModel is a type implementing `ViewModel`: it holds a `ViewModelImpl` and says how the default factory makes it (`new_instance`; a constructor taking a `SavedStateHandle` gets one from `extras.create_saved_state_handle()`).

<!-- example: rs/navigation/viewmodel.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

// The screen's state lives in a ViewModel: it outlives recompositions and the screen's configuration changes.
pub struct CartViewModel {
    base: ViewModelImpl,
    items: MutableStateFlow<Vec<String>>,
}

impl CartViewModel {
    pub fn items(&self) -> StateFlow<Vec<String>> {
        self.items.as_state_flow()
    }

    pub fn add(&self, item: &str) {
        self.items.update(|items| {
            let mut items = items.clone();
            items.push(item.to_string());
            items
        });
    }
}

impl ViewModel for CartViewModel {
    fn view_model_impl(&self) -> &ViewModelImpl {
        &self.base
    }
    // (how the default factory makes one: Kotlin's constructor taking nothing)
    fn new_instance(_extras: &CreationExtras) -> Option<Self> {
        Some(CartViewModel { base: ViewModelImpl::new(), items: MutableStateFlow::new(Vec::new()) })
    }
}

#[kompozable]
pub fn CartScreen() {
    let vm: Rc<CartViewModel> = view_model();
    let items = vm.items().collect_as_state_with_lifecycle();
    Column(
        content = {
            Text(format!("{} in the cart", items.get().len()));
            Button(on_click = { vm.add("Apple") }, content = { Text("Add an apple") });
        },
    );
}
```

The lifecycle is Compose's: `LocalLifecycleOwner`, `LifecycleEventEffect`, `LifecycleResumeEffect`, `LifecycleStartEffect`, `collectAsStateWithLifecycle`, `currentStateAsState`. Each platform moves it: a window minimized or hidden stops the app, Android's activity drives it, a page's visibility on the web.
