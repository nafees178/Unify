package org.unify.app.discovery

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import java.net.NetworkInterface
import java.net.InetAddress

/**
 * Symmetric bidirectional DNS-SD / mDNS LAN discovery & advertisement for `_unify._tcp.`.
 * Advertises ONLY non-sensitive metadata (display name, device type, protocol major, listening port).
 * Never broadcasts private keys, credentials, or pairing secrets. Discovery is strictly a hint.
 */
class UnifyDiscovery(context: Context) {
    private val nsdManager = context.getSystemService(Context.NSD_SERVICE) as? NsdManager
    @Volatile private var activeDiscoveryListener: NsdManager.DiscoveryListener? = null
    @Volatile private var activeRegistrationListener: NsdManager.RegistrationListener? = null
    @Volatile private var registeredServiceName: String? = null
    @Volatile private var localServiceName: String? = null
    private val resolvedPeers = java.util.concurrent.ConcurrentHashMap<String, NsdServiceInfo>()
    @Volatile private var foundCallback: ((String, String, String, String, Int) -> Unit)? = null

    fun startAdvertising(
        displayName: String,
        deviceType: String,
        port: Int,
        shortId: String,
        protocolMajor: Int = 1,
        onRegistered: (String) -> Unit = {},
        onError: (String) -> Unit = {},
    ) {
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
                onError("Advertisement failed (code $errorCode)")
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
        foundCallback = onFound

        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(regType: String) {}

            private val waiting = ArrayDeque<NsdServiceInfo>()
            private val present = mutableSetOf<String>()
            private var resolving = false

            @Synchronized
            override fun onServiceFound(service: NsdServiceInfo) {
                if (activeDiscoveryListener !== this || service.serviceName == registeredServiceName || service.serviceName == localServiceName) return
                if (present.add(service.serviceName)) waiting.addLast(service)
                resolveNext()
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
                            finishResolution(info, false)
                        }
                        override fun onServiceResolved(info: NsdServiceInfo) {
                            finishResolution(info, true)
                        }
                    })
                } catch (e: Exception) {
                    finishResolution(service, false)
                }
            }

            @Synchronized
            private fun finishResolution(info: NsdServiceInfo, success: Boolean) {
                resolving = false
                if (activeDiscoveryListener !== this) return
                if (success && present.contains(info.serviceName)) {
                    if (emitPeer(info, onFound)) resolvedPeers[info.serviceName] = info
                } else if (!success) {
                    present.remove(info.serviceName)
                    onError("Could not resolve a nearby Unify device")
                }
                resolveNext()
            }

            @Synchronized
            override fun onServiceLost(service: NsdServiceInfo) {
                if (activeDiscoveryListener !== this) return
                present.remove(service.serviceName)
                waiting.removeAll { it.serviceName == service.serviceName }
                resolvedPeers.remove(service.serviceName)
                onLost(service.serviceName)
            }

            override fun onDiscoveryStopped(serviceType: String) {}

            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                if (activeDiscoveryListener !== this) return
                onError("Discovery start failed (code $errorCode)")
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

    private fun emitPeer(info: NsdServiceInfo, callback: (String, String, String, String, Int) -> Unit): Boolean {
        if (info.serviceName == registeredServiceName || info.serviceName == localServiceName) return false
        @Suppress("DEPRECATION")
        val address = info.host ?: return false
        if (address.isAnyLocalAddress || address.isLoopbackAddress || info.port <= 0 || isLocalAddress(address)) return false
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

    /** NSD owns service expiry. Refresh entries still present in its registry for the Rust snapshot TTL. */
    fun refreshKnownPeers() {
        val callback = foundCallback ?: return
        resolvedPeers.values.forEach { emitPeer(it, callback) }
    }

    fun stopDiscovery() {
        foundCallback = null
        resolvedPeers.clear()
        val listener = activeDiscoveryListener ?: return
        activeDiscoveryListener = null
        try {
            nsdManager?.stopServiceDiscovery(listener)
        } catch (_: IllegalArgumentException) {
            // Already stopped.
        }
    }

    fun stopAll() {
        stopDiscovery()
        stopAdvertising()
    }

    companion object {
        const val SERVICE_TYPE = "_unify._tcp."
    }
}
