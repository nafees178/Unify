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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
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
    confirmedPairingIds: Set<String> = emptySet(),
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

    var nowMs by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(pendingPairings.size) {
        while (pendingPairings.isNotEmpty()) {
            delay(1000)
            nowMs = System.currentTimeMillis()
        }
    }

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
                "Activity",
                style = MaterialTheme.typography.headlineLarge,
                color = MaterialTheme.colorScheme.onBackground,
            )
            Text(
                "Requests, transfers, and recent continuity events.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )

            if (pendingPairings.isNotEmpty()) {
                UnifySectionHeader("Pairing requests")
                pendingPairings.forEach { p ->
                    val id = p.optString("request_id")
                    val remoteName = p.optString("remote_name", "Device").ifBlank { "Device" }
                    val sasCode = p.optString("sas_code")
                    val isWaiting = id in confirmedPairingIds
                    val expiresSecs = when {
                        p.has("expires_at_ms") && !p.isNull("expires_at_ms") -> ((p.optLong("expires_at_ms") - nowMs) / 1000L).coerceAtLeast(0L)
                        p.has("expires_at") && !p.isNull("expires_at") -> (p.optLong("expires_at") - nowMs / 1000L).coerceAtLeast(0L)
                        else -> null
                    }
                    UnifySurfaceCard {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                "$remoteName wants to pair",
                                style = MaterialTheme.typography.titleMedium,
                                color = MaterialTheme.colorScheme.onSurface,
                                modifier = Modifier.weight(1f),
                            )
                            if (expiresSecs != null) {
                                UnifyBadgePill(
                                    text = if (expiresSecs > 0) "${expiresSecs}s left" else "Expiring",
                                    tone = if (expiresSecs > 15) UnifyBannerTone.Info else UnifyBannerTone.Warn,
                                )
                            }
                        }
                        Spacer(Modifier.height(4.dp))
                        Text(
                            if (isWaiting) "Waiting for $remoteName to confirm…" else "Make sure this 6-digit code matches what's shown on $remoteName.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Spacer(Modifier.height(10.dp))
                        UnifyVerificationCodeBox(sasCode)
                        Spacer(Modifier.height(10.dp))
                        if (isWaiting) {
                            UnifyStatusBanner(
                                icon = UnifyIcon.Sync,
                                title = "Confirmed on this device",
                                subtitle = "Waiting for $remoteName to confirm the matching code…",
                                tone = UnifyBannerTone.Info,
                            )
                        } else {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Button(
                                    onClick = { onAcceptPairing(id) },
                                    shape = RoundedCornerShape(999.dp),
                                    modifier = Modifier.weight(1f),
                                ) {
                                    Text("Codes match")
                                }
                                OutlinedButton(
                                    onClick = { onRejectPairing(id) },
                                    shape = RoundedCornerShape(999.dp),
                                ) {
                                    Text("Decline")
                                }
                            }
                        }
                    }
                }
            }

            if (mediaSessions.isNotEmpty()) {
                UnifySectionHeader("Active sessions")
                mediaSessions.forEach { s ->
                    val id = s.optString("session_id")
                    val kind = s.optString("kind")
                    val state = s.optString("state")
                    val isActive = state == "active"
                    UnifyStatusBanner(
                        icon = mediaSessionIcon(kind),
                        title = when (kind) {
                            "windows_display" -> "Extended display"
                            "android_mirror" -> "Screen sharing"
                            "wireless_mic" -> "Microphone sharing"
                            "windows_audio" -> "PC audio"
                            "android_camera" -> "Webcam streaming"
                            else -> "Active session"
                        },
                        subtitle = if (isActive) "Live" else state.replaceFirstChar { it.uppercase() },
                        tone = if (isActive) UnifyBannerTone.Ok else UnifyBannerTone.Info,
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
                        Text(
                            "Link from ${h.optString("from_name", "Device")}",
                            style = MaterialTheme.typography.titleMedium,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            h.optString("url"),
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Spacer(Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button({ onResolveHandoff(id, true) }, shape = RoundedCornerShape(999.dp)) { Text("Open") }
                            OutlinedButton({ onResolveHandoff(id, false) }, shape = RoundedCornerShape(999.dp)) { Text("Decline") }
                        }
                    }
                }
            }

            if (transfers.isNotEmpty()) {
                UnifySectionHeader("Transfers")
                transfers.take(20).forEach { t ->
                    val state = t.optString("state")
                    val rawError = t.optString("error").takeIf { it.isNotBlank() }
                    val isDone = state == "completed"
                    val isErr = state == "failed" || rawError != null
                    val subtitle = if (isErr && rawError != null) {
                        UnifyErrorCopy.shortMessage(rawError)
                    } else {
                        "${t.optString("direction").replaceFirstChar { it.uppercase() }} · ${t.optString("peer_name")} · ${state.replaceFirstChar { it.uppercase() }}"
                    }
                    UnifyStatusBanner(
                        icon = if (isErr) UnifyIcon.Warning else UnifyIcon.Files,
                        title = t.optString("file_name", "File"),
                        subtitle = subtitle,
                        tone = when {
                            isDone -> UnifyBannerTone.Ok
                            isErr -> UnifyBannerTone.Error
                            else -> UnifyBannerTone.Neutral
                        },
                    )
                }
            }

            if (forwardedNotifications.isNotEmpty()) {
                UnifySectionHeader("Notifications")
                forwardedNotifications.take(20).forEach { n ->
                    UnifySurfaceCard {
                        Text(n.optString("app_label", "App"), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary)
                        Text(n.optString("title"), style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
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
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        UnifyGlyph(UnifyIcon.ShieldCheck, MaterialTheme.colorScheme.primary, 22.dp)
                        Spacer(Modifier.width(10.dp))
                        Text("All caught up", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
                    }
                    Spacer(Modifier.height(6.dp))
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
