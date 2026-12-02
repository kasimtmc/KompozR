package guide.resources

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.resources.painterResource
import plyg.kompozr.resources.pluralStringResource
import plyg.kompozr.resources.stringResource
import plyg.kompozr.runtime.*

// Res is made from composeResources/ by compose_resources! in the crate's root.
@Kompozable
fun Inbox(name: String, unread: Int) {
    Column {
        Image(painterResource(Res.drawable.logo), contentDescription = stringResource(Res.string.app_name))
        // Strings in the UI's language, with their arguments; plurals by the language's rules.
        Text(stringResource(Res.string.welcome, name))
        Text(pluralStringResource(Res.plurals.messages, unread, unread))
    }
}
