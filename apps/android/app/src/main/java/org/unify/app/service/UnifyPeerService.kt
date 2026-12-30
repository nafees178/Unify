package org.unify.app.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.IBinder
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.unify.app.MainActivity
import org.unify.app.discovery.UnifyDiscovery
import org.unify.bridge.UnifyCoreBridge
import java.io.File

/**
 * Connected-device foreground service that owns the shared Rust `PeerRuntime`
 * and bidirectional mDNS/DNS-SD discovery independent of `MainActivity`.
 *
 * Allows Android phones and tablets to act as full independent peers
 * (listening, advertising, discovering, pairing, and exchanging files/notes directly).
 */
class UnifyPeerService : Service() {
    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private lateinit var discovery: UnifyDiscovery
    private var pollJob: Job? = null

    override fun onCreate() {
        super.onCreate()
        discovery = UnifyDiscovery(this)
        ensureNotificationChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                stopPeerEngine()
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_PAUSE -> {
                UnifyCoreBridge.nativeSetAvailability("paused")
                discovery.stopAll()
                updateNotification("Paused — not discoverable")
                refreshSnapshot()
                return START_STICKY
            }
            ACTION_RESUME -> {
                startPeerEngine()
                return START_STICKY
            }
            else -> {
                startForeground(NOTIFICATION_ID, buildNotification("Starting peer runtime…"))
                startPeerEngine()
                return START_STICKY
            }
        }
    }

    private fun startPeerEngine() {
        serviceScope.launch {
            val dbFile = File(filesDir, "unify.db")
            val rxDir = File(getExternalFilesDir(null) ?: filesDir, "Received").apply { mkdirs() }
            val deviceName = "${Build.MANUFACTURER} ${Build.MODEL}".trim().ifEmpty { "Android Device" }
            val deviceType = detectDeviceType()

            val startJson = try {
                UnifyCoreBridge.nativeStartPeerRuntime(
                    dbPath = dbFile.absolutePath,
                    deviceName = deviceName,
                    deviceType = deviceType,
                    bindPort = 0,
                    receiveDir = rxDir.absolutePath,
                )
            } catch (e: Throwable) {
                "error:${e.message}"
            }

            if (startJson.startsWith("error:")) {
                _lastError.value = startJson.removePrefix("error:")
                updateNotification("Runtime error — check diagnostics")
                return@launch
            }

            val port = Regex("\"port\"\\s*:\\s*(\\d+)").find(startJson)?.groupValues?.get(1)?.toIntOrNull() ?: 0
            _lastError.value = null
            updateNotification("Available on port $port — discoverable")

            discovery.startAdvertising(
                displayName = deviceName,
                deviceType = deviceType,
                port = port,
                onError = { _lastError.value = it },
            )
            discovery.startDiscovery(
                onFound = { tempId, name, type, host, peerPort ->
                    UnifyCoreBridge.nativeOnPeerDiscovered(tempId, name, type, host, peerPort)
                    refreshSnapshot()
                },
                onLost = { tempId ->
                    UnifyCoreBridge.nativeOnPeerLost(tempId)
                    refreshSnapshot()
                },
                onError = { _lastError.value = it },
            )

            pollJob?.cancel()
            pollJob = serviceScope.launch {
                while (isActive) {
                    refreshSnapshot()
                    delay(1500)
                }
            }
        }
    }

    private fun stopPeerEngine() {
        pollJob?.cancel()
        pollJob = null
        discovery.stopAll()
        try {
            UnifyCoreBridge.nativeStopPeerRuntime()
        } catch (_: Throwable) {
        }
        refreshSnapshot()
    }

    private fun refreshSnapshot() {
        try {
            _runtimeStateJson.value = UnifyCoreBridge.nativeGetRuntimeState()
        } catch (_: Throwable) {
        }
    }

    private fun detectDeviceType(): String {
        val sw = resources.configuration.smallestScreenWidthDp
        return if (sw >= 600) "tablet" else "phone"
    }

    private fun ensureNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val mgr = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Unify Peer Connectivity",
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                description = "Shows when Unify is available for local peer-to-peer connections."
            }
            mgr.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(text: String): Notification {
        val openIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        return builder
            .setContentTitle("Unify")
            .setContentText(text)
            .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth)
            .setContentIntent(openIntent)
            .setOngoing(true)
            .build()
    }

    private fun updateNotification(text: String) {
        val mgr = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        mgr.notify(NOTIFICATION_ID, buildNotification(text))
    }

    override fun onDestroy() {
        stopPeerEngine()
        serviceScope.cancel()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        const val CHANNEL_ID = "unify_peer_runtime"
        const val NOTIFICATION_ID = 4201
        const val ACTION_START = "org.unify.app.action.START_PEER"
        const val ACTION_PAUSE = "org.unify.app.action.PAUSE_PEER"
        const val ACTION_RESUME = "org.unify.app.action.RESUME_PEER"
        const val ACTION_STOP = "org.unify.app.action.STOP_PEER"

        private val _runtimeStateJson = MutableStateFlow("{}")
        val runtimeStateJson: StateFlow<String> = _runtimeStateJson.asStateFlow()

        private val _lastError = MutableStateFlow<String?>(null)
        val lastError: StateFlow<String?> = _lastError.asStateFlow()

        fun start(context: Context) {
            val intent = Intent(context, UnifyPeerService::class.java).setAction(ACTION_START)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        fun setAvailability(context: Context, mode: String) {
            val action = when (mode) {
                "paused" -> ACTION_PAUSE
                "offline" -> ACTION_STOP
                else -> ACTION_RESUME
            }
            val intent = Intent(context, UnifyPeerService::class.java).setAction(action)
            if (mode == "available") {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            } else {
                context.startService(intent)
            }
        }
    }
}
