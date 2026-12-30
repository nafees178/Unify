package org.unify.app.comms

import android.content.Context
import android.content.Intent
import android.net.Uri

/**
 * Safe M06 communication helpers using standard OS intents (no restricted SMS/call-log bypasses).
 */
object UnifyComms {
    /** Open the phone's native dialer pre-filled with `phoneNumber` (never auto-dials). */
    fun openNativeDialer(context: Context, phoneNumber: String): Boolean {
        val cleaned = phoneNumber.trim()
        if (cleaned.isEmpty()) return false
        val intent = Intent(Intent.ACTION_DIAL, Uri.parse("tel:$cleaned")).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return true
    }

    /** Open the phone's native SMS composer pre-filled with recipient & body (never silently sends). */
    fun openSmsComposer(context: Context, phoneNumber: String, body: String): Boolean {
        val cleaned = phoneNumber.trim()
        if (cleaned.isEmpty()) return false
        val intent = Intent(Intent.ACTION_SENDTO, Uri.parse("smsto:$cleaned")).apply {
            putExtra("sms_body", body)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return true
    }
}
