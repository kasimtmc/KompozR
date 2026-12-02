package guide.navigation

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import plyg.kompozr.foundation.*
import plyg.kompozr.lifecycle.ViewModel
import plyg.kompozr.lifecycle.collectAsStateWithLifecycle
import plyg.kompozr.lifecycle.viewModel
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*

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
