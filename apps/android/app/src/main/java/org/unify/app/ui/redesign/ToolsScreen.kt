package org.unify.app.ui.redesign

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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private data class ToolItem(
    val key: String,
    val title: String,
    val subtitle: String,
    val icon: UnifyIcon,
)

private val HERO_TOOLS = listOf(
    ToolItem("camera", "Camera", "Phone webcam", UnifyIcon.Camera),
    ToolItem("display", "Display", "Second screen", UnifyIcon.Display),
    ToolItem("files", "Send Files", "Share files", UnifyIcon.Handoff),
    ToolItem("mirror", "Mirror", "Mirror screen", UnifyIcon.Mirror),
)

private val TOOL_GROUPS = listOf(
    "Media & Files" to listOf(
        ToolItem("gallery", "Gallery", "Photos & backup", UnifyIcon.Gallery),
        ToolItem("sync", "Folder Sync", "Keep folders synced", UnifyIcon.Sync),
        ToolItem("audio", "Audio", "PC sound & mic", UnifyIcon.Audio),
        ToolItem("media", "Media Controls", "Playback & volume", UnifyIcon.Media),
    ),
    "Control PC" to listOf(
        ToolItem("control", "Remote Control", "Touchpad & keys", UnifyIcon.Control),
        ToolItem("stylus", "Stylus Pad", "Drawing tablet", UnifyIcon.Stylus),
        ToolItem("gamepad", "Gamepad", "PC controller", UnifyIcon.Gamepad),
    ),
    "Everyday Tools" to listOf(
        ToolItem("clipboard", "Clipboard", "Shared text", UnifyIcon.Clipboard),
        ToolItem("notifications", "Notifications", "Sync & replies", UnifyIcon.Bell),
        ToolItem("scanner", "Scan Doc", "Photos to PDF", UnifyIcon.Scanner),
        ToolItem("inbox", "Inbox", "Notes & links", UnifyIcon.Inbox),
        ToolItem("calls", "Calls", "Contacts & dial", UnifyIcon.Calls),
        ToolItem("find", "Find Device", "Ring a device", UnifyIcon.Find),
        ToolItem("automation", "Automation", "PC rules", UnifyIcon.Automation),
    ),
)

/** Airy, calm Tools launcher: pill search + 4 spacious 2×2 featured cards + 3 uncluttered groups. */
@Composable
fun RedesignedToolsScreen(
    requestCount: Int,
    onQrClick: () -> Unit,
    onRequestsClick: () -> Unit,
    onOpenTool: (String) -> Unit,
) {
    var query by remember { mutableStateOf("") }
    val q = query.trim().lowercase()

    val heroMatches = remember(q) {
        if (q.isEmpty()) HERO_TOOLS
        else HERO_TOOLS.filter {
            it.title.lowercase().contains(q) || it.subtitle.lowercase().contains(q)
        }
    }

    val groupMatches = remember(q) {
        if (q.isEmpty()) TOOL_GROUPS
        else TOOL_GROUPS.mapNotNull { (cat, items) ->
            val hits = items.filter {
                it.title.lowercase().contains(q) ||
                    it.subtitle.lowercase().contains(q) ||
                    cat.lowercase().contains(q)
            }
            if (hits.isEmpty()) null else cat to hits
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
                .padding(horizontal = 20.dp),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(
                    "Tools",
                    style = MaterialTheme.typography.headlineLarge,
                    color = MaterialTheme.colorScheme.onBackground,
                )
                Text(
                    "Everything your devices do together.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            Spacer(Modifier.height(20.dp))

            // Subtle 48dp pill search bar
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(48.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.surface)
                    .border(0.5.dp, MaterialTheme.colorScheme.outline, CircleShape)
                    .padding(horizontal = 18.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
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
                            Text(
                                "Search tools",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        inner()
                    },
                )
                if (query.isNotEmpty()) {
                    Box(
                        modifier = Modifier
                            .size(24.dp)
                            .clip(CircleShape)
                            .background(MaterialTheme.colorScheme.surfaceVariant)
                            .clickable { query = "" },
                        contentAlignment = Alignment.Center,
                    ) {
                        UnifyGlyph(UnifyIcon.Close, MaterialTheme.colorScheme.onSurfaceVariant, 11.dp)
                    }
                }
            }

            // 4-across on wide tablets (>= 720dp), 2×2 on phones
            val isTablet = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp >= 720
            val heroCols = if (isTablet) 4 else 2
            if (heroMatches.isNotEmpty()) {
                Spacer(Modifier.height(24.dp))
                Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    heroMatches.chunked(heroCols).forEach { row ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(16.dp),
                        ) {
                            row.forEach { item ->
                                HeroToolCard(
                                    item = item,
                                    modifier = Modifier.weight(1f),
                                    onClick = { onOpenTool(item.key) },
                                )
                            }
                            repeat((heroCols - row.size).coerceAtLeast(0)) {
                                Spacer(Modifier.weight(1f))
                            }
                        }
                    }
                }
            }

            // 2-column category grid on tablets, single-column stack on phones
            if (isTablet && groupMatches.size >= 2) {
                Spacer(Modifier.height(24.dp))
                Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
                    groupMatches.chunked(2).forEach { pair ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(18.dp),
                        ) {
                            pair.forEach { (category, items) ->
                                Column(
                                    modifier = Modifier.weight(1f),
                                    verticalArrangement = Arrangement.spacedBy(10.dp),
                                ) {
                                    UnifyCategoryLabel(category)
                                    UnifySettingsGroupCard {
                                        items.forEachIndexed { idx, item ->
                                            UnifySettingsRow(
                                                icon = item.icon,
                                                title = item.title,
                                                subtitle = item.subtitle,
                                                tintAccent = false,
                                                showDivider = idx < items.lastIndex,
                                                onClick = { onOpenTool(item.key) },
                                            )
                                        }
                                    }
                                }
                            }
                            if (pair.size == 1) Spacer(Modifier.weight(1f))
                        }
                    }
                }
            } else {
                groupMatches.forEach { (category, items) ->
                    Spacer(Modifier.height(24.dp))
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        UnifyCategoryLabel(category)
                        UnifySettingsGroupCard {
                            items.forEachIndexed { idx, item ->
                                UnifySettingsRow(
                                    icon = item.icon,
                                    title = item.title,
                                    subtitle = item.subtitle,
                                    tintAccent = false,
                                    showDivider = idx < items.lastIndex,
                                    onClick = { onOpenTool(item.key) },
                                )
                            }
                        }
                    }
                }
            }

            if (heroMatches.isEmpty() && groupMatches.isEmpty()) {
                Spacer(Modifier.height(28.dp))
                UnifySurfaceCard {
                    Text(
                        "No tools match \"$query\"",
                        style = MaterialTheme.typography.titleMedium,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        "Try camera, display, files, clipboard, or gamepad.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            Spacer(Modifier.height(28.dp))
        }
    }
}

@Composable
private fun HeroToolCard(
    item: ToolItem,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(20.dp))
            .background(MaterialTheme.colorScheme.surface)
            .border(0.5.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(20.dp))
            .clickable(onClick = onClick)
            .padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(MaterialTheme.colorScheme.primaryContainer),
            contentAlignment = Alignment.Center,
        ) {
            UnifyGlyph(item.icon, MaterialTheme.colorScheme.primary, 20.dp)
        }
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(
                item.title,
                style = MaterialTheme.typography.titleMedium.copy(fontSize = 15.sp, fontWeight = FontWeight.SemiBold),
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                item.subtitle,
                style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
