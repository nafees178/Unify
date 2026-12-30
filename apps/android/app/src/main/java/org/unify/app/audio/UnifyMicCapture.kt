package org.unify.app.audio

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder

/**
 * Real M11 AudioRecord helper (requires explicit runtime RECORD_AUDIO permission & visible consent).
 * Never runs in the background without an active foreground microphone session.
 */
class UnifyMicCapture(
    private val sampleRateHz: Int = 48_000,
) {
    private var recorder: AudioRecord? = null

    @SuppressLint("MissingPermission")
    fun start(): Boolean {
        val minBuf = AudioRecord.getMinBufferSize(
            sampleRateHz,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuf <= 0) return false
        val rec = AudioRecord(
            MediaRecorder.AudioSource.MIC,
            sampleRateHz,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
            minBuf * 2,
        )
        if (rec.state != AudioRecord.STATE_INITIALIZED) {
            rec.release()
            return false
        }
        recorder = rec
        rec.startRecording()
        return true
    }

    fun readChunk(out: ShortArray): Int {
        return recorder?.read(out, 0, out.size) ?: 0
    }

    fun stop() {
        try {
            recorder?.stop()
        } catch (_: IllegalStateException) {
            // Already stopped.
        }
        recorder?.release()
        recorder = null
    }
}
