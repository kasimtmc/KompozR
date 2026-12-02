package guide.platform

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// Fruits dragged into a basket: each fruit a source carrying its name as text, the basket a target taking text —
// from the fruits, or dropped from another app.
@Kompozable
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
