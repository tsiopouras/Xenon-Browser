package app.xenon

import android.app.Activity
import android.app.AlertDialog
import android.content.*
import android.content.pm.PackageManager
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Bundle
import android.text.Editable
import android.text.InputType
import android.text.TextUtils
import android.text.TextWatcher
import android.view.*
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.*
import android.widget.*
import androidx.core.view.*
import kotlin.math.abs

/** The whole app: pages, one bar at the bottom, and sheets that come up from it. */
class Browser : Activity() {
    lateinit var ui: Ui
    val listen = Listen(this)
    private lateinit var root: FrameLayout
    private lateinit var pages: FrameLayout
    private lateinit var bar: LinearLayout
    private lateinit var count: TextView
    private lateinit var address: TextView
    private lateinit var lock: ImageView
    private lateinit var progress: View
    private var sheet: Sheet? = null
    private var full: Pair<View, WebChromeClient.CustomViewCallback>? = null
    private var files: ValueCallback<Array<Uri>>? = null
    private var granted: ((Boolean) -> Unit)? = null
    private val tab get() = Tabs.current
    var opened: ((List<Login>) -> Unit)? = null

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        if (Tabs.all.isEmpty()) { forgetPrivate(); Tabs.restore() }
        WindowCompat.setDecorFitsSystemWindows(window, false)
        root = FrameLayout(this)
        setContentView(root)
        build()
        if (saved == null) onNewIntent(intent)
    }

    /** Lay everything out, again when the theme changes or private tabs start and end. */
    private fun build() {
        sheet?.close()
        root.removeAllViews()
        Tabs.all.forEach { (it.web?.parent as? ViewGroup)?.removeView(it.web) }
        ui = Ui(this, Tabs.all.isNotEmpty() && tab.private)
        root.setBackgroundColor(ui.bg)
        WindowCompat.getInsetsController(window, root).run { isAppearanceLightStatusBars = !ui.dark; isAppearanceLightNavigationBars = !ui.dark }

        pages = FrameLayout(this)
        count = ui.text("1", 13, bold = true).apply {
            gravity = Gravity.CENTER; background = GradientDrawable().apply { setStroke(ui.dp(1.8), ui.fg); cornerRadius = ui.dp(7).toFloat() }
            minWidth = ui.dp(24); minHeight = ui.dp(24); importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        }
        val tabs = FrameLayout(this).apply {
            addView(count, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER)); minimumWidth = ui.dp(56); minimumHeight = ui.dp(56)
            background = ui.touch(null, 28); setOnClickListener { showTabs() }
        }
        lock = ImageView(this)
        address = ui.text("", 16).apply { maxLines = 1; ellipsize = TextUtils.TruncateAt.START }
        val pill = LinearLayout(this).apply {
            gravity = Gravity.CENTER; background = ui.touch(ui.round(ui.card, 24), 24); minimumHeight = ui.dp(48); setPadding(ui.dp(14), ui.dp(6), ui.dp(14), ui.dp(6))
            addView(lock, LinearLayout.LayoutParams(ui.dp(16), ui.dp(16)).apply { marginEnd = ui.dp(6) })
            addView(address, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
            setOnClickListener { showAddress() }
            setOnLongClickListener { copy(tab.url); true }
        }
        // Swiping the address changes tabs, up shows them all. The same is always there as a button or a screen reader action.
        val swipe = GestureDetector(this, object : GestureDetector.SimpleOnGestureListener() {
            override fun onDown(e: MotionEvent) = false
            override fun onFling(a: MotionEvent?, b: MotionEvent, vx: Float, vy: Float): Boolean {
                if (abs(vx) > abs(vy) * 1.5) step(if (vx < 0) 1 else -1) else if (vy < 0) showTabs() else return false
                return true
            }
        })
        @Suppress("ClickableViewAccessibility")
        pill.setOnTouchListener { v, e -> swipe.onTouchEvent(e).also { if (it) { v.isPressed = false; v.cancelLongPress() } } }
        ViewCompat.addAccessibilityAction(pill, "Next tab") { _, _ -> step(1); true }
        ViewCompat.addAccessibilityAction(pill, "Previous tab") { _, _ -> step(-1); true }
        ViewCompat.addAccessibilityAction(pill, "Copy address") { _, _ -> copy(tab.url); true }
        bar = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL; setBackgroundColor(ui.bg)
            addView(tabs)
            addView(pill, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { setMargins(0, ui.dp(6), 0, ui.dp(6)) })
            addView(ui.button(Icon.MENU, "Menu", 56) { showMenu() })
        }
        progress = View(this).apply { setBackgroundColor(ui.accent); pivotX = 0f; importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO }
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(pages, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            addView(progress, LinearLayout.LayoutParams(MATCH_PARENT, ui.dp(2)))
            addView(bar, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        root.addView(column)
        ViewCompat.setOnApplyWindowInsetsListener(column) { v, i ->
            val s = i.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()); val k = i.getInsets(WindowInsetsCompat.Type.ime()).bottom
            // While typing into a page the bar makes room for it.
            bar.visibility = if (k > 0) View.GONE else View.VISIBLE
            v.setPadding(s.left, s.top, s.right, maxOf(s.bottom, k)); i
        }
        ViewCompat.requestApplyInsets(root)
        show(tab)
    }

    // ---------------------------------------------------------------- Tabs

    private fun show(t: Tab) {
        val rebuild = t.private != ui.private
        Tabs.current = t; t.used = System.currentTimeMillis()
        if (rebuild) return build()
        pages.removeAllViews()
        Tabs.all.forEach { if (it !== t) it.web?.onPause() }
        if (t.isStart) pages.addView(start()) else {
            val web = t.web ?: newWeb(t).also { w -> t.web = w; val s = t.state; t.state = null; prepare(t, w, t.url); if (s == null || w.restoreState(s) == null) w.loadUrl(t.url, noSale) }
            web.onResume(); pages.addView(web)
        }
        changed(t); Tabs.save()
        // Pages kept loaded: the ones used last. The others come back where they were.
        Tabs.all.filter { it.web != null && it !== t }.sortedByDescending { it.used }.drop(4).forEach(::unload)
    }

    fun unload(t: Tab) {
        val w = t.web ?: return
        t.state = Bundle().also { w.saveState(it) }; t.web = null; t.startScript = null
        (w.parent as? ViewGroup)?.removeView(w); w.destroy()
    }

    /** `blank`: a page's new window, which the page fills itself. */
    fun open(url: String, private: Boolean, after: Tab? = null, blank: Boolean = false, front: Boolean = true): Tab {
        if (Sync.isLink(url)) { Sync.pair(this, url); return tab }
        if (needsTor(url)) return tab
        val t = Tab(encrypted(url), "", private || Tor.on) // links from other apps too: a normal tab would bring its cookies along
        Tabs.all.add(after?.let { Tabs.all.indexOf(it) + 1 } ?: Tabs.all.size, t)
        if (blank) { t.url = "about:blank"; t.web = newWeb(t) }
        if (front) show(t) else { changed(tab); say("Opened in a new tab") }
        return t
    }

    fun close(t: Tab) {
        val i = Tabs.all.indexOf(t).takeIf { it >= 0 } ?: return
        Tabs.all.removeAt(i)
        t.web?.let { (it.parent as? ViewGroup)?.removeView(it); if (t.private) it.clearCache(true); it.destroy() }
        if (t.private && Tabs.all.none { it.private }) forgetPrivate()
        if (Tor.on && Tabs.all.none { it.private }) return Tor.leave(this)
        if (Tabs.all.isEmpty()) Tabs.all.add(Tab("", "", false))
        if (t === tab) show(Tabs.all.getOrNull(i)?.takeIf { it.private == t.private } ?: Tabs.all.lastOrNull { it.private == t.private } ?: Tabs.all[minOf(i, Tabs.all.size - 1)]) else { changed(tab); Tabs.save() }
    }

    /** Onion addresses exist only inside Tor. */
    fun needsTor(url: String): Boolean {
        if (Tor.on || !host(url).endsWith(".onion")) return false
        ask("${host(url).takeLast(20)} is an onion site. Turn on Tor to open it? Your other tabs wait until you leave.", "Turn on") { Tor.enter(this, url) }
        return true
    }
    fun closeTor() { val t = Tabs.all.filter { it.private }; t.forEach { it.web?.run { (parent as? ViewGroup)?.removeView(this); clearCache(true); destroy() }; it.web = null }; Tabs.all.removeAll(t); forgetPrivate() }
    fun home() { show(Tabs.all.lastOrNull() ?: Tab("", "", false).also { Tabs.all.add(it) }) }

    private fun step(by: Int) {
        val t = Tabs.all.filter { it.private == tab.private }.run { getOrNull(indexOf(tab) + by) } ?: return
        show(t); root.announceForAccessibility(t.name)
    }

    fun go(url: String) {
        if (Sync.isLink(url)) return Sync.pair(this, url)
        if (needsTor(url)) return
        val t = tab; val clean = encrypted(Core.clean(url) ?: url)
        if (t.isStart || t.web == null) { t.url = clean; t.page = clean; show(t) } else { prepare(t, t.web!!, clean); t.web!!.loadUrl(clean, noSale) }
    }

    fun crashed(t: Tab) {
        t.web?.let { (it.parent as? ViewGroup)?.removeView(it); it.destroy() }; t.web = null; t.startScript = null
        if (t === tab) { pages.removeAllViews(); pages.addView(ui.row("This page stopped working", "Tap to open it again") { show(t) }, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.CENTER)) }
    }

    /** Something about a tab is different: bring the bar up to date. */
    fun changed(t: Tab) {
        if (t !== tab) return
        val n = Tabs.all.count { it.private == t.private }
        count.text = if (n > 99) "∞" else "$n"
        (count.parent as View).contentDescription = if (n == 1) "Tabs, 1 open" else "Tabs, $n open"
        val secure = t.url.startsWith("https://") && t.url != t.refused
        address.text = if (t.isStart) "Search or enter address" else host(t.url)
        address.setTextColor(if (t.isStart) ui.muted else ui.fg)
        address.ellipsize = if (t.isStart) TextUtils.TruncateAt.END else TextUtils.TruncateAt.START
        lock.setImageDrawable(ui.icon(if (t.isStart) Icon.FIND else if (secure) Icon.SHIELD else Icon.GLOBE, if (t.isStart || secure) ui.muted else ui.bad, 16))
        (address.parent as View).contentDescription = if (t.isStart) "Search or enter address" else "Address: ${host(t.url)}${if (secure) "" else ", not secure"}"
        progress.visibility = if (t.progress < 100 && !t.isStart) View.VISIBLE else View.INVISIBLE
        progress.scaleX = t.progress / 100f
    }

    /** A new tab: the time, and the bookmarks. */
    private fun start() = ScrollView(this).apply {
        isFillViewport = true; defaultFocusHighlightEnabled = false
        addView(LinearLayout(this@Browser).apply {
            orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER; setPadding(ui.dp(8), ui.dp(48), ui.dp(8), ui.dp(16))
            if (Tor.on) {
                addView(ui.heading("Tor"))
                val line = ui.text("", 15, ui.muted).apply { setPadding(ui.dp(16), 0, ui.dp(16), ui.dp(24)) }
                addView(line)
                // What Arti itself says, for as long as this page is on screen.
                line.post(object : Runnable { override fun run() {
                    val s = Core.torStatus()
                    line.text = s.ifEmpty { "Connected. Sites do not see where you are, and your network does not see which sites you open. Nothing is kept once you leave." }
                    if (s.isNotEmpty() && line.isAttachedToWindow) line.postDelayed(this, 700)
                } })
            } else if (ui.private) {
                addView(ui.heading("Private tabs"))
                addView(ui.text("Xenon keeps no history, cookies or searches from these tabs once you close them. Sites and your network can still see you.", 15, ui.muted).apply { setPadding(ui.dp(16), 0, ui.dp(16), ui.dp(24)) })
            } else {
                addView(TextClock(this@Browser).apply { textSize = 56f; typeface = Typeface.create("sans-serif-black", Typeface.NORMAL); setTextColor(ui.fg); letterSpacing = -.04f; gravity = Gravity.CENTER })
                addView(Space(this@Browser), LinearLayout.LayoutParams(0, ui.dp(40)))
                Store.bookmarks().take(6).forEach { p -> addView(ui.row(p.title.ifEmpty { host(p.url) }, host(p.url)) { go(p.url) }) }
            }
        })
    }

    // ---------------------------------------------------------------- Sheets

    private fun sheet(name: String, fill: Sheet.() -> Unit) {
        sheet?.close()
        // What is under a sheet is out of reach for screen readers too.
        root.getChildAt(0).importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        sheet = Sheet(root, ui, name) {
            sheet = null; root.getChildAt(0)?.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
            // The keyboard goes with the field it was for, and the page gets the keys.
            WindowCompat.getInsetsController(window, root).hide(WindowInsetsCompat.Type.ime())
            pages.getChildAt(0)?.requestFocus()
        }.apply(fill)
    }

    private fun Sheet.item(title: String, sub: String? = null, icon: String? = null, checked: Boolean? = null, action: () -> Unit) = list.addView(ui.row(title, sub, icon, checked) { close(); action() })

    private fun showAddress(): Unit = sheet("Search or enter address") {
        val field = EditText(this@Browser).apply {
            setText(tab.url); setTextColor(ui.fg); setHintTextColor(ui.muted); hint = "Search or enter address"; textSize = 17f; background = ui.round(ui.card, 24); setPadding(ui.dp(18), ui.dp(12), ui.dp(18), ui.dp(12))
            isSingleLine = true; minHeight = ui.dp(52); setSelectAllOnFocus(true)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            // Keyboards learn from what is typed, except here.
            imeOptions = EditorInfo.IME_ACTION_GO or if (ui.private) EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING else 0
            setOnEditorActionListener { _, _, _ -> text.toString().trim().takeIf { it.isNotEmpty() }?.let { t -> close(); go(resolve(t)) }; true }
        }
        fun fill(q: String) {
            list.removeAllViews()
            if (q.isEmpty() || q == tab.url) return
            Tabs.all.filter { it.private == tab.private && it !== tab && !it.isStart && (it.title.contains(q, true) || it.url.contains(q, true)) }.take(3)
                .forEach { t -> list.addView(ui.row(t.name, "Open tab", Icon.GLOBE) { close(); show(t) }) }
            Store.suggest(q).forEach { p -> list.addView(ui.row(p.title.ifEmpty { host(p.url) }, p.url, if (Store.isBookmarked(p.url)) Icon.STAR else Icon.HISTORY) { close(); go(p.url) }) }
        }
        field.addTextChangedListener(object : TextWatcher {
            override fun afterTextChanged(e: Editable) = fill(e.toString().trim())
            override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
            override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
        })
        foot.addView(field, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { setMargins(ui.dp(4), ui.dp(8), ui.dp(4), 0) })
        field.requestFocus()
        field.post { getSystemService(InputMethodManager::class.java).showSoftInput(field, 0) }
    }

    private fun showTabs(): Unit = sheet("Tabs") {
        val private = tab.private
        Tabs.all.filter { it.private == private }.forEach { t ->
            list.addView(ui.row(t.name, if (t.isStart) null else host(t.url), if (t.private) Icon.PRIVATE else Icon.GLOBE, end = ui.button(Icon.CLOSE, "Close ${t.name}") { close(t); if (sheet != null) showTabs() }) { close(); show(t) }.apply {
                isSelected = t === tab; if (t === tab) background = ui.touch(ui.round(ui.card, 14), 14)
            })
        }
        if (!private && Sync.tabs.isNotEmpty()) list.addView(ui.row("Tabs on ${Sync.name}", null, Icon.PC) { close(); showPages("Tabs on ${Sync.name}", Sync.tabs, "", null) })
        foot.addView(LinearLayout(this@Browser).apply {
            fun big(text: String, icon: String, action: () -> Unit) = addView(ui.row(text, path = icon) { close(); action() }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            big("New tab", if (private) Icon.PRIVATE else Icon.PLUS) { open("", private) }
            if (Tor.on) big("Leave Tor", Icon.GLOBE) { Tor.leave(this@Browser) }
            else if (private) big("Leave private", Icon.GLOBE) { show(Tabs.all.lastOrNull { !it.private } ?: Tab("", "", false).also { Tabs.all.add(it) }) }
            else if (canPrivate) big("Private", Icon.PRIVATE) { Tabs.all.lastOrNull { it.private }?.let(::show) ?: open("", true) }
        })
    }

    private fun showMenu(): Unit = sheet("Menu") {
        val t = tab; val web = t.web; val site = !t.isStart && t.url.startsWith("http")
        if (site) {
            val marked = Store.isBookmarked(t.url)
            foot.addView(LinearLayout(this@Browser).apply {
                fun quick(icon: String, name: String, on: Boolean = true, filled: Boolean = false, action: () -> Unit) = addView(ui.button(icon, name, 56) { close(); action() }.apply {
                    isEnabled = on; alpha = if (on) 1f else .35f; if (filled) setImageDrawable(ui.icon(icon, ui.accent, filled = true))
                }, LinearLayout.LayoutParams(0, ui.dp(56), 1f))
                quick(Icon.BACK, "Back", web?.canGoBack() == true) { web?.goBack() }
                quick(Icon.FORWARD, "Forward", web?.canGoForward() == true) { web?.goForward() }
                if (t.progress < 100) quick(Icon.CLOSE, "Stop") { web?.stopLoading() } else quick(Icon.RELOAD, "Reload") { t.refused = ""; web?.reload() }
                quick(Icon.STAR, if (marked) "Remove bookmark" else "Bookmark", filled = marked) { say(if (Store.toggleBookmark(t.url, t.title)) "Bookmarked" else "Bookmark removed"); Sync.now(this@Browser, true) }
                quick(Icon.SHARE, "Share") { startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, t.url), null)) }
            })
            val h = host(t.url); val on = Store.shieldsOn(h); val n = Core.blocked(t.id)
            item("Block ads and trackers here", if (on) "$n blocked on this page" else "Off for $h", Icon.SHIELD, on) { Store.setShields(h, !on); web?.reload() }
            item(if (t.reader == 2) "Leave reader mode" else "Reader mode", null, Icon.READER) { toggleReader(t) }
            item("Listen", null, Icon.LISTEN) { listen.toggle(t) }
            item("Find in page", null, Icon.FIND) { find() }
        }
        val dark = Store.on("dark_pages", false)
        item("Dark pages", null, Icon.DARK, dark) { Store.set("dark_pages", !dark); restyle() }
        if (Vault.exists(this@Browser)) item("Passwords", null, Icon.KEY) { showPasswords() }
        item("Bookmarks", null, Icon.STAR) { showPages("Bookmarks", Store.bookmarks(), "Nothing here yet. Tap the star in the menu to keep a page.") { Store.toggleBookmark(it.url, "") } }
        item("History", null, Icon.HISTORY) { showPages("History", Store.history(), "Nothing here yet.") { Store.forget(it.url) } }
        item("Downloads", null, Icon.DOWNLOAD) { runCatching { startActivity(Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS)) } }
        if (Tor.on) item("Leave Tor", "Closes the Tor tabs. Your other tabs come back", Icon.SHIELD, true) { Tor.leave(this@Browser) }
        else if (Tor.possible) item("Tor", "Hides where you are, and opens onion sites", Icon.SHIELD, false) { Tor.enter(this@Browser) }
        item("Settings", null, Icon.SETTINGS) { showSettings() }
    }

    private fun showPages(name: String, all: List<Page>, none: String, remove: ((Page) -> Unit)?): Unit = sheet(name) {
        list.addView(ui.heading(name))
        if (all.isEmpty()) list.addView(ui.text(none, 15, ui.muted).apply { setPadding(ui.dp(16), 0, ui.dp(16), ui.dp(24)) })
        all.take(200).forEach { p ->
            lateinit var row: View
            row = ui.row(p.title.ifEmpty { host(p.url) }, host(p.url), end = remove?.let { ui.button(Icon.CLOSE, "Remove ${p.title.ifEmpty { host(p.url) }}") { it(p); list.removeView(row) } }) { close(); go(p.url) }
            list.addView(row)
        }
    }

    private fun showPasswords() = unlock { all -> sheet("Passwords") {
        val t = tab; val here = "${Uri.parse(t.url).scheme}://${Uri.parse(t.url).authority}"
        list.addView(ui.heading("Passwords"))
        all.sortedBy { if (it.site == here) 0 else 1 }.forEach { l ->
            list.addView(ui.row(l.site.substringAfter("://"), l.name.ifEmpty { "No user name" }, Icon.KEY, end = if (l.key.isEmpty()) null else ui.button(Icon.HISTORY, "Copy the sign-in code for ${l.site.substringAfter("://")}") { Core.code(l.key)?.let { copySecret(it); say("Code copied") } }) {
                close()
                // Only ever into the site it belongs to.
                if (l.site == here && !t.isStart) t.web?.evaluateJavascript(fillScript(l, Core.code(l.key).takeIf { l.key.isNotEmpty() })) { r -> if (r == "\"\"") { copySecret(l.password); say("No sign-in field here. Password copied") } }
                else { copySecret(l.password); say("Password copied") }
            })
        }
        if (all.isEmpty()) list.addView(ui.text("No passwords on ${Sync.name} yet.", 15, ui.muted).apply { setPadding(ui.dp(16), 0, ui.dp(16), ui.dp(24)) })
    } }

    private fun showSettings(): Unit = sheet("Settings") {
        list.addView(ui.heading("Settings"))
        fun switch(key: String, default: Boolean, title: String, sub: String, then: () -> Unit) { val on = Store.on(key, default); list.addView(ui.row(title, sub, checked = on) { Store.set(key, !on); then(); showSettings() }) }
        switch("shields", true, "Block ads and trackers", "On every site, unless you turned it off there") { Core.options(Store.shields()) }
        switch("hide_cookies", true, "Hide cookie pop-ups", "Hides the question. Xenon never answers it for you") { Core.options(Store.shields()) }
        switch("dark_pages", false, "Dark pages", "Shows bright websites in dark colours") { restyle() }
        list.addView(LinearLayout(this@Browser).apply {
            gravity = Gravity.CENTER_VERTICAL; setPadding(ui.dp(16), 0, ui.dp(4), 0)
            addView(LinearLayout(this@Browser).apply { orientation = LinearLayout.VERTICAL; addView(ui.text("Text size on pages")); addView(ui.text("${Store.textZoom}%, on top of your phone's own setting", 14, ui.muted)) }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            fun size(by: Int) { Store.textZoom = (Store.textZoom + by).coerceIn(80, 250); Tabs.all.forEach { it.web?.settings?.textZoom = (Store.textZoom * resources.configuration.fontScale).toInt() }; showSettings() }
            addView(ui.button(Icon.TEXT, "Smaller text", 52) { size(-10) }.apply { setImageDrawable(ui.icon(Icon.TEXT, size = 17)) })
            addView(ui.button(Icon.TEXT, "Larger text", 52) { size(10) })
        })
        switch("max_privacy", false, "Maximum privacy", "Signs you out of every site when Xenon starts anew. Sites see UTC as your time and not where you came from") { say("Close Xenon and open it again") }
        switch("fingerprint", true, "Hide which phone you have", "Sites see the same phone for everyone, so they can't recognise yours") { say("Applies to newly opened tabs") }
        item("Encrypt site lookups", "In your phone's settings, choose Private DNS and paste dns.quad9.net") {
            getSystemService(android.content.ClipboardManager::class.java).setPrimaryClip(android.content.ClipData.newPlainText("", "dns.quad9.net"))
            runCatching { startActivity(Intent(android.provider.Settings.ACTION_WIRELESS_SETTINGS)) }
        }
        if (Sync.paired) {
            item("Sync with ${Sync.name}", if (Sync.at == 0L) "Not in touch yet" else "Last ${android.text.format.DateUtils.getRelativeTimeSpanString(Sync.at)}. Tap to sync now", Icon.PC) { say("Syncing"); Sync.now(this@Browser, false) }
            item("Unpair ${Sync.name}", "Bookmarks stay, its passwords are deleted from this phone") { ask("Stop syncing with ${Sync.name}?", "Unpair") { Sync.forget(this@Browser) } }
        } else item("Sync with your PC", "On your PC, open Xenon's Settings, Phone, and point your phone's camera at the code", Icon.PC) { say("Scan the code on your PC with the camera app") }
        item("Delete history and cookies", "Signs you out of websites") {
            ask("Delete history, cookies and everything websites saved?", "Delete") {
                Store.clearHistory(); CookieManager.getInstance().removeAllCookies(null); WebStorage.getInstance().deleteAllData()
                (tab.web ?: WebView(this@Browser)).clearCache(true); say("Deleted")
            }
        }
        item("Make Xenon your browser", "Opens your phone's settings") { runCatching { startActivity(Intent(android.provider.Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS)) } }
        list.addView(ui.text("Xenon ${packageManager.getPackageInfo(packageName, 0).versionName}. Made by Gvnx and Claude. No telemetry.", 13, ui.muted).apply { setPadding(ui.dp(16), ui.dp(12), ui.dp(16), ui.dp(12)) })
    }

    /** Colours changed: loaded pages come back in the new ones, where they were. */
    private fun restyle() { Tabs.all.forEach(::unload); show(tab) }

    private fun find() {
        val web = tab.web ?: return
        val row = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL; setBackgroundColor(ui.bg); setPadding(ui.dp(8), ui.dp(4), ui.dp(4), ui.dp(4)) }
        val found = ui.text("", 14, ui.muted).apply { setPadding(ui.dp(8), 0, ui.dp(4), 0); ViewCompat.setAccessibilityLiveRegion(this, ViewCompat.ACCESSIBILITY_LIVE_REGION_POLITE) }
        val field = EditText(this).apply { hint = "Find in page"; isSingleLine = true; textSize = 16f; setTextColor(ui.fg); setHintTextColor(ui.muted); background = ui.round(ui.card, 22); setPadding(ui.dp(16), ui.dp(10), ui.dp(16), ui.dp(10)) }
        web.setFindListener { i, n, _ -> found.text = if (field.text.isEmpty()) "" else if (n == 0) "None" else "${i + 1} of $n" }
        field.addTextChangedListener(object : TextWatcher {
            override fun afterTextChanged(e: Editable) = web.findAllAsync(e.toString())
            override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
            override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
        })
        row.addView(field, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f)); row.addView(found)
        row.addView(ui.button(Icon.BACK, "Previous match") { web.findNext(false) }.apply { rotation = 90f }); row.addView(ui.button(Icon.FORWARD, "Next match") { web.findNext(true) }.apply { rotation = 90f })
        row.addView(ui.button(Icon.CLOSE, "Close find") { web.clearMatches(); (row.parent as ViewGroup).removeView(row); getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(root.windowToken, 0) })
        pages.addView(row, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
        field.requestFocus(); field.post { getSystemService(InputMethodManager::class.java).showSoftInput(field, 0) }
    }

    fun onLongPress(t: Tab, web: WebView): Boolean {
        val hit = web.hitTestResult; val x = hit.extra ?: return false
        val link = when (hit.type) {
            WebView.HitTestResult.SRC_ANCHOR_TYPE -> x
            WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE -> { val m = android.os.Handler(mainLooper).obtainMessage(); web.requestFocusNodeHref(m); m.data.getString("url") ?: x }
            WebView.HitTestResult.IMAGE_TYPE -> x
            else -> return false
        }
        sheet("Link") {
            list.addView(ui.text(link, 14, ui.muted).apply { maxLines = 3; ellipsize = TextUtils.TruncateAt.END; setPadding(ui.dp(16), ui.dp(4), ui.dp(16), ui.dp(8)) })
            if (link.startsWith("http")) {
                item("Open in new tab", null, Icon.PLUS) { open(link, t.private, after = t, front = false) }
                if (!t.private && canPrivate) item("Open in private tab", null, Icon.PRIVATE) { open(link, true) }
            }
            if (hit.type != WebView.HitTestResult.SRC_ANCHOR_TYPE) item("Save picture", null, Icon.DOWNLOAD) { download(t, x, web.settings.userAgentString, null, null) }
            item("Copy", null, Icon.READER) { copy(link) }
        }
        return true
    }

    // ---------------------------------------------------------------- What pages ask for

    fun onReader(t: Tab, m: String) {
        when (m) { "1" -> t.reader = 1; "2" -> t.reader = 2; "none" -> say("No article found on this page") }
        // shortcut: text size and colours chosen in the reader last as long as the page, store them once people miss it.
    }

    fun chooseFile(c: ValueCallback<Array<Uri>>, p: WebChromeClient.FileChooserParams): Boolean {
        files?.onReceiveValue(null); files = c
        return runCatching { @Suppress("DEPRECATION") startActivityForResult(p.createIntent(), 1) }.onFailure { files = null }.isSuccess
    }

    @Deprecated("") override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        if (request == UNLOCK) return unlocked(result)
        if (request == 1) { files?.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result, data)); files = null }
    }

    private fun allow(vararg names: String, then: (Boolean) -> Unit) {
        if (names.all { checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED }) return then(true)
        granted = then; requestPermissions(names, 2)
    }

    override fun onRequestPermissionsResult(request: Int, names: Array<out String>, r: IntArray) { granted?.invoke(r.isNotEmpty() && r.all { it == PackageManager.PERMISSION_GRANTED }); granted = null }

    fun askFor(r: PermissionRequest) {
        if (Tor.on) return r.deny()
        val names = r.resources.mapNotNull { when (it) { PermissionRequest.RESOURCE_VIDEO_CAPTURE -> "camera" to android.Manifest.permission.CAMERA; PermissionRequest.RESOURCE_AUDIO_CAPTURE -> "microphone" to android.Manifest.permission.RECORD_AUDIO; else -> null } }
        if (names.size != r.resources.size) return r.deny()
        ask("${host(r.origin.toString())} wants to use your ${names.joinToString(" and ") { it.first }}", "Allow", { r.deny() }) { allow(*names.map { it.second }.toTypedArray()) { if (it) r.grant(r.resources) else r.deny() } }
    }

    fun askForPlace(origin: String, c: GeolocationPermissions.Callback) =
        if (Tor.on) c.invoke(origin, false, false) else ask("${host(origin)} wants to know where you are", "Allow", { c.invoke(origin, false, false) }) { allow(android.Manifest.permission.ACCESS_COARSE_LOCATION, android.Manifest.permission.ACCESS_FINE_LOCATION) { c.invoke(origin, it, false) } }

    fun fullScreen(v: View, c: WebChromeClient.CustomViewCallback) {
        leaveFullScreen(); full = v to c
        root.addView(v, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT)); v.setBackgroundColor(0xFF000000.toInt())
        WindowCompat.getInsetsController(window, root).run { systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE; hide(WindowInsetsCompat.Type.systemBars()) }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    fun leaveFullScreen() {
        val (v, c) = full ?: return
        full = null; root.removeView(v); c.onCustomViewHidden()
        WindowCompat.getInsetsController(window, root).show(WindowInsetsCompat.Type.systemBars()); window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    // ---------------------------------------------------------------- Small things

    fun say(s: String) = Toast.makeText(this, s, Toast.LENGTH_SHORT).show()
    private fun copy(s: String) { if (s.isNotEmpty()) { getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Address", s)); say("Copied") } }
    fun ask(text: String, yes: String, no: () -> Unit = {}, then: () -> Unit) { AlertDialog.Builder(this).setMessage(text).setPositiveButton(yes) { _, _ -> then() }.setNegativeButton("Cancel") { _, _ -> no() }.setOnCancelListener { no() }.show() }

    /** Xenon's own page inside a tab. */
    fun message(title: String, text: String, plain: String? = null): String {
        val h = TextUtils::htmlEncode
        return """<!doctype html><meta name=viewport content="width=device-width"><meta name=color-scheme content="light dark"><title>${h(title)}</title><style>body{font:17px/1.55 system-ui,sans-serif;margin:22vh 28px 0;max-width:34em}h1{font-size:1.5em;letter-spacing:-.02em;line-height:1.2}p{opacity:.8}a{display:inline-block;padding:14px 0;color:#7a6bff}</style><h1>${h(title)}</h1><p>${h(text)}</p>${if (plain != null) "<p>Some old sites only work without encryption. Others on your network can read along there.</p><a href=\"${h(plain)}\">Open without encryption</a>" else ""}"""
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        val text = when (i.action) { Intent.ACTION_VIEW -> i.dataString?.takeIf { it.startsWith("http") }; Intent.ACTION_WEB_SEARCH -> i.getStringExtra(SearchManager_QUERY); Intent.ACTION_SEND -> i.getStringExtra(Intent.EXTRA_TEXT)?.let { Regex("https?://\\S+").find(it)?.value ?: it }; else -> null }
        if (!text.isNullOrBlank()) if (tab.isStart && !tab.private) go(resolve(text)) else open(resolve(text), false)
    }

    @Deprecated("") override fun onBackPressed() {
        val t = tab
        when {
            full != null -> leaveFullScreen()
            sheet != null -> sheet?.close()
            t.reader == 2 -> toggleReader(t)
            t.web?.canGoBack() == true -> t.web?.goBack()
            !t.isStart && Tabs.all.size > 1 -> close(t)
            else -> moveTaskToBack(true)
        }
    }

    override fun onConfigurationChanged(c: android.content.res.Configuration) { super.onConfigurationChanged(c); if (Ui(this, tab.private).dark != ui.dark) { Tabs.all.forEach(::unload); build() } }
    override fun onPause() { super.onPause(); tab.web?.onPause(); CookieManager.getInstance().flush(); Tabs.save() }
    override fun onResume() { super.onResume(); tab.web?.onResume(); Sync.soon(this) }
    override fun onTrimMemory(level: Int) { super.onTrimMemory(level); if (level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) Tabs.all.filter { it !== tab }.forEach(::unload) }
    override fun onDestroy() { super.onDestroy(); listen.end(); Tabs.all.forEach(::unload) }

    private companion object { const val SearchManager_QUERY = "query" }
}
