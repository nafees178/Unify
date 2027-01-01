package org.unify.app.ui

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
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
import org.unify.app.audio.UnifyAudioSessionService
import org.unify.bridge.UnifyCoreBridge

@Composable
fun AudioStreamingPanel(peer: JSONObject?, sessions: List<JSONObject>, onStatus: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val prefs = remember { context.getSharedPreferences(UnifyAudioSessionService.PREFERENCES, Context.MODE_PRIVATE) }
    var volume by remember { mutableStateOf(prefs.getFloat("volume", 1f)) }
    var mute by remember { mutableStateOf(prefs.getBoolean("muted", false)) }
    var micGain by remember { mutableStateOf(prefs.getFloat("mic_gain", 1f)) }
    var micMuted by remember { mutableStateOf(prefs.getBoolean("mic_muted", false)) }
    var latency by remember { mutableStateOf(prefs.getInt("latency_ms", 100)) }
    var busy by remember { mutableStateOf(false) }
    val session = sessions.firstOrNull { it.optString("kind") in setOf("windows_audio", "wireless_mic") && it.optString("state") in setOf("pending", "active") }
    val peerId = peer?.optString("peer_id")
    val windows = peer?.optString("device_type") in setOf("desktop", "laptop", "windows")
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Audio sharing", style = MaterialTheme.typography.titleMedium)
            Text(peer?.optString("name") ?: "Select a paired Windows computer")
            Text(
                if (windows) "Play this PC's audio (games, videos, calls, or a second monitor) straight on this device, or use this device as a wireless mic for your PC."
                else "Direct audio playback currently streams from a Windows PC. Select your PC to listen to PC audio, or start Wireless Mic from your PC's Camera & Mic page.",
                style = MaterialTheme.typography.bodySmall,
            )
            Button(enabled = windows && peer?.optBoolean("online") == true && session == null && !busy, onClick = {
                val id = peerId ?: return@Button
                busy = true
                scope.launch {
                    val result = withContext(Dispatchers.IO) { UnifyCoreBridge.nativeRequestAudio(id) }
                    if (result.startsWith("error:")) onStatus(result)
                    else runCatching { UnifyAudioSessionService.start(context, result, false) }
                        .onSuccess { onStatus("Waiting for Windows audio approval") }
                        .onFailure { UnifyCoreBridge.nativeStopMediaSession(result); onStatus("Audio playback could not start") }
                    busy = false
                }
            }) { Text("Listen to PC audio") }
            Text(
                "To send this device's microphone to your PC, open Unify on Windows → Camera & Mic → Start mic (or approve the prompt here when Windows requests it).",
                style = MaterialTheme.typography.bodySmall,
            )
            if (session != null) {
                Text("Audio session: ${session.optString("state")}")
                OutlinedButton(onClick = { UnifyCoreBridge.nativeStopMediaSession(session.optString("session_id")); UnifyAudioSessionService.stop(context) }) { Text("Stop audio") }
            }
            Text("Playback volume ${(volume * 100).toInt()}%")
            Slider(value = volume, onValueChange = { volume = it; prefs.edit().putFloat("volume", it).apply() })
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Switch(checked = mute, onCheckedChange = { mute = it; prefs.edit().putBoolean("muted", it).apply() })
                Text("Mute playback")
            }
            Text("Buffer target")
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(60, 100, 160).forEach { ms -> FilterChip(selected = latency == ms, enabled = session == null, onClick = { latency = ms; prefs.edit().putInt("latency_ms", ms).apply() }, label = { Text("$ms ms") }) }
            }
            Text("Microphone gain ${(micGain * 100).toInt()}%")
            Slider(value = micGain, valueRange = 0f..2f, onValueChange = { micGain = it; prefs.edit().putFloat("mic_gain", it).apply() })
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Switch(checked = micMuted, onCheckedChange = { micMuted = it; prefs.edit().putBoolean("mic_muted", it).apply() })
                Text("Mute microphone")
            }
        }
    }
}
