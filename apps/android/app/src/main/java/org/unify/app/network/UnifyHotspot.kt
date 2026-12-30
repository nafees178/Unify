package org.unify.app.network

import android.content.Context
import android.content.Intent
import android.provider.Settings

/**
 * Guided M21 Hotspot Continuity helper (§2 A19/A20).
 * Opens official OS settings — never silently activates tethering or reads credentials.
 */
object UnifyHotspot {
    fun openTetheringSettings(context: Context): Boolean {
        val intent = Intent(Settings.ACTION_WIRELESS_SETTINGS).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return true
    }
}
