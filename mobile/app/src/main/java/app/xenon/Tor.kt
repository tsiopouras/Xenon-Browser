package app.xenon

import android.annotation.SuppressLint
import android.webkit.WebView
import androidx.webkit.*
import java.io.File

/**
 * Tor, as a mode of the whole app: Android's web view has one proxy for everything, not one per tab. While it is on, only Tor
 * tabs are loaded, in storage of their own, and every connection of a page goes to Arti (the Tor Project's client in Rust) or
 * nowhere: there is no rule that would let it out directly.
 */
@SuppressLint("RequiresFeature")
object Tor {
    var on = false; private set
    val possible get() = canPrivate && WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)

    fun enter(b: Browser, url: String = "") {
        if (on) { b.open(url, true); return }
        if (!possible) return b.say("Tor needs a newer Android System WebView")
        // Nothing of the normal tabs may run on; private ones end, because their pages were opened without Tor.
        Tabs.all.filter { it.private }.toList().forEach(b::close); Tabs.all.forEach(b::unload)
        val port = Core.torStart(File(b.applicationInfo.nativeLibraryDir, "libarti.so").path, File(b.filesDir, "tor").path)
        if (port == 0) { b.say("Tor could not start"); return b.home() }
        val rules = ProxyConfig.Builder().addProxyRule("socks://127.0.0.1:$port").removeImplicitRules().build()
        ProxyController.getInstance().setProxyOverride(rules, { it.run() }) { b.runOnUiThread { on = true; b.open(url, true) } }
    }

    fun leave(b: Browser) {
        if (!on) return
        b.closeTor()
        // Only once no Tor page is left does the way out open again.
        ProxyController.getInstance().clearProxyOverride({ it.run() }) { b.runOnUiThread { on = false; Core.torStop(); b.home() } }
    }
}

/** Ways past the proxy that a page could ask for: calls between browsers, and looking up addresses ahead of time. */
const val TOR_JS = """for (const n of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'RTCSessionDescription', 'RTCIceCandidate', 'WebTransport']) delete window[n];
(() => { const m = document.createElement('meta'); m.httpEquiv = 'x-dns-prefetch-control'; m.content = 'off'; const put = () => (document.head || document.documentElement).prepend(m); document.documentElement ? put() : new MutationObserver((_, o) => { if (document.documentElement) { o.disconnect(); put(); } }).observe(document, {childList: true}); })();
"""
const val DUCK = "https://duckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion/?q="
