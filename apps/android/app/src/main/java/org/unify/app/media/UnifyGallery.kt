package org.unify.app.media

import android.content.ContentResolver
import android.provider.DocumentsContract
import android.net.Uri
import android.graphics.Bitmap
import android.os.Build
import android.provider.OpenableColumns
import android.util.Base64
import android.util.Size
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

object UnifyGallery {
    data class SelectedCatalog(val items: JSONArray, val sources: Map<String, Uri>)

    private val selectedSources = ConcurrentHashMap<String, Map<String, Uri>>()

    fun replaceSharedSources(peerId: String, sources: Map<String, Uri>) {
        selectedSources[peerId] = sources.toMap()
    }

    fun clearSharedSources(peerId: String? = null) {
        if (peerId == null) selectedSources.clear() else selectedSources.remove(peerId)
    }

    fun originalUri(peerId: String, itemId: String): Uri? = selectedSources[peerId]?.get(itemId)

    /** Builds metadata only from the explicit document-picker selection. */
    fun selectedCatalog(resolver: ContentResolver, uris: List<Uri>): SelectedCatalog {
        require(uris.size <= 500) { "Select up to 500 photos or videos" }
        val items = JSONArray()
        val sources = mutableMapOf<String, Uri>()
        for (uri in uris.distinct()) {
            val mime = resolver.getType(uri) ?: continue
            if (!mime.startsWith("image/") && !mime.startsWith("video/")) continue
            var name = "Selected media"
            var size = 0L
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    name = cursor.getString(0) ?: name
                    if (!cursor.isNull(1)) size = cursor.getLong(1).coerceAtLeast(0)
                }
            }
            val modifiedAt = runCatching {
                resolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_LAST_MODIFIED), null, null, null)?.use { cursor ->
                    if (cursor.moveToFirst() && !cursor.isNull(0)) cursor.getLong(0) else 0L
                } ?: 0L
            }.getOrDefault(0L)
            val thumbnail = if (Build.VERSION.SDK_INT >= 29) runCatching {
                val bitmap = resolver.loadThumbnail(uri, Size(144, 144), null)
                try {
                    val bytes = ByteArrayOutputStream()
                    bitmap.compress(Bitmap.CompressFormat.JPEG, 60, bytes)
                    Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP).takeIf { it.length <= 16_384 }.orEmpty()
                } finally { bitmap.recycle() }
            }.getOrDefault("") else ""
            val id = UUID.randomUUID().toString()
            sources[id] = uri
            items.put(JSONObject().apply {
                put("item_id", id)
                put("display_name", name.take(60))
                put("album", "Selected media")
                put("mime_type", mime)
                put("size_bytes", size)
                put("added_at_ms", modifiedAt)
                put("thumbnail_jpeg_base64", thumbnail)
            })
        }
        return SelectedCatalog(items, sources)
    }

}
