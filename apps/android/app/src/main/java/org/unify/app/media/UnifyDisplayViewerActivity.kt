package org.unify.app.media

import android.app.Activity
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject
import org.unify.bridge.UnifyCoreBridge
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.hypot
import kotlin.math.roundToInt

/**
 * Fullscreen hardware-accelerated H.264 receiver for Windows Extended Display
 * (`windows_display`) with lifecycle-safe decoding, receiver-ready handshake,
 * throttled touch/trackpad/stylus input channel, staged loading card, and an
 * auto-hiding translucent HUD pill.
 */
class UnifyDisplayViewerActivity : Activity(), SurfaceHolder.Callback {
    private enum class ViewerPhase { PENDING, STARTING, BUFFERING, ACTIVE, FAILED, STOPPED }
    private enum class OrientationMode { AUTO, LANDSCAPE, PORTRAIT }

    private sealed class InputEvent {
        data class Action(val action: String, val dx: Int, val dy: Int) : InputEvent()
        data class Stylus(val json: String) : InputEvent()
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val uiHandler = Handler(Looper.getMainLooper())
    private val decoderLock = Any()
    private val moveLock = Any()
    private val decoderGen = AtomicLong(0L)

    private val immediateInputChannel = Channel<InputEvent>(capacity = 32, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    private val inputWakeSignal = Channel<Unit>(capacity = Channel.CONFLATED)
    private var inputWorkerJob: Job? = null

    private var pendingMoveDx = 0
    private var pendingMoveDy = 0
    private var pendingScrollDy = 0
    @Volatile private var pendingStylusMove: String? = null
    private var lastTouchPxX = 0f
    private var lastTouchPxY = 0f
    private var downTouchX = 0f
    private var downTouchY = 0f
    private var downTouchTimeMs = 0L
    private var lastMoveTimeMs = 0L
    private var lastViewW = 1
    private var lastViewH = 1
    private var touchModeMoved = false
    private var touchModeDragging = false
    private var longPressTriggered = false
    private var twoFingerActive = false
    private var lastTwoFingerY = 0f
    private val lastInputErrorToastMs = AtomicLong(0L)

    @Volatile private var sessionId: String = ""
    @Volatile private var peerId: String = ""
    @Volatile private var decoder: MediaCodec? = null
    @Volatile private var decoderJob: Job? = null
    @Volatile private var phase: ViewerPhase = ViewerPhase.PENDING
    @Volatile private var stopped = false
    @Volatile private var lastSurfaceHolder: SurfaceHolder? = null
    @Volatile private var targetW: Int = 1920
    @Volatile private var targetH: Int = 1080
    @Volatile private var targetFps: Int = 60

    @Volatile private var framesReceived = 0L
    @Volatile private var framesDecoded = 0L
    @Volatile private var framesRendered = 0L
    @Volatile private var framesDroppedOversize = 0L

    private var trackpadMode = false
    private var fillScreen = false
    private var hudPinned = false
    private var audioSessionId: String? = null
    private var orientationMode = OrientationMode.AUTO
    private var techExpanded = false

    private lateinit var rootLayout: FrameLayout
    private lateinit var surfaceView: SurfaceView

    // Staged loading card views
    private lateinit var loadingCard: LinearLayout
    private lateinit var step1Dot: TextView
    private lateinit var step2Dot: TextView
    private lateinit var step3Dot: TextView
    private lateinit var step1Text: TextView
    private lateinit var step2Text: TextView
    private lateinit var step3Text: TextView
    private lateinit var loadingStatsText: TextView
    private lateinit var loadingHintText: TextView

    // Auto-hiding translucent top capsule HUD pill
    private lateinit var hudPill: LinearLayout
    private lateinit var liveFpsText: TextView
    private lateinit var modeToggleBtn: TextView
    private lateinit var rotateBtn: TextView
    private lateinit var fitToggleBtn: TextView
    private lateinit var audioBtn: TextView
    private lateinit var pinBtn: TextView

    // Plain-English failure card
    private lateinit var errorCard: LinearLayout
    private lateinit var errorTitleText: TextView
    private lateinit var errorHintText: TextView
    private lateinit var techToggleBtn: TextView
    private lateinit var techDetailText: TextView

    // Subtle non-blocking input error banner pill
    private lateinit var inputErrorBanner: TextView

    private val longPressRunnable = Runnable {
        if (phase != ViewerPhase.ACTIVE || stopped) return@Runnable
        if (twoFingerActive || touchModeMoved || touchModeDragging || longPressTriggered) return@Runnable
        longPressTriggered = true
        runCatching { surfaceView.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS) }
        if (trackpadMode) {
            immediateInputChannel.trySend(InputEvent.Action("right_click", 0, 0))
        } else {
            val (nx, ny) = mapToNormalizedVideoCoord(downTouchX, downTouchY, lastViewW, lastViewH)
            immediateInputChannel.trySend(InputEvent.Action("right_click", nx, ny))
        }
        inputWakeSignal.trySend(Unit)
    }

    private val inputErrorHideRunnable = Runnable {
        inputErrorBanner.animate().alpha(0f).setDuration(220L).withEndAction {
            if (inputErrorBanner.alpha == 0f) {
                inputErrorBanner.visibility = View.GONE
            }
        }.start()
    }

    private val autoHideRunnable = Runnable {
        if (phase == ViewerPhase.ACTIVE && !hudPinned) {
            hudPill.animate().alpha(0f).setDuration(220L).withEndAction {
                if (phase == ViewerPhase.ACTIVE && !hudPinned && hudPill.alpha == 0f) {
                    hudPill.visibility = View.GONE
                }
            }.start()
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        sessionId = intent.getStringExtra(EXTRA_SESSION_ID).orEmpty()
        peerId = intent.getStringExtra(EXTRA_PEER_ID).orEmpty()
        targetW = intent.getIntExtra(EXTRA_WIDTH, 1920).coerceIn(320, 3840)
        targetH = intent.getIntExtra(EXTRA_HEIGHT, 1080).coerceIn(240, 2160)
        targetFps = intent.getIntExtra(EXTRA_FPS, 60).coerceIn(15, 120)

        rootLayout = FrameLayout(this).apply { setBackgroundColor(COLOR_BG) }
        surfaceView = SurfaceView(this)
        surfaceView.holder.addCallback(this)
        surfaceView.setOnTouchListener { view, event ->
            if (phase == ViewerPhase.ACTIVE) {
                if (event.actionMasked == MotionEvent.ACTION_DOWN) {
                    showHudPill(autoHide = true)
                }
                handleTouchOrStylus(view.width.coerceAtLeast(1), view.height.coerceAtLeast(1), event)
            }
            true
        }
        surfaceView.setOnHoverListener { view, event ->
            if (phase == ViewerPhase.ACTIVE) {
                handleTouchOrStylus(view.width.coerceAtLeast(1), view.height.coerceAtLeast(1), event)
            }
            true
        }
        rootLayout.addView(
            surfaceView,
            FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT, Gravity.CENTER),
        )
        rootLayout.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> applyAspectMode() }

        loadingCard = buildLoadingCard()
        rootLayout.addView(
            loadingCard,
            FrameLayout.LayoutParams(dp(320), FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER),
        )

        hudPill = buildHudPill()
        rootLayout.addView(
            hudPill,
            FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.TOP or Gravity.CENTER_HORIZONTAL).apply {
                topMargin = dp(18)
                marginStart = dp(16)
                marginEnd = dp(16)
            },
        )

        errorCard = buildErrorCard()
        rootLayout.addView(
            errorCard,
            FrameLayout.LayoutParams(dp(320), FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER),
        )

        inputErrorBanner = TextView(this).apply {
            visibility = View.GONE
            alpha = 0f
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
            background = roundedBg(COLOR_ERROR_PILL_BG, COLOR_BORDER, 1, 999f)
            setPadding(dp(16), dp(8), dp(16), dp(8))
        }
        rootLayout.addView(
            inputErrorBanner,
            FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply {
                bottomMargin = dp(24)
                marginStart = dp(16)
                marginEnd = dp(16)
            },
        )

        setContentView(rootLayout)
        startInputWorker()
        updateLoadingUi(ViewerPhase.PENDING, 0L, null)
    }

    private fun buildLoadingCard(): LinearLayout {
        val card = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = roundedBg(COLOR_CARD, COLOR_BORDER, 1, 20f)
            setPadding(dp(22), dp(22), dp(22), dp(20))
        }
        val title = TextView(this).apply {
            text = "Extending your desktop"
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
            typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
        }
        card.addView(title)

        val subtitle = TextView(this).apply {
            text = "${targetW}×${targetH} · ${targetFps} fps"
            setTextColor(COLOR_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setPadding(0, dp(2), 0, dp(16))
        }
        card.addView(subtitle)

        val (r1, d1, t1) = buildStepRow("Connected to PC")
        val (r2, d2, t2) = buildStepRow("Starting video encoder on PC")
        val (r3, d3, t3) = buildStepRow("Waiting for first frame")
        step1Dot = d1; step1Text = t1
        step2Dot = d2; step2Text = t2
        step3Dot = d3; step3Text = t3
        card.addView(r1)
        card.addView(r2)
        card.addView(r3)

        loadingStatsText = TextView(this).apply {
            text = "recv 0  /  decoded 0  /  rendered 0  ·  0s"
            setTextColor(COLOR_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
            typeface = Typeface.MONOSPACE
            setPadding(dp(24), dp(2), 0, dp(8))
        }
        card.addView(loadingStatsText)

        loadingHintText = TextView(this).apply {
            text = "Still waiting for your PC's virtual display…"
            setTextColor(COLOR_HINT)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            visibility = View.GONE
            setPadding(0, dp(4), 0, dp(10))
        }
        card.addView(loadingHintText)

        val cancelBtn = buildPillButton("Cancel", COLOR_PILL_BG, COLOR_BORDER, Color.WHITE) {
            finishAndStop()
        }.apply {
            gravity = Gravity.CENTER
            setPadding(dp(20), dp(10), dp(20), dp(10))
        }
        card.addView(
            cancelBtn,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                topMargin = dp(8)
            },
        )
        return card
    }

    private fun buildStepRow(label: String): Triple<LinearLayout, TextView, TextView> {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(5), 0, dp(5))
        }
        val dot = TextView(this).apply {
            text = "○"
            setTextColor(COLOR_STEP_IDLE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            typeface = Typeface.DEFAULT_BOLD
            layoutParams = LinearLayout.LayoutParams(dp(22), LinearLayout.LayoutParams.WRAP_CONTENT)
        }
        val txt = TextView(this).apply {
            text = label
            setTextColor(COLOR_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
        }
        row.addView(dot)
        row.addView(txt)
        return Triple(row, dot, txt)
    }

    private fun buildHudPill(): LinearLayout {
        val pill = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            visibility = View.GONE
            alpha = 0f
            background = roundedBg(COLOR_HUD_BG, COLOR_BORDER, 1, 999f)
            setPadding(dp(12), dp(6), dp(8), dp(6))
        }
        val liveDot = View(this).apply {
            background = roundedBg(COLOR_LIVE, COLOR_LIVE, 0, 999f)
        }
        pill.addView(liveDot, LinearLayout.LayoutParams(dp(8), dp(8)).apply { marginEnd = dp(6) })

        liveFpsText = TextView(this).apply {
            text = "-- fps"
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
            setPadding(0, 0, dp(8), 0)
        }
        pill.addView(liveFpsText)

        pill.addView(buildDivider())

        modeToggleBtn = buildPillButton("Touch", COLOR_PILL_BG, 0, Color.WHITE) {
            trackpadMode = !trackpadMode
            modeToggleBtn.text = if (trackpadMode) "Trackpad" else "Touch"
            showHudPill(autoHide = true)
        }
        pill.addView(modeToggleBtn, hudBtnParams())

        rotateBtn = buildPillButton("Auto", COLOR_PILL_BG, 0, Color.WHITE) {
            cycleOrientation()
            showHudPill(autoHide = true)
        }
        pill.addView(rotateBtn, hudBtnParams())

        fitToggleBtn = buildPillButton("Fit", COLOR_PILL_BG, 0, Color.WHITE) {
            fillScreen = !fillScreen
            fitToggleBtn.text = if (fillScreen) "Fill" else "Fit"
            applyAspectMode()
            showHudPill(autoHide = true)
        }
        pill.addView(fitToggleBtn, hudBtnParams())

        audioBtn = buildPillButton("Audio", COLOR_PILL_BG, 0, COLOR_MUTED) {
            toggleStreamAudio()
            showHudPill(autoHide = true)
        }
        pill.addView(audioBtn, hudBtnParams())

        pinBtn = buildPillButton("Pin", COLOR_PILL_BG, 0, COLOR_MUTED) {
            hudPinned = !hudPinned
            pinBtn.background = roundedBg(if (hudPinned) COLOR_ACCENT_SOFT else COLOR_PILL_BG, if (hudPinned) COLOR_ACCENT else 0, if (hudPinned) 1 else 0, 999f)
            pinBtn.setTextColor(if (hudPinned) Color.WHITE else COLOR_MUTED)
            if (hudPinned) {
                uiHandler.removeCallbacks(autoHideRunnable)
                hudPill.animate().cancel()
                hudPill.visibility = View.VISIBLE
                hudPill.alpha = 1f
            } else {
                showHudPill(autoHide = true)
            }
        }
        pill.addView(pinBtn, hudBtnParams())

        val closeBtn = buildPillButton("✕", COLOR_DANGER, 0, Color.WHITE) {
            finishAndStop()
        }.apply {
            setPadding(dp(11), dp(5), dp(11), dp(5))
        }
        pill.addView(closeBtn, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
            marginStart = dp(4)
        })
        return pill
    }

    private fun buildDivider(): View = View(this).apply {
        setBackgroundColor(COLOR_BORDER)
        layoutParams = LinearLayout.LayoutParams(dp(1), dp(18)).apply {
            marginEnd = dp(4)
        }
    }

    private fun hudBtnParams() = LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
        marginStart = dp(4)
    }

    private fun buildErrorCard(): LinearLayout {
        val card = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
            background = roundedBg(COLOR_CARD, COLOR_BORDER, 1, 20f)
            setPadding(dp(22), dp(22), dp(22), dp(20))
        }
        errorTitleText = TextView(this).apply {
            text = "Display stream unavailable"
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
            typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
        }
        card.addView(errorTitleText)

        errorHintText = TextView(this).apply {
            text = "Check that Extend Display is approved on your PC and try again."
            setTextColor(COLOR_MUTED)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
            setPadding(0, dp(8), 0, dp(10))
        }
        card.addView(errorHintText)

        techDetailText = TextView(this).apply {
            visibility = View.GONE
            setTextColor(COLOR_HINT)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
            typeface = Typeface.MONOSPACE
            background = roundedBg(COLOR_BG, COLOR_BORDER, 1, 10f)
            setPadding(dp(10), dp(8), dp(10), dp(8))
        }

        techToggleBtn = TextView(this).apply {
            text = "Technical details ▾"
            setTextColor(COLOR_ACCENT)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            setPadding(0, dp(2), 0, dp(10))
            setOnClickListener {
                techExpanded = !techExpanded
                techDetailText.visibility = if (techExpanded) View.VISIBLE else View.GONE
                text = if (techExpanded) "Technical details ▴" else "Technical details ▾"
            }
        }
        card.addView(techToggleBtn)
        card.addView(
            techDetailText,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = dp(12)
            },
        )

        val actions = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
            setPadding(0, dp(4), 0, 0)
        }
        val reconnectBtn = buildPillButton("Reconnect", COLOR_ACCENT, 0, Color.WHITE) {
            errorCard.visibility = View.GONE
            techExpanded = false
            techDetailText.visibility = View.GONE
            techToggleBtn.text = "Technical details ▾"
            lastSurfaceHolder?.let { startDecoderLoop(it, targetW, targetH, targetFps) }
        }.apply {
            gravity = Gravity.CENTER
            setPadding(dp(18), dp(10), dp(18), dp(10))
        }
        val closeBtn = buildPillButton("Close", COLOR_PILL_BG, COLOR_BORDER, Color.WHITE) {
            finishAndStop()
        }.apply {
            gravity = Gravity.CENTER
            setPadding(dp(18), dp(10), dp(18), dp(10))
        }
        actions.addView(reconnectBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
        actions.addView(closeBtn, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
        card.addView(actions)
        return card
    }

    private fun buildPillButton(
        label: String,
        bgColor: Int,
        strokeColor: Int,
        textColor: Int,
        onClick: () -> Unit,
    ): TextView = TextView(this).apply {
        text = label
        setTextColor(textColor)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
        typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
        background = roundedBg(bgColor, strokeColor, if (strokeColor != 0) 1 else 0, 999f)
        setPadding(dp(10), dp(5), dp(10), dp(5))
        setOnClickListener { onClick() }
    }

    private fun roundedBg(fillColor: Int, strokeColor: Int, strokeDp: Int, radiusDp: Float): GradientDrawable =
        GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(fillColor)
            cornerRadius = radiusDp * resources.displayMetrics.density
            if (strokeDp > 0 && strokeColor != 0) {
                setStroke(dp(strokeDp), strokeColor)
            }
        }

    private fun dp(value: Int): Int =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value.toFloat(), resources.displayMetrics).toInt()

    private fun cycleOrientation() {
        orientationMode = when (orientationMode) {
            OrientationMode.AUTO -> OrientationMode.LANDSCAPE
            OrientationMode.LANDSCAPE -> OrientationMode.PORTRAIT
            OrientationMode.PORTRAIT -> OrientationMode.AUTO
        }
        requestedOrientation = when (orientationMode) {
            OrientationMode.AUTO -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
            OrientationMode.LANDSCAPE -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            OrientationMode.PORTRAIT -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
        }
        rotateBtn.text = when (orientationMode) {
            OrientationMode.AUTO -> "Auto"
            OrientationMode.LANDSCAPE -> "Land"
            OrientationMode.PORTRAIT -> "Port"
        }
    }

    private fun applyAspectMode() {
        val containerW = rootLayout.width
        val containerH = rootLayout.height
        if (containerW <= 0 || containerH <= 0 || targetW <= 0 || targetH <= 0) return
        val params = surfaceView.layoutParams as? FrameLayout.LayoutParams ?: return
        if (fillScreen) {
            if (params.width != FrameLayout.LayoutParams.MATCH_PARENT || params.height != FrameLayout.LayoutParams.MATCH_PARENT) {
                params.width = FrameLayout.LayoutParams.MATCH_PARENT
                params.height = FrameLayout.LayoutParams.MATCH_PARENT
                params.gravity = Gravity.CENTER
                surfaceView.layoutParams = params
            }
            return
        }
        val videoRatio = targetW.toFloat() / targetH.toFloat()
        val viewRatio = containerW.toFloat() / containerH.toFloat()
        val (fitW, fitH) = if (videoRatio > viewRatio) {
            containerW to (containerW / videoRatio).toInt().coerceAtLeast(1)
        } else {
            (containerH * videoRatio).toInt().coerceAtLeast(1) to containerH
        }
        if (params.width != fitW || params.height != fitH) {
            params.width = fitW
            params.height = fitH
            params.gravity = Gravity.CENTER
            surfaceView.layoutParams = params
        }
    }

    private fun toggleStreamAudio() {
        val current = audioSessionId
        if (current != null) {
            audioSessionId = null
            audioBtn.text = "Audio"
            audioBtn.setTextColor(COLOR_MUTED)
            runCatching { UnifyCoreBridge.nativeStopMediaSession(current) }
            runCatching { org.unify.app.audio.UnifyAudioSessionService.stop(this) }
            return
        }
        if (peerId.isEmpty()) return
        audioBtn.text = "Audio…"
        audioBtn.setTextColor(Color.WHITE)
        scope.launch {
            val res = runCatching { UnifyCoreBridge.nativeRequestAudio(peerId) }
                .getOrElse { e -> "error:${e.message}" }
            runOnUiThread {
                if (stopped || isFinishing) return@runOnUiThread
                if (res.startsWith("error:")) {
                    audioBtn.text = "Audio"
                    audioBtn.setTextColor(COLOR_MUTED)
                    showInputErrorBanner("Audio unavailable for this device")
                } else {
                    audioSessionId = res
                    audioBtn.text = "Audio On"
                    audioBtn.setTextColor(COLOR_LIVE)
                    runCatching { org.unify.app.audio.UnifyAudioSessionService.start(this@UnifyDisplayViewerActivity, res, false) }
                        .onFailure {
                            audioSessionId = null
                            audioBtn.text = "Audio"
                            audioBtn.setTextColor(COLOR_MUTED)
                            runCatching { UnifyCoreBridge.nativeStopMediaSession(res) }
                        }
                }
            }
        }
    }

    private fun showHudPill(autoHide: Boolean) {
        if (phase != ViewerPhase.ACTIVE) return
        uiHandler.removeCallbacks(autoHideRunnable)
        hudPill.animate().cancel()
        if (hudPill.visibility != View.VISIBLE || hudPill.alpha < 1f) {
            hudPill.visibility = View.VISIBLE
            hudPill.animate().alpha(1f).setDuration(140L).start()
        }
        if (autoHide && !hudPinned) {
            uiHandler.postDelayed(autoHideRunnable, HUD_AUTO_HIDE_MS)
        }
    }

    private fun updateLoadingUi(newPhase: ViewerPhase, elapsedMs: Long, note: String?) {
        phase = newPhase
        val elapsedSec = elapsedMs / 1000L
        runOnUiThread {
            if (stopped || isFinishing) return@runOnUiThread
            errorCard.visibility = View.GONE
            loadingCard.visibility = View.VISIBLE
            hudPill.visibility = View.GONE

            // Step 1: Connected to PC
            val step1Done = newPhase != ViewerPhase.PENDING
            styleStep(step1Dot, step1Text, done = step1Done, active = newPhase == ViewerPhase.PENDING)

            // Step 2: Starting video encoder on PC
            val step2Done = newPhase == ViewerPhase.BUFFERING || newPhase == ViewerPhase.ACTIVE
            styleStep(step2Dot, step2Text, done = step2Done, active = newPhase == ViewerPhase.STARTING)

            // Step 3: Waiting for first frame
            styleStep(step3Dot, step3Text, done = false, active = newPhase == ViewerPhase.BUFFERING)

            loadingStatsText.text = "recv $framesReceived  /  decoded $framesDecoded  /  rendered $framesRendered  ·  ${elapsedSec}s"
            val hintText = when {
                note != null -> note
                elapsedSec >= 8L -> "Still waiting for your PC's virtual display…"
                else -> null
            }
            if (hintText != null) {
                loadingHintText.text = hintText
                loadingHintText.visibility = View.VISIBLE
            } else {
                loadingHintText.visibility = View.GONE
            }
        }
    }

    private fun styleStep(dot: TextView, label: TextView, done: Boolean, active: Boolean) {
        when {
            done -> {
                dot.text = "✓"
                dot.setTextColor(COLOR_LIVE)
                label.setTextColor(Color.WHITE)
            }
            active -> {
                dot.text = "●"
                dot.setTextColor(COLOR_ACCENT)
                label.setTextColor(Color.WHITE)
            }
            else -> {
                dot.text = "○"
                dot.setTextColor(COLOR_STEP_IDLE)
                label.setTextColor(COLOR_MUTED)
            }
        }
    }

    private fun updateActiveHud(fps: Int) {
        val firstActivation = phase != ViewerPhase.ACTIVE
        phase = ViewerPhase.ACTIVE
        runOnUiThread {
            if (stopped || isFinishing) return@runOnUiThread
            loadingCard.visibility = View.GONE
            errorCard.visibility = View.GONE
            liveFpsText.text = "$fps fps"
            if (firstActivation) {
                applyAspectMode()
                showHudPill(autoHide = true)
            }
        }
    }

    private fun showFailure(title: String, hint: String, technicalDetails: String) {
        phase = ViewerPhase.FAILED
        runOnUiThread {
            if (stopped || isFinishing) return@runOnUiThread
            uiHandler.removeCallbacks(autoHideRunnable)
            loadingCard.visibility = View.GONE
            hudPill.visibility = View.GONE
            errorTitleText.text = title
            errorHintText.text = hint
            techDetailText.text = technicalDetails
            errorCard.visibility = View.VISIBLE
        }
    }

    private fun sendInputChecked(action: String, dx: Int, dy: Int) {
        val result = runCatching {
            UnifyCoreBridge.nativeSendPeerInput(peerId, action, dx, dy)
        }.getOrElse { e -> "error:${e.message ?: e.javaClass.simpleName}" }
        if (result.startsWith("error:")) {
            showInputErrorBanner(result.removePrefix("error:").trim())
        }
    }

    private fun showInputErrorBanner(rawError: String) {
        val now = SystemClock.elapsedRealtime()
        val prev = lastInputErrorToastMs.get()
        if (now - prev < INPUT_ERROR_THROTTLE_MS) return
        if (!lastInputErrorToastMs.compareAndSet(prev, now)) return

        val lower = rawError.lowercase()
        val message = when {
            lower.contains("lease") || lower.contains("permission") || lower.contains("authorized") ->
                "Touch input needs permission on PC"
            lower.contains("uipi") || lower.contains("protected") || lower.contains("rejected") ->
                "PC blocked input on a protected window"
            else ->
                "Touch input unavailable — check PC connection"
        }

        runOnUiThread {
            if (stopped || isFinishing) return@runOnUiThread
            uiHandler.removeCallbacks(inputErrorHideRunnable)
            inputErrorBanner.animate().cancel()
            inputErrorBanner.text = message
            inputErrorBanner.visibility = View.VISIBLE
            inputErrorBanner.animate().alpha(1f).setDuration(140L).start()
            uiHandler.postDelayed(inputErrorHideRunnable, INPUT_ERROR_SHOW_MS)
        }
    }

    private fun startInputWorker() {
        inputWorkerJob?.cancel()
        inputWorkerJob = scope.launch {
            var lastMoveSentAt = 0L
            while (isActive && !stopped) {
                var didWork = false
                while (true) {
                    val ev = immediateInputChannel.tryReceive().getOrNull() ?: break
                    didWork = true
                    if (peerId.isEmpty()) continue
                    when (ev) {
                        is InputEvent.Action -> sendInputChecked(ev.action, ev.dx, ev.dy)
                        is InputEvent.Stylus -> sendInputChecked("stylus:${ev.json}", 0, 0)
                    }
                }

                val hasPendingMove: Boolean
                val hasPendingScroll: Boolean
                synchronized(moveLock) {
                    hasPendingMove = pendingMoveDx != 0 || pendingMoveDy != 0
                    hasPendingScroll = pendingScrollDy != 0
                }
                val hasPendingStylus = pendingStylusMove != null
                if (hasPendingMove || hasPendingScroll || hasPendingStylus) {
                    val now = SystemClock.elapsedRealtime()
                    val elapsed = now - lastMoveSentAt
                    if (elapsed >= INPUT_MOVE_INTERVAL_MS) {
                        lastMoveSentAt = now
                        didWork = true
                        val moveDx: Int
                        val moveDy: Int
                        val scrollDy: Int
                        synchronized(moveLock) {
                            moveDx = pendingMoveDx
                            moveDy = pendingMoveDy
                            scrollDy = pendingScrollDy
                            pendingMoveDx = 0
                            pendingMoveDy = 0
                            pendingScrollDy = 0
                        }
                        if ((moveDx != 0 || moveDy != 0) && peerId.isNotEmpty()) {
                            sendInputChecked("move", moveDx, moveDy)
                        }
                        if (scrollDy != 0 && peerId.isNotEmpty()) {
                            sendInputChecked("scroll", 0, scrollDy)
                        }
                        val stylus = pendingStylusMove
                        pendingStylusMove = null
                        if (stylus != null && peerId.isNotEmpty()) {
                            sendInputChecked("stylus:$stylus", 0, 0)
                        }
                    } else {
                        delay((INPUT_MOVE_INTERVAL_MS - elapsed).coerceIn(1L, INPUT_MOVE_INTERVAL_MS))
                        continue
                    }
                }

                if (!didWork) {
                    inputWakeSignal.receive()
                }
            }
        }
    }

    private fun computeRenderedVideoRect(viewW: Int, viewH: Int): RectF {
        val w = viewW.coerceAtLeast(1).toFloat()
        val h = viewH.coerceAtLeast(1).toFloat()
        if (fillScreen || targetW <= 0 || targetH <= 0) {
            return RectF(0f, 0f, w, h)
        }
        val videoRatio = targetW.toFloat() / targetH.toFloat()
        val viewRatio = w / h
        return if (videoRatio > viewRatio) {
            val fitH = (w / videoRatio).coerceAtLeast(1f)
            val top = (h - fitH) * 0.5f
            RectF(0f, top, w, top + fitH)
        } else {
            val fitW = (h * videoRatio).coerceAtLeast(1f)
            val left = (w - fitW) * 0.5f
            RectF(left, 0f, left + fitW, h)
        }
    }

    private fun mapToNormalizedVideoCoord(px: Float, py: Float, viewW: Int, viewH: Int): Pair<Int, Int> {
        val rect = computeRenderedVideoRect(viewW, viewH)
        val nx = ((px - rect.left) / rect.width().coerceAtLeast(1f)).coerceIn(0f, 1f)
        val ny = ((py - rect.top) / rect.height().coerceAtLeast(1f)).coerceIn(0f, 1f)
        return (nx * 1000f).roundToInt().coerceIn(0, 1000) to (ny * 1000f).roundToInt().coerceIn(0, 1000)
    }

    private fun queueRelativeMove(dxPx: Float, dyPx: Float, viewW: Int, viewH: Int, dtMs: Long) {
        val density = resources.displayMetrics.density.coerceAtLeast(1f)
        val speedDpPerMs = hypot(dxPx.toDouble(), dyPx.toDouble()).toFloat() / density / dtMs.coerceAtLeast(1L).toFloat()
        val sensitivity = if (trackpadMode) {
            val accel = (1.0f + (speedDpPerMs * 0.7f)).coerceIn(1.0f, 2.4f)
            1.45f * accel
        } else {
            1.0f
        }
        val rect = computeRenderedVideoRect(viewW, viewH)
        val dx = ((dxPx / rect.width().coerceAtLeast(1f)) * targetW * sensitivity).roundToInt()
        val dy = ((dyPx / rect.height().coerceAtLeast(1f)) * targetH * sensitivity).roundToInt()
        if (dx != 0 || dy != 0) {
            synchronized(moveLock) {
                pendingMoveDx = (pendingMoveDx + dx).coerceIn(-400, 400)
                pendingMoveDy = (pendingMoveDy + dy).coerceIn(-400, 400)
            }
            inputWakeSignal.trySend(Unit)
        }
    }

    private fun handleTouchOrStylus(width: Int, height: Int, event: MotionEvent) {
        if (peerId.isEmpty() || phase != ViewerPhase.ACTIVE) return
        lastViewW = width.coerceAtLeast(1)
        lastViewH = height.coerceAtLeast(1)
        val tool = event.getToolType(0)
        val isStylus = tool == MotionEvent.TOOL_TYPE_STYLUS || tool == MotionEvent.TOOL_TYPE_ERASER
        val action = event.actionMasked

        if (isStylus) {
            val rect = computeRenderedVideoRect(lastViewW, lastViewH)
            val x = ((event.x - rect.left) / rect.width().coerceAtLeast(1f)).coerceIn(0f, 1f)
            val y = ((event.y - rect.top) / rect.height().coerceAtLeast(1f)).coerceIn(0f, 1f)
            val contact = action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_MOVE
            val hover = action == MotionEvent.ACTION_HOVER_MOVE || action == MotionEvent.ACTION_HOVER_ENTER
            val pressure = event.pressure.coerceIn(0f, 1f)
            val tiltRad = event.getAxisValue(MotionEvent.AXIS_TILT)
            val orientRad = event.getAxisValue(MotionEvent.AXIS_ORIENTATION)
            val tiltDeg = Math.toDegrees(tiltRad.toDouble())
            val tiltX = (Math.sin(orientRad.toDouble()) * tiltDeg).toInt().coerceIn(-90, 90)
            val tiltY = (Math.cos(orientRad.toDouble()) * tiltDeg).toInt().coerceIn(-90, 90)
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
            if (action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                immediateInputChannel.trySend(InputEvent.Stylus(json))
            } else {
                pendingStylusMove = json
            }
            inputWakeSignal.trySend(Unit)
            return
        }

        val touchSlopPx = dp(TOUCH_SLOP_DP).toFloat()
        val nowMs = SystemClock.elapsedRealtime()

        when (action) {
            MotionEvent.ACTION_DOWN -> {
                uiHandler.removeCallbacks(longPressRunnable)
                lastTouchPxX = event.x
                lastTouchPxY = event.y
                downTouchX = event.x
                downTouchY = event.y
                downTouchTimeMs = nowMs
                lastMoveTimeMs = nowMs
                touchModeMoved = false
                touchModeDragging = false
                longPressTriggered = false
                twoFingerActive = false
                uiHandler.postDelayed(longPressRunnable, LONG_PRESS_MS)
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                uiHandler.removeCallbacks(longPressRunnable)
                if (touchModeDragging) {
                    touchModeDragging = false
                    immediateInputChannel.trySend(InputEvent.Action("left_up", 0, 0))
                    inputWakeSignal.trySend(Unit)
                }
                if (event.pointerCount >= 2) {
                    twoFingerActive = true
                    lastTwoFingerY = (event.getY(0) + event.getY(1)) * 0.5f
                }
            }
            MotionEvent.ACTION_MOVE -> {
                if (twoFingerActive && event.pointerCount >= 2) {
                    val avgY = (event.getY(0) + event.getY(1)) * 0.5f
                    val deltaY = avgY - lastTwoFingerY
                    lastTwoFingerY = avgY
                    val density = resources.displayMetrics.density.coerceAtLeast(1f)
                    val wheelDelta = ((deltaY / density) * SCROLL_WHEEL_PER_DP).roundToInt()
                    if (wheelDelta != 0) {
                        synchronized(moveLock) {
                            pendingScrollDy = (pendingScrollDy + wheelDelta).coerceIn(-600, 600)
                        }
                        inputWakeSignal.trySend(Unit)
                    }
                    return
                }
                if (twoFingerActive) return

                val dist = hypot((event.x - downTouchX).toDouble(), (event.y - downTouchY).toDouble()).toFloat()
                if (!touchModeMoved && dist >= touchSlopPx) {
                    uiHandler.removeCallbacks(longPressRunnable)
                    touchModeMoved = true
                    if (!trackpadMode && !longPressTriggered && !touchModeDragging) {
                        touchModeDragging = true
                        immediateInputChannel.trySend(InputEvent.Action("left_down", 0, 0))
                        inputWakeSignal.trySend(Unit)
                    }
                }
                val dxPx = event.x - lastTouchPxX
                val dyPx = event.y - lastTouchPxY
                val dtMs = (nowMs - lastMoveTimeMs).coerceAtLeast(1L)
                lastTouchPxX = event.x
                lastTouchPxY = event.y
                lastMoveTimeMs = nowMs

                if (!longPressTriggered && (trackpadMode || touchModeDragging)) {
                    queueRelativeMove(dxPx, dyPx, lastViewW, lastViewH, dtMs)
                }
            }
            MotionEvent.ACTION_POINTER_UP -> {
                if (event.pointerCount <= 2) {
                    val remainingIdx = if (event.actionIndex == 0) 1 else 0
                    if (remainingIdx < event.pointerCount) {
                        lastTouchPxX = event.getX(remainingIdx)
                        lastTouchPxY = event.getY(remainingIdx)
                    }
                } else {
                    val indices = (0 until event.pointerCount).filter { it != event.actionIndex }.take(2)
                    if (indices.size == 2) {
                        lastTwoFingerY = (event.getY(indices[0]) + event.getY(indices[1])) * 0.5f
                    }
                }
            }
            MotionEvent.ACTION_UP -> {
                uiHandler.removeCallbacks(longPressRunnable)
                if (touchModeDragging) {
                    touchModeDragging = false
                    immediateInputChannel.trySend(InputEvent.Action("left_up", 0, 0))
                    inputWakeSignal.trySend(Unit)
                } else if (!twoFingerActive && !longPressTriggered && !touchModeMoved) {
                    val dt = nowMs - downTouchTimeMs
                    val dist = hypot((event.x - downTouchX).toDouble(), (event.y - downTouchY).toDouble()).toFloat()
                    if (dt < TAP_TIMEOUT_MS && dist < touchSlopPx) {
                        if (trackpadMode) {
                            immediateInputChannel.trySend(InputEvent.Action("left_click", 0, 0))
                        } else {
                            val (nx, ny) = mapToNormalizedVideoCoord(downTouchX, downTouchY, lastViewW, lastViewH)
                            immediateInputChannel.trySend(InputEvent.Action("left_click", nx, ny))
                        }
                        inputWakeSignal.trySend(Unit)
                    }
                }
                twoFingerActive = false
                touchModeMoved = false
                longPressTriggered = false
            }
            MotionEvent.ACTION_CANCEL -> {
                uiHandler.removeCallbacks(longPressRunnable)
                if (touchModeDragging) {
                    touchModeDragging = false
                    immediateInputChannel.trySend(InputEvent.Action("left_up", 0, 0))
                    inputWakeSignal.trySend(Unit)
                }
                twoFingerActive = false
                touchModeMoved = false
                longPressTriggered = false
            }
            else -> Unit
        }
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        lastSurfaceHolder = holder
        applyAspectMode()
        startDecoderLoop(holder, targetW, targetH, targetFps)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        lastSurfaceHolder = holder
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        uiHandler.removeCallbacks(longPressRunnable)
        if (touchModeDragging && peerId.isNotEmpty()) {
            touchModeDragging = false
            immediateInputChannel.trySend(InputEvent.Action("left_up", 0, 0))
            inputWakeSignal.trySend(Unit)
        }
        decoderGen.incrementAndGet()
        decoderJob?.cancel()
        decoderJob = null
        releaseDecoder()
    }

    private fun createConfiguredDecoder(holder: SurfaceHolder, width: Int, height: Int, fps: Int): MediaCodec {
        val lowLatencyFormat = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height).apply {
            setInteger(MediaFormat.KEY_PRIORITY, 0)
            setInteger(MediaFormat.KEY_OPERATING_RATE, fps)
            setInteger(MediaFormat.KEY_FRAME_RATE, fps)
            if (Build.VERSION.SDK_INT >= 30) {
                setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
            }
        }
        val primary = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        try {
            primary.configure(lowLatencyFormat, holder.surface, null, 0)
            return primary
        } catch (_: Exception) {
            runCatching { primary.release() }
        }
        val baselineFormat = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height).apply {
            setInteger(MediaFormat.KEY_FRAME_RATE, fps)
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
        }
        val fallback = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        try {
            fallback.configure(baselineFormat, holder.surface, null, 0)
            return fallback
        } catch (e: Exception) {
            runCatching { fallback.release() }
            throw e
        }
    }

    private fun updateDimensionsFromFormat(format: MediaFormat) {
        val rawW = if (format.containsKey(MediaFormat.KEY_WIDTH)) format.getInteger(MediaFormat.KEY_WIDTH) else 0
        val rawH = if (format.containsKey(MediaFormat.KEY_HEIGHT)) format.getInteger(MediaFormat.KEY_HEIGHT) else 0
        val cropW = if (format.containsKey("crop-left") && format.containsKey("crop-right")) {
            format.getInteger("crop-right") - format.getInteger("crop-left") + 1
        } else rawW
        val cropH = if (format.containsKey("crop-top") && format.containsKey("crop-bottom")) {
            format.getInteger("crop-bottom") - format.getInteger("crop-top") + 1
        } else rawH
        val w = if (cropW > 0) cropW else rawW
        val h = if (cropH > 0) cropH else rawH
        if (w > 0 && h > 0 && (w != targetW || h != targetH)) {
            targetW = w
            targetH = h
            runOnUiThread {
                if (!stopped && !isFinishing) {
                    applyAspectMode()
                }
            }
        }
    }

    private fun drainDecoderOutput(
        codec: MediaCodec,
        info: MediaCodec.BufferInfo,
        fpsWindowStart: LongArray,
        fpsWindowFrames: LongArray,
    ): Boolean {
        var renderedAny = false
        var outIdx = codec.dequeueOutputBuffer(info, 0)
        while (outIdx >= 0 || outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
            if (outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                runCatching { updateDimensionsFromFormat(codec.outputFormat) }
                outIdx = codec.dequeueOutputBuffer(info, 0)
                continue
            }
            codec.releaseOutputBuffer(outIdx, true)
            renderedAny = true
            framesRendered++
            fpsWindowFrames[0]++
            val now = SystemClock.elapsedRealtime()
            val dt = now - fpsWindowStart[0]
            if (framesRendered == 1L || dt >= 500L) {
                val measuredFps = if (dt > 0L) ((fpsWindowFrames[0] * 1000L) / dt).toInt().coerceAtLeast(1) else targetFps
                fpsWindowStart[0] = now
                fpsWindowFrames[0] = 0L
                updateActiveHud(measuredFps)
            }
            outIdx = codec.dequeueOutputBuffer(info, 0)
        }
        return renderedAny
    }

    private fun startDecoderLoop(holder: SurfaceHolder, width: Int, height: Int, fps: Int) {
        if (sessionId.isEmpty()) {
            showFailure(
                "Missing display session",
                "Please start Extended Display again from Unify.",
                "session_id was empty",
            )
            return
        }
        val myGen = decoderGen.incrementAndGet()
        decoderJob?.cancel()
        releaseDecoder()

        framesReceived = 0L
        framesDecoded = 0L
        framesRendered = 0L
        framesDroppedOversize = 0L
        updateLoadingUi(ViewerPhase.STARTING, 0L, null)

        decoderJob = scope.launch {
            var localCodec: MediaCodec? = null
            try {
                val codec = createConfiguredDecoder(holder, width, height, fps)
                localCodec = codec
                codec.start()
                synchronized(decoderLock) {
                    if (stopped || !isActive || myGen != decoderGen.get()) {
                        runCatching { codec.stop() }
                        runCatching { codec.release() }
                        localCodec = null
                        return@launch
                    }
                    decoder = codec
                }

                // Notify Windows (best-effort) that our Surface & MediaCodec decoder are ready.
                // Do NOT abort with "Could not reach your PC" on pending Android-initiated display
                // offers or Android-to-Android mirrors where display_ready is not required.
                val startAtMs = SystemClock.elapsedRealtime()
                updateLoadingUi(ViewerPhase.BUFFERING, 0L, null)
                var readyAcked = false
                var readyUnsupported = false
                var lastReadyAttemptMs = 0L

                val firstFrameDeadlineMs = 45_000L
                var lastStateCheckMs = 0L
                var lastLoadingTickMs = 0L
                var awaitingKeyframe = true
                var lastSeq = -1L
                var oversizeNote: String? = null
                val info = MediaCodec.BufferInfo()
                val fpsWindowStart = longArrayOf(startAtMs)
                val fpsWindowFrames = longArrayOf(0L)

                while (isActive && !stopped && myGen == decoderGen.get()) {
                    val nowMs = SystemClock.elapsedRealtime()
                    val elapsedMs = nowMs - startAtMs

                    if (!readyAcked && !readyUnsupported && peerId.isNotEmpty() && framesRendered == 0L && nowMs - lastReadyAttemptMs >= 1_500L) {
                        lastReadyAttemptMs = nowMs
                        val readyRes = runCatching {
                            UnifyCoreBridge.nativeSendPeerInput(peerId, "display_ready:$sessionId", 0, 0)
                        }.getOrElse { e -> "error:${e.message ?: e.javaClass.simpleName}" }
                        when {
                            !readyRes.startsWith("error:") -> readyAcked = true
                            readyRes.contains("Unsupported", ignoreCase = true) ||
                                readyRes.contains("ERROR_CODE_UNSUPPORTED", ignoreCase = true) -> readyUnsupported = true
                        }
                    }

                    if (nowMs - lastStateCheckMs >= 400L) {
                        lastStateCheckMs = nowMs
                        val state = runCatching { UnifyCoreBridge.nativeMediaSessionState(sessionId) }.getOrDefault("")
                        if (state == "failed" || state == "stopped" || state.isEmpty()) {
                            val err = runCatching { UnifyCoreBridge.nativeMediaSessionError(sessionId) }.getOrDefault("")
                            val (title, hint) = when {
                                state == "failed" -> "Display capture failed" to "Check Virtual Display Driver & approve Extend Display on your PC, then reconnect."
                                framesRendered > 0L -> "Display session ended" to "The other device closed this session."
                                else -> "Session ended early" to "The other device declined or ended the session before the first frame arrived."
                            }
                            val details = buildString {
                                append("state=$state rx=$framesReceived dec=$framesDecoded ren=$framesRendered dropBig=$framesDroppedOversize")
                                if (err.isNotBlank()) append("\n$err")
                            }
                            showFailure(title, hint, details)
                            break
                        }
                        if (framesRendered == 0L && elapsedMs > firstFrameDeadlineMs) {
                            showFailure(
                                "Waiting timed out",
                                "No video frame arrived after 45 seconds. Approve the prompt on the other device and confirm both are on the same Wi-Fi.",
                                "timeout=45s rx=$framesReceived dec=$framesDecoded ren=$framesRendered dropBig=$framesDroppedOversize",
                            )
                            break
                        }
                    }

                    if (framesRendered == 0L && nowMs - lastLoadingTickMs >= 500L) {
                        lastLoadingTickMs = nowMs
                        updateLoadingUi(ViewerPhase.BUFFERING, elapsedMs, oversizeNote)
                    }

                    val batch = UnifyCoreBridge.nativeTakeScreenPackets(sessionId)
                    if (batch.isNotEmpty()) {
                        val buf = ByteBuffer.wrap(batch).order(ByteOrder.LITTLE_ENDIAN)
                        while (buf.remaining() >= 21 && isActive && !stopped) {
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
                                val inputBuf = codec.getInputBuffer(inIdx)
                                if (inputBuf == null) {
                                    codec.queueInputBuffer(inIdx, 0, 0, tsUs, 0)
                                    awaitingKeyframe = true
                                } else {
                                    inputBuf.clear()
                                    if (data.size > inputBuf.remaining()) {
                                        // Oversized access unit: recycle buffer cleanly without crashing.
                                        codec.queueInputBuffer(inIdx, 0, 0, tsUs, 0)
                                        framesDroppedOversize++
                                        awaitingKeyframe = true
                                        oversizeNote = "Skipping oversized frame; waiting for next keyframe…"
                                    } else {
                                        inputBuf.put(data)
                                        codec.queueInputBuffer(
                                            inIdx,
                                            0,
                                            data.size,
                                            tsUs,
                                            if (key) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0,
                                        )
                                        framesDecoded++
                                        oversizeNote = null
                                    }
                                }
                            } else {
                                awaitingKeyframe = true
                            }
                            drainDecoderOutput(codec, info, fpsWindowStart, fpsWindowFrames)
                        }
                    }

                    // Always drain decoder output even when no new packets arrived (static screens).
                    val drained = drainDecoderOutput(codec, info, fpsWindowStart, fpsWindowFrames)
                    if (batch.isEmpty() && !drained) {
                        delay(4)
                    }
                }
            } catch (_: CancellationException) {
                // Normal lifecycle cancellation (surface destroyed, retry, or activity closed).
            } catch (e: Exception) {
                if (myGen == decoderGen.get() && !stopped) {
                    showFailure(
                        "Video decoder failed",
                        "Your device could not decode the incoming display stream. Try reconnecting.",
                        "${e.javaClass.simpleName}: ${e.message?.take(160) ?: "unknown error"} (rx=$framesReceived dec=$framesDecoded ren=$framesRendered dropBig=$framesDroppedOversize)",
                    )
                }
            } finally {
                releaseDecoderIfMatches(localCodec)
            }
        }
    }

    private fun releaseDecoder() {
        val c: MediaCodec?
        synchronized(decoderLock) {
            c = decoder
            decoder = null
        }
        runCatching { c?.stop() }
        runCatching { c?.release() }
    }

    private fun releaseDecoderIfMatches(target: MediaCodec?) {
        if (target == null) return
        val shouldRelease: Boolean
        synchronized(decoderLock) {
            if (decoder === target) {
                decoder = null
                shouldRelease = true
            } else {
                shouldRelease = false
            }
        }
        if (shouldRelease) {
            runCatching { target.stop() }
            runCatching { target.release() }
        }
    }

    private fun finishAndStop() {
        if (stopped) return
        stopped = true
        phase = ViewerPhase.STOPPED
        uiHandler.removeCallbacks(autoHideRunnable)
        uiHandler.removeCallbacks(longPressRunnable)
        uiHandler.removeCallbacks(inputErrorHideRunnable)
        if (touchModeDragging && peerId.isNotEmpty()) {
            touchModeDragging = false
            runCatching { UnifyCoreBridge.nativeSendPeerInput(peerId, "left_up", 0, 0) }
        }
        decoderGen.incrementAndGet()
        decoderJob?.cancel()
        decoderJob = null
        inputWorkerJob?.cancel()
        if (sessionId.isNotEmpty()) {
            runCatching { UnifyCoreBridge.nativeStopMediaSession(sessionId) }
        }
        audioSessionId?.let { aid ->
            audioSessionId = null
            runCatching { UnifyCoreBridge.nativeStopMediaSession(aid) }
            runCatching { org.unify.app.audio.UnifyAudioSessionService.stop(this) }
        }
        releaseDecoder()
        finish()
    }

    override fun onDestroy() {
        uiHandler.removeCallbacks(autoHideRunnable)
        uiHandler.removeCallbacks(longPressRunnable)
        uiHandler.removeCallbacks(inputErrorHideRunnable)
        decoderGen.incrementAndGet()
        decoderJob?.cancel()
        decoderJob = null
        inputWorkerJob?.cancel()
        if (isFinishing && !stopped) {
            stopped = true
            if (sessionId.isNotEmpty()) {
                runCatching { UnifyCoreBridge.nativeStopMediaSession(sessionId) }
            }
        }
        releaseDecoder()
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        const val EXTRA_SESSION_ID = "session_id"
        const val EXTRA_PEER_ID = "peer_id"
        const val EXTRA_WIDTH = "width"
        const val EXTRA_HEIGHT = "height"
        const val EXTRA_FPS = "fps"

        private const val HUD_AUTO_HIDE_MS = 3_000L
        private const val INPUT_MOVE_INTERVAL_MS = 16L
        private const val INPUT_ERROR_THROTTLE_MS = 4_000L
        private const val INPUT_ERROR_SHOW_MS = 2_800L
        private const val LONG_PRESS_MS = 450L
        private const val TAP_TIMEOUT_MS = 250L
        private const val TOUCH_SLOP_DP = 12
        private const val SCROLL_WHEEL_PER_DP = 4.0f

        // Obsidian Zinc + Signal Blue palette
        private val COLOR_BG = 0xFF09090B.toInt()
        private val COLOR_CARD = 0xF2141417.toInt()
        private val COLOR_HUD_BG = 0xE0141417.toInt()
        private val COLOR_ERROR_PILL_BG = 0xEB202024.toInt()
        private val COLOR_BORDER = 0xFF2A2A2F.toInt()
        private val COLOR_ACCENT = 0xFF3B82F6.toInt()
        private const val COLOR_ACCENT_SOFT = 0x333B82F6
        private val COLOR_PILL_BG = 0xFF202024.toInt()
        private val COLOR_LIVE = 0xFF22C55E.toInt()
        private val COLOR_DANGER = 0xD9EF4444.toInt()
        private val COLOR_MUTED = 0xFFA1A1AA.toInt()
        private val COLOR_HINT = 0xFFD4D4D8.toInt()
        private val COLOR_STEP_IDLE = 0xFF52525B.toInt()
    }
}
