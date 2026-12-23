package app.xenon

import android.annotation.SuppressLint
import android.app.DownloadManager
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.net.http.SslError
import android.os.Environment
import android.os.Message
import android.view.ContextThemeWrapper
import android.view.View
import android.webkit.*
import androidx.webkit.*
import androidx.webkit.WebViewFeature.isFeatureSupported
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.util.UUID

/** Under this name pages reach `Reader`; new for every start of the app. */
val KEY = "x" + UUID.randomUUID().toString().replace("-", "")
private const val PRIVATE = "private"
private const val TOR = "tor"

/**
 * Runs before anything on a page. It asks for the page's hiding rules, then reports the classes and ids that turn up,
 * as on the desktop, and gets back the rules that fit them. A page can at most ask about its own class names.
 */
private val PAGE_JS = """(() => {
  const x = window.__xenon; delete window.__xenon;
  if (!x) return;
  const tell = o => x.postMessage(JSON.stringify(o));
  if (window === top) Object.defineProperty(window, '$KEY', {value: (t, about = 'reader') => tell({[about]: String(t)})});
  const add = css => { if (!css) return; const s = new CSSStyleSheet(); s.replaceSync(css); document.adoptedStyleSheets = [...document.adoptedStyleSheets, s]; };
  const seen = new Set(); let added = [document], timer = 0, except = null;
  const scan = () => {
    const c = [], i = [], roots = added;
    added = []; timer = 0;
    const look = n => {
      if (n.id && !seen.has('#' + n.id)) { seen.add('#' + n.id); i.push(String(n.id)); }
      if (typeof n.className === 'string') for (const k of n.className.split(/\s+/)) if (k && !seen.has('.' + k)) { seen.add('.' + k); c.push(k); }
    };
    for (const r of roots) { look(r); r.querySelectorAll('[class],[id]').forEach(look); }
    if (c.length || i.length) tell({c: c.slice(0, 4000), i: i.slice(0, 4000), x: except});
  };
  x.onmessage = e => {
    const m = JSON.parse(e.data);
    add(m.css);
    if (!m.generic || except) return;
    except = m.exceptions;
    scan();
    new MutationObserver(ms => {
      for (const m of ms) for (const n of m.addedNodes) if (n.nodeType === 1) added.push(n);
      if (added.length && !timer) timer = setTimeout(scan, 100);
    }).observe(document, {childList: true, subtree: true});
  };
  tell({hello: 1});
})()"""

/** Sites the user opened without encryption. */
private val unencrypted = mutableSetOf<String>()

/** An http address on the internet, not on the phone's own network. */
fun mustUpgrade(u: Uri): Boolean {
    val h = u.host ?: return false
    val own = '.' !in h || h.endsWith(".local") || h.endsWith(".onion") || h.startsWith("[") || Regex("(10|127|192\\.168|169\\.254|172\\.(1[6-9]|2\\d|3[01]))\\..*").matches(h)
    return u.scheme == "http" && !own && h !in unencrypted
}

/** Links from other apps and typed addresses, too. */
fun encrypted(url: String) = if (mustUpgrade(Uri.parse(url))) "https" + url.removePrefix("http") else url
/** Global Privacy Control. Android lets an app add it only to pages it opens itself, not to links followed in a page. */
val noSale = mapOf("Sec-GPC" to "1")

/** What pages can find out about the phone and where they were opened from. The desktop's own scripts. */
private fun Browser.guard(): String {
    val apart = "try {\n${assets.open("partition.js").bufferedReader().use { it.readText() }}\n} catch (e) {}\n"
    val max = Tor.on || Store.on("max_privacy", false)
    if (!max && !Store.on("fingerprint", true)) return apart
    val once = { js: String -> "try {\n$js\n} catch (e) {}\n" }
    return (if (Tor.on) once(TOR_JS) else "") + apart + once("(${shared("inject-fp.js").trim().lines().dropWhile { it.startsWith("//") }.joinToString("\n")})($noise);") +
        once("Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', {get: () => true, configurable: true});") +
        "if (window === top) " + once(shared("tab-name.js")).let { "{ $it }\n" } +
        if (max) once(shared("referrer.js")) + once(assets.open("utc.js").bufferedReader().use { it.readText() }) else ""
}
/** The noise differs per site and every time the app starts. */
private val noise = java.security.SecureRandom().nextInt(Int.MAX_VALUE)

val canPrivate get() = isFeatureSupported(WebViewFeature.MULTI_PROFILE)

/**
 * What private tabs left behind: at the last one's end, and at start in case the app was killed.
 * Asking for profiles loads the whole web engine, so only when there were private tabs.
 */
fun forgetPrivate() {
    if (!Store.on("private_used", false)) return
    val store = ProfileStore.getInstance()
    val made = store.allProfileNames.filter { it == PRIVATE || it == TOR } // asking for one that does not exist crashes
    if (made.map { n -> runCatching { store.deleteProfile(n) }.isSuccess }.all { it }) return Store.set("private_used", false)
    // In use since the app started, so it can only be emptied now and deleted next time.
    for (n in made) store.getProfile(n)?.run { cookieManager.removeAllCookies(null); webStorage.deleteAllData(); geolocationPermissions.clearAll() }
}

@SuppressLint("SetJavaScriptEnabled", "RequiresFeature", "RestrictedApi") // RestrictedApi: hiding the app's name from sites is only offered this way
fun Browser.newWeb(tab: Tab): WebView {
    val dark = Store.on("dark_pages", false) || ui.dark
    val web = WebView(ContextThemeWrapper(this, if (dark) android.R.style.Theme_Material_NoActionBar else android.R.style.Theme_Material_Light_NoActionBar))
    if (tab.private) { Store.set("private_used", true); WebViewCompat.setProfile(web, if (Tor.on) TOR else PRIVATE) }
    web.settings.apply {
        javaScriptEnabled = true; domStorageEnabled = true
        useWideViewPort = true; loadWithOverviewMode = true
        // The cache is shared by all sites, and one embedded in two others can tell by it. Costs mobile data.
        if (Tor.on || Store.on("max_privacy", false)) cacheMode = WebSettings.LOAD_NO_CACHE
        builtInZoomControls = true; displayZoomControls = false
        setSupportMultipleWindows(true)
        allowFileAccess = false; allowContentAccess = false
        mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        // The phone's own font size is already in here.
        textZoom = (Store.textZoom * resources.configuration.fontScale).toInt()
        // Sites that turn away embedded web views (sign-in pages) get what this is: the phone's Chromium.
        userAgentString = userAgentString.replace("; wv", "").replace(Regex("Version/\\S+ "), "")
            // The same for every phone, as Chrome does it: not the model and exact version.
            .replace(Regex("\\(Linux; Android [^)]*\\)"), "(Linux; Android 10; K)").replace(Regex("Chrome/(\\d+)[.\\d]*"), "Chrome/$1.0.0.0")
        if (isFeatureSupported(WebViewFeature.USER_AGENT_METADATA)) WebSettingsCompat.setUserAgentMetadata(this, UserAgentMetadata.Builder(WebSettingsCompat.getUserAgentMetadata(this)).setModel("").setPlatformVersion("10.0.0").setArchitecture("").build())
        if (isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING)) WebSettingsCompat.setAlgorithmicDarkeningAllowed(this, Store.on("dark_pages", false))
        // Sites are not told which app this is.
        if (isFeatureSupported(WebViewFeature.REQUESTED_WITH_HEADER_ALLOW_LIST)) WebSettingsCompat.setRequestedWithHeaderOriginAllowList(this, emptySet())
    }
    cookies(tab, web).setAcceptThirdPartyCookies(web, false)
    if (isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER) && isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
        WebViewCompat.addWebMessageListener(web, "__xenon", setOf("*")) { _, m, origin, mainFrame, reply ->
            val o = runCatching { JSONObject(m.data ?: "") }.getOrNull() ?: return@addWebMessageListener
            when {
                o.has("reader") -> if (mainFrame) onReader(tab, o.getString("reader"))
                o.has("listen") -> if (mainFrame) listen.on(o.getString("listen"))
                o.has("hello") -> Core.cosmetic("$origin/")?.let { reply.postMessage(JSONObject(it).apply { remove("script") }.toString()) }
                else -> Core.generic(o.toString()).takeIf { it.isNotEmpty() }?.let { reply.postMessage(JSONObject().put("css", it).toString()) }
            }
        }
        guard().takeIf { it.isNotEmpty() }?.let { WebViewCompat.addDocumentStartJavaScript(web, it, setOf("*")) }
        WebViewCompat.addDocumentStartJavaScript(web, PAGE_JS, setOf("*"))
    }
    web.webViewClient = Client(this, tab)
    web.webChromeClient = Chrome(this, tab)
    web.setDownloadListener { url, agent, disposition, mime, _ -> download(tab, url, agent, disposition, mime) }
    web.setOnLongClickListener { onLongPress(tab, web) }
    return web
}

@SuppressLint("RequiresFeature")
private fun cookies(tab: Tab, web: WebView) = if (tab.private) WebViewCompat.getProfile(web).cookieManager else CookieManager.getInstance()

/** The site's scriptlets have to be in place before its own scripts run: register them for the page about to open. */
@SuppressLint("RequiresFeature")
fun prepare(tab: Tab, web: WebView, url: String) {
    tab.refused = ""
    tab.startScript?.remove(); tab.startScript = null
    if (!isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) return
    val script = Core.cosmetic(url)?.let { JSONObject(it).getString("script") }.orEmpty()
    val host = Uri.parse(url).host ?: return
    if (script.isNotEmpty()) tab.startScript = WebViewCompat.addDocumentStartJavaScript(web, "if (location.hostname === ${JSONObject.quote(host)}) { try {\n$script\n} catch (e) {} }", setOf("*"))
}

private class Client(val b: Browser, val tab: Tab) : WebViewClient() {
    override fun shouldInterceptRequest(web: WebView, r: WebResourceRequest): WebResourceResponse? {
        val url = r.url.toString(); val main = r.isForMainFrame
        if (main) { tab.page = url; Core.newPage(tab.id) }
        val h = r.requestHeaders
        val hit = Core.check(url, tab.page, h["Accept"].orEmpty(), r.method, if (main) 1 else 0, if (h["X-Requested-With"] == "XMLHttpRequest") 1 else 0, tab.id)
        if (hit == 0) return null
        val body = if (main) b.message("Xenon stopped this page", "It is on a list of sites that spread malware or steal passwords.") else ""
        return WebResourceResponse(if (main) "text/html" else "text/plain", "utf-8", 403, "Blocked", emptyMap(), ByteArrayInputStream(body.toByteArray()))
    }

    override fun shouldOverrideUrlLoading(web: WebView, r: WebResourceRequest): Boolean {
        val url = r.url.toString()
        if (r.url.scheme != "http" && r.url.scheme != "https") { if (r.isForMainFrame && r.hasGesture()) b.openOutside(url); return true }
        if (!r.isForMainFrame) return false
        if (Sync.isLink(url)) { Sync.pair(b, url); return true }
        if (b.needsTor(url)) return true
        if (url == tab.plain) r.url.host?.let { unencrypted += it }
        tab.plain = ""
        var to = Core.clean(url) ?: url
        if (mustUpgrade(r.url)) {
            val safe = "https" + to.removePrefix("http")
            // A secure page that sends you to its unencrypted self would go round in circles.
            if (r.isRedirect && tab.page == safe) { onlyHttp(web, safe, "${host(url)} only works without encryption."); return true }
            to = safe
        }
        prepare(tab, web, to)
        // Loading it anew also leaves out which site had the link.
        if (to == url && !(Store.on("max_privacy", false) && host(tab.url) != host(url) && !r.isRedirect)) return false
        web.loadUrl(to)
        return true
    }

    private fun onlyHttp(web: WebView, url: String, text: String) {
        tab.plain = "http" + url.removePrefix("https"); tab.refused = url
        web.loadDataWithBaseURL(url, b.message("This page did not open", text, tab.plain), "text/html", "utf-8", url)
    }

    override fun onPageStarted(web: WebView, url: String, icon: Bitmap?) { tab.url = url; tab.title = ""; tab.reader = 0; b.changed(tab) }

    override fun doUpdateVisitedHistory(web: WebView, url: String, reload: Boolean) {
        tab.url = url
        if (!tab.private && !reload && url.startsWith("http")) Store.visited(url, web.title.orEmpty())
        b.changed(tab); Tabs.save()
    }

    override fun onReceivedError(web: WebView, r: WebResourceRequest, e: WebResourceError) {
        if (!r.isForMainFrame) return
        val url = r.url.toString()
        val text = if (Tor.on) Core.torStatus().ifEmpty { "${host(url)} did not answer over Tor. Try again in a moment." } else when (e.errorCode) {
            ERROR_HOST_LOOKUP -> "There is no site called ${host(url)}, or your phone is offline."
            ERROR_CONNECT, ERROR_TIMEOUT, ERROR_IO -> "${host(url)} did not answer."
            ERROR_FAILED_SSL_HANDSHAKE -> "${host(url)} could not make a secure connection."
            else -> if ("SSL" in "${e.description}") "${host(url)} could not make a secure connection." else "${host(url)} could not be opened (${e.description.toString().removePrefix("net::")})."
        }
        // Typed addresses open over https. A few old sites only have http: going there is the user's decision.
        val plain = if (url.startsWith("https://") && !(Tor.on && Core.torStatus().isNotEmpty()) && e.errorCode != ERROR_HOST_LOOKUP) "http://" + url.removePrefix("https://") else null
        if (plain != null) return onlyHttp(web, url, text)
        tab.refused = url // no page, so nothing to call secure
        web.loadDataWithBaseURL(url, b.message("This page did not open", text), "text/html", "utf-8", url)
    }

    // Never continued: a wrong certificate means that someone else could be reading along.
    override fun onReceivedSslError(web: WebView, handler: SslErrorHandler, e: SslError) {
        handler.cancel()
        if (e.url == tab.page) tab.refused = e.url
        if (e.url == tab.page) web.loadDataWithBaseURL(e.url, b.message("This connection is not safe", "${host(e.url)} could not prove that it is the real site, so Xenon did not open it."), "text/html", "utf-8", e.url)
    }

    override fun onRenderProcessGone(web: WebView, d: RenderProcessGoneDetail): Boolean { b.crashed(tab); return true }
}

private class Chrome(val b: Browser, val tab: Tab) : WebChromeClient() {
    override fun onProgressChanged(web: WebView, p: Int) { tab.progress = p; b.changed(tab) }
    override fun onReceivedTitle(web: WebView, t: String?) {
        tab.title = t.orEmpty(); if (!tab.private) Store.retitle(tab.url, tab.title)
        b.changed(tab); Tabs.save()
    }
    override fun onCreateWindow(web: WebView, dialog: Boolean, gesture: Boolean, m: Message): Boolean {
        if (!gesture) return false
        val new = b.open("", tab.private, after = tab, blank = true)
        (m.obj as WebView.WebViewTransport).webView = new.web
        m.sendToTarget()
        return true
    }
    override fun onCloseWindow(web: WebView) = b.close(tab)
    override fun onShowCustomView(v: View, c: CustomViewCallback) = b.fullScreen(v, c)
    override fun onHideCustomView() = b.leaveFullScreen()
    override fun onShowFileChooser(web: WebView, c: ValueCallback<Array<Uri>>, p: FileChooserParams) = b.chooseFile(c, p)
    override fun onPermissionRequest(r: PermissionRequest) = b.askFor(r)
    override fun onGeolocationPermissionsShowPrompt(origin: String, c: GeolocationPermissions.Callback) = b.askForPlace(origin, c)
}

fun Browser.download(tab: Tab, url: String, agent: String, disposition: String?, mime: String?) {
    if (Tor.on) return say("Downloads would not go through Tor, so they are off here")
    if (!url.startsWith("http")) return say("This kind of file cannot be downloaded yet")
    val name = URLUtil.guessFileName(url, disposition, mime)
    val r = DownloadManager.Request(Uri.parse(url)).setMimeType(mime).setTitle(name).addRequestHeader("User-Agent", agent)
        .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED).setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name)
    tab.web?.let { cookies(tab, it).getCookie(url) }?.let { r.addRequestHeader("Cookie", it) }
    runCatching { getSystemService(DownloadManager::class.java).enqueue(r) }.onSuccess { say("Downloading $name") }.onFailure { say("The download could not start") }
}

/** A link for another app (mail, phone, maps): only after asking, and never into another app's insides. */
fun Browser.openOutside(url: String) {
    val i = runCatching { Intent.parseUri(url, Intent.URI_INTENT_SCHEME) }.getOrNull() ?: return
    i.addCategory(Intent.CATEGORY_BROWSABLE); i.component = null; i.selector = null; i.flags = Intent.FLAG_ACTIVITY_NEW_TASK
    ask(if (Tor.on) "Open this link in another app? It does not go through Tor there." else "Open this link in another app?", "Open") {
        runCatching { startActivity(i) }.onFailure { i.getStringExtra("browser_fallback_url")?.takeIf { it.startsWith("http") }?.let { go(it) } ?: say("No app can open this link") }
    }
}

/** Reader mode, with the desktop's own script. */
fun Browser.toggleReader(tab: Tab) {
    val web = tab.web ?: return
    if (tab.reader == 2) return web.evaluateJavascript("document.querySelector('html>xenon-reader')?.dispatchEvent(new CustomEvent('xenon',{detail:''}))", null)
    val prefs = JSONObject().put("theme", "auto").put("size", (19 * resources.configuration.fontScale).toInt().coerceIn(14, 32)).put("width", 1).put("sans", false)
        .put("dark", ui.dark).put("accent", if (ui.dark) "#98A2FF" else "#4A5AEF").put("still", ui.still)
    web.evaluateJavascript("(()=>{let module;${shared("Readability.js")}\nreturn (${shared("reader.js")})})()(t=>window['$KEY'](t),${JSONObject.quote(prefs.toString())})", null)
}

/** A script the phone shares with the desktop. */
fun Browser.shared(name: String) = assets.open("shared/$name").bufferedReader().use { it.readText() }
