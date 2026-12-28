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
