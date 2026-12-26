package com.rustmius.android

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import uniffi.rustmius_mobile.MobileException
import uniffi.rustmius_mobile.SecretVault

private const val ALIAS = "rustmius"
private const val IV_BYTES = 12

/** Small secrets encrypted with an AES key that never leaves Android Keystore. */
class Secrets(context: Context) : SecretVault {
    private val prefs = context.getSharedPreferences("secrets", Context.MODE_PRIVATE)

    private fun key(create: Boolean): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as SecretKey?)?.let { return it }
        // Replacing a lost key would hide that the saved secrets can no longer be read.
        check(create && prefs.all.isEmpty()) { "The key in Android Keystore is missing" }
        val spec = KeyGenParameterSpec.Builder(
            ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setUnlockedDeviceRequired(true)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
            .apply { init(spec) }.generateKey()
    }

    private fun <T> guarded(block: () -> T): T = try {
        block()
    } catch (e: Exception) {
        throw MobileException.Failed("Android Keystore: ${e.message ?: e.javaClass.simpleName}")
    }

    override fun get(name: String): ByteArray? = guarded {
        prefs.getString(name, null)?.let { saved ->
            val data = Base64.decode(saved, Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, key(create = false), GCMParameterSpec(128, data, 0, IV_BYTES))
            cipher.updateAAD(name.toByteArray())
            cipher.doFinal(data, IV_BYTES, data.size - IV_BYTES)
        }
    }

    override fun set(name: String, secret: ByteArray) = guarded {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key(create = true))
        cipher.updateAAD(name.toByteArray())
        val data = cipher.iv + cipher.doFinal(secret)
        check(prefs.edit().putString(name, Base64.encodeToString(data, Base64.NO_WRAP)).commit()) {
            "could not save"
        }
    }

    override fun delete(name: String) = guarded {
        check(prefs.edit().remove(name).commit()) { "could not delete" }
    }
}
