package guide.material

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.sp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.text.FontFamily
import dev.kompozr.ui.isSystemInDarkTheme

private val Light = lightColorScheme(primary = Color(0xFF00629D), secondary = Color(0xFF50606F))
private val Dark = darkColorScheme(primary = Color(0xFF9BCBFF), secondary = Color(0xFFB8C8DA))

// The app's theme: its colors (light or dark as the system is), its type.
@Kompozable
fun AppTheme(content: @Kompozable () -> Unit) {
    val base = Typography()
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) Dark else Light,
        typography = base.copy(titleLarge = base.titleLarge.copy(fontFamily = FontFamily.Serif, fontSize = 24.sp)),
        content = content,
    )
}

@Kompozable
fun ThemedButton() {
    AppTheme {
        // Components take their colors from the theme; read it with MaterialTheme.colorScheme.
        Column {
            Text("Welcome", style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.primary)
            Button(onClick = {}) { Text("Continue") }
        }
    }
}
