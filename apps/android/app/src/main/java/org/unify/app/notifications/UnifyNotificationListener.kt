package org.unify.app.notifications

import android.app.Notification
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification

/**
 * Opt-in NotificationListenerService for M05 Unified Notification Center (§8 M05-T01).
 *
 * Privacy invariants:
 * - Never enabled automatically; user must grant access in Android Settings.
 * - Filters out ongoing/system/private/OTP-like notifications BEFORE serialization.
 * - Never retains message history or logs private notification payloads.
 */
class UnifyNotificationListener : NotificationListenerService() {

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        val notification = sbn?.notification ?: return
        // Skip ongoing/foreground service indicators and group summaries.
        if ((notification.flags and Notification.FLAG_ONGOING_EVENT) != 0) return
        if ((notification.flags and Notification.FLAG_GROUP_SUMMARY) != 0) return
        // Respect lock-screen secret visibility.
        if (notification.visibility == Notification.VISIBILITY_SECRET) return

        val extras = notification.extras ?: return
        val text = extras.getCharSequence(Notification.EXTRA_TEXT)?.toString().orEmpty()
        if (looksLikeOtp(text)) return

        // Forwarding requires an active paired peer with explicit M05 grant + app allowlist.
        val pkg = sbn.packageName ?: return
        if (!allowedPackages.contains(pkg)) return
        onAllowedNotification?.invoke(pkg, sbn.key, System.currentTimeMillis())
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification?) {
        val key = sbn?.key ?: return
        onNotificationRemoved?.invoke(key)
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
