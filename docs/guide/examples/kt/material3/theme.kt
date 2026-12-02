package guide.material

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.sp

private val Light = lightColorScheme(primary = Color(0xFF00629D), secondary = Color(0xFF50606F))
private val Dark = darkColorScheme(primary = Color(0xFF9BCBFF), secondary = Color(0xFFB8C8DA))

// The app's theme: its colors (light or dark as the system is), its type.
@Composable
fun AppTheme(content: @Composable () -> Unit) {
    val base = Typography()
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) Dark else Light,
        typography = base.copy(titleLarge = base.titleLarge.copy(fontFamily = FontFamily.Serif, fontSize = 24.sp)),
        content = content,
    )
}

@Composable
fun ThemedButton() {
    AppTheme {
        // Components take their colors from the theme; read it with MaterialTheme.colorScheme.
        Column {
            Text("Welcome", style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.primary)
            Button(onClick = {}) { Text("Continue") }
        }
    }
}
