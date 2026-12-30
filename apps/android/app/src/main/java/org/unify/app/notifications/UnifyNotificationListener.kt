package org.unify.app.notifications

import android.app.Notification
import android.content.Context
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import org.unify.bridge.UnifyCoreBridge
import java.util.concurrent.Executors

/**
 * Opt-in NotificationListenerService for M05 Unified Notification Center (§8 M05-T01).
 *
 * Privacy invariants:
 * - Never enabled automatically; user must grant access in Android Settings.
 * - Filters out ongoing/system/private/OTP-like notifications BEFORE serialization.
 * - Never retains message history or logs private notification payloads.
 */
class UnifyNotificationListener : NotificationListenerService() {
    private val executor = Executors.newSingleThreadExecutor()

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        val notification = sbn?.notification ?: return
        if ((notification.flags and Notification.FLAG_ONGOING_EVENT) != 0) return
        if ((notification.flags and Notification.FLAG_GROUP_SUMMARY) != 0) return
        if (notification.visibility == Notification.VISIBILITY_SECRET) return

        val extras = notification.extras ?: return
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val text = extras.getCharSequence(Notification.EXTRA_TEXT)?.toString().orEmpty()
        if (looksLikeOtp(title) || looksLikeOtp(text)) return

        val pkg = sbn.packageName ?: return
        val prefs = getSharedPreferences("unify_prefs", Context.MODE_PRIVATE)
        val forwardEnabled = prefs.getBoolean("m05_forward_enabled", false)
        if (!forwardEnabled) return

        val addr = prefs.getString("target_addr", "").orEmpty()
        val invite = prefs.getString("invite_json", "").orEmpty()
        if (addr.isBlank() || invite.isBlank()) return

        if (allowedPackages.isNotEmpty() && !allowedPackages.contains(pkg)) return

        val preview = text.take(160)
        executor.execute {
            UnifyCoreBridge.nativeSendNotification(addr, invite, pkg, title.take(120), preview)
        }
        onAllowedNotification?.invoke(pkg, sbn.key, System.currentTimeMillis())
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification?) {
        val key = sbn?.key ?: return
        onNotificationRemoved?.invoke(key)
    }

    override fun onDestroy() {
        executor.shutdownNow()
        super.onDestroy()
    }

    companion object {
        @Volatile
        var allowedPackages: Set<String> = emptySet()

        @Volatile
        var onAllowedNotification: ((pkg: String, key: String, postedAtMs: Long) -> Unit)? = null

        @Volatile
        var onNotificationRemoved: ((key: String) -> Unit)? = null

        fun looksLikeOtp(text: String): Boolean {
            val lower = text.lowercase()
            if (lower.contains("verification code") || lower.contains("one-time") || lower.contains("otp")) {
                return true
            }
            return Regex("""\b\d{6,8}\b""").containsMatchIn(text)
        }
    }
}
