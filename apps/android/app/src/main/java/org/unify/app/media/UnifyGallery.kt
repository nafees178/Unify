package org.unify.app.media

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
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
import org.unify.bridge.UnifyCoreBridge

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

    private fun preferences(context: Context) = context.getSharedPreferences("gallery_selections", Context.MODE_PRIVATE)

    private fun savedUris(context: Context, peerId: String): List<Uri> =
        preferences(context).getStringSet(peerId, emptySet()).orEmpty().map(Uri::parse)

    private fun namespace(context: Context, peerId: String): String {
        val ids = context.getSharedPreferences("gallery_item_namespaces", Context.MODE_PRIVATE)
        return ids.getString(peerId, null) ?: UUID.randomUUID().toString().also {
            check(ids.edit().putString(peerId, it).commit()) { "Could not save gallery identifier" }
        }
    }

    private fun releaseUnused(context: Context, candidates: Collection<Uri>) {
        val retained = preferences(context).all.keys.flatMap { savedUris(context, it) }.toSet()
        candidates.filterNot { it in retained }.forEach { uri ->
            runCatching { context.contentResolver.releasePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        }
    }

    private fun readableUris(context: Context): Set<Uri> = context.contentResolver.persistedUriPermissions
        .filter { it.isReadPermission }.map { it.uri }.toSet()

    @Synchronized
    fun shareSelection(context: Context, peerId: String, uris: List<Uri>): String {
        require(uris.isNotEmpty() && uris.distinct().size <= 500) { "Select up to 500 photos or videos" }
        val resolver = context.contentResolver
        val previous = savedUris(context, peerId)
        val newlyGranted = mutableListOf<Uri>()
        val alreadyReadable = readableUris(context)
        try {
            for (uri in uris.distinct()) {
                if (uri !in alreadyReadable) {
                    resolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    newlyGranted.add(uri)
                }
            }
            val selection = selectedCatalog(resolver, uris, namespace(context, peerId))
            require(selection.sources.isNotEmpty()) { "No readable photos or videos selected" }
            val grant = UnifyCoreBridge.nativeSetNativePermission(peerId, "gallery", 1)
            check(!grant.startsWith("error:")) { grant }
            val result = UnifyCoreBridge.nativeSetSharedGallery(peerId, selection.items.toString())
            check(!result.startsWith("error:")) { result }
            replaceSharedSources(peerId, selection.sources)
            if (!preferences(context).edit().putStringSet(peerId, selection.sources.values.map(Uri::toString).toSet()).commit()) {
                UnifyCoreBridge.nativeSetNativePermission(peerId, "gallery", 0)
                clearSharedSources(peerId)
                error("Could not save gallery sharing selection")
            }
            releaseUnused(context, previous + newlyGranted)
            return "Shared ${selection.items.length()} selected media items"
        } catch (failure: Exception) {
            releaseUnused(context, newlyGranted)
            throw failure
        }
    }

    @Synchronized
    fun forgetSelection(context: Context, peerId: String) {
        val removed = savedUris(context, peerId)
        preferences(context).edit().remove(peerId).commit()
        releaseUnused(context, removed)
        context.getSharedPreferences("gallery_item_namespaces", Context.MODE_PRIVATE).edit().remove(peerId).commit()
        clearSharedSources(peerId)
    }

    /** Never restore a selection for an untrusted peer or a revoked feature grant. */
    @Synchronized
    fun restoreSelections(context: Context, snapshot: JSONObject, onlyChanged: Boolean = false) {
        val trusted = snapshot.optJSONArray("trusted_peers") ?: return
        val authorized = (0 until trusted.length()).mapNotNull { index ->
            val peer = trusted.optJSONObject(index) ?: return@mapNotNull null
            val grants = peer.optJSONArray("allowed_native_actions") ?: return@mapNotNull null
            if ((0 until grants.length()).any { grants.optString(it) == "gallery" }) peer.optString("peer_id") else null
        }.toSet()
        val readable = readableUris(context)
        for (peerId in preferences(context).all.keys) {
            if (peerId !in authorized) {
                forgetSelection(context, peerId)
                continue
            }
            val saved = savedUris(context, peerId)
            if (onlyChanged && saved.all { it in readable }) continue
            val selection = selectedCatalog(context.contentResolver, saved.filter { it in readable }, namespace(context, peerId))
            val result = UnifyCoreBridge.nativeSetSharedGallery(peerId, selection.items.toString())
            if (!result.startsWith("error:")) {
                replaceSharedSources(peerId, selection.sources)
                preferences(context).edit().putStringSet(peerId, selection.sources.values.map(Uri::toString).toSet()).commit()
                releaseUnused(context, saved)
            }
        }
    }

    /** Builds metadata only from the explicit document-picker selection. */
    private fun selectedCatalog(resolver: ContentResolver, uris: List<Uri>, namespace: String): SelectedCatalog {
        require(uris.size <= 500) { "Select up to 500 photos or videos" }
        val items = JSONArray()
        val sources = mutableMapOf<String, Uri>()
        for (uri in uris.distinct()) {
            try {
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
                val id = UUID.nameUUIDFromBytes("$namespace:$uri".toByteArray(Charsets.UTF_8)).toString()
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
            } catch (_: SecurityException) {
                // Document access was revoked while cataloguing.
            } catch (_: java.io.FileNotFoundException) {
                // Document was removed by its provider.
            }
        }
        return SelectedCatalog(items, sources)
    }

}
