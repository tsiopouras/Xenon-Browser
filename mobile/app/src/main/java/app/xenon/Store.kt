package app.xenon

import android.app.Application
import android.content.ContentValues
import android.content.Context
import android.content.SharedPreferences
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import kotlin.concurrent.thread

class App : Application() {
    override fun onCreate() {
        super.onCreate()
        Store.open(this)
        // Nothing of the web engine is loaded yet, so what websites left can simply be deleted.
        if (Store.on("max_privacy", false)) {
            File(dataDir, "app_webview").deleteRecursively(); Store.set("private_used", false)
        }
        // Saved pictures and scripts can be used like a cookie, and so can the remembered addresses of servers.
        File(cacheDir, "WebView").deleteRecursively()
        File(dataDir, "app_webview/Default/Network Persistent State").delete()
        // The lists are read from files: put them there after an install or update, then build the blocker.
        thread {
            val lists = File(filesDir, "lists")
            val version = packageManager.getPackageInfo(packageName, 0).lastUpdateTime.toString()
            if (File(lists, "version").takeIf { it.exists() }?.readText() != version) {
                lists.mkdirs()
                for (name in assets.list("shared/lists").orEmpty())
                    assets.open("shared/lists/$name").use { from -> File(lists, name).outputStream().use { from.copyTo(it) } }
                File(lists, "version").writeText(version)
            }
            Core.start(lists.path, File(filesDir, "lists-new").path, Store.shields())
        }
    }
}

class Page(val url: String, val title: String)

/** Settings, bookmarks and history. Private tabs never write here. */
object Store {
    private lateinit var prefs: SharedPreferences
    private lateinit var db: SQLiteDatabase

    fun open(c: Context) {
        prefs = c.getSharedPreferences("settings", Context.MODE_PRIVATE)
        db = object : SQLiteOpenHelper(c, "xenon.db", null, 1) {
            override fun onCreate(d: SQLiteDatabase) {
                d.execSQL("CREATE TABLE bookmarks(url TEXT PRIMARY KEY, title TEXT NOT NULL, added INTEGER NOT NULL)")
                d.execSQL("CREATE TABLE history(url TEXT PRIMARY KEY, title TEXT NOT NULL, visited INTEGER NOT NULL, visits INTEGER NOT NULL)")
            }
            override fun onUpgrade(d: SQLiteDatabase, from: Int, to: Int) = Unit
        }.writableDatabase
        db.delete("history", "visited < ?", arrayOf((System.currentTimeMillis() - 90L * 24 * 3600 * 1000).toString()))
    }

    // ---- settings
    fun on(key: String, default: Boolean) = prefs.getBoolean(key, default)
    fun set(key: String, on: Boolean) = prefs.edit().putBoolean(key, on).apply()
    fun text(key: String, default: String) = prefs.getString(key, default)!!
    fun setText(key: String, v: String) = prefs.edit().putString(key, v).apply()
    var textZoom: Int
        get() = prefs.getInt("text_zoom", 100)
        set(v) = prefs.edit().putInt("text_zoom", v).apply()
    var listenRate get() = prefs.getFloat("listen_rate", 1f); set(v) = prefs.edit().putFloat("listen_rate", v).apply()
    var listenVoice get() = prefs.getString("listen_voice", "")!!; set(v) = prefs.edit().putString("listen_voice", v).apply()
    var tabs: String
        get() = prefs.getString("tabs", "[]")!!
        set(v) = prefs.edit().putString("tabs", v).apply()

    // ---- Shields
    private fun allowed() = prefs.getStringSet("allowlist", emptySet())!!
    fun shieldsOn(host: String) = on("shields", true) && host !in allowed()
    fun setShields(host: String, on: Boolean) {
        prefs.edit().putStringSet("allowlist", if (on) allowed() - host else allowed() + host).apply()
        Core.options(shields())
    }
    fun shields() = JSONObject().put("shields", on("shields", true)).put("list_cookies", on("hide_cookies", true)).put("allowlist", JSONArray(allowed())).toString()

    // ---- bookmarks and history
    private fun pages(sql: String, vararg args: String) = db.rawQuery(sql, args).use { c -> buildList { while (c.moveToNext()) add(Page(c.getString(0), c.getString(1))) } }

    fun bookmarks() = pages("SELECT url, title FROM bookmarks ORDER BY added DESC")
    fun isBookmarked(url: String) = pages("SELECT url, title FROM bookmarks WHERE url = ?", url).isNotEmpty()
    /** Returns whether it is one now. */
    fun toggleBookmark(url: String, title: String): Boolean {
        if (db.delete("bookmarks", "url = ?", arrayOf(url)) > 0) return false
        db.insert("bookmarks", null, ContentValues().apply { put("url", url); put("title", title); put("added", System.currentTimeMillis()) })
        return true
    }

    /** After a sync: exactly these, the first on top. */
    fun setBookmarks(all: List<Page>) {
        val old = bookmarks()
        if (old.map { it.url to it.title } == all.map { it.url to it.title }) return
        db.beginTransaction()
        try {
            val when_ = db.rawQuery("SELECT url, added FROM bookmarks", null).use { c -> buildMap { while (c.moveToNext()) put(c.getString(0), c.getLong(1)) } }
            db.delete("bookmarks", null, null)
            val now = System.currentTimeMillis()
            all.forEach { p -> db.insertWithOnConflict("bookmarks", null, ContentValues().apply { put("url", p.url); put("title", p.title); put("added", when_[p.url] ?: now) }, SQLiteDatabase.CONFLICT_IGNORE) }
            db.setTransactionSuccessful()
        } finally { db.endTransaction() }
    }

    fun visited(url: String, title: String) {
        // Two steps: SQLite learned to do it in one only with Android 11.
        val again = db.compileStatement("UPDATE history SET title = ?, visited = ?, visits = visits + 1 WHERE url = ?")
        again.bindString(1, title); again.bindLong(2, System.currentTimeMillis()); again.bindString(3, url)
        if (again.executeUpdateDelete() == 0) db.execSQL("INSERT INTO history VALUES(?, ?, ?, 1)", arrayOf<Any>(url, title, System.currentTimeMillis()))
    }
    fun retitle(url: String, title: String) = db.execSQL("UPDATE history SET title = ? WHERE url = ?", arrayOf(title, url))
    fun history() = pages("SELECT url, title FROM history ORDER BY visited DESC LIMIT 500")
    fun forget(url: String) { db.delete("history", "url = ?", arrayOf(url)) }
    fun clearHistory() { db.delete("history", null, null) }

    /** Bookmarks first, then the pages visited most. */
    fun suggest(text: String): List<Page> {
        val like = "%" + text.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_") + "%"
        return pages("SELECT url, title FROM bookmarks WHERE url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\' LIMIT 3", like)
            .plus(pages("SELECT url, title FROM history WHERE url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\' ORDER BY visits DESC, visited DESC LIMIT 6", like))
            .distinctBy { it.url }.take(6)
    }
}
