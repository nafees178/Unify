package org.unify.app.service

import android.content.Intent
import android.service.quicksettings.TileService

/**
 * 1-tap Quick Settings tile that sends the current clipboard to paired online devices
 * without replacing Gboard (launches the brief transparent foreground trampoline).
 */
class UnifyClipboardTile : TileService() {
    override fun onClick() {
        super.onClick()
        val intent = Intent(this, UnifyClipboardSyncActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        }
        startActivityAndCollapse(intent)
    }
}
