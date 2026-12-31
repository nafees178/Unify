package org.unify.app.ui

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.unify.app.comms.UnifyComms
import org.unify.bridge.UnifyCoreBridge

@Composable
fun CommunicationsPanel(peerId: String?, peerName: String?, remoteIsPhone: Boolean, allowed: Set<String>, onStatus: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var permissionPeer by remember { mutableStateOf<String?>(null) }
    var busy by remember(peerId) { mutableStateOf(false) }
    var search by remember(peerId) { mutableStateOf("") }
    var page by remember(peerId) { mutableStateOf<JSONObject?>(null) }
    var number by remember(peerId) { mutableStateOf("") }
    var body by remember(peerId) { mutableStateOf("") }
    var message by remember(peerId) { mutableStateOf("") }

    fun grant(id: String, feature: String, enabled: Boolean) {
        scope.launch {
            val result = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeSetNativePermission(id, feature, if (enabled) 1 else 0) }
            message = if (result.startsWith("error:")) result else if (enabled) "Access granted" else "Access removed"
            onStatus(message)
        }
    }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        val id = permissionPeer
        permissionPeer = null
        if (granted && id != null) grant(id, "contacts", true) else onStatus("Contacts permission was declined")
    }
    fun browse(offset: Int) {
        val id = peerId ?: return
        busy = true
        scope.launch {
            val result = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeBrowseContacts(id, search, offset) }
            if (result.startsWith("error:")) { page = null; message = result }
            else { page = runCatching { JSONObject(result) }.getOrNull(); message = "" }
            busy = false
        }
    }
    fun offer(action: String) {
        val id = peerId ?: return
        busy = true
        scope.launch {
            val result = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeOfferCommunication(id, action, number, if (action == "message") body else "") }
            message = if (result.startsWith("error:")) result else "Request delivered. Review and confirm it on the selected device."
            busy = false
            onStatus(message)
        }
    }
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Communications", style = MaterialTheme.typography.titleMedium)
            Text(peerName ?: "Select a trusted device")
            Text("Share contacts only with this device. Calls and messages require approval on the receiving phone.")
            OutlinedButton(enabled = peerId != null, onClick = {
                val id = peerId ?: return@OutlinedButton
                if ("contacts" in allowed) grant(id, "contacts", false)
                else if (UnifyComms.hasContactsPermission(context)) grant(id, "contacts", true)
                else { permissionPeer = id; permission.launch(Manifest.permission.READ_CONTACTS) }
            }) { Text(if ("contacts" in allowed) "Stop sharing contacts" else "Allow contact browsing") }
            OutlinedButton(enabled = peerId != null, onClick = { peerId?.let { grant(it, "communications", "communications" !in allowed) } }) {
                Text(if ("communications" in allowed) "Stop receiving call and message requests" else "Allow call and message requests")
            }
            if (remoteIsPhone) {
                OutlinedTextField(search, { search = it.take(60); page = null }, label = { Text("Search device contacts") }, enabled = !busy, modifier = Modifier.fillMaxWidth())
                Button(enabled = !busy && peerId != null, onClick = { browse(0) }) { Text("Browse contacts") }
                page?.let { result ->
                    val contacts = result.optJSONArray("entries")
                    if (contacts?.length() == 0) Text("No matching contacts")
                    for (index in 0 until (contacts?.length() ?: 0)) {
                        val item = contacts?.optJSONObject(index) ?: continue
                        OutlinedButton(enabled = !busy, onClick = { number = item.optString("phone_number") }, modifier = Modifier.fillMaxWidth()) {
                            Text("${item.optString("display_name")} · ${item.optString("phone_number")}")
                        }
                    }
                    if (result.optBoolean("has_more")) OutlinedButton(enabled = !busy, onClick = { browse(result.optInt("next_offset")) }) { Text("Next page") }
                    OutlinedButton(onClick = { page = null; number = "" }) { Text("Clear contacts") }
                }
                OutlinedTextField(number, { number = it.take(64) }, label = { Text("Phone number") }, modifier = Modifier.fillMaxWidth())
                OutlinedTextField(body, { body = it.take(1000) }, label = { Text("Message draft (optional)") }, modifier = Modifier.fillMaxWidth())
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(enabled = !busy && number.isNotBlank(), onClick = { offer("dial") }) { Text("Call") }
                    Button(enabled = !busy && number.isNotBlank(), onClick = { offer("message") }) { Text("Message") }
                }
            }
            if (message.isNotEmpty()) Text(message)
        }
    }
}
