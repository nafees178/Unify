package org.unify.app.ui.redesign

import android.content.ClipData
import android.content.ClipboardManager
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp

/** Concept 06 / SETTINGS — clean grouped preferences matching the Windows design system. */
@Composable
fun RedesignedSettingsScreen(
    deviceName: String,
    trustedCount: Int,
    themeLabel: String,
    availabilityEnabled: Boolean,
    requestCount: Int,
    onQrClick: () -> Unit,
    onRequestsClick: () -> Unit,
    onToggleAvailability: (Boolean) -> Unit,
    onOpenSection: (String) -> Unit,
) {
    val context = LocalContext.current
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
                "Settings",
                style = MaterialTheme.typography.headlineLarge,
                color = MaterialTheme.colorScheme.onBackground,
            )
            Text(
                "Make Unify yours.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.height(6.dp))

            UnifySurfaceCard(
                modifier = Modifier.clickable {
                    val cm = context.getSystemService(ClipboardManager::class.java)
                    cm?.setPrimaryClip(ClipData.newPlainText("Unify device name", deviceName))
                    Toast.makeText(context, "Copied \"$deviceName\"", Toast.LENGTH_SHORT).show()
                },
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        Modifier
                            .size(44.dp)
                            .clip(RoundedCornerShape(13.dp))
                            .background(MaterialTheme.colorScheme.primaryContainer),
                        contentAlignment = Alignment.Center,
                    ) {
                        UnifyGlyph(UnifyIcon.Phone, MaterialTheme.colorScheme.primary, 24.dp)
                    }
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(deviceName, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
                        Text(
                            "This device · Android · Tap to copy name",
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    UnifyGlyph(UnifyIcon.Clipboard, MaterialTheme.colorScheme.onSurfaceVariant, 18.dp)
                }
            }

            UnifyCategoryLabel("Preferences")
            UnifySettingsGroupCard {
                UnifySettingsRow(UnifyIcon.Sun, "Appearance", themeLabel, onClick = { onOpenSection("appearance") })
                UnifySettingsRow(UnifyIcon.Wifi, "Connectivity", "Discovery & reconnection", onClick = { onOpenSection("connectivity") })
                UnifySettingsRow(UnifyIcon.Devices, "Trusted devices", "$trustedCount paired device(s)", showDivider = false, onClick = { onOpenSection("devices") })
            }

            UnifyCategoryLabel("Continuity")
            UnifySettingsGroupCard {
                UnifySettingsRow(UnifyIcon.Gallery, "Gallery & backup", onClick = { onOpenSection("gallery") })
                UnifySettingsRow(UnifyIcon.Clipboard, "Clipboard", onClick = { onOpenSection("clipboard") })
                UnifySettingsRow(UnifyIcon.Files, "Files & storage", onClick = { onOpenSection("files") })
                UnifySettingsRow(UnifyIcon.Bell, "Notifications", onClick = { onOpenSection("notifications") })
                UnifySettingsRow(UnifyIcon.Display, "Display & media", onClick = { onOpenSection("media") })
                UnifySettingsRow(UnifyIcon.Control, "Remote control", showDivider = false, onClick = { onOpenSection("control") })
            }

            UnifyCategoryLabel("Privacy & security")
            UnifySettingsGroupCard {
                UnifySettingsRow(UnifyIcon.Lock, "Permissions & privacy", onClick = { onOpenSection("permissions") })
                UnifySettingsRow(
                    UnifyIcon.Sync, "Background availability",
                    showDivider = false,
                    trailingToggle = availabilityEnabled,
                    onToggle = onToggleAvailability,
                )
            }

            UnifyCategoryLabel("About")
            UnifySettingsGroupCard {
                UnifySettingsRow(UnifyIcon.Settings, "Advanced diagnostics", onClick = { onOpenSection("diagnostics") })
                UnifySettingsRow(UnifyIcon.Logo, "About Unify", "Version 0.1.0 · AGPL-3.0", showDivider = false, onClick = { onOpenSection("about") })
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}
