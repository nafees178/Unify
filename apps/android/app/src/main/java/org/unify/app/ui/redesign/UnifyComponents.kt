package org.unify.app.ui.redesign

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import org.json.JSONObject
import org.unify.app.ui.theme.UnifyThemeTokens
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

enum class UnifyNavTab(val label: String, val icon: UnifyIcon) {
    Home("Home", UnifyIcon.Home),
    Devices("Devices", UnifyIcon.Devices),
    Activity("Activity", UnifyIcon.Activity),
    Tools("Tools", UnifyIcon.Tools),
    Settings("Settings", UnifyIcon.Settings),
}

enum class UnifyBannerTone {
    Neutral,
    Ok,
    Info,
    Warn,
    Error,
}

/**
 * Custom spring-animated pill switch — clean Apple/Linear aesthetic with zero thick M3 outline.
 * Track: 46×26dp, Thumb: 22dp pure white with subtle elevation shadow, min 48dp touch target.
 */
@Composable
fun UnifySwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val sem = UnifyThemeTokens.colors
    val targetTrack = if (checked) MaterialTheme.colorScheme.primary else sem.switchOffTrack
    val trackColor by animateColorAsState(
        targetValue = targetTrack,
        animationSpec = tween(durationMillis = 160),
        label = "unify_switch_track",
    )
    val thumbOffset by animateDpAsState(
        targetValue = if (checked) 22.dp else 2.dp,
        animationSpec = spring(dampingRatio = 0.72f, stiffness = 500f),
        label = "unify_switch_thumb",
    )
    val interactionSource = remember { MutableInteractionSource() }

    Box(
        modifier = modifier
            .sizeIn(minWidth = 48.dp, minHeight = 48.dp)
            .alpha(if (enabled) 1f else 0.45f)
            .toggleable(
                value = checked,
                enabled = enabled,
                role = Role.Switch,
                interactionSource = interactionSource,
                indication = null,
                onValueChange = onCheckedChange,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .width(46.dp)
                .height(26.dp)
                .clip(CircleShape)
                .background(trackColor),
            contentAlignment = Alignment.CenterStart,
        ) {
            Box(
                modifier = Modifier
                    .offset(x = thumbOffset)
                    .size(22.dp)
                    .shadow(elevation = 2.dp, shape = CircleShape, clip = false)
                    .clip(CircleShape)
                    .background(Color.White),
            )
        }
    }
}

@Composable
fun UnifyTopBar(
    requestCount: Int,
    onQrClick: () -> Unit,
    onRequestsClick: () -> Unit,
) {
    val showBrand = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp < 600
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (showBrand) {
            UnifyGlyph(UnifyIcon.Logo, MaterialTheme.colorScheme.primary, size = 24.dp)
            Spacer(Modifier.width(9.dp))
            Text(
                text = "unify.",
                style = MaterialTheme.typography.headlineMedium.copy(
                    fontWeight = FontWeight.Bold,
                    letterSpacing = (-0.8).sp,
                ),
                color = MaterialTheme.colorScheme.onBackground,
            )
        }
        Spacer(Modifier.weight(1f))
        UnifyCircleButton(UnifyIcon.Qr, "Pair with QR", onQrClick)
        Spacer(Modifier.width(10.dp))
        Box {
            UnifyCircleButton(UnifyIcon.Bell, "Requests", onRequestsClick)
            if (requestCount > 0) {
                Box(
                    Modifier
                        .align(Alignment.TopEnd)
                        .padding(4.dp)
                        .size(8.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.primary),
                )
            }
        }
    }
}

@Composable
fun UnifyBackBar(
    title: String,
    onBack: () -> Unit,
    trailingIcon: UnifyIcon? = null,
    onTrailingClick: (() -> Unit)? = null,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(CircleShape)
                .background(MaterialTheme.colorScheme.surface)
                .border(0.5.dp, MaterialTheme.colorScheme.outline, CircleShape)
                .clickable(onClick = onBack),
            contentAlignment = Alignment.Center,
        ) {
            UnifyGlyph(UnifyIcon.Back, MaterialTheme.colorScheme.onBackground, 18.dp)
        }
        Spacer(Modifier.width(12.dp))
        Text(
            title,
            style = MaterialTheme.typography.titleMedium.copy(fontSize = 16.5.sp),
            color = MaterialTheme.colorScheme.onBackground,
            modifier = Modifier.weight(1f),
        )
        if (trailingIcon != null && onTrailingClick != null) {
            UnifyCircleButton(trailingIcon, title, onTrailingClick)
        }
    }
}

@Composable
fun UnifyCircleButton(icon: UnifyIcon, contentDesc: String, onClick: () -> Unit) {
    Box(
        modifier = Modifier
            .size(40.dp)
            .clip(CircleShape)
            .background(MaterialTheme.colorScheme.surface)
            .border(0.5.dp, MaterialTheme.colorScheme.outline, CircleShape)
            .clickable(onClickLabel = contentDesc, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        UnifyGlyph(icon, MaterialTheme.colorScheme.onSurfaceVariant, 18.dp)
    }
}

@Composable
fun UnifySectionHeader(
    title: String,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(bottom = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            title,
            style = MaterialTheme.typography.titleMedium.copy(fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold),
            color = MaterialTheme.colorScheme.onBackground,
            modifier = Modifier.weight(1f),
        )
        if (actionLabel != null && onAction != null) {
            Text(
                actionLabel,
                style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp, fontWeight = FontWeight.Medium),
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .clickable(onClick = onAction)
                    .padding(horizontal = 8.dp, vertical = 4.dp),
            )
        }
    }
}

/** Subtle uppercase category label used above grouped settings/tools cards. */
@Composable
fun UnifyCategoryLabel(
    text: String,
    modifier: Modifier = Modifier,
) {
    Text(
        text = text.uppercase(),
        style = MaterialTheme.typography.labelMedium.copy(
            fontSize = 11.5.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 0.9.sp,
        ),
        color = UnifyThemeTokens.colors.textMuted,
        modifier = modifier.padding(start = 4.dp, bottom = 2.dp),
    )
}

fun deviceTypeIcon(deviceType: String): UnifyIcon = when (deviceType.lowercase()) {
    "desktop", "laptop", "windows" -> UnifyIcon.Desktop
    "tablet" -> UnifyIcon.Tablet
    else -> UnifyIcon.Phone
}

fun mediaSessionIcon(kind: String): UnifyIcon = when (kind.lowercase()) {
    "windows_display" -> UnifyIcon.Display
    "android_mirror" -> UnifyIcon.Mirror
    "wireless_mic" -> UnifyIcon.Mic
    "windows_audio" -> UnifyIcon.Audio
    "android_camera" -> UnifyIcon.Camera
    else -> UnifyIcon.Link
}

@Composable
fun UnifySurfaceCard(
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(20.dp))
            .background(MaterialTheme.colorScheme.surface)
            .border(0.5.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(20.dp))
            .padding(20.dp),
        content = content,
    )
}

@Composable
fun UnifyBadgePill(
    text: String,
    tone: UnifyBannerTone,
    modifier: Modifier = Modifier,
) {
    val sem = UnifyThemeTokens.colors
    val (bg, border, fg) = when (tone) {
        UnifyBannerTone.Ok -> Triple(sem.statusOkBg, sem.statusOkBorder, sem.statusOk)
        UnifyBannerTone.Info -> Triple(sem.statusInfoBg, sem.statusInfoBorder, sem.statusInfo)
        UnifyBannerTone.Warn -> Triple(sem.statusWarnBg, sem.statusWarnBorder, sem.statusWarn)
        UnifyBannerTone.Error -> Triple(sem.statusErrorBg, sem.statusErrorBorder, sem.statusError)
        UnifyBannerTone.Neutral -> Triple(MaterialTheme.colorScheme.surfaceVariant, MaterialTheme.colorScheme.outline, MaterialTheme.colorScheme.onSurfaceVariant)
    }
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(999.dp))
            .background(bg)
            .border(0.5.dp, border, RoundedCornerShape(999.dp))
            .padding(horizontal = 9.dp, vertical = 3.dp),
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.labelMedium.copy(fontSize = 11.sp, fontWeight = FontWeight.SemiBold),
            color = fg,
            maxLines = 1,
        )
    }
}

@Composable
fun UnifyDeviceCard(
    name: String,
    deviceType: String,
    online: Boolean,
    meta: String,
    actions: List<Triple<UnifyIcon, String, () -> Unit>>,
    onOpen: () -> Unit,
    heroPills: List<Triple<UnifyIcon, String, () -> Unit>> = emptyList(),
) {
    val sem = UnifyThemeTokens.colors
    val statusColor = if (online) sem.statusOk else sem.textMuted
    UnifySurfaceCard(modifier = Modifier.clickable(onClick = onOpen)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(
                modifier = Modifier
                    .size(48.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(if (online) MaterialTheme.colorScheme.primaryContainer else sem.elevated),
                contentAlignment = Alignment.Center,
            ) {
                UnifyGlyph(
                    deviceTypeIcon(deviceType),
                    if (online) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                    24.dp,
                )
            }
            Spacer(Modifier.width(14.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    name,
                    style = MaterialTheme.typography.titleMedium.copy(fontSize = 17.sp, fontWeight = FontWeight.SemiBold),
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(3.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        Modifier
                            .size(7.dp)
                            .clip(CircleShape)
                            .background(statusColor),
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        if (online) "Online" else "Offline",
                        style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp),
                        color = statusColor,
                    )
                    if (meta.isNotBlank()) {
                        Text(
                            " · $meta",
                            style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
            UnifyGlyph(UnifyIcon.ChevronRight, MaterialTheme.colorScheme.onSurfaceVariant, 18.dp)
        }
        if (heroPills.isNotEmpty()) {
            Spacer(Modifier.height(18.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                heroPills.forEachIndexed { idx, (icon, label, click) ->
                    val isPrimary = idx == 0
                    val bg = if (isPrimary) MaterialTheme.colorScheme.primary else sem.elevated
                    val fg = if (isPrimary) Color.White else MaterialTheme.colorScheme.onSurface
                    val brd = if (isPrimary) Color.Transparent else MaterialTheme.colorScheme.outline
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 44.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(bg)
                            .border(0.5.dp, brd, RoundedCornerShape(999.dp))
                            .clickable(onClick = click)
                            .padding(horizontal = 14.dp, vertical = 11.dp),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        UnifyGlyph(icon, fg, 15.dp)
                        Spacer(Modifier.width(7.dp))
                        Text(
                            label,
                            style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp, fontWeight = FontWeight.SemiBold),
                            color = fg,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
        if (actions.isNotEmpty()) {
            Spacer(Modifier.height(16.dp))
            HorizontalDivider(thickness = 0.5.dp, color = MaterialTheme.colorScheme.outlineVariant)
            Spacer(Modifier.height(10.dp))
            Row(modifier = Modifier.fillMaxWidth()) {
                actions.forEach { (icon, label, click) ->
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(12.dp))
                            .clickable(onClick = click)
                            .padding(vertical = 8.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        UnifyGlyph(icon, MaterialTheme.colorScheme.onSurfaceVariant, 19.dp)
                        Spacer(Modifier.height(5.dp))
                        Text(
                            label,
                            style = MaterialTheme.typography.labelMedium.copy(fontSize = 11.5.sp),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun UnifyQuickTile(
    icon: UnifyIcon,
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    Column(
        modifier = modifier
            .heightIn(min = 82.dp)
            .clip(RoundedCornerShape(20.dp))
            .background(MaterialTheme.colorScheme.surface)
            .border(0.5.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(20.dp))
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 14.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        UnifyGlyph(
            icon,
            if (enabled) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.45f),
            21.dp,
        )
        Spacer(Modifier.height(8.dp))
        Text(
            label,
            style = MaterialTheme.typography.labelMedium.copy(fontSize = 12.5.sp, fontWeight = FontWeight.Medium),
            color = if (enabled) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
fun UnifyActionTile(
    icon: UnifyIcon,
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    subtitle: String? = null,
    tintAccent: Boolean = false,
    onClick: () -> Unit,
) {
    val sem = UnifyThemeTokens.colors
    Column(
        modifier = modifier
            .heightIn(min = if (subtitle != null) 108.dp else 88.dp)
            .clip(RoundedCornerShape(20.dp))
            .background(MaterialTheme.colorScheme.surface)
            .border(0.5.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(20.dp))
            .clickable(enabled = enabled, onClick = onClick)
            .padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(
                    when {
                        !enabled -> MaterialTheme.colorScheme.surfaceVariant
                        tintAccent -> MaterialTheme.colorScheme.primaryContainer
                        else -> sem.elevated
                    },
                ),
            contentAlignment = Alignment.Center,
        ) {
            UnifyGlyph(
                icon,
                when {
                    !enabled -> MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.45f)
                    tintAccent -> MaterialTheme.colorScheme.primary
                    else -> MaterialTheme.colorScheme.onSurface
                },
                19.dp,
            )
        }
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(
                label,
                style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold, fontSize = 15.sp),
                color = if (enabled) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (!subtitle.isNullOrBlank()) {
                Text(
                    subtitle,
                    style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
fun UnifyStatusBanner(
    icon: UnifyIcon,
    title: String,
    subtitle: String,
    positive: Boolean = true,
    tone: UnifyBannerTone? = null,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
) {
    val sem = UnifyThemeTokens.colors
    val resolvedTone = tone ?: if (positive) UnifyBannerTone.Ok else UnifyBannerTone.Neutral
    val (bg, border, accent) = when (resolvedTone) {
        UnifyBannerTone.Ok -> Triple(sem.statusOkBg, sem.statusOkBorder, sem.statusOk)
        UnifyBannerTone.Info -> Triple(sem.statusInfoBg, sem.statusInfoBorder, sem.statusInfo)
        UnifyBannerTone.Warn -> Triple(sem.statusWarnBg, sem.statusWarnBorder, sem.statusWarn)
        UnifyBannerTone.Error -> Triple(sem.statusErrorBg, sem.statusErrorBorder, sem.statusError)
        UnifyBannerTone.Neutral -> Triple(MaterialTheme.colorScheme.surface, MaterialTheme.colorScheme.outline, MaterialTheme.colorScheme.onSurfaceVariant)
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .background(bg)
            .border(0.5.dp, border, RoundedCornerShape(18.dp))
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        UnifyGlyph(icon, accent, 20.dp)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                title,
                style = MaterialTheme.typography.titleMedium.copy(fontSize = 14.5.sp),
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                subtitle,
                style = MaterialTheme.typography.labelMedium.copy(fontSize = 12.5.sp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (actionLabel != null && onAction != null) {
            Spacer(Modifier.width(10.dp))
            Text(
                actionLabel,
                style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp, fontWeight = FontWeight.SemiBold),
                color = if (resolvedTone == UnifyBannerTone.Neutral) MaterialTheme.colorScheme.primary else accent,
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .clickable(onClick = onAction)
                    .padding(horizontal = 10.dp, vertical = 6.dp),
            )
        }
    }
}

/**
 * Plain-English error/warning card with optional expandable Technical Details and action button.
 */
@Composable
fun UnifyFriendlyErrorCard(
    error: FriendlyError,
    modifier: Modifier = Modifier,
    tone: UnifyBannerTone = UnifyBannerTone.Error,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
    onDismiss: (() -> Unit)? = null,
) {
    val sem = UnifyThemeTokens.colors
    var expanded by remember(error.technicalDetail) { mutableStateOf(false) }
    val (bg, border, accent) = when (tone) {
        UnifyBannerTone.Warn -> Triple(sem.statusWarnBg, sem.statusWarnBorder, sem.statusWarn)
        UnifyBannerTone.Info -> Triple(sem.statusInfoBg, sem.statusInfoBorder, sem.statusInfo)
        else -> Triple(sem.statusErrorBg, sem.statusErrorBorder, sem.statusError)
    }

    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(bg)
            .border(0.5.dp, border, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            UnifyGlyph(
                if (tone == UnifyBannerTone.Info) UnifyIcon.Info else UnifyIcon.Warning,
                accent,
                19.dp,
                modifier = Modifier.padding(top = 1.dp),
            )
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(
                    error.title,
                    style = MaterialTheme.typography.titleMedium.copy(fontSize = 14.sp),
                    color = MaterialTheme.colorScheme.onSurface,
                )
                Text(
                    error.message,
                    style = MaterialTheme.typography.bodyMedium.copy(fontSize = 13.sp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                if (!error.hint.isNullOrBlank()) {
                    Text(
                        error.hint,
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                }
            }
            if (onDismiss != null) {
                Box(
                    modifier = Modifier
                        .size(28.dp)
                        .clip(CircleShape)
                        .clickable(onClick = onDismiss),
                    contentAlignment = Alignment.Center,
                ) {
                    UnifyGlyph(UnifyIcon.Close, MaterialTheme.colorScheme.onSurfaceVariant, 14.dp)
                }
            }
        }

        if ((actionLabel != null && onAction != null) || !error.technicalDetail.isNullOrBlank()) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (actionLabel != null && onAction != null) {
                    Button(
                        onClick = onAction,
                        colors = ButtonDefaults.buttonColors(containerColor = accent, contentColor = MaterialTheme.colorScheme.background),
                        shape = RoundedCornerShape(10.dp),
                    ) {
                        Text(actionLabel, style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold))
                    }
                }
                if (!error.technicalDetail.isNullOrBlank()) {
                    Text(
                        if (expanded) "Hide technical details" else "Technical details",
                        style = MaterialTheme.typography.labelMedium,
                        color = accent,
                        modifier = Modifier
                            .clip(RoundedCornerShape(8.dp))
                            .clickable { expanded = !expanded }
                            .padding(horizontal = 6.dp, vertical = 4.dp),
                    )
                }
            }
        }

        AnimatedVisibility(visible = expanded && !error.technicalDetail.isNullOrBlank()) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(8.dp))
                    .background(MaterialTheme.colorScheme.background.copy(alpha = 0.55f))
                    .border(0.5.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(8.dp))
                    .padding(10.dp),
            ) {
                Text(
                    error.technicalDetail.orEmpty(),
                    style = MaterialTheme.typography.labelMedium.copy(fontFamily = FontFamily.Monospace, fontSize = 11.sp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

/**
 * High-legibility 6-digit verification code display (`482  910`) with tabular digits.
 */
@Composable
fun UnifyVerificationCodeBox(
    code: String,
    modifier: Modifier = Modifier,
) {
    val digits = code.filter { !it.isWhitespace() }
    val formatted = if (digits.length == 6) "${digits.substring(0, 3)}  ${digits.substring(3, 6)}" else code
    Box(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.6f))
            .border(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.35f), RoundedCornerShape(16.dp))
            .padding(vertical = 16.dp, horizontal = 16.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = formatted,
            style = MaterialTheme.typography.headlineLarge.copy(
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold,
                fontSize = 30.sp,
                letterSpacing = 4.sp,
                fontFeatureSettings = "tnum",
            ),
            color = MaterialTheme.colorScheme.primary,
            textAlign = TextAlign.Center,
        )
    }
}

/**
 * Sleek centered Pairing Popup Dialog auto-shown whenever a pairing request arrives.
 */
@Composable
fun UnifyPairingPopupDialog(
    remoteName: String,
    deviceType: String,
    sasCode: String,
    expiresSecs: Long?,
    isWaiting: Boolean,
    allowRecommendedDefault: Boolean = true,
    onPairAndAllow: (allowRecommended: Boolean) -> Unit,
    onDecline: () -> Unit,
    onDismiss: () -> Unit,
) {
    var allowRecommended by remember(remoteName, sasCode) { mutableStateOf(allowRecommendedDefault) }
    val sem = UnifyThemeTokens.colors

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, dismissOnBackPress = true, dismissOnClickOutside = false),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp),
            contentAlignment = Alignment.Center,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .widthIn(max = 400.dp)
                    .clip(RoundedCornerShape(24.dp))
                    .background(MaterialTheme.colorScheme.surface)
                    .border(0.5.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(24.dp))
                    .padding(22.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    modifier = Modifier
                        .size(56.dp)
                        .clip(RoundedCornerShape(16.dp))
                        .background(MaterialTheme.colorScheme.primaryContainer)
                        .border(0.5.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.25f), RoundedCornerShape(16.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    UnifyGlyph(deviceTypeIcon(deviceType), MaterialTheme.colorScheme.primary, 28.dp)
                }
                Spacer(Modifier.height(14.dp))
                Text(
                    text = remoteName.ifBlank { "New device" },
                    style = MaterialTheme.typography.headlineMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    text = if (isWaiting) "Waiting for $remoteName to confirm…" else "Confirm this 6-digit code matches $remoteName",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
                if (expiresSecs != null) {
                    Spacer(Modifier.height(8.dp))
                    UnifyBadgePill(
                        text = if (expiresSecs > 0) "${expiresSecs}s left" else "Expiring",
                        tone = if (expiresSecs > 15) UnifyBannerTone.Info else UnifyBannerTone.Warn,
                    )
                }
                Spacer(Modifier.height(16.dp))
                UnifyVerificationCodeBox(sasCode)
                Spacer(Modifier.height(14.dp))

                if (!isWaiting) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(14.dp))
                            .background(sem.elevated)
                            .border(0.5.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(14.dp))
                            .clickable { allowRecommended = !allowRecommended }
                            .padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(
                                "Allow recommended permissions",
                                style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Medium, fontSize = 13.5.sp),
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                            Text(
                                "Files, clipboard, gallery, health & media",
                                style = MaterialTheme.typography.labelMedium.copy(fontSize = 11.5.sp),
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        UnifySwitch(
                            checked = allowRecommended,
                            onCheckedChange = { allowRecommended = it },
                        )
                    }
                    Spacer(Modifier.height(16.dp))
                    Button(
                        onClick = { onPairAndAllow(allowRecommended) },
                        shape = RoundedCornerShape(14.dp),
                        modifier = Modifier.fillMaxWidth().height(48.dp),
                    ) {
                        Text(
                            if (allowRecommended) "Pair & Allow" else "Pair",
                            style = MaterialTheme.typography.titleMedium.copy(fontSize = 15.sp),
                        )
                    }
                    Spacer(Modifier.height(8.dp))
                    OutlinedButton(
                        onClick = onDecline,
                        shape = RoundedCornerShape(14.dp),
                        modifier = Modifier.fillMaxWidth().height(44.dp),
                    ) {
                        Text("Decline", color = sem.statusError)
                    }
                } else {
                    UnifyStatusBanner(
                        icon = UnifyIcon.Sync,
                        title = "Confirmed on this device",
                        subtitle = "Tap Confirm on $remoteName to finish pairing.",
                        tone = UnifyBannerTone.Info,
                    )
                    Spacer(Modifier.height(10.dp))
                    OutlinedButton(
                        onClick = onDismiss,
                        shape = RoundedCornerShape(14.dp),
                        modifier = Modifier.fillMaxWidth().height(44.dp),
                    ) {
                        Text("Keep waiting in background")
                    }
                }
            }
        }
    }
}

data class UnifyPermissionSheetItem(
    val key: String,
    val title: String,
    val description: String,
    val icon: UnifyIcon,
    val enabled: Boolean,
    val isOptionalSystem: Boolean = false,
)

/**
 * Sleek rounded ModalBottomSheet triggered once per PC connection when recommended permissions are missing.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun UnifyAutoPermissionSheet(
    peerName: String,
    peerType: String,
    online: Boolean,
    items: List<UnifyPermissionSheetItem>,
    accessibilityEnabled: Boolean,
    onEnableAllRecommended: () -> Unit,
    onTogglePermission: (String, Boolean) -> Unit,
    onOpenAccessibility: () -> Unit,
    onNotNow: () -> Unit,
    onDone: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val sem = UnifyThemeTokens.colors
    val allEnabled = items.all { it.enabled }

    ModalBottomSheet(
        onDismissRequest = onNotNow,
        sheetState = sheetState,
        shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
        containerColor = MaterialTheme.colorScheme.surface,
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 20.dp)
                .padding(bottom = 18.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    modifier = Modifier
                        .size(44.dp)
                        .clip(RoundedCornerShape(13.dp))
                        .background(MaterialTheme.colorScheme.primaryContainer),
                    contentAlignment = Alignment.Center,
                ) {
                    UnifyGlyph(deviceTypeIcon(peerType), MaterialTheme.colorScheme.primary, 22.dp)
                }
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Box(
                            Modifier
                                .size(7.dp)
                                .clip(CircleShape)
                                .background(if (online) sem.statusOk else sem.textMuted),
                        )
                        Text(
                            peerName,
                            style = MaterialTheme.typography.titleMedium,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Text(
                        "Allow $peerName to work seamlessly",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            Spacer(Modifier.height(14.dp))
            Button(
                onClick = onEnableAllRecommended,
                enabled = !allEnabled,
                shape = RoundedCornerShape(14.dp),
                modifier = Modifier.fillMaxWidth().height(48.dp),
            ) {
                UnifyGlyph(UnifyIcon.Check, Color.White, 17.dp)
                Spacer(Modifier.width(8.dp))
                Text(
                    if (allEnabled) "All recommended enabled" else "Enable all recommended",
                    style = MaterialTheme.typography.titleMedium.copy(fontSize = 15.sp),
                )
            }

            Spacer(Modifier.height(14.dp))
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 320.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                UnifySettingsGroupCard {
                    items.forEachIndexed { idx, item ->
                        UnifySettingsRow(
                            icon = item.icon,
                            title = item.title,
                            subtitle = item.description,
                            showDivider = idx < items.lastIndex,
                            trailingToggle = item.enabled,
                            onToggle = { onTogglePermission(item.key, it) },
                        )
                    }
                }

                UnifySettingsGroupCard {
                    UnifySettingsRow(
                        icon = UnifyIcon.Touch,
                        title = "Mouse & keyboard edge-crossing",
                        subtitle = "Optional · Allow your PC mouse to cross onto this phone",
                        showDivider = false,
                        badgeText = if (accessibilityEnabled) "Enabled" else "Optional",
                        badgeTone = if (accessibilityEnabled) UnifyBannerTone.Ok else UnifyBannerTone.Neutral,
                        onClick = onOpenAccessibility,
                    )
                }
            }

            Spacer(Modifier.height(14.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                OutlinedButton(
                    onClick = onNotNow,
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.weight(1f).height(46.dp),
                ) {
                    Text("Not now")
                }
                Button(
                    onClick = onDone,
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.weight(1f).height(46.dp),
                ) {
                    Text("Done")
                }
            }
        }
    }
}

/**
 * LocalSend-style subtle concentric pulsing radar centered on "This device",
 * with clickable nearby device pills orbiting the rings.
 */
@Composable
fun UnifyRadarView(
    discoveredPeers: List<JSONObject>,
    busy: Boolean,
    onPairNearby: (String, Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val accent = MaterialTheme.colorScheme.primary
    val outline = MaterialTheme.colorScheme.outline
    val surfaceColor = MaterialTheme.colorScheme.surface
    val transition = rememberInfiniteTransition(label = "radar")
    val phase by transition.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 3000, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "pulse",
    )

    BoxWithConstraints(
        modifier = modifier
            .fillMaxWidth()
            .height(220.dp)
            .clip(RoundedCornerShape(20.dp))
            .background(MaterialTheme.colorScheme.surface)
            .border(0.5.dp, outline, RoundedCornerShape(20.dp)),
        contentAlignment = Alignment.Center,
    ) {
        val radiusPx = with(androidx.compose.ui.platform.LocalDensity.current) {
            (minOf(maxWidth, maxHeight) / 2f).toPx() * 0.72f
        }

        Canvas(modifier = Modifier.fillMaxSize()) {
            val center = Offset(size.width / 2f, size.height / 2f)
            val maxR = minOf(size.width, size.height) * 0.46f
            listOf(0.36f, 0.66f, 0.96f).forEach { frac ->
                drawCircle(
                    color = outline.copy(alpha = 0.7f),
                    radius = maxR * frac,
                    center = center,
                    style = Stroke(width = 0.75.dp.toPx()),
                )
            }
            listOf(0f, 0.5f).forEach { offset ->
                val p = (phase + offset) % 1f
                drawCircle(
                    color = accent.copy(alpha = (1f - p) * 0.36f),
                    radius = maxR * (0.24f + p * 0.76f),
                    center = center,
                    style = Stroke(width = 1.75.dp.toPx()),
                )
            }
        }

        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Box(
                modifier = Modifier
                    .size(52.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.primaryContainer)
                    .border(1.5.dp, accent.copy(alpha = 0.5f), CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                UnifyGlyph(UnifyIcon.Phone, accent, 23.dp)
            }
            Spacer(Modifier.height(4.dp))
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .background(surfaceColor.copy(alpha = 0.9f))
                    .padding(horizontal = 8.dp, vertical = 2.dp),
            ) {
                Text(
                    "This device",
                    style = MaterialTheme.typography.labelMedium.copy(fontSize = 11.sp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }

        discoveredPeers.take(4).forEachIndexed { index, peer ->
            val count = minOf(discoveredPeers.size, 4)
            val angleDeg = when (count) {
                1 -> -60.0
                2 -> if (index == 0) -140.0 else -40.0
                3 -> listOf(-90.0, 20.0, 160.0)[index]
                else -> listOf(-135.0, -45.0, 45.0, 135.0)[index]
            }
            val rad = angleDeg * PI / 180.0
            val dx = (cos(rad) * radiusPx * 1.15f).roundToInt()
            val dy = (sin(rad) * radiusPx * 0.9f).roundToInt()
            val host = peer.optString("host")
            val port = peer.optInt("port")
            val name = peer.optString("display_name", "Device")
            val type = peer.optString("device_type", "desktop")

            Row(
                modifier = Modifier
                    .offset { IntOffset(dx, dy) }
                    .widthIn(max = 148.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(MaterialTheme.colorScheme.primaryContainer)
                    .border(0.5.dp, accent.copy(alpha = 0.45f), RoundedCornerShape(999.dp))
                    .clickable(enabled = !busy) { onPairNearby(host, port) }
                    .padding(horizontal = 10.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                UnifyGlyph(deviceTypeIcon(type), accent, 14.dp)
                Text(
                    name,
                    style = MaterialTheme.typography.labelMedium.copy(fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold),
                    color = MaterialTheme.colorScheme.onPrimaryContainer,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
fun UnifySegmentedTabs(
    tabs: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
) {
    Column {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(22.dp),
        ) {
            tabs.forEachIndexed { idx, label ->
                val active = idx == selectedIndex
                Column(
                    modifier = Modifier
                        .clickable { onSelect(idx) }
                        .padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(
                        label,
                        style = MaterialTheme.typography.bodyMedium.copy(
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                        ),
                        color = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(6.dp))
                    Box(
                        Modifier
                            .width(38.dp)
                            .height(2.dp)
                            .clip(CircleShape)
                            .background(if (active) MaterialTheme.colorScheme.primary else Color.Transparent),
                    )
                }
            }
        }
        HorizontalDivider(thickness = 0.5.dp, color = MaterialTheme.colorScheme.outline)
    }
}

/**
 * Sleek centered modal for incoming Extended Display / Camera / Mic / Screen Mirror offers.
 */
@Composable
fun UnifyIncomingSessionDialog(
    icon: UnifyIcon,
    title: String,
    body: String,
    acceptLabel: String,
    declineLabel: String = "Decline",
    onAccept: () -> Unit,
    onDecline: () -> Unit,
    onDismiss: () -> Unit,
) {
    val sem = UnifyThemeTokens.colors
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, dismissOnBackPress = true, dismissOnClickOutside = true),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp),
            contentAlignment = Alignment.Center,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .widthIn(max = 380.dp)
                    .clip(RoundedCornerShape(24.dp))
                    .background(MaterialTheme.colorScheme.surface)
                    .border(0.5.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(24.dp))
                    .padding(24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    modifier = Modifier
                        .size(60.dp)
                        .clip(RoundedCornerShape(18.dp))
                        .background(MaterialTheme.colorScheme.primaryContainer)
                        .border(0.5.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.25f), RoundedCornerShape(18.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    UnifyGlyph(icon, MaterialTheme.colorScheme.primary, 28.dp)
                }
                Spacer(Modifier.height(16.dp))
                Text(
                    text = title,
                    style = MaterialTheme.typography.headlineMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                    textAlign = TextAlign.Center,
                )
                Spacer(Modifier.height(6.dp))
                Text(
                    text = body,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
                Spacer(Modifier.height(22.dp))
                Button(
                    onClick = onAccept,
                    shape = RoundedCornerShape(999.dp),
                    modifier = Modifier.fillMaxWidth().height(50.dp),
                ) {
                    Text(
                        acceptLabel,
                        style = MaterialTheme.typography.titleMedium.copy(fontSize = 15.sp),
                    )
                }
                Spacer(Modifier.height(10.dp))
                OutlinedButton(
                    onClick = onDecline,
                    shape = RoundedCornerShape(999.dp),
                    modifier = Modifier.fillMaxWidth().height(46.dp),
                ) {
                    Text(declineLabel, color = sem.statusError)
                }
            }
        }
    }
}

/**
 * Refined grouped settings/tools container card with crisp 0.5dp outer hairline border.
 */
@Composable
fun UnifySettingsGroupCard(
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(20.dp))
            .background(MaterialTheme.colorScheme.surface)
            .border(0.5.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(20.dp))
            .padding(horizontal = 18.dp),
        content = content,
    )
}

@Composable
fun UnifySettingsGroup(content: @Composable ColumnScope.() -> Unit) {
    UnifySettingsGroupCard(content = content)
}

@Composable
fun UnifySettingsRow(
    icon: UnifyIcon,
    title: String,
    subtitle: String? = null,
    showDivider: Boolean = true,
    badgeText: String? = null,
    badgeTone: UnifyBannerTone = UnifyBannerTone.Neutral,
    tintAccent: Boolean = false,
    trailingToggle: Boolean? = null,
    onToggle: ((Boolean) -> Unit)? = null,
    onClick: (() -> Unit)? = null,
) {
    val sem = UnifyThemeTokens.colors
    Column {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 64.dp)
                .then(
                    when {
                        onClick != null -> Modifier.clickable(onClick = onClick)
                        trailingToggle != null && onToggle != null -> Modifier.clickable { onToggle(!trailingToggle) }
                        else -> Modifier
                    },
                )
                .padding(vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(if (tintAccent) MaterialTheme.colorScheme.primaryContainer else sem.elevated),
                contentAlignment = Alignment.Center,
            ) {
                UnifyGlyph(
                    icon,
                    if (tintAccent) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                    19.dp,
                )
            }
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    title,
                    style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Medium, fontSize = 15.sp),
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (!subtitle.isNullOrBlank()) {
                    Text(
                        subtitle,
                        style = MaterialTheme.typography.labelMedium.copy(fontSize = 13.sp),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            if (badgeText != null) {
                Spacer(Modifier.width(10.dp))
                UnifyBadgePill(badgeText, badgeTone)
            }
            if (trailingToggle != null && onToggle != null) {
                Spacer(Modifier.width(6.dp))
                UnifySwitch(checked = trailingToggle, onCheckedChange = onToggle)
            } else if (onClick != null && badgeText == null) {
                Spacer(Modifier.width(8.dp))
                UnifyGlyph(UnifyIcon.ChevronRight, MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f), 17.dp)
            }
        }
        if (showDivider) {
            HorizontalDivider(thickness = 0.5.dp, color = MaterialTheme.colorScheme.outlineVariant)
        }
    }
}

@Composable
fun UnifyBottomBar(
    current: UnifyNavTab,
    activityBadge: Int,
    onSelect: (UnifyNavTab) -> Unit,
) {
    Surface(
        color = MaterialTheme.colorScheme.background,
        tonalElevation = 0.dp,
    ) {
        Column(modifier = Modifier.navigationBarsPadding()) {
            HorizontalDivider(thickness = 0.5.dp, color = MaterialTheme.colorScheme.outline)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 8.dp, end = 8.dp, top = 10.dp, bottom = 14.dp),
            ) {
                UnifyNavTab.entries.forEach { tab ->
                    val active = tab == current
                    val color = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(12.dp))
                            .clickable { onSelect(tab) }
                            .padding(vertical = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Box(
                            modifier = Modifier
                                .width(46.dp)
                                .height(28.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(if (active) MaterialTheme.colorScheme.primaryContainer else Color.Transparent),
                            contentAlignment = Alignment.Center,
                        ) {
                            UnifyGlyph(tab.icon, color, 19.dp)
                            if (tab == UnifyNavTab.Activity && activityBadge > 0) {
                                Box(
                                    Modifier
                                        .align(Alignment.TopEnd)
                                        .padding(top = 2.dp, end = 7.dp)
                                        .size(7.dp)
                                        .clip(CircleShape)
                                        .background(MaterialTheme.colorScheme.primary),
                                )
                            }
                        }
                        Spacer(Modifier.height(4.dp))
                        Text(
                            tab.label,
                            style = MaterialTheme.typography.labelMedium.copy(
                                fontSize = 11.sp,
                                fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                            ),
                            color = color,
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun UnifyTabletRail(
    current: UnifyNavTab,
    onSelect: (UnifyNavTab) -> Unit,
) {
    NavigationRail(
        containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
    ) {
        Spacer(Modifier.height(12.dp))
        UnifyGlyph(UnifyIcon.Logo, MaterialTheme.colorScheme.primary, 28.dp)
        Spacer(Modifier.height(20.dp))
        UnifyNavTab.entries.forEach { tab ->
            NavigationRailItem(
                selected = tab == current,
                onClick = { onSelect(tab) },
                icon = {
                    UnifyGlyph(
                        tab.icon,
                        if (tab == current) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                        20.dp,
                    )
                },
                label = { Text(tab.label, fontSize = 11.sp) },
            )
        }
    }
}
