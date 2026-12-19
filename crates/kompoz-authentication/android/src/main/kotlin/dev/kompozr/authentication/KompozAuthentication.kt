package dev.kompozr.authentication

import android.Manifest
import android.annotation.TargetApi
import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.content.DialogInterface
import android.content.Intent
import android.content.pm.PackageManager
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.util.Log
import dev.kompozr.KompozRuntime
import java.lang.ref.WeakReference

/**
 * The system's authentication prompt for KompozR's Authenticator (kompoz-authentication; its Rust `android` module
 * the native side): the framework's BiometricPrompt over the app's activity. Android 10's
 * can't ask for the device's credential alone, nor without an enrolled biometric: [Credential] shows
 * KeyguardManager's screen there.
 *
 * The answers are BiometricPrompt's and BiometricManager's own codes (0: succeeded), [ERROR_NOT_SHOWN] and
 * [ERROR_NO_PERMISSION]. Texts cross JNI as UTF-8 byte arrays. All of it on the UI thread.
 */
internal object KompozAuthentication {
    // What may be used (AllowedAuthenticators', in its order).
    private const val BIOMETRIC_OR_CREDENTIAL = 0
    private const val BIOMETRIC = 1
    private const val CREDENTIAL = 2

    /** The prompt couldn't be shown at all. */
    private const val ERROR_NOT_SHOWN = -1

    /** The app's merged manifest lacks USE_BIOMETRIC (this module declares it: the app took it out). */
    private const val ERROR_NO_PERMISSION = -2
    private const val NO_PERMISSION = "kompoz: the authentication prompt needs " +
        "<uses-permission android:name=\"android.permission.USE_BIOMETRIC\" /> in the app's AndroidManifest.xml"

    /** The prompt that is up: what takes it away. */
    private var shown = 0L
    private var signal: CancellationSignal? = null

    private fun secure(context: Context) = context.getSystemService(KeyguardManager::class.java)?.isDeviceSecure == true

    /** [available], for native code. */
    @JvmStatic
    fun availability(allowed: Int): Long = available(allowed).toLong()

    /** Whether `allowed` can be asked for now: 0, BiometricManager's error or [ERROR_NO_PERMISSION] (logged). */
    private fun available(allowed: Int): Int {
        val context = KompozRuntime.applicationContext ?: return BiometricPrompt.BIOMETRIC_ERROR_HW_NOT_PRESENT
        // (asked for every kind, the credential screen's too, which would do without it: one rule on every version)
        if (context.checkSelfPermission(Manifest.permission.USE_BIOMETRIC) != PackageManager.PERMISSION_GRANTED) {
            Log.e("kompoz", NO_PERMISSION)
            return ERROR_NO_PERMISSION
        }
        if (allowed != BIOMETRIC) {
            // (a screen lock is enough; without one no biometric can be enrolled either)
            return if (secure(context)) 0 else BiometricPrompt.BIOMETRIC_ERROR_NO_DEVICE_CREDENTIAL
        }
        return biometric(context)
    }

    private fun biometric(context: Context): Int {
        val manager = context.getSystemService(BiometricManager::class.java)
            ?: return BiometricPrompt.BIOMETRIC_ERROR_HW_NOT_PRESENT
        return try {
            @Suppress("DEPRECATION")
            if (Build.VERSION.SDK_INT >= 30) manager.canAuthenticate(Authenticators.BIOMETRIC_WEAK)
            else manager.canAuthenticate()
        } catch (e: RuntimeException) { // (what a vendor's service throws)
            Log.w("kompoz", "authentication: $e")
            BiometricPrompt.BIOMETRIC_ERROR_HW_NOT_PRESENT
        }
    }

    /** Shows the prompt: its answer comes to nativeOnResult with `request`. */
    @JvmStatic
    fun show(request: Long, allowed: Int, title: ByteArray, subtitle: ByteArray, description: ByteArray,
             negative: ByteArray, confirmation: Boolean) {
        val activity = KompozRuntime.activity
        if (activity == null) {
            answer(request, ERROR_NOT_SHOWN, "kompoz: there is no activity to show the prompt over")
            return
        }
        val unavailable = available(allowed)
        if (unavailable != 0) {
            answer(request, unavailable, if (unavailable == ERROR_NO_PERMISSION) NO_PERMISSION else null)
            return
        }
        // (the prompt refuses to be without a title)
        val heading = title.toString(Charsets.UTF_8).ifEmpty { activity.applicationInfo.loadLabel(activity.packageManager).toString() }
        val lines = listOf(subtitle, description).map { it.toString(Charsets.UTF_8) }
        shown = request
        try {
            if (Build.VERSION.SDK_INT < 30 && (allowed == CREDENTIAL || allowed == BIOMETRIC_OR_CREDENTIAL && biometric(activity) != 0)) {
                val text = lines.filter { it.isNotEmpty() }.joinToString("\n")
                activity.startActivity(Intent(activity, Credential::class.java)
                    .putExtra("request", request).putExtra("title", heading).putExtra("description", text))
                @Suppress("DEPRECATION")
                activity.overridePendingTransition(0, 0)
                return
            }
            val builder = BiometricPrompt.Builder(activity).setTitle(heading).setConfirmationRequired(confirmation)
            if (lines[0].isNotEmpty()) builder.setSubtitle(lines[0])
            if (lines[1].isNotEmpty()) builder.setDescription(lines[1])
            if (allowed == BIOMETRIC) {
                val text = negative.toString(Charsets.UTF_8).ifEmpty { activity.getString(android.R.string.cancel) }
                builder.setNegativeButton(text, activity.mainExecutor, DialogInterface.OnClickListener { _, _ ->
                    answer(request, BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED, null)
                })
            }
            if (Build.VERSION.SDK_INT >= 30) Api30.allow(builder, allowed)
            else if (allowed == BIOMETRIC_OR_CREDENTIAL) {
                @Suppress("DEPRECATION")
                builder.setDeviceCredentialAllowed(true)
            }
            val cancel = CancellationSignal()
            signal = cancel
            builder.build().authenticate(cancel, activity.mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) =
                    answer(request, 0, null)

                // (onAuthenticationFailed: a try that wasn't recognized; the prompt says so itself and goes on)
                override fun onAuthenticationError(errorCode: Int, errString: CharSequence?) =
                    answer(request, errorCode, errString?.toString())
            })
        } catch (e: RuntimeException) { // (what a vendor's prompt throws)
            Log.w("kompoz", "authentication: $e")
            answer(request, ERROR_NOT_SHOWN, e.toString())
        }
    }

    /** Takes the prompt away; it answers that it was cancelled. */
    @JvmStatic
    fun cancel(request: Long) {
        if (request != shown) return
        signal?.cancel()
        Credential.cancelled(request)
    }

    private fun answer(request: Long, code: Int, message: String?) {
        if (request == shown) {
            shown = 0
            signal = null
        }
        nativeOnResult(request, code, (message ?: "").toByteArray())
    }

    /** What came of the prompt (a second answer to the same request is nothing). */
    @JvmStatic
    private external fun nativeOnResult(request: Long, code: Int, message: ByteArray)

    @TargetApi(30)
    private object Api30 {
        fun allow(builder: BiometricPrompt.Builder, allowed: Int) {
            builder.setAllowedAuthenticators(when (allowed) {
                BIOMETRIC -> Authenticators.BIOMETRIC_WEAK
                CREDENTIAL -> Authenticators.DEVICE_CREDENTIAL
                else -> Authenticators.BIOMETRIC_WEAK or Authenticators.DEVICE_CREDENTIAL
            })
        }
    }

    /**
     * Android 10's way to the device's credential: KeyguardManager's screen, started from this activity (transparent,
     * declared in this library's manifest) as its result comes back to the one that asked, whatever the app's own does.
     */
    class Credential : Activity() {
        private var request = 0L
        private var answered = false

        override fun onCreate(savedInstanceState: Bundle?) {
            super.onCreate(savedInstanceState)
            request = intent.getLongExtra("request", 0)
            if (cancelledEarly == request) return done(BiometricPrompt.BIOMETRIC_ERROR_CANCELED)
            now = WeakReference(this)
            if (savedInstanceState != null) return // (made again while the screen is shown: its result comes here)
            @Suppress("DEPRECATION")
            val screen = getSystemService(KeyguardManager::class.java)?.createConfirmDeviceCredentialIntent(
                intent.getStringExtra("title"), intent.getStringExtra("description"))
            if (screen == null) return done(BiometricPrompt.BIOMETRIC_ERROR_NO_DEVICE_CREDENTIAL)
            try {
                @Suppress("DEPRECATION")
                startActivityForResult(screen, 1)
            } catch (e: RuntimeException) {
                Log.w("kompoz", "authentication: $e")
                done(ERROR_NOT_SHOWN)
            }
        }

        @Deprecated("Deprecated in Java")
        override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
            @Suppress("DEPRECATION")
            super.onActivityResult(requestCode, resultCode, data)
            done(if (resultCode == RESULT_OK) 0 else BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED)
        }

        private fun done(code: Int) {
            if (!answered) {
                answered = true
                answer(request, code, null)
            }
            finish()
            @Suppress("DEPRECATION")
            overridePendingTransition(0, 0)
        }

        override fun onDestroy() {
            if (!answered && isFinishing) { // (gone without a result)
                answered = true
                answer(request, BiometricPrompt.BIOMETRIC_ERROR_CANCELED, null)
            }
            super.onDestroy()
        }

        companion object {
            private var now: WeakReference<Credential> = WeakReference(null)

            /** A request cancelled before its activity was there. */
            private var cancelledEarly = -1L

            fun cancelled(request: Long) {
                cancelledEarly = request
                val activity = now.get()?.takeIf { it.request == request && !it.answered } ?: return
                @Suppress("DEPRECATION")
                activity.finishActivity(1)
                activity.done(BiometricPrompt.BIOMETRIC_ERROR_CANCELED)
            }
        }
    }
}
