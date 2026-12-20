package guide.text

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.text.EditProcessor
import plyg.kompozr.ui.*

// Typed text with the input method (accents, Chinese, Japanese, the phone's keyboard) and no text field: a text
// input session of its own. The input method sends edit commands (text committed, text still being composed,
// a backspace…); an EditProcessor applies them as a text field would.
@Kompozable
fun Console() {
    var line by remember { mutableStateOf("") }
    val input = LocalTextInputService.current
    DisposableEffect(Unit) {
        val processor = EditProcessor()
        val session = input.startInput(
            TextEditState(),
            ImeOptions(),
            { commands -> line = processor.apply(commands).text },
            { action -> },
        )
        onDispose { session.dispose() }
    }
    Text("> $line")
}
