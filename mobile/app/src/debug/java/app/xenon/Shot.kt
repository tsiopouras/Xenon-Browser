package app.xenon

import android.app.Activity
import android.app.Application
import android.content.*
import android.database.Cursor
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.os.Bundle
import java.io.File

/**
 * Test builds only: `adb shell am broadcast -a app.xenon.SHOT -p app.xenon.browser` draws the window into
 * files/shot.png, for emulators without a graphics chip, whose own screenshots stay black.
 */
class Shot : ContentProvider(), Application.ActivityLifecycleCallbacks {
    private var top: Activity? = null

    override fun onCreate(): Boolean {
        val app = context!!.applicationContext as Application
        app.registerActivityLifecycleCallbacks(this)
        val r = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) {
                val v = top?.window?.decorView ?: return
                val b = Bitmap.createBitmap(v.width, v.height, Bitmap.Config.ARGB_8888)
                v.draw(Canvas(b))
                val tmp = File(c.filesDir, "shot.tmp")
                tmp.outputStream().use { b.compress(Bitmap.CompressFormat.PNG, 90, it) }
                tmp.renameTo(File(c.filesDir, "shot.png"))
            }
        }
        if (android.os.Build.VERSION.SDK_INT >= 33) app.registerReceiver(r, IntentFilter("app.xenon.SHOT"), Context.RECEIVER_EXPORTED)
        else @Suppress("UnspecifiedRegisterReceiverFlag") app.registerReceiver(r, IntentFilter("app.xenon.SHOT"))
        return true
    }

    override fun onActivityResumed(a: Activity) { top = a }
    override fun onActivityCreated(a: Activity, b: Bundle?) = Unit
    override fun onActivityStarted(a: Activity) = Unit
    override fun onActivityPaused(a: Activity) = Unit
    override fun onActivityStopped(a: Activity) = Unit
    override fun onActivitySaveInstanceState(a: Activity, b: Bundle) = Unit
    override fun onActivityDestroyed(a: Activity) { if (top === a) top = null }
    override fun query(u: Uri, p: Array<String>?, s: String?, a: Array<String>?, o: String?): Cursor? = null
    override fun getType(u: Uri): String? = null
    override fun insert(u: Uri, v: ContentValues?): Uri? = null
    override fun delete(u: Uri, s: String?, a: Array<String>?) = 0
    override fun update(u: Uri, v: ContentValues?, s: String?, a: Array<String>?) = 0
}
