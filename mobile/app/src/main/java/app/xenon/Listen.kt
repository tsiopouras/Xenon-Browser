package app.xenon

import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import org.json.JSONArray
import org.json.JSONObject

/**
 * "Listen": the desktop's own script (pages/listen.js) finds the article, shows the bar and marks the sentence it is at.
 * WebView has no voices for pages, so the script gets a stand-in for the browser's speech that speaks through Android's.
 */
class Listen(private val b: Browser) {
    private var tts: TextToSpeech? = null
    private var tab: Tab? = null

    private val shim = """(key, voices) => {
  let id = 0, now = null;
  const say = o => window[key](JSON.stringify(o), 'listen');
  const speech = {speaking: false, getVoices: () => voices, addEventListener() {}, removeEventListener() {},
    speak(u) { speech.speaking = true; now = u; say({id: ++id, text: u.text, rate: u.rate, voice: u.voice?.voiceURI || ''}); },
    cancel() { if (speech.speaking) { speech.speaking = false; id++; say({hush: 1}); } }};
  Object.defineProperty(window, key + 'said', {configurable: true, value: (n, ok) => { if (n !== id) return; speech.speaking = false; ok ? now.onend?.() : now.onerror?.({error: 'failed'}); }});
  return speech;
}"""

    fun toggle(t: Tab) {
        val old = tts
        if (old != null) return run(t, old)
        // Starting the voices takes a moment, once.
        var new: TextToSpeech? = null
        new = TextToSpeech(b) { status ->
            b.runOnUiThread {
                val it = new
                if (status != TextToSpeech.SUCCESS || it == null) return@runOnUiThread b.say("This phone has no voice installed")
                it.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                    override fun onStart(id: String) = Unit
                    override fun onDone(id: String) = said(id, true)
                    @Deprecated("") override fun onError(id: String) = said(id, false)
                })
                tts = it
                run(t, it)
            }
        }
    }

    private fun said(id: String, ok: Boolean) = b.runOnUiThread { tab?.web?.evaluateJavascript("window['${KEY}said']?.($id,$ok)", null) }

    private fun run(t: Tab, tts: TextToSpeech) {
        val web = t.web ?: return
        tab = t
        val voices = JSONArray()
        // Only voices that are on the phone: the others would send the text to a server.
        runCatching { tts.voices }.getOrNull().orEmpty().filter { !it.isNetworkConnectionRequired && TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED !in it.features.orEmpty() }
            .sortedBy { it.name }.groupBy { it.locale }.forEach { (where, all) ->
                all.forEachIndexed { i, v -> voices.put(JSONObject().put("name", "${where.displayCountry.ifEmpty { where.displayLanguage }} ${i + 1}").put("lang", where.toLanguageTag()).put("voiceURI", v.name).put("localService", true).put("default", v.name == tts.defaultVoice?.name)) }
            }
        val prefs = JSONObject().put("rate", Store.listenRate).put("voice", Store.listenVoice).put("lang", "").put("dark", b.ui.dark).put("accent", if (b.ui.dark) "#7B86F5" else "#4A5AEF").put("still", b.ui.still)
        val js = b.shared("listen.js").replace("window.speechSynthesis", "XENON_SPEECH").replace("new SpeechSynthesisUtterance(", "new XENON_UTTERANCE(")
        web.evaluateJavascript("(()=>{let module;const XENON_SPEECH=($shim)('$KEY',$voices),XENON_UTTERANCE=class{constructor(t){this.text=t}};${b.shared("Readability.js")}\nreturn ($js)})()(t=>window['$KEY'](t,'listen'),${JSONObject.quote(prefs.toString())})", null)
    }

    /** From the page: something to say, or what listen.js tells on the desktop. */
    fun on(text: String) {
        when {
            text == "none" -> return b.say("Nothing to read on this page")
            text == "failed" -> return b.say("The voice of this phone did not answer")
            text.startsWith("novoice") -> return b.say("No voice for this language on this phone")
        }
        val o = runCatching { JSONObject(text) }.getOrNull() ?: return
        val tts = tts ?: return
        when {
            o.has("hush") -> tts.stop()
            o.has("text") -> {
                tts.setSpeechRate(o.optDouble("rate", 1.0).toFloat().coerceIn(.5f, 3f))
                runCatching { tts.voices }.getOrNull()?.find { it.name == o.optString("voice") }?.let { tts.voice = it }
                tts.speak(o.getString("text").take(TextToSpeech.getMaxSpeechInputLength()), TextToSpeech.QUEUE_FLUSH, null, o.getInt("id").toString())
            }
            o.has("rate") -> { Store.listenRate = o.optDouble("rate", 1.0).toFloat().coerceIn(.5f, 3f); if (tab?.private == false) Store.listenVoice = o.optString("voice").take(200) }
        }
    }

    fun end() { tts?.shutdown(); tts = null }
}
