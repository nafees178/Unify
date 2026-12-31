package org.unify.app.media

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.view.Surface
import android.view.WindowManager
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.unify.app.MainActivity
import org.unify.bridge.UnifyCoreBridge
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.min

/** Captures a single user-approved display session and sends encoded AVC access units. */
class UnifyScreenCaptureService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val stopping = AtomicBoolean(false)
    @Volatile private var sessionId: String? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == STOP) {
            requestStop()
            return START_NOT_STICKY
        }
        if (sessionId != null) return START_NOT_STICKY
        val id = intent?.getStringExtra("session") ?: return START_NOT_STICKY.also { stopSelf() }
        val capture = if (Build.VERSION.SDK_INT >= 33) intent.getParcelableExtra("capture", Intent::class.java) else @Suppress("DEPRECATION") intent.getParcelableExtra("capture") as? Intent
        if (capture == null) { UnifyCoreBridge.nativeStopMediaSession(id); stopSelf(); return START_NOT_STICKY }
        sessionId = id
        try {
            val manager = getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(NotificationChannel(CHANNEL, "Screen sharing", NotificationManager.IMPORTANCE_LOW))
            val stop = PendingIntent.getService(this, 4210, Intent(this, UnifyScreenCaptureService::class.java).setAction(STOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val open = PendingIntent.getActivity(this, 4211, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val notification = Notification.Builder(this, CHANNEL).setSmallIcon(android.R.drawable.ic_menu_view)
                .setContentTitle("Unify screen sharing").setContentText("Your approved screen is being shared")
                .setContentIntent(open).addAction(Notification.Action.Builder(null, "Stop", stop).build()).setOngoing(true).build()
            startForeground(4210, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
        } catch (_: Exception) {
            requestStop()
            return START_NOT_STICKY
        }
        scope.launch {
            captureFrames(id, capture, intent.getIntExtra("width", 1280), intent.getIntExtra("height", 720), intent.getIntExtra("fps", 20), intent.getIntExtra("bitrate", 2000))
        }
        return START_NOT_STICKY
    }

    private fun requestStop() {
        stopping.set(true)
        sessionId?.let { UnifyCoreBridge.nativeStopMediaSession(it) }
        stopSelf()
    }

    private fun captureFrames(id: String, capture: Intent, requestedWidth: Int, requestedHeight: Int, fps: Int, bitrate: Int) {
        var projection: MediaProjection? = null
        var display: VirtualDisplay? = null
        var codec: MediaCodec? = null
        var surface: Surface? = null
        val callback = object : MediaProjection.Callback() {
            override fun onStop() { requestStop() }
        }
        try {
            val manager = getSystemService(MediaProjectionManager::class.java)
            projection = manager.getMediaProjection(Activity.RESULT_OK, capture) ?: error("Screen permission unavailable")
            projection.registerCallback(callback, Handler(Looper.getMainLooper()))
            val metrics = resources.displayMetrics
            val bounds = if (Build.VERSION.SDK_INT >= 30) getSystemService(WindowManager::class.java).maximumWindowMetrics.bounds else null
            val screenWidth = bounds?.width() ?: metrics.widthPixels
            val screenHeight = bounds?.height() ?: metrics.heightPixels
            val portrait = screenHeight > screenWidth
            val limitWidth = if (portrait) min(requestedWidth, requestedHeight) else maxOf(requestedWidth, requestedHeight)
            val limitHeight = if (portrait) maxOf(requestedWidth, requestedHeight) else min(requestedWidth, requestedHeight)
            val scale = min(min(limitWidth.toFloat() / screenWidth, limitHeight.toFloat() / screenHeight), 1f)
            val width = ((screenWidth * scale).toInt() / 2 * 2).coerceAtLeast(160)
            val height = ((screenHeight * scale).toInt() / 2 * 2).coerceAtLeast(160)
            codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
            val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height).apply {
                setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
                setInteger(MediaFormat.KEY_BIT_RATE, bitrate.coerceIn(250, 8000) * 1000)
                setInteger(MediaFormat.KEY_FRAME_RATE, fps.coerceIn(5, 30))
                setFloat(MediaFormat.KEY_MAX_FPS_TO_ENCODER, fps.coerceIn(5, 30).toFloat())
                setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)
                setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline)
                setLong(MediaFormat.KEY_REPEAT_PREVIOUS_FRAME_AFTER, 1_000_000L)
            }
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            surface = codec.createInputSurface()
            codec.start()
            val started = UnifyCoreBridge.nativeStartScreenSource(id, width, height)
            check(started == "ok" && !stopping.get()) { "Remote viewer is unavailable" }
            display = projection.createVirtualDisplay("Unify screen", width, height, metrics.densityDpi, DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, surface, null, null)
            val info = MediaCodec.BufferInfo()
            var config = ByteArray(0)
            var sequence = 0L
            var lastActivityCheck = 0L
            var currentBitrate = bitrate.coerceIn(250, 8000) * 1000
            var slowWrites = 0
            while (!stopping.get()) {
                if (System.currentTimeMillis() - lastActivityCheck > 250) {
                    if (UnifyCoreBridge.nativeMediaSessionActive(id) != 1) break
                    lastActivityCheck = System.currentTimeMillis()
                }
                val index = codec.dequeueOutputBuffer(info, 20_000)
                if (index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    config = listOfNotNull(codec.outputFormat.getByteBuffer("csd-0"), codec.outputFormat.getByteBuffer("csd-1")).fold(ByteArray(0)) { bytes, buffer -> bytes + annexB(bufferBytes(buffer)) }
                } else if (index >= 0) {
                    val bytes = try {
                        codec.getOutputBuffer(index)?.let { buffer -> buffer.position(info.offset); buffer.limit(info.offset + info.size); bufferBytes(buffer) } ?: ByteArray(0)
                    } finally { codec.releaseOutputBuffer(index, false) }
                    if (bytes.isEmpty()) continue
                    val data = annexB(bytes)
                    if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) { config = data; continue }
                    val key = info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
                    val packet = if (key && config.isNotEmpty()) config + data else data
                    if (packet.size > 900_000) {
                        codec.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) })
                        sequence++
                        continue
                    }
                    val sentAt = System.nanoTime()
                    if (UnifyCoreBridge.nativeSendScreenPacket(id, sequence++, info.presentationTimeUs.coerceAtLeast(0), if (key) 1 else 0, packet) != 1) break
                    val writeMillis = (System.nanoTime() - sentAt) / 1_000_000
                    slowWrites = if (writeMillis > 2000 / fps.coerceIn(5, 30)) slowWrites + 1 else 0
                    if (slowWrites >= 3 && currentBitrate > 250_000) {
                        currentBitrate = (currentBitrate * 3 / 4).coerceAtLeast(250_000)
                        runCatching { codec.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, currentBitrate) }) }
                        slowWrites = 0
                    }
                }
            }
        } catch (_: Exception) {
            // Native session state is cleared below; the viewer never reports unavailable frames as rendered.
        } finally {
            UnifyCoreBridge.nativeStopMediaSession(id)
            runCatching { display?.release() }
            runCatching { codec?.stop() }
            runCatching { codec?.release() }
            runCatching { surface?.release() }
            runCatching { projection?.unregisterCallback(callback); projection?.stop() }
            stopSelf()
        }
    }

    private fun bufferBytes(buffer: ByteBuffer): ByteArray = ByteArray(buffer.remaining()).also { buffer.get(it) }

    private fun annexB(bytes: ByteArray): ByteArray {
        if (bytes.size >= 4 && bytes[0] == 0.toByte() && bytes[1] == 0.toByte() && (bytes[2] == 1.toByte() || bytes[2] == 0.toByte() && bytes[3] == 1.toByte())) return bytes
        val output = java.io.ByteArrayOutputStream()
        val buffer = ByteBuffer.wrap(bytes)
        while (buffer.remaining() >= 4) {
            val count = buffer.int
            require(count > 0 && count <= buffer.remaining()) { "Invalid AVC access unit" }
            output.write(byteArrayOf(0, 0, 0, 1))
            output.write(ByteArray(count).also { buffer.get(it) })
        }
        require(!buffer.hasRemaining()) { "Invalid AVC access unit" }
        return output.toByteArray()
    }

    override fun onDestroy() {
        stopping.set(true)
        sessionId?.let { UnifyCoreBridge.nativeStopMediaSession(it) }
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "unify_screen_sharing"
        private const val STOP = "org.unify.app.STOP_SCREEN"

        fun start(context: Context, capture: Intent, session: String, width: Int, height: Int, fps: Int, bitrate: Int) {
            context.startForegroundService(Intent(context, UnifyScreenCaptureService::class.java).putExtra("capture", capture).putExtra("session", session)
                .putExtra("width", width).putExtra("height", height).putExtra("fps", fps).putExtra("bitrate", bitrate))
        }

        fun stop(context: Context) { context.startService(Intent(context, UnifyScreenCaptureService::class.java).setAction(STOP)) }
    }
}
