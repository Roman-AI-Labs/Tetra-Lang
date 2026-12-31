package com.romainlabs.tetramesh

import android.content.Context
import android.util.Log
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.net.InetSocketAddress
import java.net.Socket

/**
 * USB auto-pairing on the phone side: the desktop bridges its public pairing
 * endpoint through `adb reverse tcp:15557 tcp:<launcher_port>`. When that
 * loopback endpoint answers we pin the desktop certificate automatically,
 * completing mutual trust so the desktop can connect, and surface the peer as
 * "Connected to <name>". Polling is independent of the charging-state flag
 * because the reverse tunnel only exists while USB/ADB is attached.
 *
 * Uses a raw loopback socket (HTTP/1.0) instead of HttpURLConnection so no
 * cleartext/OkHttp keep-alive policy can interfere with the ADB tunnel.
 */
object UsbAutoConnector {
    private const val HOST = "127.0.0.1"
    private const val PORT = 15557
    private const val PATH = "/api/pairing_public"
    @Volatile private var running = false
    private var thread: Thread? = null
    @Volatile private var lastPeerId: String? = null
    @Volatile private var lastFingerprint: String? = null
    @Volatile private var appContext: Context? = null

    fun start(context: Context) {
        if (running) return
        appContext = context.applicationContext
        running = true
        thread = Thread {
            while (running) {
                try {
                    poll()
                } catch (t: Throwable) {
                    Log.d(TAG, "USB auto poll: ${t.javaClass.simpleName}: ${t.message}")
                }
                try {
                    Thread.sleep(2500)
                } catch (_: InterruptedException) {
                    break
                }
            }
        }.apply {
            isDaemon = true
            name = "TetraMeshUsbAuto"
            start()
        }
    }

    private fun fetchPairingBody(): String? {
        Socket().use { socket ->
            socket.connect(InetSocketAddress(HOST, PORT), 1200)
            socket.soTimeout = 1500
            val request = "GET $PATH HTTP/1.0\r\nHost: $HOST\r\nConnection: close\r\n\r\n"
            socket.getOutputStream().write(request.toByteArray(Charsets.UTF_8))
            socket.getOutputStream().flush()
            val out = ByteArrayOutputStream()
            val buf = ByteArray(4096)
            while (true) {
                val n = socket.getInputStream().read(buf)
                if (n <= 0) break
                out.write(buf, 0, n)
                if (out.size() > 128 * 1024) break
            }
            val raw = out.toString(Charsets.UTF_8.name())
            val split = raw.indexOf("\r\n\r\n")
            if (split < 0) return null
            val head = raw.substring(0, split)
            if (!head.startsWith("HTTP/1.0 200") && !head.startsWith("HTTP/1.1 200")) return null
            return raw.substring(split + 4)
        }
    }

    private fun poll() {
        val body = fetchPairingBody() ?: return
        val envelope = JSONObject(body)
        val controlToken = envelope.optString("control_token", "")
        if (controlToken.isNotBlank()) {
            WorkerRuntime.laptopControlToken = controlToken
        }
        // Remember PC LAN/VPN addresses so Wi-Fi boost can reach the helper
        // even when local broadcast or phone -> PC LAN routing is blocked.
        appContext?.let { ctx ->
            val ips = envelope.optJSONArray("peer_ips")
            val port = envelope.optInt("peer_http_port", 15557)
            if (ips != null) {
                val hosts = mutableListOf<String>()
                for (i in 0 until ips.length()) {
                    val host = ips.optString(i, "").trim()
                    if (host.isNotBlank()) hosts.add(host)
                }
                PeerBoostManager.rememberHosts(ctx, hosts, port)
            }
        }
        val qr = envelope.optString("qr", "")
        if (qr.isBlank()) return
        val payload = JSONObject(qr)
        val peerId = payload.optString("device_id", "")
        val peerName = payload.optString("device_name", peerId)
        val fingerprint = payload.optString("fingerprint", "")
        if (peerId.isBlank()) return
        // The reverse endpoint answered, so USB/ADB is live.
        WorkerRuntime.usbConnected = true
        // Desktop identities are per-launch, so re-pin whenever the advertised
        // fingerprint changes even if the device id is unchanged.
        if (peerId == lastPeerId && fingerprint == lastFingerprint) return
        val result = PairingManager.pairWithDesktopQr(qr, transport = "USB")
        if (result.isSuccess) {
            lastPeerId = peerId
            lastFingerprint = fingerprint
            appContext?.let { ctx ->
                WorkerRuntime.connectedPeerAlias = PairingManager.loadPeerAlias(ctx)
            }
            WorkerRuntime.connectedPeerId = peerId
            WorkerRuntime.connectedPeerName = peerName
            WorkerRuntime.pairingMessage =
                "Connected to ${WorkerRuntime.connectedPeerAlias ?: peerName}"
            Log.i(TAG, "USB paired with desktop $peerName ($peerId)")
            // Sync immediately over Wi-Fi too: the desktop public payload just
            // taught us its LAN/VPN addresses, so kick the Wi-Fi boost tick now
            // instead of waiting for the 15 s guard loop.
            appContext?.let { ctx ->
                Thread {
                    try {
                        PeerBoostManager.autoTick(ctx)
                    } catch (_: Throwable) {
                    }
                    try {
                        LaptopBoostManager.autoTick(ctx)
                    } catch (_: Throwable) {
                    }
                }.apply {
                    isDaemon = true
                    name = "TetraMeshUsbSync"
                    start()
                }
            }
        } else {
            Log.w(TAG, "USB pair failed: ${result.exceptionOrNull()?.message}")
        }
    }

    fun stop() {
        running = false
        thread = null
        lastPeerId = null
        lastFingerprint = null
    }

    private const val TAG = "TetraMeshUsb"
}
