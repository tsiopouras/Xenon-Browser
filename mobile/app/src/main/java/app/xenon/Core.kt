package app.xenon

/** The Rust side (mobile/core): the same ad blocker as Xenon on the desktop. */
object Core {
    init { System.loadLibrary("xenon") }

    @JvmStatic external fun start(bundled: String, updated: String, options: String)
    @JvmStatic external fun options(options: String)
    /** 0 = let it through. */
    @JvmStatic external fun check(url: String, page: String, accept: String, method: String, mainFrame: Int, xhr: Int, tab: Int): Int
    @JvmStatic external fun cosmetic(url: String): String?
    @JvmStatic external fun generic(found: String): String
    @JvmStatic external fun clean(url: String): String?
    @JvmStatic external fun blocked(tab: Int): Int
    @JvmStatic external fun newPage(tab: Int)
    /** One question to the paired PC; waits for the network. {"answer", "at"} or {"error"}. */
    @JvmStatic external fun exchange(at: String, key: String, question: String): String
    /** What a pairing code opened -> {"at", "key"}. */
    @JvmStatic external fun pairing(link: String): String?
    /** The port of Tor's proxy, or 0. */
    @JvmStatic external fun torStart(exe: String, data: String): Int
    /** Empty when connected. */
    @JvmStatic external fun torStatus(): String
    @JvmStatic external fun torStop()
    /** The sign-in code for a two-step key, now. */
    @JvmStatic external fun code(key: String): String?
}
