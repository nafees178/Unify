package org.unify.app.ui.redesign

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.unify.app.input.UnifyAccessibilityService
import org.unify.app.ui.theme.UnifyThemeTokens
import org.unify.bridge.UnifyCoreBridge
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.hypot
import kotlin.math.roundToInt

/** Concept 05 / REMOTE TOUCHPAD — live interactive trackpad, keyboard, and gamepad over PeerRuntime. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RedesignedRemoteControlScreen(
    peer: JSONObject?,
    initialTab: Int = 0,
    onBack: () -> Unit,
    onOpenMedia: () -> Unit,
    onOpenPermissions: () -> Unit = {},
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val sem = UnifyThemeTokens.colors
    val peerId = peer?.optString("peer_id").orEmpty()
    val peerName = peer?.optString("name")?.takeIf { it.isNotBlank() } ?: "No PC connected"
    val online = peer?.optBoolean("online") == true
    val isAndroidPeer = peer?.optString("device_type").orEmpty().lowercase() in setOf("phone", "tablet", "android")
    val rtt = if (peer != null && peer.has("rtt_ms") && !peer.isNull("rtt_ms")) "${peer.optInt("rtt_ms")} ms" else null
    var tab by remember { mutableIntStateOf(initialTab) }
    var directTouch by remember(peerId) { mutableStateOf(isAndroidPeer) }
    var sensitivity by remember { mutableFloatStateOf(0.65f) }
    var controlError by remember { mutableStateOf<FriendlyError?>(null) }
    var typedText by remember { mutableStateOf("") }
    val haptic = LocalHapticFeedback.current
    var accessRefresh by remember { mutableIntStateOf(0) }
    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) accessRefresh++
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }
    val accessibilityOn = remember(accessRefresh) { UnifyAccessibilityService.isEnabled(context) }

    // Coalesce high-frequency drag deltas into a single 60 Hz TLS sender loop (eliminates lag).
    val pendingDx = remember { AtomicInteger(0) }
    val pendingDy = remember { AtomicInteger(0) }

    LaunchedEffect(peerId, online) {
        if (!online || peerId.isEmpty()) return@LaunchedEffect
        while (isActive) {
            val dx = pendingDx.getAndSet(0)
            val dy = pendingDy.getAndSet(0)
            if (dx != 0 || dy != 0) {
                val res = withContext(Dispatchers.IO) {
                    UnifyCoreBridge.nativeSendPeerInput(peerId, "move", dx, dy)
                }
                if (UnifyErrorCopy.isErrorResponse(res)) {
                    controlError = UnifyErrorCopy.format(res, context = "control")
                } else if (controlError != null) {
                    controlError = null
                }
            }
            delay(16)
        }
    }

    fun send(action: String, dx: Int = 0, dy: Int = 0) {
        if (!online || peerId.isEmpty()) {
            controlError = FriendlyError(
                title = "No PC connected",
                message = "Connect a paired Windows PC first to use remote control.",
                hint = "Open the Devices tab to connect or pair your PC.",
            )
            return
        }
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                UnifyCoreBridge.nativeSendPeerInput(peerId, action, dx, dy)
            }
            if (UnifyErrorCopy.isErrorResponse(res)) {
                controlError = UnifyErrorCopy.format(res, context = "control")
            } else if (controlError != null && action != "release_all") {
                controlError = null
            }
        }
    }

    val touchpadSurface = MaterialTheme.colorScheme.surface
    val touchpadBorder = MaterialTheme.colorScheme.outline
    val touchpadDot = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.28f)
    val accent = MaterialTheme.colorScheme.primary
    val onAccentSoft = MaterialTheme.colorScheme.onPrimaryContainer

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background),
    ) {
        UnifyBackBar("Control", onBack, UnifyIcon.Settings, onOpenPermissions)
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                "Remote control",
                style = MaterialTheme.typography.headlineLarge,
                color = MaterialTheme.colorScheme.onBackground,
            )
            Text(
                "Use your phone as a wireless trackpad, keyboard, or controller.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )

            UnifyStatusBanner(
                icon = UnifyIcon.Desktop,
                title = peerName,
                subtitle = if (online) "Connected${rtt?.let { " · $it" } ?: ""}" else "Offline — open Unify on your PC",
                tone = if (online) UnifyBannerTone.Ok else UnifyBannerTone.Neutral,
            )

            if (controlError != null) {
                UnifyFriendlyErrorCard(
                    error = controlError!!,
                    tone = UnifyBannerTone.Warn,
                    actionLabel = "Permissions help",
                    onAction = onOpenPermissions,
                    onDismiss = { controlError = null },
                )
            }

            UnifySettingsGroupCard {
                UnifySettingsRow(
                    icon = UnifyIcon.Touch,
                    title = "Mouse & keyboard edge-crossing",
                    subtitle = if (accessibilityOn) "Enabled · Your PC mouse can cross onto this phone"
                    else "Allow your PC mouse to cross onto this phone (Accessibility)",
                    showDivider = false,
                    badgeText = if (accessibilityOn) "Enabled" else "Enable",
                    badgeTone = if (accessibilityOn) UnifyBannerTone.Ok else UnifyBannerTone.Info,
                    onClick = { UnifyAccessibilityService.openSettings(context) },
                )
            }

            UnifySegmentedTabs(listOf("Touchpad", "Keyboard", "Gamepad"), tab) { tab = it }

            when (tab) {
                0 -> {
                    if (isAndroidPeer) {
                        UnifySegmentedTabs(
                            listOf("Direct Touch", "Pointer"),
                            if (directTouch) 0 else 1,
                        ) { directTouch = (it == 0) }
                    }
                    val scale = 0.6f + sensitivity * 1.8f
                    var dragStartNx by remember { mutableIntStateOf(500) }
                    var dragStartNy by remember { mutableIntStateOf(500) }
                    var dragEndNx by remember { mutableIntStateOf(500) }
                    var dragEndNy by remember { mutableIntStateOf(500) }
                    // Semantic theme-aware dotted glass / trackpad surface
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(if (directTouch) 300.dp else 250.dp)
                            .clip(RoundedCornerShape(20.dp))
                            .background(touchpadSurface)
                            .border(1.dp, touchpadBorder, RoundedCornerShape(20.dp))
                            .pointerInput(peerId, online, directTouch) {
                                detectTapGestures(
                                    onTap = { offset ->
                                        if (directTouch) {
                                            val nx = ((offset.x / size.width.coerceAtLeast(1)) * 1000f).roundToInt().coerceIn(0, 1000)
                                            val ny = ((offset.y / size.height.coerceAtLeast(1)) * 1000f).roundToInt().coerceIn(0, 1000)
                                            send("tap", nx, ny)
                                        } else {
                                            send("left_click")
                                        }
                                    },
                                    onDoubleTap = { offset ->
                                        if (directTouch) {
                                            val nx = ((offset.x / size.width.coerceAtLeast(1)) * 1000f).roundToInt().coerceIn(0, 1000)
                                            val ny = ((offset.y / size.height.coerceAtLeast(1)) * 1000f).roundToInt().coerceIn(0, 1000)
                                            send("tap", nx, ny)
                                            send("tap", nx, ny)
                                        } else {
                                            send("left_click"); send("left_click")
                                        }
                                    },
                                    onLongPress = { offset ->
                                        if (directTouch) {
                                            val nx = ((offset.x / size.width.coerceAtLeast(1)) * 1000f).roundToInt().coerceIn(0, 1000)
                                            val ny = ((offset.y / size.height.coerceAtLeast(1)) * 1000f).roundToInt().coerceIn(0, 1000)
                                            send("long_press:$nx,$ny")
                                        } else {
                                            send("right_click")
                                        }
                                    },
                                )
                            }
                            .pointerInput(peerId, online, scale, directTouch) {
                                detectDragGestures(
                                    onDragStart = { offset ->
                                        if (directTouch) {
                                            val nx = ((offset.x / size.width.coerceAtLeast(1)) * 1000f).roundToInt().coerceIn(0, 1000)
                                            val ny = ((offset.y / size.height.coerceAtLeast(1)) * 1000f).roundToInt().coerceIn(0, 1000)
                                            dragStartNx = nx; dragStartNy = ny
                                            dragEndNx = nx; dragEndNy = ny
                                        }
                                    },
                                    onDragEnd = {
                                        if (directTouch) {
                                            val dist = hypot((dragEndNx - dragStartNx).toFloat(), (dragEndNy - dragStartNy).toFloat())
                                            if (dist >= 25f) {
                                                send("swipe:$dragStartNx,$dragStartNy,$dragEndNx,$dragEndNy")
                                            }
                                        }
                                    },
                                    onDrag = { change, dragAmount ->
                                        change.consume()
                                        if (directTouch) {
                                            dragEndNx = ((change.position.x / size.width.coerceAtLeast(1)) * 1000f).roundToInt().coerceIn(0, 1000)
                                            dragEndNy = ((change.position.y / size.height.coerceAtLeast(1)) * 1000f).roundToInt().coerceIn(0, 1000)
                                        } else {
                                            val dx = (dragAmount.x * scale).roundToInt()
                                            val dy = (dragAmount.y * scale).roundToInt()
                                            if (dx != 0 || dy != 0) {
                                                pendingDx.addAndGet(dx)
                                                pendingDy.addAndGet(dy)
                                            }
                                        }
                                    },
                                )
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        Canvas(Modifier.fillMaxSize()) {
                            val step = 18.dp.toPx()
                            var x = step
                            while (x < size.width) {
                                var y = step
                                while (y < size.height) {
                                    drawCircle(touchpadDot, 1.4.dp.toPx(), Offset(x, y))
                                    y += step
                                }
                                x += step
                            }
                        }
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            UnifyGlyph(UnifyIcon.Touch, MaterialTheme.colorScheme.onSurfaceVariant, 34.dp)
                            Spacer(Modifier.height(8.dp))
                            Text(
                                if (directTouch) "Touch & swipe like the real screen" else "Swipe to move cursor",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Text(
                                if (directTouch) "Tap · Hold for long-press · Swipe for gestures"
                                else "Tap to click · Hold for right click",
                                style = MaterialTheme.typography.labelMedium,
                                color = sem.textMuted,
                            )
                        }
                    }

                    if (!isAndroidPeer) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedButton(onClick = { send("left_click") }, modifier = Modifier.weight(1f)) { Text("Left click") }
                            OutlinedButton(onClick = { send("right_click") }, modifier = Modifier.weight(1f)) { Text("Right click") }
                        }
                    }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        OutlinedButton(onClick = { send("back") }, modifier = Modifier.weight(1f)) { Text("Back") }
                        OutlinedButton(onClick = { send("home") }, modifier = Modifier.weight(1f)) { Text("Home") }
                        OutlinedButton(onClick = { send("recents") }, modifier = Modifier.weight(1f)) { Text("Recents") }
                        OutlinedButton(onClick = { send("notifications") }, modifier = Modifier.weight(1f)) { Text("Notifs") }
                    }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        UnifyQuickTile(UnifyIcon.Keyboard, "Type", Modifier.weight(1f)) { tab = 1 }
                        UnifyQuickTile(UnifyIcon.Media, "Media", Modifier.weight(1f), onClick = onOpenMedia)
                        UnifyQuickTile(UnifyIcon.Sync, "Scroll ↓", Modifier.weight(1f)) { send("scroll", 0, -120) }
                    }
                    UnifySectionHeader("Pointer sensitivity", "${(sensitivity * 100).roundToInt()}%", null)
                    Slider(
                        value = sensitivity,
                        onValueChange = { sensitivity = it },
                        colors = SliderDefaults.colors(
                            thumbColor = accent,
                            activeTrackColor = accent,
                            inactiveTrackColor = MaterialTheme.colorScheme.surfaceVariant,
                        ),
                        thumb = {
                            Box(
                                Modifier
                                    .size(16.dp)
                                    .clip(CircleShape)
                                    .background(accent)
                                    .border(2.dp, onAccentSoft, CircleShape),
                            )
                        },
                        track = { sliderState ->
                            SliderDefaults.Track(
                                sliderState = sliderState,
                                modifier = Modifier.height(4.dp),
                                thumbTrackGapSize = 0.dp,
                                drawStopIndicator = null,
                            )
                        },
                    )
                }

                1 -> {
                    OutlinedTextField(
                        value = typedText,
                        onValueChange = { typedText = it },
                        label = { Text("Type text to send to PC") },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Button(
                        enabled = online && typedText.isNotEmpty(),
                        onClick = { send("text:$typedText"); typedText = "" },
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text("Send text") }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton({ send("key:enter") }, Modifier.weight(1f)) { Text("Enter") }
                        OutlinedButton({ send("key:backspace") }, Modifier.weight(1f)) { Text("Backspace") }
                        OutlinedButton({ send("key:esc") }, Modifier.weight(1f)) { Text("Esc") }
                    }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton({ send("prev_slide") }, Modifier.weight(1f)) { Text("Prev slide") }
                        OutlinedButton({ send("next_slide") }, Modifier.weight(1f)) { Text("Next slide") }
                    }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton({ send("combo:ctrl+c") }, Modifier.weight(1f)) { Text("Ctrl+C") }
                        OutlinedButton({ send("combo:ctrl+v") }, Modifier.weight(1f)) { Text("Ctrl+V") }
                        OutlinedButton({ send("combo:alt+tab") }, Modifier.weight(1f)) { Text("Alt+Tab") }
                    }
                }

                2 -> {
                    Text(
                        "Dual-stick controller sending authenticated commands over your local network. Install ViGEmBus on Windows for Xbox 360 / DS4 emulation.",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:q") }, Modifier.weight(1f)) { Text("LT") }
                        OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:1") }, Modifier.weight(1f)) { Text("LB") }
                        OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:2") }, Modifier.weight(1f)) { Text("RB") }
                        OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:e") }, Modifier.weight(1f)) { Text("RT") }
                    }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                            OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:up") }) { Text("↑") }
                            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:left") }) { Text("←") }
                                OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:right") }) { Text("→") }
                            }
                            OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:down") }) { Text("↓") }
                        }
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                            Button({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:y") }) { Text("Y") }
                            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                Button({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:x") }) { Text("X") }
                                Button({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:b") }) { Text("B") }
                            }
                            Button({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:a") }) { Text("A") }
                        }
                    }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly) {
                        AnalogStickPad("L") { nx, ny ->
                            val dx = (nx * 14f).roundToInt()
                            val dy = (ny * 14f).roundToInt()
                            if (dx != 0 || dy != 0) {
                                pendingDx.addAndGet(dx)
                                pendingDy.addAndGet(dy)
                            }
                        }
                        AnalogStickPad("R") { nx, ny ->
                            val dx = (nx * 22f).roundToInt()
                            val dy = (ny * 22f).roundToInt()
                            if (dx != 0 || dy != 0) {
                                pendingDx.addAndGet(dx)
                                pendingDy.addAndGet(dy)
                            }
                        }
                    }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton({ send("key:tab") }, Modifier.weight(1f)) { Text("Select") }
                        OutlinedButton({ send("key:esc") }, Modifier.weight(1f)) { Text("Home") }
                        OutlinedButton({ send("key:enter") }, Modifier.weight(1f)) { Text("Start") }
                    }
                }
            }

            // Semantic end control session button (works in both Light & Dark themes)
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(sem.statusErrorBg)
                    .border(1.dp, sem.statusErrorBorder, RoundedCornerShape(12.dp))
                    .clickable {
                        send("release_all")
                        onBack()
                    }
                    .padding(vertical = 13.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text("End control session", color = sem.statusError, fontWeight = FontWeight.SemiBold)
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}

@Composable
private fun AnalogStickPad(
    label: String,
    onMove: (Float, Float) -> Unit,
) {
    var knob by remember { mutableStateOf(Offset.Zero) }
    val radiusDp = 52.dp
    val surface = MaterialTheme.colorScheme.surface
    val border = MaterialTheme.colorScheme.outline
    val accent = MaterialTheme.colorScheme.primary
    val labelColor = MaterialTheme.colorScheme.onSurfaceVariant

    Box(
        modifier = Modifier
            .size(radiusDp * 2)
            .clip(CircleShape)
            .background(surface)
            .border(1.5.dp, border, CircleShape)
            .pointerInput(label) {
                val maxR = size.width * 0.36f
                detectDragGestures(
                    onDragEnd = { knob = Offset.Zero },
                    onDragCancel = { knob = Offset.Zero },
                ) { change, dragAmount ->
                    change.consume()
                    val candidate = knob + dragAmount
                    val dist = hypot(candidate.x, candidate.y)
                    val clamped = if (dist > maxR && dist > 0f) {
                        Offset(candidate.x * maxR / dist, candidate.y * maxR / dist)
                    } else {
                        candidate
                    }
                    knob = clamped
                    onMove(clamped.x / maxR, clamped.y / maxR)
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.fillMaxSize()) {
            val center = Offset(size.width / 2f, size.height / 2f)
            drawCircle(accent.copy(alpha = 0.22f), radius = size.minDimension * 0.22f, center = center + knob)
            drawCircle(accent, radius = size.minDimension * 0.14f, center = center + knob)
        }
        Text(label, style = MaterialTheme.typography.labelMedium, color = labelColor)
    }
}
