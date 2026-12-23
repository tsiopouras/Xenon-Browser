package app.xenon

import android.app.Activity
import android.app.KeyguardManager
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.os.Build
import android.os.PersistableBundle
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

/** With Xenon on the PC, directly over the Wi-Fi (Rust: xenon/src/pair.rs). The PC merges; the phone takes over the result. */
object Sync {
    private val line = Executors.newSingleThreadExecutor()
    private var last = 0L

    private var state: JSONObject
        get() = JSONObject(Store.text("pc", "{}"))
        set(v) = Store.setText("pc", v.toString())
    val paired get() = state.has("key")
    val name get() = state.optString("name", "PC")
    val at get() = state.optLong("when")
    val tabs: List<Page> get() = pages(state.optJSONArray("tabs"))
    /** The PC let the phone have passwords, but its vault was closed the last time. */
    val locked get() = state.optBoolean("locked")

    private fun pages(a: JSONArray?) = (0 until (a?.length() ?: 0)).map { a!!.getJSONObject(it).run { Page(getString("u"), optString("t")) } }
    private fun json(p: List<Page>) = JSONArray().apply { p.forEach { put(JSONObject().put("u", it.url).put("t", it.title)) } }

    /** The address in the QR code. Only after a question: a website could show a code of someone else's PC. */
    fun isLink(url: String) = url.startsWith("https://xenonbrowser.pages.dev/pair#")
    fun pair(b: Browser, url: String) {
        val p = Core.pairing(url)?.let { JSONObject(it) } ?: return b.say("That code is not complete. Show it again on your PC.")
        b.ask("Pair with the PC at ${p.getString("at").substringBefore(":")}?\n\nBookmarks and open tabs will be the same on both. Only go on if you are looking at the code on your own PC.", "Pair") {
            state = p; Vault.delete(b); now(b, false)
        }
    }
    fun forget(b: Browser) { state = JSONObject(); Vault.delete(b) }

    /** When the app comes up, and after a bookmark changed. */
    fun soon(b: Browser) { if (paired && System.currentTimeMillis() - last > 60_000) now(b, true) }

    fun now(b: Browser, quiet: Boolean) {
        val s = state; if (!s.has("key")) return
        last = System.currentTimeMillis()
        val question = JSONObject().put("v", 1).put("name", Build.MODEL).put("bookmarks", json(Store.bookmarks())).put("base", s.optJSONArray("base") ?: JSONArray())
            .put("tabs", json(Tabs.all.filter { !it.private && it.url.startsWith("http") }.map { Page(it.url, it.title) })).put("passwords", Vault.possible(b)).toString()
        val sent = Store.bookmarks().map { it.url }.toSet()
        line.execute {
            val r = JSONObject(Core.exchange(s.getString("at"), s.getString("key"), question))
            b.runOnUiThread { finish(b, r, sent, quiet) }
        }
    }

    private fun finish(b: Browser, r: JSONObject, sent: Set<String>, quiet: Boolean) {
        val s = state; if (!s.has("key")) return
        if (r.has("error")) { if (!quiet) b.say(r.getString("error")); return }
        val a = JSONObject(r.getString("answer"))
        if (a.has("error")) { if (!quiet) b.say(a.getString("error")); return }
        val all = pages(a.getJSONArray("bookmarks"))
        // What was starred while the two talked stays, and goes over the next time.
        Store.setBookmarks(all + Store.bookmarks().filter { it.url !in sent && all.none { n -> n.url == it.url } })
        a.optJSONArray("logins")?.let { l -> runCatching { Vault.put(b, l) } }
        state = s.put("at", r.getString("at")).put("base", JSONArray(all.map { it.url })).put("tabs", a.getJSONArray("tabs")).put("name", a.optString("name", "PC")).put("when", System.currentTimeMillis()).put("locked", a.optBoolean("locked"))
        if (!quiet) b.say(if (a.optBoolean("locked")) "Synced. Open the password vault on $name to get its passwords too" else "Synced with $name")
    }
}

/** Fingerprint, face or PIN, then `go` with the passwords. */
const val UNLOCK = 2
fun Browser.unlock(go: (List<Login>) -> Unit) {
    opened = go
    @Suppress("DEPRECATION") val i = getSystemService(KeyguardManager::class.java).createConfirmDeviceCredentialIntent("Passwords", "Show that it is you") ?: return say("Set a screen lock on this phone first")
    @Suppress("DEPRECATION") startActivityForResult(i, UNLOCK)
}
fun Browser.unlocked(result: Int) {
    val go = opened; opened = null
    if (result != Activity.RESULT_OK || go == null) return
    runCatching { Vault.open(this) }.onSuccess(go).onFailure { Vault.delete(this); say("The copy could not be opened. It comes back at the next sync") }
}

/** Marked as secret, so that Android does not show it. */
fun Browser.copySecret(text: String) {
    val c = ClipData.newPlainText("", text)
    c.description.extras = PersistableBundle().apply { putBoolean(if (Build.VERSION.SDK_INT >= 33) ClipDescription.EXTRA_IS_SENSITIVE else "android.content.extra.IS_SENSITIVE", true) }
    getSystemService(ClipboardManager::class.java).setPrimaryClip(c)
}

/** As on the desktop: the password field, and the text field in front of it. */
fun fillScript(l: Login, code: String?) = """((u, p, c) => { const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set, fill = (e, v) => { set.call(e, v); for (const t of ['input', 'change']) e.dispatchEvent(new Event(t, {bubbles: true})); };
  const o = c && document.querySelector('input[autocomplete=one-time-code]'), f = document.querySelector('input[type=password]'); if (o) { fill(o, c); return 'code'; }
  const all = [...((f && f.form) || document).querySelectorAll('input')], name = all.slice(0, f ? all.indexOf(f) : undefined).reverse().find(e => ['text', 'email', 'tel'].includes(e.type) && e.offsetParent);
  if (name) fill(name, u); if (f) fill(f, p); return f || name ? 'login' : ''; })(${JSONObject.quote(l.name)}, ${JSONObject.quote(l.password)}, ${if (code == null) "null" else JSONObject.quote(code)})"""
