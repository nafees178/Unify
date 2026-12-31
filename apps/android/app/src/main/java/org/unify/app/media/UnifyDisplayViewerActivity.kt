package org.unify.app.media

import android.app.Activity
import android.graphics.Color
import android.media.MediaCodec
import android.media.MediaFormat
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject
import org.unify.bridge.UnifyCoreBridge
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Fullscreen hardware-accelerated H.264 receiver for Windows Extended Display
 * (`windows_display`) with explicit lifecycle states, receiver-ready handshake,
 * pre-first-frame failure detection, startup deadline, and touch/stylus return channel.
 */
class UnifyDisplayViewerActivity : Activity(), SurfaceHolder.Callback {
    private enum class ViewerPhase { PENDING, STARTING, BUFFERING, ACTIVE, FAILED, STOPPED }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    @Volatile private var sessionId: String = ""
    @Volatile private var peerId: String = ""
    @Volatile private var decoder: MediaCodec? = null
    @Volatile private var phase: ViewerPhase = ViewerPhase.PENDING
    @Volatile private var stopped = false
    @Volatile private var lastSurfaceHolder: SurfaceHolder? = null
    @Volatile private var targetW: Int = 1920
    @Volatile private var targetH: Int = 1080
    private lateinit var surfaceView: SurfaceView
    private lateinit var statusLabel: TextView
    private lateinit var errorPanel: LinearLayout
    private lateinit var errorText: TextView
    private var framesReceived = 0L
    private var framesDecoded = 0L
    private var framesRendered = 0L

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        sessionId = intent.getStringExtra(EXTRA_SESSION_ID).orEmpty()
        peerId = intent.getStringExtra(EXTRA_PEER_ID).orEmpty()
        targetW = intent.getIntExtra(EXTRA_WIDTH, 1920).coerceIn(320, 3840)
        targetH = intent.getIntExtra(EXTRA_HEIGHT, 1080).coerceIn(240, 2160)

        val root = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }
        surfaceView = SurfaceView(this)
        surfaceView.holder.addCallback(this)
        surfaceView.setOnTouchListener { view, event ->
            handleTouchOrStylus(view.width.coerceAtLeast(1), view.height.coerceAtLeast(1), event)
            true
        }
        root.addView(
            surfaceView,
            FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT),
        )

        val hud = FrameLayout(this).apply { setPadding(28, 28, 28, 28) }
        statusLabel = TextView(this).apply {
            text = "Connecting to PC extended display…"
            setTextColor(Color.WHITE)
            setBackgroundColor(0xB3101318.toInt())
            setPadding(24, 12, 24, 12)
        }
        hud.addView(
            statusLabel,
            FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.TOP or Gravity.START),
        )
        val stopBtn = Button(this).apply {
            text = "Stop"
            setTextColor(Color.WHITE)
            setBackgroundColor(0xCCDC2626.toInt())
            setOnClickListener { finishAndStop() }
        }
        hud.addView(
            stopBtn,
            FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.TOP or Gravity.END),
        )

        errorPanel = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            visibility = View.GONE
            setBackgroundColor(0xE6101318.toInt())
            setPadding(40, 32, 40, 32)
        }
        errorText = TextView(this).apply {
            setTextColor(Color.WHITE)
            textSize = 15f
            gravity = Gravity.CENTER
        }
        errorPanel.addView(errorText)
        val actions = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
            setPadding(0, 24, 0, 0)
        }
        val retryBtn = Button(this).apply {
            text = "Retry"
            setOnClickListener {
                errorPanel.visibility = View.GONE
                lastSurfaceHolder?.let { startDecoderLoop(it, targetW, targetH) }
            }
        }
        val closeBtn = Button(this).apply {
            text = "Close"
            setOnClickListener { finishAndStop() }
        }
        actions.addView(retryBtn)
        actions.addView(closeBtn)
        errorPanel.addView(actions)

        hud.addView(
            errorPanel,
            FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER),
        )
        root.addView(hud)
        setContentView(root)
    }

    private fun updateHud(newPhase: ViewerPhase, message: String) {
        phase = newPhase
        runOnUiThread {
            statusLabel.text = message
            if (newPhase == ViewerPhase.FAILED) {
                errorText.text = message
                errorPanel.visibility = View.VISIBLE
            }
        }
    }

    private fun handleTouchOrStylus(width: Int, height: Int, event: MotionEvent) {
        if (peerId.isEmpty() || phase != ViewerPhase.ACTIVE) return
        val x = (event.x / width.toFloat()).coerceIn(0f, 1f)
        val y = (event.y / height.toFloat()).coerceIn(0f, 1f)
        val tool = event.getToolType(0)
        val isStylus = tool == MotionEvent.TOOL_TYPE_STYLUS || tool == MotionEvent.TOOL_TYPE_ERASER
        val action = event.actionMasked
        val contact = action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_MOVE
        val hover = action == MotionEvent.ACTION_HOVER_MOVE || action == MotionEvent.ACTION_HOVER_ENTER
        val pressure = event.pressure.coerceIn(0f, 1f)
        val tiltRad = event.getAxisValue(MotionEvent.AXIS_TILT)
        val orientRad = event.getAxisValue(MotionEvent.AXIS_ORIENTATION)
        val tiltDeg = Math.toDegrees(tiltRad.toDouble())
        val tiltX = (Math.sin(orientRad.toDouble()) * tiltDeg).toInt().coerceIn(-90, 90)
        val tiltY = (Math.cos(orientRad.toDouble()) * tiltDeg).toInt().coerceIn(-90, 90)

        scope.launch {
            if (isStylus) {
                val json = JSONObject()
                    .put("x", x.toDouble())
                    .put("y", y.toDouble())
                    .put("pressure", pressure.toDouble())
                    .put("tilt_x", tiltX)
                    .put("tilt_y", tiltY)
                    .put("hover", hover)
                    .put("eraser", tool == MotionEvent.TOOL_TYPE_ERASER)
                    .put("contact", contact)
                    .put("display_index", 1)
                    .toString()
                UnifyCoreBridge.nativeSendPeerInput(peerId, "stylus:$json", 0, 0)
            } else {
                when (action) {
                    MotionEvent.ACTION_DOWN -> UnifyCoreBridge.nativeSendPeerInput(peerId, "left_click", (x * 1000).toInt(), (y * 1000).toInt())
                    MotionEvent.ACTION_MOVE -> {
                        if (event.historySize > 0) {
                            val dx = ((event.x - event.getHistoricalX(0)) * 1.4f).toInt()
                            val dy = ((event.y - event.getHistoricalY(0)) * 1.4f).toInt()
                            if (dx != 0 || dy != 0) {
                                UnifyCoreBridge.nativeSendPeerInput(peerId, "move", dx, dy)
                            }
                        }
                    }
                    else -> Unit
                }
            }
        }
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        lastSurfaceHolder = holder
        startDecoderLoop(holder, targetW, targetH)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        lastSurfaceHolder = holder
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        releaseDecoder()
    }

    private fun startDecoderLoop(holder: SurfaceHolder, width: Int, height: Int) {
        if (sessionId.isEmpty()) {
            updateHud(ViewerPhase.FAILED, "Missing extended-display session ID.")
            return
        }
        framesReceived = 0L
        framesDecoded = 0L
        framesRendered = 0L
        releaseDecoder()
        updateHud(ViewerPhase.STARTING, "Initializing hardware H.264 decoder…")
        scope.launch {
            try {
                val codec = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
                val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height)
                format.setInteger(MediaFormat.KEY_PRIORITY, 0)
                format.setInteger(MediaFormat.KEY_OPERATING_RATE, 60)
                if (Build.VERSION.SDK_INT >= 30) {
                    format.setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
                }
                codec.configure(format, holder.surface, null, 0)
                codec.start()
                decoder = codec

                // Notify Windows that our Surface & MediaCodec decoder are initialized and ready
                // so Windows only activates the virtual monitor + capture AFTER receiver readiness.
                updateHud(ViewerPhase.BUFFERING, "Waiting for Windows extended desktop…")
                if (peerId.isNotEmpty()) {
                    UnifyCoreBridge.nativeSendPeerInput(peerId, "display_ready:$sessionId", 0, 0)
                }

                val startAtMs = System.currentTimeMillis()
                val firstFrameDeadlineMs = 25_000L
                var lastStateCheckMs = 0L
                // Keyframe gate (SecondScrn/scrcpy pattern): wait for SPS/PPS IDR before decoding delta frames.
                var awaitingKeyframe = true
                var lastSeq = -1L
                val info = MediaCodec.BufferInfo()

                while (isActive && !stopped) {
                    val nowMs = System.currentTimeMillis()
                    if (nowMs - lastStateCheckMs >= 400L) {
                        lastStateCheckMs = nowMs
                        val state = runCatching { UnifyCoreBridge.nativeMediaSessionState(sessionId) }.getOrDefault("")
                        if (state == "failed" || state == "stopped" || state.isEmpty()) {
                            val err = runCatching { UnifyCoreBridge.nativeMediaSessionError(sessionId) }.getOrDefault("")
                            val reason = when {
                                err.isNotBlank() -> err
                                state == "failed" -> "PC display capture failed."
                                framesRendered > 0 -> "Extended display session ended."
                                else -> "Session ended before the first video frame arrived. Check Virtual Display Driver & Requests on your PC."
                            }
                            updateHud(ViewerPhase.FAILED, reason)
                            break
                        }
                        if (framesRendered == 0L && nowMs - startAtMs > firstFrameDeadlineMs) {
                            updateHud(
                                ViewerPhase.FAILED,
                                "Timed out after 25s waiting for first frame (rx=$framesReceived, dec=$framesDecoded). Ensure PC approved Extend Display and Virtual Display Driver is healthy.",
                            )
                            break
                        }
                    }

                    val batch = UnifyCoreBridge.nativeTakeScreenPackets(sessionId)
                    if (batch.isEmpty()) {
                        delay(4)
                        continue
                    }
                    val buf = ByteBuffer.wrap(batch).order(ByteOrder.LITTLE_ENDIAN)
                    while (buf.remaining() >= 21) {
                        val len = buf.int
                        val seq = buf.long
                        val tsUs = buf.long
                        val key = buf.get().toInt() != 0
                        if (len <= 0 || len > buf.remaining()) break
                        val data = ByteArray(len)
                        buf.get(data)
                        framesReceived++
                        if (lastSeq >= 0 && seq != lastSeq + 1) {
                            awaitingKeyframe = true
                        }
                        lastSeq = seq
                        if (awaitingKeyframe) {
                            if (!key) continue
                            awaitingKeyframe = false
                        }
                        val inIdx = codec.dequeueInputBuffer(5_000)
                        if (inIdx >= 0) {
                            codec.getInputBuffer(inIdx)?.apply {
                                clear()
                                put(data)
                            }
                            codec.queueInputBuffer(
                                inIdx,
                                0,
                                data.size,
                                tsUs,
                                if (key) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0,
                            )
                            framesDecoded++
                        } else {
                            awaitingKeyframe = true
                        }
                        var outIdx = codec.dequeueOutputBuffer(info, 0)
                        while (outIdx >= 0) {
                            codec.releaseOutputBuffer(outIdx, true)
                            framesRendered++
                            if (framesRendered == 1L || framesRendered % 30L == 0L) {
                                updateHud(ViewerPhase.ACTIVE, "Live · rx=$framesReceived dec=$framesDecoded ren=$framesRendered")
                            }
                            outIdx = codec.dequeueOutputBuffer(info, 0)
                        }
                    }
                }
            } catch (e: Exception) {
                updateHud(ViewerPhase.FAILED, "Decoder error: ${e.message ?: e.javaClass.simpleName}")
            } finally {
                releaseDecoder()
            }
        }
    }

    private fun releaseDecoder() {
        val c = decoder
        decoder = null
        runCatching { c?.stop() }
        runCatching { c?.release() }
    }

    private fun finishAndStop() {
        if (stopped) return
        stopped = true
        phase = ViewerPhase.STOPPED
        if (sessionId.isNotEmpty()) {
            UnifyCoreBridge.nativeStopMediaSession(sessionId)
        }
        releaseDecoder()
        finish()
    }

    override fun onDestroy() {
        stopped = true
        if (sessionId.isNotEmpty()) UnifyCoreBridge.nativeStopMediaSession(sessionId)
        releaseDecoder()
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        const val EXTRA_SESSION_ID = "session_id"
        const val EXTRA_PEER_ID = "peer_id"
        const val EXTRA_WIDTH = "width"
        const val EXTRA_HEIGHT = "height"
    }
}
