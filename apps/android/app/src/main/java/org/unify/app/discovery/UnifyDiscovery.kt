package org.unify.app.discovery

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.util.Log
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

/**
 * Symmetric bidirectional DNS-SD / mDNS LAN discovery & advertisement for `_unify._tcp.`.
 *
 * Fixes for real physical Android phones & tablets:
 * - Acquires a reference-counted `WifiManager.MulticastLock` while discovering so Wi-Fi chipsets
 *   do not silently drop incoming mDNS multicast responses.
 * - Uses API 34+ `registerServiceInfoCallback` when available and serializes fallback `resolveService`
 *   on older versions.
 * - Never leaves discovery permanently dead after a transient failure; supports explicit `restartDiscovery()`.
 */
class UnifyDiscovery(private val context: Context) {
    private val nsdManager = context.getSystemService(Context.NSD_SERVICE) as? NsdManager
    private val wifiManager = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
    private var multicastLock: WifiManager.MulticastLock? = null
    private val callbackExecutor = Executors.newSingleThreadExecutor()

    @Volatile private var activeDiscoveryListener: NsdManager.DiscoveryListener? = null
    @Volatile private var activeRegistrationListener: NsdManager.RegistrationListener? = null
    @Volatile private var registeredServiceName: String? = null
    @Volatile private var localServiceName: String? = null
    @Volatile private var lastDisplayName: String = "Unify-Android"
    @Volatile private var lastDeviceType: String = "phone"
    @Volatile private var lastPort: Int = 0
    @Volatile private var lastShortId: String = ""
    @Volatile private var lastErrorHandler: ((String) -> Unit)? = null
    @Volatile private var lastLostHandler: ((String) -> Unit)? = null

    private val resolvedPeers = ConcurrentHashMap<String, NsdServiceInfo>()
    private val activeInfoCallbacks = ConcurrentHashMap<String, Any>()
    @Volatile private var foundCallback: ((String, String, String, String, Int) -> Unit)? = null

    private fun acquireMulticastLock() {
        try {
            if (multicastLock == null) {
                multicastLock = wifiManager?.createMulticastLock("UnifyMdnsLock")?.apply {
                    setReferenceCounted(false)
                }
            }
            if (multicastLock?.isHeld == false) {
                multicastLock?.acquire()
            }
        } catch (e: Throwable) {
            Log.w(TAG, "MulticastLock unavailable", e)
        }
    }

    private fun releaseMulticastLock() {
        try {
            if (multicastLock?.isHeld == true) {
                multicastLock?.release()
            }
        } catch (_: Throwable) {
        }
    }

    fun startAdvertising(
        displayName: String,
        deviceType: String,
        port: Int,
        shortId: String,
        protocolMajor: Int = 1,
        onRegistered: (String) -> Unit = {},
        onError: (String) -> Unit = {},
    ) {
        lastDisplayName = displayName
        lastDeviceType = deviceType
        lastPort = port
        lastShortId = shortId
        lastErrorHandler = onError

        val manager = nsdManager ?: run {
            onError("NsdManager unavailable on this device")
            return
        }
        stopAdvertising()
        if (port <= 0) return

        val safeName = displayName.replace(Regex("[^A-Za-z0-9_-]"), "-").take(40).ifEmpty { "Unify-Android" }
        localServiceName = "Unify-$safeName-${shortId.take(12)}"
        val info = NsdServiceInfo().apply {
            serviceName = localServiceName
            serviceType = SERVICE_TYPE
            setPort(port)
            setAttribute("platform", "android")
            setAttribute("device_type", deviceType)
            setAttribute("proto", protocolMajor.toString())
            setAttribute("name", displayName.take(40))
            setAttribute("instance_id", shortId)
        }

        val listener = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(serviceInfo: NsdServiceInfo) {
                if (activeRegistrationListener !== this) return
                registeredServiceName = serviceInfo.serviceName
                onRegistered(serviceInfo.serviceName)
            }

            override fun onRegistrationFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {
                onError("Discovery advertisement failed (NSD code $errorCode)")
            }

            override fun onServiceUnregistered(serviceInfo: NsdServiceInfo) {}
            override fun onUnregistrationFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {}
        }

        activeRegistrationListener = listener
        try {
            manager.registerService(info, NsdManager.PROTOCOL_DNS_SD, listener)
        } catch (e: Exception) {
            onError("Advertisement error: ${e.message}")
        }
    }

    fun stopAdvertising() {
        val listener = activeRegistrationListener ?: return
        activeRegistrationListener = null
        registeredServiceName = null
        try {
            nsdManager?.unregisterService(listener)
        } catch (_: IllegalArgumentException) {
            // Already unregistered.
        }
    }

    fun startDiscovery(
        onFound: (tempId: String, displayName: String, deviceType: String, hostAddress: String, port: Int) -> Unit,
        onLost: (tempId: String) -> Unit = {},
        onError: (String) -> Unit = {},
    ) {
        val manager = nsdManager ?: run {
            onError("NsdManager unavailable on this device")
            return
        }
        stopDiscovery()
        acquireMulticastLock()
        foundCallback = onFound
        lastLostHandler = onLost
        lastErrorHandler = onError

        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(regType: String) {}

            private val waiting = ArrayDeque<NsdServiceInfo>()
            private val present = mutableSetOf<String>()
            private var resolving = false

            @Synchronized
            override fun onServiceFound(service: NsdServiceInfo) {
                if (activeDiscoveryListener !== this) return
                if (service.serviceName == registeredServiceName || service.serviceName == localServiceName) return
                if (lastShortId.isNotBlank() && service.serviceName.contains(lastShortId.take(12), ignoreCase = true)) return

                if (Build.VERSION.SDK_INT >= 34) {
                    if (!present.add(service.serviceName)) return
                    registerServiceInfoWatcher(manager, service, onFound, onLost)
                } else {
                    if (present.add(service.serviceName)) waiting.addLast(service)
                    resolveNext()
                }
            }

            @Synchronized
            private fun resolveNext() {
                if (activeDiscoveryListener !== this || resolving || waiting.isEmpty()) return
                val service = waiting.removeFirst()
                resolving = true
                try {
                    @Suppress("DEPRECATION")
                    manager.resolveService(service, object : NsdManager.ResolveListener {
                        override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {
                            finishResolution(info, false, errorCode)
                        }
                        override fun onServiceResolved(info: NsdServiceInfo) {
                            finishResolution(info, true, 0)
                        }
                    })
                } catch (_: Exception) {
                    finishResolution(service, false, -1)
                }
            }

            @Synchronized
            private fun finishResolution(info: NsdServiceInfo, success: Boolean, errorCode: Int) {
                resolving = false
                if (activeDiscoveryListener !== this) return
                if (success && present.contains(info.serviceName)) {
                    if (emitPeer(info, onFound)) resolvedPeers[info.serviceName] = info
                } else if (!success) {
                    present.remove(info.serviceName)
                    if (errorCode != 3) { // Ignore benign FAILURE_ALREADY_ACTIVE (3)
                        onError("Could not resolve nearby device '${info.serviceName}' (code $errorCode)")
                    }
                }
                resolveNext()
            }

            @Synchronized
            override fun onServiceLost(service: NsdServiceInfo) {
                if (activeDiscoveryListener !== this) return
                present.remove(service.serviceName)
                waiting.removeAll { it.serviceName == service.serviceName }
                resolvedPeers.remove(service.serviceName)
                unregisterServiceInfoWatcher(manager, service.serviceName)
                onLost(service.serviceName)
            }

            override fun onDiscoveryStopped(serviceType: String) {}

            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                if (activeDiscoveryListener !== this) return
                onError("Discovery start failed (NSD code $errorCode). Tap Retry Discovery.")
                stopDiscovery()
            }

            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}
        }

        activeDiscoveryListener = listener
        try {
            manager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
        } catch (e: Exception) {
            onError("Discovery error: ${e.message}")
        }
    }

    private fun registerServiceInfoWatcher(
        manager: NsdManager,
        service: NsdServiceInfo,
        onFound: (String, String, String, String, Int) -> Unit,
        onLost: (String) -> Unit,
    ) {
        if (Build.VERSION.SDK_INT < 34) return
        unregisterServiceInfoWatcher(manager, service.serviceName)
        val cb = object : NsdManager.ServiceInfoCallback {
            override fun onServiceInfoCallbackRegistrationFailed(errorCode: Int) {
                activeInfoCallbacks.remove(service.serviceName)
            }

            override fun onServiceUpdated(info: NsdServiceInfo) {
                if (emitPeer(info, onFound)) resolvedPeers[info.serviceName] = info
            }

            override fun onServiceLost() {
                resolvedPeers.remove(service.serviceName)
                onLost(service.serviceName)
            }

            override fun onServiceInfoCallbackUnregistered() {
                activeInfoCallbacks.remove(service.serviceName)
            }
        }
        activeInfoCallbacks[service.serviceName] = cb
        try {
            manager.registerServiceInfoCallback(service, callbackExecutor, cb)
        } catch (e: Throwable) {
            activeInfoCallbacks.remove(service.serviceName)
            Log.w(TAG, "registerServiceInfoCallback failed, ignoring ${service.serviceName}", e)
        }
    }

    private fun unregisterServiceInfoWatcher(manager: NsdManager, serviceName: String) {
        if (Build.VERSION.SDK_INT < 34) return
        val cb = activeInfoCallbacks.remove(serviceName) as? NsdManager.ServiceInfoCallback ?: return
        runCatching { manager.unregisterServiceInfoCallback(cb) }
    }

    private fun emitPeer(info: NsdServiceInfo, callback: (String, String, String, String, Int) -> Unit): Boolean {
        if (info.serviceName == registeredServiceName || info.serviceName == localServiceName) return false
        if (lastShortId.isNotBlank() && info.serviceName.contains(lastShortId.take(12), ignoreCase = true)) return false
        val ipv4 = if (Build.VERSION.SDK_INT >= 34) {
            info.hostAddresses.firstOrNull { it is Inet4Address && !it.isLoopbackAddress && !it.isLinkLocalAddress && !it.isAnyLocalAddress }
        } else null
        @Suppress("DEPRECATION")
        val address = ipv4 ?: info.host ?: return false
        if (address.isAnyLocalAddress || address.isLoopbackAddress || address.isLinkLocalAddress || info.port <= 0 || isLocalAddress(address)) return false
        val host = address.hostAddress ?: return false
        val name = info.attributes["name"]?.let { String(it, Charsets.UTF_8) }?.ifBlank { info.serviceName } ?: info.serviceName
        val type = info.attributes["device_type"]?.let { String(it, Charsets.UTF_8) } ?: "unknown"
        callback(info.serviceName, name, type, host, info.port)
        return true
    }

    private fun isLocalAddress(address: InetAddress): Boolean = try {
        NetworkInterface.getNetworkInterfaces()?.toList()?.any { network ->
            network.inetAddresses.toList().any { it == address }
        } == true
    } catch (_: Exception) { false }

    /** Re-advertises and restarts browsing cleanly after Wi-Fi changes or user Refresh. */
    fun restartDiscovery() {
        val found = foundCallback ?: return
        val lost = lastLostHandler ?: {}
        val err = lastErrorHandler ?: {}
        if (lastPort > 0) {
            startAdvertising(lastDisplayName, lastDeviceType, lastPort, lastShortId, onError = err)
        }
        startDiscovery(found, lost, err)
    }

    /** NSD owns service expiry. Refresh entries still present in its registry for the Rust snapshot TTL. */
    fun refreshKnownPeers() {
        val callback = foundCallback ?: return
        resolvedPeers.values.forEach { emitPeer(it, callback) }
    }

    fun stopDiscovery() {
        val mgr = nsdManager
        if (mgr != null) {
            activeInfoCallbacks.keys.toList().forEach { unregisterServiceInfoWatcher(mgr, it) }
        }
        activeInfoCallbacks.clear()
        resolvedPeers.clear()
        val listener = activeDiscoveryListener
        activeDiscoveryListener = null
        if (listener != null) {
            try {
                mgr?.stopServiceDiscovery(listener)
            } catch (_: IllegalArgumentException) {
                // Already stopped.
            }
        }
        releaseMulticastLock()
    }

    fun stopAll() {
        foundCallback = null
        stopDiscovery()
        stopAdvertising()
    }

    companion object {
        private const val TAG = "UnifyDiscovery"
        const val SERVICE_TYPE = "_unify._tcp."

        /** Enumerate real LAN IPv4 addresses on this Android device (excludes loopback/link-local/VPN tun). */
        fun listLocalIpv4Addresses(): List<Pair<String, String>> {
            val out = mutableListOf<Pair<String, String>>()
            runCatching {
                val nets = NetworkInterface.getNetworkInterfaces()?.toList().orEmpty()
                for (ni in nets) {
                    if (!ni.isUp || ni.isLoopback) continue
                    val lname = ni.name.lowercase()
                    if (lname.startsWith("tun") || lname.startsWith("ppp") || lname.startsWith("rmnet") || lname.startsWith("dummy")) continue
                    for (addr in ni.inetAddresses.toList()) {
                        if (addr is Inet4Address && !addr.isLoopbackAddress && !addr.isAnyLocalAddress && !addr.isLinkLocalAddress) {
                            val ip = addr.hostAddress ?: continue
                            val label = when {
                                lname.startsWith("wlan") -> "Wi-Fi"
                                lname.startsWith("eth") -> "Ethernet"
                                lname.startsWith("ap") || lname.startsWith("swlan") -> "Hotspot"
                                else -> ni.name
                            }
                            out.add(label to ip)
                        }
                    }
                }
            }
            return out.sortedByDescending { (label, ip) ->
                (if (label == "Wi-Fi") 100 else if (label == "Ethernet") 80 else 20) +
                    (if (ip.startsWith("192.168.")) 10 else if (ip.startsWith("10.")) 5 else 0)
            }
        }

        fun detectPrimaryIpv4(): String? = listLocalIpv4Addresses().firstOrNull()?.second
    }
}
