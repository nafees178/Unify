package org.unify.app.ui.redesign

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import org.unify.app.media.UnifyCameraStreamService
import org.unify.app.media.UnifyDisplayViewerActivity
import org.unify.app.media.UnifyGallery
import org.unify.app.media.UnifyGalleryBackup
import org.unify.app.media.UnifyMediaControl
import org.unify.app.media.UnifyScreenCaptureService
import org.unify.app.scanner.UnifyScanner
import org.unify.app.audio.UnifyAudioSessionService
import org.unify.app.discovery.UnifyDiscovery
import org.unify.app.service.UnifyPeerService
import org.unify.app.storage.UnifyDocuments
import org.unify.app.stylus.UnifyStylusPad
import org.unify.app.ui.AudioStreamingPanel
import org.unify.app.ui.CommunicationsPanel
import org.unify.app.ui.FolderSyncPanel
import org.unify.app.ui.QrCodePanel
import org.unify.app.ui.QrScannerPanel
import org.unify.app.ui.RemoteGalleryPanel
import org.unify.app.ui.theme.UnifyTheme
import org.unify.bridge.UnifyCoreBridge

private sealed interface SubRoute {
    data object None : SubRoute
    data class DeviceDetail(val peerId: String) : SubRoute
    data class RemoteControl(val peerId: String?, val tab: Int = 0) : SubRoute
    data object Gallery : SubRoute
    data object GalleryManager : SubRoute
    data object QrPairing : SubRoute
    data object Troubleshooter : SubRoute
    data class Files(val peerId: String?) : SubRoute
    data class Sync(val peerId: String?) : SubRoute
    data class Clipboard(val peerId: String?) : SubRoute
    data class Inbox(val peerId: String?) : SubRoute
    data class Audio(val peerId: String?) : SubRoute
    data class Camera(val peerId: String?) : SubRoute
    data class Display(val peerId: String?) : SubRoute
    data class Stylus(val peerId: String?) : SubRoute
    data class Calls(val peerId: String?) : SubRoute
    data object Scanner : SubRoute
    data object Appearance : SubRoute
    data object Diagnostics : SubRoute
    data object PermissionWizard : SubRoute
    data object NotificationSettings : SubRoute
    data object About : SubRoute
}

private val RECOMMENDED_PEER_PERMISSIONS = listOf(
    "files",
    "clipboard",
    "input",
    "gallery",
    "notifications",
    "media",
    "health",
    "health_share",
    "handoff",
    "ring",
)

private fun buildRecommendedPermissionItems(
    peerName: String,
    allowed: Set<String>,
): List<UnifyPermissionSheetItem> = listOf(
    UnifyPermissionSheetItem("files", "Send & receive files", "Transfer photos, docs & folders", UnifyIcon.Files, "files" in allowed),
    UnifyPermissionSheetItem("clipboard", "Shared clipboard", "Sync copied text with $peerName", UnifyIcon.Clipboard, "clipboard" in allowed),
    UnifyPermissionSheetItem("input", "Remote input", "Allow touchpad & keyboard actions", UnifyIcon.Control, "input" in allowed),
    UnifyPermissionSheetItem("gallery", "Gallery sharing", "Browse and back up your photos", UnifyIcon.Gallery, "gallery" in allowed),
    UnifyPermissionSheetItem("notifications", "Notifications", "Mirror alerts between devices", UnifyIcon.Bell, "notifications" in allowed),
    UnifyPermissionSheetItem("media", "Media controls", "Play, pause & control volume", UnifyIcon.Audio, "media" in allowed),
    UnifyPermissionSheetItem("health", "Device health", "View $peerName battery & status", UnifyIcon.Activity, "health" in allowed),
    UnifyPermissionSheetItem("health_share", "Share battery & storage", "Show phone battery on $peerName", UnifyIcon.Activity, "health_share" in allowed),
    UnifyPermissionSheetItem("handoff", "Link handoff", "Open URLs sent from $peerName", UnifyIcon.Handoff, "handoff" in allowed),
    UnifyPermissionSheetItem("ring", "Find Device ring", "Play alert sound when requested", UnifyIcon.Find, "ring" in allowed),
)

private fun JSONArray?.toObjectList(): List<JSONObject> {
    if (this == null) return emptyList()
    return (0 until length()).mapNotNull { optJSONObject(it) }
}

@Composable
fun UnifyRedesignApp(
    initialSharedText: String?,
    showNotifications: Boolean,
    showTransfers: Boolean,
    openMediaSessionId: String? = null,
    openMediaKind: String? = null,
    openMediaAutoAccept: Boolean = false,
    onClearOpenMedia: () -> Unit = {},
    sharedUris: List<Uri> = emptyList(),
    onClearSharedUris: () -> Unit = {},
) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("unify_prefs", Context.MODE_PRIVATE) }
    var themeMode by remember { mutableStateOf(prefs.getString("theme_mode", "dark") ?: "dark") }
    val darkTheme = when (themeMode) {
        "light" -> false
        "dark" -> true
        else -> androidx.compose.foundation.isSystemInDarkTheme()
    }

    UnifyTheme(darkTheme = darkTheme) {
        val scope = rememberCoroutineScope()
        var currentTab by remember {
            mutableStateOf(
                when {
                    showNotifications -> UnifyNavTab.Activity
                    showTransfers -> UnifyNavTab.Activity
                    else -> UnifyNavTab.Home
                },
            )
        }
        var subRoute by remember {
            mutableStateOf<SubRoute>(
                when {
                    sharedUris.isNotEmpty() -> SubRoute.Files(null)
                    initialSharedText != null -> SubRoute.Clipboard(null)
                    else -> SubRoute.None
                },
            )
        }
        LaunchedEffect(sharedUris) {
            if (sharedUris.isNotEmpty()) subRoute = SubRoute.Files(null)
        }
        var statusMessage by remember { mutableStateOf<String?>(null) }
        var pairingStatus by remember { mutableStateOf<String?>(null) }
        var pairingIsError by remember { mutableStateOf(false) }
        var pairingError by remember { mutableStateOf<FriendlyError?>(null) }
        var pairingBusy by remember { mutableStateOf(false) }
        var lastQrPayload by remember { mutableStateOf<String?>(null) }
        var confirmedPairingIds by remember { mutableStateOf(setOf<String>()) }
        var dismissedPairingPopupIds by remember { mutableStateOf(setOf<String>()) }
        var pendingAutoGrantNames by remember { mutableStateOf(setOf<String>()) }
        var prePairTrustedIds by remember { mutableStateOf(setOf<String>()) }
        var awaitingAutoGrant by remember { mutableStateOf(false) }
        var promptedPermPeerIds by remember {
            mutableStateOf(
                prefs.getStringSet("auto_perm_prompted_peers", emptySet())?.toSet().orEmpty(),
            )
        }
        var autoPermSheetPeerId by remember { mutableStateOf<String?>(null) }
        var selfInitiatedDisplayIds by remember { mutableStateOf(setOf<String>()) }
        var devicePermissionError by remember { mutableStateOf<FriendlyError?>(null) }
        var camUseFront by remember { mutableStateOf(true) }
        var camIs1080p by remember { mutableStateOf(false) }
        var camFps by remember { mutableIntStateOf(30) }
        var showRestrictedGuide by remember { mutableStateOf(false) }
        var revokeHintPermName by remember { mutableStateOf<String?>(null) }

        val initState by UnifyPeerService.initState.collectAsState()
        val serviceLastError by UnifyPeerService.lastError.collectAsState()
        val runtimeJson by UnifyPeerService.runtimeStateJson.collectAsState()
        val snapshot = remember(runtimeJson) { runCatching { JSONObject(runtimeJson) }.getOrDefault(JSONObject()) }
        val trustedPeers = remember(snapshot) { snapshot.optJSONArray("trusted_peers").toObjectList() }
        val discoveredPeers = remember(snapshot) { snapshot.optJSONArray("discovered_peers").toObjectList() }
        val pendingPairings = remember(snapshot) { snapshot.optJSONArray("pending_pairings").toObjectList() }
        val pendingHandoffs = remember(snapshot) { snapshot.optJSONArray("pending_handoffs").toObjectList() }
        val forwardedNotifications = remember(snapshot) { snapshot.optJSONArray("forwarded_notifications").toObjectList() }
        val transfers = remember(snapshot) { snapshot.optJSONArray("transfers").toObjectList() }
        val mediaSessions = remember(snapshot) { snapshot.optJSONArray("media_sessions").toObjectList() }
        val activeSessions = remember(mediaSessions) { mediaSessions.filter { it.optString("state") in setOf("pending", "active") } }
        // Do NOT count ongoing active sessions as unread requests.
        val requestCount = pendingPairings.size + pendingHandoffs.size
        val localDeviceName = snapshot.optString("device_name").ifBlank { Build.MODEL ?: "My Phone" }
        val firstOnlinePc = trustedPeers.firstOrNull {
            it.optBoolean("online") && it.optString("device_type").lowercase() in setOf("desktop", "laptop", "windows")
        } ?: trustedPeers.firstOrNull { it.optBoolean("online") }

        // Auto-clear stale "Device is offline" banners once any paired device is online.
        LaunchedEffect(trustedPeers) {
            if (pairingIsError &&
                pairingError?.title.equals("Device is offline", ignoreCase = true) &&
                trustedPeers.any { it.optBoolean("online") }
            ) {
                pairingIsError = false
                pairingError = null
                pairingStatus = null
            }
        }

        // Prune locally-confirmed and dismissed pairing IDs once pairings finish or expire.
        LaunchedEffect(pendingPairings) {
            val currentIds = pendingPairings.map { it.optString("request_id") }.toSet()
            if (confirmedPairingIds.any { it !in currentIds }) {
                confirmedPairingIds = confirmedPairingIds.intersect(currentIds)
            }
            if (dismissedPairingPopupIds.any { it !in currentIds }) {
                dismissedPairingPopupIds = dismissedPairingPopupIds.intersect(currentIds)
            }
        }

        // Single conflated channel for stylus events (prevents spawning a coroutine per ACTION_MOVE).
        val stylusChannel = remember { Channel<Pair<String, String>>(Channel.CONFLATED) }
        LaunchedEffect(stylusChannel) {
            for ((pid, payload) in stylusChannel) {
                withContext(Dispatchers.IO) {
                    UnifyCoreBridge.nativeSendPeerInput(pid, "stylus:$payload", 0, 0)
                }
            }
        }

        fun notify(msg: String) {
            val safe = if (UnifyErrorCopy.isErrorResponse(msg)) UnifyErrorCopy.shortMessage(msg) else msg
            statusMessage = safe
            Toast.makeText(context, safe, Toast.LENGTH_SHORT).show()
        }

        fun markPeerPrompted(peerId: String) {
            if (peerId.isBlank()) return
            val next = promptedPermPeerIds + peerId
            promptedPermPeerIds = next
            prefs.edit().putStringSet("auto_perm_prompted_peers", HashSet(next)).apply()
        }

        fun grantAllRecommended(peerId: String, silent: Boolean = false) {
            if (peerId.isBlank()) return
            devicePermissionError = null
            scope.launch(Dispatchers.IO) {
                var failed: String? = null
                for (feat in RECOMMENDED_PEER_PERMISSIONS) {
                    val res = UnifyCoreBridge.nativeSetNativePermission(peerId, feat, 1)
                    if (UnifyErrorCopy.isErrorResponse(res) && failed == null) {
                        failed = res
                    }
                }
                withContext(Dispatchers.Main) {
                    if (failed != null) {
                        val friendly = UnifyErrorCopy.format(failed)
                        devicePermissionError = friendly
                        notify(UnifyErrorCopy.shortMessage(failed))
                    } else if (!silent) {
                        notify("Enabled all recommended permissions")
                    }
                }
            }
        }

        // Auto-apply recommended permissions as soon as a newly paired peer appears in trustedPeers.
        LaunchedEffect(trustedPeers, awaitingAutoGrant, pendingAutoGrantNames) {
            if (!awaitingAutoGrant && pendingAutoGrantNames.isEmpty()) return@LaunchedEffect
            val newlyTrusted = trustedPeers.filter { peer ->
                val pid = peer.optString("peer_id")
                val pname = peer.optString("name")
                (awaitingAutoGrant && pid.isNotBlank() && pid !in prePairTrustedIds) ||
                    (pname.isNotBlank() && pname in pendingAutoGrantNames)
            }
            if (newlyTrusted.isNotEmpty()) {
                newlyTrusted.forEach { peer ->
                    val pid = peer.optString("peer_id")
                    val pname = peer.optString("name")
                    markPeerPrompted(pid)
                    grantAllRecommended(pid, silent = false)
                    pendingAutoGrantNames = pendingAutoGrantNames - pname
                }
                awaitingAutoGrant = false
                prePairTrustedIds = emptySet()
            }
        }

        // Auto-prompt the recommended permissions bottom sheet ONCE per connected PC with missing permissions.
        val activePairingPopup = pendingPairings.firstOrNull { it.optString("request_id") !in dismissedPairingPopupIds }
        LaunchedEffect(trustedPeers, activePairingPopup?.optString("request_id"), promptedPermPeerIds, autoPermSheetPeerId, awaitingAutoGrant) {
            if (autoPermSheetPeerId != null || activePairingPopup != null || awaitingAutoGrant) return@LaunchedEffect
            val candidate = trustedPeers.firstOrNull { peer ->
                val pid = peer.optString("peer_id")
                val online = peer.optBoolean("online")
                val isPc = peer.optString("device_type").lowercase() in setOf("desktop", "laptop", "windows")
                val allowedArr = peer.optJSONArray("allowed_native_actions")
                val allowed = (0 until (allowedArr?.length() ?: 0)).mapNotNull { allowedArr?.optString(it) }.toSet()
                online && isPc && pid.isNotBlank() && pid !in promptedPermPeerIds &&
                    RECOMMENDED_PEER_PERMISSIONS.any { it !in allowed }
            }
            if (candidate != null) {
                autoPermSheetPeerId = candidate.optString("peer_id")
            }
        }

        // Launch permissions / runtime once
        val notifPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
        var mediaPermRefresh by remember { mutableIntStateOf(0) }
        val lifecycleOwner = LocalLifecycleOwner.current
        DisposableEffect(lifecycleOwner) {
            val observer = LifecycleEventObserver { _, event ->
                if (event == Lifecycle.Event.ON_RESUME) {
                    mediaPermRefresh++
                }
            }
            lifecycleOwner.lifecycle.addObserver(observer)
            onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
        }
        val galleryPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
            mediaPermRefresh++
            val pcId = firstOnlinePc?.optString("peer_id")
            if (pcId != null && UnifyGallery.hasMediaStorePermission(context)) {
                scope.launch(Dispatchers.IO) {
                    runCatching {
                        UnifyCoreBridge.nativeSetNativePermission(pcId, "gallery", 1)
                        UnifyGallery.shareMediaStore(context, pcId, null)
                    }.onSuccess { msg ->
                        withContext(Dispatchers.Main) { notify(msg.toString()) }
                    }
                }
            }
        }
        val camPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (!granted) notify("Camera permission declined")
        }
        var pendingCamSessionId by remember { mutableStateOf<String?>(null) }
        val camStreamPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            val sid = pendingCamSessionId
            pendingCamSessionId = null
            if (sid != null) {
                if (granted) {
                    val w = if (camIs1080p) 1920 else 1280
                    val h = if (camIs1080p) 1080 else 720
                    val br = if (camIs1080p) 4500 else 3000
                    runCatching { UnifyCameraStreamService.start(context, sid, camUseFront, w, h, camFps, br) }
                        .onSuccess { notify("Webcam streaming started") }
                        .onFailure {
                            UnifyCoreBridge.nativeStopMediaSession(sid)
                            notify(UnifyErrorCopy.shortMessage(it.message ?: "Webcam could not start"))
                        }
                } else {
                    UnifyCoreBridge.nativeStopMediaSession(sid)
                    notify("Camera permission required for webcam sharing.")
                }
            }
        }
        var pendingMicSessionId by remember { mutableStateOf<String?>(null) }
        val micStreamPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            val sid = pendingMicSessionId
            pendingMicSessionId = null
            if (sid != null) {
                if (granted) {
                    runCatching { UnifyAudioSessionService.start(context, sid, true) }
                        .onSuccess { notify("Microphone sharing started") }
                        .onFailure {
                            UnifyCoreBridge.nativeStopMediaSession(sid)
                            notify(UnifyErrorCopy.shortMessage(it.message ?: "Microphone could not start"))
                        }
                } else {
                    UnifyCoreBridge.nativeStopMediaSession(sid)
                    notify("Microphone permission required for wireless mic.")
                }
            }
        }
        val wizardPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
            mediaPermRefresh++
        }
        var dismissedMediaIds by remember { mutableStateOf(setOf<String>()) }
        val filePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
            val target = firstOnlinePc?.optString("peer_id") ?: run {
                notify("No online paired device selected.")
                return@rememberLauncherForActivityResult
            }
            if (uris.isEmpty()) {
                notify("No files selected.")
                return@rememberLauncherForActivityResult
            }
            scope.launch(Dispatchers.IO) {
                var sent = 0
                val errors = mutableListOf<String>()
                for (uri in uris) {
                    val outcome = runCatching {
                        val name = context.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                            if (c.moveToFirst()) c.getString(0) else null
                        }?.takeIf { it.isNotBlank() } ?: "shared-${System.currentTimeMillis()}"
                        val staged = java.io.File(context.cacheDir, "send-${System.nanoTime()}-$name")
                        UnifyDocuments.stageDocument(context.contentResolver, uri, staged)
                        val res = UnifyCoreBridge.nativeSendFileToPeer(target, staged.absolutePath, name)
                        staged.delete()
                        if (UnifyErrorCopy.isErrorResponse(res)) {
                            errors += "$name: ${UnifyErrorCopy.shortMessage(res)}"
                        } else {
                            sent++
                        }
                    }
                    outcome.exceptionOrNull()?.let { err ->
                        errors += (err.message ?: err.javaClass.simpleName)
                    }
                }
                val summary = when {
                    errors.isEmpty() -> "Sent $sent file(s)."
                    sent == 0 -> "File send failed: ${errors.first()}"
                    else -> "Sent $sent file(s); ${errors.size} failed (${errors.first()})."
                }
                withContext(Dispatchers.Main) { notify(summary) }
            }
        }
        val scanPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
            val target = firstOnlinePc?.optString("peer_id") ?: return@rememberLauncherForActivityResult
            if (uris.isEmpty()) return@rememberLauncherForActivityResult
            scope.launch(Dispatchers.IO) {
                runCatching {
                    val pdf = UnifyScanner.exportImagesToPdf(context, uris)
                    val res = UnifyCoreBridge.nativeSendFileToPeer(target, pdf.absolutePath, pdf.name)
                    pdf.delete()
                    withContext(Dispatchers.Main) {
                        notify(if (UnifyErrorCopy.isErrorResponse(res)) UnifyErrorCopy.shortMessage(res) else "Sent ${uris.size}-page PDF scan")
                    }
                }.onFailure { err ->
                    withContext(Dispatchers.Main) { notify("Scan PDF failed: ${err.message}") }
                }
            }
        }
        val captureOffer = remember { mutableStateOf<JSONObject?>(null) }
        val captureConsent = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            val offer = captureOffer.value
            captureOffer.value = null
            if (offer != null) {
                val id = offer.optString("session_id")
                if (result.resultCode == Activity.RESULT_OK && result.data != null) {
                    runCatching {
                        UnifyScreenCaptureService.start(
                            context, result.data!!, id,
                            offer.optInt("width", 1280), offer.optInt("height", 720),
                            offer.optInt("fps", 20), offer.optInt("bitrate_kbps", 2000),
                        )
                    }.onFailure {
                        UnifyCoreBridge.nativeStopMediaSession(id)
                        notify("Screen sharing could not start")
                    }
                } else {
                    UnifyCoreBridge.nativeStopMediaSession(id)
                    notify("Screen sharing declined")
                }
            }
        }

        LaunchedEffect(Unit) {
            if (Build.VERSION.SDK_INT >= 33 &&
                ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
            ) {
                runCatching { notifPerm.launch(Manifest.permission.POST_NOTIFICATIONS) }
            }
            UnifyPeerService.start(context)
            // Apply any clipboard received from PC while app was in background.
            val pendingClip = prefs.getString("pending_clipboard_text", null)
            if (!pendingClip.isNullOrBlank()) {
                val cm = context.getSystemService(ClipboardManager::class.java)
                cm?.setPrimaryClip(ClipData.newPlainText("Unify", pendingClip))
                prefs.edit().remove("pending_clipboard_text").apply()
                notify("Copied clipboard from PC")
            }
        }

        // Automatically sync Android MediaStore catalog when PC connects & permission is granted.
        LaunchedEffect(firstOnlinePc?.optString("peer_id"), mediaPermRefresh) {
            val pcId = firstOnlinePc?.optString("peer_id") ?: return@LaunchedEffect
            if (UnifyGallery.hasMediaStorePermission(context)) {
                withContext(Dispatchers.IO) {
                    val allowed = firstOnlinePc.optJSONArray("allowed_native_actions")?.let { arr ->
                        (0 until arr.length()).any { arr.optString(it) == "gallery" }
                    } == true
                    if (!allowed) UnifyCoreBridge.nativeSetNativePermission(pcId, "gallery", 1)
                    runCatching { UnifyGallery.shareMediaStore(context, pcId, null) }
                }
            }
        }

        // Foreground clipboard auto-send (Phone -> PC) respecting Private Pause & OTP suppression.
        androidx.compose.runtime.DisposableEffect(firstOnlinePc?.optString("peer_id")) {
            val cm = context.getSystemService(ClipboardManager::class.java)
            var lastSent = ""
            val listener = ClipboardManager.OnPrimaryClipChangedListener {
                if (prefs.getBoolean("private_clipboard", false)) return@OnPrimaryClipChangedListener
                val target = firstOnlinePc?.optString("peer_id") ?: return@OnPrimaryClipChangedListener
                val text = runCatching { cm?.primaryClip?.getItemAt(0)?.coerceToText(context)?.toString()?.trim() }.getOrNull().orEmpty()
                if (text.isBlank() || text == lastSent || Regex("^\\d{6,8}$").matches(text)) return@OnPrimaryClipChangedListener
                lastSent = text
                scope.launch(Dispatchers.IO) {
                    UnifyCoreBridge.nativeSendClipToPeer(target, text)
                }
            }
            cm?.addPrimaryClipChangedListener(listener)
            onDispose { cm?.removePrimaryClipChangedListener(listener) }
        }

        // Prominent local "Stop ringing" alert whenever Find Device is active.
        val isRinging by org.unify.app.alarm.UnifyAlarm.isRinging.collectAsState()
        if (isRinging) {
            androidx.compose.material3.AlertDialog(
                onDismissRequest = {},
                title = { Text("Find Device ringing") },
                text = { Text("A paired device is ringing this device. Tap Stop ringing to silence the alarm immediately.") },
                confirmButton = {
                    Button(onClick = {
                        org.unify.app.alarm.UnifyAlarm.stopLocalRing(context)
                        (context.getSystemService(Context.NOTIFICATION_SERVICE) as? android.app.NotificationManager)?.cancel(4210)
                    }) { Text("Stop ringing") }
                },
            )
        }

        BackHandler(enabled = subRoute != SubRoute.None) {
            subRoute = SubRoute.None
        }

        fun openDisplayViewer(session: JSONObject) {
            context.startActivity(
                Intent(context, UnifyDisplayViewerActivity::class.java)
                    .putExtra(UnifyDisplayViewerActivity.EXTRA_SESSION_ID, session.optString("session_id"))
                    .putExtra(UnifyDisplayViewerActivity.EXTRA_PEER_ID, session.optString("peer_id"))
                    .putExtra(UnifyDisplayViewerActivity.EXTRA_WIDTH, session.optInt("width", 1920))
                    .putExtra(UnifyDisplayViewerActivity.EXTRA_HEIGHT, session.optInt("height", 1080)),
            )
        }

        fun acceptIncomingMedia(session: JSONObject) {
            val sid = session.optString("session_id")
            val kind = session.optString("kind")
            dismissedMediaIds = dismissedMediaIds + sid
            when (kind) {
                "android_mirror" -> {
                    captureOffer.value = session
                    runCatching {
                        captureConsent.launch(context.getSystemService(MediaProjectionManager::class.java).createScreenCaptureIntent())
                    }.onFailure {
                        notify("Could not open screen-capture prompt: ${it.message}")
                    }
                }
                "android_camera" -> {
                    if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                        val w = session.optInt("width", if (camIs1080p) 1920 else 1280)
                        val h = session.optInt("height", if (camIs1080p) 1080 else 720)
                        val fps = session.optInt("fps", camFps)
                        val br = session.optInt("bitrate_kbps", if (w >= 1920) 4500 else 3000)
                        runCatching { UnifyCameraStreamService.start(context, sid, camUseFront, w, h, fps, br) }
                            .onSuccess { notify("Webcam streaming started") }
                            .onFailure {
                                UnifyCoreBridge.nativeStopMediaSession(sid)
                                notify(UnifyErrorCopy.shortMessage(it.message ?: "Webcam could not start"))
                            }
                    } else {
                        pendingCamSessionId = sid
                        camStreamPerm.launch(Manifest.permission.CAMERA)
                    }
                }
                "wireless_mic" -> {
                    if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                        runCatching { UnifyAudioSessionService.start(context, sid, true) }
                            .onSuccess { notify("Microphone sharing started") }
                            .onFailure {
                                UnifyCoreBridge.nativeStopMediaSession(sid)
                                notify(UnifyErrorCopy.shortMessage(it.message ?: "Microphone could not start"))
                            }
                    } else {
                        pendingMicSessionId = sid
                        micStreamPerm.launch(Manifest.permission.RECORD_AUDIO)
                    }
                }
                "windows_display" -> openDisplayViewer(session)
            }
        }

        // Deep-link handler for notification tap or Accept action button
        LaunchedEffect(openMediaSessionId, mediaSessions) {
            val targetId = openMediaSessionId ?: return@LaunchedEffect
            val match = mediaSessions.firstOrNull { it.optString("session_id") == targetId }
            if (match != null) {
                if (openMediaAutoAccept) {
                    onClearOpenMedia()
                    acceptIncomingMedia(match)
                } else {
                    dismissedMediaIds = dismissedMediaIds - targetId
                    onClearOpenMedia()
                }
            }
        }

        val missingOsPermCount = remember(mediaPermRefresh) {
            var count = 0
            if (Build.VERSION.SDK_INT >= 33 &&
                ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
            ) count++
            if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) count++
            if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) count++
            if (!UnifyGallery.hasMediaStorePermission(context)) count++
            if (!org.unify.app.notifications.UnifyNotificationListener.isEnabled(context)) count++
            if (!org.unify.app.input.UnifyAccessibilityService.isEnabled(context)) count++
            count
        }

        // Global incoming media/display approval dialog shown on ANY tab.
        // Avoid firing prematurely for self-initiated `windows_display` requests before the PC accepts.
        val promptSession = activeSessions.firstOrNull { s ->
            val sid = s.optString("session_id")
            val dir = s.optString("direction")
            val state = s.optString("state")
            val kind = s.optString("kind")
            sid !in dismissedMediaIds &&
                ((dir == "source" && state == "pending") ||
                    (kind == "windows_display" && dir == "viewer" && state == "active" && sid !in selfInitiatedDisplayIds))
        }
        if (promptSession != null) {
            val sid = promptSession.optString("session_id")
            val kind = promptSession.optString("kind")
            val peerName = trustedPeers.firstOrNull { it.optString("peer_id") == promptSession.optString("peer_id") }
                ?.optString("name")?.ifBlank { "Paired device" } ?: "Paired device"
            val (dTitle, dBody, acceptLabel) = when (kind) {
                "android_camera" -> Triple("Webcam request", "$peerName wants to use this device's camera as a live webcam. You can stop anytime.", "Accept & start")
                "wireless_mic" -> Triple("Microphone request", "$peerName wants to receive audio from this device's microphone.", "Accept & start")
                "windows_display" -> Triple("Extended display ready", "$peerName started an extended display for this device. Open fullscreen to view it.", "Open display")
                else -> Triple("Screen sharing request", "$peerName wants to view this device's screen. Android will show its capture consent prompt next.", "Accept & share")
            }
            androidx.compose.material3.AlertDialog(
                onDismissRequest = { dismissedMediaIds = dismissedMediaIds + sid },
                title = { Text(dTitle) },
                text = { Text(dBody) },
                confirmButton = {
                    Button(onClick = { acceptIncomingMedia(promptSession) }) {
                        Text(acceptLabel)
                    }
                },
                dismissButton = {
                    OutlinedButton(onClick = {
                        dismissedMediaIds = dismissedMediaIds + sid
                        UnifyCoreBridge.nativeStopMediaSession(sid)
                        notify("Request declined")
                    }) {
                        Text("Decline")
                    }
                },
            )
        }

        fun routeAction(key: String, peerId: String?) {
            val pid = peerId ?: firstOnlinePc?.optString("peer_id")
            when (key) {
                "files" -> subRoute = SubRoute.Files(pid)
                "gallery" -> subRoute = SubRoute.Gallery
                "clipboard" -> subRoute = SubRoute.Clipboard(pid)
                "sync" -> subRoute = SubRoute.Sync(pid)
                "control" -> subRoute = SubRoute.RemoteControl(pid, 0)
                "keyboard" -> subRoute = SubRoute.RemoteControl(pid, 1)
                "gamepad" -> subRoute = SubRoute.RemoteControl(pid, 2)
                "display" -> subRoute = SubRoute.Display(pid)
                "mirror" -> {
                    val offer = activeSessions.firstOrNull { it.optString("kind") == "android_mirror" }
                    if (offer != null) {
                        captureOffer.value = offer
                        captureConsent.launch(context.getSystemService(MediaProjectionManager::class.java).createScreenCaptureIntent())
                    } else if (pid != null) {
                        val targetPeer = trustedPeers.firstOrNull { it.optString("peer_id") == pid }
                        val targetType = targetPeer?.optString("device_type").orEmpty().lowercase()
                        if (targetType in setOf("phone", "tablet", "android")) {
                            scope.launch(Dispatchers.IO) {
                                val res = UnifyCoreBridge.nativeRequestScreenMirror(pid, 1280, 720, 30, 3500)
                                withContext(Dispatchers.Main) {
                                    if (UnifyErrorCopy.isErrorResponse(res)) {
                                        notify(UnifyErrorCopy.shortMessage(res))
                                    } else {
                                        notify("Requested screen mirror — approve on ${targetPeer?.optString("name") ?: "device"}.")
                                        openDisplayViewer(
                                            JSONObject()
                                                .put("session_id", res)
                                                .put("peer_id", pid)
                                                .put("width", 1280)
                                                .put("height", 720),
                                        )
                                    }
                                }
                            }
                        } else {
                            notify("Open Screen Mirror on your PC to mirror this device, or pick another Android device.")
                        }
                    } else {
                        notify("Select an online paired device to mirror.")
                    }
                }
                "stylus" -> subRoute = SubRoute.Stylus(pid)
                "camera" -> subRoute = SubRoute.Camera(pid)
                "mic", "audio", "media" -> subRoute = SubRoute.Audio(pid)
                "scanner" -> subRoute = SubRoute.Scanner
                "notifications" -> subRoute = SubRoute.NotificationSettings
                "inbox", "handoff" -> subRoute = SubRoute.Inbox(pid)
                "calls" -> subRoute = SubRoute.Calls(pid)
                "find" -> {
                    if (pid == null) notify("No online device selected")
                    else scope.launch(Dispatchers.IO) {
                        val r = UnifyCoreBridge.nativeSendRingToPeer(pid, 1)
                        withContext(Dispatchers.Main) { notify(if (UnifyErrorCopy.isErrorResponse(r)) UnifyErrorCopy.shortMessage(r) else "Ringing device") }
                    }
                }
                "tools" -> { subRoute = SubRoute.None; currentTab = UnifyNavTab.Tools }
                "automation" -> { subRoute = SubRoute.None; currentTab = UnifyNavTab.Tools; notify("Automation rules run on your Windows PC.") }
            }
        }

        val isWide = LocalConfiguration.current.screenWidthDp >= 600
        Scaffold(
            containerColor = MaterialTheme.colorScheme.background,
            bottomBar = {
                if (!isWide && subRoute == SubRoute.None) {
                    UnifyBottomBar(currentTab, requestCount) {
                        subRoute = SubRoute.None
                        currentTab = it
                    }
                }
            },
        ) { padding ->
            Row(Modifier.fillMaxSize().padding(padding)) {
                if (isWide) {
                    UnifyTabletRail(currentTab) {
                        subRoute = SubRoute.None
                        currentTab = it
                    }
                }
                Box(Modifier.weight(1f).fillMaxSize()) {
                    when (val r = subRoute) {
                        SubRoute.None -> when (currentTab) {
                            UnifyNavTab.Home -> {
                                val backupCfg = UnifyGalleryBackup.loadConfig(context)
                                val backupLabel = when {
                                    backupCfg.enabled && firstOnlinePc != null -> "Automatic backup on"
                                    backupCfg.enabled -> "Waiting for PC"
                                    firstOnlinePc != null -> "Ready for automatic backup"
                                    else -> "Waiting for PC"
                                }
                                val backupSubtitle = when {
                                    backupCfg.enabled && firstOnlinePc != null -> "Every ${backupCfg.intervalMinutes}m to ${backupCfg.peerName.ifBlank { firstOnlinePc.optString("name") }}"
                                    backupCfg.enabled -> "Scheduled · Will run when PC connects"
                                    firstOnlinePc != null -> "${firstOnlinePc.optString("name")} · Manage schedule & scopes"
                                    else -> "Connect your PC to back up photos"
                                }
                                RedesignedHomeScreen(
                                    trustedPeers = trustedPeers,
                                    activeSessions = activeSessions,
                                    requestCount = requestCount,
                                    backupLabel = backupLabel,
                                    backupSubtitle = backupSubtitle,
                                    backupActive = backupCfg.enabled,
                                    onQrClick = { subRoute = SubRoute.QrPairing },
                                    onRequestsClick = { currentTab = UnifyNavTab.Activity },
                                    onAddDevice = { subRoute = SubRoute.QrPairing },
                                    onOpenDevice = { subRoute = SubRoute.DeviceDetail(it) },
                                    onQuickAction = ::routeAction,
                                    onStopSession = { UnifyCoreBridge.nativeStopMediaSession(it) },
                                    onManageBackup = { subRoute = SubRoute.Gallery },
                                    missingPermissionsCount = missingOsPermCount,
                                    onOpenPermissions = { subRoute = SubRoute.PermissionWizard },
                                )
                            }
                            UnifyNavTab.Devices -> RedesignedDevicesListScreen(
                                trustedPeers = trustedPeers,
                                discoveredPeers = discoveredPeers,
                                requestCount = requestCount,
                                pairingStatus = pairingStatus,
                                pairingIsError = pairingIsError,
                                pairingError = pairingError,
                                pairingBusy = pairingBusy,
                                onQrClick = { subRoute = SubRoute.QrPairing },
                                onRequestsClick = { currentTab = UnifyNavTab.Activity },
                                onOpenDevice = {
                                    devicePermissionError = null
                                    subRoute = SubRoute.DeviceDetail(it)
                                },
                                onPairNearby = { host, port ->
                                    if (!pairingBusy) {
                                        pairingBusy = true
                                        pairingIsError = false
                                        pairingError = null
                                        pairingStatus = "Contacting $host:$port…"
                                        scope.launch(Dispatchers.IO) {
                                            val res = UnifyCoreBridge.nativeRequestPairing(host, port)
                                            withContext(Dispatchers.Main) {
                                                pairingBusy = false
                                                if (UnifyErrorCopy.isErrorResponse(res)) {
                                                    val friendly = UnifyErrorCopy.format(res)
                                                    pairingIsError = true
                                                    pairingError = friendly
                                                    pairingStatus = friendly.message
                                                    notify(UnifyErrorCopy.shortMessage(res))
                                                } else {
                                                    pairingIsError = false
                                                    pairingError = null
                                                    pairingStatus = "Pairing started — confirm the 6-digit code in Activity."
                                                    notify("Confirm verification code in Activity")
                                                    currentTab = UnifyNavTab.Activity
                                                }
                                            }
                                        }
                                    }
                                },
                                onRefreshDiscovery = {
                                    UnifyPeerService.restartDiscovery(context)
                                    notify("Restarting nearby discovery…")
                                },
                                onOpenTroubleshooter = { subRoute = SubRoute.Troubleshooter },
                            )
                            UnifyNavTab.Activity -> RedesignedActivityScreen(
                                pendingPairings = pendingPairings,
                                pendingHandoffs = pendingHandoffs,
                                forwardedNotifications = forwardedNotifications,
                                transfers = transfers,
                                mediaSessions = activeSessions,
                                requestCount = requestCount,
                                confirmedPairingIds = confirmedPairingIds,
                                onQrClick = { subRoute = SubRoute.QrPairing },
                                onRequestsClick = {},
                                onAcceptPairing = { id ->
                                    confirmedPairingIds = confirmedPairingIds + id
                                    scope.launch(Dispatchers.IO) {
                                        val res = UnifyCoreBridge.nativeAcceptPairing(id)
                                        if (UnifyErrorCopy.isErrorResponse(res)) {
                                            withContext(Dispatchers.Main) {
                                                confirmedPairingIds = confirmedPairingIds - id
                                                notify(UnifyErrorCopy.shortMessage(res))
                                            }
                                        }
                                    }
                                },
                                onRejectPairing = { id ->
                                    confirmedPairingIds = confirmedPairingIds - id
                                    scope.launch(Dispatchers.IO) { UnifyCoreBridge.nativeRejectPairing(id) }
                                },
                                onResolveHandoff = { id, open ->
                                    scope.launch {
                                        if (open) {
                                            val url = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeGetHandoffUrl(id) }
                                            if (!UnifyErrorCopy.isErrorResponse(url)) {
                                                runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
                                            } else {
                                                notify(UnifyErrorCopy.shortMessage(url))
                                            }
                                        }
                                        withContext(Dispatchers.IO) { UnifyCoreBridge.nativeResolveHandoff(id, if (open) 1 else 0) }
                                    }
                                },
                                onOpenDisplay = ::openDisplayViewer,
                                onStopMedia = { UnifyCoreBridge.nativeStopMediaSession(it) },
                            )
                            UnifyNavTab.Tools -> RedesignedToolsScreen(
                                requestCount = requestCount,
                                onQrClick = { subRoute = SubRoute.QrPairing },
                                onRequestsClick = { currentTab = UnifyNavTab.Activity },
                                onOpenTool = { routeAction(it, firstOnlinePc?.optString("peer_id")) },
                            )
                            UnifyNavTab.Settings -> RedesignedSettingsScreen(
                                deviceName = localDeviceName,
                                trustedCount = trustedPeers.size,
                                themeLabel = themeMode.replaceFirstChar { it.uppercase() } + " theme",
                                availabilityEnabled = initState == "available",
                                requestCount = requestCount,
                                onQrClick = { subRoute = SubRoute.QrPairing },
                                onRequestsClick = { currentTab = UnifyNavTab.Activity },
                                onToggleAvailability = { enabled ->
                                    UnifyCoreBridge.nativeSetAvailability(if (enabled) "available" else "paused")
                                },
                                onOpenSection = { key ->
                                    when (key) {
                                        "appearance" -> subRoute = SubRoute.Appearance
                                        "devices" -> currentTab = UnifyNavTab.Devices
                                        "gallery" -> subRoute = SubRoute.Gallery
                                        "clipboard" -> subRoute = SubRoute.Clipboard(firstOnlinePc?.optString("peer_id"))
                                        "files" -> subRoute = SubRoute.Files(firstOnlinePc?.optString("peer_id"))
                                        "notifications" -> subRoute = SubRoute.NotificationSettings
                                        "media" -> subRoute = SubRoute.Audio(firstOnlinePc?.optString("peer_id"))
                                        "control" -> subRoute = SubRoute.RemoteControl(firstOnlinePc?.optString("peer_id"), 0)
                                        "diagnostics" -> subRoute = SubRoute.Diagnostics
                                        "permissions" -> subRoute = SubRoute.PermissionWizard
                                        "about" -> subRoute = SubRoute.About
                                        "connectivity" -> subRoute = SubRoute.Troubleshooter
                                    }
                                },
                            )
                        }

                        is SubRoute.DeviceDetail -> {
                            val peer = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId }
                            if (peer == null) {
                                LaunchedEffect(r.peerId) { subRoute = SubRoute.None }
                            } else {
                                RedesignedDeviceDetailScreen(
                                    peer = peer,
                                    permissionError = devicePermissionError,
                                    onDismissPermissionError = { devicePermissionError = null },
                                    onBack = {
                                        devicePermissionError = null
                                        subRoute = SubRoute.None
                                    },
                                    onAction = ::routeAction,
                                    onTogglePermission = { pid, feat, enabled ->
                                        devicePermissionError = null
                                        scope.launch(Dispatchers.IO) {
                                            val res = UnifyCoreBridge.nativeSetNativePermission(pid, feat, if (enabled) 1 else 0)
                                            if (UnifyErrorCopy.isErrorResponse(res)) {
                                                val friendly = UnifyErrorCopy.format(res)
                                                withContext(Dispatchers.Main) {
                                                    devicePermissionError = friendly
                                                    notify(UnifyErrorCopy.shortMessage(res))
                                                }
                                            }
                                        }
                                    },
                                    onAllowAllRecommended = { pid ->
                                        markPeerPrompted(pid)
                                        grantAllRecommended(pid, silent = false)
                                    },
                                    onRevoke = { pid ->
                                        devicePermissionError = null
                                        UnifyCoreBridge.nativeRevokePeer(pid)
                                        subRoute = SubRoute.None
                                        notify("Device removed")
                                    },
                                )
                            }
                        }

                        is SubRoute.RemoteControl -> {
                            val target = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId } ?: firstOnlinePc
                            RedesignedRemoteControlScreen(
                                peer = target,
                                initialTab = r.tab,
                                onBack = { subRoute = SubRoute.None },
                                onOpenMedia = { subRoute = SubRoute.Audio(target?.optString("peer_id")) },
                                onOpenPermissions = { subRoute = SubRoute.PermissionWizard },
                            )
                        }

                        SubRoute.Gallery -> {
                            val hasPerm = remember(mediaPermRefresh) { UnifyGallery.hasMediaStorePermission(context) }
                            RedesignedGalleryScreen(
                                hasPermission = hasPerm,
                                backupTargetPeerId = firstOnlinePc?.optString("peer_id"),
                                backupTargetName = firstOnlinePc?.optString("name"),
                                onBack = { subRoute = SubRoute.None },
                                onRequestPermission = {
                                    val perms = if (Build.VERSION.SDK_INT >= 34) {
                                        arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
                                    } else if (Build.VERSION.SDK_INT == 33) {
                                        arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
                                    } else {
                                        arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
                                    }
                                    galleryPerm.launch(perms)
                                },
                                onOpenRemoteManager = { subRoute = SubRoute.GalleryManager },
                                onSendPhotos = { uris ->
                                    val target = firstOnlinePc?.optString("peer_id")
                                    if (target == null) {
                                        notify("No online PC connected")
                                    } else {
                                        scope.launch(Dispatchers.IO) {
                                            var sent = 0
                                            val errors = mutableListOf<String>()
                                            for (uri in uris) {
                                                val outcome = runCatching {
                                                    val name = context.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                                                        if (c.moveToFirst()) c.getString(0) else null
                                                    }?.takeIf { it.isNotBlank() } ?: "photo-${System.currentTimeMillis()}.jpg"
                                                    val staged = java.io.File(context.cacheDir, "gal-${System.nanoTime()}-$name")
                                                    UnifyDocuments.stageDocument(context.contentResolver, uri, staged)
                                                    val res = UnifyCoreBridge.nativeSendFileToPeer(target, staged.absolutePath, name)
                                                    staged.delete()
                                                    if (UnifyErrorCopy.isErrorResponse(res)) {
                                                        errors += "$name: ${UnifyErrorCopy.shortMessage(res)}"
                                                    } else {
                                                        sent++
                                                    }
                                                }
                                                outcome.exceptionOrNull()?.let { err ->
                                                    errors += (err.message ?: err.javaClass.simpleName)
                                                }
                                            }
                                            val summary = when {
                                                errors.isEmpty() -> "Sent $sent photo(s)."
                                                sent == 0 -> "Photo send failed: ${errors.first()}"
                                                else -> "Sent $sent photo(s); ${errors.size} failed (${errors.first()})."
                                            }
                                            withContext(Dispatchers.Main) { notify(summary) }
                                        }
                                    }
                                },
                            )
                        }

                        SubRoute.GalleryManager -> SubPageShell("Gallery sharing", { subRoute = SubRoute.Gallery }) {
                            RemoteGalleryPanel(firstOnlinePc?.optString("peer_id"), firstOnlinePc?.optString("name"), ::notify)
                        }

                        SubRoute.QrPairing -> SubPageShell("Add device", { subRoute = SubRoute.None }) {
                            var mode by remember { mutableIntStateOf(0) } // 0=Scan QR, 1=Show QR, 2=Manual, 3=My endpoint
                            var manualHost by remember { mutableStateOf("") }
                            var manualPort by remember { mutableStateOf("") }
                            var qrFeedback by remember { mutableStateOf<String?>(null) }
                            var qrError by remember { mutableStateOf<FriendlyError?>(null) }
                            var qrFailed by remember { mutableStateOf(false) }

                            UnifySegmentedTabs(listOf("Scan QR", "My QR", "Address", "Details"), mode) { mode = it }
                            Spacer(Modifier.height(6.dp))

                            when (mode) {
                                0 -> {
                                    fun connectQr(payload: String) {
                                        lastQrPayload = payload
                                        qrFailed = false
                                        qrError = null
                                        pairingBusy = true
                                        qrFeedback = "QR code detected — verifying & connecting…"
                                        scope.launch(Dispatchers.IO) {
                                            val res = UnifyCoreBridge.nativeRequestQrPairing(payload)
                                            withContext(Dispatchers.Main) {
                                                pairingBusy = false
                                                if (UnifyErrorCopy.isErrorResponse(res)) {
                                                    qrFailed = true
                                                    qrError = UnifyErrorCopy.format(res)
                                                    qrFeedback = qrError?.message
                                                } else {
                                                    qrFeedback = "Connected! Confirm the 6-digit code in Activity."
                                                    notify("Confirm verification code in Activity")
                                                    subRoute = SubRoute.None
                                                    currentTab = UnifyNavTab.Activity
                                                }
                                            }
                                        }
                                    }
                                    QrScannerPanel(
                                        paused = pairingBusy || qrFailed,
                                        statusOverride = qrFeedback,
                                        onScanned = ::connectQr,
                                    )
                                    if (qrFailed && lastQrPayload != null) {
                                        UnifyFriendlyErrorCard(
                                            error = qrError ?: UnifyErrorCopy.format(qrFeedback),
                                            tone = UnifyBannerTone.Error,
                                            actionLabel = "Retry connection",
                                            onAction = { connectQr(lastQrPayload!!) },
                                            onDismiss = {
                                                qrFailed = false
                                                qrError = null
                                                qrFeedback = null
                                            },
                                        )
                                    }
                                }
                                1 -> {
                                    QrCodePanel()
                                }
                                2 -> {
                                    UnifySurfaceCard {
                                        Text("Connect by IP address & port", style = MaterialTheme.typography.titleMedium)
                                        Text(
                                            "Open Add device → My connection details on the other device to copy its IP address and port.",
                                            style = MaterialTheme.typography.bodyMedium,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                        Spacer(Modifier.height(8.dp))
                                        OutlinedTextField(manualHost, { manualHost = it }, label = { Text("IP address (e.g. 192.168.0.103)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                                        Spacer(Modifier.height(6.dp))
                                        OutlinedTextField(manualPort, { manualPort = it }, label = { Text("Port (e.g. 54321)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                                        Spacer(Modifier.height(10.dp))
                                        Button(
                                            enabled = !pairingBusy && manualHost.isNotBlank() && (manualPort.toIntOrNull() in 1..65535),
                                            modifier = Modifier.fillMaxWidth(),
                                            onClick = {
                                                val h = manualHost.trim()
                                                val pt = manualPort.trim().toInt()
                                                pairingBusy = true
                                                qrError = null
                                                qrFeedback = "Contacting $h:$pt…"
                                                scope.launch(Dispatchers.IO) {
                                                    val res = UnifyCoreBridge.nativeRequestPairing(h, pt)
                                                    withContext(Dispatchers.Main) {
                                                        pairingBusy = false
                                                        if (UnifyErrorCopy.isErrorResponse(res)) {
                                                            qrError = UnifyErrorCopy.format(res)
                                                            qrFeedback = null
                                                        } else {
                                                            notify("Confirm verification code in Activity")
                                                            subRoute = SubRoute.None
                                                            currentTab = UnifyNavTab.Activity
                                                        }
                                                    }
                                                }
                                            },
                                        ) { Text(if (pairingBusy) "Connecting…" else "Connect & pair") }
                                        if (qrError != null) {
                                            Spacer(Modifier.height(8.dp))
                                            UnifyFriendlyErrorCard(error = qrError!!, tone = UnifyBannerTone.Error)
                                        } else if (qrFeedback != null) {
                                            Spacer(Modifier.height(6.dp))
                                            Text(qrFeedback.orEmpty(), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                        }
                                    }
                                }
                                3 -> {
                                    val port = snapshot.optInt("local_port", 0)
                                    val ifaces = remember(mode, port) { UnifyDiscovery.listLocalIpv4Addresses() }
                                    val primaryIp = ifaces.firstOrNull()?.second
                                    val endpoint = if (primaryIp != null && port > 0) "$primaryIp:$port" else "Unavailable"
                                    UnifySurfaceCard {
                                        Text("My connection details", style = MaterialTheme.typography.titleMedium)
                                        Spacer(Modifier.height(6.dp))
                                        Text("Device: $localDeviceName", style = MaterialTheme.typography.bodyMedium)
                                        Text("Runtime: $initState", style = MaterialTheme.typography.bodyMedium)
                                        Text("Endpoint: $endpoint", style = MaterialTheme.typography.titleMedium)
                                        Text("Protocol: v1.0 · Short ID: ${snapshot.optString("local_short_id", "—")}", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                        Spacer(Modifier.height(8.dp))
                                        ifaces.forEach { (label, ip) ->
                                            Text("$label: $ip:$port", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                        }
                                        Spacer(Modifier.height(10.dp))
                                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                            Button(enabled = primaryIp != null && port > 0, onClick = {
                                                val cm = context.getSystemService(ClipboardManager::class.java)
                                                cm?.setPrimaryClip(ClipData.newPlainText("Unify endpoint", endpoint))
                                                notify("Copied $endpoint")
                                            }) { Text("Copy address") }
                                            OutlinedButton(onClick = { mode = 1 }) { Text("Show QR") }
                                        }
                                    }
                                }
                            }
                        }

                        SubRoute.Troubleshooter -> SubPageShell("Connection troubleshooting", { subRoute = SubRoute.None }) {
                            val port = snapshot.optInt("local_port", 0)
                            val ifaces = remember(runtimeJson) { UnifyDiscovery.listLocalIpv4Addresses() }
                            val camOk = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
                            val report = buildString {
                                appendLine("Unify Android Diagnostics")
                                appendLine("Device: $localDeviceName")
                                appendLine("Runtime state: $initState")
                                appendLine("Listener port: $port")
                                appendLine("Local short ID: ${snapshot.optString("local_short_id", "—")}")
                                appendLine("Interfaces: ${if (ifaces.isEmpty()) "none" else ifaces.joinToString { "${it.first}=${it.second}" }}")
                                appendLine("Nearby discovered: ${discoveredPeers.size}")
                                appendLine("Trusted peers: ${trustedPeers.size} (online: ${trustedPeers.count { it.optBoolean("online") }})")
                                appendLine("Camera permission: ${if (camOk) "granted" else "not granted"}")
                                appendLine("Last service error: ${serviceLastError ?: "none"}")
                                appendLine("Last runtime error: ${snapshot.optString("last_error").ifBlank { "none" }}")
                                appendLine("Last pairing status: ${pairingStatus ?: "none"}")
                            }
                            UnifySurfaceCard {
                                Text("Live checks", style = MaterialTheme.typography.titleMedium)
                                Spacer(Modifier.height(6.dp))
                                Text("Runtime: $initState · Listener port: ${if (port > 0) port else "not bound"}", style = MaterialTheme.typography.bodyMedium)
                                Text("Interfaces: ${if (ifaces.isEmpty()) "No LAN IPv4 detected" else ifaces.joinToString { "${it.first} (${it.second})" }}", style = MaterialTheme.typography.bodyMedium)
                                Text("Nearby discovered: ${discoveredPeers.size} · Trusted: ${trustedPeers.size}", style = MaterialTheme.typography.bodyMedium)
                                Text("Camera permission: ${if (camOk) "Granted" else "Not granted (needed only for QR scan)"}", style = MaterialTheme.typography.bodyMedium)
                                serviceLastError?.let {
                                    Spacer(Modifier.height(6.dp))
                                    UnifyFriendlyErrorCard(error = UnifyErrorCopy.format(it), tone = UnifyBannerTone.Error)
                                }
                                snapshot.optString("last_error").takeIf { it.isNotBlank() }?.let {
                                    Spacer(Modifier.height(6.dp))
                                    UnifyFriendlyErrorCard(error = UnifyErrorCopy.format(it), tone = UnifyBannerTone.Warn)
                                }
                                Spacer(Modifier.height(10.dp))
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Button(onClick = {
                                        UnifyPeerService.restartDiscovery(context)
                                        notify("Restarting discovery…")
                                    }) { Text("Retry discovery") }
                                    OutlinedButton(onClick = {
                                        val cm = context.getSystemService(ClipboardManager::class.java)
                                        cm?.setPrimaryClip(ClipData.newPlainText("Unify diagnostics", report))
                                        notify("Copied redacted diagnostics")
                                    }) { Text("Copy report") }
                                }
                            }
                        }

                        is SubRoute.Files -> SubPageShell("Send files", { subRoute = SubRoute.None }) {
                            val target = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId } ?: firstOnlinePc
                            if (sharedUris.isNotEmpty()) {
                                UnifySurfaceCard {
                                    Text("Ready to share ${sharedUris.size} item(s)", style = MaterialTheme.typography.titleMedium)
                                    Spacer(Modifier.height(4.dp))
                                    Text(
                                        if (target != null) "Tap Send to transfer to ${target.optString("name")}." else "Connect a paired device first.",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                    Spacer(Modifier.height(10.dp))
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        Button(
                                            enabled = target != null,
                                            onClick = {
                                                val pid = target!!.optString("peer_id")
                                                val batch = sharedUris.toList()
                                                onClearSharedUris()
                                                scope.launch(Dispatchers.IO) {
                                                    var sent = 0
                                                    val errors = mutableListOf<String>()
                                                    for (uri in batch) {
                                                        val out = runCatching {
                                                            val name = context.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                                                                if (c.moveToFirst()) c.getString(0) else null
                                                            }?.takeIf { it.isNotBlank() } ?: "shared-${System.currentTimeMillis()}"
                                                            val staged = java.io.File(context.cacheDir, "share-${System.nanoTime()}-$name")
                                                            UnifyDocuments.stageDocument(context.contentResolver, uri, staged)
                                                            val res = UnifyCoreBridge.nativeSendFileToPeer(pid, staged.absolutePath, name)
                                                            staged.delete()
                                                            if (UnifyErrorCopy.isErrorResponse(res)) errors += "$name: ${UnifyErrorCopy.shortMessage(res)}" else sent++
                                                        }
                                                        out.exceptionOrNull()?.let { errors += (it.message ?: it.javaClass.simpleName) }
                                                    }
                                                    val summary = when {
                                                        errors.isEmpty() -> "Sent $sent shared file(s)."
                                                        sent == 0 -> "Share failed: ${errors.first()}"
                                                        else -> "Sent $sent file(s); ${errors.size} failed (${errors.first()})."
                                                    }
                                                    withContext(Dispatchers.Main) { notify(summary) }
                                                }
                                            },
                                        ) { Text("Send now") }
                                        OutlinedButton(onClick = onClearSharedUris) { Text("Cancel") }
                                    }
                                }
                                Spacer(Modifier.height(8.dp))
                            }
                            UnifySurfaceCard {
                                Text("Target: ${target?.optString("name") ?: "No online device"}", style = MaterialTheme.typography.titleMedium)
                                Spacer(Modifier.height(10.dp))
                                Button(enabled = target != null, onClick = { filePicker.launch(arrayOf("*/*")) }, modifier = Modifier.fillMaxWidth()) {
                                    Text("Choose files to send")
                                }
                            }
                            Spacer(Modifier.height(8.dp))
                            UnifySettingsGroupCard {
                                UnifySettingsRow(
                                    icon = UnifyIcon.Sync,
                                    title = "Folder Sync",
                                    subtitle = "Keep a folder continuously synced with ${target?.optString("name") ?: "your PC"}",
                                    showDivider = false,
                                    onClick = { subRoute = SubRoute.Sync(target?.optString("peer_id")) },
                                )
                            }
                        }

                        is SubRoute.Sync -> SubPageShell("Folder sync", { subRoute = SubRoute.None }) {
                            val target = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId } ?: firstOnlinePc
                            UnifyStatusBanner(
                                icon = UnifyIcon.Sync,
                                title = if (target != null) "Syncing with ${target.optString("name")}" else "No PC connected",
                                subtitle = "Changes stay encrypted and local on your Wi-Fi network.",
                                tone = if (target != null) UnifyBannerTone.Ok else UnifyBannerTone.Neutral,
                            )
                            Spacer(Modifier.height(6.dp))
                            FolderSyncPanel(target?.optString("peer_id"), target?.optString("name"), ::notify)
                        }

                        is SubRoute.Clipboard -> SubPageShell("Clipboard", { subRoute = SubRoute.None }) {
                            val target = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId } ?: firstOnlinePc
                            var text by remember { mutableStateOf(initialSharedText.orEmpty()) }
                            var paused by remember { mutableStateOf(prefs.getBoolean("private_clipboard", false)) }
                            var clipHistory by remember {
                                mutableStateOf(
                                    runCatching {
                                        val arr = JSONArray(prefs.getString("clip_history", "[]") ?: "[]")
                                        (0 until arr.length()).mapNotNull { arr.optJSONObject(it) }
                                    }.getOrDefault(emptyList()),
                                )
                            }
                            fun recordClip(value: String, targetName: String) {
                                val next = listOf(
                                    JSONObject().put("text", value.take(500)).put("target", targetName).put("ts", System.currentTimeMillis()),
                                ) + clipHistory.take(19)
                                clipHistory = next
                                val arr = JSONArray()
                                next.forEach { arr.put(it) }
                                prefs.edit().putString("clip_history", arr.toString()).apply()
                            }
                            UnifySettingsGroup {
                                UnifySettingsRow(UnifyIcon.Lock, "Private pause", "Block incoming & outgoing clipboard", showDivider = false, trailingToggle = paused, onToggle = {
                                    paused = it
                                    prefs.edit().putBoolean("private_clipboard", it).apply()
                                    UnifyCoreBridge.nativeSetClipboardPaused(if (it) 1 else 0)
                                })
                            }
                            Spacer(Modifier.height(10.dp))
                            OutlinedTextField(text, { text = it }, label = { Text("Text to send") }, modifier = Modifier.fillMaxWidth())
                            Spacer(Modifier.height(8.dp))
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(enabled = target != null && text.isNotBlank() && !paused, onClick = {
                                    val trimmed = text.trim()
                                    if (Regex("^\\d{6,8}$").matches(trimmed)) {
                                        notify("Blocked: looks like a one-time code")
                                        return@Button
                                    }
                                    val pid = target!!.optString("peer_id")
                                    val name = target.optString("name", "Device")
                                    scope.launch(Dispatchers.IO) {
                                        val res = UnifyCoreBridge.nativeSendClipToPeer(pid, trimmed)
                                        withContext(Dispatchers.Main) {
                                            if (UnifyErrorCopy.isErrorResponse(res)) notify(UnifyErrorCopy.shortMessage(res))
                                            else {
                                                recordClip(trimmed, name)
                                                text = ""
                                                notify("Clipboard sent to $name")
                                            }
                                        }
                                    }
                                }) { Text("Send") }
                                OutlinedButton(onClick = {
                                    val cm = context.getSystemService(ClipboardManager::class.java)
                                    text = cm?.primaryClip?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
                                }) { Text("Paste") }
                            }
                            if (clipHistory.isNotEmpty()) {
                                Spacer(Modifier.height(12.dp))
                                UnifySectionHeader("Recent history", "Clear") {
                                    clipHistory = emptyList()
                                    prefs.edit().remove("clip_history").apply()
                                }
                                clipHistory.forEach { entry ->
                                    val body = entry.optString("text")
                                    UnifySurfaceCard {
                                        Text(body, style = MaterialTheme.typography.bodyMedium, maxLines = 3)
                                        Spacer(Modifier.height(4.dp))
                                        Row(
                                            modifier = Modifier.fillMaxWidth(),
                                            horizontalArrangement = Arrangement.SpaceBetween,
                                            verticalAlignment = Alignment.CenterVertically,
                                        ) {
                                            Text("To ${entry.optString("target")}", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                            OutlinedButton(onClick = {
                                                val cm = context.getSystemService(ClipboardManager::class.java)
                                                cm?.setPrimaryClip(ClipData.newPlainText("Unify", body))
                                                notify("Copied")
                                            }) { Text("Copy") }
                                        }
                                    }
                                }
                            }
                        }

                        is SubRoute.Inbox -> SubPageShell("Personal inbox", { subRoute = SubRoute.None }) {
                            val target = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId } ?: firstOnlinePc
                            var note by remember { mutableStateOf("") }
                            var query by remember { mutableStateOf("") }
                            var history by remember {
                                mutableStateOf(
                                    runCatching {
                                        val arr = JSONArray(prefs.getString("inbox_history", "[]") ?: "[]")
                                        (0 until arr.length()).mapNotNull { arr.optJSONObject(it) }
                                    }.getOrDefault(emptyList()),
                                )
                            }
                            fun recordInbox(body: String, kind: String, targetName: String) {
                                val next = listOf(
                                    JSONObject().put("body", body).put("kind", kind).put("target", targetName).put("ts", System.currentTimeMillis()),
                                ) + history.take(29)
                                history = next
                                val arr = JSONArray()
                                next.forEach { arr.put(it) }
                                prefs.edit().putString("inbox_history", arr.toString()).apply()
                            }
                            OutlinedTextField(note, { note = it }, label = { Text("Note or link URL") }, modifier = Modifier.fillMaxWidth())
                            Spacer(Modifier.height(8.dp))
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(enabled = target != null && note.isNotBlank(), onClick = {
                                    val pid = target!!.optString("peer_id")
                                    val name = target.optString("name", "Device")
                                    val body = note.trim()
                                    scope.launch(Dispatchers.IO) {
                                        val res = UnifyCoreBridge.nativeSendNoteToPeer(pid, body)
                                        withContext(Dispatchers.Main) {
                                            notify(if (UnifyErrorCopy.isErrorResponse(res)) UnifyErrorCopy.shortMessage(res) else "Note delivered")
                                            if (!UnifyErrorCopy.isErrorResponse(res)) {
                                                recordInbox(body, "note", name)
                                                note = ""
                                            }
                                        }
                                    }
                                }) { Text("Send note") }
                                OutlinedButton(enabled = target != null && note.trim().startsWith("http"), onClick = {
                                    val pid = target!!.optString("peer_id")
                                    val name = target.optString("name", "Device")
                                    val url = note.trim()
                                    scope.launch(Dispatchers.IO) {
                                        val res = UnifyCoreBridge.nativeSendHandoffToPeer(pid, url)
                                        withContext(Dispatchers.Main) {
                                            notify(if (UnifyErrorCopy.isErrorResponse(res)) UnifyErrorCopy.shortMessage(res) else "Link offered")
                                            if (!UnifyErrorCopy.isErrorResponse(res)) {
                                                recordInbox(url, "link", name)
                                                note = ""
                                            }
                                        }
                                    }
                                }) { Text("Hand off URL") }
                            }
                            if (history.isNotEmpty()) {
                                Spacer(Modifier.height(12.dp))
                                OutlinedTextField(query, { query = it }, label = { Text("Search sent items") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                                UnifySectionHeader("Sent items", "Clear") {
                                    history = emptyList()
                                    prefs.edit().remove("inbox_history").apply()
                                }
                                val filtered = history.filter {
                                    query.isBlank() || it.optString("body").contains(query, ignoreCase = true)
                                }
                                filtered.forEach { entry ->
                                    val body = entry.optString("body")
                                    val isLink = entry.optString("kind") == "link"
                                    UnifySurfaceCard {
                                        Text(body, style = MaterialTheme.typography.bodyMedium, maxLines = 3)
                                        Spacer(Modifier.height(4.dp))
                                        Row(
                                            modifier = Modifier.fillMaxWidth(),
                                            horizontalArrangement = Arrangement.SpaceBetween,
                                            verticalAlignment = Alignment.CenterVertically,
                                        ) {
                                            Text("${if (isLink) "Link" else "Note"} → ${entry.optString("target")}", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                                if (isLink) {
                                                    OutlinedButton(onClick = {
                                                        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(body))) }
                                                    }) { Text("Open") }
                                                }
                                                OutlinedButton(onClick = {
                                                    val cm = context.getSystemService(ClipboardManager::class.java)
                                                    cm?.setPrimaryClip(ClipData.newPlainText("Unify", body))
                                                    notify("Copied")
                                                }) { Text("Copy") }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        is SubRoute.Audio -> SubPageShell("Audio & Media", { subRoute = SubRoute.None }) {
                            val target = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId } ?: firstOnlinePc
                            AudioStreamingPanel(target, activeSessions, ::notify)
                        }

                        is SubRoute.Camera -> SubPageShell("Camera Studio", { subRoute = SubRoute.None }) {
                            val hasCam = remember(mediaPermRefresh) {
                                ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
                            }
                            val camSession = activeSessions.firstOrNull { it.optString("kind") == "android_camera" }
                            val isStreaming = camSession != null && camSession.optString("state") == "active"
                            val width = if (camIs1080p) 1920 else 1280
                            val height = if (camIs1080p) 1080 else 720
                            val bitrateKbps = if (camIs1080p) 4500 else 3000

                            UnifyStatusBanner(
                                icon = UnifyIcon.Camera,
                                title = when {
                                    isStreaming -> "Webcam streaming live"
                                    camSession != null -> "Webcam request ready"
                                    hasCam -> "Ready for your PC"
                                    else -> "Camera permission needed"
                                },
                                subtitle = when {
                                    isStreaming -> "${if (camUseFront) "Front" else "Rear"} · ${height}p @ ${camFps} fps"
                                    camSession != null -> "Tap Start below to begin streaming"
                                    else -> "Encrypted H.264 stream over local network"
                                },
                                tone = when {
                                    isStreaming -> UnifyBannerTone.Ok
                                    camSession != null -> UnifyBannerTone.Info
                                    hasCam -> UnifyBannerTone.Neutral
                                    else -> UnifyBannerTone.Warn
                                },
                            )

                            UnifySurfaceCard {
                                Text("Video preset", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
                                Spacer(Modifier.height(10.dp))
                                Text("Resolution", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                Spacer(Modifier.height(6.dp))
                                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    if (!camIs1080p) {
                                        Button(onClick = { camIs1080p = false }, shape = RoundedCornerShape(999.dp), modifier = Modifier.weight(1f)) {
                                            Text("720p HD")
                                        }
                                    } else {
                                        OutlinedButton(onClick = { camIs1080p = false }, shape = RoundedCornerShape(999.dp), modifier = Modifier.weight(1f)) {
                                            Text("720p HD")
                                        }
                                    }
                                    if (camIs1080p) {
                                        Button(onClick = { camIs1080p = true }, shape = RoundedCornerShape(999.dp), modifier = Modifier.weight(1f)) {
                                            Text("1080p FHD")
                                        }
                                    } else {
                                        OutlinedButton(onClick = { camIs1080p = true }, shape = RoundedCornerShape(999.dp), modifier = Modifier.weight(1f)) {
                                            Text("1080p FHD")
                                        }
                                    }
                                }
                                Spacer(Modifier.height(12.dp))
                                Text("Frame rate", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                Spacer(Modifier.height(6.dp))
                                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    if (camFps == 30) {
                                        Button(onClick = { camFps = 30 }, shape = RoundedCornerShape(999.dp), modifier = Modifier.weight(1f)) {
                                            Text("30 fps")
                                        }
                                    } else {
                                        OutlinedButton(onClick = { camFps = 30 }, shape = RoundedCornerShape(999.dp), modifier = Modifier.weight(1f)) {
                                            Text("30 fps")
                                        }
                                    }
                                    if (camFps == 60) {
                                        Button(onClick = { camFps = 60 }, shape = RoundedCornerShape(999.dp), modifier = Modifier.weight(1f)) {
                                            Text("60 fps")
                                        }
                                    } else {
                                        OutlinedButton(onClick = { camFps = 60 }, shape = RoundedCornerShape(999.dp), modifier = Modifier.weight(1f)) {
                                            Text("60 fps")
                                        }
                                    }
                                }
                                Spacer(Modifier.height(12.dp))
                                UnifySettingsRow(
                                    icon = UnifyIcon.Camera,
                                    title = if (camUseFront) "Front camera (Selfie)" else "Rear camera (Wide)",
                                    subtitle = "Switch lens before starting your stream",
                                    showDivider = false,
                                    trailingToggle = camUseFront,
                                    onToggle = { camUseFront = it },
                                )
                            }

                            when {
                                !hasCam -> Button(
                                    onClick = { camPerm.launch(Manifest.permission.CAMERA) },
                                    shape = RoundedCornerShape(999.dp),
                                    modifier = Modifier.fillMaxWidth().height(48.dp),
                                ) { Text("Grant camera permission") }
                                isStreaming -> OutlinedButton(
                                    onClick = {
                                        UnifyCameraStreamService.stop(context)
                                        UnifyCoreBridge.nativeStopMediaSession(camSession!!.optString("session_id"))
                                        notify("Webcam stopped")
                                    },
                                    shape = RoundedCornerShape(999.dp),
                                    modifier = Modifier.fillMaxWidth().height(48.dp),
                                ) { Text("Stop webcam") }
                                camSession != null -> Button(
                                    onClick = {
                                        runCatching {
                                            UnifyCameraStreamService.start(
                                                context,
                                                camSession.optString("session_id"),
                                                camUseFront,
                                                width,
                                                height,
                                                camFps,
                                                bitrateKbps,
                                            )
                                        }.onSuccess {
                                            notify("Webcam streaming started (${height}p @ ${camFps} fps)")
                                        }.onFailure {
                                            notify(UnifyErrorCopy.shortMessage(it.message ?: "Webcam could not start"))
                                        }
                                    },
                                    shape = RoundedCornerShape(999.dp),
                                    modifier = Modifier.fillMaxWidth().height(48.dp),
                                ) { Text("Start webcam stream") }
                                else -> UnifySurfaceCard {
                                    Text(
                                        "Waiting for a PC request",
                                        style = MaterialTheme.typography.titleMedium,
                                        color = MaterialTheme.colorScheme.onSurface,
                                    )
                                    Spacer(Modifier.height(4.dp))
                                    Text(
                                        "On your Windows PC, open Unify → Camera & Mic → Start Continuity Camera. Your selected ${height}p @ ${camFps} fps preset will be used.",
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }

                            UnifyStatusBanner(
                                icon = UnifyIcon.Info,
                                title = "Use in your video apps",
                                subtitle = "On your PC, select Unify Camera in Zoom, Discord, or OBS.",
                                tone = UnifyBannerTone.Info,
                            )
                        }

                        is SubRoute.Display -> SubPageShell("Extended Display", { subRoute = SubRoute.None }) {
                            val selectedPeer = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId }
                            val isSelectedAndroid = selectedPeer?.optString("device_type").orEmpty().lowercase() in setOf("phone", "tablet", "android")
                            val target = if (isSelectedAndroid) null else (selectedPeer ?: firstOnlinePc)
                            val dispSession = activeSessions.firstOrNull { it.optString("kind") == "windows_display" && it.optString("direction") == "viewer" }
                            val accessOn = remember(mediaPermRefresh) {
                                org.unify.app.input.UnifyAccessibilityService.isEnabled(context)
                            }
                            // Match real screen aspect ratio (e.g. OnePlus Pad 2 7:5 instead of squashed 16:9!)
                            val dm = context.resources.displayMetrics
                            val rawLong = maxOf(dm.widthPixels, dm.heightPixels).coerceAtLeast(1)
                            val rawShort = minOf(dm.widthPixels, dm.heightPixels).coerceAtLeast(1)
                            val reqW = 1920
                            val reqH = (((rawShort.toDouble() / rawLong.toDouble()) * reqW).toInt().coerceIn(480, 1920)) and 1.inv()
                            UnifySurfaceCard {
                                Text(
                                    if (isSelectedAndroid) "PC-only feature" else "Second screen for Windows",
                                    style = MaterialTheme.typography.titleMedium,
                                )
                                Spacer(Modifier.height(6.dp))
                                Text(
                                    when {
                                        isSelectedAndroid -> "Extended display turns this device into a second monitor for a Windows PC. Pick a Windows PC instead, or use Screen Mirror between Android devices."
                                        dispSession != null -> "Extended display session is ready."
                                        else -> "Matches your screen ratio (${reqW}×${reqH}). Click Extend Display on Windows or request it below."
                                    },
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Spacer(Modifier.height(12.dp))
                                if (dispSession != null) {
                                    Button({ openDisplayViewer(dispSession) }, Modifier.fillMaxWidth()) { Text("Open fullscreen display") }
                                } else if (!isSelectedAndroid) {
                                    Button(enabled = target != null, onClick = {
                                        val pid = target!!.optString("peer_id")
                                        scope.launch(Dispatchers.IO) {
                                            val res = UnifyCoreBridge.nativeRequestExtendedDisplay(pid, reqW, reqH, 60, 6500)
                                            withContext(Dispatchers.Main) {
                                                if (UnifyErrorCopy.isErrorResponse(res)) {
                                                    notify(UnifyErrorCopy.shortMessage(res))
                                                } else {
                                                    selfInitiatedDisplayIds = selfInitiatedDisplayIds + res
                                                    notify("Requested extended display (${reqW}×${reqH}) — approve on your PC.")
                                                    openDisplayViewer(
                                                        JSONObject()
                                                            .put("session_id", res)
                                                            .put("peer_id", pid)
                                                            .put("width", reqW)
                                                            .put("height", reqH),
                                                    )
                                                }
                                            }
                                        }
                                    }, modifier = Modifier.fillMaxWidth()) { Text("Request extended display (${reqW}×${reqH})") }
                                }
                            }
                            Spacer(Modifier.height(8.dp))
                            UnifySettingsGroupCard {
                                UnifySettingsRow(
                                    icon = UnifyIcon.Touch,
                                    title = "Mouse & keyboard edge-crossing",
                                    subtitle = if (accessOn) "Enabled · Your PC mouse can cross onto this phone"
                                    else "Allow your PC mouse to cross onto this phone",
                                    showDivider = false,
                                    badgeText = if (accessOn) "Enabled" else "Enable",
                                    badgeTone = if (accessOn) UnifyBannerTone.Ok else UnifyBannerTone.Info,
                                    onClick = { org.unify.app.input.UnifyAccessibilityService.openSettings(context) },
                                )
                            }
                        }

                        is SubRoute.Stylus -> SubPageShell("Drawing tablet", { subRoute = SubRoute.None }) {
                            val target = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId } ?: firstOnlinePc
                            var readout by remember { mutableStateOf("Enable Allow Control on Windows, then draw below.") }
                            Text(readout, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Spacer(Modifier.height(8.dp))
                            UnifyStylusPad { pt ->
                                readout = "x=${"%.2f".format(pt.normX)} y=${"%.2f".format(pt.normY)} p=${"%.2f".format(pt.pressure)} eraser=${pt.isEraser}"
                                val pid = target?.optString("peer_id") ?: return@UnifyStylusPad
                                val tiltDeg = Math.toDegrees(pt.tiltRad.toDouble()).toInt().coerceIn(-90, 90)
                                val json = JSONObject()
                                    .put("x", pt.normX.toDouble()).put("y", pt.normY.toDouble())
                                    .put("pressure", pt.pressure.toDouble()).put("tilt_x", tiltDeg)
                                    .put("tilt_y", 0).put("hover", pt.hover).put("eraser", pt.isEraser)
                                    .put("contact", pt.contact).put("display_index", 0).toString()
                                stylusChannel.trySend(pid to json)
                            }
                        }

                        is SubRoute.Calls -> SubPageShell("Calls & Contacts", { subRoute = SubRoute.None }) {
                            val target = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId } ?: firstOnlinePc
                            val allowed = target?.optJSONArray("allowed_native_actions")?.let { arr ->
                                (0 until arr.length()).map { arr.optString(it) }.toSet()
                            } ?: emptySet()
                            CommunicationsPanel(target?.optString("peer_id"), target?.optString("name"), false, allowed, ::notify)
                        }

                        SubRoute.Scanner -> SubPageShell("Document scanner", { subRoute = SubRoute.None }) {
                            UnifySurfaceCard {
                                Text("Scan documents to PDF", style = MaterialTheme.typography.titleMedium)
                                Spacer(Modifier.height(4.dp))
                                Text("Select document photos to bundle into a local multipage PDF and send directly to your paired PC over encrypted LAN.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                Spacer(Modifier.height(10.dp))
                                Button(
                                    enabled = firstOnlinePc != null,
                                    onClick = { scanPicker.launch(arrayOf("image/*")) },
                                    modifier = Modifier.fillMaxWidth(),
                                ) { Text("Select pages, export PDF & send") }
                            }
                        }

                        SubRoute.Appearance -> SubPageShell("Appearance", { subRoute = SubRoute.None }) {
                            UnifySettingsGroup {
                                val options = listOf("dark" to "Dark theme", "light" to "Light theme", "system" to "Match system")
                                options.forEachIndexed { idx, (key, label) ->
                                    UnifySettingsRow(
                                        UnifyIcon.Sun, label,
                                        showDivider = idx < options.lastIndex,
                                        trailingToggle = themeMode == key,
                                        onToggle = {
                                            themeMode = key
                                            prefs.edit().putString("theme_mode", key).apply()
                                        },
                                    )
                                }
                            }
                        }

                        SubRoute.PermissionWizard -> SubPageShell("Permissions setup", { subRoute = SubRoute.None }) {
                            val notifOk = remember(mediaPermRefresh) {
                                Build.VERSION.SDK_INT < 33 || ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
                            }
                            val camOk = remember(mediaPermRefresh) {
                                ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
                            }
                            val micOk = remember(mediaPermRefresh) {
                                ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
                            }
                            val mediaOk = remember(mediaPermRefresh) { UnifyGallery.hasMediaStorePermission(context) }
                            val contactsOk = remember(mediaPermRefresh) {
                                ContextCompat.checkSelfPermission(context, Manifest.permission.READ_CONTACTS) == PackageManager.PERMISSION_GRANTED
                            }
                            val listenerOn = remember(mediaPermRefresh) {
                                org.unify.app.notifications.UnifyNotificationListener.isEnabled(context)
                            }
                            val accessOn = remember(mediaPermRefresh) {
                                org.unify.app.input.UnifyAccessibilityService.isEnabled(context)
                            }

                            UnifySurfaceCard {
                                Text("OS permissions for this device", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
                                Spacer(Modifier.height(4.dp))
                                Text(
                                    "Grant the features you plan to use. Sensitive session prompts still ask before sharing your screen, camera, or mic.",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Spacer(Modifier.height(10.dp))
                                Button(
                                    modifier = Modifier.fillMaxWidth(),
                                    shape = RoundedCornerShape(999.dp),
                                    onClick = {
                                        val req = mutableListOf<String>()
                                        if (Build.VERSION.SDK_INT >= 33 && !notifOk) req += Manifest.permission.POST_NOTIFICATIONS
                                        if (!camOk) req += Manifest.permission.CAMERA
                                        if (!micOk) req += Manifest.permission.RECORD_AUDIO
                                        if (!mediaOk) {
                                            if (Build.VERSION.SDK_INT >= 34) {
                                                req += listOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
                                            } else if (Build.VERSION.SDK_INT == 33) {
                                                req += listOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
                                            } else {
                                                req += Manifest.permission.READ_EXTERNAL_STORAGE
                                            }
                                        }
                                        if (!contactsOk) req += Manifest.permission.READ_CONTACTS
                                        if (req.isEmpty()) notify("All runtime permissions are already granted!")
                                        else wizardPerm.launch(req.toTypedArray())
                                    },
                                ) { Text("Grant missing permissions") }
                            }

                            UnifySectionHeader("Runtime permissions")
                            UnifySettingsGroup {
                                UnifySettingsRow(
                                    UnifyIcon.Bell, "Notifications",
                                    if (notifOk) "Pairing & session alerts enabled" else "Needed for pairing & session alerts",
                                    trailingToggle = notifOk,
                                    onToggle = { turnOn ->
                                        if (turnOn && Build.VERSION.SDK_INT >= 33) wizardPerm.launch(arrayOf(Manifest.permission.POST_NOTIFICATIONS))
                                        else if (!turnOn) revokeHintPermName = "Notifications"
                                    },
                                )
                                UnifySettingsRow(
                                    UnifyIcon.Camera, "Camera",
                                    if (camOk) "QR scan & webcam ready" else "Needed for QR scan & Continuity Camera",
                                    trailingToggle = camOk,
                                    onToggle = { turnOn ->
                                        if (turnOn) wizardPerm.launch(arrayOf(Manifest.permission.CAMERA))
                                        else revokeHintPermName = "Camera"
                                    },
                                )
                                UnifySettingsRow(
                                    UnifyIcon.Mic, "Microphone",
                                    if (micOk) "Wireless mic ready" else "Needed for wireless microphone",
                                    trailingToggle = micOk,
                                    onToggle = { turnOn ->
                                        if (turnOn) wizardPerm.launch(arrayOf(Manifest.permission.RECORD_AUDIO))
                                        else revokeHintPermName = "Microphone"
                                    },
                                )
                                UnifySettingsRow(
                                    UnifyIcon.Gallery, "Photos & videos",
                                    if (mediaOk) "Gallery & backup ready" else "Needed for Gallery & backup",
                                    trailingToggle = mediaOk,
                                    onToggle = { turnOn ->
                                        if (turnOn) {
                                            val p = if (Build.VERSION.SDK_INT >= 34) arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
                                            else if (Build.VERSION.SDK_INT == 33) arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
                                            else arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
                                            wizardPerm.launch(p)
                                        } else {
                                            revokeHintPermName = "Photos & videos"
                                        }
                                    },
                                )
                                UnifySettingsRow(
                                    UnifyIcon.Phone, "Contacts",
                                    if (contactsOk) "Shared contacts ready" else "Optional — for shared contact queries",
                                    showDivider = false,
                                    trailingToggle = contactsOk,
                                    onToggle = { turnOn ->
                                        if (turnOn) wizardPerm.launch(arrayOf(Manifest.permission.READ_CONTACTS))
                                        else revokeHintPermName = "Contacts"
                                    },
                                )
                            }

                            UnifySectionHeader("Special system access")
                            UnifySettingsGroup {
                                UnifySettingsRow(
                                    UnifyIcon.Bell,
                                    "Notification Access",
                                    if (listenerOn) "Mirror notifications & media controls" else "Tap to enable in Android Settings",
                                    badgeText = if (listenerOn) "Granted" else "Needs setup",
                                    badgeTone = if (listenerOn) UnifyBannerTone.Ok else UnifyBannerTone.Warn,
                                    onClick = { org.unify.app.notifications.UnifyNotificationListener.openSettings(context) },
                                )
                                UnifySettingsRow(
                                    UnifyIcon.Touch,
                                    "Accessibility (PC → device)",
                                    if (accessOn) "Interactive remote control enabled" else "Optional — lets your PC tap & scroll on this device",
                                    showDivider = false,
                                    badgeText = if (accessOn) "Granted" else "Needs setup",
                                    badgeTone = if (accessOn) UnifyBannerTone.Ok else UnifyBannerTone.Warn,
                                    onClick = { org.unify.app.input.UnifyAccessibilityService.openSettings(context) },
                                )
                            }

                            if (Build.VERSION.SDK_INT >= 33 && (!listenerOn || !accessOn)) {
                                UnifyStatusBanner(
                                    icon = UnifyIcon.ShieldCheck,
                                    title = "Option greyed out on Android 13+?",
                                    subtitle = "Android protects sideloaded apps with \"Restricted settings\". Tap Guide for the 3-step unlock.",
                                    tone = UnifyBannerTone.Info,
                                    actionLabel = "Guide",
                                    onAction = { showRestrictedGuide = true },
                                )
                            }

                            Spacer(Modifier.height(4.dp))
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                OutlinedButton(
                                    modifier = Modifier.weight(1f),
                                    onClick = {
                                        context.startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
                                    },
                                ) { Text("Open App Info") }
                                OutlinedButton(
                                    modifier = Modifier.weight(1f),
                                    onClick = { subRoute = SubRoute.Diagnostics },
                                ) { Text("Diagnostics") }
                            }
                        }

                        SubRoute.NotificationSettings -> SubPageShell("Notifications sync", { subRoute = SubRoute.None }) {
                            val listenerOn = org.unify.app.notifications.UnifyNotificationListener.isEnabled(context)
                            val accessOn = org.unify.app.input.UnifyAccessibilityService.isEnabled(context)
                            var forwardEnabled by remember { mutableStateOf(prefs.getBoolean("m05_forward_enabled", false)) }
                            var forwardAll by remember { mutableStateOf(prefs.getBoolean("m05_forward_all", false)) }
                            var previewEnabled by remember { mutableStateOf(prefs.getBoolean("m05_preview_enabled", false)) }

                            UnifySurfaceCard {
                                Text("Notification Access", style = MaterialTheme.typography.titleMedium)
                                Spacer(Modifier.height(4.dp))
                                Text(
                                    if (listenerOn) "Enabled — live notifications and media controls are ready."
                                    else "Enable Notification Access in Android Settings to mirror notifications to your PC, reply inline, and control media playback.",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Spacer(Modifier.height(10.dp))
                                Button(
                                    modifier = Modifier.fillMaxWidth(),
                                    onClick = { org.unify.app.notifications.UnifyNotificationListener.openSettings(context) },
                                ) { Text(if (listenerOn) "Manage Notification Access" else "Enable Notification Access") }
                            }
                            Spacer(Modifier.height(8.dp))
                            UnifySettingsGroup {
                                UnifySettingsRow(UnifyIcon.Bell, "Forward to PC", "Send Android notifications to ${firstOnlinePc?.optString("name") ?: "paired PC"}", trailingToggle = forwardEnabled, onToggle = { next ->
                                    forwardEnabled = next
                                    val ed = prefs.edit().putBoolean("m05_forward_enabled", next)
                                    firstOnlinePc?.optString("peer_id")?.let { ed.putString("m05_target_peer", it) }
                                    ed.apply()
                                })
                                UnifySettingsRow(UnifyIcon.Activity, "Forward all apps", "Skip per-app allowlist (OTP codes stay filtered)", trailingToggle = forwardAll, onToggle = { next ->
                                    forwardAll = next
                                    prefs.edit().putBoolean("m05_forward_all", next).apply()
                                })
                                UnifySettingsRow(UnifyIcon.Lock, "Include message previews", "Send notification title & body text", showDivider = false, trailingToggle = previewEnabled, onToggle = { next ->
                                    previewEnabled = next
                                    prefs.edit().putBoolean("m05_preview_enabled", next).apply()
                                })
                            }
                            Spacer(Modifier.height(10.dp))
                            UnifySurfaceCard {
                                Text("Interactive screen control (Accessibility)", style = MaterialTheme.typography.titleMedium)
                                Spacer(Modifier.height(4.dp))
                                Text(
                                    if (accessOn) "Enabled — your PC can tap, scroll, navigate, and type during Interactive mirroring."
                                    else "Optional: enable Unify Interactive Control in Android Accessibility Settings to let your PC click, scroll, and type on your mirrored screen. Off by default and revocable anytime.",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Spacer(Modifier.height(10.dp))
                                OutlinedButton(
                                    modifier = Modifier.fillMaxWidth(),
                                    onClick = { org.unify.app.input.UnifyAccessibilityService.openSettings(context) },
                                ) { Text(if (accessOn) "Manage Accessibility Service" else "Enable Interactive Control") }
                            }
                        }

                        SubRoute.Diagnostics -> SubPageShell("Advanced diagnostics", { subRoute = SubRoute.None }) {
                            val report = buildString {
                                appendLine("Unify Android Redacted Diagnostics")
                                appendLine("Runtime state: $initState")
                                appendLine("Listener port: ${snapshot.optInt("local_port", 0)}")
                                appendLine("Trusted peers: ${trustedPeers.size} (online: ${trustedPeers.count { it.optBoolean("online") }})")
                                appendLine("Active media sessions: ${activeSessions.size}")
                                appendLine("Pending requests: $requestCount")
                                appendLine("Last service error: ${serviceLastError ?: "none"}")
                                appendLine("Last runtime error: ${snapshot.optString("last_error").ifBlank { "none" }}")
                                appendLine("Last status: ${statusMessage ?: "none"}")
                            }
                            UnifySurfaceCard {
                                Text("Runtime state: $initState", style = MaterialTheme.typography.titleMedium)
                                Text("Trusted peers: ${trustedPeers.size}", style = MaterialTheme.typography.bodyMedium)
                                Text("Active sessions: ${activeSessions.size}", style = MaterialTheme.typography.bodyMedium)
                                Text("Pending requests: $requestCount", style = MaterialTheme.typography.bodyMedium)
                                Spacer(Modifier.height(8.dp))
                                OutlinedButton(onClick = {
                                    val cm = context.getSystemService(ClipboardManager::class.java)
                                    cm?.setPrimaryClip(ClipData.newPlainText("Unify diagnostics", report))
                                    notify("Copied redacted diagnostics")
                                }) { Text("Copy redacted report") }
                            }
                            statusMessage?.let { msg ->
                                Spacer(Modifier.height(8.dp))
                                Text(msg, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }

                        SubRoute.About -> SubPageShell("About Unify", { subRoute = SubRoute.None }) {
                            UnifySurfaceCard {
                                Text("Unify for Android", style = MaterialTheme.typography.titleMedium)
                                Text("Version 0.1.0 · AGPL-3.0-or-later", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                Spacer(Modifier.height(6.dp))
                                Text("Local-first, encrypted cross-device ecosystem for Windows PC, Android phone, and Android tablet.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                    }
                }
            }
        }
        // AUTO-POPUP Pairing Modal whenever a new pairing request arrives on ANY tab.
        if (activePairingPopup != null) {
            val reqId = activePairingPopup.optString("request_id")
            val remoteName = activePairingPopup.optString("remote_name", "Device").ifBlank { "Device" }
            val remoteType = activePairingPopup.optString("remote_device_type").ifBlank { "desktop" }
            val sasCode = activePairingPopup.optString("sas_code")
            val isWaiting = reqId in confirmedPairingIds
            var popupNowMs by remember(reqId) { androidx.compose.runtime.mutableLongStateOf(System.currentTimeMillis()) }
            LaunchedEffect(reqId) {
                while (true) {
                    delay(1000)
                    popupNowMs = System.currentTimeMillis()
                }
            }
            val expiresSecs = when {
                activePairingPopup.has("expires_at_ms") && !activePairingPopup.isNull("expires_at_ms") ->
                    ((activePairingPopup.optLong("expires_at_ms") - popupNowMs) / 1000L).coerceAtLeast(0L)
                activePairingPopup.has("expires_at") && !activePairingPopup.isNull("expires_at") ->
                    (activePairingPopup.optLong("expires_at") - popupNowMs / 1000L).coerceAtLeast(0L)
                else -> null
            }

            UnifyPairingPopupDialog(
                remoteName = remoteName,
                deviceType = remoteType,
                sasCode = sasCode,
                expiresSecs = expiresSecs,
                isWaiting = isWaiting,
                allowRecommendedDefault = true,
                onPairAndAllow = { allowRecommended ->
                    confirmedPairingIds = confirmedPairingIds + reqId
                    if (allowRecommended) {
                        prePairTrustedIds = trustedPeers.map { it.optString("peer_id") }.toSet()
                        pendingAutoGrantNames = pendingAutoGrantNames + remoteName
                        awaitingAutoGrant = true
                    }
                    scope.launch(Dispatchers.IO) {
                        val res = UnifyCoreBridge.nativeAcceptPairing(reqId)
                        if (UnifyErrorCopy.isErrorResponse(res)) {
                            withContext(Dispatchers.Main) {
                                confirmedPairingIds = confirmedPairingIds - reqId
                                if (allowRecommended) {
                                    pendingAutoGrantNames = pendingAutoGrantNames - remoteName
                                    awaitingAutoGrant = false
                                }
                                notify(UnifyErrorCopy.shortMessage(res))
                            }
                        }
                    }
                },
                onDecline = {
                    confirmedPairingIds = confirmedPairingIds - reqId
                    dismissedPairingPopupIds = dismissedPairingPopupIds + reqId
                    scope.launch(Dispatchers.IO) { UnifyCoreBridge.nativeRejectPairing(reqId) }
                },
                onDismiss = {
                    dismissedPairingPopupIds = dismissedPairingPopupIds + reqId
                },
            )
        }

        // AUTO-PROMPT Recommended Permissions Bottom Sheet once per connected PC.
        val sheetPeer = autoPermSheetPeerId?.let { targetId ->
            trustedPeers.firstOrNull { it.optString("peer_id") == targetId }
        }
        if (sheetPeer != null && activePairingPopup == null) {
            val pid = sheetPeer.optString("peer_id")
            val pname = sheetPeer.optString("name", "PC").ifBlank { "PC" }
            val ptype = sheetPeer.optString("device_type", "desktop")
            val ponline = sheetPeer.optBoolean("online")
            val allowedArr = sheetPeer.optJSONArray("allowed_native_actions")
            val allowed = (0 until (allowedArr?.length() ?: 0)).mapNotNull { allowedArr?.optString(it) }.toSet()
            val accessOn = remember(mediaPermRefresh) {
                org.unify.app.input.UnifyAccessibilityService.isEnabled(context)
            }
            UnifyAutoPermissionSheet(
                peerName = pname,
                peerType = ptype,
                online = ponline,
                items = buildRecommendedPermissionItems(pname, allowed),
                accessibilityEnabled = accessOn,
                onEnableAllRecommended = {
                    grantAllRecommended(pid, silent = false)
                },
                onTogglePermission = { feat, enabled ->
                    scope.launch(Dispatchers.IO) {
                        val res = UnifyCoreBridge.nativeSetNativePermission(pid, feat, if (enabled) 1 else 0)
                        if (UnifyErrorCopy.isErrorResponse(res)) {
                            withContext(Dispatchers.Main) { notify(UnifyErrorCopy.shortMessage(res)) }
                        }
                    }
                },
                onOpenAccessibility = {
                    org.unify.app.input.UnifyAccessibilityService.openSettings(context)
                },
                onNotNow = {
                    markPeerPrompted(pid)
                    autoPermSheetPeerId = null
                },
                onDone = {
                    markPeerPrompted(pid)
                    autoPermSheetPeerId = null
                },
            )
        }

        if (showRestrictedGuide) {
            AlertDialog(
                onDismissRequest = { showRestrictedGuide = false },
                title = { Text("Unlock Restricted Settings") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(
                            "On Android 13+, Notification Access and Accessibility may be greyed out until you allow restricted settings once:",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        RestrictedStepRow("1", "Open App Info", "Tap the button below to open Unify's Android App Info screen.")
                        RestrictedStepRow("2", "Tap ⋮ (top right)", "Open the overflow menu in the top-right corner of App Info.")
                        RestrictedStepRow("3", "Allow restricted settings", "Tap it, confirm with your screen lock, then return and enable the toggle.")
                    }
                },
                confirmButton = {
                    Button(onClick = {
                        showRestrictedGuide = false
                        context.startActivity(
                            Intent(
                                android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                                Uri.fromParts("package", context.packageName, null),
                            ),
                        )
                    }) { Text("Open App Info") }
                },
                dismissButton = {
                    OutlinedButton(onClick = { showRestrictedGuide = false }) { Text("Close") }
                },
            )
        }

        revokeHintPermName?.let { permName ->
            AlertDialog(
                onDismissRequest = { revokeHintPermName = null },
                title = { Text("Change $permName access") },
                text = {
                    Text(
                        "Android requires revoking granted permissions from the system App Info page. Open App Info to turn $permName off.",
                        style = MaterialTheme.typography.bodyMedium,
                    )
                },
                confirmButton = {
                    Button(onClick = {
                        revokeHintPermName = null
                        context.startActivity(
                            Intent(
                                android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                                Uri.fromParts("package", context.packageName, null),
                            ),
                        )
                    }) { Text("Open App Info") }
                },
                dismissButton = {
                    OutlinedButton(onClick = { revokeHintPermName = null }) { Text("Cancel") }
                },
            )
        }
    }
}

@Composable
private fun RestrictedStepRow(step: String, title: String, desc: String) {
    Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Box(
            modifier = Modifier
                .size(24.dp)
                .clip(CircleShape)
                .background(MaterialTheme.colorScheme.primaryContainer)
                .border(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.35f), CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                step,
                style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.Bold),
                color = MaterialTheme.colorScheme.primary,
            )
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
            Text(desc, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun SubPageShell(
    title: String,
    onBack: () -> Unit,
    content: @Composable () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background),
    ) {
        UnifyBackBar(title, onBack)
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            content()
            Spacer(Modifier.height(20.dp))
        }
    }
}
