package org.unify.app.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.unify.app.alarm.UnifyAlarm
import org.unify.app.comms.UnifyComms
import org.unify.app.MainActivity
import org.unify.app.discovery.UnifyDiscovery
import org.unify.app.media.UnifyGallery
import org.unify.app.storage.UnifyDocuments
import org.unify.app.storage.UnifySyncDestination
import android.net.Uri
import org.unify.bridge.UnifyCoreBridge
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Connected-device foreground service that owns the shared Rust `PeerRuntime`
 * and bidirectional mDNS/DNS-SD discovery independent of `MainActivity`.
 *
 * Hardened for Android 14–17 (API 34–37):
 * - Declares and passes `ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE`.
 * - Enters foreground on both `ACTION_START` and `ACTION_RESUME` so
 *   `startForegroundService` never hits `ForegroundServiceDidNotStartInTimeException`.
 * - Guards foreground elevation so OS restrictions produce a recoverable UI status
 *   instead of terminating the application process.
 * - Guards `PeerRuntime` startup with `AtomicBoolean` to prevent concurrent DB races.
 */
class UnifyPeerService : Service() {
    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private lateinit var discovery: UnifyDiscovery
    private var pollJob: Job? = null
    private var actionJob: Job? = null
    private var galleryJob: Job? = null
    private data class GalleryJob(val peer: String, val item: String, val download: String)
    private val galleryQueue = Channel<GalleryJob>(16)
    private var ringTimeout: Job? = null
    private val starting = AtomicBoolean(false)
    private var notifiedHandoffs: Set<String> = emptySet()
    private var notifiedForwarded: Set<String> = emptySet()
    private var notifiedFiles: Set<String> = emptySet()
    private var notifiedCommunications: Set<String> = emptySet()
    private var notifiedMediaRequest: String? = null

    override fun onCreate() {
        super.onCreate()
        discovery = UnifyDiscovery(this)
        ensureNotificationChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                stopPeerEngine()
                _initState.value = "offline"
                try {
                    stopForeground(STOP_FOREGROUND_REMOVE)
                } catch (_: Throwable) {
                }
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_PAUSE -> {
                enterForeground("Paused — not discoverable")
                serviceScope.launch {
                    try {
                        UnifyCoreBridge.nativeSetAvailability("paused")
                    } catch (_: Throwable) {
                    }
                    discovery.stopAll()
                    ringTimeout?.cancel()
                    withContext(Dispatchers.Main) { UnifyAlarm.stopLocalRing(this@UnifyPeerService) }
                    _initState.value = "paused"
                    updateNotification("Paused — not discoverable")
                    refreshSnapshot()
                }
                return START_STICKY
            }
            ACTION_RESTART_DISCOVERY -> {
                enterForeground("Refreshing nearby devices…")
                serviceScope.launch {
                    runCatching { discovery.restartDiscovery() }
                        .onFailure { _lastError.value = "Discovery restart failed: ${it.message}" }
                    refreshSnapshot()
                    updateNotification("Available — discoverable")
                }
                return START_STICKY
            }
            ACTION_DECLINE_MEDIA -> {
                val sid = intent.getStringExtra("session_id").orEmpty()
                if (sid.isNotBlank()) {
                    runCatching { UnifyCoreBridge.nativeStopMediaSession(sid) }
                }
                (getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager)?.cancel(4206)
                notifiedMediaRequest = null
                refreshSnapshot()
                return START_STICKY
            }
            ACTION_STOP_RING -> {
                ringTimeout?.cancel()
                UnifyAlarm.stopLocalRing(this)
                (getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager)?.cancel(4210)
                return START_STICKY
            }
            ACTION_RESUME, ACTION_START, null -> {
                enterForeground("Starting peer runtime…")
                startPeerEngine()
                return START_STICKY
            }
            else -> {
                enterForeground("Starting peer runtime…")
                startPeerEngine()
                return START_STICKY
            }
        }
    }

    private fun enterForeground(statusText: String) {
        try {
            val notification = buildNotification(statusText)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                startForeground(
                    NOTIFICATION_ID,
                    notification,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE,
                )
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
        } catch (e: Throwable) {
            Log.e(TAG, "Unable to enter foreground service mode", e)
            _lastError.value = "Background service restricted: ${e.message ?: e.javaClass.simpleName}"
            _initState.value = "recoverable_error"
        }
    }

    private fun startPeerEngine() {
        if (_initState.value == "available" && pollJob?.isActive == true) {
            updateNotification("Available - discoverable")
            return
        }
        if (!starting.compareAndSet(false, true)) return
        _initState.value = "initializing"
        serviceScope.launch {
            try {
                val dbFile = File(filesDir, "unify.db")
                val rxDir = File(getExternalFilesDir(null) ?: filesDir, "Received").apply { mkdirs() }
                val deviceName = "${Build.MANUFACTURER} ${Build.MODEL}".trim().ifEmpty { "Android Device" }
                val deviceType = detectDeviceType()

                val startJson = try {
                    UnifyCoreBridge.nativeStartPeerRuntime(
                        dbPath = dbFile.absolutePath,
                        deviceName = deviceName,
                        deviceType = deviceType,
                        bindPort = 0,
                        receiveDir = rxDir.absolutePath,
                    )
                } catch (e: Throwable) {
                    Log.e(TAG, "nativeStartPeerRuntime failed", e)
                    "error:${e.message ?: e.javaClass.simpleName}"
                }

                if (startJson.startsWith("error:")) {
                    _lastError.value = startJson.removePrefix("error:")
                    _initState.value = "recoverable_error"
                    updateNotification("Runtime error — open Unify for details")
                    return@launch
                }

                val port = Regex("\"port\"\\s*:\\s*(\\d+)")
                    .find(startJson)
                    ?.groupValues
                    ?.get(1)
                    ?.toIntOrNull() ?: 0
                _lastError.value = null
                runCatching { UnifyGallery.restoreSelections(this@UnifyPeerService, JSONObject(UnifyCoreBridge.nativeGetRuntimeState())) }
                    .onFailure { _lastError.value = "Could not restore gallery selection" }
                _initState.value = "available"
                updateNotification("Available on port $port — discoverable")

                try {
                    discovery.startAdvertising(
                        displayName = deviceName,
                        deviceType = deviceType,
                        port = port,
                        shortId = JSONObject(startJson).getString("short_id"),
                        onError = { _lastError.value = it },
                    )
                    discovery.startDiscovery(
                        onFound = { tempId, name, type, host, peerPort ->
                            try {
                                UnifyCoreBridge.nativeOnPeerDiscovered(tempId, name, type, host, peerPort)
                                refreshSnapshot()
                            } catch (e: Throwable) {
                                Log.w(TAG, "nativeOnPeerDiscovered failed", e)
                            }
                        },
                        onLost = { tempId ->
                            try {
                                UnifyCoreBridge.nativeOnPeerLost(tempId)
                                refreshSnapshot()
                            } catch (_: Throwable) {
                            }
                        },
                        onError = { _lastError.value = it },
                    )
                } catch (e: Throwable) {
                    Log.w(TAG, "Discovery startup issue", e)
                    _lastError.value = "Discovery unavailable: ${e.message ?: e.javaClass.simpleName}"
                }

                actionJob?.cancel()
                galleryJob?.cancel()
                galleryJob = serviceScope.launch {
                    for (job in galleryQueue) sendGalleryOriginal(job)
                }
                actionJob = serviceScope.launch {
                    var idleDelayMs = 4L
                    while (isActive) {
                        var drained = 0
                        while (isActive && drained < 16) {
                            val request = UnifyCoreBridge.nativeTakeNextAction()
                            if (request.isBlank()) break
                            drained++
                            idleDelayMs = 4L
                            executeNativeAction(request)
                        }
                        if (drained == 0) {
                            delay(idleDelayMs)
                            idleDelayMs = (idleDelayMs + 4L).coerceAtMost(24L)
                        }
                    }
                }
                pollJob?.cancel()
                pollJob = serviceScope.launch {
                    var cycles = 0
                    while (isActive) {
                        if (cycles++ % 20 == 0) {
                            discovery.refreshKnownPeers()
                            sampleHealth()
                            runCatching { UnifyGallery.restoreSelections(this@UnifyPeerService, JSONObject(UnifyCoreBridge.nativeGetRuntimeState()), onlyChanged = true) }
                        }
                        refreshSnapshot()
                        delay(1500)
                    }
                }
            } catch (e: Exception) {
                Log.e(TAG, "Peer service initialization failed", e)
                _lastError.value = e.message ?: e.javaClass.simpleName
                _initState.value = "recoverable_error"
                updateNotification("Runtime error - open Unify for details")
            } finally {
                starting.set(false)
            }
        }
    }

    private suspend fun executeNativeAction(raw: String) {
        val request = JSONObject(raw)
        val requestId = request.getString("request_id")
        val action = request.getJSONObject("action")
        if (action.getString("kind") == "contact_query") {
            val result = runCatching {
                val peer = request.getString("from_peer")
                UnifyComms.queryContacts(this, action.getString("search"), action.getInt("offset")) {
                    check(System.currentTimeMillis() < request.getLong("expires_at_ms"))
                    check(UnifyCoreBridge.nativeContactsAuthorized(peer) == 1)
                }
            }.getOrDefault("")
            UnifyCoreBridge.nativeCompleteContactQuery(requestId, result)
            return
        }
        if (action.getString("kind") in setOf("sync_provider_probe", "sync_provider_commit")) {
            val value = runCatching {
                val peer = request.getString("from_peer")
                val root = action.getString("root")
                val tree = Uri.parse(root)
                val authorized = {
                    check(System.currentTimeMillis() < request.getLong("expires_at_ms")) { "Sync request expired" }
                    check(UnifyCoreBridge.nativeSyncProviderAuthorized(peer, root) == 1) { "Receive folder authorization withdrawn" }
                    check(contentResolver.persistedUriPermissions.any { it.uri == tree && it.isReadPermission && it.isWritePermission }) { "Document access revoked" }
                }
                authorized()
                val path = action.getString("relative_path")
                val hash = action.getString("hash")
                val size = action.getLong("size_bytes")
                if (action.getString("kind") == "sync_provider_probe") {
                    UnifySyncDestination.probe(contentResolver, tree, path, hash, size, authorized)
                } else {
                    UnifySyncDestination.commit(contentResolver, tree, path, hash, size, File(action.getString("staged_path")), authorized)
                }
            }.getOrDefault("failed")
            UnifyCoreBridge.nativeCompleteActionValue(requestId, value)
            return
        }
        var failureReason = ""
        val success = try {
            withContext(Dispatchers.Main) {
                if (request.getLong("expires_at_ms") <= System.currentTimeMillis()) {
                    failureReason = "Request expired before it could run."
                    false
                } else when (action.getString("kind")) {
                    "gallery_download" -> {
                        val peer = request.getString("from_peer")
                        val item = action.getString("item_id")
                        val download = action.getString("download_id")
                        val ok = UnifyGallery.originalUri(peer, item) != null && galleryQueue.trySend(GalleryJob(peer, item, download)).isSuccess
                        if (!ok) failureReason = "Selected media item is no longer shared or queue is full."
                        ok
                    }
                    "media" -> {
                        val result = org.unify.app.media.UnifyMediaControl.executeRemoteDetailed(this@UnifyPeerService, action.getString("command"))
                        if (!result.ok) {
                            failureReason = result.message
                            android.util.Log.w("UnifyMedia", "Remote media '${action.optString("command")}' failed [${result.code}]: ${result.message}")
                        }
                        result.ok
                    }
                    "clipboard" -> {
                        val privateMode = getSharedPreferences("unify_prefs", Context.MODE_PRIVATE).getBoolean("private_clipboard", false)
                        if (privateMode) {
                            failureReason = "Clipboard sync is paused on the Android device."
                            false
                        } else if (!MainActivity.hasActiveWindow) {
                            val text = action.getString("text")
                            getSharedPreferences("unify_prefs", Context.MODE_PRIVATE)
                                .edit().putString("pending_clipboard_text", text).apply()
                            postPendingClipboardNotification(text)
                            failureReason = "Saved to Android notification shade (Android restricts silent background clipboard writes). Tap the notification to copy."
                            false
                        } else {
                            val clipboard = getSystemService(Context.CLIPBOARD_SERVICE) as? android.content.ClipboardManager
                            val text = action.getString("text")
                            clipboard?.setPrimaryClip(android.content.ClipData.newPlainText("Unify", text))
                            val applied = clipboard?.primaryClip?.getItemAt(0)?.text?.toString() == text
                            if (!applied) failureReason = "Android clipboard did not confirm the copied text."
                            applied
                        }
                    }
                    "ring" -> {
                        ringTimeout?.cancel()
                        val seconds = action.getInt("duration_seconds")
                        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                        if (seconds == 0) {
                            UnifyAlarm.stopLocalRing(this@UnifyPeerService)
                            nm?.cancel(4210)
                            true
                        } else {
                            val started = UnifyAlarm.startLocalRing(this@UnifyPeerService, action.getBoolean("vibrate"))
                            if (started) {
                                postRingingNotification()
                                ringTimeout = serviceScope.launch(Dispatchers.Main) {
                                    delay(seconds * 1000L)
                                    UnifyAlarm.stopLocalRing(this@UnifyPeerService)
                                    nm?.cancel(4210)
                                }
                            } else {
                                failureReason = "Android could not start the ring alert."
                            }
                            started
                        }
                    }
                    "input" -> {
                        val inputAction = action.getString("action")
                        val dx = action.optInt("dx", 0)
                        val dy = action.optInt("dy", 0)
                        val a11y = org.unify.app.input.UnifyAccessibilityService
                        val (ok, msg) = when {
                            inputAction == "camera_flip" || inputAction == "switch_camera" -> {
                                org.unify.app.media.UnifyCameraStreamService.switchCamera(this@UnifyPeerService)
                                true to "Camera flipped"
                            }
                            inputAction.startsWith("notif_reply:") -> {
                                val rest = inputAction.removePrefix("notif_reply:")
                                val sep = rest.indexOf(':')
                                if (sep > 0) {
                                    val nid = rest.substring(0, sep)
                                    val replyText = rest.substring(sep + 1)
                                    val replied = org.unify.app.notifications.UnifyNotificationListener.sendReply(this@UnifyPeerService, nid, replyText)
                                    replied to if (replied) "Reply sent" else "Notification no longer supports inline reply"
                                } else {
                                    false to "Invalid reply format"
                                }
                            }
                            inputAction.startsWith("notif_read:") -> {
                                val nid = inputAction.removePrefix("notif_read:")
                                val readOk = org.unify.app.notifications.UnifyNotificationListener.markAsRead(this@UnifyPeerService, nid)
                                readOk to if (readOk) "Marked as read" else "Mark as read action unavailable"
                            }
                            inputAction.startsWith("notif_dismiss:") -> {
                                val nid = inputAction.removePrefix("notif_dismiss:")
                                val dismissed = org.unify.app.notifications.UnifyNotificationListener.dismiss(nid)
                                dismissed to if (dismissed) "Dismissed" else "Notification already dismissed"
                            }
                            inputAction.startsWith("edge_enter") ||
                                inputAction == "edge_leave" ||
                                inputAction == "cursor_move" ||
                                inputAction == "cursor_click" ||
                                inputAction == "cursor_right_click" ||
                                inputAction == "cursor_scroll" ||
                                inputAction.startsWith("cursor_text:") ||
                                inputAction.startsWith("cursor_key:") -> {
                                if (!a11y.isEnabled(this@UnifyPeerService) || !a11y.enabled.value) {
                                    false to a11y.ERROR_ACCESSIBILITY_DISABLED
                                } else when {
                                    inputAction.startsWith("edge_enter") ->
                                        a11y.executeEdgeEnter(inputAction, dx, dy)
                                    inputAction == "edge_leave" -> {
                                        val hidden = a11y.edgeLeave()
                                        hidden to if (hidden) "Cursor hidden" else a11y.ERROR_ACCESSIBILITY_DISABLED
                                    }
                                    inputAction == "cursor_move" -> {
                                        val moved = a11y.cursorMove(dx, dy)
                                        moved to if (moved) "Cursor moved" else "Screen is off or locked"
                                    }
                                    inputAction == "cursor_click" -> {
                                        val clicked = a11y.cursorClick()
                                        clicked to if (clicked) "Cursor click dispatched" else "Screen is off or locked"
                                    }
                                    inputAction == "cursor_right_click" -> {
                                        val rclicked = a11y.cursorRightClick()
                                        rclicked to if (rclicked) "Cursor right-click dispatched" else "Screen is off or locked"
                                    }
                                    inputAction == "cursor_scroll" -> {
                                        val scrolled = a11y.cursorScroll(dy)
                                        scrolled to if (scrolled) "Cursor scroll dispatched" else "Screen is off or locked"
                                    }
                                    inputAction.startsWith("cursor_text:") -> {
                                        val entered = a11y.cursorText(inputAction.removePrefix("cursor_text:"))
                                        entered to if (entered) "Text entered" else "Focus a text field on Android first."
                                    }
                                    else -> {
                                        val keyOk = a11y.cursorKey(inputAction.removePrefix("cursor_key:"))
                                        keyOk to if (keyOk) "Key dispatched" else "Key action unavailable"
                                    }
                                }
                            }
                            else -> a11y.execute(inputAction, dx, dy)
                        }
                        if (!ok) failureReason = msg
                        ok
                    }
                    else -> {
                        failureReason = "Unsupported action on Android."
                        false
                    }
                }
            }
        } catch (e: Exception) {
            Log.w(TAG, "Native action failed", e)
            failureReason = e.message?.take(180) ?: "Native execution error."
            false
        }
        UnifyCoreBridge.nativeCompleteActionWithReason(requestId, if (success) 1 else 0, failureReason)
    }

    private fun sendGalleryOriginal(job: GalleryJob) {
        var staged: File? = null
        try {
            val uri = UnifyGallery.originalUri(job.peer, job.item) ?: error("Gallery selection was removed")
            val file = File.createTempFile("gallery-", ".original", cacheDir)
            staged = file
            UnifyDocuments.stageDocument(contentResolver, uri, file)
            val result = UnifyCoreBridge.nativeSendGalleryFile(job.peer, job.item, job.download, file.absolutePath)
            if (result.startsWith("error:")) _lastError.value = result
        } catch (e: Exception) {
            _lastError.value = "Gallery original could not be sent: ${e.message ?: e.javaClass.simpleName}"
        } finally {
            staged?.delete()
        }
    }

    private fun stopPeerEngine() {
        actionJob?.cancel()
        actionJob = null
        galleryJob?.cancel()
        galleryJob = null
        while (galleryQueue.tryReceive().isSuccess) { }
        UnifyGallery.clearSharedSources()
        ringTimeout?.cancel()
        UnifyAlarm.stopLocalRing(this)
        pollJob?.cancel()
        pollJob = null
        try {
            discovery.stopAll()
        } catch (_: Throwable) {
        }
        try {
            UnifyCoreBridge.nativeStopPeerRuntime()
        } catch (_: Throwable) {
        }
        refreshSnapshot()
    }

    private fun refreshSnapshot() {
        try {
            val json = UnifyCoreBridge.nativeGetRuntimeState()
            _runtimeStateJson.value = json
            val snapshot = JSONObject(json)
            updateHandoffNotification(snapshot)
            updateCommunicationNotification(snapshot)
            updateMediaRequestNotification(snapshot)
            updateForwardedNotification(snapshot)
            updateReceivedFileNotification(snapshot)
        } catch (_: Throwable) {
        }
    }

    @Synchronized
    private fun updateMediaRequestNotification(snapshot: JSONObject) {
        val sessions = snapshot.optJSONArray("media_sessions") ?: return
        val request = (0 until sessions.length()).mapNotNull { sessions.optJSONObject(it) }.firstOrNull { s ->
            val state = s.optString("state")
            val dir = s.optString("direction")
            val kind = s.optString("kind")
            (dir == "source" && state == "pending") ||
                (kind == "windows_display" && dir == "viewer" && state in setOf("pending", "active"))
        }
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (request == null) { manager.cancel(4206); notifiedMediaRequest = null; return }
        val id = request.optString("session_id")
        val kind = request.optString("kind")
        if (notifiedMediaRequest == id || !manager.areNotificationsEnabled()) return
        val (title, body) = when (kind) {
            "android_camera" -> "Webcam request" to "Tap to approve or decline sharing your camera with your PC"
            "wireless_mic" -> "Microphone request" to "Tap to approve or decline sharing your microphone with your PC"
            "windows_display" -> "Extended display ready" to "Tap to open your Windows extended display fullscreen"
            else -> "Screen sharing request" to "Tap to approve or decline sharing your screen with your PC"
        }
        val openIntent = Intent(this, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            .putExtra("open_media_session_id", id)
            .putExtra("open_media_kind", kind)
        val open = PendingIntent.getActivity(this, 4206, openIntent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val acceptIntent = Intent(openIntent).putExtra("open_media_auto_accept", true)
        val accept = PendingIntent.getActivity(this, 4207, acceptIntent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val declineIntent = Intent(this, UnifyPeerService::class.java)
            .setAction(ACTION_DECLINE_MEDIA)
            .putExtra("session_id", id)
        val decline = PendingIntent.getService(this, 4208, declineIntent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val icon = when (kind) {
            "android_camera" -> android.R.drawable.ic_menu_camera
            "wireless_mic" -> android.R.drawable.ic_btn_speak_now
            else -> android.R.drawable.ic_menu_view
        }
        manager.notify(4206, Notification.Builder(this, "unify_media_request")
            .setSmallIcon(icon)
            .setContentTitle(title)
            .setContentText(body)
            .setContentIntent(open)
            .addAction(Notification.Action.Builder(null, if (kind == "windows_display") "Open" else "Accept", accept).build())
            .addAction(Notification.Action.Builder(null, "Decline", decline).build())
            .setAutoCancel(true)
            .build())
        notifiedMediaRequest = id
    }

    @Synchronized
    private fun updateCommunicationNotification(snapshot: JSONObject) {
        val offers = snapshot.optJSONArray("pending_communications") ?: return
        val ids = (0 until offers.length()).mapNotNull { offers.optJSONObject(it)?.optString("offer_id") }.toSet()
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (ids.isEmpty()) {
            manager.cancel(4205)
            notifiedCommunications = emptySet()
            return
        }
        if (ids == notifiedCommunications || !manager.areNotificationsEnabled()) return
        val open = PendingIntent.getActivity(this, 4205, Intent(this, MainActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        manager.notify(4205, Notification.Builder(this, "unify_communications")
            .setSmallIcon(android.R.drawable.ic_menu_call).setContentTitle("Communication request")
            .setContentText("Open Unify to review a call or message request from a paired device")
            .setContentIntent(open).setAutoCancel(true).setVisibility(Notification.VISIBILITY_PRIVATE).build())
        notifiedCommunications = ids
    }

    @Synchronized
    private fun updateHandoffNotification(snapshot: JSONObject) {
        val offers = snapshot.optJSONArray("pending_handoffs") ?: return
        val active = (0 until offers.length()).mapNotNull { offers.optJSONObject(it)?.optString("activity_id") }.toSet()
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (active.isEmpty()) {
            manager.cancel(4202)
            notifiedHandoffs = emptySet()
            return
        }
        if (active == notifiedHandoffs || !manager.areNotificationsEnabled()) return
        val open = PendingIntent.getActivity(this, 4202, Intent(this, MainActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val notification = Notification.Builder(this, "unify_handoff")
            .setSmallIcon(android.R.drawable.ic_menu_share)
            .setContentTitle("Incoming link")
            .setContentText("Open Unify to review ${active.size} pending link(s)")
            .setContentIntent(open).setAutoCancel(true).build()
        manager.notify(4202, notification)
        notifiedHandoffs = active
    }

    private fun postRingingNotification() {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (!manager.areNotificationsEnabled()) return
        val stopIntent = PendingIntent.getService(
            this, 4210, Intent(this, UnifyPeerService::class.java).setAction(ACTION_STOP_RING),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val openIntent = PendingIntent.getActivity(
            this, 4212, Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        manager.notify(
            4210,
            Notification.Builder(this, "unify_handoff")
                .setSmallIcon(android.R.drawable.ic_lock_idle_alarm)
                .setContentTitle("Find Device ringing")
                .setContentText("Tap Stop ringing to silence this device")
                .setContentIntent(openIntent)
                .addAction(Notification.Action.Builder(null, "Stop ringing", stopIntent).build())
                .setOngoing(true)
                .build(),
        )
    }

    private fun postPendingClipboardNotification(text: String) {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (!manager.areNotificationsEnabled()) return
        val openIntent = PendingIntent.getActivity(
            this, 4211,
            Intent(this, MainActivity::class.java).putExtra("apply_pending_clipboard", true),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        manager.notify(
            4211,
            Notification.Builder(this, "unify_handoff")
                .setSmallIcon(android.R.drawable.ic_menu_edit)
                .setContentTitle("Clipboard from PC")
                .setContentText("Tap to copy: ${text.take(60)}")
                .setContentIntent(openIntent)
                .setAutoCancel(true)
                .build(),
        )
    }

    @Synchronized
    private fun updateForwardedNotification(snapshot: JSONObject) {
        val entries = snapshot.optJSONArray("forwarded_notifications") ?: return
        val ids = (0 until entries.length()).mapNotNull { index ->
            entries.optJSONObject(index)?.let { it.optString("from_peer") + ":" + it.optString("notification_id") }
        }.toSet()
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (ids.isEmpty()) {
            manager.cancel(4203)
            notifiedForwarded = emptySet()
            return
        }
        if (ids == notifiedForwarded || !manager.areNotificationsEnabled()) return
        val latest = entries.optJSONObject(0)
        val nTitle = latest?.let {
            val app = it.optString("app_label")
            val t = it.optString("title")
            if (t.isNotBlank()) "$app — $t" else app.ifBlank { "Forwarded notification" }
        } ?: "Forwarded notification"
        val nBody = latest?.optString("preview")?.ifBlank { "Open Unify to review ${ids.size} notification(s)" }
            ?: "Open Unify to review ${ids.size} notification(s)"
        val open = PendingIntent.getActivity(this, 4203, Intent(this, MainActivity::class.java).putExtra("show_notifications", true), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val notification = Notification.Builder(this, "unify_forwarded")
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle(nTitle)
            .setContentText(nBody)
            .setContentIntent(open).setAutoCancel(true).build()
        manager.notify(4203, notification)
        notifiedForwarded = ids
    }

    private fun exportToPublicDownloads(sourcePath: String, displayName: String): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return false
        val src = File(sourcePath)
        if (!src.isFile) return false
        return runCatching {
            val mime = android.webkit.MimeTypeMap.getSingleton()
                .getMimeTypeFromExtension(src.extension.lowercase()) ?: "application/octet-stream"
            val values = android.content.ContentValues().apply {
                put(android.provider.MediaStore.Downloads.DISPLAY_NAME, displayName)
                put(android.provider.MediaStore.Downloads.MIME_TYPE, mime)
                put(android.provider.MediaStore.Downloads.RELATIVE_PATH, "${android.os.Environment.DIRECTORY_DOWNLOADS}/Unify")
                put(android.provider.MediaStore.Downloads.IS_PENDING, 1)
            }
            val uri = contentResolver.insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: return false
            contentResolver.openOutputStream(uri)?.use { out ->
                src.inputStream().use { inp -> inp.copyTo(out, 256 * 1024) }
            }
            values.clear()
            values.put(android.provider.MediaStore.Downloads.IS_PENDING, 0)
            contentResolver.update(uri, values, null, null)
            true
        }.getOrDefault(false)
    }

    @Synchronized
    private fun updateReceivedFileNotification(snapshot: JSONObject) {
        val transfers = snapshot.optJSONArray("transfers") ?: return
        val completed = (0 until transfers.length()).mapNotNull { transfers.optJSONObject(it) }
            .filter { it.optString("direction") == "received" && it.optString("state") == "completed" && System.currentTimeMillis() - it.optLong("updated_at_ms") < 60_000 }
        val ids = completed.map { it.optString("transfer_id") }.toSet()
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (ids.isEmpty() || ids == notifiedFiles || !manager.areNotificationsEnabled()) return
        val newItems = completed.filter { it.optString("transfer_id") !in notifiedFiles }
        var exportedCount = 0
        for (item in newItems) {
            val savedPath = item.optString("saved_path")
            val name = item.optString("file_name").ifBlank { "file" }
            if (savedPath.isNotBlank() && exportToPublicDownloads(savedPath, name)) {
                exportedCount++
            }
        }
        val latestName = newItems.firstOrNull()?.optString("file_name")?.takeIf { it.isNotBlank() } ?: "file(s)"
        val body = if (exportedCount > 0) {
            "Saved $latestName to Downloads/Unify/"
        } else {
            "Open Unify Files to view $latestName"
        }
        val open = PendingIntent.getActivity(this, 4204, Intent(this, MainActivity::class.java).putExtra("show_transfers", true), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val notification = Notification.Builder(this, "unify_files")
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentTitle(if (newItems.size > 1) "${newItems.size} files received" else "File received")
            .setContentText(body)
            .setContentIntent(open).setAutoCancel(true).build()
        manager.notify(4204, notification)
        notifiedFiles = ids
    }

    private fun sampleHealth() {
        try {
            val battery = getSystemService(Context.BATTERY_SERVICE) as? android.os.BatteryManager
            val percent = battery?.getIntProperty(android.os.BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: -1
            val fs = android.os.StatFs(filesDir.path)
            UnifyCoreBridge.nativeUpdateLocalHealth(percent, if (battery?.isCharging == true) 1 else 0, fs.availableBytes, fs.totalBytes)
        } catch (e: Exception) { Log.w(TAG, "Health sample unavailable", e) }
    }

    private fun detectDeviceType(): String {
        val sw = resources.configuration.smallestScreenWidthDp
        return if (sw >= 600) "tablet" else "phone"
    }

    private fun ensureNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            try {
                val mgr = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
                val channel = NotificationChannel(
                    CHANNEL_ID,
                    "Unify Peer Connectivity",
                    NotificationManager.IMPORTANCE_LOW,
                ).apply {
                    description = "Shows when Unify is available for local peer-to-peer connections."
                }
                mgr.createNotificationChannel(channel)
                mgr.createNotificationChannel(NotificationChannel("unify_handoff", "Incoming links", NotificationManager.IMPORTANCE_DEFAULT))
                mgr.createNotificationChannel(NotificationChannel("unify_forwarded", "Forwarded notifications", NotificationManager.IMPORTANCE_DEFAULT))
                mgr.createNotificationChannel(NotificationChannel("unify_media_request", "Screen sharing requests", NotificationManager.IMPORTANCE_DEFAULT))
                mgr.createNotificationChannel(NotificationChannel("unify_communications", "Communication requests", NotificationManager.IMPORTANCE_DEFAULT))
                mgr.createNotificationChannel(NotificationChannel("unify_files", "Received files", NotificationManager.IMPORTANCE_DEFAULT))
            } catch (e: Throwable) {
                Log.w(TAG, "Notification channel creation failed", e)
            }
        }
    }

    private fun buildNotification(text: String): Notification {
        val openIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        return builder
            .setContentTitle("Unify")
            .setContentText(text)
            .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth)
            .setContentIntent(openIntent)
            .setOngoing(true)
            .build()
    }

    private fun updateNotification(text: String) {
        try {
            val mgr = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
            mgr.notify(NOTIFICATION_ID, buildNotification(text))
        } catch (e: Throwable) {
            Log.w(TAG, "Notification update skipped", e)
        }
    }

    override fun onDestroy() {
        stopPeerEngine()
        serviceScope.cancel()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        private const val TAG = "UnifyPeerService"
        const val CHANNEL_ID = "unify_peer_runtime"
        const val NOTIFICATION_ID = 4201
        const val ACTION_START = "org.unify.app.action.START_PEER"
        const val ACTION_PAUSE = "org.unify.app.action.PAUSE_PEER"
        const val ACTION_RESUME = "org.unify.app.action.RESUME_PEER"
        const val ACTION_STOP = "org.unify.app.action.STOP_PEER"
        const val ACTION_RESTART_DISCOVERY = "org.unify.app.action.RESTART_DISCOVERY"
        const val ACTION_DECLINE_MEDIA = "org.unify.app.action.DECLINE_MEDIA"
        const val ACTION_STOP_RING = "org.unify.app.action.STOP_RING"

        fun restartDiscovery(context: Context) {
            try {
                val intent = Intent(context, UnifyPeerService::class.java).setAction(ACTION_RESTART_DISCOVERY)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            } catch (e: Throwable) {
                Log.w(TAG, "restartDiscovery failed", e)
            }
        }

        private val _runtimeStateJson = MutableStateFlow("{}")
        val runtimeStateJson: StateFlow<String> = _runtimeStateJson.asStateFlow()

        private val _lastError = MutableStateFlow<String?>(null)
        val lastError: StateFlow<String?> = _lastError.asStateFlow()

        private val _initState = MutableStateFlow("not_initialized")
        val initState: StateFlow<String> = _initState.asStateFlow()

        fun start(context: Context) {
            try {
                val intent = Intent(context, UnifyPeerService::class.java).setAction(ACTION_START)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            } catch (e: Throwable) {
                Log.e(TAG, "Failed to launch UnifyPeerService", e)
                _lastError.value = "Could not start peer service: ${e.message ?: e.javaClass.simpleName}"
                _initState.value = "recoverable_error"
            }
        }

        fun setAvailability(context: Context, mode: String) {
            try {
                val action = when (mode) {
                    "paused" -> ACTION_PAUSE
                    "offline" -> ACTION_STOP
                    else -> ACTION_RESUME
                }
                val intent = Intent(context, UnifyPeerService::class.java).setAction(action)
                if (mode == "available" || mode == "paused") {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        context.startForegroundService(intent)
                    } else {
                        context.startService(intent)
                    }
                } else {
                    context.startService(intent)
                }
            } catch (e: Throwable) {
                Log.e(TAG, "Failed to change availability to $mode", e)
                _lastError.value = "Availability change failed: ${e.message ?: e.javaClass.simpleName}"
            }
        }
    }
}
