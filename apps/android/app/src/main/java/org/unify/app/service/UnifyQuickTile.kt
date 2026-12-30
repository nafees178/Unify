package org.unify.app.service

import android.content.Intent
import android.service.quicksettings.TileService
import org.unify.app.MainActivity

/**
 * Quick Settings tile for explicit one-tap launch into Unify (§7.2).
 */
class UnifyQuickTile : TileService() {
    override fun onClick() {
        super.onClick()
        val intent = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        startActivity(intent)
    }
}
