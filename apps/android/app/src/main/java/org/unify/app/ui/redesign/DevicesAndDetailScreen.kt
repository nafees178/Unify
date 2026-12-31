package org.unify.app.ui.redesign

import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import org.unify.app.ui.theme.UnifyColors

/** Concept 02 / DEVICE DETAILS — dedicated page for every paired PC, phone, or tablet. */
@Composable
fun RedesignedDeviceDetailScreen(
    peer: JSONObject,
    onBack: () -> Unit,
    onAction: (String, String) -> Unit,
    onTogglePermission: (String, String, Boolean) -> Unit,
    onRevoke: (String) -> Unit,
) {
    val peerId = peer.optString("peer_id")
    val name = peer.optString("name", "Device")
    val type = peer.optString("device_type", "phone")
    val online = peer.optBoolean("online")
    val rtt = if (peer.has("rtt_ms") && !peer.isNull("rtt_ms")) "${peer.optInt("rtt_ms")} ms" else "—"
    val health = peer.optJSONObject("health")
    val power = when {
        health != null && !health.isNull("battery_percent") -> "${health.optInt("battery_percent")}%"
        type.lowercase() in setOf("desktop", "windows") -> "AC"
        else -> "—"
    }
    val allowedArr = peer.optJSONArray("allowed_native_actions")
    val allowed = (0 until (allowedArr?.length() ?: 0)).mapNotNull { allowedArr?.optString(it) }.toSet()

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background),
    ) {
        UnifyBackBar("Device", onBack)
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            // Hero icon
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    modifier = Modifier
                        .size(76.dp)
                        .clip(RoundedCornerShape(22.dp))
                        .background(MaterialTheme.colorScheme.primaryContainer)
                        .border(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.25f), RoundedCornerShape(22.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    UnifyGlyph(deviceTypeIcon(type), MaterialTheme.colorScheme.primary, 40.dp)
                }
                Spacer(Modifier.height(12.dp))
                Text(name, style = MaterialTheme.typography.headlineMedium, color = MaterialTheme.colorScheme.onBackground)
                Spacer(Modifier.height(4.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        Modifier
                            .size(7.dp)
                            .clip(CircleShape)
                            .background(if (online) UnifyColors.Connected else MaterialTheme.colorScheme.onSurfaceVariant),
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        if (online) "Connected · Trusted device" else "Offline · Trusted device",
                        style = MaterialTheme.typography.labelMedium,
                        color = if (online) UnifyColors.Connected else MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            // 3-column stats bar
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(14.dp))
                    .background(MaterialTheme.colorScheme.surface)
                    .border(1.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(14.dp))
                    .padding(vertical = 14.dp),
            ) {
                StatCell(rtt, "Latency", Modifier.weight(1f))
                Box(Modifier.width(1.dp).height(32.dp).background(MaterialTheme.colorScheme.outline))
                StatCell(power, "Power", Modifier.weight(1f))
                Box(Modifier.width(1.dp).height(32.dp).background(MaterialTheme.colorScheme.outline))
                StatCell("Wi-Fi", "Network", Modifier.weight(1f))
            }

            UnifySectionHeader("Share & sync")
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                UnifyActionTile(UnifyIcon.Files, "Send files", Modifier.weight(1f), online) { onAction("files", peerId) }
                UnifyActionTile(UnifyIcon.Gallery, "Browse gallery", Modifier.weight(1f), online) { onAction("gallery", peerId) }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                UnifyActionTile(UnifyIcon.Clipboard, "Clipboard", Modifier.weight(1f), online) { onAction("clipboard", peerId) }
                UnifyActionTile(UnifyIcon.Sync, "Folder sync", Modifier.weight(1f), online) { onAction("sync", peerId) }
            }

            UnifySectionHeader("Display & control")
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                UnifyActionTile(UnifyIcon.Control, "Remote control", Modifier.weight(1f), online) { onAction("control", peerId) }
                UnifyActionTile(UnifyIcon.Display, "Extend display", Modifier.weight(1f), online) { onAction("display", peerId) }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                UnifyActionTile(UnifyIcon.Mirror, "Mirror screen", Modifier.weight(1f), online) { onAction("mirror", peerId) }
                UnifyActionTile(UnifyIcon.Stylus, "Drawing tablet", Modifier.weight(1f), online) { onAction("stylus", peerId) }
            }

            UnifySectionHeader("Media & utilities")
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                UnifyActionTile(UnifyIcon.Audio, "Listen to PC", Modifier.weight(1f), online) { onAction("audio", peerId) }
                UnifyActionTile(UnifyIcon.Find, "Find device", Modifier.weight(1f), online) { onAction("find", peerId) }
            }

            UnifySectionHeader("Device permissions")
            Text(
                "Controls what $name is allowed to send or trigger on this Android device.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            UnifySettingsGroup {
                val items = listOf(
                    Triple("files", "Receive files", "Auto-accept verified incoming file transfers"),
                    Triple("clipboard", "Receive clipboard", "Allow text pasted from this device"),
                    Triple("input", "Remote input (Sensitive)", "Allow authorized input actions where OS permits"),
                    Triple("gallery", "Gallery sharing", "Allow browsing and downloading shared media"),
                    Triple("notifications", "Notifications", "Receive forwarded notifications from this device"),
                    Triple("media", "Media controls", "Allow remote play/pause and volume commands"),
                    Triple("handoff", "Link handoff", "Allow incoming URL open offers"),
                    Triple("health", "Device health", "Receive battery and storage status updates"),
                    Triple("health_share", "Share battery & storage", "Send this device's health to $name"),
                    Triple("contacts", "Contacts (Sensitive)", "Allow querying shared contacts"),
                    Triple("communications", "Calls & SMS offers (Sensitive)", "Allow dial or message handoff requests"),
                    Triple("ring", "Find Device ring", "Play alert sound when requested"),
                )
                items.forEachIndexed { idx, (key, title, desc) ->
                    UnifySettingsRow(
                        when (key) {
                            "files" -> UnifyIcon.Files
                            "clipboard" -> UnifyIcon.Clipboard
                            "input" -> UnifyIcon.Control
                            "gallery" -> UnifyIcon.Gallery
                            "notifications" -> UnifyIcon.Bell
                            "media" -> UnifyIcon.Audio
                            "handoff" -> UnifyIcon.Handoff
                            "health", "health_share" -> UnifyIcon.Activity
                            "contacts", "communications" -> UnifyIcon.Phone
                            else -> UnifyIcon.Find
                        },
                        title,
                        desc,
                        showDivider = idx < items.lastIndex,
                        trailingToggle = key in allowed,
                        onToggle = { onTogglePermission(peerId, key, it) },
                    )
                }
            }

            Spacer(Modifier.height(4.dp))
            OutlinedButton(
                onClick = { onRevoke(peerId) },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("Remove trusted device", color = UnifyColors.Danger)
            }
            Spacer(Modifier.height(20.dp))
        }
    }
}

@Composable
private fun StatCell(value: String, label: String, modifier: Modifier = Modifier) {
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(value, style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold, fontSize = 16.sp))
        Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Devices tab list: trusted devices, always-visible nearby discoveries with Refresh/Troubleshooter, and Add Device hub. */
@Composable
fun RedesignedDevicesListScreen(
    trustedPeers: List<JSONObject>,
    discoveredPeers: List<JSONObject>,
    requestCount: Int,
    pairingStatus: String? = null,
    pairingBusy: Boolean = false,
    onQrClick: () -> Unit,
    onRequestsClick: () -> Unit,
    onOpenDevice: (String) -> Unit,
    onPairNearby: (String, Int) -> Unit,
    onRefreshDiscovery: () -> Unit = {},
    onOpenTroubleshooter: () -> Unit = {},
) {
    val connectedPeers = trustedPeers.filter { it.optBoolean("online") }
    val offlinePeers = trustedPeers.filterNot { it.optBoolean("online") }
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
            Text("Devices", style = MaterialTheme.typography.headlineLarge)
            Text(
                "Manage paired devices and connect nearby ones.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )

            pairingStatus?.let { msg ->
                UnifyStatusBanner(
                    icon = if (msg.startsWith("Error") || msg.contains("failed", ignoreCase = true) || msg.contains("timed out", ignoreCase = true)) UnifyIcon.Bell else UnifyIcon.Sync,
                    title = if (pairingBusy) "Connecting…" else "Pairing status",
                    subtitle = msg,
                    positive = !msg.startsWith("Error") && !msg.contains("failed", ignoreCase = true) && !msg.contains("timed out", ignoreCase = true),
                )
            }

            if (connectedPeers.isNotEmpty()) {
                UnifySectionHeader("Connected (${connectedPeers.size})", "+ Add device", onQrClick)
                connectedPeers.forEach { peer ->
                    val peerId = peer.optString("peer_id")
                    UnifyDeviceCard(
                        name = peer.optString("name", "Device"),
                        deviceType = peer.optString("device_type", "phone"),
                        online = true,
                        meta = "Connected",
                        actions = emptyList(),
                        onOpen = { onOpenDevice(peerId) },
                    )
                }
            }

            UnifySectionHeader(
                if (connectedPeers.isNotEmpty()) "Offline trusted (${offlinePeers.size})" else "Trusted devices (${trustedPeers.size})",
                if (connectedPeers.isEmpty()) "+ Add device" else null,
                if (connectedPeers.isEmpty()) onQrClick else null,
            )
            if (trustedPeers.isEmpty()) {
                UnifySurfaceCard {
                    Text("No paired devices yet", style = MaterialTheme.typography.titleMedium)
                    Text(
                        "Tap + Add device to scan a QR code, show your QR, connect by address, or pair a nearby device below.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(8.dp))
                    Button(onClick = onQrClick, modifier = Modifier.fillMaxWidth()) {
                        Text("Add device")
                    }
                }
            } else {
                offlinePeers.forEach { peer ->
                    val peerId = peer.optString("peer_id")
                    UnifyDeviceCard(
                        name = peer.optString("name", "Device"),
                        deviceType = peer.optString("device_type", "phone"),
                        online = false,
                        meta = "Offline",
                        actions = emptyList(),
                        onOpen = { onOpenDevice(peerId) },
                    )
                }
            }

            UnifySectionHeader("Nearby devices (${discoveredPeers.size})", "Refresh", onRefreshDiscovery)
            if (discoveredPeers.isEmpty()) {
                UnifySurfaceCard {
                    Text("Looking for nearby devices…", style = MaterialTheme.typography.titleMedium)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        "Make sure Unify is open on both devices and they are on the same Wi-Fi (not a guest/isolated network).",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(10.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = onRefreshDiscovery) { Text("Retry discovery") }
                        OutlinedButton(onClick = onOpenTroubleshooter) { Text("Troubleshoot") }
                    }
                }
            } else {
                discoveredPeers.forEach { peer ->
                    val host = peer.optString("host")
                    val port = peer.optInt("port")
                    UnifySurfaceCard {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(
                                Modifier
                                    .size(42.dp)
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(MaterialTheme.colorScheme.primaryContainer),
                                contentAlignment = Alignment.Center,
                            ) {
                                UnifyGlyph(deviceTypeIcon(peer.optString("device_type", "phone")), MaterialTheme.colorScheme.primary, 22.dp)
                            }
                            Spacer(Modifier.width(12.dp))
                            Column(Modifier.weight(1f)) {
                                Text(peer.optString("display_name", "Nearby device"), style = MaterialTheme.typography.titleMedium)
                                Text("$host:$port · Ready to pair", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                            Button(enabled = !pairingBusy, onClick = { onPairNearby(host, port) }) {
                                Text(if (pairingBusy) "…" else "Pair")
                            }
                        }
                    }
                }
            }

            Spacer(Modifier.height(4.dp))
            OutlinedButton(onClick = onOpenTroubleshooter, modifier = Modifier.fillMaxWidth()) {
                Text("Connection details & troubleshooting")
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}
