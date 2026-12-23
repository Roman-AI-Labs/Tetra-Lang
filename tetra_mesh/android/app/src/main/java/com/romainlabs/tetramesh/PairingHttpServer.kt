package com.romainlabs.tetramesh

import org.json.JSONObject
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket

/**
 * Loopback-only pairing endpoint used by the desktop over an authorized ADB
 * forward (`adb forward tcp:15556 tcp:15556`). Serves only the public pairing
 * payload (certificate + fingerprint); no private key material is exposed.
 */
object PairingHttpServer {
    const val PORT = 15556
    @Volatile private var running = false
    private var server: ServerSocket? = null
    private var thread: Thread? = null

    fun start() {
        if (running) return
        running = true
        thread = Thread {
            try {
                val s = ServerSocket()
                s.reuseAddress = true
                s.bind(InetSocketAddress("127.0.0.1", PORT))
                server = s
                while (running) {
                    val client = try {
                        s.accept()
                    } catch (_: Throwable) {
                        break
                    }
                    Thread { handle(client) }.apply { isDaemon = true; start() }
                }
            } catch (_: Throwable) {
                // Port busy or sockets unavailable; pairing HTTP is optional.
            }
        }.apply {
            isDaemon = true
            name = "TetraMeshPairingHttp"
            start()
        }
    }

    private fun handle(client: Socket) {
        client.use { socket ->
            try {
                socket.soTimeout = 1500
                val reader = socket.getInputStream().bufferedReader()
                val requestLine = reader.readLine() ?: return
                val path = requestLine.split(" ").getOrNull(1) ?: "/"
                // Drain remaining request headers.
                while (true) {
                    val line = reader.readLine() ?: break
                    if (line.isEmpty()) break
                }
                val body = if (path.startsWith("/pairing")) {
                    val qr = WorkerRuntime.pairingQr
                    if (qr.isNullOrBlank()) {
                        JSONObject()
                            .put("status", "error")
                            .put("reason", "pairing payload not ready")
                            .toString()
                    } else {
                        JSONObject()
                            .put("status", "ok")
                            .put("qr", qr)
                            .put("device_id", WorkerRuntime.pairingDeviceId ?: "")
                            .put("fingerprint", WorkerRuntime.pairingFingerprint ?: "")
                            .toString()
                    }
                } else {
                    JSONObject().put("error", "not found").toString()
                }
                val bytes = body.toByteArray(Charsets.UTF_8)
                val response = "HTTP/1.1 200 OK\r\n" +
                    "Content-Type: application/json; charset=utf-8\r\n" +
                    "Content-Length: ${bytes.size}\r\n" +
                    "Connection: close\r\n\r\n"
                socket.getOutputStream().write(response.toByteArray(Charsets.UTF_8))
                socket.getOutputStream().write(bytes)
                socket.getOutputStream().flush()
            } catch (_: Throwable) {
                // Ignore malformed/aborted clients.
            }
        }
    }

    fun stop() {
        running = false
        try {
            server?.close()
        } catch (_: Throwable) {
        }
        server = null
        thread = null
    }
}
