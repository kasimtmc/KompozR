package guide.navigation

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

// The screen's state lives in a ViewModel: it outlives recompositions and the screen's configuration changes.
class CartViewModel : ViewModel() {
    private val _items = MutableStateFlow(listOf<String>())
    val items: StateFlow<List<String>> = _items.asStateFlow()

    fun add(item: String) {
        _items.update { it + item }
    }
}

@Composable
fun CartScreen(vm: CartViewModel = viewModel()) {
    val items by vm.items.collectAsStateWithLifecycle()
    Column {
        Text("${items.size} in the cart")
        Button(onClick = { vm.add("Apple") }) { Text("Add an apple") }
    }
}
