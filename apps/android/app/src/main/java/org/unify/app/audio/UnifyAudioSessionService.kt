package org.unify.app.audio

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.IBinder
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.unify.app.MainActivity
import org.unify.bridge.UnifyCoreBridge
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.roundToInt

/** Owns one explicitly approved audio session. Capture and playback are distinct foreground modes. */
class UnifyAudioSessionService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val stopping = AtomicBoolean(false)
    @Volatile private var session: String? = null
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == STOP) { requestStop(); return START_NOT_STICKY }
        if (session != null) return START_NOT_STICKY
        val id = intent?.getStringExtra("session") ?: return START_NOT_STICKY.also { stopSelf() }
        val microphone = intent.getBooleanExtra("microphone", false)
        session = id
        try {
            if (microphone) check(checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED)
            val manager = getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(NotificationChannel(CHANNEL, "Audio streaming", NotificationManager.IMPORTANCE_LOW))
            val stop = PendingIntent.getService(this, 4220, Intent(this, UnifyAudioSessionService::class.java).setAction(STOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val open = PendingIntent.getActivity(this, 4221, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val note = Notification.Builder(this, CHANNEL).setSmallIcon(android.R.drawable.ic_btn_speak_now)
                .setContentTitle(if (microphone) "Unify microphone sharing" else "Unify audio streaming")
                .setContentText(if (microphone) "Microphone capture is active for the approved peer" else "Waiting for or receiving approved PC audio")
                .setContentIntent(open).addAction(Notification.Action.Builder(null, "Stop", stop).build()).setOngoing(true).build()
            startForeground(4220, note, if (microphone) ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE else ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        } catch (_: Exception) {
            UnifyCoreBridge.nativeFailMediaSession(id, "Audio foreground service permission unavailable")
            requestStop()
            return START_NOT_STICKY
        }
        scope.launch {
            try { if (microphone) transmitMicrophone(id) else receivePlayback(id) }
            catch (_: Exception) { if (!stopping.get()) UnifyCoreBridge.nativeFailMediaSession(id, "Android audio session failed") }
            finally { UnifyCoreBridge.nativeStopMediaSession(id); stopSelf() }
        }
        return START_NOT_STICKY
    }

    private suspend fun receivePlayback(id: String) {
        while (!stopping.get() && UnifyCoreBridge.nativeMediaSessionAlive(id) == 1 && UnifyCoreBridge.nativeMediaSessionActive(id) != 1) delay(100)
        if (stopping.get() || UnifyCoreBridge.nativeMediaSessionActive(id) != 1) return
        val prefs = getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
        val latency = prefs.getInt("latency_ms", 100).coerceIn(60, 200)
        val player = UnifyAudioPlayback(latencyMs = latency)
        check(player.start()) { "Audio output unavailable" }
        try {
            val buffered = java.io.ByteArrayOutputStream()
            val initialBytes = 48_000 * 2 * 2 * latency / 1000
            while (!stopping.get() && UnifyCoreBridge.nativeMediaSessionActive(id) == 1 && buffered.size() < initialBytes) {
                val chunk = UnifyCoreBridge.nativeTakeAudioPackets(id)
                if (chunk.isNotEmpty()) buffered.write(chunk) else delay(4)
            }
            fun play(bytes: ByteArray) {
                if (bytes.isEmpty()) return
                val shorts = ShortArray(bytes.size / 2)
                ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer().get(shorts)
                player.setVolume(if (prefs.getBoolean("muted", false)) 0f else prefs.getFloat("volume", 1f))
                check(player.writePcm(shorts) == shorts.size) { "AudioTrack write failed" }
            }
            play(buffered.toByteArray())
            while (!stopping.get() && UnifyCoreBridge.nativeMediaSessionActive(id) == 1) {
                val pcm = UnifyCoreBridge.nativeTakeAudioPackets(id)
                if (pcm.isEmpty()) delay(4) else play(pcm)
            }
        } finally { player.stop() }
    }

    private suspend fun transmitMicrophone(id: String) {
        val recorder = UnifyMicCapture()
        check(recorder.start()) { "Microphone capture unavailable" }
        try {
            check(UnifyCoreBridge.nativeStartAudioSource(id, 1) == "ok") { "Microphone receiver unavailable" }
            val prefs = getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
            var sequence = 0L
            val buffer = ShortArray(960)
            val readBuffer = ShortArray(960)
            val outBytes = ByteArray(1920)
            val outBuf = ByteBuffer.wrap(outBytes).order(ByteOrder.LITTLE_ENDIAN)
            var position = 0
            while (!stopping.get() && UnifyCoreBridge.nativeMediaSessionActive(id) == 1) {
                check(checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED)
                val remaining = buffer.size - position
                val count = recorder.readChunk(readBuffer, remaining)
                if (count == 0) {
                    delay(4)
                    continue
                }
                check(count > 0) { "AudioRecord read failed ($count)" }
                readBuffer.copyInto(buffer, position, 0, count)
                position += count
                if (position < buffer.size) continue
                val gain = if (prefs.getBoolean("mic_muted", false)) 0f else prefs.getFloat("mic_gain", 1f).coerceIn(0f, 2f)
                outBuf.clear()
                for (sample in buffer) outBuf.putShort((sample * gain).roundToInt().coerceIn(-32768, 32767).toShort())
                if (UnifyCoreBridge.nativeSendAudioPacket(id, sequence, sequence * 20_000L, outBytes) != 1) break
                sequence++
                position = 0
            }
        } finally { recorder.stop() }
    }

    private fun requestStop() { stopping.set(true); session?.let { UnifyCoreBridge.nativeStopMediaSession(it) }; stopSelf() }
    override fun onDestroy() { stopping.set(true); session?.let { UnifyCoreBridge.nativeStopMediaSession(it) }; scope.cancel(); super.onDestroy() }

    companion object {
        const val PREFERENCES = "audio_streaming"
        private const val CHANNEL = "unify_audio_streaming"
        private const val STOP = "org.unify.app.STOP_AUDIO"
        fun start(context: Context, id: String, microphone: Boolean) {
            context.startForegroundService(Intent(context, UnifyAudioSessionService::class.java).putExtra("session", id).putExtra("microphone", microphone))
        }
        fun stop(context: Context) { context.startService(Intent(context, UnifyAudioSessionService::class.java).setAction(STOP)) }
    }
}
