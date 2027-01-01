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
import android.hardware.camera2.CaptureRequest
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.util.Log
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
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

/**
 * Continuity Camera foreground service (Camera2 -> MediaCodec AVC -> PeerRuntime `android_camera`).
 * Requires explicit camera consent and shows a persistent Stop notification while active.
 */
class UnifyCameraStreamService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val stopping = AtomicBoolean(false)
    private val switching = AtomicBoolean(false)
    private val cameraGeneration = AtomicInteger(0)
    private val cameraLock = Any()

    @Volatile private var sessionId: String? = null
    @Volatile private var currentUseFront: Boolean = true
    @Volatile private var activeCodec: MediaCodec? = null
    @Volatile private var activeSurface: Surface? = null
    private var activeCamera: CameraDevice? = null
    private var activeCaptureSession: CameraCaptureSession? = null
    private var bgThread: HandlerThread? = null
    private var bgHandler: Handler? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            STOP -> {
                requestStop()
                return START_NOT_STICKY
            }
            ACTION_SWITCH_CAMERA -> {
                if (sessionId != null && !stopping.get()) {
                    val targetFront = !currentUseFront
                    currentUseFront = targetFront
                    scope.launch { switchCameraLens(targetFront) }
                }
                return START_NOT_STICKY
            }
        }
        if (sessionId != null) return START_NOT_STICKY
        val id = intent?.getStringExtra(EXTRA_SESSION) ?: return START_NOT_STICKY.also { stopSelf() }
        val useFront = intent.getBooleanExtra(EXTRA_FRONT, true)
        val rawWidth = intent.getIntExtra(EXTRA_WIDTH, 1280)
        val rawHeight = intent.getIntExtra(EXTRA_HEIGHT, 720)
        // Align to multiples of 8 for hardware AVC encoders (Qualcomm/Exynos/MediaTek requirement).
        val width = (rawWidth.coerceIn(320, 1920) and 7.inv()).coerceAtLeast(320)
        val height = (rawHeight.coerceIn(240, 1080) and 7.inv()).coerceAtLeast(240)
        val fps = intent.getIntExtra(EXTRA_FPS, 30).coerceIn(15, 60)
        val rawBitrate = if (intent.hasExtra(EXTRA_BITRATE_KBPS)) {
            intent.getIntExtra(EXTRA_BITRATE_KBPS, 3000)
        } else {
            intent.getIntExtra(EXTRA_BITRATE, 3000)
        }
        val bitrateKbps = rawBitrate.coerceIn(500, 10_000)

        sessionId = id
        currentUseFront = useFront
        try {
            val nm = getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(NotificationChannel(CHANNEL, "Continuity Camera", NotificationManager.IMPORTANCE_LOW))
            val stopIntent = PendingIntent.getService(
                this, NOTIFICATION_ID, Intent(this, UnifyCameraStreamService::class.java).setAction(STOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val openIntent = PendingIntent.getActivity(
                this, OPEN_REQUEST_CODE, Intent(this, MainActivity::class.java),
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
            startForeground(NOTIFICATION_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA)
        } catch (e: Exception) {
            UnifyCoreBridge.nativeFailMediaSession(id, conciseError("Camera service unavailable", e))
            requestStop()
            return START_NOT_STICKY
        }
        bgThread = HandlerThread("unify-camera-stream").apply { start() }
        bgHandler = Handler(bgThread!!.looper)
        scope.launch { streamCamera(id, useFront, width, height, fps, bitrateKbps) }
        return START_NOT_STICKY
    }

    private fun requestStop() {
        stopping.set(true)
        sessionId?.let { UnifyCoreBridge.nativeStopMediaSession(it) }
        stopSelf()
    }

    private fun createConfiguredEncoder(width: Int, height: Int, fps: Int, bitrateKbps: Int): MediaCodec {
        val bitrateBps = bitrateKbps * 1000
        val lowLatencyFormat = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
            setInteger(MediaFormat.KEY_BIT_RATE, bitrateBps)
            setInteger(MediaFormat.KEY_BITRATE_MODE, MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_CBR)
            setInteger(MediaFormat.KEY_FRAME_RATE, fps)
            setFloat(MediaFormat.KEY_MAX_FPS_TO_ENCODER, fps.toFloat())
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2)
            setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline)
            setLong(MediaFormat.KEY_REPEAT_PREVIOUS_FRAME_AFTER, 100_000L)
            setInteger(MediaFormat.KEY_PRIORITY, 0)
            setInteger(MediaFormat.KEY_OPERATING_RATE, fps)
            if (Build.VERSION.SDK_INT >= 23) setInteger(MediaFormat.KEY_LATENCY, 1)
            if (Build.VERSION.SDK_INT >= 30) setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
        }
        val primary = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        try {
            primary.configure(lowLatencyFormat, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            return primary
        } catch (e: Exception) {
            Log.w(TAG, "Low-latency encoder config failed, falling back to baseline: ${e.message}")
            runCatching { primary.release() }
        }
        val fallbackFormat = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
            setInteger(MediaFormat.KEY_BIT_RATE, bitrateBps)
            setInteger(MediaFormat.KEY_FRAME_RATE, fps)
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2)
            setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline)
        }
        val fallback = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        try {
            fallback.configure(fallbackFormat, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            return fallback
        } catch (e: Exception) {
            runCatching { fallback.release() }
            throw e
        }
    }

    private fun closeCameraLocked() {
        val session = activeCaptureSession
        activeCaptureSession = null
        val dev = activeCamera
        activeCamera = null
        runCatching { session?.stopRepeating() }
        runCatching { session?.close() }
        runCatching { dev?.close() }
    }

    @SuppressLint("MissingPermission")
    private fun openCameraOnSurface(useFront: Boolean, targetSurface: Surface, requestSyncOnReady: Boolean) {
        val camMgr = getSystemService(CameraManager::class.java)
        val desiredFacing = if (useFront) CameraCharacteristics.LENS_FACING_FRONT else CameraCharacteristics.LENS_FACING_BACK
        val camId = camMgr.cameraIdList.firstOrNull { cid ->
            camMgr.getCameraCharacteristics(cid).get(CameraCharacteristics.LENS_FACING) == desiredFacing
        } ?: camMgr.cameraIdList.firstOrNull() ?: error("No camera found on device")

        val characteristics = camMgr.getCameraCharacteristics(camId)
        val orientation = characteristics.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 0
        sensorOrientation = orientation
        Log.i(TAG, "Opening camera id=$camId facing=${if (useFront) "front" else "back"} sensorOrientation=$orientation")

        val stabModes = characteristics.get(CameraCharacteristics.CONTROL_AVAILABLE_VIDEO_STABILIZATION_MODES)
        val supportsStabOff = stabModes == null || stabModes.contains(CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE_OFF)
        val afModes = characteristics.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES)
        val supportsContinuousVideoAf = afModes?.contains(CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO) == true

        val myGen = cameraGeneration.incrementAndGet()
        synchronized(cameraLock) { closeCameraLocked() }

        val openLatch = CountDownLatch(1)
        var openedDevice: CameraDevice? = null
        var openErrorCode: Int? = null

        camMgr.openCamera(
            camId,
            object : CameraDevice.StateCallback() {
                override fun onOpened(dev: CameraDevice) {
                    if (stopping.get() || myGen != cameraGeneration.get()) {
                        runCatching { dev.close() }
                    } else {
                        openedDevice = dev
                    }
                    openLatch.countDown()
                }

                override fun onDisconnected(dev: CameraDevice) {
                    runCatching { dev.close() }
                    if (myGen == cameraGeneration.get() && !stopping.get() && !switching.get()) {
                        requestStop()
                    }
                    openLatch.countDown()
                }

                override fun onError(dev: CameraDevice, error: Int) {
                    openErrorCode = error
                    runCatching { dev.close() }
                    if (myGen == cameraGeneration.get() && !stopping.get() && !switching.get()) {
                        requestStop()
                    }
                    openLatch.countDown()
                }
            },
            bgHandler,
        )

        if (!openLatch.await(5, TimeUnit.SECONDS)) {
            cameraGeneration.compareAndSet(myGen, myGen + 1)
            error("Camera open timed out after 5s")
        }
        val dev = openedDevice ?: error(
            if (openErrorCode != null) "Camera open failed (error $openErrorCode)" else "Camera open failed",
        )
        if (stopping.get() || myGen != cameraGeneration.get()) {
            runCatching { dev.close() }
            return
        }
        synchronized(cameraLock) { activeCamera = dev }

        val req = dev.createCaptureRequest(CameraDevice.TEMPLATE_RECORD).apply {
            addTarget(targetSurface)
            if (supportsStabOff) {
                set(CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE, CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE_OFF)
            }
            if (supportsContinuousVideoAf) {
                set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO)
            }
        }
        @Suppress("DEPRECATION")
        dev.createCaptureSession(
            listOf(targetSurface),
            object : CameraCaptureSession.StateCallback() {
                override fun onConfigured(s: CameraCaptureSession) {
                    if (stopping.get() || myGen != cameraGeneration.get()) {
                        runCatching { s.close() }
                        return
                    }
                    synchronized(cameraLock) { activeCaptureSession = s }
                    runCatching { s.setRepeatingRequest(req.build(), null, bgHandler) }
                    if (requestSyncOnReady) {
                        runCatching {
                            activeCodec?.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) })
                        }
                    }
                }

                override fun onConfigureFailed(s: CameraCaptureSession) {
                    Log.w(TAG, "Camera capture session configure failed for id=$camId")
                    if (myGen == cameraGeneration.get() && !stopping.get() && !switching.get()) {
                        requestStop()
                    }
                }
            },
            bgHandler,
        )
    }

    private fun switchCameraLens(useFront: Boolean) {
        val surface = activeSurface ?: return
        if (stopping.get()) return
        if (!switching.compareAndSet(false, true)) return
        try {
            openCameraOnSurface(useFront, surface, requestSyncOnReady = true)
        } catch (e: Exception) {
            Log.w(TAG, "Camera lens switch failed: ${e.message}")
            sessionId?.let { id ->
                UnifyCoreBridge.nativeFailMediaSession(id, conciseError("Camera switch failed", e))
            }
            requestStop()
        } finally {
            switching.set(false)
        }
    }

    private fun streamCamera(id: String, useFront: Boolean, width: Int, height: Int, fps: Int, bitrateKbps: Int) {
        var codec: MediaCodec? = null
        var surface: Surface? = null
        try {
            val encoder = createConfiguredEncoder(width, height, fps, bitrateKbps)
            codec = encoder
            activeCodec = encoder
            val inputSurface = encoder.createInputSurface()
            surface = inputSurface
            activeSurface = inputSurface
            encoder.start()

            val started = UnifyCoreBridge.nativeStartScreenSource(id, width, height)
            check(started == "ok" && !stopping.get()) {
                if (started.startsWith("error:")) started.removePrefix("error:").trim() else "Remote camera viewer unavailable"
            }

            openCameraOnSurface(useFront, inputSurface, requestSyncOnReady = false)

            // Bounded sender queue decouples MediaCodec drain from socket writes.
            data class OutPacket(val seq: Long, val tsUs: Long, val key: Boolean, val data: ByteArray)
            val queue = ArrayBlockingQueue<OutPacket>(4)
            val sendFailed = AtomicBoolean(false)
            val senderThread = Thread {
                var currentBitrate = bitrateKbps * 1000
                var slowWrites = 0
                try {
                    while (!stopping.get() && !sendFailed.get()) {
                        val pkt = queue.poll(100, TimeUnit.MILLISECONDS) ?: continue
                        val sentAt = System.nanoTime()
                        val ok = UnifyCoreBridge.nativeSendScreenPacket(id, pkt.seq, pkt.tsUs, if (pkt.key) 1 else 0, pkt.data) == 1
                        if (!ok) {
                            sendFailed.set(true)
                            break
                        }
                        val writeMillis = (System.nanoTime() - sentAt) / 1_000_000
                        slowWrites = if (writeMillis > (1500 / fps)) slowWrites + 1 else 0
                        if (slowWrites >= 4 && currentBitrate > 500_000) {
                            currentBitrate = (currentBitrate * 4 / 5).coerceAtLeast(500_000)
                            runCatching {
                                encoder.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, currentBitrate) })
                            }
                            slowWrites = 0
                        }
                    }
                } catch (_: InterruptedException) {
                    // Stopping cleanly.
                } catch (_: Throwable) {
                    sendFailed.set(true)
                }
            }.apply { name = "unify-camera-tx"; isDaemon = true; start() }

            val info = MediaCodec.BufferInfo()
            var config = ByteArray(0)
            var sequence = 0L
            var lastCheck = 0L
            try {
                while (!stopping.get() && !sendFailed.get()) {
                    val now = System.currentTimeMillis()
                    if (now - lastCheck > 300) {
                        if (UnifyCoreBridge.nativeMediaSessionActive(id) != 1) break
                        lastCheck = now
                    }
                    val idx = encoder.dequeueOutputBuffer(info, 20_000)
                    if (idx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                        config = listOfNotNull(
                            encoder.outputFormat.getByteBuffer("csd-0"),
                            encoder.outputFormat.getByteBuffer("csd-1"),
                        ).fold(ByteArray(0)) { acc, b -> acc + annexB(bytesOf(b)) }
                    } else if (idx >= 0) {
                        val raw = try {
                            encoder.getOutputBuffer(idx)?.let { b ->
                                b.position(info.offset)
                                b.limit(info.offset + info.size)
                                bytesOf(b)
                            } ?: ByteArray(0)
                        } finally {
                            encoder.releaseOutputBuffer(idx, false)
                        }
                        if (raw.isEmpty()) continue
                        val data = annexB(raw)
                        if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) { config = data; continue }
                        val key = info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
                        val packet = if (key && config.isNotEmpty()) config + data else data
                        if (packet.size > 900_000) {
                            runCatching {
                                encoder.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) })
                            }
                            continue
                        }
                        val out = OutPacket(sequence++, info.presentationTimeUs.coerceAtLeast(0), key, packet)
                        if (!queue.offer(out)) {
                            // Drop oldest queued delta frame so latency stays low; request a fresh IDR
                            // whenever a delta frame is discarded.
                            val dropped = queue.poll()
                            if (dropped != null && dropped.key) {
                                queue.offer(dropped)
                            } else {
                                queue.offer(out)
                                if (dropped != null && !key) {
                                    runCatching {
                                        encoder.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) })
                                    }
                                }
                            }
                        }
                    }
                }
            } finally {
                sendFailed.set(true)
                runCatching { senderThread.interrupt() }
                runCatching { senderThread.join(500) }
            }
        } catch (e: Exception) {
            Log.w(TAG, "Camera stream failed", e)
            UnifyCoreBridge.nativeFailMediaSession(id, conciseError("Camera capture failed", e))
        } finally {
            stopping.set(true)
            cameraGeneration.incrementAndGet()
            UnifyCoreBridge.nativeStopMediaSession(id)
            synchronized(cameraLock) { closeCameraLocked() }
            activeCodec = null
            activeSurface = null
            runCatching { codec?.stop() }
            runCatching { codec?.release() }
            runCatching { surface?.release() }
            bgThread?.quitSafely()
            bgThread = null
            bgHandler = null
            stopSelf()
        }
    }

    private fun conciseError(prefix: String, e: Throwable): String {
        val raw = e.message?.replace(Regex("\\s+"), " ")?.trim().orEmpty()
        val detail = if (raw.isNotEmpty()) raw.take(110) else e.javaClass.simpleName
        return "$prefix: $detail"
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
        cameraGeneration.incrementAndGet()
        sessionId?.let { UnifyCoreBridge.nativeStopMediaSession(it) }
        synchronized(cameraLock) { closeCameraLocked() }
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        private const val TAG = "UnifyCameraStream"
        private const val CHANNEL = "unify_continuity_camera"
        private const val NOTIFICATION_ID = 4230
        private const val OPEN_REQUEST_CODE = 4231
        private const val STOP = "org.unify.app.STOP_CAMERA"
        const val ACTION_SWITCH_CAMERA = "org.unify.app.SWITCH_CAMERA"
        const val EXTRA_SESSION = "session"
        const val EXTRA_FRONT = "front"
        const val EXTRA_WIDTH = "width"
        const val EXTRA_HEIGHT = "height"
        const val EXTRA_FPS = "fps"
        const val EXTRA_BITRATE = "bitrate"
        const val EXTRA_BITRATE_KBPS = "bitrate_kbps"

        @Volatile var sensorOrientation: Int = 0
            private set

        fun start(
            context: Context,
            session: String,
            useFront: Boolean = true,
            width: Int = 1280,
            height: Int = 720,
            fps: Int = 30,
            bitrate: Int = 3000,
        ) {
            context.startForegroundService(
                Intent(context, UnifyCameraStreamService::class.java)
                    .putExtra(EXTRA_SESSION, session)
                    .putExtra(EXTRA_FRONT, useFront)
                    .putExtra(EXTRA_WIDTH, width)
                    .putExtra(EXTRA_HEIGHT, height)
                    .putExtra(EXTRA_FPS, fps)
                    .putExtra(EXTRA_BITRATE, bitrate)
                    .putExtra(EXTRA_BITRATE_KBPS, bitrate),
            )
        }

        fun switchCamera(context: Context) {
            context.startService(Intent(context, UnifyCameraStreamService::class.java).setAction(ACTION_SWITCH_CAMERA))
        }

        fun stop(context: Context) {
            context.startService(Intent(context, UnifyCameraStreamService::class.java).setAction(STOP))
        }
    }
}
