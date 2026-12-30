package org.unify.app.discovery

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo

/**
 * DNS-SD / mDNS LAN discovery for `_unify._tcp.` (§5.1).
 * Discovery is strictly a hint — never used as authentication.
 */
class UnifyDiscovery(context: Context) {
    private val nsdManager = context.getSystemService(Context.NSD_SERVICE) as? NsdManager
    private var activeListener: NsdManager.DiscoveryListener? = null

    fun startDiscovery(
        onFound: (hostAddress: String, port: Int, serviceName: String) -> Unit,
        onError: (String) -> Unit,
    ) {
        val manager = nsdManager ?: run {
            onError("NsdManager unavailable on this device")
            return
        }
        stopDiscovery()

        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(regType: String) {}

            override fun onServiceFound(service: NsdServiceInfo) {
                @Suppress("DEPRECATION")
                manager.resolveService(service, object : NsdManager.ResolveListener {
                    override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {
                        onError("Resolve failed (code $errorCode)")
                    }

                    override fun onServiceResolved(info: NsdServiceInfo) {
                        @Suppress("DEPRECATION")
                        val host = info.host?.hostAddress ?: return
                        onFound(host, info.port, info.serviceName)
                    }
                })
            }

            override fun onServiceLost(service: NsdServiceInfo) {}
            override fun onDiscoveryStopped(serviceType: String) {}

            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                onError("Discovery start failed (code $errorCode)")
                stopDiscovery()
            }

            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}
        }

        activeListener = listener
        manager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
    }

    fun stopDiscovery() {
        val listener = activeListener ?: return
        activeListener = null
        try {
            nsdManager?.stopServiceDiscovery(listener)
        } catch (_: IllegalArgumentException) {
            // Already stopped.
        }
    }

    companion object {
        const val SERVICE_TYPE = "_unify._tcp."
    }
}
