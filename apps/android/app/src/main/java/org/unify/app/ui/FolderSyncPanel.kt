package org.unify.app.ui

import android.net.Uri
import android.content.Context
import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.unify.app.storage.UnifyDocuments
import org.unify.bridge.UnifyCoreBridge
import java.io.File

@Composable
fun FolderSyncPanel(peerId: String?, peerName: String?, onStatus: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val preferences = remember(context) { context.getSharedPreferences("folder_sync_sources", Context.MODE_PRIVATE) }
    var source by remember(peerId) {
        val saved = peerId?.let { preferences.getString(it, null) }?.let(Uri::parse)
        mutableStateOf(saved?.takeIf { uri -> context.contentResolver.persistedUriPermissions.any { it.uri == uri && it.isReadPermission } })
    }
    var pickerPeer by remember { mutableStateOf<String?>(null) }
    var receiverPickerPeer by remember { mutableStateOf<String?>(null) }
    val receivePreferences = remember(context) { context.getSharedPreferences("folder_sync_destinations", Context.MODE_PRIVATE) }
    var destination by remember(peerId) {
        val saved = peerId?.let { receivePreferences.getString(it, null) }?.let(Uri::parse)
        mutableStateOf(saved?.takeIf { uri -> context.contentResolver.persistedUriPermissions.any { it.uri == uri && it.isReadPermission && it.isWritePermission } })
    }
    var status by remember(peerId) { mutableStateOf(peerId?.let { preferences.getString("status:$it", "") }.orEmpty()) }
    var progress by remember { mutableStateOf(0f) }
    var running by remember { mutableStateOf<Job?>(null) }
    var runningPeer by remember { mutableStateOf<String?>(null) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { selected ->
        val recipient = pickerPeer
        pickerPeer = null
        if (selected != null && recipient != null) {
            val result = runCatching {
                context.contentResolver.takePersistableUriPermission(selected, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                check(preferences.edit().putString(recipient, selected.toString()).commit()) { "Unable to save source folder" }
            }
            if (recipient == peerId) {
                if (result.isSuccess) source = selected
                status = if (result.isSuccess) "Source folder selected" else "Unable to save folder access"
            }
        }
    }

    val destinationPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { selected ->
        val recipient = receiverPickerPeer
        receiverPickerPeer = null
        if (selected != null && recipient != null) {
            scope.launch {
                val result = withContext(Dispatchers.IO) {
                    runCatching {
                        context.contentResolver.takePersistableUriPermission(selected, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
                        val response = UnifyCoreBridge.nativeSetSyncProvider(recipient, selected.toString())
                        check(!response.startsWith("error:")) { response }
                        if (!receivePreferences.edit().putString(recipient, selected.toString()).commit()) {
                            UnifyCoreBridge.nativeSetSyncProvider(recipient, "")
                            error("Unable to save receive folder")
                        }
                    }
                }
                if (recipient == peerId) {
                    if (result.isSuccess) destination = selected
                    status = if (result.isSuccess) "Receive folder authorized — ready to accept files from $peerName." else "Unable to authorize receive folder: ${result.exceptionOrNull()?.message ?: "unknown error"}"
                }
                onStatus(if (result.isSuccess) "Receive folder authorized" else "Unable to authorize receive folder: ${result.exceptionOrNull()?.message ?: "unknown error"}")
            }
        }
    }

    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Folder synchronization", style = MaterialTheme.typography.titleMedium)
            Text(peerName?.let { "Synchronize with $it" } ?: "Select a trusted device")
            Text("Step 1 (on the receiving device): Choose a receive folder.\nStep 2 (on the sending device): Choose a source folder and tap Synchronize. Existing files are never overwritten when contents differ.")
            OutlinedButton(enabled = peerId != null && running == null, onClick = {
                receiverPickerPeer = peerId
                destinationPicker.launch(destination)
            }) { Text("Choose receive folder") }
            if (destination != null) Text("Receive folder selected")
            OutlinedButton(enabled = peerId != null && running == null, onClick = {
                val target = peerId ?: return@OutlinedButton
                scope.launch {
                    val response = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeSetSyncProvider(target, "") }
                    if (!response.startsWith("error:")) {
                        receivePreferences.edit().remove(target).apply()
                        destination = null
                        status = "Receive authorization withdrawn"
                    } else status = response
                    onStatus(status)
                }
            }) { Text("Stop receiving") }
            OutlinedButton(enabled = peerId != null && running == null, onClick = { pickerPeer = peerId; picker.launch(source) }) { Text("Choose source folder") }
            if (source != null) Text("Selected source folder · ready to compare")
            Button(enabled = peerId != null && source != null && running == null, onClick = {
                val target = peerId ?: return@Button
                val tree = source ?: return@Button
                progress = 0f
                status = "Scanning selected folder…"
                runningPeer = target
                running = scope.launch {
                    var copied = 0
                    var unchanged = 0
                    var conflicts = 0
                    try {
                        val files = withContext(Dispatchers.IO) { UnifyDocuments.scanTree(context.contentResolver, tree) }
                        for ((index, item) in files.withIndex()) {
                            ensureActive()
                            status = "Comparing ${index + 1} of ${files.size}: ${item.relativePath}"
                            val result = withContext(Dispatchers.IO) {
                                val temporary = File.createTempFile("sync-", ".data", context.cacheDir)
                                try {
                                    UnifyDocuments.stageDocument(context.contentResolver, item.uri, temporary)
                                    UnifyCoreBridge.nativeSyncStagedFile(target, temporary.absolutePath, item.relativePath)
                                } finally { temporary.delete() }
                            }
                            when (result) {
                                "ok:Copied" -> copied++
                                "ok:ConflictCopy" -> { copied++; conflicts++ }
                                "ok:Unchanged" -> unchanged++
                                else -> error(result)
                            }
                            progress = (index + 1).toFloat() / files.size
                        }
                        status = "$copied copied · $unchanged unchanged · $conflicts conflict copies"
                    } catch (cancelled: CancellationException) {
                        status = "Paused after $copied copies and $unchanged unchanged files. Run again to resume comparison."
                        throw cancelled
                    } catch (error: Exception) {
                        status = "Sync interrupted after $copied copies: ${error.message ?: error.javaClass.simpleName}"
                    } finally {
                        preferences.edit().putString("status:$target", status).apply()
                        running = null
                        runningPeer = null
                        onStatus(status)
                    }
                }
            }) { Text(if (running != null) "Synchronizing…" else "Synchronize selected folder") }
            if (running != null && runningPeer != peerId) Text("Synchronization is running for another device")
            if (running != null) {
                LinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth())
                OutlinedButton(onClick = { running?.cancel() }) { Text("Pause after current file") }
            }
            if (status.isNotEmpty()) Text(status)
        }
    }
}
