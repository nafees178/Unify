package org.unify.app.media

import android.content.ContentUris
import android.content.Context
import android.provider.MediaStore
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import org.unify.app.storage.UnifyDocuments
import org.unify.bridge.UnifyCoreBridge
import java.io.File
import java.util.concurrent.TimeUnit

data class GalleryBackupConfig(
    val enabled: Boolean = false,
    val peerId: String = "",
    val peerName: String = "",
    val wifiOnly: Boolean = true,
    val chargingOnly: Boolean = false,
    val intervalMinutes: Long = 60L,
    val selectedAlbums: Set<String> = emptySet(), // empty = entire library
)

data class GalleryBackupRun(
    val timestampMs: Long,
    val copied: Int,
    val skipped: Int,
    val failed: Int,
    val status: String,
)

object UnifyGalleryBackup {
    private const val PREFS = "unify_gallery_backup"
    private const val MANIFEST_PREFS = "unify_gallery_backup_manifest"
    private const val PERIODIC_WORK = "unify_gallery_backup_periodic"
    private const val MANUAL_WORK = "unify_gallery_backup_manual"
    private const val MAX_ITEMS_PER_RUN = 25
    private const val MAX_FILE_BYTES = 250L * 1024L * 1024L

    fun loadConfig(context: Context): GalleryBackupConfig {
        val p = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val albums = p.getStringSet("albums", emptySet()).orEmpty().toSet()
        return GalleryBackupConfig(
            enabled = p.getBoolean("enabled", false),
            peerId = p.getString("peer_id", "").orEmpty(),
            peerName = p.getString("peer_name", "").orEmpty(),
            wifiOnly = p.getBoolean("wifi_only", true),
            chargingOnly = p.getBoolean("charging_only", false),
            intervalMinutes = p.getLong("interval_min", 60L).coerceAtLeast(15L),
            selectedAlbums = albums,
        )
    }

    fun saveAndApply(context: Context, config: GalleryBackupConfig) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putBoolean("enabled", config.enabled)
            .putString("peer_id", config.peerId)
            .putString("peer_name", config.peerName)
            .putBoolean("wifi_only", config.wifiOnly)
            .putBoolean("charging_only", config.chargingOnly)
            .putLong("interval_min", config.intervalMinutes.coerceAtLeast(15L))
            .putStringSet("albums", config.selectedAlbums)
            .apply()

        val wm = WorkManager.getInstance(context)
        if (!config.enabled || config.peerId.isBlank()) {
            wm.cancelUniqueWork(PERIODIC_WORK)
            return
        }
        val constraints = Constraints.Builder()
            .setRequiredNetworkType(if (config.wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED)
            .setRequiresCharging(config.chargingOnly)
            .build()
        val req = PeriodicWorkRequestBuilder<UnifyGalleryBackupWorker>(
            config.intervalMinutes.coerceAtLeast(15L),
            TimeUnit.MINUTES,
        ).setConstraints(constraints).build()
        wm.enqueueUniquePeriodicWork(PERIODIC_WORK, ExistingPeriodicWorkPolicy.UPDATE, req)
    }

    fun runNow(context: Context) {
        val req = OneTimeWorkRequestBuilder<UnifyGalleryBackupWorker>().build()
        WorkManager.getInstance(context).enqueueUniqueWork(MANUAL_WORK, ExistingWorkPolicy.REPLACE, req)
    }

    fun loadHistory(context: Context): List<GalleryBackupRun> {
        val raw = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("history", "[]").orEmpty()
        return runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).mapNotNull { i ->
                val o = arr.optJSONObject(i) ?: return@mapNotNull null
                GalleryBackupRun(
                    timestampMs = o.optLong("ts"),
                    copied = o.optInt("copied"),
                    skipped = o.optInt("skipped"),
                    failed = o.optInt("failed"),
                    status = o.optString("status"),
                )
            }
        }.getOrDefault(emptyList())
    }

    fun clearHistory(context: Context) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().remove("history").apply()
    }

    fun recordRun(context: Context, run: GalleryBackupRun) {
        val existing = loadHistory(context).toMutableList()
        existing.add(0, run)
        val trimmed = existing.take(12)
        val arr = JSONArray()
        trimmed.forEach { r ->
            arr.put(
                JSONObject()
                    .put("ts", r.timestampMs)
                    .put("copied", r.copied)
                    .put("skipped", r.skipped)
                    .put("failed", r.failed)
                    .put("status", r.status),
            )
        }
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString("history", arr.toString()).apply()
    }

    fun manifestCount(context: Context): Int =
        context.getSharedPreferences(MANIFEST_PREFS, Context.MODE_PRIVATE).all.size

    internal suspend fun executeIncrementalBackup(context: Context): GalleryBackupRun = withContext(Dispatchers.IO) {
        val cfg = loadConfig(context)
        val now = System.currentTimeMillis()
        if (cfg.peerId.isBlank()) {
            return@withContext GalleryBackupRun(now, 0, 0, 0, "No target PC configured").also { recordRun(context, it) }
        }
        if (!UnifyGallery.hasMediaStorePermission(context)) {
            return@withContext GalleryBackupRun(now, 0, 0, 0, "Photo permission required").also { recordRun(context, it) }
        }
        val manifest = context.getSharedPreferences(MANIFEST_PREFS, Context.MODE_PRIVATE)
        val resolver = context.contentResolver
        val collections = listOf(
            MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
            MediaStore.Video.Media.EXTERNAL_CONTENT_URI,
        )
        val projection = arrayOf(
            MediaStore.MediaColumns._ID,
            MediaStore.MediaColumns.DISPLAY_NAME,
            MediaStore.MediaColumns.SIZE,
            MediaStore.MediaColumns.BUCKET_DISPLAY_NAME,
        )
        val sort = "${MediaStore.MediaColumns.DATE_ADDED} DESC"
        var copied = 0
        var skipped = 0
        var failed = 0
        val editor = manifest.edit()

        outer@ for (collection in collections) {
            runCatching {
                resolver.query(collection, projection, null, null, sort)?.use { cursor ->
                    val idCol = cursor.getColumnIndexOrThrow(MediaStore.MediaColumns._ID)
                    val nameCol = cursor.getColumnIndex(MediaStore.MediaColumns.DISPLAY_NAME)
                    val sizeCol = cursor.getColumnIndex(MediaStore.MediaColumns.SIZE)
                    val bucketCol = cursor.getColumnIndex(MediaStore.MediaColumns.BUCKET_DISPLAY_NAME)
                    while (cursor.moveToNext()) {
                        if (copied >= MAX_ITEMS_PER_RUN) break
                        val bucket = (if (bucketCol >= 0) cursor.getString(bucketCol) else null)?.trim().orEmpty().ifEmpty { "Other" }
                        if (cfg.selectedAlbums.isNotEmpty() && bucket !in cfg.selectedAlbums) continue
                        val mediaId = cursor.getLong(idCol)
                        val size = if (sizeCol >= 0 && !cursor.isNull(sizeCol)) cursor.getLong(sizeCol).coerceAtLeast(0) else 0L
                        val key = "${cfg.peerId}:$mediaId:$size"
                        if (manifest.contains(key)) {
                            skipped++
                            continue
                        }
                        if (size <= 0L || size > MAX_FILE_BYTES) {
                            skipped++
                            continue
                        }
                        val rawName = (if (nameCol >= 0) cursor.getString(nameCol) else null)?.takeIf { it.isNotBlank() }
                            ?: "media-$mediaId"
                        val uri = ContentUris.withAppendedId(collection, mediaId)
                        val staged = File(context.cacheDir, "bk-${System.nanoTime()}-$rawName")
                        try {
                            UnifyDocuments.stageDocument(resolver, uri, staged)
                            val res = UnifyCoreBridge.nativeSendFileToPeer(cfg.peerId, staged.absolutePath, rawName)
                            if (res.startsWith("error:")) {
                                failed++
                                if (failed >= 3) break
                            } else {
                                editor.putLong(key, now)
                                copied++
                            }
                        } catch (_: Throwable) {
                            failed++
                        } finally {
                            staged.delete()
                        }
                    }
                }
            }
            if (copied >= MAX_ITEMS_PER_RUN || failed >= 3) break@outer
        }
        editor.apply()
        val status = when {
            failed > 0 && copied == 0 -> "Failed (target offline or denied)"
            copied > 0 && failed > 0 -> "Partial ($copied backed up, $failed failed)"
            copied > 0 -> "Backed up $copied new item(s)"
            else -> "Up to date"
        }
        GalleryBackupRun(now, copied, skipped, failed, status).also { recordRun(context, it) }
    }
}

class UnifyGalleryBackupWorker(
    appContext: Context,
    params: WorkerParameters,
) : CoroutineWorker(appContext, params) {
    override suspend fun doWork(): Result {
        val run = UnifyGalleryBackup.executeIncrementalBackup(applicationContext)
        return if (run.failed > 0 && run.copied == 0) Result.retry() else Result.success()
    }
}
