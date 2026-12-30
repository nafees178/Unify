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
) {
    private var track: AudioTrack? = null

    fun start(): Boolean {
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
        if (minBuf <= 0) return false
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
            .setBufferSizeInBytes(minBuf * 2)
            .setTransferMode(AudioTrack.MODE_STREAM)
            .build()
        track = audioTrack
        audioTrack.play()
        return true
    }

    fun writePcm(samples: ShortArray, count: Int = samples.size): Int {
        return track?.write(samples, 0, count) ?: 0
    }

    fun stop() {
        try {
            track?.stop()
        } catch (_: IllegalStateException) {
            // Already stopped.
        }
        track?.release()
        track = null
    }
}
