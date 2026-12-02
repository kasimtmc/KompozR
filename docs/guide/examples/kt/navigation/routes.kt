package guide.navigation

import kotlinx.serialization.Serializable
import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.navigation.NavHost
import plyg.kompozr.navigation.kompozable
import plyg.kompozr.navigation.rememberNavController
import plyg.kompozr.navigation.toRoute
import plyg.kompozr.runtime.*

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
