package dev.kompozr.secrets

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import dev.kompozr.KompozRuntime
import java.io.File
import java.security.KeyStore
import java.security.MessageDigest
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * KompozR's secret store on Android (kompoz-secrets' SecretStore, its Rust `android` module the native
 * side):
 * each secret a file of the app's no-backup storage (`noBackupFilesDir/kompoz-secrets`, named by the SHA-256 of its
 * service and key), encrypted with AES-256-GCM by a key the Android Keystore makes and keeps (`kompoz-secret-store`:
 * not exportable, its bytes never in the app's memory; in the device's secure hardware where it has one). The
 * service and key are the cipher's associated data: a file moved under another name doesn't decrypt.
 *
 * Out of backups on purpose: the Keystore's key isn't backed up, so a restored file could never be read again.
 * A file the key no longer opens (the key gone: the app's data cleared while files stayed) answers [ERROR].
 *
 * Called from KompozR's worker thread. Texts cross JNI as UTF-8 byte arrays; each answer is a status byte ([OK],
 * [NOT_FOUND], [UNAVAILABLE], [ERROR]) and what follows it: the secret, `1`/`0` for a deletion, a message.
 */
internal object KompozSecrets {
    private const val OK: Byte = 0
    private const val NOT_FOUND: Byte = 1
    private const val UNAVAILABLE: Byte = 2
    private const val ERROR: Byte = 3

    private const val ALIAS = "kompoz-secret-store"
    private const val FORMAT: Byte = 1
    private const val IV_SIZE = 12
    private const val TAG_BITS = 128

    private fun answer(status: Byte, payload: ByteArray = ByteArray(0)) = byteArrayOf(status) + payload
    private fun failed(status: Byte, message: String) = answer(status, message.toByteArray(Charsets.UTF_8))

    private fun directory(): File? {
        val context = KompozRuntime.applicationContext ?: return null
        return File(context.noBackupFilesDir, "kompoz-secrets").apply { mkdirs() }
    }

    /** The service's and key's associated data: each one's length, then its bytes. */
    private fun associated(service: ByteArray, key: ByteArray): ByteArray {
        fun length(n: Int) = byteArrayOf((n ushr 24).toByte(), (n ushr 16).toByte(), (n ushr 8).toByte(), n.toByte())
        return length(service.size) + service + length(key.size) + key
    }

    private fun file(dir: File, service: ByteArray, key: ByteArray): File {
        val digest = MessageDigest.getInstance("SHA-256").digest(associated(service, key))
        return File(dir, digest.joinToString("") { "%02x".format(it) })
    }

    @Synchronized
    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    /** What went wrong, as an answer. */
    private inline fun guarded(block: () -> ByteArray): ByteArray = try {
        block()
    } catch (e: AEADBadTagException) {
        failed(ERROR, "the secret doesn't decrypt with the Keystore's key (made again since it was kept?)")
    } catch (e: Exception) {
        failed(ERROR, e.toString())
    }

    @JvmStatic
    @Synchronized
    fun set(service: ByteArray, key: ByteArray, value: ByteArray): ByteArray = guarded {
        val dir = directory() ?: return failed(UNAVAILABLE, "kompoz: no app context yet")
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key())
        cipher.updateAAD(associated(service, key))
        val sealed = cipher.doFinal(value)
        val iv = cipher.iv
        val target = file(dir, service, key)
        val written = File(dir, target.name + ".new")
        written.outputStream().use { out ->
            out.write(byteArrayOf(FORMAT))
            out.write(iv)
            out.write(sealed)
            out.fd.sync()
        }
        if (!written.renameTo(target)) {
            written.delete()
            return failed(ERROR, "kompoz: the secret's file couldn't be written")
        }
        answer(OK)
    }

    @JvmStatic
    @Synchronized
    fun get(service: ByteArray, key: ByteArray): ByteArray = guarded {
        val dir = directory() ?: return failed(UNAVAILABLE, "kompoz: no app context yet")
        val target = file(dir, service, key)
        if (!target.exists()) return answer(NOT_FOUND)
        val bytes = target.readBytes()
        if (bytes.size < 1 + IV_SIZE || bytes[0] != FORMAT) return failed(ERROR, "kompoz: the secret's file isn't one")
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, bytes, 1, IV_SIZE))
        cipher.updateAAD(associated(service, key))
        answer(OK, cipher.doFinal(bytes, 1 + IV_SIZE, bytes.size - 1 - IV_SIZE))
    }

    @JvmStatic
    @Synchronized
    fun delete(service: ByteArray, key: ByteArray): ByteArray = guarded {
        val dir = directory() ?: return failed(UNAVAILABLE, "kompoz: no app context yet")
        val target = file(dir, service, key)
        if (!target.exists()) return answer(OK, byteArrayOf(0))
        if (!target.delete()) return failed(ERROR, "kompoz: the secret's file couldn't be deleted")
        answer(OK, byteArrayOf(1))
    }
}
