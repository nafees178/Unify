package org.unify.app.ui

import android.net.Uri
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
    var source by remember { mutableStateOf<Uri?>(null) }
    var status by remember { mutableStateOf("") }
    var progress by remember { mutableStateOf(0f) }
    var running by remember { mutableStateOf<Job?>(null) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { selected ->
        if (selected != null) {
            source = selected
            status = "Source folder selected"
        }
    }

    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Folder synchronization", style = MaterialTheme.typography.titleMedium)
            Text(peerName?.let { "Send to $it" } ?: "Select a trusted device")
            Text("Choose a document-provider folder. On the receiving computer, authorize a receive folder for this device. Every file is compared before sending.")
            OutlinedButton(enabled = peerId != null && running == null, onClick = { picker.launch(source) }) { Text("Choose source folder") }
            if (source != null) Text("Selected source folder · ready to compare")
            Button(enabled = peerId != null && source != null && running == null, onClick = {
                val target = peerId ?: return@Button
                val tree = source ?: return@Button
                progress = 0f
                status = "Scanning selected folder…"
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
                        running = null
                        onStatus(status)
                    }
                }
            }) { Text(if (running != null) "Synchronizing…" else "Synchronize selected folder") }
            if (running != null) {
                LinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth())
                OutlinedButton(onClick = { running?.cancel() }) { Text("Pause after current file") }
            }
            if (status.isNotEmpty()) Text(status)
        }
    }
}
