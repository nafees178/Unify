package org.unify.app.media

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.view.Surface
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.unify.app.MainActivity
import org.unify.bridge.UnifyCoreBridge
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Real Continuity Camera foreground service (Camera2 -> MediaCodec AVC -> PeerRuntime `android_camera`).
 * Requires explicit camera consent and shows a persistent Stop notification while active.
 */
class UnifyCameraStreamService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val stopping = AtomicBoolean(false)
    @Volatile private var sessionId: String? = null
    private var bgThread: HandlerThread? = null
    private var bgHandler: Handler? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == STOP) {
            requestStop()
            return START_NOT_STICKY
        }
        if (sessionId != null) return START_NOT_STICKY
        val id = intent?.getStringExtra(EXTRA_SESSION) ?: return START_NOT_STICKY.also { stopSelf() }
        val useFront = intent.getBooleanExtra(EXTRA_FRONT, true)
        val width = intent.getIntExtra(EXTRA_WIDTH, 1280).coerceIn(320, 1920)
        val height = intent.getIntExtra(EXTRA_HEIGHT, 720).coerceIn(240, 1080)
        val fps = intent.getIntExtra(EXTRA_FPS, 30).coerceIn(15, 60)
        val bitrate = intent.getIntExtra(EXTRA_BITRATE, 3000).coerceIn(500, 10_000)
        sessionId = id
        try {
            val nm = getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(NotificationChannel(CHANNEL, "Continuity Camera", NotificationManager.IMPORTANCE_LOW))
            val stopIntent = PendingIntent.getService(
                this, 4220, Intent(this, UnifyCameraStreamService::class.java).setAction(STOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val openIntent = PendingIntent.getActivity(
                this, 4221, Intent(this, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val notif = Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_menu_camera)
                .setContentTitle("Unify webcam active")
                .setContentText("Your camera is streaming to a paired PC")
                .setContentIntent(openIntent)
                .addAction(Notification.Action.Builder(null, "Stop", stopIntent).build())
                .setOngoing(true)
                .build()
            startForeground(4220, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA)
        } catch (_: Exception) {
            requestStop()
            return START_NOT_STICKY
        }
        bgThread = HandlerThread("unify-camera-stream").apply { start() }
        bgHandler = Handler(bgThread!!.looper)
        scope.launch { streamCamera(id, useFront, width, height, fps, bitrate) }
        return START_NOT_STICKY
    }

    private fun requestStop() {
        stopping.set(true)
        sessionId?.let { UnifyCoreBridge.nativeStopMediaSession(it) }
        stopSelf()
    }

    @SuppressLint("MissingPermission")
    private fun streamCamera(id: String, useFront: Boolean, width: Int, height: Int, fps: Int, bitrate: Int) {
        var codec: MediaCodec? = null
        var surface: Surface? = null
        var camera: CameraDevice? = null
        var captureSession: CameraCaptureSession? = null
        try {
            val camMgr = getSystemService(CameraManager::class.java)
            val desiredFacing = if (useFront) CameraCharacteristics.LENS_FACING_FRONT else CameraCharacteristics.LENS_FACING_BACK
            val camId = camMgr.cameraIdList.firstOrNull { cid ->
                camMgr.getCameraCharacteristics(cid).get(CameraCharacteristics.LENS_FACING) == desiredFacing
            } ?: camMgr.cameraIdList.firstOrNull() ?: error("No camera found")

            codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
            val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height).apply {
                setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
                setInteger(MediaFormat.KEY_BIT_RATE, bitrate * 1000)
                setInteger(MediaFormat.KEY_FRAME_RATE, fps)
                setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)
                setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline)
            }
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            surface = codec.createInputSurface()
            codec.start()

            val started = UnifyCoreBridge.nativeStartScreenSource(id, width, height)
            check(started == "ok" && !stopping.get()) { "Remote camera viewer unavailable" }

            val openLatch = java.util.concurrent.CountDownLatch(1)
            camMgr.openCamera(
                camId,
                object : CameraDevice.StateCallback() {
                    override fun onOpened(dev: CameraDevice) { camera = dev; openLatch.countDown() }
                    override fun onDisconnected(dev: CameraDevice) { dev.close(); requestStop(); openLatch.countDown() }
                    override fun onError(dev: CameraDevice, error: Int) { dev.close(); requestStop(); openLatch.countDown() }
                },
                bgHandler,
            )
            openLatch.await()
            val dev = camera ?: error("Camera open failed")
            val targetSurface = surface!!
            val req = dev.createCaptureRequest(CameraDevice.TEMPLATE_RECORD).apply {
                addTarget(targetSurface)
            }
            @Suppress("DEPRECATION")
            dev.createCaptureSession(
                listOf(targetSurface),
                object : CameraCaptureSession.StateCallback() {
                    override fun onConfigured(s: CameraCaptureSession) {
                        captureSession = s
                        runCatching { s.setRepeatingRequest(req.build(), null, bgHandler) }
                    }
                    override fun onConfigureFailed(s: CameraCaptureSession) { requestStop() }
                },
                bgHandler,
            )

            val info = MediaCodec.BufferInfo()
            var config = ByteArray(0)
            var sequence = 0L
            var lastCheck = 0L
            while (!stopping.get()) {
                if (System.currentTimeMillis() - lastCheck > 300) {
                    if (UnifyCoreBridge.nativeMediaSessionActive(id) != 1) break
                    lastCheck = System.currentTimeMillis()
                }
                val idx = codec.dequeueOutputBuffer(info, 20_000)
                if (idx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    config = listOfNotNull(
                        codec.outputFormat.getByteBuffer("csd-0"),
                        codec.outputFormat.getByteBuffer("csd-1"),
                    ).fold(ByteArray(0)) { acc, b -> acc + annexB(bytesOf(b)) }
                } else if (idx >= 0) {
                    val raw = try {
                        codec.getOutputBuffer(idx)?.let { b ->
                            b.position(info.offset)
                            b.limit(info.offset + info.size)
                            bytesOf(b)
                        } ?: ByteArray(0)
                    } finally {
                        codec.releaseOutputBuffer(idx, false)
                    }
                    if (raw.isEmpty()) continue
                    val data = annexB(raw)
                    if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) { config = data; continue }
                    val key = info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
                    val packet = if (key && config.isNotEmpty()) config + data else data
                    if (packet.size > 900_000) {
                        codec.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) })
                        continue
                    }
                    if (UnifyCoreBridge.nativeSendScreenPacket(id, sequence++, info.presentationTimeUs.coerceAtLeast(0), if (key) 1 else 0, packet) != 1) {
                        break
                    }
                }
            }
        } catch (_: Exception) {
            UnifyCoreBridge.nativeFailMediaSession(id, "Camera capture could not start")
        } finally {
            UnifyCoreBridge.nativeStopMediaSession(id)
            runCatching { captureSession?.close() }
            runCatching { camera?.close() }
            runCatching { codec?.stop() }
            runCatching { codec?.release() }
            runCatching { surface?.release() }
            bgThread?.quitSafely()
            stopSelf()
        }
    }

    private fun bytesOf(buf: ByteBuffer) = ByteArray(buf.remaining()).also { buf.get(it) }

    private fun annexB(bytes: ByteArray): ByteArray {
        if (bytes.size >= 4 && bytes[0] == 0.toByte() && bytes[1] == 0.toByte() && (bytes[2] == 1.toByte() || (bytes[2] == 0.toByte() && bytes[3] == 1.toByte()))) return bytes
        val out = ByteArrayOutputStream()
        val buf = ByteBuffer.wrap(bytes)
        while (buf.remaining() >= 4) {
            val len = buf.int
            if (len <= 0 || len > buf.remaining()) break
            out.write(byteArrayOf(0, 0, 0, 1))
            out.write(ByteArray(len).also { buf.get(it) })
        }
        return out.toByteArray()
    }

    override fun onDestroy() {
        stopping.set(true)
        sessionId?.let { UnifyCoreBridge.nativeStopMediaSession(it) }
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "unify_continuity_camera"
        private const val STOP = "org.unify.app.STOP_CAMERA"
        const val EXTRA_SESSION = "session"
        const val EXTRA_FRONT = "front"
        const val EXTRA_WIDTH = "width"
        const val EXTRA_HEIGHT = "height"
        const val EXTRA_FPS = "fps"
        const val EXTRA_BITRATE = "bitrate"

        fun start(context: Context, session: String, useFront: Boolean = true, width: Int = 1280, height: Int = 720, fps: Int = 30, bitrate: Int = 3000) {
            context.startForegroundService(
                Intent(context, UnifyCameraStreamService::class.java)
                    .putExtra(EXTRA_SESSION, session)
                    .putExtra(EXTRA_FRONT, useFront)
                    .putExtra(EXTRA_WIDTH, width)
                    .putExtra(EXTRA_HEIGHT, height)
                    .putExtra(EXTRA_FPS, fps)
                    .putExtra(EXTRA_BITRATE, bitrate),
            )
        }

        fun stop(context: Context) {
            context.startService(Intent(context, UnifyCameraStreamService::class.java).setAction(STOP))
        }
    }
}
