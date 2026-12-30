package org.unify.app

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.unify.bridge.UnifyCoreBridge

private enum class UnifyTab(val label: String) {
    Home("Home"),
    Transfer("Transfer"),
    Clipboard("Clipboard"),
    Inbox("Inbox"),
    Permissions("Privacy"),
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme {
                Surface(modifier = Modifier.fillMaxSize()) {
                    UnifyApp()
                }
            }
        }
    }
}

@Composable
private fun UnifyApp() {
    var selectedTab by remember { mutableStateOf(UnifyTab.Home) }
    val notes = remember { mutableStateListOf("Welcome to Unify local inbox (no cloud required).") }
    var privateClipboard by remember { mutableStateOf(false) }

    Scaffold(
        bottomBar = {
            NavigationBar {
                UnifyTab.entries.forEach { tab ->
                    NavigationBarItem(
                        selected = selectedTab == tab,
                        onClick = { selectedTab = tab },
                        icon = { Text(tab.label.take(1)) },
                        label = { Text(tab.label) },
                    )
                }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                text = "Unify · ${selectedTab.label}",
                style = MaterialTheme.typography.headlineSmall,
            )
            when (selectedTab) {
                UnifyTab.Home -> HomeTab()
                UnifyTab.Transfer -> TransferTab()
                UnifyTab.Clipboard -> ClipboardTab(
                    privateMode = privateClipboard,
                    onPrivateModeChange = { privateClipboard = it },
                )
                UnifyTab.Inbox -> InboxTab(notes = notes, onAddNote = { notes.add(0, it) })
                UnifyTab.Permissions -> PermissionsTab()
            }
        }
    }
}

@Composable
private fun HomeTab() {
    val nativeVersionText = remember {
        try {
            val packed = UnifyCoreBridge.nativeProtocolVersion()
            "Native Rust core loaded · protocol v${packed ushr 16}.${packed and 0xFFFF}"
        } catch (_: UnsatisfiedLinkError) {
            "Kotlin contract mode · protocol v${UnifyCoreBridge.PROTOCOL_MAJOR}.${UnifyCoreBridge.PROTOCOL_MINOR}"
        }
    }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(nativeVersionText, style = MaterialTheme.typography.titleMedium)
            Text("Trusted Peers: 0 paired (scan QR or enter manual LAN address)")
            Text("Status: Offline-first · mTLS 1.3 pin enforcement enabled")
        }
    }
}

@Composable
private fun TransferTab() {
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("M01 Resumable File Transfer", style = MaterialTheme.typography.titleMedium)
            Text("Select files via Android Storage Access Framework (SAF). No broad storage permission is requested.")
            Text("Queue: Empty")
        }
    }
}

@Composable
private fun ClipboardTab(privateMode: Boolean, onPrivateModeChange: (Boolean) -> Unit) {
    var draft by remember { mutableStateOf("") }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Private Pause Mode", style = MaterialTheme.typography.titleMedium)
                Switch(checked = privateMode, onCheckedChange = onPrivateModeChange)
            }
            Text("Android 10+ restricts background clipboard reads. Use explicit send/copy below.")
            OutlinedTextField(
                value = draft,
                onValueChange = { draft = it },
                label = { Text("Text or URL to send") },
                modifier = Modifier.fillMaxWidth(),
            )
            Button(
                enabled = !privateMode && draft.isNotBlank(),
                onClick = { draft = "" },
            ) {
                Text("Queue Manual Send")
            }
        }
    }
}

@Composable
private fun InboxTab(notes: List<String>, onAddNote: (String) -> Unit) {
    var draft by remember { mutableStateOf("") }
    OutlinedTextField(
        value = draft,
        onValueChange = { draft = it },
        label = { Text("New personal note") },
        modifier = Modifier.fillMaxWidth(),
    )
    Button(
        enabled = draft.isNotBlank(),
        onClick = {
            onAddNote(draft.trim())
            draft = ""
        },
    ) {
        Text("Save to Local Inbox")
    }
    Spacer(modifier = Modifier.height(4.dp))
    notes.forEach { note ->
        Card(modifier = Modifier.fillMaxWidth()) {
            Text(text = note, modifier = Modifier.padding(14.dp))
        }
    }
}

@Composable
private fun PermissionsTab() {
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Explicit Permission Gates", style = MaterialTheme.typography.titleMedium)
            Text("• Notifications (NLS): Disabled until opted in")
            Text("• Camera / Mic: Fresh session consent required")
            Text("• SMS / Call Log: Not requested (policy-gated)")
            Text("• Root / ADB: Never required")
        }
    }
}
