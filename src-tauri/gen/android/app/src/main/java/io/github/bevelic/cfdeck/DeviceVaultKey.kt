package io.github.bevelic.cfdeck

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import java.io.DataInputStream
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal object DeviceVaultKey {
    private const val alias = "cfdeck-profile-wrap-v2"
    private const val ivBytes = 12
    private const val keyTextBytes = 64
    private const val tagBytes = 16

    @Synchronized fun loadOrCreate(context: Context, proposed: String?): String {
        val base = File(context.noBackupFilesDir, "cfdeck-profile-key-v2")
        val file = AtomicFile(base)
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        val key = store.getKey(alias, null) as? SecretKey
        if (base.exists() || File(base.path + ".bak").exists()) {
            // 密文存在时不能重建包装密钥，否则以后无法读取原配置。
            checkNotNull(key)
            val blob = ByteArray(ivBytes + keyTextBytes + tagBytes)
            DataInputStream(file.openRead()).use { input ->
                input.readFully(blob)
                check(input.read() == -1)
            }
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(tagBytes * 8, blob, 0, ivBytes))
            val plain = cipher.doFinal(blob, ivBytes, blob.size - ivBytes)
            return try { plain.toString(Charsets.US_ASCII) } finally { plain.fill(0) }
        }
        require(proposed != null && proposed.matches(Regex("[0-9a-f]{64}")))
        val wrappingKey = key ?: KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
            .apply {
                init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .build())
            }.generateKey()
        cipher.init(Cipher.ENCRYPT_MODE, wrappingKey)
        check(cipher.iv.size == ivBytes)
        val plain = proposed.toByteArray(Charsets.US_ASCII)
        val encrypted = try { cipher.iv + cipher.doFinal(plain) } finally { plain.fill(0) }
        val output = file.startWrite()
        try {
            output.write(encrypted)
            file.finishWrite(output)
        } catch (error: Exception) {
            file.failWrite(output)
            throw error
        }
        return proposed
    }
}
