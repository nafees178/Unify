package org.unify.app.notifications

import android.app.Notification
import android.app.RemoteInput
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.provider.Settings
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import org.unify.bridge.UnifyCoreBridge
import java.security.MessageDigest
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong

/** Explicit source-side notification forwarding using the authenticated runtime. */
class UnifyNotificationListener : NotificationListenerService() {
    private val executor = ThreadPoolExecutor(1, 1, 0L, TimeUnit.MILLISECONDS, ArrayBlockingQueue(64))
    private val lastRevision = AtomicLong(0)
    private val delivered = java.util.concurrent.ConcurrentHashMap<String, String>()

    private fun excluded(sbn: StatusBarNotification): Boolean {
        val notification = sbn.notification
        return sbn.packageName == packageName || sbn.packageName == "android" || sbn.packageName == "com.android.systemui" ||
            notification.visibility == Notification.VISIBILITY_SECRET ||
            (notification.flags and (Notification.FLAG_ONGOING_EVENT or Notification.FLAG_GROUP_SUMMARY)) != 0
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        val item = sbn ?: return
        if (excluded(item)) return
        val pkg = item.packageName
        val label = runCatching {
            val info = packageManager.getApplicationInfo(pkg, 0)
            packageManager.getApplicationLabel(info).toString()
        }.getOrDefault(pkg).take(80)
        _observedApps.update { previous -> (previous + (pkg to label)).entries.toList().takeLast(100).associate { it.toPair() } }
        val extras = item.notification.extras ?: return
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val text = extras.getCharSequence(Notification.EXTRA_TEXT)?.toString().orEmpty()
        if (looksLikeOtp(title) || looksLikeOtp(text)) return
        val prefs = getSharedPreferences("unify_prefs", Context.MODE_PRIVATE)
        val previewAllowed = prefs.getBoolean("m05_preview_enabled", false) && item.notification.visibility != Notification.VISIBILITY_SECRET
        forward(item, label, if (previewAllowed) title.take(120) else "New notification", if (previewAllowed) text.take(160) else "", false)
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification?) {
        val item = sbn ?: return
        if (excluded(item)) return
        forward(item, item.packageName.take(80), "", "", true)
    }

    private fun forward(item: StatusBarNotification, label: String, title: String, preview: String, removed: Boolean) {
        val prefs = getSharedPreferences("unify_prefs", Context.MODE_PRIVATE)
        if (!prefs.getBoolean("m05_forward_enabled", false)) return
        val forwardAll = prefs.getBoolean("m05_forward_all", false)
        if (!forwardAll && item.packageName !in prefs.getStringSet("m05_allowed_apps", emptySet()).orEmpty()) return
        val peer = prefs.getString("m05_target_peer", "").orEmpty()
        if (peer.isBlank()) return
        val pkg = item.packageName
        val id = MessageDigest.getInstance("SHA-256").digest(item.key.toByteArray(Charsets.UTF_8)).take(16).joinToString("") { "%02x".format(it.toInt() and 255) }
        if (!removed) {
            item.notification.actions?.firstOrNull { !it.remoteInputs.isNullOrEmpty() && it.actionIntent != null }?.let { act ->
                replyActions[id] = act
            }
            item.notification.actions?.firstOrNull {
                val t = it.title?.toString()?.lowercase().orEmpty()
                t.contains("mark as read") || t.contains("mark read")
            }?.let { act ->
                readActions[id] = act
            }
            activeKeys[id] = item.key
            activeListener = this
        } else {
            replyActions.remove(id)
            readActions.remove(id)
            activeKeys.remove(id)
        }
        val revision = lastRevision.updateAndGet { previous -> maxOf(previous + 1, System.currentTimeMillis()) }
        try {
            executor.execute {
                // Recheck consent after queueing. Do not send queued data after opt-out or target change.
                val stillAll = prefs.getBoolean("m05_forward_all", false)
                if (!prefs.getBoolean("m05_forward_enabled", false) || peer != prefs.getString("m05_target_peer", "") ||
                    (!stillAll && pkg !in prefs.getStringSet("m05_allowed_apps", emptySet()).orEmpty())) return@execute
                if (removed && delivered[id] != peer) return@execute
                val result = UnifyCoreBridge.nativeSendNotificationToPeer(peer, id, revision, label, title, preview, if (removed) 1 else 0)
                if (result.startsWith("ok:")) {
                    if (removed) delivered.remove(id) else delivered[id] = peer
                    _lastForwardStatus.value = "Notification delivered"
                } else _lastForwardStatus.value = result
            }
        } catch (_: RejectedExecutionException) { _lastForwardStatus.value = "Notification queue full" }
    }

    override fun onListenerConnected() {
        super.onListenerConnected()
        activeListener = this
    }

    override fun onListenerDisconnected() {
        if (activeListener === this) activeListener = null
        super.onListenerDisconnected()
    }

    override fun onDestroy() {
        if (activeListener === this) activeListener = null
        executor.shutdownNow()
        super.onDestroy()
    }

    companion object {
        private val _observedApps = MutableStateFlow<Map<String, String>>(emptyMap())
        val observedApps = _observedApps.asStateFlow()
        private val _lastForwardStatus = MutableStateFlow<String?>(null)
        val lastForwardStatus = _lastForwardStatus.asStateFlow()
        private val replyActions = java.util.concurrent.ConcurrentHashMap<String, Notification.Action>()
        private val readActions = java.util.concurrent.ConcurrentHashMap<String, Notification.Action>()
        private val activeKeys = java.util.concurrent.ConcurrentHashMap<String, String>()
        @Volatile
        private var activeListener: UnifyNotificationListener? = null

        fun isEnabled(context: Context): Boolean {
            val flat = runCatching {
                Settings.Secure.getString(context.contentResolver, "enabled_notification_listeners")
            }.getOrNull().orEmpty()
            val target = ComponentName(context, UnifyNotificationListener::class.java).flattenToString()
            return flat.split(':').any { it.equals(target, ignoreCase = true) }
        }

        fun openSettings(context: Context) {
            val intent = Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(intent)
        }

        fun canReply(notificationId: String): Boolean = replyActions.containsKey(notificationId)

        fun sendReply(context: Context, notificationId: String, replyText: String): Boolean {
            val action = replyActions[notificationId] ?: return false
            val inputs = action.remoteInputs ?: return false
            val intent = Intent()
            val bundle = Bundle()
            for (input in inputs) bundle.putCharSequence(input.resultKey, replyText)
            RemoteInput.addResultsToIntent(inputs, intent, bundle)
            return runCatching { action.actionIntent.send(context, 0, intent); true }.getOrDefault(false)
        }

        fun markAsRead(context: Context, notificationId: String): Boolean {
            val action = readActions[notificationId] ?: return false
            return runCatching { action.actionIntent.send(context, 0, Intent()); true }.getOrDefault(false)
        }

        fun dismiss(notificationId: String): Boolean {
            val key = activeKeys.remove(notificationId) ?: return false
            replyActions.remove(notificationId)
            readActions.remove(notificationId)
            val listener = activeListener ?: return false
            return runCatching { listener.cancelNotification(key); true }.getOrDefault(false)
        }

        fun looksLikeOtp(text: String): Boolean {
            val lower = text.lowercase()
            if (lower.contains("verification code") || lower.contains("one-time") || lower.contains("otp") || lower.contains("private key")) return true
            return Regex("""\b\d{6,8}\b""").containsMatchIn(text)
        }
    }
}
