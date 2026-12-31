package org.unify.app.input

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.content.Context
import android.content.Intent
import android.graphics.Path
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Opt-in AccessibilityService powering legitimate interactive screen mirroring
 * (tap, swipe, scroll, Back/Home/Recents, and text entry into the focused field).
 *
 * Strictly opt-in by the user in Android Settings -> Accessibility; disabled by default,
 * never bypasses lock screens, biometrics, or protected FLAG_SECURE surfaces, and can be
 * revoked at any time.
 */
class UnifyAccessibilityService : AccessibilityService() {
    override fun onServiceConnected() {
        super.onServiceConnected()
        instance = this
        _enabled.value = true
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) = Unit

    override fun onInterrupt() = Unit

    override fun onUnbind(intent: Intent?): Boolean {
        instance = null
        _enabled.value = false
        return super.onUnbind(intent)
    }

    override fun onDestroy() {
        instance = null
        _enabled.value = false
        super.onDestroy()
    }

    private fun performNormalizedTap(nx: Int, ny: Int): Boolean {
        val dm = resources.displayMetrics
        val x = (nx.coerceIn(0, 1000) / 1000f) * dm.widthPixels
        val y = (ny.coerceIn(0, 1000) / 1000f) * dm.heightPixels
        val path = Path().apply { moveTo(x, y) }
        val stroke = GestureDescription.StrokeDescription(path, 0L, 45L)
        return dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), null, null)
    }

    private fun performScroll(dx: Int, dy: Int): Boolean {
        val dm = resources.displayMetrics
        val cx = dm.widthPixels * 0.5f
        val cy = dm.heightPixels * 0.5f
        val endX = (cx + dx * 2f).coerceIn(40f, dm.widthPixels - 40f)
        val endY = (cy + dy * 2f).coerceIn(40f, dm.heightPixels - 40f)
        val path = Path().apply {
            moveTo(cx, cy)
            lineTo(endX, endY)
        }
        val stroke = GestureDescription.StrokeDescription(path, 0L, 180L)
        return dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), null, null)
    }

    private fun performNormalizedSwipe(x1n: Int, y1n: Int, x2n: Int, y2n: Int): Boolean {
        val dm = resources.displayMetrics
        val x1 = (x1n.coerceIn(0, 1000) / 1000f) * dm.widthPixels
        val y1 = (y1n.coerceIn(0, 1000) / 1000f) * dm.heightPixels
        val x2 = (x2n.coerceIn(0, 1000) / 1000f) * dm.widthPixels
        val y2 = (y2n.coerceIn(0, 1000) / 1000f) * dm.heightPixels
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

    private fun performSetText(text: String): Boolean {
        val root = rootInActiveWindow ?: return false
        val target = root.findFocus(AccessibilityNodeInfo.FOCUS_INPUT) ?: findFirstEditable(root) ?: return false
        val current = target.text?.toString().orEmpty()
        val args = Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, current + text)
        }
        return target.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)
    }

    companion object {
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

        /** Returns `Pair(ok, message)` for `PeerRuntime` `NativeAction::Input` execution. */
        fun execute(action: String, dx: Int, dy: Int): Pair<Boolean, String> {
            val svc = instance
                ?: return false to "Interactive control is off. On Android, open Unify -> Settings -> Permissions setup -> Enable Interactive Control (Accessibility)."
            return when {
                action == "tap" || action == "left_click" ->
                    svc.performNormalizedTap(dx, dy) to "Tap dispatched"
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
                action == "back" || action == "key:esc" ->
                    svc.performGlobalAction(GLOBAL_ACTION_BACK) to "Back dispatched"
                action == "home" ->
                    svc.performGlobalAction(GLOBAL_ACTION_HOME) to "Home dispatched"
                action == "recents" ->
                    svc.performGlobalAction(GLOBAL_ACTION_RECENTS) to "Recents dispatched"
                action.startsWith("text:") -> {
                    val ok = svc.performSetText(action.removePrefix("text:"))
                    ok to if (ok) "Text entered" else "Focus a text field on Android first."
                }
                else -> false to "Unsupported Android input action: $action"
            }
        }
    }
}
