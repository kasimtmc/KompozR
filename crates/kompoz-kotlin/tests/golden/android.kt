// (stage 15 closing) Android's APIs as Compose's samples use them: LocalConfiguration and LocalContext (an
// android.content.res.Configuration, `createConfigurationContext`), android.os's Build and LocaleList (by the import:
// `AndroidLocaleList`), an activity (ComponentActivity, LocalActivity, material3-window-size-class's
// `calculateWindowSizeClass(activity)` by its import), resources by id (`R.drawable.x` an `Int`), Parcelable.

import android.content.res.Configuration
import android.os.Build
import android.os.LocaleList
import android.os.Parcel
import android.os.Parcelable
import androidx.activity.ComponentActivity
import androidx.compose.material3.windowsizeclass.WindowWidthSizeClass
import androidx.compose.material3.windowsizeclass.calculateWindowSizeClass

@Composable
fun Tall(): Boolean {
    val configuration = LocalConfiguration.current
    return configuration.screenHeightDp.dp > 400.dp
}

fun newer(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O

@Composable
fun Hebrew() {
    val preferredLocales = LocaleList.forLanguageTags("HE")
    val config = Configuration()
    config.setLocales(preferredLocales)
    val newContext = LocalContext.current.createConfigurationContext(config)
    CompositionLocalProvider(LocalContext provides newContext, LocalConfiguration provides config) {
        Text(preferredLocales.get(0).toString())
    }
}

@Composable
fun Compact(): Boolean =
    calculateWindowSizeClass(LocalActivity.current!!).widthSizeClass == WindowWidthSizeClass.Compact

@Composable
fun Logo() {
    Image(painterResource(R.drawable.logo), null)
}

class MyActivity : ComponentActivity() {
    val visits by saved { 0 }
}

@Parcelize
data class Place(val name: String, val visits: Int) : Parcelable

data class Item(val index: Int) : Parcelable {
    constructor(parcel: Parcel) : this(parcel.readInt())

    override fun describeContents(): Int = 0

    override fun writeToParcel(dest: Parcel, flags: Int) {
        dest.writeInt(index)
    }

    companion object CREATOR : Parcelable.Creator<Item> {
        override fun createFromParcel(source: Parcel) = Item(source)

        override fun newArray(size: Int): Array<Item?> = arrayOfNulls(size)
    }
}
