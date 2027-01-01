package org.unify.app.audio

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack

/**
 * Real M12 AudioTrack receiver for streaming permitted PC playback audio (PCM 16-bit).
 */
class UnifyAudioPlayback(
    private val sampleRateHz: Int = 48_000,
    private val channelCount: Int = 2,
    private val latencyMs: Int = 100,
) {
    private val lock = Any()
    private var track: AudioTrack? = null

    fun start(): Boolean = synchronized(lock) {
        if (track != null) return@synchronized true
        val channelMask = if (channelCount == 1) {
            AudioFormat.CHANNEL_OUT_MONO
        } else {
            AudioFormat.CHANNEL_OUT_STEREO
        }
        val minBuf = AudioTrack.getMinBufferSize(
            sampleRateHz,
            channelMask,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuf <= 0) return@synchronized false
        val audioTrack = AudioTrack.Builder()
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build(),
            )
            .setAudioFormat(
                AudioFormat.Builder()
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .setSampleRate(sampleRateHz)
                    .setChannelMask(channelMask)
                    .build(),
            )
            .setBufferSizeInBytes(maxOf(minBuf, sampleRateHz * channelCount * 2 * latencyMs / 1000))
            .setTransferMode(AudioTrack.MODE_STREAM)
            .build()
        track = audioTrack
        audioTrack.play()
        true
    }

    fun writePcm(samples: ShortArray, count: Int = samples.size): Int = synchronized(lock) {
        val output = track ?: return@synchronized 0
        var written = 0
        while (written < count) {
            val result = output.write(samples, written, count - written, AudioTrack.WRITE_BLOCKING)
            if (result <= 0) break
            written += result
        }
        written
    }

    fun setVolume(volume: Float) {
        synchronized(lock) {
            track?.setVolume(volume.coerceIn(0f, 1f))
        }
    }

    fun stop() {
        synchronized(lock) {
            val output = track ?: return@synchronized
            try {
                output.stop()
            } catch (_: IllegalStateException) {
                // Already stopped.
            }
            try {
                output.flush()
            } catch (_: IllegalStateException) {
                // Already released or uninitialized.
            }
            output.release()
            track = null
        }
    }
}
