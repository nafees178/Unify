package org.unify.app.stylus

import android.view.MotionEvent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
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
)

/**
 * Real M22 drawing surface reading hardware MotionEvent pressure, tilt, and eraser axes
 * normalized against actual measured canvas bounds.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun UnifyStylusPad(
    modifier: Modifier = Modifier,
    onSample: (StylusPoint) -> Unit,
) {
    val strokes = remember { mutableStateListOf<StylusPoint>() }
    var canvasSize by remember { mutableStateOf(IntSize(1, 1)) }

    Canvas(
        modifier = modifier
            .fillMaxWidth()
            .height(180.dp)
            .background(Color(0xFF171A21))
            .onSizeChanged { if (it.width > 0 && it.height > 0) canvasSize = it }
            .pointerInteropFilter { event ->
                if (event.actionMasked == MotionEvent.ACTION_MOVE || event.actionMasked == MotionEvent.ACTION_DOWN) {
                    val sample = StylusPoint(
                        normX = (event.x / canvasSize.width.toFloat()).coerceIn(0f, 1f),
                        normY = (event.y / canvasSize.height.toFloat()).coerceIn(0f, 1f),
                        pressure = event.pressure.coerceIn(0f, 1f),
                        tiltRad = event.getAxisValue(MotionEvent.AXIS_TILT),
                        isEraser = event.getToolType(0) == MotionEvent.TOOL_TYPE_ERASER,
                    )
                    if (strokes.size > 500) strokes.removeAt(0)
                    strokes.add(sample)
                    onSample(sample)
                }
                true
            },
    ) {
        strokes.forEach { pt ->
            val color = if (pt.isEraser) Color(0xFFFF4D4F) else Color(0xFF4C8DFF)
            val radius = (3f + pt.pressure * 8f).coerceAtMost(14f)
            drawCircle(
                color = color,
                radius = radius,
                center = Offset(pt.normX * size.width, pt.normY * size.height),
            )
        }
    }
}
