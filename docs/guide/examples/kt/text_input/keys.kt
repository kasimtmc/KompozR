package guide.text

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// A game's or a terminal's keys, no text field: the focused element gets each key event, with the character the
// key types (0 for none: arrows, Shift, a dead key).
@Kompozable
fun KeyPad() {
    var typed by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    Box(
        modifier = Modifier
            .size(240.dp, 80.dp)
            .focusRequester(focus)
            .onKeyEvent { e ->
                when {
                    e.type != KeyEventType.KeyDown -> false
                    e.key == Key.Backspace -> {
                        typed = typed.dropLast(1)
                        true
                    }
                    e.utf16CodePoint > 0 && !e.isCtrlPressed -> {
                        typed += e.utf16CodePoint.toChar()
                        true
                    }
                    else -> false
                }
            }
            .focusable(),
    ) {
        Text("Typed: $typed")
    }
    // Key events go to the focused element: this one asks for the focus.
    LaunchedEffect(Unit) { focus.requestFocus() }
}
