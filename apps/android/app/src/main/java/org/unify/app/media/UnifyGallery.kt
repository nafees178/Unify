package org.unify.app.media

import android.content.ContentResolver
import android.content.ContentUris
import android.net.Uri
import android.provider.MediaStore

data class LocalMediaItem(
    val id: Long,
    val contentUri: Uri,
    val displayName: String,
    val bucketName: String,
    val sizeBytes: Long,
    val dateAddedSec: Long,
)

/**
 * Real MediaStore gallery reader for M07 (uses authorized scoped access; no broad filesystem paths).
 */
object UnifyGallery {
    fun queryRecentPhotos(
        resolver: ContentResolver,
        limit: Int = 50,
    ): List<LocalMediaItem> {
        val projection = arrayOf(
            MediaStore.Images.Media._ID,
            MediaStore.Images.Media.DISPLAY_NAME,
            MediaStore.Images.Media.BUCKET_DISPLAY_NAME,
            MediaStore.Images.Media.SIZE,
            MediaStore.Images.Media.DATE_ADDED,
        )
        val sortOrder = "${MediaStore.Images.Media.DATE_ADDED} DESC"
        val items = mutableListOf<LocalMediaItem>()
        try {
            resolver.query(
                MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                projection,
                null,
                null,
                sortOrder,
            )?.use { cursor ->
                val idCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media._ID)
                val nameCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.DISPLAY_NAME)
                val bucketCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.BUCKET_DISPLAY_NAME)
                val sizeCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.SIZE)
                val dateCol = cursor.getColumnIndexOrThrow(MediaStore.Images.Media.DATE_ADDED)
                while (cursor.moveToNext() && items.size < limit) {
                    val id = cursor.getLong(idCol)
                    items.add(
                        LocalMediaItem(
                            id = id,
                            contentUri = ContentUris.withAppendedId(
                                MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                                id,
                            ),
                            displayName = cursor.getString(nameCol) ?: "photo.jpg",
                            bucketName = cursor.getString(bucketCol) ?: "Unknown",
                            sizeBytes = cursor.getLong(sizeCol),
                            dateAddedSec = cursor.getLong(dateCol),
                        ),
                    )
                }
            }
        } catch (_: SecurityException) {
            // Permission not granted yet; caller shows rationale and photo picker fallback.
        }
        return items
    }
}
