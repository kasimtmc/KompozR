package guide.navigation

import kotlinx.serialization.Serializable
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.navigation.NavHost
import dev.kompozr.navigation.kompozable
import dev.kompozr.navigation.rememberNavController
import dev.kompozr.navigation.toRoute
import dev.kompozr.runtime.*

// Typed routes: a destination is a class, its arguments its properties.
@Serializable
object Home

@Serializable
data class Profile(val id: Int)

@Kompozable
fun AppNavigation() {
    val nav = rememberNavController()
    NavHost(navController = nav, startDestination = Home) {
        kompozable<Home> {
            Button(onClick = { nav.navigate(Profile(id = 7)) }) { Text("Open profile 7") }
        }
        kompozable<Profile> { entry ->
            val profile = entry.toRoute<Profile>()
            Column {
                Text("Profile ${profile.id}")
                Button(onClick = { nav.popBackStack() }) { Text("Back") }
            }
        }
    }
}
