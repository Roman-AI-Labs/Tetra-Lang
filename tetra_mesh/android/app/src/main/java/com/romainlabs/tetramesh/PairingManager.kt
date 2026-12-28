package com.romainlabs.tetramesh

import android.content.Context
import java.net.Inet4Address
import java.net.NetworkInterface
import java.util.Collections

/**
 * Auto-starts the mutual-TLS TMP worker listener and maintains the pairing
 * payload/QR/key shown to the desktop coordinator.
 */
object PairingManager {
    const val DEFAULT_PORT = 15555

    fun localIpAddress(): String {
        try {
            val preferred = mutableListOf<String>()
            val candidates = mutableListOf<String>()
            for (nif in Collections.list(NetworkInterface.getNetworkInterfaces())) {
                if (!nif.isUp || nif.isLoopback) continue
                val name = nif.name.lowercase()
                // wlan0 is the normal Wi-Fi station interface; avoid soft-AP /
                // p2p interfaces when a station address is available.
                val isStation = name == "wlan0" || name.startsWith("wlan")
                for (addr in Collections.list(nif.inetAddresses)) {
                    if (addr is Inet4Address && !addr.isLoopbackAddress && !addr.isLinkLocalAddress) {
                        val host = addr.hostAddress ?: continue
                        if (!host.startsWith("169.254.")) {
                            candidates.add(host)
                            if (isStation) preferred.add(host)
                        }
                    }
                }
            }
            (preferred + candidates).firstOrNull { it.startsWith("192.168.") }?.let { return it }
            preferred.firstOrNull()?.let { return it }
            candidates.firstOrNull {
                it.startsWith("10.") || it.startsWith("172.")
            }?.let { return it }
            candidates.firstOrNull()?.let { return it }
        } catch (_: Throwable) {
            // fall through to loopback
        }
        return "127.0.0.1"
    }

    /** Start listener on fixed port 15555 (fallback ephemeral) and build pairing payload. */
    fun startAutoListener(@Suppress("UNUSED_PARAMETER") context: Context): Boolean {
        val preferred = "0.0.0.0:$DEFAULT_PORT"
        var address: String? = null
        when (val first = TetraMeshBridge.startListener(preferred)) {
            is Promise.Resolved -> address = first.value.address
            is Promise.Rejected -> {
                when (val fallback = TetraMeshBridge.startListener("0.0.0.0:0")) {
                    is Promise.Resolved -> address = fallback.value.address
                    is Promise.Rejected -> {
                        WorkerRuntime.lastPairingError = fallback.error.message
                        return false
                    }
                }
            }
        }
        if (address.isNullOrBlank()) return false
        WorkerRuntime.listenerAddress = address
        val port = address.substringAfterLast(':', "").toIntOrNull() ?: DEFAULT_PORT
        val ip = localIpAddress()
        WorkerRuntime.localIp = ip
        return refreshPairingPayload("$ip:$port")
    }

    fun refreshPairingPayload(address: String = WorkerRuntime.endpoint()): Boolean {
        return when (val res = TetraMeshBridge.getPairingPayload(address)) {
            is Promise.Resolved -> {
                val value = res.value
                WorkerRuntime.pairingQr = value.qr
                WorkerRuntime.pairingKey = value.key
                WorkerRuntime.pairingFingerprint = value.fingerprint
                WorkerRuntime.pairingDeviceId = value.deviceId
                WorkerRuntime.lastPairingError = null
                true
            }
            is Promise.Rejected -> {
                WorkerRuntime.lastPairingError = res.error.message ?: "pairing payload failed"
                false
            }
        }
    }

    fun pairWithDesktopQr(qr: String, transport: String = "QR / Wi-Fi"): Result<String> {
        val trimmed = qr.trim()
        if (trimmed.isEmpty()) return Result.failure(IllegalArgumentException("Pairing key/QR is empty"))
        return when (val res = TetraMeshBridge.pairWithQr(trimmed)) {
            is Promise.Resolved -> {
                val id = res.value.deviceId ?: "paired"
                var name = id
                try {
                    val payload = org.json.JSONObject(trimmed)
                    name = payload.optString("device_name", id)
                    WorkerRuntime.connectedPeerId = payload.optString("device_id", id)
                    WorkerRuntime.connectedPeerName = name
                    WorkerRuntime.connectedPeerTransport = transport
                    WorkerRuntime.pairingMessage = "Connected to ${WorkerRuntime.connectedPeerAlias ?: name}"
                } catch (_: Throwable) {
                    WorkerRuntime.connectedPeerId = id
                    WorkerRuntime.connectedPeerName = name
                    WorkerRuntime.connectedPeerTransport = transport
                }
                Result.success(id)
            }
            is Promise.Rejected -> Result.failure(res.error)
        }
    }

    private const val PEER_PREFS = "tetramesh_peer"
    private const val KEY_ALIAS = "alias"

    fun loadPeerAlias(context: Context): String? =
        context.getSharedPreferences(PEER_PREFS, Context.MODE_PRIVATE).getString(KEY_ALIAS, null)

    fun setPeerAlias(context: Context, alias: String) {
        context.getSharedPreferences(PEER_PREFS, Context.MODE_PRIVATE)
            .edit().putString(KEY_ALIAS, alias.trim()).apply()
        WorkerRuntime.connectedPeerAlias = alias.trim().ifEmpty { null }
    }

    fun peerDisplayName(context: Context): String? =
        loadPeerAlias(context) ?: WorkerRuntime.connectedPeerName ?: WorkerRuntime.connectedPeerId

    fun stopListener() {
        TetraMeshBridge.stopListener()
    }
}
