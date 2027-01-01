package org.unify.app.service

import android.app.Activity
import android.content.ClipboardManager
import android.content.Context
import android.os.Bundle
import android.widget.Toast
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.unify.bridge.UnifyCoreBridge

/**
 * Zero-UI transparent foreground trampoline that legally reads the Android 10+ clipboard
 * with window focus while letting the user keep Gboard / their preferred keyboard untouched.
 * Invoked from the "Send Clipboard" Quick Settings tile or shortcut.
 */
class UnifyClipboardSyncActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus) return
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        val text = cm?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString().orEmpty()
        if (text.isBlank()) {
            Toast.makeText(this, "Clipboard is empty", Toast.LENGTH_SHORT).show()
            finish()
            return
        }
        CoroutineScope(Dispatchers.IO).launch {
            val snap = runCatching { JSONObject(UnifyCoreBridge.nativeGetRuntimeState()) }.getOrNull()
            val peers = snap?.optJSONArray("trusted_peers")
            var sent = 0
            if (peers != null) {
                for (i in 0 until peers.length()) {
                    val p = peers.getJSONObject(i)
                    if (!p.optBoolean("online")) continue
                    val res = UnifyCoreBridge.nativeSendClipToPeer(p.optString("peer_id"), text)
                    if (!res.startsWith("error:")) sent++
                }
            }
            withContext(Dispatchers.Main) {
                Toast.makeText(
                    this@UnifyClipboardSyncActivity,
                    if (sent > 0) "Clipboard sent to $sent device${if (sent == 1) "" else "s"}"
                    else "No online paired device found",
                    Toast.LENGTH_SHORT,
                ).show()
                finish()
            }
        }
    }
}
