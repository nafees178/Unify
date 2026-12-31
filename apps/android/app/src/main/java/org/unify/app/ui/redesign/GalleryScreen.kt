package org.unify.app.ui.redesign

import android.content.ContentUris
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.MediaStore
import android.util.Size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.OutlinedButton
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.unify.app.media.UnifyGallery
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

private data class LocalPhotoThumb(
    val id: Long,
    val uri: Uri,
    val name: String,
    val bucket: String,
    val dateGroup: String,
    val isVideo: Boolean,
    val durationSec: Long,
    val thumb: Bitmap?,
)

/** Concept 04 / GALLERY — real MediaStore 3-column photo grid, multi-select, fullscreen preview, Albums, and Backup status. */
@Composable
fun RedesignedGalleryScreen(
    hasPermission: Boolean,
    backupTargetName: String?,
    onBack: () -> Unit,
    onRequestPermission: () -> Unit,
    onOpenRemoteManager: () -> Unit,
    onSendPhotos: (List<Uri>) -> Unit = {},
) {
    val context = LocalContext.current
    var tab by remember { mutableIntStateOf(0) }
    var search by remember { mutableStateOf("") }
    var photos by remember { mutableStateOf<List<LocalPhotoThumb>>(emptyList()) }
    var loading by remember { mutableStateOf(false) }
    var selectMode by remember { mutableStateOf(false) }
    var selectedIds by remember { mutableStateOf<Set<Long>>(emptySet()) }
    var previewItem by remember { mutableStateOf<LocalPhotoThumb?>(null) }
    var previewBitmap by remember { mutableStateOf<Bitmap?>(null) }

    LaunchedEffect(previewItem?.id) {
        val item = previewItem
        previewBitmap = null
        if (item != null && !item.isVideo) {
            previewBitmap = withContext(Dispatchers.IO) {
                runCatching {
                    context.contentResolver.openInputStream(item.uri)?.use { stream ->
                        BitmapFactory.decodeStream(stream)
                    }
                }.getOrNull() ?: item.thumb
            }
        } else {
            previewBitmap = item?.thumb
        }
    }

    LaunchedEffect(hasPermission) {
        if (!hasPermission) return@LaunchedEffect
        loading = true
        photos = withContext(Dispatchers.IO) {
            val out = mutableListOf<LocalPhotoThumb>()
            val today = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
            val yesterday = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date(System.currentTimeMillis() - 86_400_000L))
            val fmtDay = SimpleDateFormat("yyyy-MM-dd", Locale.US)
            val fmtNice = SimpleDateFormat("MMM d", Locale.US)
            runCatching {
                val projection = arrayOf(
                    MediaStore.Files.FileColumns._ID,
                    MediaStore.MediaColumns.DISPLAY_NAME,
                    MediaStore.MediaColumns.BUCKET_DISPLAY_NAME,
                    MediaStore.MediaColumns.DATE_ADDED,
                    MediaStore.MediaColumns.MIME_TYPE,
                    MediaStore.MediaColumns.DURATION,
                )
                val selection = "${MediaStore.Files.FileColumns.MEDIA_TYPE}=? OR ${MediaStore.Files.FileColumns.MEDIA_TYPE}=?"
                val selArgs = arrayOf(
                    MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE.toString(),
                    MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO.toString(),
                )
                val sort = "${MediaStore.MediaColumns.DATE_ADDED} DESC"
                context.contentResolver.query(
                    MediaStore.Files.getContentUri("external"),
                    projection, selection, selArgs, sort,
                )?.use { cur ->
                    val idCol = cur.getColumnIndexOrThrow(MediaStore.Files.FileColumns._ID)
                    val nameCol = cur.getColumnIndexOrThrow(MediaStore.MediaColumns.DISPLAY_NAME)
                    val bucketCol = cur.getColumnIndexOrThrow(MediaStore.MediaColumns.BUCKET_DISPLAY_NAME)
                    val dateCol = cur.getColumnIndexOrThrow(MediaStore.MediaColumns.DATE_ADDED)
                    val mimeCol = cur.getColumnIndexOrThrow(MediaStore.MediaColumns.MIME_TYPE)
                    val durCol = cur.getColumnIndex(MediaStore.MediaColumns.DURATION)
                    while (cur.moveToNext() && out.size < 45) {
                        val id = cur.getLong(idCol)
                        val mime = cur.getString(mimeCol).orEmpty()
                        val isVideo = mime.startsWith("video/")
                        val addedMs = cur.getLong(dateCol) * 1000L
                        val key = fmtDay.format(Date(addedMs))
                        val group = when (key) {
                            today -> "Today"
                            yesterday -> "Yesterday"
                            else -> fmtNice.format(Date(addedMs))
                        }
                        val uri = ContentUris.withAppendedId(
                            if (isVideo) MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                            id,
                        )
                        val bmp = runCatching { context.contentResolver.loadThumbnail(uri, Size(240, 240), null) }.getOrNull()
                        val durSec = if (durCol >= 0) cur.getLong(durCol) / 1000L else 0L
                        out.add(
                            LocalPhotoThumb(
                                id = id,
                                uri = uri,
                                name = cur.getString(nameCol).orEmpty(),
                                bucket = cur.getString(bucketCol) ?: "Other",
                                dateGroup = group,
                                isVideo = isVideo,
                                durationSec = durSec,
                                thumb = bmp,
                            ),
                        )
                    }
                }
            }
            out
        }
        loading = false
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background),
    ) {
        UnifyBackBar("Gallery", onBack, UnifyIcon.More, onOpenRemoteManager)
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text("Gallery", style = MaterialTheme.typography.headlineLarge)
            Text("Browse and back up your photos.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(42.dp)
                    .clip(RoundedCornerShape(11.dp))
                    .background(MaterialTheme.colorScheme.surface)
                    .border(1.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(11.dp))
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                UnifyGlyph(UnifyIcon.Search, MaterialTheme.colorScheme.onSurfaceVariant, 17.dp)
                BasicTextField(
                    value = search,
                    onValueChange = { search = it },
                    singleLine = true,
                    textStyle = MaterialTheme.typography.bodyMedium.copy(color = MaterialTheme.colorScheme.onSurface),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    modifier = Modifier.weight(1f),
                    decorationBox = { inner ->
                        if (search.isEmpty()) Text("Search photos or albums", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        inner()
                    },
                )
            }

            UnifySegmentedTabs(listOf("Photos", "Albums", "Backup"), tab) { tab = it }

            if (!hasPermission) {
                UnifySurfaceCard {
                    Text("Photo access needed", style = MaterialTheme.typography.titleMedium)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        "Grant photo and video permission to browse your full gallery and share selected albums with paired devices.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(10.dp))
                    Button(onClick = onRequestPermission) { Text("Allow photo access") }
                }
            } else {
                UnifyStatusBanner(
                    icon = UnifyIcon.Sync,
                    title = if (backupTargetName != null) "Automatic backup ready" else "Share library with PC",
                    subtitle = if (backupTargetName != null) "To $backupTargetName · Manage scopes" else "Choose entire library or specific albums",
                    positive = backupTargetName != null,
                    actionLabel = "Manage",
                    onAction = onOpenRemoteManager,
                )

                val filteredPhotos = remember(photos, search) {
                    val q = search.trim().lowercase()
                    if (q.isEmpty()) photos else photos.filter { it.name.lowercase().contains(q) || it.bucket.lowercase().contains(q) }
                }
                when (tab) {
                    0 -> {
                        if (loading) {
                            Text("Loading photos…", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        } else if (filteredPhotos.isEmpty()) {
                            Text("No photos or videos match your filter.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        } else {
                            if (selectMode && selectedIds.isNotEmpty()) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(12.dp))
                                        .background(MaterialTheme.colorScheme.surfaceVariant)
                                        .padding(horizontal = 12.dp, vertical = 8.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                ) {
                                    Text("${selectedIds.size} selected", style = MaterialTheme.typography.titleMedium)
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        OutlinedButton(onClick = { selectMode = false; selectedIds = emptySet() }) { Text("Clear") }
                                        Button(
                                            enabled = backupTargetName != null,
                                            onClick = {
                                                val uris = photos.filter { it.id in selectedIds }.map { it.uri }
                                                if (uris.isNotEmpty()) onSendPhotos(uris)
                                                selectMode = false
                                                selectedIds = emptySet()
                                            },
                                        ) { Text("Send") }
                                    }
                                }
                            }
                            filteredPhotos.groupBy { it.dateGroup }.entries.forEachIndexed { idx, (group, items) ->
                                UnifySectionHeader(
                                    group,
                                    if (idx == 0) (if (selectMode) "Done" else "Select") else "${items.size}",
                                    if (idx == 0) {
                                        {
                                            selectMode = !selectMode
                                            if (!selectMode) selectedIds = emptySet()
                                        }
                                    } else null,
                                )
                                items.chunked(3).forEach { row ->
                                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                        row.forEach { item ->
                                            val isSelected = item.id in selectedIds
                                            Box(
                                                modifier = Modifier
                                                    .weight(1f)
                                                    .aspectRatio(1f)
                                                    .clip(RoundedCornerShape(8.dp))
                                                    .background(MaterialTheme.colorScheme.surfaceVariant)
                                                    .border(
                                                        width = if (isSelected) 2.dp else 0.dp,
                                                        color = if (isSelected) MaterialTheme.colorScheme.primary else Color.Transparent,
                                                        shape = RoundedCornerShape(8.dp),
                                                    )
                                                    .clickable {
                                                        if (selectMode) {
                                                            selectedIds = if (isSelected) selectedIds - item.id else selectedIds + item.id
                                                        } else {
                                                            previewItem = item
                                                        }
                                                    },
                                            ) {
                                                if (item.thumb != null) {
                                                    Image(
                                                        bitmap = item.thumb.asImageBitmap(),
                                                        contentDescription = item.name,
                                                        contentScale = ContentScale.Crop,
                                                        modifier = Modifier.fillMaxSize(),
                                                    )
                                                } else {
                                                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                                        UnifyGlyph(UnifyIcon.Gallery, MaterialTheme.colorScheme.onSurfaceVariant, 24.dp)
                                                    }
                                                }
                                                if (selectMode) {
                                                    Box(
                                                        modifier = Modifier
                                                            .align(Alignment.TopEnd)
                                                            .padding(5.dp)
                                                            .size(20.dp)
                                                            .clip(CircleShape)
                                                            .background(if (isSelected) MaterialTheme.colorScheme.primary else Color(0x88101318))
                                                            .border(1.5.dp, Color.White, CircleShape),
                                                        contentAlignment = Alignment.Center,
                                                    ) {
                                                        if (isSelected) Text("✓", color = Color.White, fontSize = 11.sp)
                                                    }
                                                }
                                                if (item.isVideo) {
                                                    val mins = item.durationSec / 60
                                                    val secs = item.durationSec % 60
                                                    Text(
                                                        "▶ %d:%02d".format(mins, secs),
                                                        color = Color.White,
                                                        fontSize = 10.sp,
                                                        modifier = Modifier
                                                            .align(Alignment.BottomEnd)
                                                            .padding(4.dp)
                                                            .clip(RoundedCornerShape(4.dp))
                                                            .background(Color(0xAA101318))
                                                            .padding(horizontal = 4.dp, vertical = 2.dp),
                                                    )
                                                }
                                            }
                                        }
                                        repeat(3 - row.size) { Spacer(Modifier.weight(1f)) }
                                    }
                                }
                            }
                        }
                    }

                    1 -> {
                        val albums = remember(filteredPhotos) { filteredPhotos.groupBy { it.bucket } }
                        albums.entries.forEach { (album, items) ->
                            val cover = items.firstOrNull { it.thumb != null }?.thumb
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(14.dp))
                                    .background(MaterialTheme.colorScheme.surface)
                                    .border(1.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(14.dp))
                                    .clickable { onOpenRemoteManager() }
                                    .padding(10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                            ) {
                                Box(
                                    Modifier
                                        .size(56.dp)
                                        .clip(RoundedCornerShape(10.dp))
                                        .background(MaterialTheme.colorScheme.surfaceVariant),
                                ) {
                                    if (cover != null) {
                                        Image(cover.asImageBitmap(), album, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                                    }
                                }
                                Column(Modifier.weight(1f)) {
                                    Text(album, style = MaterialTheme.typography.titleMedium)
                                    Text("${items.size} item(s)", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                }
                                UnifyGlyph(UnifyIcon.ChevronRight, MaterialTheme.colorScheme.onSurfaceVariant, 18.dp)
                            }
                        }
                    }

                    2 -> {
                        UnifySurfaceCard {
                            Text("Gallery sharing & backup", style = MaterialTheme.typography.titleMedium)
                            Spacer(Modifier.height(6.dp))
                            Text(
                                "Choose whether paired PCs can browse your entire accessible library, selected albums, or individual items. New photos in authorized scopes are included automatically.",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Spacer(Modifier.height(10.dp))
                            Button(onClick = onOpenRemoteManager) { Text("Configure sharing & backup") }
                        }
                    }
                }
            }
            Spacer(Modifier.height(20.dp))
        }
    }

    previewItem?.let { item ->
        Dialog(
            onDismissRequest = { previewItem = null },
            properties = DialogProperties(usePlatformDefaultWidth = false),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Color(0xF5101318))
                    .padding(16.dp),
                verticalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(item.name, color = Color.White, style = MaterialTheme.typography.titleMedium, maxLines = 1)
                        Text("${item.bucket} · ${item.dateGroup}", color = Color(0xFF9CA3AF), style = MaterialTheme.typography.labelMedium)
                    }
                    OutlinedButton(onClick = { previewItem = null }) { Text("Close", color = Color.White) }
                }
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .padding(vertical = 12.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    val bmp = previewBitmap
                    if (bmp != null) {
                        Image(
                            bitmap = bmp.asImageBitmap(),
                            contentDescription = item.name,
                            contentScale = ContentScale.Fit,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        UnifyGlyph(UnifyIcon.Gallery, Color(0xFF9CA3AF), 48.dp)
                    }
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End,
                ) {
                    Button(
                        enabled = backupTargetName != null,
                        onClick = {
                            onSendPhotos(listOf(item.uri))
                            previewItem = null
                        },
                    ) {
                        Text(if (backupTargetName != null) "Send to $backupTargetName" else "No PC connected")
                    }
                }
            }
        }
    }
}
