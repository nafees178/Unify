package org.unify.app.ui.redesign

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** Crisp 1.7-stroke vector icons matching the Unify Android concept design system. */
enum class UnifyIcon {
    Logo, Home, Devices, Activity, Tools, Settings,
    Qr, Bell, Search, Plus, Back, ChevronRight, More, Check, Close, Stop,
    Desktop, Tablet, Phone,
    Files, Gallery, Clipboard, Sync, Find, Handoff, Inbox, Scanner,
    Control, Display, Mirror, Stylus, Keyboard, Gamepad,
    Camera, Mic, Audio, Media, Automation, Lock, Wifi, Sun, Calls, Touch,
    Warning, Refresh, Link, Info, ShieldCheck,
}

@Composable
fun UnifyGlyph(
    icon: UnifyIcon,
    tint: Color,
    size: Dp = 20.dp,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier = modifier.size(size)) {
        val w = this.size.width
        val h = this.size.height
        val s = minOf(w, h) / 24f
        val stroke = Stroke(width = 1.75f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
        drawGlyph(icon, tint, s, stroke)
    }
}

private fun DrawScope.drawGlyph(icon: UnifyIcon, c: Color, s: Float, st: Stroke) {
    fun p(x: Float, y: Float) = Offset(x * s, y * s)
    fun sz(w: Float, h: Float) = Size(w * s, h * s)
    fun r(x: Float) = CornerRadius(x * s, x * s)

    when (icon) {
        UnifyIcon.Logo -> {
            rotate(degrees = -40f, pivot = p(12f, 12f)) {
                drawOval(c, topLeft = p(2f, 7f), size = sz(20f, 10f), style = st)
            }
            rotate(degrees = 40f, pivot = p(12f, 12f)) {
                drawOval(c, topLeft = p(2f, 7f), size = sz(20f, 10f), style = st)
            }
            drawCircle(c, radius = 1.8f * s, center = p(12f, 12f))
        }
        UnifyIcon.Home -> {
            val path = Path().apply {
                moveTo(3f * s, 10.5f * s); lineTo(12f * s, 3f * s); lineTo(21f * s, 10.5f * s)
                lineTo(21f * s, 20f * s); lineTo(3f * s, 20f * s); close()
            }
            drawPath(path, c, style = st)
            drawRoundRect(c, p(9.5f, 13.5f), sz(5f, 6.5f), r(1f), style = st)
        }
        UnifyIcon.Devices, UnifyIcon.Tablet -> {
            drawRoundRect(c, p(4f, 2f), sz(16f, 20f), r(3f), style = st)
            drawLine(c, p(10f, 19f), p(14f, 19f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Phone -> {
            drawRoundRect(c, p(6f, 2f), sz(12f, 20f), r(3f), style = st)
            drawLine(c, p(10.5f, 18.5f), p(13.5f, 18.5f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Desktop, UnifyIcon.Display -> {
            drawRoundRect(c, p(2f, 3f), sz(20f, 14f), r(2.2f), style = st)
            drawLine(c, p(12f, 17f), p(12f, 21f), st.width, StrokeCap.Round)
            drawLine(c, p(7f, 21f), p(17f, 21f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Activity -> {
            val path = Path().apply {
                moveTo(2f * s, 12f * s); lineTo(6.5f * s, 12f * s); lineTo(9.5f * s, 4f * s)
                lineTo(14f * s, 20f * s); lineTo(17f * s, 12f * s); lineTo(22f * s, 12f * s)
            }
            drawPath(path, c, style = st)
        }
        UnifyIcon.Tools -> {
            drawRoundRect(c, p(3f, 3f), sz(7.5f, 7.5f), r(2f), style = st)
            drawRoundRect(c, p(13.5f, 3f), sz(7.5f, 7.5f), r(2f), style = st)
            drawRoundRect(c, p(3f, 13.5f), sz(7.5f, 7.5f), r(2f), style = st)
            drawRoundRect(c, p(13.5f, 13.5f), sz(7.5f, 7.5f), r(2f), style = st)
        }
        UnifyIcon.Settings -> {
            drawCircle(c, 3.2f * s, p(12f, 12f), style = st)
            drawCircle(c, 8.2f * s, p(12f, 12f), style = st)
            drawLine(c, p(12f, 1.8f), p(12f, 4f), st.width, StrokeCap.Round)
            drawLine(c, p(12f, 20f), p(12f, 22.2f), st.width, StrokeCap.Round)
            drawLine(c, p(1.8f, 12f), p(4f, 12f), st.width, StrokeCap.Round)
            drawLine(c, p(20f, 12f), p(22.2f, 12f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Qr -> {
            drawRoundRect(c, p(3f, 3f), sz(6.5f, 6.5f), r(1f), style = st)
            drawRoundRect(c, p(14.5f, 3f), sz(6.5f, 6.5f), r(1f), style = st)
            drawRoundRect(c, p(3f, 14.5f), sz(6.5f, 6.5f), r(1f), style = st)
            drawRect(c, p(14.5f, 14.5f), sz(3f, 3f))
            drawRect(c, p(18f, 18f), sz(3f, 3f))
            drawLine(c, p(18f, 14.5f), p(21f, 14.5f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Bell, UnifyIcon.Find -> {
            val path = Path().apply {
                moveTo(5f * s, 16f * s); lineTo(5f * s, 10f * s)
                cubicTo(5f * s, 5.5f * s, 8.2f * s, 3f * s, 12f * s, 3f * s)
                cubicTo(15.8f * s, 3f * s, 19f * s, 5.5f * s, 19f * s, 10f * s)
                lineTo(19f * s, 16f * s); lineTo(21f * s, 18f * s); lineTo(3f * s, 18f * s); close()
            }
            drawPath(path, c, style = st)
            drawLine(c, p(10f, 21f), p(14f, 21f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Search -> {
            drawCircle(c, 6.2f * s, p(10.5f, 10.5f), style = st)
            drawLine(c, p(15.3f, 15.3f), p(20.5f, 20.5f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Plus -> {
            drawLine(c, p(12f, 5f), p(12f, 19f), st.width, StrokeCap.Round)
            drawLine(c, p(5f, 12f), p(19f, 12f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Back -> {
            val path = Path().apply {
                moveTo(14f * s, 6f * s); lineTo(7.5f * s, 12f * s); lineTo(14f * s, 18f * s)
            }
            drawPath(path, c, style = st)
            drawLine(c, p(8f, 12f), p(20f, 12f), st.width, StrokeCap.Round)
        }
        UnifyIcon.ChevronRight -> {
            val path = Path().apply {
                moveTo(9f * s, 6f * s); lineTo(15.5f * s, 12f * s); lineTo(9f * s, 18f * s)
            }
            drawPath(path, c, style = st)
        }
        UnifyIcon.More -> {
            drawCircle(c, 1.4f * s, p(6f, 12f))
            drawCircle(c, 1.4f * s, p(12f, 12f))
            drawCircle(c, 1.4f * s, p(18f, 12f))
        }
        UnifyIcon.Check -> {
            val path = Path().apply {
                moveTo(4.5f * s, 12.5f * s); lineTo(9.5f * s, 17.5f * s); lineTo(19.5f * s, 7f * s)
            }
            drawPath(path, c, style = st)
        }
        UnifyIcon.Close -> {
            drawLine(c, p(6f, 6f), p(18f, 18f), st.width, StrokeCap.Round)
            drawLine(c, p(18f, 6f), p(6f, 18f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Stop -> {
            drawRoundRect(c, p(6f, 6f), sz(12f, 12f), r(2f), style = st)
        }
        UnifyIcon.Files -> {
            val path = Path().apply {
                moveTo(3f * s, 6f * s); lineTo(9.5f * s, 6f * s); lineTo(11.5f * s, 9f * s)
                lineTo(21f * s, 9f * s); lineTo(21f * s, 19.5f * s); lineTo(3f * s, 19.5f * s); close()
            }
            drawPath(path, c, style = st)
        }
        UnifyIcon.Gallery -> {
            drawRoundRect(c, p(3f, 3f), sz(18f, 18f), r(3f), style = st)
            drawCircle(c, 2f * s, p(8.5f, 8.5f), style = st)
            val path = Path().apply {
                moveTo(3.5f * s, 17.5f * s); lineTo(9f * s, 12f * s); lineTo(13f * s, 16f * s)
                lineTo(16f * s, 13f * s); lineTo(20.5f * s, 18f * s)
            }
            drawPath(path, c, style = st)
        }
        UnifyIcon.Clipboard -> {
            drawRoundRect(c, p(5f, 5f), sz(14f, 17f), r(2.2f), style = st)
            drawRoundRect(c, p(8.5f, 2.5f), sz(7f, 4.5f), r(1f), style = st)
            drawLine(c, p(9f, 12f), p(15f, 12f), st.width, StrokeCap.Round)
            drawLine(c, p(9f, 16f), p(14f, 16f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Sync, UnifyIcon.Refresh -> {
            drawArc(c, 200f, 140f, false, p(4f, 4f), sz(16f, 16f), style = st)
            drawArc(c, 20f, 140f, false, p(4f, 4f), sz(16f, 16f), style = st)
            drawLine(c, p(18f, 4f), p(20f, 8f), st.width, StrokeCap.Round)
            drawLine(c, p(4f, 16f), p(6f, 20f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Handoff -> {
            val path = Path().apply {
                moveTo(3f * s, 4f * s); lineTo(21f * s, 12f * s); lineTo(3f * s, 20f * s)
                lineTo(6.8f * s, 12f * s); close()
            }
            drawPath(path, c, style = st)
            drawLine(c, p(7f, 12f), p(18f, 12f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Inbox -> {
            drawRoundRect(c, p(3f, 4f), sz(18f, 16f), r(2.5f), style = st)
            val path = Path().apply {
                moveTo(3f * s, 13f * s); lineTo(8.5f * s, 13f * s); lineTo(10f * s, 16f * s)
                lineTo(14f * s, 16f * s); lineTo(15.5f * s, 13f * s); lineTo(21f * s, 13f * s)
            }
            drawPath(path, c, style = st)
        }
        UnifyIcon.Scanner -> {
            drawRoundRect(c, p(4f, 3f), sz(16f, 18f), r(2.2f), style = st)
            drawLine(c, p(8f, 8f), p(16f, 8f), st.width, StrokeCap.Round)
            drawLine(c, p(8f, 12f), p(16f, 12f), st.width, StrokeCap.Round)
            drawLine(c, p(8f, 16f), p(13f, 16f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Control -> {
            drawRoundRect(c, p(6f, 2f), sz(12f, 20f), r(6f), style = st)
            drawLine(c, p(12f, 2f), p(12f, 9f), st.width, StrokeCap.Round)
            drawLine(c, p(6f, 9f), p(18f, 9f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Mirror -> {
            drawLine(c, p(3f, 8f), p(3f, 3f), st.width, StrokeCap.Round)
            drawLine(c, p(3f, 3f), p(8f, 3f), st.width, StrokeCap.Round)
            drawLine(c, p(16f, 3f), p(21f, 3f), st.width, StrokeCap.Round)
            drawLine(c, p(21f, 3f), p(21f, 8f), st.width, StrokeCap.Round)
            drawLine(c, p(21f, 16f), p(21f, 21f), st.width, StrokeCap.Round)
            drawLine(c, p(21f, 21f), p(16f, 21f), st.width, StrokeCap.Round)
            drawLine(c, p(8f, 21f), p(3f, 21f), st.width, StrokeCap.Round)
            drawLine(c, p(3f, 21f), p(3f, 16f), st.width, StrokeCap.Round)
            drawLine(c, p(4f, 12f), p(20f, 12f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Stylus -> {
            val path = Path().apply {
                moveTo(4f * s, 20f * s); lineTo(5.8f * s, 13.5f * s); lineTo(16.5f * s, 3f * s)
                lineTo(21f * s, 7.5f * s); lineTo(10.5f * s, 18.2f * s); close()
            }
            drawPath(path, c, style = st)
            drawLine(c, p(14f, 5.5f), p(18.5f, 10f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Keyboard -> {
            drawRoundRect(c, p(2f, 5f), sz(20f, 14f), r(2.5f), style = st)
            drawLine(c, p(6f, 10f), p(18f, 10f), st.width, StrokeCap.Round)
            drawLine(c, p(7.5f, 15f), p(16.5f, 15f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Gamepad -> {
            drawRoundRect(c, p(2.5f, 7f), sz(19f, 10f), r(5f), style = st)
            drawLine(c, p(6.5f, 12f), p(10.5f, 12f), st.width, StrokeCap.Round)
            drawLine(c, p(8.5f, 10f), p(8.5f, 14f), st.width, StrokeCap.Round)
            drawCircle(c, 1.1f * s, p(16f, 11f))
            drawCircle(c, 1.1f * s, p(18.2f, 13f))
        }
        UnifyIcon.Camera -> {
            val path = Path().apply {
                moveTo(3f * s, 7f * s); lineTo(7f * s, 7f * s); lineTo(9f * s, 4f * s)
                lineTo(15f * s, 4f * s); lineTo(17f * s, 7f * s); lineTo(21f * s, 7f * s)
                lineTo(21f * s, 20f * s); lineTo(3f * s, 20f * s); close()
            }
            drawPath(path, c, style = st)
            drawCircle(c, 3.8f * s, p(12f, 13.5f), style = st)
        }
        UnifyIcon.Mic -> {
            drawRoundRect(c, p(9f, 2.5f), sz(6f, 11f), r(3f), style = st)
            drawArc(c, 0f, 180f, false, p(5f, 6f), sz(14f, 11.5f), style = st)
            drawLine(c, p(12f, 17.5f), p(12f, 21.5f), st.width, StrokeCap.Round)
            drawLine(c, p(8.5f, 21.5f), p(15.5f, 21.5f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Audio -> {
            drawArc(c, 180f, 180f, false, p(3.5f, 4f), sz(17f, 16f), style = st)
            drawRoundRect(c, p(3f, 12f), sz(4.5f, 7.5f), r(2f), style = st)
            drawRoundRect(c, p(16.5f, 12f), sz(4.5f, 7.5f), r(2f), style = st)
        }
        UnifyIcon.Media -> {
            drawLine(c, p(9f, 18f), p(9f, 6f), st.width, StrokeCap.Round)
            drawLine(c, p(9f, 6f), p(20f, 4f), st.width, StrokeCap.Round)
            drawLine(c, p(20f, 4f), p(20f, 15.5f), st.width, StrokeCap.Round)
            drawCircle(c, 2.8f * s, p(6.5f, 18f), style = st)
            drawCircle(c, 2.8f * s, p(17.5f, 15.5f), style = st)
        }
        UnifyIcon.Automation -> {
            drawRoundRect(c, p(8.5f, 2.5f), sz(7f, 5f), r(1.2f), style = st)
            drawRoundRect(c, p(2.5f, 16.5f), sz(7f, 5f), r(1.2f), style = st)
            drawRoundRect(c, p(14.5f, 16.5f), sz(7f, 5f), r(1.2f), style = st)
            drawLine(c, p(12f, 7.5f), p(12f, 12f), st.width, StrokeCap.Round)
            drawLine(c, p(6f, 12f), p(18f, 12f), st.width, StrokeCap.Round)
            drawLine(c, p(6f, 12f), p(6f, 16.5f), st.width, StrokeCap.Round)
            drawLine(c, p(18f, 12f), p(18f, 16.5f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Lock -> {
            drawRoundRect(c, p(4f, 10.5f), sz(16f, 11f), r(2.5f), style = st)
            drawArc(c, 180f, 180f, false, p(7.5f, 3.5f), sz(9f, 12f), style = st)
        }
        UnifyIcon.Wifi -> {
            drawArc(c, 225f, 90f, false, p(1f, 5f), sz(22f, 18f), style = st)
            drawArc(c, 225f, 90f, false, p(5f, 9.5f), sz(14f, 13f), style = st)
            drawCircle(c, 1.4f * s, p(12f, 18.5f))
        }
        UnifyIcon.Sun -> {
            drawCircle(c, 4f * s, p(12f, 12f), style = st)
            for (angle in listOf(0f, 45f, 90f, 135f, 180f, 225f, 270f, 315f)) {
                rotate(angle, pivot = p(12f, 12f)) {
                    drawLine(c, p(12f, 2.5f), p(12f, 5f), st.width, StrokeCap.Round)
                }
            }
        }
        UnifyIcon.Calls -> {
            val path = Path().apply {
                moveTo(5f * s, 4f * s); lineTo(9f * s, 4f * s); lineTo(10.5f * s, 8.5f * s)
                lineTo(8.5f * s, 10.5f * s); cubicTo(10f * s, 13.5f * s, 10.5f * s, 14f * s, 13.5f * s, 15.5f * s)
                lineTo(15.5f * s, 13.5f * s); lineTo(20f * s, 15f * s); lineTo(20f * s, 19f * s)
                cubicTo(14f * s, 21f * s, 3f * s, 10f * s, 5f * s, 4f * s)
            }
            drawPath(path, c, style = st)
        }
        UnifyIcon.Touch -> {
            drawCircle(c, 3.2f * s, p(12f, 9f), style = st)
            drawArc(c, 200f, 140f, false, p(6f, 3f), sz(12f, 12f), style = st)
            drawLine(c, p(12f, 12.2f), p(12f, 20f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Warning -> {
            val path = Path().apply {
                moveTo(12f * s, 3.5f * s); lineTo(21f * s, 19.5f * s); lineTo(3f * s, 19.5f * s); close()
            }
            drawPath(path, c, style = st)
            drawLine(c, p(12f, 9.5f), p(12f, 14f), st.width, StrokeCap.Round)
            drawCircle(c, 1f * s, p(12f, 16.8f))
        }
        UnifyIcon.Link -> {
            drawRoundRect(c, p(3f, 8.5f), sz(9f, 7f), r(3.5f), style = st)
            drawRoundRect(c, p(12f, 8.5f), sz(9f, 7f), r(3.5f), style = st)
            drawLine(c, p(9f, 12f), p(15f, 12f), st.width, StrokeCap.Round)
        }
        UnifyIcon.Info -> {
            drawCircle(c, 9f * s, p(12f, 12f), style = st)
            drawLine(c, p(12f, 11f), p(12f, 16.5f), st.width, StrokeCap.Round)
            drawCircle(c, 1f * s, p(12f, 7.6f))
        }
        UnifyIcon.ShieldCheck -> {
            val path = Path().apply {
                moveTo(12f * s, 2.5f * s)
                lineTo(20f * s, 6f * s)
                lineTo(20f * s, 12.2f * s)
                cubicTo(20f * s, 16.8f * s, 16.6f * s, 20.1f * s, 12f * s, 21.8f * s)
                cubicTo(7.4f * s, 20.1f * s, 4f * s, 16.8f * s, 4f * s, 12.2f * s)
                lineTo(4f * s, 6f * s)
                close()
            }
            drawPath(path, c, style = st)
            val tick = Path().apply {
                moveTo(8.5f * s, 12.3f * s); lineTo(11f * s, 14.8f * s); lineTo(15.8f * s, 9.6f * s)
            }
            drawPath(tick, c, style = st)
        }
    }
}
