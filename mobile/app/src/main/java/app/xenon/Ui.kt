package app.xenon

import android.content.Context
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.*
import android.graphics.drawable.*
import android.provider.Settings
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.*
import androidx.core.graphics.PathParser
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat

/** Icons are drawn from the same 16 x 16 line paths as on the desktop. */
object Icon {
    const val MENU = "M3.5 8h.01M8 8h.01M12.5 8h.01"
    const val BACK = "M10 3.5L5.5 8l4.5 4.5"
    const val FORWARD = "M6 3.5L10.5 8 6 12.5"
    const val RELOAD = "M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3h-3"
    const val CLOSE = "M4.5 4.5l7 7M11.5 4.5l-7 7"
    const val STAR = "M8 2.3l1.8 3.7 4 .6-2.9 2.8.7 4L8 11.5l-3.6 1.9.7-4L2.2 6.6l4-.6z"
    const val SHARE = "M8 9.5v-7M5.5 4.5L8 2l2.5 2.5M4.5 7.5h-1v6h9v-6h-1"
    const val PC = "M2.5 3.5h11v7h-11zM6 13h4M8 10.500v2.500"
    const val KEY = "M9 7a2.8 2.8 0 1 1-.01 0M7.900 8.600L3 13.500M4.500 12l1.500 1.500"
    const val PLUS = "M8 3.5v9M3.5 8h9"
    const val PRIVATE = "M2.5 8.5h11M4.5 8.5l1-4.5h5l1 4.5M6.5 11a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0M12.7 11a1.6 1.6 0 1 1-3.2 0a1.6 1.6 0 1 1 3.2 0"
    const val FIND = "M11 7a4 4 0 1 1-8 0a4 4 0 1 1 8 0M10 10l3.5 3.5"
    const val LISTEN = "M3 6.5h2.5L9 3.5v9L5.5 9.500H3zM11.300 6a3 3 0 0 1 0 4M12.800 4.200a5.500 5.500 0 0 1 0 7.600"
    const val READER = "M3 3.5h10M3 6.5h10M3 9.5h10M3 12.5h6"
    const val DARK = "M13 9.5A5.5 5.5 0 1 1 6.5 3a4.3 4.3 0 0 0 6.5 6.5z"
    const val SHIELD = "M8 2l5 2v4c0 3-2 5-5 6-3-1-5-3-5-6V4z"
    const val HISTORY = "M8 4.5V8l2.5 1.5M13.5 8a5.5 5.5 0 1 1-11 0a5.5 5.5 0 1 1 11 0"
    const val DOWNLOAD = "M8 2.5v7M5 7l3 3 3-3M3 13h10"
    const val SETTINGS = "M3 5h6M12 5h1M3 11h1M7 11h6M10.5 6.8a1.8 1.8 0 1 0 0-3.6a1.8 1.8 0 1 0 0 3.6M5.5 12.8a1.8 1.8 0 1 0 0-3.6a1.8 1.8 0 1 0 0 3.6"
    const val GLOBE = "M13.5 8a5.5 5.5 0 1 1-11 0a5.5 5.5 0 1 1 11 0M2.5 8h11M8 2.5c3 3.5 3 7.5 0 11M8 2.5c-3 3.5-3 7.5 0 11"
    const val TEXT = "M2.5 12l3-8 3 8M3.6 9.5h3.8M10 12l1.8-5 1.8 5M10.6 10.5h2.4"
}

class LineIcon(path: String, private val color: Int, private val size: Int, private val filled: Boolean = false) : Drawable() {
    private val shape = PathParser.createPathFromPathData(path)
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        this.color = this@LineIcon.color; style = if (filled) Paint.Style.FILL_AND_STROKE else Paint.Style.STROKE
        strokeWidth = if (path == Icon.MENU) 2.2f else 1.5f; strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND
    }
    override fun getIntrinsicWidth() = size
    override fun getIntrinsicHeight() = size
    override fun draw(c: Canvas) {
        c.save(); c.translate(bounds.left.toFloat(), bounds.top.toFloat()); c.scale(bounds.width() / 16f, bounds.height() / 16f)
        c.drawPath(shape, paint); c.restore()
    }
    override fun setAlpha(a: Int) { paint.alpha = a }
    override fun setColorFilter(f: ColorFilter?) { paint.colorFilter = f }
    @Deprecated("") override fun getOpacity() = PixelFormat.TRANSLUCENT
}

/** Colours and the few building blocks everything is made of. Text on these backgrounds has a contrast of 4.5:1 or more. */
class Ui(val c: Context, val private: Boolean = false) {
    val dark = private || c.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
    private fun pick(light: String, night: String, priv: String = night) = Color.parseColor(if (private) priv else if (dark) night else light)
    val bg = pick("#F3F3F6", "#17181C", "#1E1830")
    val card = pick("#FFFFFF", "#26282E", "#2E2646")
    val fg = pick("#16171C", "#EDEDF0")
    val muted = pick("#5E6170", "#A5A8B5", "#B9B2CE")
    val accent = pick("#4A5AEF", "#98A2FF", "#C3A9FF")
    val bad = pick("#C4262E", "#FF8A8F")
    val still = Settings.Global.getFloat(c.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f

    fun dp(v: Number) = (v.toFloat() * c.resources.displayMetrics.density + .5f).toInt()
    fun icon(path: String, color: Int = fg, size: Int = 22, filled: Boolean = false) = LineIcon(path, color, dp(size), filled)
    fun round(color: Int, radius: Number) = GradientDrawable().apply { setColor(color); cornerRadius = dp(radius).toFloat() }
    /** Pressed and focused feedback on top of `under`. */
    fun touch(under: Drawable?, radius: Number) = RippleDrawable(ColorStateList.valueOf(muted and 0xFFFFFF or 0x40000000), under, round(Color.WHITE, radius))

    fun text(s: CharSequence, size: Number = 16, color: Int = fg, bold: Boolean = false) = TextView(c).apply {
        text = s; setTextSize(TypedValue.COMPLEX_UNIT_SP, size.toFloat()); setTextColor(color)
        if (bold) typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
    }

    /** An icon as a button: 48 dp or more to hit, and always with a name for screen readers. */
    fun button(path: String, name: String, size: Int = 48, onClick: () -> Unit) = ImageButton(c).apply {
        setImageDrawable(icon(path)); scaleType = ImageView.ScaleType.CENTER; background = touch(null, size / 2)
        contentDescription = name; minimumWidth = dp(size); minimumHeight = dp(size); tooltipText = name
        setOnClickListener { onClick() }
    }

    /** A line of a list. `checked` makes it a switch. */
    fun row(title: String, sub: String? = null, path: String? = null, checked: Boolean? = null, end: View? = null, onClick: () -> Unit) = LinearLayout(c).apply {
        gravity = Gravity.CENTER_VERTICAL; minimumHeight = dp(56); setPadding(dp(16), dp(8), dp(if (end != null) 4 else 16), dp(8)); background = touch(null, 14)
        if (path != null) addView(ImageView(c).apply { setImageDrawable(icon(path)) }, LinearLayout.LayoutParams(dp(24), dp(24)).apply { marginEnd = dp(16) })
        addView(LinearLayout(c).apply {
            orientation = LinearLayout.VERTICAL
            addView(text(title).apply { maxLines = 2; ellipsize = TextUtils.TruncateAt.END })
            if (sub != null) addView(text(sub, 14, muted).apply { maxLines = 3; ellipsize = TextUtils.TruncateAt.END })
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        if (checked != null) addView(Switch(c).apply { isChecked = checked; isClickable = false; importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO })
        if (end != null) addView(end)
        setOnClickListener { onClick() }
        ViewCompat.setAccessibilityDelegate(this, object : AccessibilityDelegateCompat() {
            override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
                super.onInitializeAccessibilityNodeInfo(host, info)
                info.className = if (checked != null) "android.widget.Switch" else "android.widget.Button"
                if (checked != null) { info.isCheckable = true; info.isChecked = checked }
            }
        })
    }

    fun heading(s: String) = text(s, 20, bold = true).apply { setPadding(dp(16), dp(8), dp(16), dp(8)); ViewCompat.setAccessibilityHeading(this, true) }
}

/** The one kind of panel Xenon has: it comes up from the bottom, where the thumb is. */
class Sheet(private val host: FrameLayout, private val ui: Ui, name: String, private val closed: () -> Unit) {
    val list = LinearLayout(ui.c).apply { orientation = LinearLayout.VERTICAL }
    /** Stays put below the list. */
    val foot = LinearLayout(ui.c).apply { orientation = LinearLayout.VERTICAL }
    private val scrim = View(ui.c).apply { setBackgroundColor(0x80000000.toInt()); contentDescription = "Close"; setOnClickListener { close() } }
    private val panel = LinearLayout(ui.c).apply {
        orientation = LinearLayout.VERTICAL
        // Taps between the rows stay here. Not "clickable": screen readers would stop on it.
        @Suppress("ClickableViewAccessibility") setOnTouchListener { _, _ -> true }
        background = GradientDrawable().apply { setColor(ui.bg); val r = ui.dp(22).toFloat(); cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f) }
        addView(ScrollView(ui.c).apply { addView(list); isFillViewport = false }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, 1f))
        addView(foot)
        ViewCompat.setAccessibilityPaneTitle(this, name)
    }

    init {
        host.addView(scrim, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        host.addView(panel, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM).apply { topMargin = ui.dp(64) })
        ViewCompat.setOnApplyWindowInsetsListener(panel) { v, i ->
            val b = i.getInsets(androidx.core.view.WindowInsetsCompat.Type.systemBars() or androidx.core.view.WindowInsetsCompat.Type.ime() or androidx.core.view.WindowInsetsCompat.Type.displayCutout())
            v.setPadding(b.left + ui.dp(8), ui.dp(12), b.right + ui.dp(8), b.bottom + ui.dp(8)); i
        }
        ViewCompat.requestApplyInsets(panel)
        if (!ui.still) {
            scrim.alpha = 0f; scrim.animate().alpha(1f).duration = 160
            panel.translationY = ui.dp(80).toFloat(); panel.alpha = 0f; panel.animate().translationY(0f).alpha(1f).duration = 180
        }
    }

    fun close() { host.removeView(scrim); host.removeView(panel); closed() }
}
