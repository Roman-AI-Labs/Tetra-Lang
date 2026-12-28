package com.romainlabs.tetramesh

import android.content.Context
import android.os.SystemClock
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Phone-initiated boost of the PC over the USB ADB reverse tunnel.
 *
 * The desktop launcher exposes `/api/pairing_public` and the fixed allowlisted
 * `/api/peer_boost` on the phone's loopback through `adb reverse tcp:15557`.
 * Only a TetraKernel warmup + deterministic timing job is performed.
 */
object LaptopBoostManager {
    private const val HOST = "127.0.0.1"
    private const val PORT = 15557
    private const val PUBLIC_PATH = "/api/pairing_public"
    private const val BOOST_PATH = "/api/peer_boost"
    private const val AUTO_COOLDOWN_MS = 12_000L

    private val busy = AtomicBoolean(false)
    @Volatile private var lastAutoAttemptMs = 0L

    data class Result(
        val ok: Boolean,
        val summary: String,
        val beforeMs: Double? = null,
        val afterMs: Double? = null,
        val speedup: Double? = null,
        val kernelVersion: String? = null,
    )

    /** USB auto-boost tick; gated by the Simple Mode USB switch. */
    fun autoTick(ctx: Context): Result? {
        if (!PeerBoostManager.isUsbEnabled(ctx)) {
            WorkerRuntime.usbStatus = "USB boost off"
            return null
        }
        if (!WorkerRuntime.usbConnected && WorkerRuntime.laptopControlToken.isNullOrBlank()) {
            WorkerRuntime.usbStatus = "Plug in USB to boost PC"
            return null
        }
        val now = SystemClock.elapsedRealtime()
        if (lastAutoAttemptMs != 0L && now - lastAutoAttemptMs < AUTO_COOLDOWN_MS) return null
        if (!busy.compareAndSet(false, true)) return null
        lastAutoAttemptMs = now
        return try {
            val result = boostLaptop()
            if (result.ok) {
                WorkerRuntime.phoneToPcOk = true
                WorkerRuntime.phoneToPcSummary = result.summary
                WorkerRuntime.phoneToPcAt = System.currentTimeMillis()
                WorkerRuntime.usbStatus = "Connected via USB · ${result.summary}"
                WorkerRuntime.usbConnected = true
            } else {
                WorkerRuntime.usbStatus = result.summary
            }
            result
        } finally {
            busy.set(false)
        }
    }

    private fun rawExchange(
        method: String,
        path: String,
        headers: Map<String, String> = emptyMap(),
    ): Pair<Int, String>? {
        Socket().use { socket ->
            socket.connect(InetSocketAddress(HOST, PORT), 1500)
            socket.soTimeout = 20000
            val req = StringBuilder()
            req.append("$method $path HTTP/1.0\r\n")
            req.append("Host: $HOST\r\n")
            req.append("Connection: close\r\n")
            for ((k, v) in headers) req.append("$k: $v\r\n")
            req.append("Content-Length: 0\r\n\r\n")
            socket.getOutputStream().write(req.toString().toByteArray(Charsets.UTF_8))
            socket.getOutputStream().flush()
            val out = ByteArrayOutputStream()
            val buf = ByteArray(4096)
            while (true) {
                val n = socket.getInputStream().read(buf)
                if (n <= 0) break
                out.write(buf, 0, n)
                if (out.size() > 256 * 1024) break
            }
            val raw = out.toString(Charsets.UTF_8.name())
            val split = raw.indexOf("\r\n\r\n")
            if (split < 0) return null
            val head = raw.substring(0, split)
            val status = head.lineSequence().firstOrNull()
                ?.split(" ")?.getOrNull(1)?.toIntOrNull() ?: 0
            return status to raw.substring(split + 4)
        }
    }

    private fun fetchControlToken(): String? {
        WorkerRuntime.laptopControlToken?.takeIf { it.isNotBlank() }?.let { return it }
        val resp = rawExchange("GET", PUBLIC_PATH) ?: return null
        if (resp.first != 200) return null
        val token = try {
            JSONObject(resp.second).optString("control_token", "")
        } catch (_: Throwable) {
            ""
        }
        if (token.isNotBlank()) WorkerRuntime.laptopControlToken = token
        return token.takeIf { it.isNotBlank() }
    }

    fun boostLaptop(): Result {
        return try {
            var token = fetchControlToken()
                ?: return Result(false, "PC not reachable over USB — connect USB and open TetraMesh on the PC")
            var resp = rawExchange(
                "POST",
                BOOST_PATH,
                mapOf("X-Tetramesh-Peer-Token" to token),
            ) ?: return Result(false, "PC boost failed: no response from desktop helper")
            if (resp.first == 403) {
                WorkerRuntime.laptopControlToken = null
                token = fetchControlToken()
                    ?: return Result(false, "PC boost rejected: could not refresh control token")
                resp = rawExchange(
                    "POST",
                    BOOST_PATH,
                    mapOf("X-Tetramesh-Peer-Token" to token),
                ) ?: return Result(false, "PC boost failed: no response from desktop helper")
            }
            if (resp.first != 200) {
                return Result(false, "PC boost rejected (HTTP ${resp.first})")
            }
            val obj = JSONObject(resp.second)
            val status = obj.optString("status", "error")
            val summary = obj.optString("summary", status)
            val before = obj.optDouble("before_ms").takeIf { !it.isNaN() }
            val after = obj.optDouble("after_ms").takeIf { !it.isNaN() }
            val speedup = obj.optDouble("speedup").takeIf { !it.isNaN() }
            val version = obj.optString("kernel_version", "").takeIf { it.isNotBlank() }
            if (status == "warmed" || status == "boosted" || status == "partial") {
                Result(true, "PC boosted over USB · $summary", before, after, speedup, version)
            } else {
                Result(false, summary)
            }
        } catch (t: Throwable) {
            Result(false, "PC boost failed: ${t.message ?: t.javaClass.simpleName}")
        }
    }
}
