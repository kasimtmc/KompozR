package dev.kompozr

import android.app.Activity
import android.content.Context
import android.content.res.Configuration
import android.os.Build
import android.provider.Settings
import android.view.Display
import java.util.TimeZone

/**
 * What the app reads of the display and the system (kompoz-platform's android::configuration): the density, the
 * text size, the refresh rate, the night mode, the touchscreen and the keyboard, bold text (the fonts' weight
 * adjustment), the display's fastest refresh rate, the user's languages, the time zone; and the configuration's own
 * fields, what Compose's LocalConfiguration gives (kompoz-ui's configuration).
 */
internal object KompozConfiguration {
    /**
     * `[density, fontScale, refreshRate, dark, touchscreen, keyboard, fontWeightAdjustment, fastestRefreshRate]`,
     * the app's order; then the configuration's own fields (configuration.rs's `ANDROID_FIELDS`): `screenWidthDp,
     * screenHeightDp, smallestScreenWidthDp, densityDpi, orientation, uiMode, keyboard, keyboardHidden,
     * hardKeyboardHidden, navigation, navigationHidden, touchscreen, screenLayout, colorMode, mcc, mnc,
     * fontWeightAdjustment` (NaN where it is undefined: its `Integer.MAX_VALUE` isn't a float's).
     */
    fun values(activity: Activity): FloatArray {
        val configuration = activity.resources.configuration
        val density = activity.resources.displayMetrics.density
        val night = configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        val touchscreen = configuration.touchscreen != Configuration.TOUCHSCREEN_NOTOUCH
        val keyboard = configuration.keyboard == Configuration.KEYBOARD_QWERTY &&
            configuration.hardKeyboardHidden != Configuration.HARDKEYBOARDHIDDEN_YES
        // (Android 12's bold text: 300 when on; undefined, none.)
        val weightAdjustment = if (Build.VERSION.SDK_INT >= 31) {
            configuration.fontWeightAdjustment.takeIf { it != Configuration.FONT_WEIGHT_ADJUSTMENT_UNDEFINED } ?: 0
        } else {
            0
        }
        val display = display(activity)
        val fastest = display?.supportedModes?.maxOfOrNull { it.refreshRate } ?: display?.refreshRate ?: 60f
        return floatArrayOf(
            density,
            configuration.fontScale,
            display?.refreshRate ?: 60f,
            if (night) 1f else 0f,
            if (touchscreen) 1f else 0f,
            if (keyboard) 1f else 0f,
            weightAdjustment.toFloat(),
            fastest,
            configuration.screenWidthDp.toFloat(),
            configuration.screenHeightDp.toFloat(),
            configuration.smallestScreenWidthDp.toFloat(),
            configuration.densityDpi.toFloat(),
            configuration.orientation.toFloat(),
            configuration.uiMode.toFloat(),
            configuration.keyboard.toFloat(),
            configuration.keyboardHidden.toFloat(),
            configuration.hardKeyboardHidden.toFloat(),
            configuration.navigation.toFloat(),
            configuration.navigationHidden.toFloat(),
            configuration.touchscreen.toFloat(),
            configuration.screenLayout.toFloat(),
            configuration.colorMode.toFloat(),
            configuration.mcc.toFloat(),
            configuration.mnc.toFloat(),
            rawWeightAdjustment(configuration),
        )
    }

    /** The configuration's bold text adjustment as it is, NaN where it is undefined (or before Android 12). */
    private fun rawWeightAdjustment(configuration: Configuration): Float =
        if (Build.VERSION.SDK_INT >= 31 &&
            configuration.fontWeightAdjustment != Configuration.FONT_WEIGHT_ADJUSTMENT_UNDEFINED
        ) {
            configuration.fontWeightAdjustment.toFloat()
        } else {
            Float.NaN
        }

    /** The display the activity is on. */
    private fun display(activity: Activity): Display? =
        if (Build.VERSION.SDK_INT >= 30) activity.display
        else @Suppress("DEPRECATION") activity.windowManager.defaultDisplay

    /** The user's languages as BCP 47 tags, one a line, the first the most. */
    fun languages(configuration: Configuration): ByteArray =
        configuration.locales.toLanguageTags().replace(',', '\n').toByteArray()

    /** The system's time zone's id ("Europe/Istanbul"). */
    fun timeZone(): ByteArray = TimeZone.getDefault().id.toByteArray()

    /**
     * The user's clock (`Settings.System.TIME_12_24`, what `DateFormat.is24HourFormat` reads first): 1 a 24-hour
     * one, 0 a 12-hour one, -1 not chosen (the language's clock).
     */
    fun hourFormat(context: Context): Int =
        when (Settings.System.getString(context.contentResolver, Settings.System.TIME_12_24)) {
            "24" -> 1
            "12" -> 0
            else -> -1
        }
}
