package org.unify.app.ui

import android.Manifest
import android.graphics.BitmapFactory
import android.os.Build
import android.util.Base64
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.unify.app.media.UnifyGallery
import org.unify.bridge.UnifyCoreBridge

@Composable
fun RemoteGalleryPanel(peerId: String?, peerName: String?, onStatus: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var pickerPeer by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var search by remember(peerId) { mutableStateOf("") }
    var mediaType by remember(peerId) { mutableStateOf("") }
    var album by remember(peerId) { mutableStateOf("") }
    var selected by remember(peerId) { mutableStateOf<Map<String, JSONObject>>(emptyMap()) }
    var page by remember(peerId) { mutableStateOf<JSONObject?>(null) }
    var message by remember(peerId) { mutableStateOf("") }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        val recipient = pickerPeer
        pickerPeer = null
        if (recipient != null && uris.isNotEmpty()) {
            busy = true
            scope.launch {
                val result = withContext(Dispatchers.IO) {
                    runCatching {
                        UnifyGallery.shareSelection(context, recipient, uris)
                    }.getOrElse { "error:${it.message ?: "Unable to read selection"}" }
                }
                message = result
                onStatus(result)
                busy = false
            }
        }
    }

    fun browse(offset: Int) {
        val source = peerId ?: return
        busy = true
        scope.launch {
            val result = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeBrowseGallery(source, offset, search, album, mediaType) }
            if (result.startsWith("error:")) {
                page = null
                message = result
            } else {
                page = runCatching { JSONObject(result) }.getOrNull()
                message = if (page == null) "Invalid gallery response" else ""
            }
            busy = false
        }
    }

    var deviceAlbums by remember(peerId) { mutableStateOf<List<Pair<String, Int>>>(emptyList()) }
    var chosenAlbums by remember(peerId) { mutableStateOf<Set<String>>(emptySet()) }
    var pendingMediaAction by remember { mutableStateOf<String?>(null) }

    fun shareLibrary(albumsToShare: Set<String>?) {
        val recipient = peerId ?: return
        busy = true
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching { UnifyGallery.shareMediaStore(context, recipient, albumsToShare) }
                    .getOrElse { "error:${it.message ?: "Unable to read media library"}" }
            }
            message = result
            onStatus(result)
            busy = false
        }
    }

    val mediaPermissions = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        val action = pendingMediaAction
        pendingMediaAction = null
        if (!UnifyGallery.hasMediaStorePermission(context)) {
            message = "Photo & video access was not granted."
            onStatus(message)
            return@rememberLauncherForActivityResult
        }
        when (action) {
            "all" -> shareLibrary(null)
            "albums" -> scope.launch {
                deviceAlbums = withContext(Dispatchers.IO) { UnifyGallery.listDeviceAlbums(context) }
                if (deviceAlbums.isEmpty()) message = "No accessible albums found."
            }
        }
    }

    fun ensurePermissionThen(action: String, onReady: () -> Unit) {
        if (UnifyGallery.hasMediaStorePermission(context)) {
            onReady()
        } else {
            pendingMediaAction = action
            val req = if (Build.VERSION.SDK_INT >= 33) {
                arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
            } else {
                arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
            }
            mediaPermissions.launch(req)
        }
    }

    Card(
        modifier = Modifier.fillMaxWidth(),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Gallery", style = MaterialTheme.typography.titleMedium)
            Text(
                peerName?.let { "Selected device: $it" } ?: "Select a trusted device above",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
                "Choose whether to share your entire accessible photo & video library, specific albums, or individual items.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Button(enabled = peerId != null && !busy, onClick = {
                ensurePermissionThen("all") { shareLibrary(null) }
            }, modifier = Modifier.fillMaxWidth()) { Text("Share entire accessible library") }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                OutlinedButton(enabled = peerId != null && !busy, onClick = {
                    ensurePermissionThen("albums") {
                        scope.launch {
                            deviceAlbums = withContext(Dispatchers.IO) { UnifyGallery.listDeviceAlbums(context) }
                            if (deviceAlbums.isEmpty()) message = "No accessible albums found."
                        }
                    }
                }, modifier = Modifier.weight(1f)) { Text("Pick albums") }
                OutlinedButton(enabled = peerId != null && !busy, onClick = {
                    pickerPeer = peerId
                    picker.launch(arrayOf("image/*", "video/*"))
                }, modifier = Modifier.weight(1f)) { Text("Select items") }
            }
            if (deviceAlbums.isNotEmpty()) {
                Text("Select albums to share:", style = MaterialTheme.typography.labelMedium)
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    deviceAlbums.take(12).chunked(2).forEach { pair ->
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                            pair.forEach { (bucket, count) ->
                                FilterChip(
                                    selected = bucket in chosenAlbums,
                                    enabled = !busy,
                                    onClick = {
                                        chosenAlbums = if (bucket in chosenAlbums) chosenAlbums - bucket else chosenAlbums + bucket
                                    },
                                    label = { Text("$bucket ($count)", maxLines = 1) },
                                    modifier = Modifier.weight(1f),
                                )
                            }
                        }
                    }
                }
                Button(
                    enabled = peerId != null && !busy && chosenAlbums.isNotEmpty(),
                    onClick = { shareLibrary(chosenAlbums) },
                    modifier = Modifier.fillMaxWidth(),
                ) { Text("Share ${chosenAlbums.size} selected album(s)") }
            }
            OutlinedButton(enabled = peerId != null && !busy, onClick = {
                val id = peerId ?: return@OutlinedButton
                scope.launch {
                    val result = withContext(Dispatchers.IO) {
                        UnifyCoreBridge.nativeSetNativePermission(id, "gallery", 0).also { if (!it.startsWith("error:")) UnifyGallery.forgetSelection(context, id) }
                    }
                    message = if (result.startsWith("error:")) result else "Gallery sharing stopped"
                    onStatus(message)
                }
            }) { Text("Stop sharing my gallery") }
            OutlinedTextField(value = search, onValueChange = { search = it.take(80); page = null; selected = emptyMap() }, label = { Text("Search shared media") }, enabled = !busy, modifier = Modifier.fillMaxWidth())
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf("" to "All", "image/" to "Photos", "video/" to "Videos").forEach { (type, title) ->
                    FilterChip(selected = mediaType == type, enabled = !busy, onClick = {
                        mediaType = type
                        page = null
                        selected = emptyMap()
                    }, label = { Text(title) })
                }
            }
            OutlinedTextField(value = album, onValueChange = { album = it.take(80); page = null; selected = emptyMap() }, label = { Text("Album (optional)") }, enabled = !busy, modifier = Modifier.fillMaxWidth())
            Button(enabled = peerId != null && !busy, onClick = { selected = emptyMap(); browse(0) }) { Text(if (busy) "Working…" else "Browse device gallery") }
            if (message.isNotEmpty()) Text(message)
            page?.let { displayed ->
                Text("${displayed.optInt("photos")} photos · ${displayed.optInt("videos")} videos")
                val items = displayed.optJSONArray("items")
                for (index in 0 until (items?.length() ?: 0)) {
                    val item = items?.optJSONObject(index) ?: continue
                    val encoded = item.optString("thumbnail_jpeg_base64")
                    val bitmap = remember(encoded) {
                        runCatching {
                            val bytes = Base64.decode(encoded, Base64.DEFAULT)
                            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
                            if (bounds.outWidth in 1..256 && bounds.outHeight in 1..256) BitmapFactory.decodeByteArray(bytes, 0, bytes.size) else null
                        }.getOrNull()
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (bitmap != null) Image(bitmap.asImageBitmap(), item.optString("display_name"), Modifier.size(64.dp))
                        Column {
                            val itemId = item.optString("item_id")
                            FilterChip(selected = selected.containsKey(itemId), enabled = !busy, onClick = {
                                selected = if (selected.containsKey(itemId)) selected - itemId else selected + (itemId to item)
                            }, label = { Text("Select") })
                            Text(item.optString("display_name"))
                            Text("${item.optString("album")} · ${item.optLong("size_bytes") / 1024} KB", style = MaterialTheme.typography.bodySmall)
                            OutlinedButton(enabled = peerId != null && !busy, onClick = {
                                val source = peerId ?: return@OutlinedButton
                                busy = true
                                scope.launch {
                                    val result = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeRequestGalleryDownload(source, item.toString()) }
                                    message = if (result.startsWith("error:")) result else "Original requested. See Files for delivery progress."
                                    onStatus(message)
                                    busy = false
                                }
                            }) { Text("Download original") }
                        }
                    }
                }
                if (selected.isNotEmpty()) OutlinedButton(enabled = !busy, onClick = {
                    val source = peerId ?: return@OutlinedButton
                    val requests = selected.values.toList()
                    busy = true
                    scope.launch {
                        var accepted = 0
                        var failure = ""
                        withContext(Dispatchers.IO) {
                            for (item in requests) {
                                val result = UnifyCoreBridge.nativeRequestGalleryDownload(source, item.toString())
                                if (result.startsWith("error:")) { failure = result; break }
                                accepted++
                            }
                        }
                        message = "$accepted original requests accepted. See Files for progress. $failure"
                        onStatus(message)
                        busy = false
                    }
                }) { Text("Download selected (${selected.size})") }
                if (displayed.optBoolean("has_more")) OutlinedButton(enabled = !busy, onClick = { browse(displayed.optInt("next_offset")) }) { Text("Next page") }
            }
        }
    }
}
