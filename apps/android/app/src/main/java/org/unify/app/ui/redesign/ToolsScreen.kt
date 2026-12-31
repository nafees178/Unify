package org.unify.app.ui.redesign

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.unit.dp

private data class ToolEntry(val key: String, val label: String, val icon: UnifyIcon, val category: String)

private val ALL_TOOLS = listOf(
    ToolEntry("files", "Send files", UnifyIcon.Handoff, "Pinned"),
    ToolEntry("control", "Remote control", UnifyIcon.Control, "Pinned"),
    ToolEntry("display", "Extend display", UnifyIcon.Display, "Pinned"),
    ToolEntry("mirror", "Mirror screen", UnifyIcon.Mirror, "Display & control"),
    ToolEntry("display", "Second screen", UnifyIcon.Display, "Display & control"),
    ToolEntry("stylus", "Stylus", UnifyIcon.Stylus, "Display & control"),
    ToolEntry("control", "Touchpad", UnifyIcon.Control, "Display & control"),
    ToolEntry("keyboard", "Keyboard", UnifyIcon.Keyboard, "Display & control"),
    ToolEntry("gamepad", "Gamepad", UnifyIcon.Gamepad, "Display & control"),
    ToolEntry("camera", "Webcam", UnifyIcon.Camera, "Media"),
    ToolEntry("mic", "Microphone", UnifyIcon.Mic, "Media"),
    ToolEntry("audio", "Listen to PC", UnifyIcon.Audio, "Media"),
    ToolEntry("media", "Media player", UnifyIcon.Media, "Share & productivity"),
    ToolEntry("gallery", "Gallery", UnifyIcon.Gallery, "Share & productivity"),
    ToolEntry("clipboard", "Clipboard", UnifyIcon.Clipboard, "Share & productivity"),
    ToolEntry("scanner", "Scanner", UnifyIcon.Scanner, "Share & productivity"),
    ToolEntry("sync", "Folder sync", UnifyIcon.Sync, "Share & productivity"),
    ToolEntry("handoff", "Handoff", UnifyIcon.Handoff, "Share & productivity"),
    ToolEntry("automation", "Automation", UnifyIcon.Automation, "Share & productivity"),
    ToolEntry("inbox", "Inbox", UnifyIcon.Inbox, "Share & productivity"),
    ToolEntry("calls", "Calls", UnifyIcon.Calls, "Share & productivity"),
    ToolEntry("find", "Find device", UnifyIcon.Find, "Share & productivity"),
)

/** Concept 03 / TOOLS — categorized launcher with instant search. */
@Composable
fun RedesignedToolsScreen(
    requestCount: Int,
    onQrClick: () -> Unit,
    onRequestsClick: () -> Unit,
    onOpenTool: (String) -> Unit,
) {
    var query by remember { mutableStateOf("") }
    val filtered = remember(query) {
        val q = query.trim().lowercase()
        if (q.isEmpty()) ALL_TOOLS else ALL_TOOLS.filter { it.label.lowercase().contains(q) || it.category.lowercase().contains(q) }
    }
    val categories = listOf("Pinned", "Display & control", "Media", "Share & productivity")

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
            Text("Tools", style = MaterialTheme.typography.headlineLarge)
            Text(
                "Make more of your connected devices.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.height(4.dp))
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(44.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surface)
                    .border(1.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(12.dp))
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                UnifyGlyph(UnifyIcon.Search, MaterialTheme.colorScheme.onSurfaceVariant, 18.dp)
                BasicTextField(
                    value = query,
                    onValueChange = { query = it },
                    singleLine = true,
                    textStyle = MaterialTheme.typography.bodyMedium.copy(color = MaterialTheme.colorScheme.onSurface),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    modifier = Modifier.weight(1f),
                    decorationBox = { inner ->
                        if (query.isEmpty()) {
                            Text("Search tools", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                        inner()
                    },
                )
            }

            categories.forEach { cat ->
                val entries = filtered.filter { it.category == cat }
                if (entries.isEmpty()) return@forEach
                UnifySectionHeader(cat, if (cat == "Pinned") "Edit" else null, null)
                entries.chunked(3).forEach { row ->
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        row.forEach { entry ->
                            UnifyQuickTile(
                                icon = entry.icon,
                                label = entry.label,
                                modifier = Modifier.weight(1f),
                                onClick = { onOpenTool(entry.key) },
                            )
                        }
                        repeat(3 - row.size) {
                            Spacer(Modifier.weight(1f))
                        }
                    }
                }
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}
