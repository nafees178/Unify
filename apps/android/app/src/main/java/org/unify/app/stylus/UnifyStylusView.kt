package org.unify.app.stylus

import android.view.MotionEvent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInteropFilter
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp

data class StylusPoint(
    val normX: Float,
    val normY: Float,
    val pressure: Float,
    val tiltRad: Float,
    val isEraser: Boolean,
    val contact: Boolean = true,
    val hover: Boolean = false,
)

private data class InkStroke(
    val points: List<Offset>,
    val isEraser: Boolean,
    val avgPressure: Float,
)

/**
 * Polished M22 Windows Ink drawing surface with smooth connected stroke paths,
 * live pressure indicator, hover dot, Undo/Clear controls, and contact-release signaling.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun UnifyStylusPad(
    modifier: Modifier = Modifier,
    onSample: (StylusPoint) -> Unit,
) {
    val strokes = remember { mutableStateListOf<InkStroke>() }
    var currentPts by remember { mutableStateOf<List<Offset>>(emptyList()) }
    var currentEraser by remember { mutableStateOf(false) }
    var livePressure by remember { mutableFloatStateOf(0f) }
    var hoverPos by remember { mutableStateOf<Offset?>(null) }
    var canvasSize by remember { mutableStateOf(IntSize(1, 1)) }
    var lastSendMs by remember { mutableIntStateOf(0) }

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        // Live pressure bar + Clear / Undo controls
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    if (currentEraser) "Eraser · ${(livePressure * 100).toInt()}%" else "Pressure · ${(livePressure * 100).toInt()}%",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                LinearProgressIndicator(
                    progress = { livePressure.coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                    color = if (currentEraser) Color(0xFFFF6B6B) else Color(0xFF818CF8),
                    trackColor = Color(0xFF252B36),
                )
            }
            OutlinedButton(
                enabled = strokes.isNotEmpty(),
                onClick = { if (strokes.isNotEmpty()) strokes.removeAt(strokes.lastIndex) },
            ) { Text("Undo") }
            OutlinedButton(
                enabled = strokes.isNotEmpty() || currentPts.isNotEmpty(),
                onClick = { strokes.clear(); currentPts = emptyList() },
            ) { Text("Clear") }
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(340.dp)
                .clip(RoundedCornerShape(18.dp))
                .background(Color(0xFF151922))
                .border(1.dp, Color(0xFF343B4B), RoundedCornerShape(18.dp)),
        ) {
            Canvas(
                modifier = Modifier
                    .fillMaxSize()
                    .onSizeChanged { if (it.width > 0 && it.height > 0) canvasSize = it }
                    .pointerInteropFilter { event ->
                        val nx = (event.x / canvasSize.width.toFloat()).coerceIn(0f, 1f)
                        val ny = (event.y / canvasSize.height.toFloat()).coerceIn(0f, 1f)
                        val pressure = event.pressure.coerceIn(0f, 1f)
                        val isEraser = event.getToolType(0) == MotionEvent.TOOL_TYPE_ERASER
                        val tilt = event.getAxisValue(MotionEvent.AXIS_TILT)
                        val now = (event.eventTime and 0x7FFF_FFFFL).toInt()
                        when (event.actionMasked) {
                            MotionEvent.ACTION_DOWN -> {
                                hoverPos = null
                                currentEraser = isEraser
                                livePressure = pressure
                                currentPts = listOf(Offset(nx, ny))
                                lastSendMs = now
                                onSample(StylusPoint(nx, ny, pressure, tilt, isEraser, contact = true, hover = false))
                            }
                            MotionEvent.ACTION_MOVE -> {
                                livePressure = pressure
                                currentPts = currentPts + Offset(nx, ny)
                                if (now - lastSendMs >= 10) {
                                    lastSendMs = now
                                    onSample(StylusPoint(nx, ny, pressure, tilt, isEraser, contact = true, hover = false))
                                }
                            }
                            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                                if (currentPts.isNotEmpty()) {
                                    strokes.add(InkStroke(currentPts, currentEraser, pressure.coerceAtLeast(0.25f)))
                                    if (strokes.size > 80) strokes.removeAt(0)
                                }
                                currentPts = emptyList()
                                livePressure = 0f
                                onSample(StylusPoint(nx, ny, 0f, tilt, isEraser, contact = false, hover = false))
                            }
                            MotionEvent.ACTION_HOVER_MOVE, MotionEvent.ACTION_HOVER_ENTER -> {
                                hoverPos = Offset(nx, ny)
                                if (now - lastSendMs >= 20) {
                                    lastSendMs = now
                                    onSample(StylusPoint(nx, ny, 0f, tilt, isEraser, contact = false, hover = true))
                                }
                            }
                            MotionEvent.ACTION_HOVER_EXIT -> hoverPos = null
                        }
                        true
                    },
            ) {
                // Subtle tablet guide grid
                val step = 36.dp.toPx()
                var gx = step
                while (gx < size.width) {
                    drawLine(Color(0xFF232836), Offset(gx, 0f), Offset(gx, size.height), strokeWidth = 1f)
                    gx += step
                }
                var gy = step
                while (gy < size.height) {
                    drawLine(Color(0xFF232836), Offset(0f, gy), Offset(size.width, gy), strokeWidth = 1f)
                    gy += step
                }
                // Draw finished strokes as smooth paths
                fun renderPath(pts: List<Offset>, eraser: Boolean, pressure: Float) {
                    if (pts.isEmpty()) return
                    val color = if (eraser) Color(0xFFFF6B6B) else Color(0xFFA5B4FC)
                    if (pts.size == 1) {
                        drawCircle(color, (4f + pressure * 6f), Offset(pts[0].x * size.width, pts[0].y * size.height))
                        return
                    }
                    val path = Path().apply {
                        moveTo(pts[0].x * size.width, pts[0].y * size.height)
                        for (i in 1 until pts.size) {
                            lineTo(pts[i].x * size.width, pts[i].y * size.height)
                        }
                    }
                    drawPath(
                        path = path,
                        color = color,
                        style = Stroke(
                            width = (3f + pressure * 7f).dp.toPx().coerceAtMost(16f),
                            cap = StrokeCap.Round,
                            join = StrokeJoin.Round,
                        ),
                    )
                }
                strokes.forEach { s -> renderPath(s.points, s.isEraser, s.avgPressure) }
                renderPath(currentPts, currentEraser, livePressure)
                hoverPos?.let { hp ->
                    drawCircle(Color(0xFF818CF8).copy(alpha = 0.65f), 8.dp.toPx(), Offset(hp.x * size.width, hp.y * size.height), style = Stroke(2f))
                }
            }
            if (strokes.isEmpty() && currentPts.isEmpty()) {
                Text(
                    "Draw here with your stylus or finger",
                    style = MaterialTheme.typography.bodySmall,
                    color = Color(0xFF6B7280),
                    modifier = Modifier.align(Alignment.Center),
                )
            }
        }
    }
}
