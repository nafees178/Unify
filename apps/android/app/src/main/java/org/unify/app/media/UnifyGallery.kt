package org.unify.app.media

import android.content.ContentResolver
import android.content.ContentUris
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.net.Uri
import android.graphics.Bitmap
import android.os.Build
import android.provider.OpenableColumns
import android.util.Base64
import android.util.Size
import androidx.core.content.ContextCompat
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
    private fun scopePreferences(context: Context) = context.getSharedPreferences("gallery_scopes", Context.MODE_PRIVATE)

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
        scopePreferences(context).edit().remove(peerId).commit()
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
        // Restore persisted MediaStore scopes (entire library or selected albums).
        for ((peerId, rawScope) in scopePreferences(context).all) {
            if (peerId !in authorized) {
                forgetSelection(context, peerId)
                continue
            }
            if (!hasMediaStorePermission(context)) continue
            val spec = rawScope as? String ?: continue
            val albums: Set<String>? = when {
                spec == "all" -> null
                spec.startsWith("albums:") -> runCatching {
                    val arr = JSONArray(spec.removePrefix("albums:"))
                    (0 until arr.length()).map { arr.getString(it) }.toSet()
                }.getOrNull() ?: continue
                else -> continue
            }
            runCatching { shareMediaStore(context, peerId, albums) }
        }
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
    fun hasMediaStorePermission(context: Context): Boolean {
        return if (Build.VERSION.SDK_INT >= 33) {
            val images = ContextCompat.checkSelfPermission(context, android.Manifest.permission.READ_MEDIA_IMAGES) == PackageManager.PERMISSION_GRANTED
            val videos = ContextCompat.checkSelfPermission(context, android.Manifest.permission.READ_MEDIA_VIDEO) == PackageManager.PERMISSION_GRANTED
            val partial = Build.VERSION.SDK_INT >= 34 &&
                ContextCompat.checkSelfPermission(context, android.Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED) == PackageManager.PERMISSION_GRANTED
            images || videos || partial
        } else {
            ContextCompat.checkSelfPermission(context, android.Manifest.permission.READ_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED
        }
    }

    /** Lists real accessible album buckets from Android MediaStore. */
    fun listDeviceAlbums(context: Context): List<Pair<String, Int>> {
        if (!hasMediaStorePermission(context)) return emptyList()
        val counts = linkedMapOf<String, Int>()
        val resolver = context.contentResolver
        val collections = listOf(
            MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
            MediaStore.Video.Media.EXTERNAL_CONTENT_URI,
        )
        val projection = arrayOf(MediaStore.MediaColumns.BUCKET_DISPLAY_NAME)
        for (collection in collections) {
            runCatching {
                resolver.query(collection, projection, null, null, null)?.use { cursor ->
                    val col = cursor.getColumnIndex(MediaStore.MediaColumns.BUCKET_DISPLAY_NAME)
                    while (cursor.moveToNext()) {
                        val bucket = (if (col >= 0) cursor.getString(col) else null)?.trim().orEmpty()
                        val albumName = if (bucket.isNotEmpty()) bucket else "Other"
                        counts[albumName] = (counts[albumName] ?: 0) + 1
                    }
                }
            }
        }
        return counts.entries.sortedByDescending { it.value }.map { it.key to it.value }
    }

    /**
     * Shares either the entire accessible MediaStore photo/video library
     * (`selectedAlbums == null`) or specific named albums with an authorized peer.
     */
    @Synchronized
    fun shareMediaStore(context: Context, peerId: String, selectedAlbums: Set<String>? = null): String {
        require(hasMediaStorePermission(context)) { "Grant photo and video access first" }
        val resolver = context.contentResolver
        val items = JSONArray()
        val sources = mutableMapOf<String, Uri>()
        val ns = namespace(context, peerId)
        val collections = listOf(
            MediaStore.Images.Media.EXTERNAL_CONTENT_URI to "image/",
            MediaStore.Video.Media.EXTERNAL_CONTENT_URI to "video/",
        )
        val projection = arrayOf(
            MediaStore.MediaColumns._ID,
            MediaStore.MediaColumns.DISPLAY_NAME,
            MediaStore.MediaColumns.MIME_TYPE,
            MediaStore.MediaColumns.SIZE,
            MediaStore.MediaColumns.DATE_ADDED,
            MediaStore.MediaColumns.BUCKET_DISPLAY_NAME,
        )
        val sortOrder = "${MediaStore.MediaColumns.DATE_ADDED} DESC"
        // Scalable unlimited MediaStore indexing (removed arbitrary 1,000-photo / 1,000-video caps).
        // Inline thumbnails are generated lazily for only the newest 60 items per media type so
        // 10,000+ item libraries stay fast and OOM-safe while 100% of counts, albums, search, and
        // original downloads reflect the entire authorized library.
        val inlineThumbCapPerType = 60
        for ((collection, fallbackMimePrefix) in collections) {
            var countForType = 0
            runCatching {
                resolver.query(collection, projection, null, null, sortOrder)?.use { cursor ->
                    val idCol = cursor.getColumnIndexOrThrow(MediaStore.MediaColumns._ID)
                    val nameCol = cursor.getColumnIndex(MediaStore.MediaColumns.DISPLAY_NAME)
                    val mimeCol = cursor.getColumnIndex(MediaStore.MediaColumns.MIME_TYPE)
                    val sizeCol = cursor.getColumnIndex(MediaStore.MediaColumns.SIZE)
                    val dateCol = cursor.getColumnIndex(MediaStore.MediaColumns.DATE_ADDED)
                    val bucketCol = cursor.getColumnIndex(MediaStore.MediaColumns.BUCKET_DISPLAY_NAME)
                    while (cursor.moveToNext()) {
                        val bucket = (if (bucketCol >= 0) cursor.getString(bucketCol) else null)?.trim().orEmpty()
                        val albumName = if (bucket.isNotEmpty()) bucket else "Other"
                        if (selectedAlbums != null && albumName !in selectedAlbums) continue
                        countForType++
                        val mediaId = cursor.getLong(idCol)
                        val contentUri = ContentUris.withAppendedId(collection, mediaId)
                        val mime = (if (mimeCol >= 0) cursor.getString(mimeCol) else null) ?: "${fallbackMimePrefix}jpeg"
                        val name = (if (nameCol >= 0) cursor.getString(nameCol) else null) ?: "Media $mediaId"
                        val size = if (sizeCol >= 0 && !cursor.isNull(sizeCol)) cursor.getLong(sizeCol).coerceAtLeast(0) else 0L
                        val addedMs = if (dateCol >= 0 && !cursor.isNull(dateCol)) cursor.getLong(dateCol) * 1000L else 0L
                        val thumb = if (countForType <= inlineThumbCapPerType) runCatching {
                            val isVideo = mime.startsWith("video/")
                            var bitmap: Bitmap? = if (Build.VERSION.SDK_INT >= 29) {
                                runCatching { resolver.loadThumbnail(contentUri, Size(128, 128), null) }.getOrNull()
                            } else null
                            if (bitmap == null && isVideo) {
                                val retriever = android.media.MediaMetadataRetriever()
                                try {
                                    retriever.setDataSource(context, contentUri)
                                    val raw = retriever.getFrameAtTime(1_000_000, android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                                        ?: retriever.frameAtTime
                                    if (raw != null) {
                                        val scaled = Bitmap.createScaledBitmap(raw, 128, 128, true)
                                        if (scaled != raw) raw.recycle()
                                        bitmap = scaled
                                    }
                                } finally {
                                    runCatching { retriever.release() }
                                }
                            }
                            if (bitmap != null) {
                                try {
                                    val bytes = ByteArrayOutputStream()
                                    bitmap.compress(Bitmap.CompressFormat.JPEG, 46, bytes)
                                    Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP).takeIf { it.length <= 16_384 }.orEmpty()
                                } finally {
                                    bitmap.recycle()
                                }
                            } else ""
                        }.getOrDefault("") else ""
                        val itemId = UUID.nameUUIDFromBytes("$ns:$contentUri".toByteArray(Charsets.UTF_8)).toString()
                        sources[itemId] = contentUri
                        items.put(JSONObject().apply {
                            put("item_id", itemId)
                            put("display_name", name.take(60))
                            put("album", albumName.take(60))
                            put("mime_type", mime)
                            put("size_bytes", size)
                            put("added_at_ms", addedMs)
                            put("thumbnail_jpeg_base64", thumb)
                        })
                    }
                }
            }
        }
        require(sources.isNotEmpty()) { "No accessible photos or videos matched this selection" }
        val grant = UnifyCoreBridge.nativeSetNativePermission(peerId, "gallery", 1)
        check(!grant.startsWith("error:")) { grant }
        val result = UnifyCoreBridge.nativeSetSharedGallery(peerId, items.toString())
        check(!result.startsWith("error:")) { result }
        replaceSharedSources(peerId, sources)
        val encodedScope = if (selectedAlbums == null) "all" else "albums:${JSONArray(selectedAlbums.toList())}"
        scopePreferences(context).edit().putString(peerId, encodedScope).commit()
        val scopeLabel = if (selectedAlbums == null) "entire library" else "${selectedAlbums.size} album(s)"
        return "Shared ${items.length()} items from $scopeLabel"
    }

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
