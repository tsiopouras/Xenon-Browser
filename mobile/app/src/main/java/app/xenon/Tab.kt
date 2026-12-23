package app.xenon

import android.os.Bundle
import android.webkit.WebView
import org.json.JSONArray
import org.json.JSONObject

/** An open page. `web` exists only while it is loaded: a tab not used for a while keeps its history in `state`. */
class Tab(var url: String, var title: String, val private: Boolean) {
    val id = ++last
    var web: WebView? = null
    var state: Bundle? = null
    var progress = 100
    var used = System.currentTimeMillis()
    /** Read from WebView's network threads. */
    @Volatile var page = url
    /** 0 = no article, 1 = there is one, 2 = reader mode is open. */
    var reader = 0
    /** The address Xenon refused because its certificate is wrong, until it is asked for again. */
    var refused = ""
    /** The http address offered after https did not work. Opening it is the user's decision, for that site until the app ends. */
    var plain = ""
    var startScript: androidx.webkit.ScriptHandler? = null

    val isStart get() = url.isEmpty()
    val name get() = title.ifEmpty { if (isStart) "Start page" else host(url) }

    companion object { private var last = 0 }
}

object Tabs {
    val all = mutableListOf<Tab>()
    lateinit var current: Tab

    /** Private tabs are never written down. */
    fun save() {
        val list = JSONArray()
        all.filter { !it.private && !it.isStart }.forEach { list.put(JSONObject().put("url", it.url).put("title", it.title).put("current", it === current)) }
        Store.tabs = list.toString()
    }

    fun restore() {
        val list = JSONArray(Store.tabs)
        for (i in 0 until list.length()) list.getJSONObject(i).let { t ->
            val tab = Tab(t.getString("url"), t.getString("title"), false)
            all.add(tab)
            if (t.optBoolean("current")) current = tab
        }
        if (all.isEmpty()) all.add(Tab("", "", false))
        if (!::current.isInitialized) current = all.last()
    }
}

fun host(url: String) = android.net.Uri.parse(url).host?.removePrefix("www.") ?: url

/** What was typed: an address, or something to search for. */
fun resolve(text: String): String {
    val t = text.trim()
    if (Regex("^https?://.+", RegexOption.IGNORE_CASE).matches(t)) return t
    val address = Regex("^(localhost|\\d{1,3}(\\.\\d{1,3}){3}|[\\p{L}\\p{N}_-]+(\\.[\\p{L}\\p{N}_-]+)*\\.\\p{L}{2,})(:\\d+)?([/?#].*)?$").matches(t)
    // Devices at home and this phone itself have no certificates.
    val local = Regex("^(localhost|127\\.|10\\.|192\\.168\\.|172\\.(1[6-9]|2\\d|3[01])\\.|[^/:?#]+\\.local(?![\\p{L}\\p{N}.-]))").containsMatchIn(t)
    return if (address) (if (local) "http://" else "https://") + t else (if (Tor.on) DUCK else "https://www.google.com/search?q=") + android.net.Uri.encode(t)
}
