package app.xenon

import android.app.KeyguardManager
import android.content.Context
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.SecureRandom
import java.security.spec.MGF1ParameterSpec
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.OAEPParameterSpec
import javax.crypto.spec.PSource
import javax.crypto.spec.SecretKeySpec

/**
 * A copy of the PC's passwords. Anyone may lock it, only the owner can open it: it is encrypted to a key inside the phone's
 * security chip, which works for a minute after the fingerprint, face or PIN was given.
 */
object Vault {
    private const val NAME = "xenon-passwords"
    private fun file(c: Context) = File(c.filesDir, "passwords")
    private val store get() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    private val oaep = OAEPParameterSpec("SHA-256", "MGF1", MGF1ParameterSpec.SHA1, PSource.PSpecified.DEFAULT)

    /** Without a screen lock there is nothing to protect them with. */
    fun possible(c: Context) = c.getSystemService(KeyguardManager::class.java).isDeviceSecure
    fun exists(c: Context) = file(c).exists()
    fun delete(c: Context) { file(c).delete(); runCatching { store.deleteEntry(NAME) } }

    @Suppress("DEPRECATION")
    private fun lockKey() = store.getCertificate(NAME)?.publicKey ?: KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_RSA, "AndroidKeyStore").run {
        initialize(KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_DECRYPT).setKeySize(2048).setDigests(KeyProperties.DIGEST_SHA256, KeyProperties.DIGEST_SHA1)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_RSA_OAEP).setUserAuthenticationRequired(true)
            .apply { if (Build.VERSION.SDK_INT >= 30) setUserAuthenticationParameters(60, KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL) else setUserAuthenticationValidityDurationSeconds(60) }.build())
        generateKeyPair().public
    }

    fun put(c: Context, logins: JSONArray) {
        val key = KeyGenerator.getInstance("AES").run { init(256); generateKey() }
        val iv = ByteArray(12).also { SecureRandom().nextBytes(it) }
        val body = Cipher.getInstance("AES/GCM/NoPadding").run { init(Cipher.ENCRYPT_MODE, key, GCMParameterSpec(128, iv)); doFinal(logins.toString().toByteArray()) }
        val wrapped = Cipher.getInstance("RSA/ECB/OAEPPadding").run { init(Cipher.ENCRYPT_MODE, java.security.KeyFactory.getInstance("RSA").generatePublic(java.security.spec.X509EncodedKeySpec(lockKey().encoded)), oaep); doFinal(key.encoded) }
        val b64 = { b: ByteArray -> Base64.encodeToString(b, Base64.NO_WRAP) }
        val new = File(c.filesDir, "passwords.new").apply { writeText(JSONObject().put("k", b64(wrapped)).put("i", b64(iv)).put("b", b64(body)).toString()) }
        new.renameTo(file(c))
    }

    /** Right after the owner showed who they are. Throws if the key is gone, as after removing the screen lock. */
    fun open(c: Context): List<Login> {
        val o = JSONObject(file(c).readText()); val b = { k: String -> Base64.decode(o.getString(k), Base64.NO_WRAP) }
        val key = Cipher.getInstance("RSA/ECB/OAEPPadding").run { init(Cipher.DECRYPT_MODE, store.getKey(NAME, null) as PrivateKey, oaep); doFinal(b("k")) }
        val text = Cipher.getInstance("AES/GCM/NoPadding").run { init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, b("i"))); String(doFinal(b("b"))) }
        return JSONArray(text).let { a -> (0 until a.length()).map { i -> a.getJSONObject(i).run { Login(getString("o"), getString("n"), getString("p"), optString("c")) } } }
    }
}

class Login(val site: String, val name: String, val password: String, val key: String)
