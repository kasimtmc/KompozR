# 8. Gezinme, yaşam döngüsü ve ViewModel

## Gezinme

`kompoz-navigation` (`navigation` özelliği), Navigation 2.10'un Compose yüzüdür: `NavHost`, `NavController`, türlü rotalar, bağımsız değişkenler, derin bağlantılar, iç içe grafikler, öngörülü geri hareketiyle geçişler. Rota bir sınıftır (Kotlin'de `@Serializable`; Rust'ta `Route` türeten bir tür), bağımsız değişkenleri de özellikleridir.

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

Rust'ta başlangıcı türlü bir rota olan `NavHost`, `NavHost_of`'tur; Kotlin'in `composable<T> { }`'i `graph.kompozable_of::<T>(…)` olur. Metinden rotalar (`"profile/{id}"`) da Compose'daki gibi vardır.

Bir hedefin derin bağlantıları (`deepLinks = listOf(navDeepLink<Profile>(basePath = "kompoz://profile"))`), uygulama onlardan biriyle başlatıldığında o hedefi açar: masaüstünde programın bağımsız değişkeni (`my-app kompoz://profile/7`), webde sayfanın parça kısmı (`…/#kompoz://profile/7`), Android'de bir niyetin verisi (etkinliğin o şema için niyet süzgeci). `nav.deepLinkTo(Profile(7))` (Rust'ta `deep_link_to`) bu bağlantıyı bir rotadan, bağımsız değişkenleri doldurularak yapar; `androidIntentUri(link, applicationId)` ve `webAddress(page, link)` onu Android'in niyeti (bir bildirimin `PendingIntent`'i için) ve webin adresi olarak yazar. `navigateUp()`, Compose'un Android'de yaptığı gibi yukarı gider: yığında tek hedef varken (uygulama onda açılmış ya da yığın ona kadar boşaltılmışken), onunla başlamayan en yakın grafiğin başına.

Navigation 3 (`kompoz-navigation3`, `navigation3` özelliği: navigation3 1.2 ve lifecycle-viewmodel-navigation3) da vardır: sizin tuttuğunuz bir geri yığını (`rememberNavBackStack`), `NavDisplay`, `entryProvider`, sahneler ve stratejileri (tek bölme ve iletişim pencereleri onunla gelir; liste-ayrıntı ya da alt sayfa gibi bir `SceneStrategy`'yi uygulama, Compose'daki gibi kendisi yazar). Girdi süsleyicileri her girdinin durumunu, girdi geri yığınında durdukça tutar: `rememberSaveableStateHolderNavEntryDecorator()` onun `rememberSaveable` durumunu, `rememberViewModelStoreNavEntryDecorator()` ViewModel'lerini, `rememberRetainedValuesStoreNavEntryDecorator()` ise `retain` ile sakladıklarını (Navigation 3'ün retain tarifindeki süsleyici, KompozR'la birlikte gelir: bir oynatıcı ya da bir önbellek, üstünde başka bir girdi varken aynı nesne olarak yaşamaya devam eder, girdisi yığından çıkarılınca emekliye ayrılır). Öngörülü geri hareketiyle geri ve ileri olayları `kompoz-navigationevent`'in dağıtıcısından geçer: onun `NavigationBackHandler`'ı, activity-compose'un `BackHandler`'ı ve `PredictiveBackHandler`'ı (`kompoz-ui`'de).

## ViewModel ve yaşam döngüsü

`ViewModel` bir ekranın durumunu oluşturmanın dışında tutar: yeniden oluşturmalardan ve yapılandırma değişikliklerinden sağ çıkar, `SavedStateHandle`'ı da sürecin kapatılmasından. `viewModel()`, geçerli sahibin (bir gezinme girdisi ya da uygulama) ViewModel'ini verir, ilk seferde yapar.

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

Rust'ta bir ViewModel, `ViewModel`'i uygulayan bir türdür: bir `ViewModelImpl` tutar ve varsayılan fabrikanın onu nasıl yaptığını söyler (`new_instance`; `SavedStateHandle` alan bir kurucu onu `extras.create_saved_state_handle()`'dan alır).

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

Yaşam döngüsü Compose'unkidir: `LocalLifecycleOwner`, `LifecycleEventEffect`, `LifecycleResumeEffect`, `LifecycleStartEffect`, `collectAsStateWithLifecycle`, `currentStateAsState`. Onu her platform kendisi yürütür: küçültülen ya da gizlenen pencere uygulamayı durdurur, Android'de etkinlik, webde sayfanın görünürlüğü yönetir.
