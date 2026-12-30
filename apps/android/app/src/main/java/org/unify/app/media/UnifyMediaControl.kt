package org.unify.app.media

import android.content.Context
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

    fun playPause(context: Context): Boolean = sendMediaKey(context, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE)
    fun next(context: Context): Boolean = sendMediaKey(context, KeyEvent.KEYCODE_MEDIA_NEXT)
    fun previous(context: Context): Boolean = sendMediaKey(context, KeyEvent.KEYCODE_MEDIA_PREVIOUS)
}
