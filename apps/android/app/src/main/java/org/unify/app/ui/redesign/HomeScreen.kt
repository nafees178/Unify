package org.unify.app.ui.redesign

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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import org.unify.app.ui.theme.UnifyColors

/** Concept 01 / HOME — device-centric ecosystem overview. */
@Composable
fun RedesignedHomeScreen(
    trustedPeers: List<JSONObject>,
    activeSessions: List<JSONObject>,
    requestCount: Int,
    backupLabel: String,
    backupSubtitle: String,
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
    val onlineCount = trustedPeers.count { it.optBoolean("online") }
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
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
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
                        .background(if (onlineCount > 0) UnifyColors.Connected else MaterialTheme.colorScheme.onSurfaceVariant),
                )
                Spacer(Modifier.width(6.dp))
                Text(
                    when (onlineCount) {
                        0 -> "No devices connected"
                        1 -> "1 device connected"
                        else -> "$onlineCount devices connected"
                    },
                    style = MaterialTheme.typography.labelMedium,
                    color = if (onlineCount > 0) UnifyColors.Connected else MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.weight(1f))
                Text(
                    "Local network",
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            // Dismissible setup banner when key OS permissions are missing
            if (missingPermissionsCount > 0) {
                UnifyStatusBanner(
                    icon = UnifyIcon.Lock,
                    title = "Finish permission setup",
                    subtitle = "$missingPermissionsCount recommended permission${if (missingPermissionsCount == 1) "" else "s"} not granted yet",
                    positive = false,
                    actionLabel = "Set up",
                    onAction = onOpenPermissions,
                )
            }

            // Active sessions strip
            activeSessions.forEach { session ->
                val id = session.optString("session_id")
                val kind = session.optString("kind")
                val title = when (kind) {
                    "windows_display" -> "Extended display active"
                    "android_mirror" -> "Screen sharing active"
                    "wireless_mic" -> "Microphone sharing active"
                    "windows_audio" -> "PC audio playing"
                    "android_camera" -> "Webcam streaming"
                    else -> "Session active"
                }
                UnifyStatusBanner(
                    icon = when (kind) {
                        "windows_display" -> UnifyIcon.Display
                        "android_mirror" -> UnifyIcon.Mirror
                        "wireless_mic" -> UnifyIcon.Mic
                        "windows_audio" -> UnifyIcon.Audio
                        else -> UnifyIcon.Camera
                    },
                    title = title,
                    subtitle = if (session.optString("state") == "pending") "Waiting for approval" else "Live · Tap Stop to end",
                    positive = session.optString("state") == "active",
                    actionLabel = "Stop",
                    onAction = { onStopSession(id) },
                )
            }

            UnifySectionHeader("Your devices", "+ Add device", onAddDevice)
            if (trustedPeers.isEmpty()) {
                UnifySurfaceCard {
                    Text("No paired devices yet", style = MaterialTheme.typography.titleMedium)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        "Tap + Add device or the QR icon above to pair your Windows PC, phone, or tablet.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            } else {
                trustedPeers.forEach { peer ->
                    val peerId = peer.optString("peer_id")
                    val name = peer.optString("name", "Device")
                    val type = peer.optString("device_type", "phone")
                    val online = peer.optBoolean("online")
                    val health = peer.optJSONObject("health")
                    val meta = buildString {
                        if (health != null && !health.isNull("battery_percent")) {
                            val pct = health.optInt("battery_percent")
                            val charging = health.optBoolean("charging")
                            append(if (charging) "$pct% · Charging" else "$pct% battery")
                        } else if (type.lowercase() in setOf("desktop", "windows")) {
                            append("Plugged in")
                        }
                        if (peer.has("rtt_ms") && !peer.isNull("rtt_ms")) {
                            if (isNotEmpty()) append(" · ")
                            append("${peer.optInt("rtt_ms")} ms")
                        }
                    }
                    val isPc = type.lowercase() in setOf("desktop", "laptop", "windows")
                    val actions = if (isPc) {
                        listOf(
                            Triple(UnifyIcon.Files, "Files") { onQuickAction("files", peerId) },
                            Triple(UnifyIcon.Control, "Control") { onQuickAction("control", peerId) },
                            Triple(UnifyIcon.Audio, "Audio") { onQuickAction("audio", peerId) },
                            Triple(UnifyIcon.Clipboard, "Clipboard") { onQuickAction("clipboard", peerId) },
                        )
                    } else {
                        listOf(
                            Triple(UnifyIcon.Gallery, "Gallery") { onQuickAction("gallery", peerId) },
                            Triple(UnifyIcon.Files, "Files") { onQuickAction("files", peerId) },
                            Triple(UnifyIcon.Clipboard, "Clipboard") { onQuickAction("clipboard", peerId) },
                            Triple(UnifyIcon.Find, "Find") { onQuickAction("find", peerId) },
                        )
                    }
                    UnifyDeviceCard(
                        name = name,
                        deviceType = type,
                        online = online,
                        meta = meta,
                        actions = actions,
                        onOpen = { onOpenDevice(peerId) },
                    )
                }
            }

            UnifySectionHeader("Quick actions", "Customize") { onQuickAction("tools", null) }
            val tiles = listOf(
                Triple(UnifyIcon.Handoff, "Send files", "files"),
                Triple(UnifyIcon.Mirror, "Mirror", "mirror"),
                Triple(UnifyIcon.Display, "Display", "display"),
                Triple(UnifyIcon.Camera, "Camera", "camera"),
                Triple(UnifyIcon.Mic, "Microphone", "mic"),
                Triple(UnifyIcon.Scanner, "Scan document", "scanner"),
            )
            tiles.chunked(3).forEach { row ->
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    row.forEach { (icon, label, key) ->
                        UnifyQuickTile(
                            icon = icon,
                            label = label,
                            modifier = Modifier.weight(1f),
                            onClick = { onQuickAction(key, trustedPeers.firstOrNull { it.optBoolean("online") }?.optString("peer_id")) },
                        )
                    }
                }
            }

            UnifySectionHeader("Gallery backup", "Manage", onManageBackup)
            val backupReady = backupLabel.startsWith("Ready", ignoreCase = true) || backupLabel.startsWith("Up to date", ignoreCase = true)
            UnifyStatusBanner(
                icon = if (backupReady) UnifyIcon.Check else UnifyIcon.Sync,
                title = backupLabel,
                subtitle = backupSubtitle,
                positive = backupReady,
                onAction = onManageBackup,
            )
            Spacer(Modifier.height(16.dp))
        }
    }
}
