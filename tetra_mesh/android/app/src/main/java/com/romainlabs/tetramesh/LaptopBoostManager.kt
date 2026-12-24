package com.romainlabs.tetramesh

import android.content.Context
import android.os.SystemClock
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.net.InetSocketAddress
import java.net.Socket

/**
 * Phone-initiated boost of the connected laptop. The desktop launcher exposes
 * a loopback-only `/api/peer_boost` endpoint through the ADB reverse tunnel;
 * it requires the scoped control token fetched from `/api/pairing_public` and
 * only performs the fixed, allowlisted TetraKernel warmup + deterministic
 * benchmark (never arbitrary commands).
 */
object LaptopBoostManager {
    private const val HOST = "127.0.0.1"
    private const val PORT = 15557
    private const val PUBLIC_PATH = "/api/pairing_public"
    private const val BOOST_PATH = "/api/peer_boost"
    private const val PREFS = "tetramesh_pc_boost"
    private const val KEY_AUTO = "auto_enabled"
    private const val AUTO_COOLDOWN_MS = 60_000L

    @Volatile private var lastAutoAttemptMs = 0L

    private fun prefs(ctx: Context) = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /** Auto-Boost PC preference (on by default, one-tap toggle in Simple Mode). */
    fun isAutoEnabled(ctx: Context): Boolean = prefs(ctx).getBoolean(KEY_AUTO, true)

    fun setAutoEnabled(ctx: Context, enabled: Boolean) {
        prefs(ctx).edit().putBoolean(KEY_AUTO, enabled).apply()
    }

    /**
     * Auto-Boost PC tick: only runs when a USB desktop tunnel/control token is
     * present, and is rate-limited so foregrounding does not spam the desktop.
     * Returns null when disabled, not connected, or still in cooldown.
     */
    fun autoTick(ctx: Context): Result? {
        if (!isAutoEnabled(ctx)) return null
        if (!WorkerRuntime.usbConnected && WorkerRuntime.laptopControlToken.isNullOrBlank()) {
            return Result(false, "Plug in USB to auto-boost PC")
        }
        val now = SystemClock.elapsedRealtime()
        if (lastAutoAttemptMs != 0L && now - lastAutoAttemptMs < AUTO_COOLDOWN_MS) {
            return null
        }
        lastAutoAttemptMs = now
        return boostLaptop()
    }

    data class Result(
        val ok: Boolean,
        val summary: String,
        val beforeMs: Double? = null,
        val afterMs: Double? = null,
        val speedup: Double? = null,
        val kernelVersion: String? = null,
    )

    private fun rawExchange(method: String, path: String, headers: Map<String, String> = emptyMap()): Pair<Int, String>? {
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
        lastAutoAttemptMs = SystemClock.elapsedRealtime()
        return try {
            var token = fetchControlToken()
                ?: return Result(false, "Laptop not reachable over USB — connect USB and accept pairing first")
            var resp = rawExchange(
                "POST",
                BOOST_PATH,
                mapOf("X-Tetramesh-Peer-Token" to token),
            ) ?: return Result(false, "Laptop boost failed: no response from desktop launcher")
            if (resp.first == 403) {
                // Desktop launcher restarted: refresh the scoped control token once.
                WorkerRuntime.laptopControlToken = null
                token = fetchControlToken()
                    ?: return Result(false, "Laptop boost rejected: could not refresh control token")
                resp = rawExchange(
                    "POST",
                    BOOST_PATH,
                    mapOf("X-Tetramesh-Peer-Token" to token),
                ) ?: return Result(false, "Laptop boost failed: no response from desktop launcher")
            }
            if (resp.first != 200) {
                return Result(false, "Laptop boost rejected (HTTP ${resp.first})")
            }
            val obj = JSONObject(resp.second)
            val status = obj.optString("status", "error")
            val summary = obj.optString("summary", status)
            val before = obj.optDouble("before_ms").takeIf { !it.isNaN() }
            val after = obj.optDouble("after_ms").takeIf { !it.isNaN() }
            val speedup = obj.optDouble("speedup").takeIf { !it.isNaN() }
            val version = obj.optString("kernel_version", "").takeIf { it.isNotBlank() }
            if (status == "boosted" || status == "partial") {
                Result(true, "Laptop boosted · $summary", before, after, speedup, version)
            } else {
                Result(false, summary)
            }
        } catch (t: Throwable) {
            Result(false, "Laptop boost failed: ${t.message ?: t.javaClass.simpleName}")
        }
    }
}
