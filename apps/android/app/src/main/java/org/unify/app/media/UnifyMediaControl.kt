package org.unify.app.media

import android.content.Context
import android.content.ComponentName
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import org.unify.app.notifications.UnifyNotificationListener
import android.media.AudioManager
import android.view.KeyEvent

/**
 * Real Android M15 media playback command dispatcher using standard AudioManager media keys.
 */
object UnifyMediaControl {
    fun sendMediaKey(context: Context, keyCode: Int): Boolean {
        val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return false
        am.dispatchMediaKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, keyCode))
        am.dispatchMediaKeyEvent(KeyEvent(KeyEvent.ACTION_UP, keyCode))
        return true
    }

    /** Remote control is limited to music volume or an OS-authorized active media session. */
    fun executeRemote(context: Context, command: String): Boolean {
        val audio = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return false
        val stream = AudioManager.STREAM_MUSIC
        if (command in setOf("vol_up", "vol_down", "mute")) {
            if (audio.isVolumeFixed) return false
            val direction = when (command) {
                "vol_up" -> AudioManager.ADJUST_RAISE
                "vol_down" -> AudioManager.ADJUST_LOWER
                else -> AudioManager.ADJUST_TOGGLE_MUTE
            }
            val before = audio.getStreamVolume(stream)
            val muted = audio.isStreamMute(stream)
            audio.adjustStreamVolume(stream, direction, 0)
            return when (command) {
                "vol_up" -> audio.getStreamVolume(stream) > before || before == audio.getStreamMaxVolume(stream)
                "vol_down" -> audio.getStreamVolume(stream) < before || before == audio.getStreamMinVolume(stream)
                else -> audio.isStreamMute(stream) != muted
            }
        }
        val manager = context.getSystemService(Context.MEDIA_SESSION_SERVICE) as? MediaSessionManager ?: return false
        val sessions = try {
            manager.getActiveSessions(ComponentName(context, UnifyNotificationListener::class.java))
        } catch (_: SecurityException) { return false }
        val session = sessions.firstOrNull { it.playbackState?.state == PlaybackState.STATE_PLAYING }
            ?: sessions.firstOrNull { it.playbackState?.state == PlaybackState.STATE_PAUSED } ?: return false
        val state = session.playbackState ?: return false
        val controls = session.transportControls
        val supported = when (command) {
            "play_pause" -> if (state.state == PlaybackState.STATE_PLAYING) PlaybackState.ACTION_PAUSE else PlaybackState.ACTION_PLAY
            "next" -> PlaybackState.ACTION_SKIP_TO_NEXT
            "prev" -> PlaybackState.ACTION_SKIP_TO_PREVIOUS
            else -> return false
        }
        if (state.actions and supported == 0L && !(command == "play_pause" && state.actions and PlaybackState.ACTION_PLAY_PAUSE != 0L)) return false
        when (command) {
            "play_pause" -> if (state.state == PlaybackState.STATE_PLAYING) controls.pause() else controls.play()
            "next" -> controls.skipToNext()
            "prev" -> controls.skipToPrevious()
        }
        return true
    }

    fun playPause(context: Context): Boolean = sendMediaKey(context, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE)
    fun next(context: Context): Boolean = sendMediaKey(context, KeyEvent.KEYCODE_MEDIA_NEXT)
    fun previous(context: Context): Boolean = sendMediaKey(context, KeyEvent.KEYCODE_MEDIA_PREVIOUS)
}
