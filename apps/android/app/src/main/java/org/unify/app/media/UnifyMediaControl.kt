package org.unify.app.media

import android.content.ComponentName
import android.content.Context
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.view.KeyEvent
import org.unify.app.notifications.UnifyNotificationListener

data class MediaActionResult(
    val ok: Boolean,
    val code: String,
    val message: String,
)

data class MediaSessionInfo(
    val packageName: String,
    val title: String,
    val artist: String,
    val album: String,
    val isPlaying: Boolean,
    val durationMs: Long,
    val positionMs: Long,
    val canPlayPause: Boolean,
    val canNext: Boolean,
    val canPrev: Boolean,
    val canSeek: Boolean,
    val volume: Int,
    val maxVolume: Int,
    val muted: Boolean,
)

/**
 * Real Android M15 media playback command dispatcher using AudioManager and
 * MediaSessionManager with explicit, user-readable failure causes.
 */
object UnifyMediaControl {
    fun sendMediaKey(context: Context, keyCode: Int): Boolean {
        val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return false
        am.dispatchMediaKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, keyCode))
        am.dispatchMediaKeyEvent(KeyEvent(KeyEvent.ACTION_UP, keyCode))
        return true
    }

    private fun activeController(context: Context): Pair<MediaController?, MediaActionResult?> {
        val manager = context.getSystemService(Context.MEDIA_SESSION_SERVICE) as? MediaSessionManager
            ?: return null to MediaActionResult(false, "api_unavailable", "Android MediaSessionManager is unavailable on this device.")
        val sessions = try {
            manager.getActiveSessions(ComponentName(context, UnifyNotificationListener::class.java))
        } catch (_: SecurityException) {
            return null to MediaActionResult(
                false,
                "permission_required",
                "Notification Access is required on this Android device to control media playback. Enable it in Unify Settings > Permissions.",
            )
        }
        val session = sessions.firstOrNull { it.playbackState?.state == PlaybackState.STATE_PLAYING }
            ?: sessions.firstOrNull { it.playbackState?.state == PlaybackState.STATE_PAUSED }
            ?: sessions.firstOrNull()
            ?: return null to MediaActionResult(
                false,
                "no_active_session",
                "No active media player session found on this Android device. Start playing audio or video first.",
            )
        return session to null
    }

    fun getCurrentSessionInfo(context: Context): Pair<MediaSessionInfo?, MediaActionResult?> {
        val audio = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        val stream = AudioManager.STREAM_MUSIC
        val vol = audio?.getStreamVolume(stream) ?: 0
        val maxVol = audio?.getStreamMaxVolume(stream) ?: 15
        val muted = audio?.isStreamMute(stream) ?: false
        val (controller, err) = activeController(context)
        if (controller == null) return null to err
        val meta = controller.metadata
        val state = controller.playbackState
        val actions = state?.actions ?: 0L
        return MediaSessionInfo(
            packageName = controller.packageName ?: "",
            title = meta?.getString(MediaMetadata.METADATA_KEY_TITLE) ?: "",
            artist = meta?.getString(MediaMetadata.METADATA_KEY_ARTIST) ?: "",
            album = meta?.getString(MediaMetadata.METADATA_KEY_ALBUM) ?: "",
            isPlaying = state?.state == PlaybackState.STATE_PLAYING,
            durationMs = meta?.getLong(MediaMetadata.METADATA_KEY_DURATION) ?: 0L,
            positionMs = state?.position ?: 0L,
            canPlayPause = (actions and (PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE)) != 0L,
            canNext = (actions and PlaybackState.ACTION_SKIP_TO_NEXT) != 0L,
            canPrev = (actions and PlaybackState.ACTION_SKIP_TO_PREVIOUS) != 0L,
            canSeek = (actions and PlaybackState.ACTION_SEEK_TO) != 0L,
            volume = vol,
            maxVolume = maxVol,
            muted = muted,
        ) to null
    }

    /** Remote control with explicit failure reason codes instead of opaque booleans. */
    fun executeRemoteDetailed(context: Context, command: String): MediaActionResult {
        val audio = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
            ?: return MediaActionResult(false, "api_unavailable", "Android AudioManager is unavailable.")
        val stream = AudioManager.STREAM_MUSIC
        if (command in setOf("vol_up", "vol_down", "mute")) {
            if (audio.isVolumeFixed) {
                return MediaActionResult(false, "volume_fixed", "This Android device has fixed media volume.")
            }
            val direction = when (command) {
                "vol_up" -> AudioManager.ADJUST_RAISE
                "vol_down" -> AudioManager.ADJUST_LOWER
                else -> AudioManager.ADJUST_TOGGLE_MUTE
            }
            val before = audio.getStreamVolume(stream)
            val wasMuted = audio.isStreamMute(stream)
            audio.adjustStreamVolume(stream, direction, 0)
            val ok = when (command) {
                "vol_up" -> audio.getStreamVolume(stream) > before || before == audio.getStreamMaxVolume(stream)
                "vol_down" -> audio.getStreamVolume(stream) < before || before == audio.getStreamMinVolume(stream)
                else -> audio.isStreamMute(stream) != wasMuted
            }
            return if (ok) {
                MediaActionResult(true, "applied", "Volume updated.")
            } else {
                MediaActionResult(false, "volume_unchanged", "Android did not change the media stream volume (check Do Not Disturb or audio routing).")
            }
        }
        val (session, err) = activeController(context)
        if (session == null) {
            // Fall back to standard Android media key events when Notification Access
            // is not yet granted or no MediaSession is exposed.
            val keyCode = when (command) {
                "play_pause" -> KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE
                "next" -> KeyEvent.KEYCODE_MEDIA_NEXT
                "prev" -> KeyEvent.KEYCODE_MEDIA_PREVIOUS
                else -> return err ?: MediaActionResult(false, "no_active_session", "No active media session.")
            }
            return if (sendMediaKey(context, keyCode)) {
                MediaActionResult(true, "fallback_key", "Sent media key '$command'. Enable Notification Access in Settings for full player control.")
            } else {
                err ?: MediaActionResult(false, "no_active_session", "No active media session.")
            }
        }
        val state = session.playbackState
            ?: return MediaActionResult(false, "no_playback_state", "Active player ${session.packageName} reported no playback state.")
        val controls = session.transportControls
        val supported = when (command) {
            "play_pause" -> if (state.state == PlaybackState.STATE_PLAYING) PlaybackState.ACTION_PAUSE else PlaybackState.ACTION_PLAY
            "next" -> PlaybackState.ACTION_SKIP_TO_NEXT
            "prev" -> PlaybackState.ACTION_SKIP_TO_PREVIOUS
            else -> return MediaActionResult(false, "unknown_command", "Unsupported media command: $command")
        }
        if (state.actions and supported == 0L && !(command == "play_pause" && state.actions and PlaybackState.ACTION_PLAY_PAUSE != 0L)) {
            return MediaActionResult(
                false,
                "action_unsupported",
                "The active player (${session.packageName}) does not support '$command'.",
            )
        }
        when (command) {
            "play_pause" -> if (state.state == PlaybackState.STATE_PLAYING) controls.pause() else controls.play()
            "next" -> controls.skipToNext()
            "prev" -> controls.skipToPrevious()
        }
        return MediaActionResult(true, "applied", "Sent '$command' to ${session.packageName}.")
    }

    /** Backwards-compatible boolean wrapper. */
    fun executeRemote(context: Context, command: String): Boolean =
        executeRemoteDetailed(context, command).ok

    fun playPause(context: Context): Boolean = sendMediaKey(context, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE)
    fun next(context: Context): Boolean = sendMediaKey(context, KeyEvent.KEYCODE_MEDIA_NEXT)
    fun previous(context: Context): Boolean = sendMediaKey(context, KeyEvent.KEYCODE_MEDIA_PREVIOUS)
}
