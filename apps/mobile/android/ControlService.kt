// FlowKVM Remote: lets the PC's mouse and keyboard control this phone.
//
// An accessibility service (the user turns it on once: Settings → Accessibility → FlowKVM
// Remote). The app's Rust code forwards the PC's input to it as JSON over a loopback UDP socket
// (127.0.0.1:47819): it draws a pointer, turns clicks into taps, drags into swipes, the wheel
// into scrolling, and types into the focused field. Copied into the generated Android project
// by scripts/patch-android.mjs.
package dev.flowkvm.remote

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.DisplayMetrics
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import org.json.JSONObject
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import kotlin.concurrent.thread

class ControlService : AccessibilityService() {
    private val main = Handler(Looper.getMainLooper())
    private var socket: DatagramSocket? = null
    private var pointer: PointerView? = null
    private var x = 0f
    private var y = 0f
    private var shift = false
    private var ctrl = false

    // A press in progress: where it started, the path so far and when.
    private var down: Path? = null
    private var downX = 0f
    private var downY = 0f
    private var downAt = 0L
    private var moved = false

    override fun onServiceConnected() {
        super.onServiceConnected()
        showPointer()
        thread(name = "flowkvm-control", isDaemon = true) { listen() }
    }

    // The phone's notifications go to the app (which passes them to the PC you're using).
    private val notifier = java.util.concurrent.Executors.newSingleThreadExecutor()

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event?.eventType != AccessibilityEvent.TYPE_NOTIFICATION_STATE_CHANGED) return
        val pkg = event.packageName?.toString() ?: return
        if (pkg == packageName) return
        val n = event.parcelableData as? android.app.Notification ?: return
        val title = n.extras.getCharSequence(android.app.Notification.EXTRA_TITLE)?.toString() ?: ""
        val text = n.extras.getCharSequence(android.app.Notification.EXTRA_TEXT)?.toString() ?: ""
        if (title.isEmpty() && text.isEmpty()) return
        val app = try {
            packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString()
        } catch (e: Exception) {
            pkg
        }
        val m = JSONObject().put("t", "notify").put("app", app).put("title", title).put("body", text)
        val bytes = m.toString().toByteArray(Charsets.UTF_8)
        notifier.execute {
            try {
                DatagramSocket().use {
                    it.send(DatagramPacket(bytes, bytes.size, InetAddress.getByName("127.0.0.1"), NOTIFY_PORT))
                }
            } catch (e: Exception) {
            }
        }
    }
    override fun onInterrupt() {}

    override fun onDestroy() {
        socket?.close()
        pointer?.let { (getSystemService(WINDOW_SERVICE) as WindowManager).removeView(it) }
        super.onDestroy()
    }

    private fun screen(): Pair<Int, Int> {
        val wm = getSystemService(WINDOW_SERVICE) as WindowManager
        val b = wm.maximumWindowMetrics.bounds
        return Pair(b.width(), b.height())
    }

    private fun listen() {
        // IPv4 loopback explicitly: on Android getLoopbackAddress() is ::1, and the app sends to
        // 127.0.0.1.
        val s = DatagramSocket(PORT, InetAddress.getByName("127.0.0.1"))
        socket = s
        val buf = ByteArray(4096)
        while (!s.isClosed) {
            val p = DatagramPacket(buf, buf.size)
            try {
                s.receive(p)
            } catch (e: Exception) {
                break
            }
            val text = String(p.data, 0, p.length, Charsets.UTF_8)
            if (text == "ping") {
                // The app asks whether control is on, and the screen size.
                val (w, h) = screen()
                val reply = "pong $w $h".toByteArray()
                s.send(DatagramPacket(reply, reply.size, p.address, p.port))
                continue
            }
            try {
                val m = JSONObject(text)
                main.post { handle(m) }
            } catch (e: Exception) {
            }
        }
    }

    private fun handle(m: JSONObject) {
        when (m.optString("ctl")) {
            "m" -> moveTo(m.optDouble("x").toFloat(), m.optDouble("y").toFloat())
            "r" -> moveTo(x + m.optDouble("x").toFloat(), y + m.optDouble("y").toFloat())
            "b" -> button(m.optString("b"), m.optBoolean("d"))
            "w" -> wheel(m.optBoolean("v", true), m.optInt("d"))
            "k" -> key(m.optInt("p"), m.optInt("u"), m.optBoolean("up"))
            "away" -> {
                pointer?.visibility = View.INVISIBLE
                down = null
                shift = false
                ctrl = false
            }
        }
    }

    private fun moveTo(nx: Float, ny: Float) {
        val (w, h) = screen()
        x = nx.coerceIn(0f, (w - 1).toFloat())
        y = ny.coerceIn(0f, (h - 1).toFloat())
        pointer?.let {
            it.visibility = View.VISIBLE
            val lp = it.layoutParams as WindowManager.LayoutParams
            lp.x = x.toInt()
            lp.y = y.toInt()
            (getSystemService(WINDOW_SERVICE) as WindowManager).updateViewLayout(it, lp)
        }
        down?.let {
            it.lineTo(x, y)
            if (Math.abs(x - downX) + Math.abs(y - downY) > 12) moved = true
        }
    }

    private fun button(b: String, pressed: Boolean) {
        when (b) {
            "left" -> if (pressed) {
                down = Path().apply { moveTo(x, y) }
                downX = x
                downY = y
                downAt = SystemClock.uptimeMillis()
                moved = false
            } else {
                val path = down ?: return
                down = null
                val held = (SystemClock.uptimeMillis() - downAt).coerceIn(1, 4000)
                // A tap, a long press (held still), or a drag along the path.
                val duration = if (moved) held.coerceAtLeast(80) else if (held > 500) held else 50
                gesture(path, duration)
            }
            // Right button: back; middle: home (like a mouse on Android).
            "right" -> if (pressed) performGlobalAction(GLOBAL_ACTION_BACK)
            "middle" -> if (pressed) performGlobalAction(GLOBAL_ACTION_HOME)
            "back" -> if (pressed) performGlobalAction(GLOBAL_ACTION_BACK)
        }
    }

    private fun gesture(path: Path, duration: Long) {
        val stroke = GestureDescription.StrokeDescription(path, 0, duration)
        dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), null, null)
    }

    /// The wheel scrolls like a swipe: one notch (120) moves the content about 200 px.
    private fun wheel(vertical: Boolean, delta: Int) {
        if (delta == 0) return
        val dist = (delta / 120f * 200f).coerceIn(-900f, 900f)
        val (w, h) = screen()
        val sx = x.coerceIn(20f, w - 20f)
        val sy = y.coerceIn(20f, h - 20f)
        val path = Path().apply {
            moveTo(sx, sy)
            if (vertical) lineTo(sx, (sy + dist).coerceIn(1f, h - 1f))
            else lineTo((sx - dist).coerceIn(1f, w - 1f), sy)
        }
        gesture(path, 120)
    }

    private fun key(page: Int, usage: Int, up: Boolean) {
        if (page != 7) return
        when (usage) {
            0xE1, 0xE5 -> { shift = !up; return }
            0xE0, 0xE4 -> { ctrl = !up; return }
        }
        if (up) return
        when (usage) {
            0x29 -> performGlobalAction(GLOBAL_ACTION_BACK) // Esc
            0xE3, 0xE7 -> performGlobalAction(GLOBAL_ACTION_HOME) // Win / Cmd
            0x2A -> edit { t -> if (t.isEmpty()) t else t.substring(0, t.length - 1) } // Backspace
            0x28, 0x58 -> enter()
            else -> {
                if (ctrl && usage == 0x04) { selectAll(); return }
                val c = char(usage) ?: return
                edit { t -> t + c }
            }
        }
    }

    private fun focused(): AccessibilityNodeInfo? =
        rootInActiveWindow?.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)

    /// Change the text of the focused field.
    private fun edit(change: (String) -> String) {
        val n = focused() ?: return
        val now = if (n.isShowingHintText) "" else (n.text?.toString() ?: "")
        val args = Bundle()
        args.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, change(now))
        n.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)
    }

    private fun selectAll() {
        val n = focused() ?: return
        val len = n.text?.length ?: 0
        val args = Bundle()
        args.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, 0)
        args.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, len)
        n.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, args)
    }

    private fun enter() {
        val n = focused() ?: return
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            n.performAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_IME_ENTER.id)
        }
    }

    /// A key (USB HID usage, US layout) as the character it types.
    private fun char(u: Int): Char? {
        val letters = "abcdefghijklmnopqrstuvwxyz"
        val digits = "1234567890"
        val shiftedDigits = "!@#$%^&*()"
        return when (u) {
            in 0x04..0x1D -> letters[u - 0x04].let { if (shift) it.uppercaseChar() else it }
            in 0x1E..0x27 -> if (shift) shiftedDigits[u - 0x1E] else digits[u - 0x1E]
            0x2C -> ' '
            0x2D -> if (shift) '_' else '-'
            0x2E -> if (shift) '+' else '='
            0x2F -> if (shift) '{' else '['
            0x30 -> if (shift) '}' else ']'
            0x31 -> if (shift) '|' else '\\'
            0x33 -> if (shift) ':' else ';'
            0x34 -> if (shift) '"' else '\''
            0x35 -> if (shift) '~' else '`'
            0x36 -> if (shift) '<' else ','
            0x37 -> if (shift) '>' else '.'
            0x38 -> if (shift) '?' else '/'
            0x2B -> '\t'
            else -> null
        }
    }

    private fun showPointer() {
        val wm = getSystemService(WINDOW_SERVICE) as WindowManager
        val v = PointerView(this)
        val dm: DisplayMetrics = resources.displayMetrics
        val size = (28 * dm.density).toInt()
        val lp = WindowManager.LayoutParams(
            size,
            size,
            WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
                WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
            PixelFormat.TRANSLUCENT,
        )
        lp.gravity = Gravity.TOP or Gravity.START
        v.visibility = View.INVISIBLE
        wm.addView(v, lp)
        pointer = v
    }

    /// The pointer: an arrow like a mouse pointer, white with a dark outline.
    class PointerView(ctx: android.content.Context) : View(ctx) {
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE; style = Paint.Style.FILL }
        private val edge = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.BLACK
            style = Paint.Style.STROKE
            strokeWidth = 2f * resources.displayMetrics.density
        }

        override fun onDraw(c: Canvas) {
            val s = width.toFloat()
            val p = Path().apply {
                moveTo(2f, 2f)
                lineTo(2f, s * 0.82f)
                lineTo(s * 0.26f, s * 0.62f)
                lineTo(s * 0.42f, s * 0.96f)
                lineTo(s * 0.56f, s * 0.9f)
                lineTo(s * 0.41f, s * 0.57f)
                lineTo(s * 0.7f, s * 0.57f)
                close()
            }
            c.drawPath(p, fill)
            c.drawPath(p, edge)
        }
    }

    companion object {
        const val PORT = 47819
        const val NOTIFY_PORT = 47820
    }
}
