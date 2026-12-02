package guide.platform

import androidx.compose.foundation.draganddrop.dragAndDropSource
import androidx.compose.foundation.draganddrop.dragAndDropTarget
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draganddrop.*
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.unit.dp

// Fruits dragged into a basket: each fruit a source carrying its name as text, the basket a target taking text —
// from the fruits, or dropped from another app.
@Composable
fun FruitBasket() {
    var basket by remember { mutableStateOf(listOf<String>()) }
    val target = remember {
        object : DragAndDropTarget {
            override fun onDrop(event: DragAndDropEvent): Boolean {
                val data = event.dragData()
                if (data !is DragData.Text) return false
                basket = basket + data.readText()
                return true
            }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (fruit in listOf("Apple", "Pear")) {
                Text(fruit, Modifier.dragAndDropSource { _ ->
                    DragAndDropTransferData(clipEntry = ClipEntry.withPlainText(fruit))
                }.padding(8.dp))
            }
        }
        Box(
            Modifier.fillMaxWidth().height(120.dp)
                .dragAndDropTarget(shouldStartDragAndDrop = { it.hasMimeType("text/plain") }, target = target),
        ) {
            Text("Basket: ${basket.joinToString()}")
        }
    }
}
