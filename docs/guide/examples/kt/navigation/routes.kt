package guide.navigation

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.toRoute
import kotlinx.serialization.Serializable

// Typed routes: a destination is a class, its arguments its properties.
@Serializable
object Home

@Serializable
data class Profile(val id: Int)

@Composable
fun AppNavigation() {
    val nav = rememberNavController()
    NavHost(navController = nav, startDestination = Home) {
        composable<Home> {
            Button(onClick = { nav.navigate(Profile(id = 7)) }) { Text("Open profile 7") }
        }
        composable<Profile> { entry ->
            val profile = entry.toRoute<Profile>()
            Column {
                Text("Profile ${profile.id}")
                Button(onClick = { nav.popBackStack() }) { Text("Back") }
            }
        }
    }
}
