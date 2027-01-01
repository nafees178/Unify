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
    @Volatile private var recorder: AudioRecord? = null

    @SuppressLint("MissingPermission")
    fun start(): Boolean {
        val minBuf = AudioRecord.getMinBufferSize(
            sampleRateHz,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuf <= 0) return false
        val sources = intArrayOf(
            MediaRecorder.AudioSource.VOICE_COMMUNICATION,
            MediaRecorder.AudioSource.MIC,
        )
        for (source in sources) {
            val rec = try {
                AudioRecord(
                    source,
                    sampleRateHz,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT,
                    minBuf * 2,
                )
            } catch (_: IllegalArgumentException) {
                continue
            } catch (_: UnsupportedOperationException) {
                continue
            }
            if (rec.state != AudioRecord.STATE_INITIALIZED) {
                rec.release()
                continue
            }
            try {
                rec.startRecording()
            } catch (_: IllegalStateException) {
                rec.release()
                continue
            }
            if (rec.recordingState == AudioRecord.RECORDSTATE_RECORDING) {
                recorder = rec
                return true
            }
            try {
                rec.stop()
            } catch (_: IllegalStateException) {
                // Ignore if never started.
            }
            rec.release()
        }
        return false
    }

    fun readChunk(out: ShortArray, count: Int = out.size): Int {
        val size = count.coerceIn(0, out.size)
        if (size == 0) return 0
        return recorder?.read(out, 0, size) ?: 0
    }

    fun stop() {
        val rec = recorder
        recorder = null
        try {
            rec?.stop()
        } catch (_: IllegalStateException) {
            // Already stopped.
        }
        rec?.release()
    }
}
