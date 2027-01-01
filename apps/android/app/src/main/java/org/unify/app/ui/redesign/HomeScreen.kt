package org.unify.app.ui.redesign

import android.content.Context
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import org.unify.app.ui.theme.UnifyThemeTokens

private data class HomeShortcut(
    val icon: UnifyIcon,
    val label: String,
    val subtitle: String,
    val key: String,
)

private val ALL_HOME_SHORTCUTS = listOf(
    HomeShortcut(UnifyIcon.Handoff, "Send Files", "Share files", "files"),
    HomeShortcut(UnifyIcon.Camera, "Webcam", "Phone webcam", "camera"),
    HomeShortcut(UnifyIcon.Clipboard, "Clipboard", "Shared text", "clipboard"),
    HomeShortcut(UnifyIcon.Scanner, "Scan Doc", "Photos to PDF", "scanner"),
    HomeShortcut(UnifyIcon.Display, "Display", "Second screen", "display"),
    HomeShortcut(UnifyIcon.Mirror, "Mirror", "Mirror screen", "mirror"),
    HomeShortcut(UnifyIcon.Mic, "Microphone", "Wireless mic", "mic"),
    HomeShortcut(UnifyIcon.Control, "Remote", "Touchpad & keys", "control"),
    HomeShortcut(UnifyIcon.Gallery, "Gallery", "Photos & backup", "gallery"),
    HomeShortcut(UnifyIcon.Audio, "PC Audio", "Listen to PC", "audio"),
    HomeShortcut(UnifyIcon.Stylus, "Stylus", "Drawing tablet", "stylus"),
    HomeShortcut(UnifyIcon.Find, "Find Device", "Ring a device", "find"),
)

private val DEFAULT_HOME_KEYS = listOf("files", "camera", "clipboard", "scanner")

/** Calm, spacious HOME screen: large device hero card + 2×2 quick actions + single-row backup card. */
@Composable
fun RedesignedHomeScreen(
    trustedPeers: List<JSONObject>,
    activeSessions: List<JSONObject>,
    requestCount: Int,
    backupLabel: String,
    backupSubtitle: String,
    backupActive: Boolean = false,
    onQrClick: () -> Unit,
    onRequestsClick: () -> Unit,
    onAddDevice: () -> Unit,
    onOpenDevice: (String) -> Unit,
    onQuickAction: (String, String?) -> Unit,
    onStopSession: (String) -> Unit,
    onManageBackup: () -> Unit,
    missingPermissionsCount: Int = 0,
    onOpenPermissions: () -> Unit = {},
) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("unify_prefs", Context.MODE_PRIVATE) }
    var pinnedKeys by remember {
        val saved = prefs.getString("home_quick_actions_v2", null)
            ?.split(',')
            ?.map { it.trim() }
            ?.filter { key -> ALL_HOME_SHORTCUTS.any { it.key == key } }
            .orEmpty()
        mutableStateOf(if (saved.isNotEmpty()) saved else DEFAULT_HOME_KEYS)
    }
    var permNudgeDismissed by remember {
        mutableStateOf(prefs.getBoolean("home_perm_nudge_dismissed", false))
    }
    var showCustomize by remember { mutableStateOf(false) }

    val sem = UnifyThemeTokens.colors
    val onlineCount = trustedPeers.count { it.optBoolean("online") }
    val statusColor = if (onlineCount > 0) sem.statusOk else sem.textMuted

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background),
    ) {
        UnifyTopBar(requestCount, onQrClick, onRequestsClick)
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp),
        ) {
            // Calm headline + live status
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    "My ecosystem",
                    style = MaterialTheme.typography.headlineLarge,
                    color = MaterialTheme.colorScheme.onBackground,
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(
                        Modifier
                            .size(7.dp)
                            .clip(CircleShape)
                            .background(statusColor),
                    )
                    Spacer(Modifier.width(7.dp))
                    Text(
                        when (onlineCount) {
                            0 -> "No devices online"
                            1 -> "1 device online"
                            else -> "$onlineCount devices online"
                        },
                        style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp),
                        color = statusColor,
                    )
                    Spacer(Modifier.weight(1f))
                    Text(
                        "Local Wi-Fi",
                        style = MaterialTheme.typography.labelMedium.copy(fontSize = 12.5.sp),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            // Active sessions strip
            if (activeSessions.isNotEmpty()) {
                Spacer(Modifier.height(20.dp))
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    activeSessions.forEach { session ->
                        val id = session.optString("session_id")
                        val kind = session.optString("kind")
                        val isActive = session.optString("state") == "active"
                        val title = when (kind) {
                            "windows_display" -> "Extended display active"
                            "android_mirror" -> "Screen mirror active"
                            "wireless_mic" -> "Microphone live"
                            "windows_audio" -> "PC audio playing"
                            "android_camera" -> "Webcam live"
                            else -> "Session active"
                        }
                        UnifyStatusBanner(
                            icon = mediaSessionIcon(kind),
                            title = title,
                            subtitle = if (isActive) "Live on local network" else "Waiting for approval",
                            tone = if (isActive) UnifyBannerTone.Ok else UnifyBannerTone.Info,
                            actionLabel = "Stop",
                            onAction = { onStopSession(id) },
                        )
                    }
                }
            }

            // Device Hero Card
            Spacer(Modifier.height(24.dp))
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                val hasSinglePc = trustedPeers.size == 1 &&
                    trustedPeers[0].optString("device_type").lowercase() in setOf("desktop", "laptop", "windows")
                UnifySectionHeader(
                    title = when {
                        trustedPeers.size > 1 -> "Your devices"
                        hasSinglePc -> "Your PC"
                        trustedPeers.size == 1 -> "Your device"
                        else -> "Your PC"
                    },
                    actionLabel = "+ Add",
                    onAction = onAddDevice,
                )
                if (trustedPeers.isEmpty()) {
                    UnifySurfaceCard {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(
                                modifier = Modifier
                                    .size(48.dp)
                                    .clip(RoundedCornerShape(14.dp))
                                    .background(MaterialTheme.colorScheme.primaryContainer),
                                contentAlignment = Alignment.Center,
                            ) {
                                UnifyGlyph(UnifyIcon.Desktop, MaterialTheme.colorScheme.primary, 24.dp)
                            }
                            Spacer(Modifier.width(14.dp))
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                Text(
                                    "No PC paired yet",
                                    style = MaterialTheme.typography.titleMedium.copy(fontSize = 17.sp),
                                    color = MaterialTheme.colorScheme.onSurface,
                                )
                                Text(
                                    "Connect once over Wi-Fi to start.",
                                    style = MaterialTheme.typography.bodyMedium.copy(fontSize = 13.5.sp),
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                        Spacer(Modifier.height(18.dp))
                        Button(
                            onClick = onAddDevice,
                            shape = RoundedCornerShape(999.dp),
                            modifier = Modifier.widthIn(min = 200.dp, max = 320.dp).fillMaxWidth().height(48.dp),
                        ) {
                            UnifyGlyph(UnifyIcon.Qr, androidx.compose.ui.graphics.Color.White, 17.dp)
                            Spacer(Modifier.width(8.dp))
                            Text("Pair a PC", style = MaterialTheme.typography.titleMedium.copy(fontSize = 15.sp))
                        }
                    }
                } else {
                    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        trustedPeers.forEach { peer ->
                            val peerId = peer.optString("peer_id")
                            val name = peer.optString("name", "Device")
                            val type = peer.optString("device_type", "phone")
                            val online = peer.optBoolean("online")
                            val health = peer.optJSONObject("health")
                            val meta = buildString {
                                if (health != null && !health.isNull("battery_percent")) {
                                    val pct = health.optInt("battery_percent")
                                    append(if (health.optBoolean("charging")) "$pct% charging" else "$pct%")
                                } else if (online && type.lowercase() in setOf("desktop", "windows")) {
                                    append("Plugged in")
                                } else if (!online) {
                                    append("Open Unify on PC")
                                }
                                if (peer.has("rtt_ms") && !peer.isNull("rtt_ms")) {
                                    if (isNotEmpty()) append(" · ")
                                    append("${peer.optInt("rtt_ms")} ms")
                                }
                            }
                            val isPc = type.lowercase() in setOf("desktop", "laptop", "windows")
                            val heroPills = if (isPc && online) {
                                listOf(
                                    Triple(UnifyIcon.Display, "Extend Display") { onQuickAction("display", peerId) },
                                    Triple(UnifyIcon.Control, "Remote Control") { onQuickAction("control", peerId) },
                                )
                            } else {
                                emptyList()
                            }
                            UnifyDeviceCard(
                                name = name,
                                deviceType = type,
                                online = online,
                                meta = meta,
                                heroPills = heroPills,
                                actions = emptyList(),
                                onOpen = { onOpenDevice(peerId) },
                            )
                        }
                    }
                }
            }

            // Clean 4-card Quick Actions 2×2 grid
            Spacer(Modifier.height(24.dp))
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                UnifySectionHeader("Quick actions", "Edit") { showCustomize = true }
                val tiles = pinnedKeys
                    .mapNotNull { key -> ALL_HOME_SHORTCUTS.firstOrNull { it.key == key } }
                    .ifEmpty { DEFAULT_HOME_KEYS.mapNotNull { key -> ALL_HOME_SHORTCUTS.firstOrNull { it.key == key } } }
                val defaultOnlinePeer = trustedPeers.firstOrNull { it.optBoolean("online") }?.optString("peer_id")
                Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    tiles.chunked(2).forEach { row ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(14.dp),
                        ) {
                            row.forEach { item ->
                                UnifyActionTile(
                                    icon = item.icon,
                                    label = item.label,
                                    subtitle = item.subtitle,
                                    tintAccent = false,
                                    modifier = Modifier.weight(1f),
                                    onClick = { onQuickAction(item.key, defaultOnlinePeer) },
                                )
                            }
                            if (row.size == 1) Spacer(Modifier.weight(1f))
                        }
                    }
                }
            }

            // Clean single-row Gallery Backup status card
            Spacer(Modifier.height(24.dp))
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(MaterialTheme.colorScheme.surface)
                    .border(0.5.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(20.dp))
                    .clickable(onClick = onManageBackup)
                    .padding(horizontal = 18.dp, vertical = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(40.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(if (backupActive) sem.statusOkBg else sem.elevated),
                    contentAlignment = Alignment.Center,
                ) {
                    UnifyGlyph(
                        UnifyIcon.Gallery,
                        if (backupActive) sem.statusOk else MaterialTheme.colorScheme.onSurfaceVariant,
                        19.dp,
                    )
                }
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        backupLabel,
                        style = MaterialTheme.typography.titleMedium.copy(fontSize = 15.sp),
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        backupSubtitle,
                        style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Spacer(Modifier.width(8.dp))
                UnifyGlyph(UnifyIcon.ChevronRight, MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f), 17.dp)
            }

            // Compact dismissible permission nudge ONLY if needed
            if (missingPermissionsCount > 0 && !permNudgeDismissed) {
                Spacer(Modifier.height(16.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(16.dp))
                        .background(sem.statusWarnBg)
                        .border(0.5.dp, sem.statusWarnBorder, RoundedCornerShape(16.dp))
                        .clickable(onClick = onOpenPermissions)
                        .padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    UnifyGlyph(UnifyIcon.ShieldCheck, sem.statusWarn, 18.dp)
                    Spacer(Modifier.width(12.dp))
                    Text(
                        "$missingPermissionsCount permission${if (missingPermissionsCount == 1) "" else "s"} left to enable",
                        style = MaterialTheme.typography.bodyMedium.copy(fontSize = 13.5.sp, fontWeight = FontWeight.Medium),
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        "Set up",
                        style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp, fontWeight = FontWeight.SemiBold),
                        color = sem.statusWarn,
                        modifier = Modifier.padding(horizontal = 6.dp),
                    )
                    Box(
                        modifier = Modifier
                            .size(30.dp)
                            .clip(CircleShape)
                            .clickable {
                                permNudgeDismissed = true
                                prefs.edit().putBoolean("home_perm_nudge_dismissed", true).apply()
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        UnifyGlyph(UnifyIcon.Close, MaterialTheme.colorScheme.onSurfaceVariant, 13.dp)
                    }
                }
            }

            Spacer(Modifier.height(28.dp))
        }
    }

    if (showCustomize) {
        var draft by remember { mutableStateOf(pinnedKeys.toSet()) }
        AlertDialog(
            onDismissRequest = { showCustomize = false },
            title = { Text("Quick actions") },
            text = {
                Column(
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    Text(
                        "Choose up to 4 shortcuts for Home.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(8.dp))
                    ALL_HOME_SHORTCUTS.forEach { item ->
                        val checked = item.key in draft
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .clickable {
                                    draft = when {
                                        checked && draft.size > 1 -> draft - item.key
                                        !checked && draft.size < 4 -> draft + item.key
                                        else -> draft
                                    }
                                }
                                .padding(vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(
                                checked = checked,
                                onCheckedChange = {
                                    draft = when {
                                        checked && draft.size > 1 -> draft - item.key
                                        !checked && draft.size < 4 -> draft + item.key
                                        else -> draft
                                    }
                                },
                            )
                            Spacer(Modifier.width(8.dp))
                            UnifyGlyph(item.icon, MaterialTheme.colorScheme.onSurfaceVariant, 18.dp)
                            Spacer(Modifier.width(12.dp))
                            Text(item.label, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                }
            },
            confirmButton = {
                Button(onClick = {
                    val ordered = ALL_HOME_SHORTCUTS.map { it.key }.filter { it in draft }
                    pinnedKeys = ordered
                    prefs.edit().putString("home_quick_actions_v2", ordered.joinToString(",")).apply()
                    showCustomize = false
                }) { Text("Save") }
            },
            dismissButton = {
                OutlinedButton(onClick = {
                    showCustomize = false
                    onQuickAction("tools", null)
                }) { Text("All tools") }
            },
        )
    }
}
