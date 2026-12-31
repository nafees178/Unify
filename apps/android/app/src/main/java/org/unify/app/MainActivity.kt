package org.unify.app

import android.Manifest
import android.app.Activity
import android.media.projection.MediaProjectionManager
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.provider.Settings
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import android.webkit.MimeTypeMap
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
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
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRailItemDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.CardDefaults
import androidx.compose.foundation.BorderStroke
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import org.unify.app.alarm.UnifyAlarm
import org.unify.app.audio.UnifyMicCapture
import org.unify.app.audio.UnifyAudioSessionService
import org.unify.app.ui.AudioStreamingPanel
import org.unify.app.comms.UnifyComms
import org.unify.app.discovery.UnifyDiscovery
import org.unify.app.ui.RemoteGalleryPanel
import org.unify.app.ui.CommunicationsPanel
import org.unify.app.ui.FolderSyncPanel
import org.unify.app.media.UnifyMediaControl
import org.unify.app.media.UnifyScreenCaptureService
import org.unify.app.network.UnifyHotspot
import org.unify.app.notifications.UnifyNotificationListener
import org.unify.app.scanner.UnifyScanner
import org.unify.app.service.UnifyPeerService
import org.unify.app.stylus.UnifyStylusPad
import org.unify.app.ui.QrCodePanel
import org.unify.app.ui.QrScannerPanel
import org.unify.app.ui.decodeQrImage
import org.unify.app.ui.theme.UnifyTheme
import org.unify.bridge.UnifyCoreBridge
import java.io.File

private enum class UnifyTab(val label: String) {
    Home("Home"),
    Transfer("Files"),
    Clipboard("Clip"),
    Inbox("Inbox"),
    Tools("Tools"),
    Permissions("Settings"),
}

class MainActivity : ComponentActivity() {
    companion object {
        @Volatile var hasActiveWindow = false
            private set
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        hasActiveWindow = hasFocus
        if (hasFocus) applyPendingClipboardIfAny()
    }

    private fun applyPendingClipboardIfAny() {
        val prefs = getSharedPreferences("unify_prefs", Context.MODE_PRIVATE)
        val pending = prefs.getString("pending_clipboard_text", null) ?: return
        if (pending.isBlank()) return
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return
        runCatching {
            cm.setPrimaryClip(android.content.ClipData.newPlainText("Unify", pending))
            prefs.edit().remove("pending_clipboard_text").apply()
            android.widget.Toast.makeText(this, "Copied clipboard from PC", android.widget.Toast.LENGTH_SHORT).show()
        }
    }

    override fun onPause() {
        hasActiveWindow = false
        super.onPause()
    }

    private var pendingMediaSessionId = mutableStateOf<String?>(null)
    private var pendingMediaKind = mutableStateOf<String?>(null)
    private var pendingMediaAutoAccept = mutableStateOf(false)
    private var pendingSharedUris = mutableStateOf<List<Uri>>(emptyList())

    private fun extractSharedUris(intent: Intent?): List<Uri> {
        if (intent == null) return emptyList()
        return when (intent.action) {
            Intent.ACTION_SEND -> {
                if (intent.type == "text/plain") return emptyList()
                val uri = if (Build.VERSION.SDK_INT >= 33) {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_STREAM)
                }
                listOfNotNull(uri)
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val list = if (Build.VERSION.SDK_INT >= 33) {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                }
                list?.filterNotNull().orEmpty()
            }
            else -> emptyList()
        }
    }

    private fun handleIntent(intent: Intent?) {
        if (intent == null) return
        val sid = intent.getStringExtra("open_media_session_id")
        if (!sid.isNullOrBlank()) {
            pendingMediaSessionId.value = sid
            pendingMediaKind.value = intent.getStringExtra("open_media_kind")
            pendingMediaAutoAccept.value = intent.getBooleanExtra("open_media_auto_accept", false)
        }
        val uris = extractSharedUris(intent)
        if (uris.isNotEmpty()) {
            pendingSharedUris.value = uris
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIntent(intent)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        handleIntent(intent)
        val sharedText = if (intent?.action == Intent.ACTION_SEND && intent.type == "text/plain") {
            intent.getStringExtra(Intent.EXTRA_TEXT)
        } else {
            null
        }
        setContent {
            org.unify.app.ui.redesign.UnifyRedesignApp(
                initialSharedText = sharedText,
                showNotifications = intent?.getBooleanExtra("show_notifications", false) == true,
                showTransfers = intent?.getBooleanExtra("show_transfers", false) == true,
                openMediaSessionId = pendingMediaSessionId.value,
                openMediaKind = pendingMediaKind.value,
                openMediaAutoAccept = pendingMediaAutoAccept.value,
                onClearOpenMedia = {
                    pendingMediaSessionId.value = null
                    pendingMediaKind.value = null
                    pendingMediaAutoAccept.value = false
                },
                sharedUris = pendingSharedUris.value,
                onClearSharedUris = { pendingSharedUris.value = emptyList() },
            )
        }
    }
}

@Composable
private fun UnifyApp(initialSharedText: String?, showNotifications: Boolean, showTransfers: Boolean) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("unify_prefs", Context.MODE_PRIVATE) }
    var selectedTab by remember {
        mutableStateOf(if (showNotifications) UnifyTab.Permissions else if (showTransfers) UnifyTab.Transfer else if (initialSharedText != null) UnifyTab.Clipboard else UnifyTab.Home)
    }
    var targetAddr by remember {
        mutableStateOf(prefs.getString("target_addr", "192.168.1.100:42420") ?: "192.168.1.100:42420")
    }
    var inviteJson by remember {
        mutableStateOf(prefs.getString("invite_json", "") ?: "")
    }
    var statusMessage by remember { mutableStateOf<String?>(null) }
    val initState by UnifyPeerService.initState.collectAsState()
    val serviceError by UnifyPeerService.lastError.collectAsState()
    val runtimeJson by UnifyPeerService.runtimeStateJson.collectAsState()
    val pendingHandoffs = remember(runtimeJson) { runCatching { JSONObject(runtimeJson).optJSONArray("pending_handoffs") }.getOrNull() ?: JSONArray() }
    val pendingCommunications = remember(runtimeJson) { runCatching { JSONObject(runtimeJson).optJSONArray("pending_communications") }.getOrNull() ?: JSONArray() }
    val mediaSessions = remember(runtimeJson) { runCatching { JSONObject(runtimeJson).optJSONArray("media_sessions") }.getOrNull() ?: JSONArray() }
    var captureOffer by remember { mutableStateOf<JSONObject?>(null) }
    val captureConsent = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        val offer = captureOffer
        captureOffer = null
        if (offer != null) {
            val id = offer.optString("session_id")
            if (result.resultCode == Activity.RESULT_OK && result.data != null) {
                runCatching { UnifyScreenCaptureService.start(context, result.data!!, id, offer.optInt("width"), offer.optInt("height"), offer.optInt("fps"), offer.optInt("bitrate_kbps")) }
                    .onFailure { UnifyCoreBridge.nativeStopMediaSession(id); statusMessage = "Screen sharing could not start" }
            } else {
                UnifyCoreBridge.nativeStopMediaSession(id)
                statusMessage = "Screen capture declined"
            }
        }
    }
    var micOffer by remember { mutableStateOf<String?>(null) }
    val micPermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        val id = micOffer
        micOffer = null
        if (id != null) {
            if (granted) runCatching { UnifyAudioSessionService.start(context, id, true) }
                .onFailure { UnifyCoreBridge.nativeStopMediaSession(id); statusMessage = "Microphone capture could not start" }
            else { UnifyCoreBridge.nativeStopMediaSession(id); statusMessage = "Microphone permission declined" }
        }
    }
    val handoffScope = rememberCoroutineScope()
    val startupStatus = when (initState) {
        "available" -> "Available for nearby devices"
        "paused" -> "Peer connectivity paused"
        "offline" -> "Offline"
        "recoverable_error" -> serviceError ?: "Peer runtime could not start"
        else -> "Starting local peer connectivity..."
    }
    val notes = remember { mutableStateListOf<String>() }
    val trustedPeers = remember { mutableStateListOf<String>() }
    var privateClipboard by remember { mutableStateOf(prefs.getBoolean("private_clipboard", false)) }

    val notifPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { _ ->
        // Whether granted or denied, peer connectivity still runs cleanly.
    }

    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= 33) {
            val granted = ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.POST_NOTIFICATIONS,
            ) == PackageManager.PERMISSION_GRANTED
            if (!granted) {
                try {
                    notifPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                } catch (_: Throwable) {
                }
            }
        }
        // Single owner: UnifyPeerService initializes SQLite, identity, TLS listener, and mDNS.
        UnifyPeerService.start(context)
    }

    val isWideScreen = LocalConfiguration.current.screenWidthDp >= 600
    val trustedCount = remember(runtimeJson) {
        val arr = runCatching { JSONObject(runtimeJson).optJSONArray("trusted_peers") }.getOrNull() ?: JSONArray()
        (0 until arr.length()).count { arr.optJSONObject(it)?.optBoolean("online") == true }
    }

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        bottomBar = {
            if (!isWideScreen) {
                NavigationBar(
                    containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
                    tonalElevation = 0.dp,
                ) {
                    UnifyTab.entries.forEach { tab ->
                        NavigationBarItem(
                            selected = selectedTab == tab,
                            onClick = { selectedTab = tab },
                            icon = {
                                Text(
                                    tab.label.take(1),
                                    fontWeight = if (selectedTab == tab) FontWeight.Bold else FontWeight.Medium,
                                )
                            },
                            label = { Text(tab.label, maxLines = 1) },
                            colors = NavigationBarItemDefaults.colors(
                                selectedIconColor = MaterialTheme.colorScheme.primary,
                                selectedTextColor = MaterialTheme.colorScheme.primary,
                                indicatorColor = MaterialTheme.colorScheme.primaryContainer,
                                unselectedIconColor = MaterialTheme.colorScheme.onSurfaceVariant,
                                unselectedTextColor = MaterialTheme.colorScheme.onSurfaceVariant,
                            ),
                        )
                    }
                }
            }
        },
    ) { padding ->
        Row(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding),
        ) {
            if (isWideScreen) {
                NavigationRail(
                    containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
                ) {
                    Spacer(Modifier.height(12.dp))
                    UnifyTab.entries.forEach { tab ->
                        NavigationRailItem(
                            selected = selectedTab == tab,
                            onClick = { selectedTab = tab },
                            icon = {
                                Text(
                                    tab.label.take(1),
                                    fontWeight = if (selectedTab == tab) FontWeight.Bold else FontWeight.Medium,
                                )
                            },
                            label = { Text(tab.label, maxLines = 1) },
                            colors = NavigationRailItemDefaults.colors(
                                selectedIconColor = MaterialTheme.colorScheme.primary,
                                selectedTextColor = MaterialTheme.colorScheme.primary,
                                indicatorColor = MaterialTheme.colorScheme.primaryContainer,
                                unselectedIconColor = MaterialTheme.colorScheme.onSurfaceVariant,
                                unselectedTextColor = MaterialTheme.colorScheme.onSurfaceVariant,
                            ),
                        )
                    }
                }
            }
            Column(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxSize()
                    .padding(horizontal = 16.dp, vertical = 14.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column {
                        Text(
                            text = if (selectedTab == UnifyTab.Home) "My ecosystem" else selectedTab.label,
                            style = MaterialTheme.typography.headlineLarge,
                            color = MaterialTheme.colorScheme.onBackground,
                        )
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(
                                        when {
                                            trustedCount > 0 || initState == "available" -> MaterialTheme.colorScheme.secondary
                                            initState == "paused" -> Color(0xFFFBBF24)
                                            else -> MaterialTheme.colorScheme.onSurfaceVariant
                                        },
                                    ),
                            )
                            Text(
                                text = statusMessage ?: if (trustedCount > 0) "$trustedCount device${if (trustedCount == 1) "" else "s"} connected" else startupStatus,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    Surface(
                        color = MaterialTheme.colorScheme.primaryContainer,
                        shape = RoundedCornerShape(999.dp),
                    ) {
                        Text(
                            text = "unify.",
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 5.dp),
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = FontWeight.Bold,
                            color = MaterialTheme.colorScheme.primary,
                        )
                    }
                }
            for (index in 0 until pendingHandoffs.length()) {
                val offer = pendingHandoffs.optJSONObject(index) ?: continue
                val activityId = offer.optString("activity_id")
                Card(modifier = Modifier.fillMaxWidth()) {
                    Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text("Link from ${offer.optString("from_name")}", style = MaterialTheme.typography.titleMedium)
                        Text(offer.optString("url"), style = MaterialTheme.typography.bodySmall)
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(onClick = { handoffScope.launch {
                                val url = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeGetHandoffUrl(activityId) }
                                if (url.startsWith("error:")) statusMessage = url
                                else try {
                                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                                    statusMessage = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeResolveHandoff(activityId, 1) }
                                } catch (_: Exception) { statusMessage = "No browser is available to open the link." }
                            } }) { Text("Open Link") }
                            OutlinedButton(onClick = { handoffScope.launch {
                                statusMessage = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeResolveHandoff(activityId, 0) }
                            } }) { Text("Decline") }
                        }
                    }
                }
            }
            for (index in 0 until mediaSessions.length()) {
                val session = mediaSessions.optJSONObject(index) ?: continue
                val direction = session.optString("direction")
                val kind = session.optString("kind")
                val state = session.optString("state")
                if (kind == "windows_display" && direction == "viewer" && state in setOf("pending", "active")) {
                    val id = session.optString("session_id")
                    val peerId = session.optString("peer_id")
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(if (state == "active") "Extended display ready" else "Connecting extended display…", style = MaterialTheme.typography.titleMedium)
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(onClick = {
                                    context.startActivity(
                                        Intent(context, org.unify.app.media.UnifyDisplayViewerActivity::class.java)
                                            .putExtra(org.unify.app.media.UnifyDisplayViewerActivity.EXTRA_SESSION_ID, id)
                                            .putExtra(org.unify.app.media.UnifyDisplayViewerActivity.EXTRA_PEER_ID, peerId)
                                            .putExtra(org.unify.app.media.UnifyDisplayViewerActivity.EXTRA_WIDTH, session.optInt("width", 1920))
                                            .putExtra(org.unify.app.media.UnifyDisplayViewerActivity.EXTRA_HEIGHT, session.optInt("height", 1080))
                                    )
                                }) { Text("Open Display") }
                                OutlinedButton(onClick = { UnifyCoreBridge.nativeStopMediaSession(id) }) { Text("Stop") }
                            }
                        }
                    }
                    continue
                }
                if (direction != "source" || state !in setOf("pending", "active")) continue
                val id = session.optString("session_id")
                val peers = runCatching { JSONObject(runtimeJson).optJSONArray("trusted_peers") }.getOrNull() ?: JSONArray()
                val peerName = (0 until peers.length()).mapNotNull { peers.optJSONObject(it) }.firstOrNull { it.optString("peer_id") == session.optString("peer_id") }?.optString("name") ?: "Paired device"
                val microphone = session.optString("kind") == "wireless_mic"
                Card(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(if (session.optString("state") == "pending") "${if (microphone) "Microphone" else "Screen sharing"} request from $peerName" else "Sharing ${if (microphone) "microphone" else "screen"} with $peerName", style = MaterialTheme.typography.titleMedium)
                        if (session.optString("state") == "pending") {
                            Text(if (microphone) "This device will hear your microphone until you stop sharing." else "Your screen will be visible to this device until you stop sharing.")
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(enabled = captureOffer == null && micOffer == null, onClick = {
                                    if (microphone) {
                                        if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                                            runCatching { UnifyAudioSessionService.start(context, id, true) }.onFailure { UnifyCoreBridge.nativeStopMediaSession(id); statusMessage = "Microphone unavailable" }
                                        } else { micOffer = id; micPermission.launch(Manifest.permission.RECORD_AUDIO) }
                                    } else {
                                        captureOffer = session
                                        captureConsent.launch(context.getSystemService(MediaProjectionManager::class.java).createScreenCaptureIntent())
                                    }
                                }) { Text(if (microphone) "Share microphone" else "Review screen sharing") }
                                OutlinedButton(onClick = { UnifyCoreBridge.nativeStopMediaSession(id) }) { Text("Decline") }
                            }
                        } else Button(onClick = { UnifyCoreBridge.nativeStopMediaSession(id); if (microphone) UnifyAudioSessionService.stop(context) else UnifyScreenCaptureService.stop(context) }) { Text("Stop sharing") }
                    }
                }
            }
            for (index in 0 until pendingCommunications.length()) {
                val offer = pendingCommunications.optJSONObject(index) ?: continue
                val id = offer.optString("offer_id")
                Card(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("${if (offer.optString("action") == "dial") "Call" else "Message"} request from ${offer.optString("from_name")}", style = MaterialTheme.typography.titleMedium)
                        Text(offer.optString("phone_number"))
                        if (offer.optString("body").isNotEmpty()) Text(offer.optString("body"))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(onClick = { handoffScope.launch {
                                val result = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeTakeCommunicationOffer(id, 1) }
                                if (result.startsWith("error:")) statusMessage = result
                                else statusMessage = runCatching {
                                    val approved = JSONObject(result)
                                    if (approved.getString("action") == "dial") UnifyComms.openNativeDialer(context, approved.getString("phone_number"))
                                    else UnifyComms.openSmsComposer(context, approved.getString("phone_number"), approved.getString("body"))
                                    "Opened system communication app. Confirm there to call or send."
                                }.getOrElse { "The requested communication app is unavailable." }
                            } }) { Text(if (offer.optString("action") == "dial") "Open dialer" else "Open composer") }
                            OutlinedButton(onClick = { handoffScope.launch {
                                val result = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeTakeCommunicationOffer(id, 0) }
                                statusMessage = if (result.startsWith("error:")) result else "Communication request declined"
                            } }) { Text("Decline") }
                        }
                    }
                }
            }
            when (selectedTab) {
                UnifyTab.Home -> HomeTab(
                    targetAddr = targetAddr,
                    onTargetAddrChange = {
                        targetAddr = it
                        prefs.edit().putString("target_addr", it).apply()
                    },
                    inviteJson = inviteJson,
                    onInviteJsonChange = {
                        inviteJson = it
                        prefs.edit().putString("invite_json", it).apply()
                    },
                    trustedPeers = trustedPeers,
                    onNavigateTab = { selectedTab = it },
                    onStatus = { statusMessage = it },
                )
                UnifyTab.Transfer -> TransferTab(
                    targetAddr = targetAddr,
                    inviteJson = inviteJson,
                    onStatus = { statusMessage = it },
                )
                UnifyTab.Clipboard -> ClipboardTab(
                    initialText = initialSharedText ?: "",
                    targetAddr = targetAddr,
                    inviteJson = inviteJson,
                    privateMode = privateClipboard,
                    onPrivateModeChange = { value ->
                        val response = UnifyCoreBridge.nativeSetClipboardPaused(if (value) 1 else 0)
                        if (response.startsWith("ok:")) { privateClipboard = value; prefs.edit().putBoolean("private_clipboard", value).apply() }
                        else statusMessage = response
                    },
                    onStatus = { statusMessage = it },
                )
                UnifyTab.Inbox -> InboxTab(
                    targetAddr = targetAddr,
                    inviteJson = inviteJson,
                    notes = notes,
                    onAddNote = { notes.add(0, it) },
                    onStatus = { statusMessage = it },
                )
                UnifyTab.Tools -> ToolsTab(
                    targetAddr = targetAddr,
                    inviteJson = inviteJson,
                    onStatus = { statusMessage = it },
                )
                UnifyTab.Permissions -> PermissionsTab()
            }
            }
        }
    }
}

@Composable
private fun HomeTab(
    targetAddr: String,
    onTargetAddrChange: (String) -> Unit,
    inviteJson: String,
    onInviteJsonChange: (String) -> Unit,
    trustedPeers: List<String>,
    onNavigateTab: (UnifyTab) -> Unit,
    onStatus: (String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val stateJson by UnifyPeerService.runtimeStateJson.collectAsState()
    val serviceErr by UnifyPeerService.lastError.collectAsState()

    val parsed = remember(stateJson) {
        try {
            JSONObject(stateJson)
        } catch (_: Exception) {
            JSONObject()
        }
    }
    val mode = parsed.optString("mode", "offline")
    val localPort = parsed.optInt("local_port", 0)
    val localShortId = parsed.optString("local_short_id", "—")
    val discoveredArr = parsed.optJSONArray("discovered_peers") ?: JSONArray()
    val pendingArr = parsed.optJSONArray("pending_pairings") ?: JSONArray()
    val trustedArr = parsed.optJSONArray("trusted_peers") ?: JSONArray()

    var quickNote by remember { mutableStateOf("") }
    var manualHost by remember { mutableStateOf(targetAddr) }
    var showDiagnostics by remember { mutableStateOf(false) }
    var showQr by remember { mutableStateOf(false) }
    var showScanner by remember { mutableStateOf(false) }
    var scanningRequest by remember { mutableStateOf(false) }
    fun pairQr(raw: String) {
        showScanner = false
        scanningRequest = true
        scope.launch {
            try {
                val result = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeRequestQrPairing(raw) }
                onStatus(if (result.startsWith("error:")) result else "QR verified. Compare the six-digit pairing code on both devices.")
            } finally { scanningRequest = false }
        }
    }
    val qrImagePicker = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) {
            scanningRequest = true
            scope.launch {
                try {
                    val raw = withContext(Dispatchers.IO) { decodeQrImage(context, uri) }
                    pairQr(raw)
                } catch (e: Exception) {
                    scanningRequest = false
                    onStatus("No readable pairing QR in selected image")
                }
            }
        }
    }
    val cameraPermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        showScanner = granted
        if (!granted) onStatus("Camera permission is required to scan a pairing QR code.")
    }

    val batteryPct = remember {
        val bm = context.getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
        bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)
    }

    // Device status card (clean consumer-friendly, zero IDs/ports on Home)
    Card(
        modifier = Modifier.fillMaxWidth(),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
    ) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "This device · ${if (mode == "available") "Available" else if (mode == "paused") "Paused" else "Offline"}",
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                batteryPct?.let {
                    Text(
                        "$it%",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            serviceErr?.let {
                Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                listOf("available" to "Available", "paused" to "Paused", "offline" to "Offline").forEach { (key, label) ->
                    if (mode == key) {
                        Button(
                            onClick = { UnifyPeerService.setAvailability(context, key) },
                            modifier = Modifier.weight(1f),
                        ) { Text(label, maxLines = 1) }
                    } else {
                        OutlinedButton(
                            onClick = { UnifyPeerService.setAvailability(context, key) },
                            modifier = Modifier.weight(1f),
                        ) { Text(label, maxLines = 1) }
                    }
                }
            }
        }
    }

    // Quick actions grid matching Android mockup
    Text(
        "Quick actions",
        style = MaterialTheme.typography.titleMedium,
        color = MaterialTheme.colorScheme.onBackground,
    )
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
        listOf(
            "Files" to { onNavigateTab(UnifyTab.Transfer) },
            "Clipboard" to { onNavigateTab(UnifyTab.Clipboard) },
            "Inbox" to { onNavigateTab(UnifyTab.Inbox) },
        ).forEach { (label, action) ->
            Card(
                modifier = Modifier.weight(1f),
                onClick = action,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 14.dp, horizontal = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurface)
                }
            }
        }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
        listOf(
            "Tools" to { onNavigateTab(UnifyTab.Tools) },
            "Show QR" to { showQr = !showQr },
            "Settings" to { onNavigateTab(UnifyTab.Permissions) },
        ).forEach { (label, action) ->
            Card(
                modifier = Modifier.weight(1f),
                onClick = action,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 14.dp, horizontal = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurface)
                }
            }
        }
    }

    // Pending Pairing Requests with real 6-digit SAS verification code
    if (pendingArr.length() > 0) {
        for (i in 0 until pendingArr.length()) {
            val req = pendingArr.optJSONObject(i) ?: continue
            val reqId = req.optString("request_id")
            val remoteName = req.optString("remote_name", "Nearby Device")
            val sas = req.optString("sas_code", "------")
            val dir = req.optString("direction", "Incoming")
            Card(modifier = Modifier.fillMaxWidth()) {
                Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("$dir Pairing Request", style = MaterialTheme.typography.titleMedium)
                    Text("$remoteName wants to connect. Confirm this code matches both screens:")
                    Text(
                        text = sas,
                        style = MaterialTheme.typography.headlineMedium,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                        Button(
                            onClick = {
                                scope.launch(Dispatchers.IO) {
                                    val r = UnifyCoreBridge.nativeAcceptPairing(reqId)
                                    withContext(Dispatchers.Main) { onStatus("Pairing accept: $r") }
                                }
                            },
                            modifier = Modifier.weight(1f),
                        ) { Text("Confirm") }
                        OutlinedButton(
                            onClick = {
                                scope.launch(Dispatchers.IO) {
                                    val r = UnifyCoreBridge.nativeRejectPairing(reqId)
                                    withContext(Dispatchers.Main) { onStatus("Pairing rejected: $r") }
                                }
                            },
                            modifier = Modifier.weight(1f),
                        ) { Text("Reject") }
                    }
                }
            }
        }
    }

    // Nearby Devices discovered via local network (no raw IP:port exposed on Home)
    Card(
        modifier = Modifier.fillMaxWidth(),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
    ) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Nearby devices (${discoveredArr.length()})", style = MaterialTheme.typography.titleMedium)
            if (discoveredArr.length() == 0) {
                Text(
                    "Searching automatically for Unify PCs, phones, and tablets nearby…",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            } else {
                for (i in 0 until discoveredArr.length()) {
                    val d = discoveredArr.optJSONObject(i) ?: continue
                    val dName = d.optString("display_name", "Device")
                    val dType = d.optString("device_type", "peer").replaceFirstChar { it.uppercase() }
                    val dHost = d.optString("host")
                    val dPort = d.optInt("port", 0)
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(dName, style = MaterialTheme.typography.bodyMedium)
                            Text("$dType · Available nearby", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                        Button(onClick = {
                            scope.launch(Dispatchers.IO) {
                                val res = UnifyCoreBridge.nativeRequestPairing(dHost, dPort)
                                withContext(Dispatchers.Main) {
                                    onTargetAddrChange("$dHost:$dPort")
                                    onStatus(
                                        if (res.startsWith("error:")) res else "Pairing request sent to $dName — verify 6-digit code."
                                    )
                                }
                            }
                        }) { Text("Pair") }
                    }
                }
            }
        }
    }

    // Trusted Ecosystem Devices (direct multi-peer messaging & revocation)
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Trusted Ecosystem (${trustedArr.length()})", style = MaterialTheme.typography.titleMedium)
            if (trustedArr.length() == 0 && trustedPeers.isEmpty()) {
                Text("No paired devices yet. Tap Pair on a nearby device above.", style = MaterialTheme.typography.bodySmall)
            } else {
                OutlinedTextField(
                    value = quickNote,
                    onValueChange = { quickNote = it },
                    label = { Text("Quick note to send directly") },
                    modifier = Modifier.fillMaxWidth(),
                )
                for (i in 0 until trustedArr.length()) {
                    val p = trustedArr.optJSONObject(i) ?: continue
                    val pId = p.optString("peer_id")
                    val pShort = p.optString("short_id")
                    val pName = p.optString("name", "Peer")
                    val pType = p.optString("device_type", "device")
                    val pOnline = p.optBoolean("online", false)
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(
                            "• $pName ($pType · $pShort) · ${if (pOnline) "Connected" else "Saved"}",
                            style = MaterialTheme.typography.bodyMedium,
                        )
                        p.optJSONObject("health")?.let { health ->
                            val stale = health.optLong("stale_after_ms") <= System.currentTimeMillis()
                            val battery = if (health.isNull("battery_percent")) "Battery unavailable" else "Battery " + health.optInt("battery_percent") + "%" + if (health.optBoolean("charging")) " · Charging" else ""
                            Text(battery + if (stale) " · Stale" else "", style = MaterialTheme.typography.bodySmall)
                            if (!health.isNull("storage_free_bytes")) Text("Free storage: " + (health.optLong("storage_free_bytes") / 1024 / 1024) + " MB")
                        }
                        if (!p.isNull("rtt_ms")) Text("Latency: " + p.optLong("rtt_ms") + " ms", style = MaterialTheme.typography.bodySmall)
                        val allowed = p.optJSONArray("allowed_native_actions") ?: JSONArray()
                        listOf("ring" to "Allow incoming ring", "clipboard" to "Allow incoming clipboard", "handoff" to "Allow incoming links", "media" to "Allow remote media control", "notifications" to "Allow incoming notifications", "files" to "Auto-accept files from this device", "health" to "Allow device health reports", "health_share" to "Share my health with this device", "gallery" to "Allow this device to browse selected gallery").forEach { (feature, label) ->
                            val enabled = (0 until allowed.length()).any { allowed.optString(it) == feature }
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                                Switch(checked = enabled, onCheckedChange = { value ->
                                    scope.launch {
                                        val result = withContext(Dispatchers.IO) {
                                            UnifyCoreBridge.nativeSetNativePermission(pId, feature, if (value) 1 else 0).also {
                                                if (!it.startsWith("error:") && feature == "gallery" && !value) org.unify.app.media.UnifyGallery.forgetSelection(context, pId)
                                            }
                                        }
                                        onStatus(result)
                                    }
                                })
                                Text(label)
                            }
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedButton(onClick = {
                                val text = quickNote.trim().ifEmpty { "Hello from Unify!" }
                                scope.launch(Dispatchers.IO) {
                                    val r = UnifyCoreBridge.nativeSendNoteToPeer(pId, text)
                                    withContext(Dispatchers.Main) { onStatus("Note to $pName: $r") }
                                }
                            }) { Text("Send Note") }
                            OutlinedButton(onClick = {
                                scope.launch(Dispatchers.IO) {
                                    val r = UnifyCoreBridge.nativeSendRingToPeer(pId, 1)
                                    withContext(Dispatchers.Main) { onStatus("Ring $pName: $r") }
                                }
                            }) { Text("Find") }
                            OutlinedButton(onClick = {
                                scope.launch(Dispatchers.IO) {
                                    val r = UnifyCoreBridge.nativeRevokePeer(pId)
                                    if (!r.startsWith("error:")) org.unify.app.media.UnifyGallery.forgetSelection(context, pId)
                                    withContext(Dispatchers.Main) { onStatus("Revoked $pName: $r") }
                                }
                            }) { Text("Remove") }
                        }
                    }
                }
            }
        }
    }

    OutlinedButton(onClick = {
        if (showScanner) showScanner = false
        else if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) showScanner = true
        else cameraPermission.launch(Manifest.permission.CAMERA)
    }, enabled = !scanningRequest, modifier = Modifier.fillMaxWidth()) {
        Text(if (showScanner) "Close QR Scanner" else "Scan Pairing QR")
    }
    if (showScanner) QrScannerPanel(onScanned = ::pairQr)
    OutlinedButton(onClick = { showScanner = false; qrImagePicker.launch("image/*") }, enabled = !scanningRequest, modifier = Modifier.fillMaxWidth()) {
        Text("Choose Pairing QR Image")
    }

    // Advanced Network Diagnostics (collapsed by default — keeps normal UX clean)
    OutlinedButton(
        onClick = { showQr = !showQr },
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(if (showQr) "Hide My Pairing QR" else "Show My Pairing QR")
    }
    if (showQr) {
        QrCodePanel()
    }
    OutlinedButton(
        onClick = { showDiagnostics = !showDiagnostics },
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(if (showDiagnostics) "Hide Network Diagnostics" else "Advanced Network Diagnostics")
    }
    if (showDiagnostics) {
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Manual Direct Connect (Fallback)", style = MaterialTheme.typography.titleSmall)
                OutlinedTextField(
                    value = manualHost,
                    onValueChange = {
                        manualHost = it
                        onTargetAddrChange(it)
                    },
                    label = { Text("Peer IP:port") },
                    modifier = Modifier.fillMaxWidth(),
                )
                Button(
                    onClick = {
                        val parts = manualHost.trim().split(":")
                        val h = parts.getOrNull(0).orEmpty()
                        val p = parts.getOrNull(1)?.toIntOrNull() ?: 0
                        if (h.isBlank() || p <= 0) {
                            onStatus("Enter host:port (e.g. 192.168.1.20:42420)")
                        } else {
                            scope.launch(Dispatchers.IO) {
                                val r = UnifyCoreBridge.nativeRequestPairing(h, p)
                                withContext(Dispatchers.Main) { onStatus("Manual pairing: $r") }
                            }
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                ) { Text("Connect & Pair by IP") }
                Text("Local ID: ${parsed.optString("local_peer_id", "—").take(24)}…", style = MaterialTheme.typography.bodySmall)
                Text("Listening Port: $localPort · Mode: $mode", style = MaterialTheme.typography.bodySmall)
                Text("Legacy Invite JSON (optional):", style = MaterialTheme.typography.bodySmall)
                OutlinedTextField(
                    value = inviteJson,
                    onValueChange = onInviteJsonChange,
                    label = { Text("Legacy Invite JSON") },
                    modifier = Modifier.fillMaxWidth(),
                    minLines = 2,
                )
            }
        }
    }
}

@Composable
private fun TransferTab(
    targetAddr: String,
    inviteJson: String,
    onStatus: (String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val stateJson by UnifyPeerService.runtimeStateJson.collectAsState()
    val trustedPeersList = remember(stateJson) {
        val out = mutableListOf<Pair<String, String>>()
        try {
            val arr = JSONObject(stateJson).optJSONArray("trusted_peers") ?: JSONArray()
            for (i in 0 until arr.length()) {
                val p = arr.optJSONObject(i) ?: continue
                val id = p.optString("peer_id")
                val name = "${p.optString("name", "Peer")} (${p.optString("device_type", "device")})"
                if (id.isNotBlank()) out.add(id to name)
            }
        } catch (_: Exception) {
        }
        out
    }
    var selectedPeerId by remember { mutableStateOf<String?>(null) }
    val activePeerId = selectedPeerId?.takeIf { id -> trustedPeersList.any { it.first == id } }
        ?: trustedPeersList.firstOrNull()?.first

    var sending by remember { mutableStateOf(false) }
    var savingTransferId by remember { mutableStateOf<String?>(null) }
    val transfers = remember(stateJson) { runCatching { JSONObject(stateJson).optJSONArray("transfers") }.getOrNull() ?: JSONArray() }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        val peer = activePeerId ?: return@rememberLauncherForActivityResult
        if (uris.isEmpty()) return@rememberLauncherForActivityResult
        sending = true
        onStatus("Sending selected files")
        scope.launch {
            try {
                val res = withContext(Dispatchers.IO) {
                    var count = 0
                    for (uri in uris) {
                        val displayName = resolveDisplayName(context, uri)
                        val tempFile = File.createTempFile("unify_send_", ".bin", context.cacheDir)
                        try {
                            context.contentResolver.openInputStream(uri)?.use { input ->
                                tempFile.outputStream().use { output -> input.copyTo(output) }
                            } ?: return@withContext "Unable to read selected file"
                            val result = UnifyCoreBridge.nativeSendFileToPeer(peer, tempFile.absolutePath, displayName)
                            if (!result.startsWith("ok:")) return@withContext "$count file(s) sent before error: $result"
                            count++
                        } finally { tempFile.delete() }
                    }
                    "$count file(s) delivered"
                }
                onStatus(res)
            } catch (e: Exception) { onStatus("File transfer failed: " + e.message) }
            finally { sending = false }
        }
    }

    val savePicker = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val id = savingTransferId
        savingTransferId = null
        if (uri != null && id != null) scope.launch {
            val result = withContext(Dispatchers.IO) {
                try {
                    val path = UnifyCoreBridge.nativeGetReceivedFilePath(id)
                    if (path.startsWith("error:")) return@withContext path
                    context.contentResolver.openOutputStream(uri)?.use { out -> File(path).inputStream().use { it.copyTo(out) } }
                        ?: return@withContext "Cannot open selected destination"
                    "File copy saved"
                } catch (e: Exception) { "Save failed: " + e.message }
            }
            onStatus(result)
        }
    }

    fun openReceived(id: String, share: Boolean) {
        scope.launch {
            try {
                val path = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeGetReceivedFilePath(id) }
                if (path.startsWith("error:")) { onStatus(path); return@launch }
                val file = File(path)
                val uri = FileProvider.getUriForFile(context, context.packageName + ".files", file)
                val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "application/octet-stream"
                val request = if (share) Intent(Intent.ACTION_SEND).apply { type = mime; putExtra(Intent.EXTRA_STREAM, uri) }
                    else Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime)
                request.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                context.startActivity(Intent.createChooser(request, if (share) "Share received file" else "Open received file"))
            } catch (e: Exception) { onStatus("Unable to open received file: " + e.message) }
        }
    }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text("Send File Directly", style = MaterialTheme.typography.titleMedium)
            Text(
                "Uses Android Storage Access Framework (SAF). Send directly to any paired phone, tablet, or PC.",
                style = MaterialTheme.typography.bodySmall,
            )
            if (trustedPeersList.isNotEmpty()) {
                Text("Recipient:", style = MaterialTheme.typography.labelLarge)
                trustedPeersList.forEach { (id, label) ->
                    val isSelected = id == activePeerId
                    if (isSelected) {
                        Button(onClick = { selectedPeerId = id }, modifier = Modifier.fillMaxWidth()) {
                            Text("✓ $label")
                        }
                    } else {
                        OutlinedButton(onClick = { selectedPeerId = id }, modifier = Modifier.fillMaxWidth()) {
                            Text(label)
                        }
                    }
                }
            } else {
                Text("No paired devices yet — pair one on Home.", style = MaterialTheme.typography.bodySmall)
            }
            Button(
                onClick = { picker.launch(arrayOf("*/*")) },
                enabled = activePeerId != null && !sending,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(if (sending) "Sending…" else "Pick & Send Files")
            }
        }
    }
    androidx.compose.runtime.key(activePeerId) {
        FolderSyncPanel(activePeerId, trustedPeersList.firstOrNull { it.first == activePeerId }?.second, onStatus)
    }
    Text("Transfer history", style = MaterialTheme.typography.titleMedium)
    if (transfers.length() == 0) Text("No transfers yet.")
    for (index in 0 until transfers.length()) {
        val transfer = transfers.optJSONObject(index) ?: continue
        val id = transfer.optString("transfer_id")
        val total = transfer.optLong("total_bytes")
        val committed = transfer.optLong("committed_bytes")
        val state = transfer.optString("state")
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(modifier = Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(transfer.optString("file_name"), style = MaterialTheme.typography.titleSmall)
                Text((if (transfer.optString("direction") == "sent") "To " else "From ") + transfer.optString("peer_name"))
                Text("$state · $committed / $total bytes")
                if (state == "transferring") androidx.compose.material3.LinearProgressIndicator(progress = { if (total > 0) (committed.toFloat() / total).coerceIn(0f, 1f) else 0f }, modifier = Modifier.fillMaxWidth())
                if (state == "completed" && transfer.optString("direction") == "received") {
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        OutlinedButton(onClick = { openReceived(id, false) }) { Text("Open") }
                        OutlinedButton(onClick = { openReceived(id, true) }) { Text("Share") }
                        OutlinedButton(onClick = { savingTransferId = id; savePicker.launch(transfer.optString("file_name")) }) { Text("Save copy") }
                    }
                }
            }
        }
    }

}

@Composable
private fun ClipboardTab(
    initialText: String,
    targetAddr: String,
    inviteJson: String,
    privateMode: Boolean,
    onPrivateModeChange: (Boolean) -> Unit,
    onStatus: (String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var draft by remember { mutableStateOf(initialText) }
    val stateJson by UnifyPeerService.runtimeStateJson.collectAsState()
    val trustedPeersList = remember(stateJson) {
        val out = mutableListOf<Pair<String, String>>()
        try {
            val arr = JSONObject(stateJson).optJSONArray("trusted_peers") ?: JSONArray()
            for (i in 0 until arr.length()) {
                val p = arr.optJSONObject(i) ?: continue
                val id = p.optString("peer_id")
                val name = "${p.optString("name", "Peer")} (${p.optString("device_type", "device")})"
                if (id.isNotBlank()) out.add(id to name)
            }
        } catch (_: Exception) {
        }
        out
    }
    var selectedPeerId by remember { mutableStateOf<String?>(null) }
    val activePeerId = selectedPeerId?.takeIf { id -> trustedPeersList.any { it.first == id } }
        ?: trustedPeersList.firstOrNull()?.first

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Private Pause Mode", style = MaterialTheme.typography.titleMedium)
                Switch(checked = privateMode, onCheckedChange = onPrivateModeChange)
            }
            Text("Android 10+ restricts background clipboard reads. Use explicit paste/send below.")
            if (trustedPeersList.isNotEmpty()) {
                Text("Recipient:", style = MaterialTheme.typography.labelLarge)
                trustedPeersList.forEach { (id, label) ->
                    if (id == activePeerId) {
                        Button(onClick = { selectedPeerId = id }, modifier = Modifier.fillMaxWidth()) {
                            Text("✓ $label")
                        }
                    } else {
                        OutlinedButton(onClick = { selectedPeerId = id }, modifier = Modifier.fillMaxWidth()) {
                            Text(label)
                        }
                    }
                }
            }
            OutlinedButton(
                onClick = {
                    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                    val clip = cm?.primaryClip?.getItemAt(0)?.coerceToText(context)?.toString()
                    if (!clip.isNullOrBlank()) {
                        draft = clip
                        onStatus("Loaded ${clip.length} chars from foreground clipboard.")
                    } else {
                        onStatus("Clipboard is empty or restricted.")
                    }
                },
            ) {
                Text("Paste from Clipboard")
            }
            OutlinedTextField(
                value = draft,
                onValueChange = { draft = it },
                label = { Text("Text or URL to send") },
                modifier = Modifier.fillMaxWidth(),
            )
            Button(
                enabled = !privateMode && draft.isNotBlank() && (activePeerId != null || inviteJson.isNotBlank()),
                onClick = {
                    val payload = draft
                    onStatus("Sending clipboard over mutual TLS 1.3…")
                    scope.launch {
                        val res = withContext(Dispatchers.IO) {
                            if (activePeerId != null) {
                                UnifyCoreBridge.nativeSendClipToPeer(activePeerId, payload)
                            } else {
                                UnifyCoreBridge.nativeSendClip(targetAddr, inviteJson, payload)
                            }
                        }
                        onStatus(res)
                        if (res.startsWith("ok:")) draft = ""
                    }
                },
            ) {
                Text("Send Clipboard Now")
            }
        }
    }
}

@Composable
private fun InboxTab(
    targetAddr: String,
    inviteJson: String,
    notes: List<String>,
    onAddNote: (String) -> Unit,
    onStatus: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var draft by remember { mutableStateOf("") }
    val stateJson by UnifyPeerService.runtimeStateJson.collectAsState()
    val trustedPeersList = remember(stateJson) {
        val out = mutableListOf<Pair<String, String>>()
        try {
            val arr = JSONObject(stateJson).optJSONArray("trusted_peers") ?: JSONArray()
            for (i in 0 until arr.length()) {
                val p = arr.optJSONObject(i) ?: continue
                val id = p.optString("peer_id")
                val name = "${p.optString("name", "Peer")} (${p.optString("device_type", "device")})"
                if (id.isNotBlank()) out.add(id to name)
            }
        } catch (_: Exception) {
        }
        out
    }
    var selectedPeerId by remember { mutableStateOf<String?>(null) }
    val activePeerId = selectedPeerId?.takeIf { id -> trustedPeersList.any { it.first == id } }
        ?: trustedPeersList.firstOrNull()?.first

    val liveNotes = remember(stateJson) {
        val out = mutableListOf<String>()
        try {
            val raw = UnifyCoreBridge.nativeListRuntimeNotes(50)
            val arr = JSONArray(raw)
            for (i in 0 until arr.length()) {
                val body = arr.optJSONObject(i)?.optString("body").orEmpty()
                if (body.isNotBlank()) out.add(body)
            }
        } catch (_: Throwable) {
        }
        out
    }

    if (trustedPeersList.isNotEmpty()) {
        Text("Recipient:", style = MaterialTheme.typography.labelLarge)
        trustedPeersList.forEach { (id, label) ->
            if (id == activePeerId) {
                Button(onClick = { selectedPeerId = id }, modifier = Modifier.fillMaxWidth()) {
                    Text("✓ $label")
                }
            } else {
                OutlinedButton(onClick = { selectedPeerId = id }, modifier = Modifier.fillMaxWidth()) {
                    Text(label)
                }
            }
        }
    }
    OutlinedTextField(
        value = draft,
        onValueChange = { draft = it },
        label = { Text("New personal note") },
        modifier = Modifier.fillMaxWidth(),
    )
    Button(
        enabled = draft.isNotBlank(),
        onClick = {
            val text = draft.trim()
            onAddNote(text)
            draft = ""
            scope.launch {
                val saved = withContext(Dispatchers.IO) {
                    try {
                        UnifyCoreBridge.nativeSaveInboxNote(text)
                    } catch (_: UnsatisfiedLinkError) {
                        "local"
                    }
                }
                if (activePeerId != null) {
                    onStatus("Sending note directly over mutual TLS 1.3…")
                    val res = withContext(Dispatchers.IO) {
                        UnifyCoreBridge.nativeSendNoteToPeer(activePeerId, text)
                    }
                    onStatus(res)
                } else if (inviteJson.isNotBlank()) {
                    onStatus("Saved ($saved); sending note over TLS 1.3...")
                    val res = withContext(Dispatchers.IO) {
                        UnifyCoreBridge.nativeSendNote(targetAddr, inviteJson, text)
                    }
                    onStatus(res)
                } else {
                    onStatus("Persisted locally ($saved).")
                }
            }
        },
    ) {
        Text("Save & Send Note")
    }
    Spacer(modifier = Modifier.height(4.dp))
    val combined = (liveNotes + notes).distinct()
    combined.forEach { note ->
        Card(modifier = Modifier.fillMaxWidth()) {
            Text(text = note, modifier = Modifier.padding(14.dp))
        }
    }
}

@Composable
private fun ToolsTab(
    targetAddr: String,
    inviteJson: String,
    onStatus: (String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var urlDraft by remember { mutableStateOf("https://github.com/nafees178/Unify") }
    val stateJson by UnifyPeerService.runtimeStateJson.collectAsState()
    val trustedPeersList = remember(stateJson) {
        val out = mutableListOf<Pair<String, String>>()
        try {
            val arr = JSONObject(stateJson).optJSONArray("trusted_peers") ?: JSONArray()
            for (i in 0 until arr.length()) {
                val p = arr.optJSONObject(i) ?: continue
                val id = p.optString("peer_id")
                val name = "${p.optString("name", "Peer")} (${p.optString("device_type", "device")})"
                if (id.isNotBlank()) out.add(id to name)
            }
        } catch (_: Exception) {
        }
        out
    }
    var selectedPeerId by remember { mutableStateOf<String?>(null) }
    val activePeerId = selectedPeerId?.takeIf { id -> trustedPeersList.any { it.first == id } }
        ?: trustedPeersList.firstOrNull()?.first

    if (trustedPeersList.isNotEmpty()) {
        Text("Target Device:", style = MaterialTheme.typography.labelLarge)
        trustedPeersList.forEach { (id, label) ->
            if (id == activePeerId) {
                Button(onClick = { selectedPeerId = id }, modifier = Modifier.fillMaxWidth()) {
                    Text("✓ $label")
                }
            } else {
                OutlinedButton(onClick = { selectedPeerId = id }, modifier = Modifier.fillMaxWidth()) {
                    Text(label)
                }
            }
        }
    }

    val selectedPeer = remember(stateJson, activePeerId) {
        runCatching {
            val peers = JSONObject(stateJson).optJSONArray("trusted_peers") ?: JSONArray()
            (0 until peers.length()).mapNotNull { peers.optJSONObject(it) }.firstOrNull { it.optString("peer_id") == activePeerId }
        }.getOrNull()
    }
    val commsGrants = selectedPeer?.optJSONArray("allowed_native_actions")?.let { grants -> (0 until grants.length()).map { grants.optString(it) }.toSet() }.orEmpty()
    val audioSessions = remember(stateJson) {
        runCatching {
            val sessions = JSONObject(stateJson).optJSONArray("media_sessions") ?: JSONArray()
            (0 until sessions.length()).mapNotNull { sessions.optJSONObject(it) }
        }.getOrDefault(emptyList())
    }
    AudioStreamingPanel(selectedPeer, audioSessions, onStatus)
    CommunicationsPanel(activePeerId, selectedPeer?.optString("name"), selectedPeer?.optString("device_type") in setOf("phone", "tablet", "android"), commsGrants, onStatus)

    androidx.compose.runtime.key(activePeerId) {
        RemoteGalleryPanel(activePeerId, trustedPeersList.firstOrNull { it.first == activePeerId }?.second, onStatus)
    }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("URL Handoff", style = MaterialTheme.typography.titleMedium)
            OutlinedTextField(
                value = urlDraft,
                onValueChange = { urlDraft = it },
                label = { Text("https:// URL to open on target device") },
                modifier = Modifier.fillMaxWidth(),
            )
            Button(
                enabled = activePeerId != null && urlDraft.isNotBlank(),
                onClick = {
                    val u = urlDraft.trim()
                    onStatus("Sending handoff URL…")
                    scope.launch {
                        val res = withContext(Dispatchers.IO) {
                            if (activePeerId != null) {
                                UnifyCoreBridge.nativeSendHandoffToPeer(activePeerId, u)
                            } else {
                                "error:select a trusted device"
                            }
                        }
                        onStatus(res)
                    }
                },
            ) {
                Text("Send Link for Approval")
            }
        }
    }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Device Health & Find Device", style = MaterialTheme.typography.titleMedium)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    enabled = activePeerId != null,
                    onClick = {
                        val id = activePeerId ?: return@Button
                        scope.launch {
                            onStatus(withContext(Dispatchers.IO) {
                                val bm = context.getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
                                val fs = android.os.StatFs(context.filesDir.path)
                                UnifyCoreBridge.nativeUpdateLocalHealth(bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: -1, if (bm?.isCharging == true) 1 else 0, fs.availableBytes, fs.totalBytes)
                                UnifyCoreBridge.nativePublishHealth(id)
                            })
                        }
                    },
                ) {
                    Text("Send Health")
                }
                OutlinedButton(
                    enabled = activePeerId != null || inviteJson.isNotBlank(),
                    onClick = {
                        onStatus("Sending ring request…")
                        scope.launch {
                            val res = withContext(Dispatchers.IO) {
                                if (activePeerId != null) {
                                    UnifyCoreBridge.nativeSendRingToPeer(activePeerId, 1)
                                } else {
                                    UnifyCoreBridge.nativeSendRing(targetAddr, inviteJson, 5)
                                }
                            }
                            onStatus(res)
                        }
                    },
                ) {
                    Text("Find Device")
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { UnifyAlarm.startLocalRing(context, true) }) {
                    Text("Test Local Alarm")
                }
                OutlinedButton(onClick = { UnifyAlarm.stopLocalRing(context) }) {
                    Text("Stop Alarm")
                }
                OutlinedButton(onClick = { UnifyHotspot.openTetheringSettings(context) }) {
                    Text("Hotspot (M21)")
                }
            }
        }
    }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("M15 Media Controls (Local Device)", style = MaterialTheme.typography.titleMedium)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { UnifyMediaControl.previous(context) }) { Text("Prev") }
                Button(onClick = { UnifyMediaControl.playPause(context) }) { Text("Play / Pause") }
                OutlinedButton(onClick = { UnifyMediaControl.next(context) }) { Text("Next") }
            }
            Text("Remote media controls for selected device", style = MaterialTheme.typography.bodySmall)
            Text("Playback commands on Android require media-session access; volume controls use music volume.", style = MaterialTheme.typography.bodySmall)
            listOf(listOf("prev" to "Prev", "play_pause" to "Play / Pause", "next" to "Next"), listOf("vol_down" to "Vol −", "mute" to "Mute", "vol_up" to "Vol +")).forEach { row ->
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    row.forEach { (command, label) ->
                        OutlinedButton(enabled = activePeerId != null, onClick = {
                            val id = activePeerId ?: return@OutlinedButton
                            scope.launch { onStatus(withContext(Dispatchers.IO) { UnifyCoreBridge.nativeSendMediaToPeer(id, command) }) }
                        }) { Text(label) }
                    }
                }
            }
            Text("Legacy controller diagnostics", style = MaterialTheme.typography.bodySmall)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                OutlinedButton(
                    enabled = inviteJson.isNotBlank(),
                    onClick = {
                        scope.launch {
                            onStatus(withContext(Dispatchers.IO) {
                                UnifyCoreBridge.nativeSendInputCommand(targetAddr, inviteJson, "left_click", 0, 0)
                            })
                        }
                    },
                ) { Text("L-Click") }
                OutlinedButton(
                    enabled = inviteJson.isNotBlank(),
                    onClick = {
                        scope.launch {
                            onStatus(withContext(Dispatchers.IO) {
                                UnifyCoreBridge.nativeSendInputCommand(targetAddr, inviteJson, "right_click", 0, 0)
                            })
                        }
                    },
                ) { Text("R-Click") }
                OutlinedButton(
                    enabled = inviteJson.isNotBlank(),
                    onClick = {
                        scope.launch {
                            onStatus(withContext(Dispatchers.IO) {
                                UnifyCoreBridge.nativeSendInputCommand(targetAddr, inviteJson, "prev_slide", 0, 0)
                            })
                        }
                    },
                ) { Text("← Slide") }
                OutlinedButton(
                    enabled = inviteJson.isNotBlank(),
                    onClick = {
                        scope.launch {
                            onStatus(withContext(Dispatchers.IO) {
                                UnifyCoreBridge.nativeSendInputCommand(targetAddr, inviteJson, "next_slide", 0, 0)
                            })
                        }
                    },
                ) { Text("Slide →") }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                OutlinedButton(
                    enabled = inviteJson.isNotBlank(),
                    onClick = {
                        scope.launch {
                            onStatus(withContext(Dispatchers.IO) {
                                UnifyCoreBridge.nativeSendInputCommand(targetAddr, inviteJson, "move", -24, 0)
                            })
                        }
                    },
                ) { Text("←") }
                OutlinedButton(
                    enabled = inviteJson.isNotBlank(),
                    onClick = {
                        scope.launch {
                            onStatus(withContext(Dispatchers.IO) {
                                UnifyCoreBridge.nativeSendInputCommand(targetAddr, inviteJson, "move", 0, -24)
                            })
                        }
                    },
                ) { Text("↑") }
                OutlinedButton(
                    enabled = inviteJson.isNotBlank(),
                    onClick = {
                        scope.launch {
                            onStatus(withContext(Dispatchers.IO) {
                                UnifyCoreBridge.nativeSendInputCommand(targetAddr, inviteJson, "move", 0, 24)
                            })
                        }
                    },
                ) { Text("↓") }
                OutlinedButton(
                    enabled = inviteJson.isNotBlank(),
                    onClick = {
                        scope.launch {
                            onStatus(withContext(Dispatchers.IO) {
                                UnifyCoreBridge.nativeSendInputCommand(targetAddr, inviteJson, "move", 24, 0)
                            })
                        }
                    },
                ) { Text("→") }
            }
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(120.dp)
                    .background(Color(0xFF171A21))
                    .pointerInput(targetAddr, inviteJson) {
                        detectTapGestures {
                            if (inviteJson.isNotBlank()) {
                                scope.launch(Dispatchers.IO) {
                                    UnifyCoreBridge.nativeSendInputCommand(targetAddr, inviteJson, "left_click", 0, 0)
                                }
                            }
                        }
                    }
                    .pointerInput(targetAddr, inviteJson) {
                        var accumX = 0f
                        var accumY = 0f
                        detectDragGestures(
                            onDragEnd = {
                                val dx = accumX.toInt().coerceIn(-120, 120)
                                val dy = accumY.toInt().coerceIn(-120, 120)
                                accumX = 0f
                                accumY = 0f
                                if (inviteJson.isNotBlank() && (dx != 0 || dy != 0)) {
                                    scope.launch(Dispatchers.IO) {
                                        UnifyCoreBridge.nativeSendInputCommand(targetAddr, inviteJson, "move", dx, dy)
                                    }
                                }
                            },
                        ) { _, dragAmount ->
                            accumX += dragAmount.x * 1.5f
                            accumY += dragAmount.y * 1.5f
                        }
                    },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    "Drag to move PC cursor · Tap to left-click",
                    color = Color(0xFF8B94A6),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }

    var phoneDraft by remember { mutableStateOf("") }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Call or message on this phone", style = MaterialTheme.typography.titleMedium)
            OutlinedTextField(
                value = phoneDraft,
                onValueChange = { phoneDraft = it },
                label = { Text("Phone number") },
                modifier = Modifier.fillMaxWidth(),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(
                    enabled = phoneDraft.isNotBlank(),
                    onClick = { runCatching { UnifyComms.openNativeDialer(context, phoneDraft) }.onFailure { onStatus("Dialer unavailable") } },
                ) { Text("Dial") }
                OutlinedButton(
                    enabled = phoneDraft.isNotBlank(),
                    onClick = { runCatching { UnifyComms.openSmsComposer(context, phoneDraft, "") }.onFailure { onStatus("Message composer unavailable") } },
                ) { Text("Compose SMS") }
            }
        }
    }

    val scanPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isEmpty()) return@rememberLauncherForActivityResult
        onStatus("Generating local multi-page PDF (${uris.size} page(s))...")
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                try {
                    val pdf = UnifyScanner.exportImagesToPdf(context, uris)
                    if (inviteJson.isNotBlank()) {
                        try {
                            UnifyCoreBridge.nativeSendFile(targetAddr, inviteJson, pdf.absolutePath, pdf.name)
                        } finally {
                            pdf.delete()
                        }
                    } else {
                        "ok:pdf_created (${pdf.length()} bytes) -> ${pdf.name}"
                    }
                } catch (e: Exception) {
                    "error:${e.message}"
                }
            }
            onStatus(res)
        }
    }
    val camScanLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.TakePicturePreview(),
    ) { bitmap ->
        if (bitmap == null) return@rememberLauncherForActivityResult
        onStatus("Exporting captured camera scan to PDF...")
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                try {
                    val pdf = UnifyScanner.exportBitmapToPdf(context, bitmap)
                    if (inviteJson.isNotBlank()) {
                        try {
                            UnifyCoreBridge.nativeSendFile(targetAddr, inviteJson, pdf.absolutePath, pdf.name)
                        } finally {
                            pdf.delete()
                        }
                    } else {
                        "ok:cam_pdf_created (${pdf.length()} bytes) -> ${pdf.name}"
                    }
                } catch (e: Exception) {
                    "error:${e.message}"
                }
            }
            onStatus(res)
        }
    }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("M19 Document Scanner (Local PDF)", style = MaterialTheme.typography.titleMedium)
            Text("Capture with camera or combine selected images into a PDF locally using Android PdfDocument.")
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = { scanPicker.launch(arrayOf("image/*")) }) {
                    Text("Pick Images → PDF")
                }
                OutlinedButton(onClick = { camScanLauncher.launch(null) }) {
                    Text("Camera → PDF")
                }
            }
        }
    }

    val micCapture = remember { UnifyMicCapture() }
    var micActive by remember { mutableStateOf(false) }
    var micStatus by remember { mutableStateOf("Microphone idle (requires explicit consent).") }
    DisposableEffect(Unit) {
        onDispose { micCapture.stop() }
    }
    val micPermLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) {
            val ok = micCapture.start()
            micActive = ok
            micStatus = if (ok) "LIVE: AudioRecord active (48 kHz mono PCM)" else "Failed to initialize AudioRecord."
        } else {
            micStatus = "RECORD_AUDIO denied."
        }
    }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("M11 Wireless Mic (AudioRecord)", style = MaterialTheme.typography.titleMedium)
            Text(micStatus, style = MaterialTheme.typography.bodySmall)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    enabled = !micActive,
                    onClick = {
                        if (ContextCompat.checkSelfPermission(
                                context,
                                Manifest.permission.RECORD_AUDIO,
                            ) == PackageManager.PERMISSION_GRANTED
                        ) {
                            val ok = micCapture.start()
                            micActive = ok
                            micStatus = if (ok) "LIVE: AudioRecord active (48 kHz mono PCM)" else "Failed to initialize AudioRecord."
                        } else {
                            micPermLauncher.launch(Manifest.permission.RECORD_AUDIO)
                        }
                    },
                ) { Text("Start Mic Test") }
                OutlinedButton(
                    enabled = micActive,
                    onClick = {
                        micCapture.stop()
                        micActive = false
                        micStatus = "Microphone stopped."
                    },
                ) { Text("Stop") }
            }
        }
    }

    val stylusRuntimeJson by UnifyPeerService.runtimeStateJson.collectAsState()
    val stylusPeers = remember(stylusRuntimeJson) {
        val arr = runCatching { JSONObject(stylusRuntimeJson).optJSONArray("trusted_peers") }.getOrNull() ?: JSONArray()
        (0 until arr.length()).mapNotNull { arr.optJSONObject(it) }
            .filter { it.optBoolean("online") && it.optString("device_type") in setOf("desktop", "laptop", "windows") }
    }
    val stylusScope = rememberCoroutineScope()
    var stylusSendEnabled by remember { mutableStateOf(false) }
    var stylusReadout by remember { mutableStateOf("Draw below to read hardware pressure, tilt, and eraser axes.") }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Stylus Bridge (Windows Ink)", style = MaterialTheme.typography.titleMedium)
            Text(stylusReadout, style = MaterialTheme.typography.bodySmall)
            val targetPc = stylusPeers.firstOrNull()
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Switch(
                    checked = stylusSendEnabled && targetPc != null,
                    enabled = targetPc != null,
                    onCheckedChange = { stylusSendEnabled = it },
                )
                Text(
                    if (targetPc != null) "Stream to ${targetPc.optString("name")}" else "No online PC paired",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            UnifyStylusPad(
                onSample = { pt ->
                    stylusReadout = "x=${"%.2f".format(pt.normX)} y=${"%.2f".format(pt.normY)} p=${"%.2f".format(pt.pressure)} tilt=${"%.2f".format(pt.tiltRad)} eraser=${pt.isEraser}"
                    if (stylusSendEnabled && targetPc != null) {
                        val pid = targetPc.optString("peer_id")
                        val tiltDeg = Math.toDegrees(pt.tiltRad.toDouble()).toInt().coerceIn(-90, 90)
                        val json = JSONObject()
                            .put("x", pt.normX.toDouble())
                            .put("y", pt.normY.toDouble())
                            .put("pressure", pt.pressure.toDouble())
                            .put("tilt_x", tiltDeg)
                            .put("tilt_y", 0)
                            .put("hover", false)
                            .put("eraser", pt.isEraser)
                            .put("contact", true)
                            .put("display_index", 0)
                            .toString()
                        stylusScope.launch(Dispatchers.IO) {
                            UnifyCoreBridge.nativeSendPeerInput(pid, "stylus:$json", 0, 0)
                        }
                    }
                },
            )
        }
    }
}

@Composable
private fun PermissionsTab() {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("unify_prefs", Context.MODE_PRIVATE) }
    var m05Enabled by remember { mutableStateOf(prefs.getBoolean("m05_forward_enabled", false)) }
    var previews by remember { mutableStateOf(prefs.getBoolean("m05_preview_enabled", false)) }
    var notificationTarget by remember { mutableStateOf(prefs.getString("m05_target_peer", "").orEmpty()) }
    var allowedApps by remember { mutableStateOf(prefs.getStringSet("m05_allowed_apps", emptySet()).orEmpty()) }
    val observedApps by UnifyNotificationListener.observedApps.collectAsState()
    val forwardingStatus by UnifyNotificationListener.lastForwardStatus.collectAsState()
    val runtimeJson by UnifyPeerService.runtimeStateJson.collectAsState()
    val snapshot = remember(runtimeJson) { runCatching { JSONObject(runtimeJson) }.getOrDefault(JSONObject()) }
    val devices = snapshot.optJSONArray("trusted_peers") ?: JSONArray()
    val incoming = snapshot.optJSONArray("forwarded_notifications") ?: JSONArray()


    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Explicit Permission Gates", style = MaterialTheme.typography.titleMedium)
            Text("• Files: SAF picker only (no all-files access)")
            Text("• Clipboard: Foreground/explicit paste only")
            Text("• Notifications (M05 NLS): Disabled until opted in; OTP/secret notifications filtered")
            Text("• Camera / Mic: Fresh session consent required")
            Text("• SMS / Call Log: Not requested (policy-gated)")
            Text("• Root / ADB: Never required")
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Forward Allowed Notifications (M05)")
                Switch(
                    checked = m05Enabled,
                    onCheckedChange = {
                        m05Enabled = it
                        prefs.edit().putBoolean("m05_forward_enabled", it).apply()
                    },
                )
            }
            Text("Notification recipient", style = MaterialTheme.typography.titleSmall)
            if (devices.length() == 0) Text("Pair a device first.")
            for (index in 0 until devices.length()) {
                val peer = devices.optJSONObject(index) ?: continue
                val id = peer.optString("peer_id")
                OutlinedButton(onClick = { notificationTarget = id; prefs.edit().putString("m05_target_peer", id).apply() }) {
                    Text((if (notificationTarget == id) "Selected: " else "") + peer.optString("name"))
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Switch(checked = previews, onCheckedChange = { previews = it; prefs.edit().putBoolean("m05_preview_enabled", it).apply() })
                Text("Include public notification previews")
            }
            Text("Allowed apps", style = MaterialTheme.typography.titleSmall)
            if (observedApps.isEmpty()) Text("App names appear here when eligible notifications arrive after notification access is enabled.")
            (allowedApps.associateWith { it } + observedApps).toSortedMap().forEach { (id, label) ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Switch(checked = id in allowedApps, onCheckedChange = { enabled ->
                        allowedApps = if (enabled) allowedApps + id else allowedApps - id
                        prefs.edit().putStringSet("m05_allowed_apps", allowedApps).apply()
                    })
                    Text(label)
                }
            }
            forwardingStatus?.let { Text(it) }
            Text("Received notifications", style = MaterialTheme.typography.titleMedium)
            if (incoming.length() == 0) Text("No forwarded notifications")
            for (index in 0 until incoming.length()) {
                val entry = incoming.optJSONObject(index) ?: continue
                Text(entry.optString("app_label") + " · " + entry.optString("from_name"))
                Text(entry.optString("title"))
                if (entry.optString("preview").isNotBlank()) Text(entry.optString("preview"))
            }
            OutlinedButton(
                onClick = {
                    context.startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
                },
            ) {
                Text("Open Notification Access Settings (M05)")
            }
        }
    }
}

private fun resolveDisplayName(context: Context, uri: Uri): String {
    context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
        ?.use { cursor ->
            if (cursor.moveToFirst()) {
                val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (idx >= 0) return cursor.getString(idx) ?: "shared_file.bin"
            }
        }
    return "shared_file.bin"
}
