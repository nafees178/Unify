package org.unify.app.input

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.Rect
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import android.util.DisplayMetrics
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Opt-in AccessibilityService powering interactive screen mirroring and
 * Multi-Screen Connect / Universal Control floating cursor control.
 *
 * Uses `TYPE_ACCESSIBILITY_OVERLAY` (requires NO separate `SYSTEM_ALERT_WINDOW`
 * permission), strictly opt-in in Android Settings -> Accessibility, never bypasses
 * lock screens, biometrics, or protected `FLAG_SECURE` surfaces, and can be
 * revoked at any time.
 */
class UnifyAccessibilityService : AccessibilityService() {
    private val mainHandler = Handler(Looper.getMainLooper())
    private var windowManager: WindowManager? = null
    private var cursorView: VirtualCursorView? = null
    private var cursorParams: WindowManager.LayoutParams? = null
    private var overlayAttached = false
    private var screenReceiverRegistered = false

    @Volatile private var cursorX = 0f
    @Volatile private var cursorY = 0f
    @Volatile private var cachedScreenW = 0
    @Volatile private var cachedScreenH = 0
    private val moveRenderQueued = java.util.concurrent.atomic.AtomicBoolean(false)
    @Volatile private var dragStartX = 0f
    @Volatile private var dragStartY = 0f
    @Volatile private var lastDragX = 0f
    @Volatile private var lastDragY = 0f
    @Volatile private var activeStroke: GestureDescription.StrokeDescription? = null
    @Volatile private var lastSetText: String? = null
    @Volatile private var lastSetTextAtMs: Long = 0L
    @Volatile private var lastSetWindowId: Int = -1
    @Volatile private var enteredEdge = "left"
    @Volatile private var activeDragCancelled = false
    @Volatile private var isDragging = false
    @Volatile private var dragStartedAtMs = 0L

    private fun cancelActiveDrag(reason: String) {
        val hadStroke = activeStroke != null
        val prevStroke = activeStroke
        activeStroke = null
        val wasDragging = isDragging
        isDragging = false
        dragStartedAtMs = 0L
        activeDragCancelled = true
        if (prevStroke != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val (w, h) = screenSize()
            val endX = cursorX.coerceIn(1f, (w - 2).coerceAtLeast(1).toFloat())
            val endY = cursorY.coerceIn(1f, (h - 2).coerceAtLeast(1).toFloat())
            val fin = Path().apply {
                moveTo(lastDragX.coerceIn(1f, (w - 2).coerceAtLeast(1).toFloat()), lastDragY.coerceIn(1f, (h - 2).coerceAtLeast(1).toFloat()))
                lineTo(endX, endY)
            }
            runCatching {
                val endStroke = prevStroke.continueStroke(fin, 0L, 12L, false)
                dispatchGesture(GestureDescription.Builder().addStroke(endStroke).build(), null, mainHandler)
            }
        }
        if (hadStroke || wasDragging) {
            Log.i("UnifyEdge", "Cleared active drag ($reason)")
        }
    }

    private val idleHideRunnable = Runnable {
        hideCursorOverlay()
    }

    private val screenOffReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action == Intent.ACTION_SCREEN_OFF) {
                cancelActiveDrag("screen_off")
                hideCursorOverlay()
            }
        }
    }

    override fun onServiceConnected() {
        super.onServiceConnected()
        windowManager = getSystemService(Context.WINDOW_SERVICE) as? WindowManager
        registerScreenOffReceiver()
        instance = this
        _enabled.value = true
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) = Unit

    override fun onInterrupt() {
        cancelActiveDrag("interrupt")
        removeCursorOverlay()
    }

    override fun onUnbind(intent: Intent?): Boolean {
        teardownOverlayAndReceiver()
        instance = null
        _enabled.value = false
        return super.onUnbind(intent)
    }

    override fun onDestroy() {
        teardownOverlayAndReceiver()
        instance = null
        _enabled.value = false
        super.onDestroy()
    }

    private fun registerScreenOffReceiver() {
        if (screenReceiverRegistered) return
        val filter = IntentFilter(Intent.ACTION_SCREEN_OFF)
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                registerReceiver(screenOffReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
            } else {
                registerReceiver(screenOffReceiver, filter)
            }
            screenReceiverRegistered = true
        }
    }

    private fun teardownOverlayAndReceiver() {
        cancelActiveDrag("teardown")
        mainHandler.removeCallbacks(idleHideRunnable)
        removeCursorOverlay()
        if (screenReceiverRegistered) {
            runCatching { unregisterReceiver(screenOffReceiver) }
            screenReceiverRegistered = false
        }
    }

    private fun runOnMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            block()
        } else {
            mainHandler.post(block)
        }
    }

    private fun screenSize(refresh: Boolean = false): Pair<Int, Int> {
        if (!refresh && cachedScreenW > 0 && cachedScreenH > 0) {
            return cachedScreenW to cachedScreenH
        }
        val wm = windowManager ?: (getSystemService(Context.WINDOW_SERVICE) as? WindowManager)
        if (wm != null) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val bounds: Rect = wm.maximumWindowMetrics.bounds
                if (bounds.width() > 0 && bounds.height() > 0) {
                    cachedScreenW = bounds.width()
                    cachedScreenH = bounds.height()
                    return cachedScreenW to cachedScreenH
                }
            } else {
                @Suppress("DEPRECATION")
                val dm = DisplayMetrics().also { wm.defaultDisplay?.getRealMetrics(it) }
                if (dm.widthPixels > 0 && dm.heightPixels > 0) {
                    cachedScreenW = dm.widthPixels
                    cachedScreenH = dm.heightPixels
                    return cachedScreenW to cachedScreenH
                }
            }
        }
        val dm = resources.displayMetrics
        cachedScreenW = dm.widthPixels.coerceAtLeast(1)
        cachedScreenH = dm.heightPixels.coerceAtLeast(1)
        return cachedScreenW to cachedScreenH
    }

    override fun onConfigurationChanged(newConfig: android.content.res.Configuration) {
        super.onConfigurationChanged(newConfig)
        screenSize(refresh = true)
    }

    private fun isDeviceInteractiveAndUnlocked(): Boolean {
        val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager
        if (pm != null && !pm.isInteractive) return false
        val km = getSystemService(Context.KEYGUARD_SERVICE) as? KeyguardManager
        if (km != null && km.isKeyguardLocked) return false
        return true
    }

    private fun ensureCursorOverlay(): Boolean {
        if (!isDeviceInteractiveAndUnlocked()) {
            hideCursorOverlay()
            return false
        }
        val wm = windowManager ?: (getSystemService(Context.WINDOW_SERVICE) as? WindowManager)?.also {
            windowManager = it
        } ?: return false

        if (overlayAttached && cursorView != null && cursorParams != null) {
            return true
        }

        val view = cursorView ?: VirtualCursorView(this).also { cursorView = it }
        val sizePx = view.overlaySizePx
        val lp = WindowManager.LayoutParams(
            sizePx,
            sizePx,
            WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = (cursorX - view.hotspotX).roundToInt()
            y = (cursorY - view.hotspotY).roundToInt()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                fitInsetsTypes = 0
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }

        return runCatching {
            wm.addView(view, lp)
            cursorParams = lp
            overlayAttached = true
            view.visibility = View.VISIBLE
            Log.i("UnifyEdge", "Floating cursor overlay attached (${lp.x},${lp.y})")
            true
        }.getOrElse { err ->
            Log.e("UnifyEdge", "Failed to attach floating cursor overlay", err)
            overlayAttached = false
            false
        }
    }

    private fun updateCursorOverlayPosition(triggerPulse: Boolean = false) {
        val view = cursorView ?: return
        val lp = cursorParams ?: return
        val wm = windowManager ?: return
        if (!overlayAttached) return
        val nextX = (cursorX - view.hotspotX).roundToInt()
        val nextY = (cursorY - view.hotspotY).roundToInt()
        val wasHidden = view.visibility != View.VISIBLE
        if (wasHidden) view.visibility = View.VISIBLE
        if (triggerPulse) {
            view.triggerClickPulse()
        }
        if (wasHidden || lp.x != nextX || lp.y != nextY) {
            lp.x = nextX
            lp.y = nextY
            runCatching {
                wm.updateViewLayout(view, lp)
            }.onFailure {
                overlayAttached = false
            }
        }
    }

    private fun rescheduleIdleHide() {
        mainHandler.removeCallbacks(idleHideRunnable)
        mainHandler.postDelayed(idleHideRunnable, IDLE_HIDE_MS)
    }

    private fun hideCursorOverlay() {
        runOnMain {
            mainHandler.removeCallbacks(idleHideRunnable)
            cursorView?.visibility = View.GONE
        }
    }

    private fun removeCursorOverlay() {
        runOnMain {
            mainHandler.removeCallbacks(idleHideRunnable)
            val view = cursorView
            val wm = windowManager
            if (overlayAttached && view != null && wm != null) {
                runCatching { wm.removeViewImmediate(view) }
            }
            overlayAttached = false
            cursorView = null
            cursorParams = null
        }
    }

    private fun showEdgeEnter(edge: String, normY: Int): Boolean {
        if (!isDeviceInteractiveAndUnlocked()) return false
        val normalizedEdge = edge.trim().lowercase().ifEmpty { "left" }
        val (w, h) = screenSize(refresh = true)
        val ratio = (normY.coerceIn(0, 1000)) / 1000f
        val edgeInset = TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            6f,
            resources.displayMetrics,
        ).coerceAtLeast(4f)

        val (startX, startY) = when (normalizedEdge) {
            // Mirror the PC edge onto the facing edge of this device (Universal Control physics):
            // leaving PC's top enters this device's bottom, leaving PC's right enters this device's left, etc.
            "right" -> edgeInset to (ratio * (h - 1))
            "left" -> (w - edgeInset) to (ratio * (h - 1))
            "top" -> (ratio * (w - 1)) to (h - edgeInset)
            "bottom" -> (ratio * (w - 1)) to edgeInset
            else -> edgeInset to (ratio * (h - 1))
        }
        enteredEdge = normalizedEdge
        cursorX = startX.coerceIn(1f, (w - 2).coerceAtLeast(1).toFloat())
        cursorY = startY.coerceIn(1f, (h - 2).coerceAtLeast(1).toFloat())
        cancelActiveDrag("edge_enter")
        activeDragCancelled = false
        Log.i("UnifyEdge", "edge_enter=$normalizedEdge norm=$normY -> (${cursorX.toInt()},${cursorY.toInt()}) in ${w}x${h}")

        var shown = true
        runOnMain {
            if (ensureCursorOverlay()) {
                updateCursorOverlayPosition(triggerPulse = false)
                rescheduleIdleHide()
            } else {
                shown = false
            }
        }
        return shown
    }

    private fun hideEdgeLeave() {
        cancelActiveDrag("edge_leave")
        hideCursorOverlay()
    }

    private fun moveVirtualCursor(dx: Int, dy: Int): Boolean {
        val (w, h) = screenSize()
        cursorX = (cursorX + dx).coerceIn(1f, (w - 2).coerceAtLeast(1).toFloat())
        cursorY = (cursorY + dy).coerceIn(1f, (h - 2).coerceAtLeast(1).toFloat())
        // Auto-release stale drag if left_up was dropped on network or app switch.
        if (isDragging && dragStartedAtMs > 0L && (SystemClock.elapsedRealtime() - dragStartedAtMs) > 20_000L) {
            cancelActiveDrag("watchdog_20s")
        }
        // Live continuous drag stroke (API 26+): icons/scrolls/shades follow the cursor in real time!
        if (isDragging && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val prevStroke = activeStroke
            val nx = cursorX.coerceIn(1f, (w - 2).coerceAtLeast(1).toFloat())
            val ny = cursorY.coerceIn(1f, (h - 2).coerceAtLeast(1).toFloat())
            val dist = kotlin.math.hypot(nx - lastDragX, ny - lastDragY)
            if (prevStroke != null && dist >= 4f) {
                val seg = Path().apply {
                    moveTo(lastDragX, lastDragY)
                    lineTo(nx, ny)
                }
                lastDragX = nx
                lastDragY = ny
                runCatching {
                    val nextStroke = prevStroke.continueStroke(seg, 0L, 18L, true)
                    activeStroke = nextStroke
                    dispatchGesture(
                        GestureDescription.Builder().addStroke(nextStroke).build(),
                        object : GestureResultCallback() {
                            override fun onCancelled(gestureDescription: GestureDescription?) {
                                if (activeStroke === nextStroke) {
                                    activeStroke = null
                                    isDragging = false
                                    dragStartedAtMs = 0L
                                }
                            }
                        },
                        mainHandler,
                    )
                }.onFailure {
                    activeStroke = null
                    isDragging = false
                    dragStartedAtMs = 0L
                }
            }
        }
        // Coalesce high-frequency moves onto a single Main-thread frame update.
        if (moveRenderQueued.compareAndSet(false, true)) {
            mainHandler.post {
                moveRenderQueued.set(false)
                if (ensureCursorOverlay()) {
                    updateCursorOverlayPosition(triggerPulse = false)
                    rescheduleIdleHide()
                }
            }
        }
        return true
    }

    private fun performCursorTap(longPress: Boolean): Boolean {
        if (!isDeviceInteractiveAndUnlocked()) return false
        val (w, h) = screenSize()
        val x = cursorX.coerceIn(1f, (w - 2).coerceAtLeast(1).toFloat())
        val y = cursorY.coerceIn(1f, (h - 2).coerceAtLeast(1).toFloat())
        runOnMain {
            if (ensureCursorOverlay()) {
                updateCursorOverlayPosition(triggerPulse = true)
                rescheduleIdleHide()
            }
        }
        val path = Path().apply { moveTo(x, y) }
        val durationMs = if (longPress) 520L else 35L
        val stroke = GestureDescription.StrokeDescription(path, 0L, durationMs)
        return dispatchGesture(
            GestureDescription.Builder().addStroke(stroke).build(),
            object : GestureResultCallback() {
                override fun onCancelled(gestureDescription: GestureDescription?) {
                    Log.w("UnifyEdge", "cursor_tap cancelled at (${x.toInt()},${y.toInt()}) long=$longPress")
                }
            },
            mainHandler,
        )
    }

    private fun performCursorDoubleTap(): Boolean {
        if (!isDeviceInteractiveAndUnlocked()) return false
        val (w, h) = screenSize()
        val x = cursorX.coerceIn(1f, (w - 2).coerceAtLeast(1).toFloat())
        val y = cursorY.coerceIn(1f, (h - 2).coerceAtLeast(1).toFloat())
        val p1 = Path().apply { moveTo(x, y) }
        val p2 = Path().apply { moveTo(x, y) }
        val g = GestureDescription.Builder()
            .addStroke(GestureDescription.StrokeDescription(p1, 0L, 35L))
            .addStroke(GestureDescription.StrokeDescription(p2, 85L, 35L))
            .build()
        return dispatchGesture(g, null, mainHandler)
    }

    private fun performCursorScroll(dy: Int): Boolean {
        if (!isDeviceInteractiveAndUnlocked()) return false
        val (w, h) = screenSize()
        val startX = cursorX.coerceIn(40f, (w - 40).coerceAtLeast(41).toFloat())
        val startY = cursorY.coerceIn(60f, (h - 60).coerceAtLeast(61).toFloat())
        val rawTravel = dy * 2.2f
        val minTravel = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, 48f, resources.displayMetrics)
        val signedTravel = when {
            dy == 0 -> 0f
            abs(rawTravel) < minTravel -> if (dy > 0) minTravel else -minTravel
            else -> rawTravel.coerceIn(-h * 0.45f, h * 0.45f)
        }
        if (signedTravel == 0f) return true
        val endY = (startY + signedTravel).coerceIn(24f, (h - 24).coerceAtLeast(25).toFloat())
        runOnMain {
            if (ensureCursorOverlay()) {
                updateCursorOverlayPosition(triggerPulse = false)
                rescheduleIdleHide()
            }
        }
        val path = Path().apply {
            moveTo(startX, startY)
            lineTo(startX, endY)
        }
        val stroke = GestureDescription.StrokeDescription(path, 0L, 180L)
        return dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), null, null)
    }

    private fun performNormalizedTap(nx: Int, ny: Int, longPress: Boolean = false): Boolean {
        val (w, h) = screenSize()
        val x = (nx.coerceIn(0, 1000) / 1000f) * w
        val y = (ny.coerceIn(0, 1000) / 1000f) * h
        val path = Path().apply { moveTo(x, y) }
        val stroke = GestureDescription.StrokeDescription(path, 0L, if (longPress) 540L else 40L)
        return dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), null, mainHandler)
    }

    private fun performScroll(dx: Int, dy: Int): Boolean {
        val (w, h) = screenSize()
        val cx = w * 0.5f
        val cy = h * 0.5f
        val endX = (cx + dx * 2f).coerceIn(40f, (w - 40).coerceAtLeast(41).toFloat())
        val endY = (cy + dy * 2f).coerceIn(40f, (h - 40).coerceAtLeast(41).toFloat())
        val path = Path().apply {
            moveTo(cx, cy)
            lineTo(endX, endY)
        }
        val stroke = GestureDescription.StrokeDescription(path, 0L, 180L)
        return dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), null, null)
    }

    private fun performNormalizedSwipe(x1n: Int, y1n: Int, x2n: Int, y2n: Int): Boolean {
        val (w, h) = screenSize()
        val x1 = (x1n.coerceIn(0, 1000) / 1000f) * w
        val y1 = (y1n.coerceIn(0, 1000) / 1000f) * h
        val x2 = (x2n.coerceIn(0, 1000) / 1000f) * w
        val y2 = (y2n.coerceIn(0, 1000) / 1000f) * h
        val path = Path().apply {
            moveTo(x1, y1)
            lineTo(x2, y2)
        }
        val stroke = GestureDescription.StrokeDescription(path, 0L, 180L)
        return dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), null, null)
    }

    private fun findFirstEditable(node: AccessibilityNodeInfo?): AccessibilityNodeInfo? {
        if (node == null) return null
        if (node.isEditable && node.isEnabled) return node
        for (i in 0 until node.childCount) {
            findFirstEditable(node.getChild(i))?.let { return it }
        }
        return null
    }

    private fun focusedEditable(): AccessibilityNodeInfo? {
        val root = rootInActiveWindow ?: return null
        return root.findFocus(AccessibilityNodeInfo.FOCUS_INPUT) ?: findFirstEditable(root)
    }

    private fun setTextAndMoveCursorToEnd(target: AccessibilityNodeInfo, updated: String, selectionIndex: Int): Boolean {
        val args = Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, updated)
        }
        val ok = target.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)
        if (ok) {
            val selArgs = Bundle().apply {
                val pos = selectionIndex.coerceIn(0, updated.length)
                putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, pos)
                putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, pos)
            }
            target.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, selArgs)
        }
        return ok
    }

    private fun editableText(target: AccessibilityNodeInfo): String {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && target.isShowingHintText) {
            return ""
        }
        return target.text?.toString().orEmpty()
    }

    private fun currentEditableText(target: AccessibilityNodeInfo): String {
        runCatching { target.refresh() }
        val raw = editableText(target)
        val now = SystemClock.elapsedRealtime()
        val cached = lastSetText
        if (cached != null && target.windowId == lastSetWindowId && (now - lastSetTextAtMs) < 500L) {
            // Avoid ColorOS/OEM stale AccessibilityNodeInfo text bouncing back during rapid edits.
            if (raw.isEmpty() && cached.isNotEmpty()) return cached
            if (raw.length > cached.length && raw.startsWith(cached.take(1))) return cached
            if (raw.length < cached.length && cached.startsWith(raw)) return cached
        }
        return raw
    }

    private fun performSetText(text: String): Boolean {
        val target = focusedEditable() ?: run {
            Log.w("UnifyEdge", "cursor_text='$text' no focused editable")
            return false
        }
        val current = currentEditableText(target)
        val updated = current + text
        val ok = setTextAndMoveCursorToEnd(target, updated, updated.length)
        if (ok) {
            lastSetText = updated
            lastSetTextAtMs = SystemClock.elapsedRealtime()
            lastSetWindowId = target.windowId
        }
        Log.i("UnifyEdge", "cursor_text='$text' len ${current.length}->${updated.length} ok=$ok")
        return ok
    }

    private fun performCursorKey(name: String): Pair<Boolean, String> {
        return when (name.trim().lowercase()) {
            "back", "esc", "escape" ->
                performGlobalAction(GLOBAL_ACTION_BACK) to "Back dispatched"
            "home" ->
                performGlobalAction(GLOBAL_ACTION_HOME) to "Home dispatched"
            "recents" ->
                performGlobalAction(GLOBAL_ACTION_RECENTS) to "Recents dispatched"
            "space" ->
                performSetText(" ") to "Space entered"
            "ctrl+a" -> {
                val target = focusedEditable() ?: return false to "Focus a text field on Android first."
                runCatching { target.refresh() }
                val len = editableText(target).length
                val selArgs = Bundle().apply {
                    putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, 0)
                    putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, len)
                }
                target.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, selArgs) to "Selected all"
            }
            "ctrl+c" -> {
                val target = focusedEditable() ?: return false to "Focus a text field on Android first."
                target.performAction(AccessibilityNodeInfo.ACTION_COPY) to "Copied selection"
            }
            "ctrl+x" -> {
                val target = focusedEditable() ?: return false to "Focus a text field on Android first."
                target.performAction(AccessibilityNodeInfo.ACTION_CUT) to "Cut selection"
            }
            "ctrl+v" -> {
                val target = focusedEditable() ?: return false to "Focus a text field on Android first."
                target.performAction(AccessibilityNodeInfo.ACTION_PASTE) to "Pasted"
            }
            "left" -> {
                val target = focusedEditable() ?: return false to "Focus a text field on Android first."
                runCatching { target.refresh() }
                val cur = editableText(target)
                val pos = (target.textSelectionStart.takeIf { it >= 0 } ?: cur.length).coerceIn(0, cur.length)
                val next = if (pos > 0) cur.offsetByCodePoints(pos, -1) else 0
                val selArgs = Bundle().apply {
                    putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, next)
                    putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, next)
                }
                target.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, selArgs) to "Cursor left"
            }
            "right" -> {
                val target = focusedEditable() ?: return false to "Focus a text field on Android first."
                runCatching { target.refresh() }
                val cur = editableText(target)
                val pos = (target.textSelectionEnd.takeIf { it >= 0 } ?: cur.length).coerceIn(0, cur.length)
                val next = if (pos < cur.length) cur.offsetByCodePoints(pos, 1) else cur.length
                val selArgs = Bundle().apply {
                    putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, next)
                    putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, next)
                }
                target.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, selArgs) to "Cursor right"
            }
            "enter", "return" -> {
                val target = focusedEditable()
                if (target != null) {
                    val imeOk = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                        target.performAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_IME_ENTER.id)
                    } else {
                        false
                    }
                    if (imeOk) {
                        true to "Enter dispatched"
                    } else if (target.isMultiLine) {
                        val current = editableText(target)
                        val updated = "$current\n"
                        setTextAndMoveCursorToEnd(target, updated, updated.length) to "Newline entered"
                    } else {
                        target.performAction(AccessibilityNodeInfo.ACTION_CLICK) to "Enter action sent"
                    }
                } else {
                    false to "Focus a text field on Android first."
                }
            }
            "backspace", "delete", "del" -> {
                val target = focusedEditable() ?: return false to "Focus a text field on Android first."
                val current = currentEditableText(target)
                if (current.isEmpty()) return true to "Nothing to delete"
                val selStart = target.textSelectionStart
                val selEnd = target.textSelectionEnd
                // Only clear all on an explicit full Select All (0..len); never trust partial stale
                // ranges from ColorOS/OEM AccessibilityNodeInfo that erase the sentence to 1 char!
                val (updated, newCursor) = if (selStart == 0 && selEnd == current.length && current.length > 1) {
                    "" to 0
                } else {
                    val prevIdx = current.offsetByCodePoints(current.length, -1)
                    current.substring(0, prevIdx) to prevIdx
                }
                val ok = setTextAndMoveCursorToEnd(target, updated, newCursor)
                if (ok) {
                    lastSetText = updated
                    lastSetTextAtMs = SystemClock.elapsedRealtime()
                    lastSetWindowId = target.windowId
                }
                Log.i("UnifyEdge", "backspace len ${current.length}->${updated.length} ok=$ok")
                ok to "Backspace dispatched"
            }
            else -> false to "Unsupported cursor key: $name"
        }
    }

    /**
     * Sleek floating pointer overlay rendered inside `TYPE_ACCESSIBILITY_OVERLAY`.
     * Pure white arrow with a crisp dark border and a subtle Signal Blue (`#3B82F6`)
     * pulse ring/dot at the arrow tip when clicking.
     */
    private class VirtualCursorView(context: Context) : View(context) {
        private val density = context.resources.displayMetrics.density
        val overlaySizePx: Int = (36f * density).roundToInt().coerceAtLeast(36)
        val hotspotX: Float = 8f * density
        val hotspotY: Float = 8f * density

        private var pulseStartMs = 0L

        private val arrowPath = Path().apply {
            val ox = hotspotX
            val oy = hotspotY
            moveTo(ox, oy)
            lineTo(ox, oy + 18.5f * density)
            lineTo(ox + 4.4f * density, oy + 14.3f * density)
            lineTo(ox + 7.7f * density, oy + 21.0f * density)
            lineTo(ox + 10.6f * density, oy + 19.6f * density)
            lineTo(ox + 7.3f * density, oy + 13.0f * density)
            lineTo(ox + 13.0f * density, oy + 12.8f * density)
            close()
        }

        private val shadowPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = 0x9909090B.toInt()
            strokeWidth = 3.2f * density
            strokeJoin = Paint.Join.ROUND
            strokeCap = Paint.Cap.ROUND
        }

        private val outlinePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = 0xE609090B.toInt()
            strokeWidth = 1.4f * density
            strokeJoin = Paint.Join.ROUND
            strokeCap = Paint.Cap.ROUND
        }

        private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = Color.WHITE
        }

        private val glowRingPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 2.0f * density
            color = SIGNAL_BLUE
        }

        private val glowDotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = SIGNAL_BLUE
        }

        fun triggerClickPulse() {
            pulseStartMs = SystemClock.uptimeMillis()
            invalidate()
        }

        override fun onDraw(canvas: Canvas) {
            super.onDraw(canvas)
            val elapsed = SystemClock.uptimeMillis() - pulseStartMs
            if (pulseStartMs > 0L && elapsed in 0L..PULSE_DURATION_MS) {
                val t = elapsed.toFloat() / PULSE_DURATION_MS.toFloat()
                val eased = 1f - (1f - t) * (1f - t)
                val alpha = ((1f - t) * 230f).roundToInt().coerceIn(0, 255)
                glowRingPaint.alpha = alpha
                glowDotPaint.alpha = alpha
                val ringRadius = (3.0f + eased * 11.0f) * density
                canvas.drawCircle(hotspotX, hotspotY, ringRadius, glowRingPaint)
                canvas.drawCircle(hotspotX, hotspotY, 2.8f * density, glowDotPaint)
                postInvalidateOnAnimation()
            }

            canvas.save()
            canvas.translate(0.5f * density, 1.0f * density)
            canvas.drawPath(arrowPath, shadowPaint)
            canvas.restore()

            canvas.drawPath(arrowPath, outlinePaint)
            canvas.drawPath(arrowPath, fillPaint)
        }
    }

    companion object {
        private const val IDLE_HIDE_MS = 4_000L
        private const val PULSE_DURATION_MS = 240L
        private const val SIGNAL_BLUE = 0xFF3B82F6.toInt()
        const val ERROR_ACCESSIBILITY_DISABLED = "Enable Unify Accessibility on Android for mouse control"

        @Volatile
        private var instance: UnifyAccessibilityService? = null

        private val _enabled = MutableStateFlow(false)
        val enabled: StateFlow<Boolean> = _enabled.asStateFlow()

        fun isEnabled(context: Context): Boolean {
            if (instance != null) return true
            val expected = "${context.packageName}/${UnifyAccessibilityService::class.java.canonicalName}"
            val raw = runCatching {
                Settings.Secure.getString(context.contentResolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES)
            }.getOrNull().orEmpty()
            return raw.split(':').any { it.equals(expected, ignoreCase = true) }
        }

        fun openSettings(context: Context) {
            val intent = Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(intent)
        }

        fun edgeEnter(edge: String, normY: Int): Boolean =
            instance?.showEdgeEnter(edge, normY) ?: false

        fun edgeLeave(): Boolean {
            val svc = instance ?: return false
            svc.hideEdgeLeave()
            return true
        }

        fun cursorMove(dx: Int, dy: Int): Boolean =
            instance?.moveVirtualCursor(dx, dy) ?: false

        fun cursorClick(): Boolean =
            instance?.performCursorTap(longPress = false) ?: false

        fun cursorRightClick(): Boolean =
            instance?.performCursorTap(longPress = true) ?: false

        fun cursorScroll(dy: Int): Boolean =
            instance?.performCursorScroll(dy) ?: false

        fun cursorText(text: String): Boolean =
            instance?.performSetText(text) ?: false

        fun cursorKey(name: String): Boolean =
            instance?.performCursorKey(name)?.first ?: false

        fun executeEdgeEnter(action: String, dx: Int, dy: Int): Pair<Boolean, String> {
            val svc = instance ?: return false to ERROR_ACCESSIBILITY_DISABLED
            val suffix = if (action.contains(':')) action.substringAfter(':').trim() else ""
            val parts = suffix.split(',', ':').map { it.trim() }.filter { it.isNotEmpty() }
            val edge = parts.firstOrNull()?.lowercase()?.takeIf {
                it in setOf("left", "right", "top", "bottom")
            } ?: "left"
            val explicitNorm = parts.getOrNull(1)?.toIntOrNull()
            val normPos = explicitNorm ?: if (dy in 0..1000) dy else dx.coerceIn(0, 1000)
            val ok = svc.showEdgeEnter(edge, normPos)
            return ok to if (ok) "Cursor entered ($edge)" else "Screen is off or locked"
        }

        /** Returns `Pair(ok, message)` for `PeerRuntime` `NativeAction::Input` execution. */
        fun execute(action: String, dx: Int, dy: Int): Pair<Boolean, String> {
            val svc = instance
                ?: return false to ERROR_ACCESSIBILITY_DISABLED
            return when {
                action.startsWith("edge_enter") -> executeEdgeEnter(action, dx, dy)
                action == "edge_leave" -> {
                    svc.hideEdgeLeave()
                    true to "Cursor hidden"
                }
                action == "cursor_move" || action == "move" -> {
                    val ok = svc.moveVirtualCursor(dx, dy)
                    ok to if (ok) "Cursor moved" else "Screen is off or locked"
                }
                action == "cursor_click" ->
                    svc.performCursorTap(longPress = false) to "Cursor click dispatched"
                action == "double_click" ->
                    svc.performCursorDoubleTap() to "Double-click dispatched"
                action == "cursor_right_click" || action == "right_click" ->
                    svc.performCursorTap(longPress = true) to "Cursor right-click dispatched"
                action == "cursor_scroll" ->
                    svc.performCursorScroll(dy) to "Cursor scroll dispatched"
                action.startsWith("cursor_text:") -> {
                    val ok = svc.performSetText(action.removePrefix("cursor_text:"))
                    ok to if (ok) "Text entered" else "Focus a text field on Android first."
                }
                action.startsWith("cursor_key:") ->
                    svc.performCursorKey(action.removePrefix("cursor_key:"))
                action == "tap" || action == "left_click" -> {
                    if (action == "left_click" && dx == 0 && dy == 0) {
                        svc.performCursorTap(longPress = false) to "Cursor click dispatched"
                    } else {
                        svc.performNormalizedTap(dx, dy) to "Tap dispatched"
                    }
                }
                action == "left_down" -> {
                    val (w, h) = svc.screenSize()
                    val sx = if (dx in 1..1000 && dy in 1..1000) (dx / 1000f) * w else svc.cursorX.coerceIn(1f, (w - 2).coerceAtLeast(1).toFloat())
                    val sy = if (dx in 1..1000 && dy in 1..1000) (dy / 1000f) * h else svc.cursorY.coerceIn(1f, (h - 2).coerceAtLeast(1).toFloat())
                    svc.cancelActiveDrag("new_left_down")
                    svc.dragStartX = sx
                    svc.dragStartY = sy
                    svc.lastDragX = sx
                    svc.lastDragY = sy
                    svc.activeDragCancelled = false
                    svc.dragStartedAtMs = SystemClock.elapsedRealtime()
                    svc.isDragging = true
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        val p = Path().apply {
                            moveTo(sx, sy)
                            lineTo(sx + 0.5f, sy + 0.5f)
                        }
                        runCatching {
                            val stroke = GestureDescription.StrokeDescription(p, 0L, 20L, true)
                            svc.activeStroke = stroke
                            svc.dispatchGesture(
                                GestureDescription.Builder().addStroke(stroke).build(),
                                object : GestureResultCallback() {
                                    override fun onCancelled(gestureDescription: GestureDescription?) {
                                        if (svc.activeStroke === stroke) {
                                            svc.activeStroke = null
                                            svc.isDragging = false
                                            svc.dragStartedAtMs = 0L
                                        }
                                    }
                                },
                                svc.mainHandler,
                            )
                        }.onFailure {
                            svc.activeStroke = null
                            svc.isDragging = false
                            svc.dragStartedAtMs = 0L
                        }
                    }
                    true to "Drag started"
                }
                action == "left_up" -> {
                    val (w, h) = svc.screenSize()
                    val endX = if (dx in 1..1000 && dy in 1..1000) (dx / 1000f) * w else svc.cursorX.coerceIn(1f, (w - 2).coerceAtLeast(1).toFloat())
                    val endY = if (dx in 1..1000 && dy in 1..1000) (dy / 1000f) * h else svc.cursorY.coerceIn(1f, (h - 2).coerceAtLeast(1).toFloat())
                    val startX = svc.dragStartX
                    val startY = svc.dragStartY
                    val prevStroke = svc.activeStroke
                    svc.activeStroke = null
                    val wasDragging = svc.isDragging
                    svc.isDragging = false
                    svc.dragStartedAtMs = 0L
                    if (prevStroke != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        val fin = Path().apply {
                            moveTo(svc.lastDragX, svc.lastDragY)
                            lineTo(endX, endY)
                        }
                        val ok = runCatching {
                            val endStroke = prevStroke.continueStroke(fin, 0L, 16L, false)
                            svc.dispatchGesture(GestureDescription.Builder().addStroke(endStroke).build(), null, svc.mainHandler)
                        }.getOrDefault(false)
                        ok to "Drag finished"
                    } else if (wasDragging && kotlin.math.hypot(endX - startX, endY - startY) > 16f) {
                        val path = Path().apply {
                            moveTo(startX, startY)
                            lineTo(endX, endY)
                        }
                        val stroke = GestureDescription.StrokeDescription(path, 0L, 220L)
                        svc.dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), null, svc.mainHandler) to "Drag gesture dispatched"
                    } else {
                        svc.performCursorTap(longPress = false) to "Tap dispatched"
                    }
                }
                action == "middle_click" ->
                    true to "Acknowledged"
                action.startsWith("long_press:") -> {
                    val parts = action.removePrefix("long_press:").split(",").mapNotNull { it.toIntOrNull() }
                    if (parts.size == 2) {
                        svc.performNormalizedTap(parts[0], parts[1], longPress = true) to "Long-press dispatched"
                    } else {
                        false to "Invalid long_press coordinates"
                    }
                }
                action.startsWith("swipe:") -> {
                    val parts = action.removePrefix("swipe:").split(",").mapNotNull { it.toIntOrNull() }
                    if (parts.size == 4) {
                        svc.performNormalizedSwipe(parts[0], parts[1], parts[2], parts[3]) to "Swipe dispatched"
                    } else {
                        false to "Invalid swipe coordinates"
                    }
                }
                action == "scroll" ->
                    svc.performScroll(dx, dy) to "Scroll dispatched"
                action == "back" || action == "key:esc" || action == "key:escape" ->
                    svc.performGlobalAction(GLOBAL_ACTION_BACK) to "Back dispatched"
                action == "home" ->
                    svc.performGlobalAction(GLOBAL_ACTION_HOME) to "Home dispatched"
                action == "recents" ->
                    svc.performGlobalAction(GLOBAL_ACTION_RECENTS) to "Recents dispatched"
                action == "notifications" ->
                    svc.performGlobalAction(GLOBAL_ACTION_NOTIFICATIONS) to "Notifications opened"
                action == "quick_settings" ->
                    svc.performGlobalAction(GLOBAL_ACTION_QUICK_SETTINGS) to "Quick Settings opened"
                action.startsWith("key:") ->
                    svc.performCursorKey(action.removePrefix("key:"))
                action.startsWith("text:") -> {
                    val ok = svc.performSetText(action.removePrefix("text:"))
                    ok to if (ok) "Text entered" else "Focus a text field on Android first."
                }
                else -> false to "Unsupported Android input action: $action"
            }
        }
    }
}
