package org.unify.app.ui.redesign

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONObject

/** Human-readable global Activity & incoming requests center. */
@Composable
fun RedesignedActivityScreen(
    pendingPairings: List<JSONObject>,
    pendingHandoffs: List<JSONObject>,
    forwardedNotifications: List<JSONObject>,
    transfers: List<JSONObject>,
    mediaSessions: List<JSONObject>,
    requestCount: Int,
    onQrClick: () -> Unit,
    onRequestsClick: () -> Unit,
    onAcceptPairing: (String) -> Unit,
    onRejectPairing: (String) -> Unit,
    onResolveHandoff: (String, Boolean) -> Unit,
    onOpenDisplay: (JSONObject) -> Unit,
    onStopMedia: (String) -> Unit,
) {
    val empty = pendingPairings.isEmpty() && pendingHandoffs.isEmpty() &&
        forwardedNotifications.isEmpty() && transfers.isEmpty() && mediaSessions.isEmpty()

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
            Text("Activity", style = MaterialTheme.typography.headlineLarge)
            Text("Requests, transfers, and recent continuity events.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)

            if (pendingPairings.isNotEmpty()) {
                UnifySectionHeader("Pairing requests")
                pendingPairings.forEach { p ->
                    val id = p.optString("request_id")
                    UnifySurfaceCard {
                        Text("${p.optString("remote_name", "Device")} wants to pair", style = MaterialTheme.typography.titleMedium)
                        Text("Verification code: ${p.optString("sas_code")}", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.primary)
                        Spacer(Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button({ onAcceptPairing(id) }) { Text("Confirm") }
                            OutlinedButton({ onRejectPairing(id) }) { Text("Decline") }
                        }
                    }
                }
            }

            if (mediaSessions.isNotEmpty()) {
                UnifySectionHeader("Active sessions")
                mediaSessions.forEach { s ->
                    val id = s.optString("session_id")
                    val kind = s.optString("kind")
                    UnifyStatusBanner(
                        icon = if (kind == "windows_display") UnifyIcon.Display else UnifyIcon.Mirror,
                        title = when (kind) {
                            "windows_display" -> "Extended display"
                            "android_mirror" -> "Screen sharing"
                            "wireless_mic" -> "Microphone"
                            "windows_audio" -> "PC audio"
                            else -> "Media session"
                        },
                        subtitle = s.optString("state").replaceFirstChar { it.uppercase() },
                        positive = s.optString("state") == "active",
                        actionLabel = if (kind == "windows_display" && s.optString("direction") == "viewer") "Open" else "Stop",
                        onAction = {
                            if (kind == "windows_display" && s.optString("direction") == "viewer") onOpenDisplay(s)
                            else onStopMedia(id)
                        },
                    )
                }
            }

            if (pendingHandoffs.isNotEmpty()) {
                UnifySectionHeader("Incoming links")
                pendingHandoffs.forEach { h ->
                    val id = h.optString("activity_id")
                    UnifySurfaceCard {
                        Text("Link from ${h.optString("from_name", "Device")}", style = MaterialTheme.typography.titleMedium)
                        Text(h.optString("url"), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        Spacer(Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button({ onResolveHandoff(id, true) }) { Text("Open") }
                            OutlinedButton({ onResolveHandoff(id, false) }) { Text("Decline") }
                        }
                    }
                }
            }

            if (transfers.isNotEmpty()) {
                UnifySectionHeader("Transfers")
                transfers.take(20).forEach { t ->
                    UnifyStatusBanner(
                        icon = UnifyIcon.Files,
                        title = t.optString("file_name", "File"),
                        subtitle = "${t.optString("direction").replaceFirstChar { it.uppercase() }} · ${t.optString("peer_name")} · ${t.optString("state")}",
                        positive = t.optString("state") == "completed",
                    )
                }
            }

            if (forwardedNotifications.isNotEmpty()) {
                UnifySectionHeader("Notifications")
                forwardedNotifications.take(20).forEach { n ->
                    UnifySurfaceCard {
                        Text(n.optString("app_label", "App"), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary)
                        Text(n.optString("title"), style = MaterialTheme.typography.titleMedium)
                        val preview = n.optString("preview")
                        if (preview.isNotBlank()) {
                            Text(preview, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }

            if (empty) {
                Spacer(Modifier.height(24.dp))
                UnifySurfaceCard {
                    Text("All caught up", style = MaterialTheme.typography.titleMedium)
                    Text(
                        "Pairing confirmations, file transfers, incoming links, and active sessions will appear here.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}
