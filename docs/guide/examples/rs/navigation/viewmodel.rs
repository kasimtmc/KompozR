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
        content = move || {
            Text(format!("{} in the cart", items.get().len()));
            let vm = vm.clone();
            Button(on_click = move || vm.add("Apple"), content = || Text("Add an apple"));
        },
    );
}
