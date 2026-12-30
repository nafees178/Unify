package org.unify.app.discovery

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo

/**
 * Symmetric bidirectional DNS-SD / mDNS LAN discovery & advertisement for `_unify._tcp.`.
 * Advertises ONLY non-sensitive metadata (display name, device type, protocol major, listening port).
 * Never broadcasts private keys, credentials, or pairing secrets. Discovery is strictly a hint.
 */
class UnifyDiscovery(context: Context) {
    private val nsdManager = context.getSystemService(Context.NSD_SERVICE) as? NsdManager
    private var activeDiscoveryListener: NsdManager.DiscoveryListener? = null
    private var activeRegistrationListener: NsdManager.RegistrationListener? = null
    private var registeredServiceName: String? = null

    fun startAdvertising(
        displayName: String,
        deviceType: String,
        port: Int,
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
        val info = NsdServiceInfo().apply {
            serviceName = "Unify-$safeName"
            serviceType = SERVICE_TYPE
            setPort(port)
            setAttribute("platform", "android")
            setAttribute("device_type", deviceType)
            setAttribute("proto", protocolMajor.toString())
            setAttribute("name", displayName.take(40))
        }

        val listener = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(serviceInfo: NsdServiceInfo) {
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

        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(regType: String) {}

            override fun onServiceFound(service: NsdServiceInfo) {
                if (service.serviceName == registeredServiceName) return
                @Suppress("DEPRECATION")
                manager.resolveService(service, object : NsdManager.ResolveListener {
                    override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {
                        onError("Resolve failed (code $errorCode)")
                    }

                    override fun onServiceResolved(info: NsdServiceInfo) {
                        if (info.serviceName == registeredServiceName) return
                        @Suppress("DEPRECATION")
                        val host = info.host?.hostAddress ?: return
                        if (host == "0.0.0.0" || host == "127.0.0.1" || info.port <= 0) return
                        val nameAttr = info.attributes["name"]?.let { String(it, Charsets.UTF_8) }
                        val typeAttr = info.attributes["device_type"]?.let { String(it, Charsets.UTF_8) }
                        onFound(
                            info.serviceName,
                            nameAttr?.ifBlank { info.serviceName } ?: info.serviceName,
                            typeAttr?.ifBlank { "unknown" } ?: "unknown",
                            host,
                            info.port,
                        )
                    }
                })
            }

            override fun onServiceLost(service: NsdServiceInfo) {
                onLost(service.serviceName)
            }

            override fun onDiscoveryStopped(serviceType: String) {}

            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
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

    fun stopDiscovery() {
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
