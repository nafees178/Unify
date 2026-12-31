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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.Dispatchers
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
import org.unify.app.ui.theme.UnifyColors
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
        var pairingBusy by remember { mutableStateOf(false) }
        var lastQrPayload by remember { mutableStateOf<String?>(null) }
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
        val requestCount = pendingPairings.size + pendingHandoffs.size + activeSessions.size
        val localDeviceName = snapshot.optString("device_name").ifBlank { Build.MODEL ?: "My Phone" }
        val firstOnlinePc = trustedPeers.firstOrNull {
            it.optBoolean("online") && it.optString("device_type").lowercase() in setOf("desktop", "laptop", "windows")
        } ?: trustedPeers.firstOrNull { it.optBoolean("online") }

        fun notify(msg: String) {
            statusMessage = msg
            Toast.makeText(context, msg, Toast.LENGTH_SHORT).show()
        }

        // Launch permissions / runtime once
        val notifPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
        var mediaPermRefresh by remember { mutableIntStateOf(0) }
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
                    runCatching { UnifyCameraStreamService.start(context, sid, true) }
                        .onSuccess { notify("Webcam streaming started") }
                        .onFailure { UnifyCoreBridge.nativeStopMediaSession(sid); notify("Webcam could not start: ${it.message}") }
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
                        .onFailure { UnifyCoreBridge.nativeStopMediaSession(sid); notify("Microphone could not start: ${it.message}") }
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
                        if (res.startsWith("error:")) {
                            errors += "$name: ${res.removePrefix("error:")}"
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
                        notify(if (res.startsWith("error:")) res else "Sent ${uris.size}-page PDF scan")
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
                        runCatching { UnifyCameraStreamService.start(context, sid, true) }
                            .onSuccess { notify("Webcam streaming started") }
                            .onFailure { UnifyCoreBridge.nativeStopMediaSession(sid); notify("Webcam could not start: ${it.message}") }
                    } else {
                        pendingCamSessionId = sid
                        camStreamPerm.launch(Manifest.permission.CAMERA)
                    }
                }
                "wireless_mic" -> {
                    if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                        runCatching { UnifyAudioSessionService.start(context, sid, true) }
                            .onSuccess { notify("Microphone sharing started") }
                            .onFailure { UnifyCoreBridge.nativeStopMediaSession(sid); notify("Microphone could not start: ${it.message}") }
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
            count
        }

        // Global incoming media/display approval dialog shown on ANY tab
        val promptSession = activeSessions.firstOrNull { s ->
            val sid = s.optString("session_id")
            val dir = s.optString("direction")
            val state = s.optString("state")
            val kind = s.optString("kind")
            sid !in dismissedMediaIds &&
                ((dir == "source" && state == "pending") ||
                    (kind == "windows_display" && dir == "viewer" && state in setOf("pending", "active")))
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
                    } else notify("Start Mirror screen from your Windows PC first.")
                }
                "stylus" -> subRoute = SubRoute.Stylus(pid)
                "camera" -> subRoute = SubRoute.Camera(pid)
                "mic", "audio", "media" -> subRoute = SubRoute.Audio(pid)
                "scanner" -> subRoute = SubRoute.Scanner
                "inbox", "handoff" -> subRoute = SubRoute.Inbox(pid)
                "calls" -> subRoute = SubRoute.Calls(pid)
                "find" -> {
                    if (pid == null) notify("No online device selected")
                    else scope.launch(Dispatchers.IO) {
                        val r = UnifyCoreBridge.nativeSendRingToPeer(pid, 1)
                        withContext(Dispatchers.Main) { notify(if (r.startsWith("error:")) r else "Ringing device") }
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
                                pairingBusy = pairingBusy,
                                onQrClick = { subRoute = SubRoute.QrPairing },
                                onRequestsClick = { currentTab = UnifyNavTab.Activity },
                                onOpenDevice = { subRoute = SubRoute.DeviceDetail(it) },
                                onPairNearby = { host, port ->
                                    if (!pairingBusy) {
                                        pairingBusy = true
                                        pairingStatus = "Contacting $host:$port…"
                                        scope.launch(Dispatchers.IO) {
                                            val res = UnifyCoreBridge.nativeRequestPairing(host, port)
                                            withContext(Dispatchers.Main) {
                                                pairingBusy = false
                                                if (res.startsWith("error:")) {
                                                    pairingStatus = "Error: ${res.removePrefix("error:")}"
                                                    notify(pairingStatus!!)
                                                } else {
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
                                onQrClick = { subRoute = SubRoute.QrPairing },
                                onRequestsClick = {},
                                onAcceptPairing = { id -> scope.launch(Dispatchers.IO) { UnifyCoreBridge.nativeAcceptPairing(id) } },
                                onRejectPairing = { id -> scope.launch(Dispatchers.IO) { UnifyCoreBridge.nativeRejectPairing(id) } },
                                onResolveHandoff = { id, open ->
                                    scope.launch {
                                        if (open) {
                                            val url = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeGetHandoffUrl(id) }
                                            if (!url.startsWith("error:")) {
                                                runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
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
                                subRoute = SubRoute.None
                            } else {
                                RedesignedDeviceDetailScreen(
                                    peer = peer,
                                    onBack = { subRoute = SubRoute.None },
                                    onAction = ::routeAction,
                                    onTogglePermission = { pid, feat, enabled ->
                                        UnifyCoreBridge.nativeSetNativePermission(pid, feat, if (enabled) 1 else 0)
                                    },
                                    onRevoke = { pid ->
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
                                                    if (res.startsWith("error:")) {
                                                        errors += "$name: ${res.removePrefix("error:")}"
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
                            var qrFailed by remember { mutableStateOf(false) }

                            UnifySegmentedTabs(listOf("Scan QR", "My QR", "Address", "Details"), mode) { mode = it }
                            Spacer(Modifier.height(6.dp))

                            when (mode) {
                                0 -> {
                                    fun connectQr(payload: String) {
                                        lastQrPayload = payload
                                        qrFailed = false
                                        pairingBusy = true
                                        qrFeedback = "QR code detected — verifying & connecting…"
                                        scope.launch(Dispatchers.IO) {
                                            val res = UnifyCoreBridge.nativeRequestQrPairing(payload)
                                            withContext(Dispatchers.Main) {
                                                pairingBusy = false
                                                if (res.startsWith("error:")) {
                                                    qrFailed = true
                                                    qrFeedback = "Decoded QR, but connection failed: ${res.removePrefix("error:")}"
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
                                        UnifySurfaceCard {
                                            Text("Connection failed after QR decode", style = MaterialTheme.typography.titleMedium)
                                            Spacer(Modifier.height(4.dp))
                                            Text(qrFeedback.orEmpty(), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
                                            Spacer(Modifier.height(8.dp))
                                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                                Button(onClick = { connectQr(lastQrPayload!!) }) { Text("Retry connection") }
                                                OutlinedButton(onClick = { qrFailed = false; qrFeedback = null }) { Text("Scan again") }
                                            }
                                        }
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
                                            style = MaterialTheme.typography.bodySmall,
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
                                                qrFeedback = "Contacting $h:$pt…"
                                                scope.launch(Dispatchers.IO) {
                                                    val res = UnifyCoreBridge.nativeRequestPairing(h, pt)
                                                    withContext(Dispatchers.Main) {
                                                        pairingBusy = false
                                                        if (res.startsWith("error:")) {
                                                            qrFeedback = res.removePrefix("error:")
                                                        } else {
                                                            notify("Confirm verification code in Activity")
                                                            subRoute = SubRoute.None
                                                            currentTab = UnifyNavTab.Activity
                                                        }
                                                    }
                                                }
                                            },
                                        ) { Text(if (pairingBusy) "Connecting…" else "Connect & pair") }
                                        qrFeedback?.let {
                                            Spacer(Modifier.height(6.dp))
                                            Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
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
                                serviceLastError?.let { Text("Service error: $it", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error) }
                                snapshot.optString("last_error").takeIf { it.isNotBlank() }?.let {
                                    Text("Runtime error: $it", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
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
                                                            if (res.startsWith("error:")) errors += "$name: ${res.removePrefix("error:")}" else sent++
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
                            Spacer(Modifier.height(12.dp))
                            FolderSyncPanel(target?.optString("peer_id"), target?.optString("name"), ::notify)
                        }

                        is SubRoute.Sync -> SubPageShell("Folder sync", { subRoute = SubRoute.None }) {
                            val target = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId } ?: firstOnlinePc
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
                                            if (res.startsWith("error:")) notify(res)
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
                                            notify(if (res.startsWith("error:")) res else "Note delivered")
                                            if (!res.startsWith("error:")) {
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
                                            notify(if (res.startsWith("error:")) res else "Link offered")
                                            if (!res.startsWith("error:")) {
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

                        is SubRoute.Camera -> SubPageShell("Continuity Camera", { subRoute = SubRoute.None }) {
                            val hasCam = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
                            val camSession = activeSessions.firstOrNull { it.optString("kind") == "android_camera" }
                            var useFront by remember { mutableStateOf(true) }
                            UnifySurfaceCard {
                                Text("Phone as PC webcam", style = MaterialTheme.typography.titleMedium)
                                Spacer(Modifier.height(4.dp))
                                Text(
                                    "Streams hardware-encoded H.264 video from your camera to your paired Windows PC over encrypted LAN.",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Spacer(Modifier.height(10.dp))
                                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Switch(checked = useFront, onCheckedChange = { useFront = it })
                                    Text(if (useFront) "Front camera" else "Rear camera")
                                }
                                Spacer(Modifier.height(10.dp))
                                if (!hasCam) {
                                    Button({ camPerm.launch(Manifest.permission.CAMERA) }) { Text("Grant camera permission") }
                                } else if (camSession != null && camSession.optString("state") == "pending") {
                                    Button({
                                        UnifyCameraStreamService.start(context, camSession.optString("session_id"), useFront)
                                        notify("Webcam streaming started")
                                    }) { Text("Start webcam stream") }
                                } else if (camSession != null) {
                                    OutlinedButton({
                                        UnifyCameraStreamService.stop(context)
                                        UnifyCoreBridge.nativeStopMediaSession(camSession.optString("session_id"))
                                    }) { Text("Stop webcam") }
                                } else {
                                    Text("Request Continuity Camera from your Windows PC to start a consent-scoped session.", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                }
                            }
                        }

                        is SubRoute.Display -> SubPageShell("Extended Display", { subRoute = SubRoute.None }) {
                            val target = trustedPeers.firstOrNull { it.optString("peer_id") == r.peerId } ?: firstOnlinePc
                            val dispSession = activeSessions.firstOrNull { it.optString("kind") == "windows_display" && it.optString("direction") == "viewer" }
                            UnifySurfaceCard {
                                Text("Second screen for Windows", style = MaterialTheme.typography.titleMedium)
                                Spacer(Modifier.height(6.dp))
                                Text(
                                    if (dispSession != null) "Extended display session is ready."
                                    else "Open Windows Unify → Displays → Extend Display to add a virtual monitor and stream it here.",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Spacer(Modifier.height(12.dp))
                                if (dispSession != null) {
                                    Button({ openDisplayViewer(dispSession) }, Modifier.fillMaxWidth()) { Text("Open fullscreen display") }
                                } else {
                                    Button(enabled = target != null, onClick = {
                                        val pid = target!!.optString("peer_id")
                                        scope.launch(Dispatchers.IO) {
                                            val res = UnifyCoreBridge.nativeRequestExtendedDisplay(pid, 1920, 1080, 60, 6000)
                                            withContext(Dispatchers.Main) {
                                                if (res.startsWith("error:")) {
                                                    notify(res.removePrefix("error:"))
                                                } else {
                                                    notify("Requested extended display — click Allow & extend in PC Requests (Bell).")
                                                    openDisplayViewer(
                                                        JSONObject()
                                                            .put("session_id", res)
                                                            .put("peer_id", pid)
                                                            .put("width", 1920)
                                                            .put("height", 1080),
                                                    )
                                                }
                                            }
                                        }
                                    }, modifier = Modifier.fillMaxWidth()) { Text("Request extended display") }
                                }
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
                                scope.launch(Dispatchers.IO) { UnifyCoreBridge.nativeSendPeerInput(pid, "stylus:$json", 0, 0) }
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
                            val notifOk = Build.VERSION.SDK_INT < 33 || ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
                            val camOk = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
                            val micOk = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
                            val mediaOk = remember(mediaPermRefresh) { UnifyGallery.hasMediaStorePermission(context) }
                            val contactsOk = ContextCompat.checkSelfPermission(context, Manifest.permission.READ_CONTACTS) == PackageManager.PERMISSION_GRANTED

                            UnifySurfaceCard {
                                Text("OS permissions for this device", style = MaterialTheme.typography.titleMedium)
                                Spacer(Modifier.height(4.dp))
                                Text(
                                    "Grant the features you plan to use. Sensitive session prompts (screen capture, webcam, microphone) still ask when a session begins. Per-device permissions live under Devices → Select device → Device permissions.",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Spacer(Modifier.height(10.dp))
                                Button(
                                    modifier = Modifier.fillMaxWidth(),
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
                                        if (req.isEmpty()) notify("All recommended permissions are already granted!")
                                        else wizardPerm.launch(req.toTypedArray())
                                    },
                                ) { Text("Grant missing permissions") }
                            }
                            Spacer(Modifier.height(8.dp))
                            UnifySettingsGroup {
                                UnifySettingsRow(UnifyIcon.Bell, "Notifications", if (notifOk) "Granted" else "Needed for pairing & session alerts", trailingToggle = notifOk, onToggle = {
                                    if (!notifOk && Build.VERSION.SDK_INT >= 33) wizardPerm.launch(arrayOf(Manifest.permission.POST_NOTIFICATIONS))
                                })
                                UnifySettingsRow(UnifyIcon.Camera, "Camera", if (camOk) "Granted" else "Needed for QR scan & Continuity Camera", trailingToggle = camOk, onToggle = {
                                    if (!camOk) wizardPerm.launch(arrayOf(Manifest.permission.CAMERA))
                                })
                                UnifySettingsRow(UnifyIcon.Mic, "Microphone", if (micOk) "Granted" else "Needed for wireless microphone", trailingToggle = micOk, onToggle = {
                                    if (!micOk) wizardPerm.launch(arrayOf(Manifest.permission.RECORD_AUDIO))
                                })
                                UnifySettingsRow(UnifyIcon.Gallery, "Photos & videos", if (mediaOk) "Granted" else "Needed for Gallery & backup", trailingToggle = mediaOk, onToggle = {
                                    if (!mediaOk) {
                                        val p = if (Build.VERSION.SDK_INT >= 34) arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
                                        else if (Build.VERSION.SDK_INT == 33) arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
                                        else arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
                                        wizardPerm.launch(p)
                                    }
                                })
                                UnifySettingsRow(UnifyIcon.Phone, "Contacts", if (contactsOk) "Granted" else "Optional — for shared contact queries", showDivider = false, trailingToggle = contactsOk, onToggle = {
                                    if (!contactsOk) wizardPerm.launch(arrayOf(Manifest.permission.READ_CONTACTS))
                                })
                            }
                            Spacer(Modifier.height(8.dp))
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                OutlinedButton(onClick = {
                                    org.unify.app.notifications.UnifyNotificationListener.openSettings(context)
                                }) { Text("Notification Access") }
                                OutlinedButton(onClick = {
                                    org.unify.app.input.UnifyAccessibilityService.openSettings(context)
                                }) { Text("Interactive Control") }
                            }
                            Spacer(Modifier.height(6.dp))
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                OutlinedButton(onClick = {
                                    context.startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
                                }) { Text("Open Android Settings") }
                                OutlinedButton(onClick = { subRoute = SubRoute.Diagnostics }) { Text("Diagnostics") }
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
