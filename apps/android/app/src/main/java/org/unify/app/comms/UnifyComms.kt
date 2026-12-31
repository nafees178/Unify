package org.unify.app.comms

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.provider.ContactsContract.CommonDataKinds.Phone
import org.json.JSONArray
import org.json.JSONObject
import android.content.Intent
import android.net.Uri

/**
 * Safe M06 communication helpers using standard OS intents (no restricted SMS/call-log bypasses).
 */
object UnifyComms {
    fun hasContactsPermission(context: Context) = context.checkSelfPermission(Manifest.permission.READ_CONTACTS) == PackageManager.PERMISSION_GRANTED

    /** Return one live page, with only the contact name and telephone number. */
    fun queryContacts(context: Context, search: String, offset: Int, authorized: () -> Unit): String {
        require(offset in 0..100_000)
        check(hasContactsPermission(context)) { "Contacts permission is required" }
        val projection = arrayOf(Phone.DISPLAY_NAME, Phone.NUMBER)
        val filter = search.trim().lowercase()
        val entries = JSONArray()
        var skipped = 0
        var hasMore = false
        val cursor = context.contentResolver.query(Phone.CONTENT_URI, projection, null, null, "${Phone.DISPLAY_NAME} COLLATE NOCASE, ${Phone._ID}") ?: error("Contacts provider unavailable")
        cursor.use {
            while (it.moveToNext()) {
                authorized()
                val number = it.getString(1)?.trim().orEmpty()
                if (number.isBlank() || number.length > 64 || number.none { ch -> ch in '0'..'9' } || number.any { ch -> ch !in '0'..'9' && ch !in "+ -()." }) continue
                val name = it.getString(0)?.take(120).orEmpty().ifBlank { number }
                if (filter.isNotEmpty() && !name.lowercase().contains(filter) && !number.contains(filter)) continue
                if (skipped < offset) { skipped++; continue }
                if (entries.length() == 32) { hasMore = true; break }
                entries.put(JSONObject().put("display_name", name).put("phone_number", number))
            }
        }
        authorized()
        check(hasContactsPermission(context)) { "Contacts permission withdrawn" }
        return JSONObject().put("entries", entries).put("next_offset", offset + entries.length()).put("has_more", hasMore).toString()
    }

    /** Open the phone's native dialer pre-filled with `phoneNumber` (never auto-dials). */
    fun openNativeDialer(context: Context, phoneNumber: String): Boolean {
        val cleaned = phoneNumber.trim()
        if (cleaned.isEmpty()) return false
        val intent = Intent(Intent.ACTION_DIAL, Uri.fromParts("tel", cleaned, null)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return true
    }

    /** Open the phone's native SMS composer pre-filled with recipient & body (never silently sends). */
    fun openSmsComposer(context: Context, phoneNumber: String, body: String): Boolean {
        val cleaned = phoneNumber.trim()
        if (cleaned.isEmpty()) return false
        val intent = Intent(Intent.ACTION_SENDTO, Uri.fromParts("smsto", cleaned, null)).apply {
            putExtra("sms_body", body)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        return true
    }
}
