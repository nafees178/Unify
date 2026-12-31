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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SliderDefaults
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.LaunchedEffect
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject
import org.unify.app.ui.theme.UnifyColors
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
) {
    val scope = rememberCoroutineScope()
    val peerId = peer?.optString("peer_id").orEmpty()
    val peerName = peer?.optString("name")?.takeIf { it.isNotBlank() } ?: "No PC connected"
    val online = peer?.optBoolean("online") == true
    val rtt = if (peer != null && peer.has("rtt_ms") && !peer.isNull("rtt_ms")) "${peer.optInt("rtt_ms")} ms" else null
    var tab by remember { mutableIntStateOf(initialTab) }
    var sensitivity by remember { mutableFloatStateOf(0.65f) }
    var statusText by remember { mutableStateOf("") }
    var typedText by remember { mutableStateOf("") }
    val haptic = LocalHapticFeedback.current
    // Coalesce high-frequency drag deltas into a single 60 Hz TLS sender loop (eliminates lag).
    val pendingDx = remember { AtomicInteger(0) }
    val pendingDy = remember { AtomicInteger(0) }

    LaunchedEffect(peerId, online) {
        if (!online || peerId.isEmpty()) return@LaunchedEffect
        while (isActive) {
            val dx = pendingDx.getAndSet(0)
            val dy = pendingDy.getAndSet(0)
            if (dx != 0 || dy != 0) {
                val res = kotlinx.coroutines.withContext(Dispatchers.IO) {
                    UnifyCoreBridge.nativeSendPeerInput(peerId, "move", dx, dy)
                }
                if (res.startsWith("error:")) statusText = res.removePrefix("error:")
            }
            delay(16)
        }
    }

    fun send(action: String, dx: Int = 0, dy: Int = 0) {
        if (!online || peerId.isEmpty()) {
            statusText = "Connect a paired PC first."
            return
        }
        scope.launch(Dispatchers.IO) {
            val res = UnifyCoreBridge.nativeSendPeerInput(peerId, action, dx, dy)
            if (res.startsWith("error:")) {
                statusText = res.removePrefix("error:")
            }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background),
    ) {
        UnifyBackBar("Control", onBack, UnifyIcon.Settings, null)
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("Remote control", style = MaterialTheme.typography.headlineLarge)
            Text("Use your phone as a trackpad.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)

            UnifyStatusBanner(
                icon = UnifyIcon.Desktop,
                title = peerName,
                subtitle = if (online) "Connected${rtt?.let { " · $it" } ?: ""}" else "Offline — enable Allow Control on your PC",
                positive = online,
            )

            UnifySegmentedTabs(listOf("Touchpad", "Keyboard", "Gamepad"), tab) { tab = it }

            if (statusText.isNotEmpty()) {
                Text(statusText, style = MaterialTheme.typography.labelMedium, color = UnifyColors.Warning)
            }

            when (tab) {
                0 -> {
                    val scale = 0.6f + sensitivity * 1.8f
                    // Dotted trackpad surface matching mockup
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(250.dp)
                            .clip(RoundedCornerShape(20.dp))
                            .background(Color(0xFF191E28))
                            .border(1.dp, Color(0xFF343B4B), RoundedCornerShape(20.dp))
                            .pointerInput(peerId, online, scale) {
                                detectTapGestures(
                                    onTap = { send("left_click") },
                                    onDoubleTap = { send("left_click"); send("left_click") },
                                    onLongPress = { send("right_click") },
                                )
                            }
                            .pointerInput(peerId, online, scale) {
                                detectDragGestures { change, dragAmount ->
                                    change.consume()
                                    val dx = (dragAmount.x * scale).roundToInt()
                                    val dy = (dragAmount.y * scale).roundToInt()
                                    if (dx != 0 || dy != 0) {
                                        pendingDx.addAndGet(dx)
                                        pendingDy.addAndGet(dy)
                                    }
                                }
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        Canvas(Modifier.fillMaxSize()) {
                            val step = 18.dp.toPx()
                            var x = step
                            while (x < size.width) {
                                var y = step
                                while (y < size.height) {
                                    drawCircle(Color(0xFF3B4154), 1.4.dp.toPx(), Offset(x, y))
                                    y += step
                                }
                                x += step
                            }
                        }
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            UnifyGlyph(UnifyIcon.Touch, MaterialTheme.colorScheme.onSurfaceVariant, 34.dp)
                            Spacer(Modifier.height(8.dp))
                            Text("Swipe to move cursor", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Text("Tap to click · Hold for right click", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f))
                        }
                    }

                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = { send("left_click") }, modifier = Modifier.weight(1f)) { Text("Left click") }
                        OutlinedButton(onClick = { send("right_click") }, modifier = Modifier.weight(1f)) { Text("Right click") }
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
                            thumbColor = MaterialTheme.colorScheme.primary,
                            activeTrackColor = MaterialTheme.colorScheme.primary,
                            inactiveTrackColor = Color(0xFF2B3140),
                        ),
                        thumb = {
                            Box(
                                Modifier
                                    .size(16.dp)
                                    .clip(CircleShape)
                                    .background(Color(0xFFC8C9FF)),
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
                        "Full dual-stick controller layout sending authenticated commands over PeerRuntime. Install ViGEmBus on Windows for Xbox 360 / DS4 game emulation.",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    // Shoulder & trigger row
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:q") }, Modifier.weight(1f)) { Text("LT") }
                        OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:1") }, Modifier.weight(1f)) { Text("LB") }
                        OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:2") }, Modifier.weight(1f)) { Text("RB") }
                        OutlinedButton({ haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); send("key:e") }, Modifier.weight(1f)) { Text("RT") }
                    }
                    // D-Pad + Face buttons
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
                    // Dual analog sticks with drag-to-steer & return-to-center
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
                    // Select / Home / Start
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton({ send("key:tab") }, Modifier.weight(1f)) { Text("Select") }
                        OutlinedButton({ send("key:esc") }, Modifier.weight(1f)) { Text("Home") }
                        OutlinedButton({ send("key:enter") }, Modifier.weight(1f)) { Text("Start") }
                    }
                }
            }

            // End control session button matching mockup
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(Color(0xFF2D1E23))
                    .border(1.dp, Color(0xFF6B3E42), RoundedCornerShape(12.dp))
                    .clickable {
                        send("release_all")
                        onBack()
                    }
                    .padding(vertical = 13.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text("End control session", color = Color(0xFFF3B4B4), fontWeight = FontWeight.SemiBold)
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
    Box(
        modifier = Modifier
            .size(radiusDp * 2)
            .clip(CircleShape)
            .background(Color(0xFF1A1F28))
            .border(1.5.dp, Color(0xFF3A4254), CircleShape)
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
            drawCircle(Color(0xFF818CF8).copy(alpha = 0.25f), radius = size.minDimension * 0.22f, center = center + knob)
            drawCircle(Color(0xFFC8C9FF), radius = size.minDimension * 0.14f, center = center + knob)
        }
        Text(label, style = MaterialTheme.typography.labelSmall, color = Color(0xFF9CA3AF))
    }
}
