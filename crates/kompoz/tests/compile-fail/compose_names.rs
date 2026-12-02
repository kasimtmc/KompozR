// (stage 16 KN) Compose's names are errors naming KompozR's: an `androidx.*` import, a name imported from the wrong
// package of KompozR's, `@Composable`, an API name that says Compose.

use kompoz::prelude::*;

kompoz! {
    import androidx.compose.material3.Text
    import plyg.kompozr.foundation.Button

    @Composable
    fun Greeting(name: String) {
        Text("Merhaba, $name")
    }

    fun rule() { createComposeRule() }
}

fn main() {}
