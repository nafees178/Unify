package org.unify.app.alarm

import android.content.Context
import android.media.Ringtone
import android.media.RingtoneManager
import android.os.Build
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Real M17 Find My Device alarm/vibration controller.
 * Respects OS/DND audio settings and provides an immediate network-independent local stop.
 */
object UnifyAlarm {
    @Volatile
    private var activeRingtone: Ringtone? = null

    private val _isRinging = MutableStateFlow(false)
    val isRinging: StateFlow<Boolean> = _isRinging.asStateFlow()

    fun startLocalRing(context: Context, vibrate: Boolean = true): Boolean {
        stopLocalRing(context)
        val uri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM)
            ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE)
            ?: return false
        val ringtone = RingtoneManager.getRingtone(context, uri) ?: return false
        try {
            ringtone.play()
            activeRingtone = ringtone
            _isRinging.value = true
        } catch (_: Exception) {
            _isRinging.value = false
            return false
        }
        if (vibrate) {
            try {
                triggerVibration(context)
            } catch (_: Exception) {
                // Audio can still ring when vibration is unavailable.
            }
        }
        return true
    }

    fun stopLocalRing(context: Context) {
        try {
            activeRingtone?.stop()
        } catch (_: Exception) {
            // Ignore stop errors if already released.
        }
        activeRingtone = null
        _isRinging.value = false
        try {
            getVibrator(context)?.cancel()
        } catch (_: Exception) {
            // Vibration may be unavailable or restricted.
        }
    }

    private fun triggerVibration(context: Context) {
        val vibrator = getVibrator(context) ?: return
        if (!vibrator.hasVibrator()) return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            vibrator.vibrate(VibrationEffect.createWaveform(longArrayOf(0, 400, 200, 400), -1))
        } else {
            @Suppress("DEPRECATION")
            vibrator.vibrate(600)
        }
    }

    private fun getVibrator(context: Context): Vibrator? {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val vm = context.getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as? VibratorManager
            vm?.defaultVibrator
        } else {
            @Suppress("DEPRECATION")
            context.getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
        }
    }
}
