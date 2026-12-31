package com.romainlabs.tetramesh

import android.app.ActivityManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.wifi.WifiManager
import android.os.SystemClock
import android.util.Log
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.URL
import java.util.concurrent.Executors
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Two-way Wi-Fi boost.
 *
 * The phone is already a TMP worker for the PC coordinator. For symmetric
 * resource sharing the phone also discovers the PC helper on the local network,
 * exchanges pairing keys (mutual pinning), and submits a small allowlisted
 * warmup job to the PC worker over mutual TLS.
 */
object PeerBoostManager {
    private const val TAG = "TetraMeshPeer"
    private const val PREFS = "tetramesh_peer_boost"
    private const val KEY_WIFI = "wifi_boost_enabled"
    private const val KEY_USB = "usb_boost_enabled"
    private const val KEY_LAST_HOST = "last_pc_host"
    private const val KEY_LAST_HTTP_PORT = "last_pc_http_port"
    private const val KEY_PC_ID = "pc_device_id"
    private const val KEY_PC_NAME = "pc_device_name"
    private const val KEY_PC_ADDRESS = "pc_worker_address"
    private const val KEY_PC_KEY = "pc_pairing_key"
    private const val KEY_MANUAL_HOST = "manual_pc_host"
    private const val KEY_KNOWN_HOSTS = "known_pc_hosts"
    private const val KEY_PHONE_TO_PC_JOBS = "phone_to_pc_jobs_completed"
    private const val KEY_PC_TO_PHONE_JOBS = "pc_to_phone_jobs_completed"
    private const val KEY_PHONE_TO_PC_SUMMARY = "phone_to_pc_summary"
    private const val KEY_PC_TO_PHONE_SUMMARY = "pc_to_phone_summary"

    private const val DISCOVERY_PORT = 15560
    private const val DEFAULT_HTTP_PORT = 15557
    private const val AUTO_COOLDOWN_MS = 5_000L
    private const val PROBE_TIMEOUT_MS = 700
    private const val PAIR_PROBE_TIMEOUT_MS = 1400
    private const val DISCOVERY_WAIT_MS = 1200

    private val busy = AtomicBoolean(false)

    @Volatile private var lastAutoMs = 0L
    @Volatile private var lastWifiConnected = false

    data class PcEndpoint(
        val host: String,
        val httpPort: Int,
        val deviceId: String? = null,
        val deviceName: String? = null,
    )

    private fun prefs(ctx: Context) = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun isWifiEnabled(ctx: Context): Boolean = prefs(ctx).getBoolean(KEY_WIFI, true)

    fun setWifiEnabled(ctx: Context, enabled: Boolean) {
        prefs(ctx).edit().putBoolean(KEY_WIFI, enabled).apply()
        WorkerRuntime.wifiBoostEnabled = enabled
        if (!enabled) {
            WorkerRuntime.wifiStatus = "Wi-Fi boost off"
        } else {
            lastAutoMs = 0L
        }
    }

    fun isUsbEnabled(ctx: Context): Boolean = prefs(ctx).getBoolean(KEY_USB, true)

    fun setUsbEnabled(ctx: Context, enabled: Boolean) {
        prefs(ctx).edit().putBoolean(KEY_USB, enabled).apply()
        WorkerRuntime.usbBoostEnabled = enabled
        if (!enabled) {
            WorkerRuntime.usbStatus = "USB boost off"
        } else {
            lastAutoMs = 0L
        }
    }

    fun loadPrefs(ctx: Context) {
        val p = prefs(ctx)
        WorkerRuntime.wifiBoostEnabled = isWifiEnabled(ctx)
        WorkerRuntime.usbBoostEnabled = isUsbEnabled(ctx)
        WorkerRuntime.pcDeviceId = p.getString(KEY_PC_ID, null)
        WorkerRuntime.pcDeviceName = p.getString(KEY_PC_NAME, null)
        WorkerRuntime.pcAddress = p.getString(KEY_PC_ADDRESS, null)
        WorkerRuntime.phoneToPcJobsCompleted = p.getLong(KEY_PHONE_TO_PC_JOBS, 0L)
        WorkerRuntime.pcToPhoneJobsCompleted = p.getLong(KEY_PC_TO_PHONE_JOBS, 0L)
        if (WorkerRuntime.phoneToPcSummary.isNullOrBlank()) {
            val saved = p.getString(KEY_PHONE_TO_PC_SUMMARY, null)
            if (!saved.isNullOrBlank()) {
                WorkerRuntime.phoneToPcSummary = saved
                WorkerRuntime.phoneToPcOk = true
            } else if (WorkerRuntime.phoneToPcJobsCompleted > 0) {
                val n = WorkerRuntime.phoneToPcJobsCompleted
                WorkerRuntime.phoneToPcSummary =
                    "Phone sent $n shared ${if (n == 1L) "job" else "jobs"} to PC · checksum verified"
                WorkerRuntime.phoneToPcOk = true
            }
        }
        if (WorkerRuntime.pcToPhoneSummary.isNullOrBlank()) {
            val saved = p.getString(KEY_PC_TO_PHONE_SUMMARY, null)
            if (!saved.isNullOrBlank()) {
                WorkerRuntime.pcToPhoneSummary = saved
                WorkerRuntime.pcToPhoneOk = true
            } else if (WorkerRuntime.pcToPhoneJobsCompleted > 0) {
                val n = WorkerRuntime.pcToPhoneJobsCompleted
                WorkerRuntime.pcToPhoneSummary =
                    "PC sent $n shared ${if (n == 1L) "job" else "jobs"} to this phone · checksum verified"
                WorkerRuntime.pcToPhoneOk = true
            }
        }
    }

    /** Record one verified phone -> PC shared job and return the formatted summary. */
    fun recordPhoneToPcSuccess(ctx: Context, baseSummary: String): String {
        val p = prefs(ctx)
        val jobs = p.getLong(KEY_PHONE_TO_PC_JOBS, 0L) + 1L
        val summary = "Phone sent $jobs shared ${if (jobs == 1L) "job" else "jobs"} to PC · $baseSummary"
        p.edit()
            .putLong(KEY_PHONE_TO_PC_JOBS, jobs)
            .putString(KEY_PHONE_TO_PC_SUMMARY, summary)
            .apply()
        WorkerRuntime.phoneToPcJobsCompleted = jobs
        WorkerRuntime.phoneToPcOk = true
        WorkerRuntime.phoneToPcSummary = summary
        WorkerRuntime.phoneToPcAt = System.currentTimeMillis()
        return summary
    }

    /** Record newly observed PC -> phone jobs and return the updated summary. */
    fun recordPcToPhoneJobs(ctx: Context, delta: Long): String {
        val p = prefs(ctx)
        val total = p.getLong(KEY_PC_TO_PHONE_JOBS, 0L) + delta.coerceAtLeast(0L)
        val summary =
            "PC sent $total shared ${if (total == 1L) "job" else "jobs"} to this phone · checksum verified"
        p.edit()
            .putLong(KEY_PC_TO_PHONE_JOBS, total)
            .putString(KEY_PC_TO_PHONE_SUMMARY, summary)
            .apply()
        WorkerRuntime.pcToPhoneJobsCompleted = total
        return summary
    }

    fun getManualHost(ctx: Context): String = prefs(ctx).getString(KEY_MANUAL_HOST, "") ?: ""

    fun setManualHost(ctx: Context, value: String) {
        prefs(ctx).edit().putString(KEY_MANUAL_HOST, value.trim()).apply()
    }

    /** Remember PC helper addresses learned over USB pairing for later Wi-Fi use. */
    fun rememberHosts(ctx: Context, hosts: List<String>, httpPort: Int) {
        if (hosts.isEmpty()) return
        val p = prefs(ctx)
        val existing = (p.getStringSet(KEY_KNOWN_HOSTS, emptySet()) ?: emptySet()).toMutableSet()
        for (host in hosts) {
            val trimmed = host.trim()
            if (trimmed.isNotBlank()) existing.add("$trimmed:$httpPort")
        }
        // Keep the list bounded.
        val bounded = existing.toList().takeLast(12).toSet()
        p.edit().putStringSet(KEY_KNOWN_HOSTS, bounded).apply()
        // Newly learned PC addresses should be tried on the next auto tick.
        lastAutoMs = 0L
    }

    private fun splitHostPort(input: String, defaultPort: Int): Pair<String, Int> {
        val trimmed = input.trim().removePrefix("http://").removePrefix("https://").trimEnd('/')
        if (trimmed.isBlank()) return "" to defaultPort
        val colon = trimmed.lastIndexOf(':')
        if (colon > 0 && trimmed.indexOf(':') == colon) {
            val port = trimmed.substring(colon + 1).toIntOrNull()
            if (port != null) return trimmed.substring(0, colon) to port
        }
        return trimmed to defaultPort
    }

    fun isWifiConnected(ctx: Context): Boolean {
        return try {
            val cm = ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            if (cm != null) {
                // A VPN (e.g. Tailscale) can be the active default network while
                // Wi-Fi is still up underneath it; check every network transport.
                for (network in cm.allNetworks) {
                    val caps = cm.getNetworkCapabilities(network) ?: continue
                    if (caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) &&
                        caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
                    ) {
                        return true
                    }
                }
            }
            val wifi = ctx.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            if (wifi?.isWifiEnabled == true) {
                for (nif in java.util.Collections.list(java.net.NetworkInterface.getNetworkInterfaces())) {
                    if (!nif.isUp || nif.isLoopback) continue
                    val name = nif.name.lowercase()
                    if (!name.startsWith("wlan")) continue
                    for (addr in java.util.Collections.list(nif.inetAddresses)) {
                        if (addr is java.net.Inet4Address && addr.isSiteLocalAddress) return true
                    }
                }
            }
            false
        } catch (_: Throwable) {
            false
        }
    }

    fun refreshLocalResources(ctx: Context) {
        try {
            WorkerRuntime.localCores = Runtime.getRuntime().availableProcessors()
            val am = ctx.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
            val info = ActivityManager.MemoryInfo()
            am?.getMemoryInfo(info)
            WorkerRuntime.localMemTotal = info.totalMem
            WorkerRuntime.localMemAvail = info.availMem
        } catch (_: Throwable) {
        }
    }

    /** One automatic tick: only boosts when Wi-Fi boost is on and Wi-Fi is connected. */
    fun autoTick(ctx: Context): Result? {
        refreshLocalResources(ctx)
        if (!isWifiEnabled(ctx)) {
            WorkerRuntime.wifiStatus = "Wi-Fi boost off"
            lastWifiConnected = false
            return null
        }
        val connected = isWifiConnected(ctx)
        if (!connected) {
            WorkerRuntime.wifiStatus = "Connect to Wi-Fi to boost"
            lastWifiConnected = false
            return null
        }
        val reconnected = !lastWifiConnected
        lastWifiConnected = true
        val now = SystemClock.elapsedRealtime()
        if (reconnected) lastAutoMs = 0L
        if (lastAutoMs != 0L && now - lastAutoMs < AUTO_COOLDOWN_MS) return null
        if (!busy.compareAndSet(false, true)) return null
        lastAutoMs = now
        return try {
            boostOverWifi(ctx)
        } finally {
            busy.set(false)
        }
    }

    /** Manual / foreground trigger (ignores cooldown but not the enabled switch). */
    fun boostNow(ctx: Context): Result {
        refreshLocalResources(ctx)
        if (!isWifiEnabled(ctx)) {
            WorkerRuntime.wifiStatus = "Wi-Fi boost off"
            return Result(false, "Wi-Fi boost is off")
        }
        if (!isWifiConnected(ctx)) {
            WorkerRuntime.wifiStatus = "Connect to Wi-Fi to boost"
            return Result(false, "Not connected to Wi-Fi")
        }
        if (!busy.compareAndSet(false, true)) {
            return Result(false, "Boost already running")
        }
        lastAutoMs = SystemClock.elapsedRealtime()
        lastWifiConnected = true
        return try {
            boostOverWifi(ctx)
        } finally {
            busy.set(false)
        }
    }

    /**
     * Pair by scanning the QR code shown on TetraMesh Desktop (no USB cable).
     *
     * The desktop QR carries its worker address (LAN/VPN IP:15558) and pinned
     * certificate. We pin it locally, post this phone's pairing key to the
     * desktop helper's LAN pairing endpoint so the PC pins us back and connects
     * to our worker, then run the normal two-way Wi-Fi boost.
     */
    fun pairFromDesktopQr(ctx: Context, qr: String): Result {
        refreshLocalResources(ctx)
        val trimmed = qr.trim()
        if (trimmed.isEmpty()) return Result(false, "QR code is empty")
        val payload = try {
            JSONObject(trimmed)
        } catch (_: Throwable) {
            return Result(false, "Desktop QR is not a valid TetraMesh pairing code")
        }
        val workerAddress = payload.optString("address", "").trim()
        if (workerAddress.isBlank()) {
            return Result(false, "Desktop QR is missing its worker address")
        }
        val (host, _workerPort) = splitHostPort(workerAddress, DEFAULT_HTTP_PORT)
        if (host.isBlank()) {
            return Result(false, "Desktop QR has an invalid worker address")
        }
        val httpPort = DEFAULT_HTTP_PORT
        val pcId = payload.optString("device_id", "")
        val pcName = payload.optString("device_name", "PC")
        if (pcId.isBlank()) {
            return Result(false, "Desktop QR is missing its device id")
        }
        if (!busy.compareAndSet(false, true)) {
            return Result(false, "Boost already running")
        }
        lastAutoMs = SystemClock.elapsedRealtime()
        lastWifiConnected = true
        return try {
            WorkerRuntime.wifiStatus = "Pairing with $pcName from QR…"
            // Pin the desktop certificate (native trust store persists it).
            when (val pinned = TetraMeshBridge.pairWithQr(trimmed)) {
                is Promise.Rejected -> return Result(false, "Could not trust PC: ${pinned.error.message}").also {
                    WorkerRuntime.wifiStatus = it.summary
                }
                is Promise.Resolved -> Unit
            }
            WorkerRuntime.connectedPeerId = pcId
            WorkerRuntime.connectedPeerName = pcName
            WorkerRuntime.connectedPeerTransport = "QR / Wi-Fi"
            WorkerRuntime.pcDeviceId = pcId
            WorkerRuntime.pcDeviceName = pcName
            WorkerRuntime.pcAddress = workerAddress

            prefs(ctx).edit()
                .putString(KEY_LAST_HOST, host)
                .putInt(KEY_LAST_HTTP_PORT, httpPort)
                .putString(KEY_PC_ID, pcId)
                .putString(KEY_PC_NAME, pcName)
                .putString(KEY_PC_ADDRESS, workerAddress)
                .apply()
            rememberHosts(ctx, listOf(host), httpPort)

            // Send this phone's pairing key to the PC helper so both sides trust
            // each other (PC coordinator + PC worker). The helper now replies
            // immediately and connects back asynchronously.
            if (WorkerRuntime.pairingKey.isNullOrBlank()) {
                PairingManager.refreshPairingPayload()
            }
            val phoneKey = WorkerRuntime.pairingKey
            if (phoneKey.isNullOrBlank()) {
                val msg = "Phone pairing key is not ready yet — try again"
                WorkerRuntime.wifiStatus = msg
                return Result(false, msg)
            }
            val pairResp = httpText(
                "http://$host:$httpPort/api/pair_phone",
                "POST",
                JSONObject().put("key", phoneKey).toString(),
                10_000,
            )
            if (pairResp == null) {
                val msg = "PC did not accept pairing — press Open Pairing on desktop and scan again"
                WorkerRuntime.wifiStatus = msg
                return Result(false, msg)
            }
            Log.i(TAG, "QR pairing response: $pairResp")
            boostOverWifi(ctx)
        } catch (t: Throwable) {
            val reason = "QR pairing failed: ${t.message ?: t.javaClass.simpleName}"
            WorkerRuntime.wifiStatus = reason
            Log.w(TAG, reason)
            Result(false, reason)
        } finally {
            busy.set(false)
        }
    }

    private fun boostOverWifi(ctx: Context): Result {
        val p = prefs(ctx)
        val cachedHost = p.getString(KEY_LAST_HOST, null)
        val cachedPort = p.getInt(KEY_LAST_HTTP_PORT, DEFAULT_HTTP_PORT)
        val cachedPcId = p.getString(KEY_PC_ID, null)
        val cachedPcName = p.getString(KEY_PC_NAME, null) ?: "PC"
        val cachedWorkerAddress = p.getString(KEY_PC_ADDRESS, null)

        // Fast path: already paired and the last working host answers health.
        // This avoids re-running discovery/pairing every auto-boost tick and
        // prevents stale known-host probes from showing "Finding PC…" for
        // several seconds when the app opens.
        if (!cachedHost.isNullOrBlank() && !cachedPcId.isNullOrBlank() && !cachedWorkerAddress.isNullOrBlank()) {
            if (pingHelper(cachedHost, cachedPort, PROBE_TIMEOUT_MS)) {
                val direct = tryDirectBoost(
                    ctx,
                    cachedHost,
                    cachedPort,
                    cachedPcId,
                    cachedPcName,
                    cachedWorkerAddress,
                )
                if (direct != null) return direct
            }
        }

        val hadConnection = WorkerRuntime.phoneToPcOk == true && !WorkerRuntime.pcAddress.isNullOrBlank()
        if (!hadConnection) WorkerRuntime.wifiStatus = "Finding PC on Wi-Fi…"
        val candidates = discoverPc(ctx)
        if (candidates.isEmpty()) {
            val msg = "PC helper not found — open TetraMesh on your PC"
            WorkerRuntime.wifiStatus = msg
            return Result(false, msg)
        }
        val found = fetchPairingPublic(candidates)
        if (found == null) {
            val msg = "PC helper did not answer pairing request"
            WorkerRuntime.wifiStatus = msg
            return Result(false, msg)
        }
        val active = found.first
        val bodyText = found.second
        if (!hadConnection) WorkerRuntime.wifiStatus = "Pairing with ${active.deviceName ?: active.host}…"
        return try {
            val pub = JSONObject(bodyText)
            val pcKey = pub.optString("key", "")
            val pcId = pub.optString("device_id", active.deviceId ?: "")
            val pcName = pub.optString("device_name", active.deviceName ?: "PC")
            val workerAddress = pub.optString("worker_address", "")
            if (pcKey.isBlank() || pcId.isBlank() || workerAddress.isBlank()) {
                return Result(false, "PC helper returned incomplete pairing data").also {
                    WorkerRuntime.wifiStatus = it.summary
                }
            }

            // Pin the PC certificate locally (native trust store persists it).
            when (val pinned = TetraMeshBridge.pairWithQr(pcKey)) {
                is Promise.Rejected -> return Result(false, "Could not trust PC: ${pinned.error.message}").also {
                    WorkerRuntime.wifiStatus = it.summary
                }
                is Promise.Resolved -> Unit
            }
            WorkerRuntime.connectedPeerId = pcId
            WorkerRuntime.connectedPeerName = pcName
            WorkerRuntime.connectedPeerTransport = "Wi-Fi"
            WorkerRuntime.pcDeviceId = pcId
            WorkerRuntime.pcDeviceName = pcName
            WorkerRuntime.pcAddress = workerAddress

            // Send this phone's pairing key to the PC helper so both sides trust
            // each other (PC coordinator + PC worker).
            if (WorkerRuntime.pairingKey.isNullOrBlank()) {
                PairingManager.refreshPairingPayload()
            }
            val phoneKey = WorkerRuntime.pairingKey
            if (!phoneKey.isNullOrBlank()) {
                val pairResp = httpText(
                    "http://${active.host}:${active.httpPort}/api/pair_phone",
                    "POST",
                    JSONObject().put("key", phoneKey).toString(),
                    8000,
                )
                if (pairResp != null) {
                    Log.i(TAG, "PC pairing response: $pairResp")
                }
            }

            // Remember every reachable PC address advertised by the helper
            // (LAN + Tailscale) so future auto-boosts reconnect fast.
            val advertised = mutableListOf(active.host)
            pub.optJSONArray("peer_ips")?.let { arr ->
                for (i in 0 until arr.length()) {
                    arr.optString(i, "").takeIf { it.isNotBlank() }?.let { advertised.add(it) }
                }
            }
            rememberHosts(ctx, advertised, active.httpPort)
            prefs(ctx).edit()
                .putString(KEY_LAST_HOST, active.host)
                .putInt(KEY_LAST_HTTP_PORT, active.httpPort)
                .putString(KEY_PC_ID, pcId)
                .putString(KEY_PC_NAME, pcName)
                .putString(KEY_PC_ADDRESS, workerAddress)
                .putString(KEY_PC_KEY, pcKey)
                .apply()

            if (!hadConnection) WorkerRuntime.wifiStatus = "Boosting PC over Wi-Fi…"
            val raw = TetraMeshBridge.peerBoost(workerAddress, pcId)
            val obj = JSONObject(raw)
            if (obj.optString("status") != "completed") {
                val reason = obj.optString("reason", obj.optString("summary", "PC boost failed"))
                WorkerRuntime.phoneToPcOk = false
                WorkerRuntime.phoneToPcSummary = reason
                WorkerRuntime.wifiStatus = reason
                return Result(false, reason)
            }
            handleBoostSuccess(ctx, active.host, active.httpPort, pcId, pcName, workerAddress, obj, pcKey)
        } catch (t: Throwable) {
            val reason = "Wi-Fi boost failed: ${t.message ?: t.javaClass.simpleName}"
            WorkerRuntime.phoneToPcOk = false
            WorkerRuntime.phoneToPcSummary = reason
            WorkerRuntime.wifiStatus = reason
            Log.w(TAG, reason)
            Result(false, reason)
        }
    }

    private fun tryDirectBoost(
        ctx: Context,
        host: String,
        httpPort: Int,
        pcId: String,
        pcName: String,
        workerAddress: String,
    ): Result? {
        return try {
            val raw = TetraMeshBridge.peerBoost(workerAddress, pcId)
            val obj = JSONObject(raw)
            if (obj.optString("status") != "completed") {
                Log.d(TAG, "Direct Wi-Fi boost not completed: ${obj.optString("reason", obj.optString("summary", raw))}")
                null
            } else {
                handleBoostSuccess(ctx, host, httpPort, pcId, pcName, workerAddress, obj)
            }
        } catch (t: Throwable) {
            Log.d(TAG, "Direct Wi-Fi boost failed: ${t.message ?: t.javaClass.simpleName}")
            null
        }
    }

    private fun handleBoostSuccess(
        ctx: Context,
        host: String,
        httpPort: Int,
        pcId: String,
        pcName: String,
        workerAddress: String,
        obj: JSONObject,
        pcKey: String? = null,
    ): Result {
        val baseSummary = obj.optString("summary", "PC boosted")
        WorkerRuntime.connectedPeerId = pcId
        WorkerRuntime.connectedPeerName = pcName
        WorkerRuntime.connectedPeerTransport = "Wi-Fi"
        WorkerRuntime.pcDeviceId = pcId
        WorkerRuntime.pcDeviceName = pcName
        WorkerRuntime.pcAddress = workerAddress
        WorkerRuntime.pcCores = obj.optInt("peer_cpu_cores", WorkerRuntime.pcCores)
        WorkerRuntime.pcMemoryTotal = obj.optLong("peer_memory_total_bytes", WorkerRuntime.pcMemoryTotal)
        WorkerRuntime.pcMemoryAvailable = obj.optLong("peer_memory_available_bytes", WorkerRuntime.pcMemoryAvailable)
        WorkerRuntime.pcPlatform = obj.optString("peer_platform", WorkerRuntime.pcPlatform ?: "linux")
        val summary = recordPhoneToPcSuccess(ctx, baseSummary)
        WorkerRuntime.wifiStatus = "Connected to $pcName · $summary"
        val editor = prefs(ctx).edit()
            .putString(KEY_LAST_HOST, host)
            .putInt(KEY_LAST_HTTP_PORT, httpPort)
            .putString(KEY_PC_ID, pcId)
            .putString(KEY_PC_NAME, pcName)
            .putString(KEY_PC_ADDRESS, workerAddress)
        if (!pcKey.isNullOrBlank()) editor.putString(KEY_PC_KEY, pcKey)
        editor.apply()
        rememberHosts(ctx, listOf(host), httpPort)
        Log.i(TAG, "Wi-Fi peer boost OK: $summary")
        return Result(
            true,
            summary,
            obj.optLong("execution_time_ms", 0L),
            obj.optDouble("wall_ms", 0.0),
            obj.optBoolean("verified", false),
        )
    }

    private fun discoverPc(ctx: Context): List<PcEndpoint> {
        val p = prefs(ctx)
        val out = mutableListOf<PcEndpoint>()
        fun add(ep: PcEndpoint) {
            if (ep.host.isNotBlank() && out.none { it.host == ep.host && it.httpPort == ep.httpPort }) {
                out.add(ep)
            }
        }
        // Optional manual PC address (useful across Tailscale or routed VLANs).
        val manual = getManualHost(ctx)
        if (manual.isNotBlank()) {
            val (host, port) = splitHostPort(manual, DEFAULT_HTTP_PORT)
            if (host.isNotBlank() && pingHelper(host, port, PROBE_TIMEOUT_MS)) {
                add(PcEndpoint(host, port))
                return out
            }
        }
        // Probe last/known hosts concurrently with a short timeout so stale
        // addresses never block for several seconds each.
        val probes = mutableListOf<Pair<String, Int>>()
        val lastHost = p.getString(KEY_LAST_HOST, null)
        val lastPort = p.getInt(KEY_LAST_HTTP_PORT, DEFAULT_HTTP_PORT)
        if (!lastHost.isNullOrBlank()) probes.add(lastHost to lastPort)
        for (entry in p.getStringSet(KEY_KNOWN_HOSTS, emptySet()).orEmpty()) {
            val (host, port) = splitHostPort(entry, DEFAULT_HTTP_PORT)
            if (host.isNotBlank()) probes.add(host to port)
        }
        val healthy = probeHealthy(probes.distinctBy { it.first to it.second })
        if (healthy != null) {
            add(healthy)
            return out
        }
        // UDP broadcast discovery on the local network; the reply includes all
        // global IPv4 addresses (LAN + Tailscale) so a blocked LAN path can
        // fall back to a routed/VPN address automatically.
        for (ep in udpDiscover(ctx)) add(ep)
        if (!lastHost.isNullOrBlank()) add(PcEndpoint(lastHost, lastPort))
        return out
    }

    private fun probeHealthy(probes: List<Pair<String, Int>>): PcEndpoint? {
        if (probes.isEmpty()) return null
        if (probes.size == 1) {
            val (host, port) = probes[0]
            return if (pingHelper(host, port, PROBE_TIMEOUT_MS)) PcEndpoint(host, port) else null
        }
        val executor = Executors.newFixedThreadPool(minOf(probes.size, 4)) { r ->
            Thread(r, "tetramesh-probe").apply { isDaemon = true }
        }
        val results = LinkedBlockingQueue<PcEndpoint>()
        return try {
            for ((host, port) in probes) {
                executor.execute {
                    if (pingHelper(host, port, PROBE_TIMEOUT_MS)) {
                        results.offer(PcEndpoint(host, port))
                    }
                }
            }
            results.poll(PROBE_TIMEOUT_MS.toLong() + 150L, TimeUnit.MILLISECONDS)
        } catch (_: Throwable) {
            null
        } finally {
            executor.shutdownNow()
        }
    }

    private fun fetchPairingPublic(candidates: List<PcEndpoint>): Pair<PcEndpoint, String>? {
        if (candidates.isEmpty()) return null
        if (candidates.size == 1) {
            val ep = candidates[0]
            val body = httpText(
                "http://${ep.host}:${ep.httpPort}/api/pairing_public",
                "GET",
                null,
                PAIR_PROBE_TIMEOUT_MS,
            )
            return if (body != null) ep to body else null
        }
        val executor = Executors.newFixedThreadPool(minOf(candidates.size, 4)) { r ->
            Thread(r, "tetramesh-pair").apply { isDaemon = true }
        }
        val results = LinkedBlockingQueue<Pair<PcEndpoint, String>>()
        return try {
            for (ep in candidates) {
                executor.execute {
                    val body = httpText(
                        "http://${ep.host}:${ep.httpPort}/api/pairing_public",
                        "GET",
                        null,
                        PAIR_PROBE_TIMEOUT_MS,
                    )
                    if (body != null) results.offer(ep to body)
                }
            }
            results.poll(PAIR_PROBE_TIMEOUT_MS.toLong() + 150L, TimeUnit.MILLISECONDS)
        } catch (_: Throwable) {
            null
        } finally {
            executor.shutdownNow()
        }
    }

    private fun pingHelper(host: String, port: Int, timeoutMs: Int = PROBE_TIMEOUT_MS): Boolean {
        return try {
            val body = httpText("http://$host:$port/api/health", "GET", null, timeoutMs)
            body != null && body.contains("\"ok\":true")
        } catch (_: Throwable) {
            false
        }
    }

    private fun udpDiscover(ctx: Context): List<PcEndpoint> {
        val found = mutableListOf<PcEndpoint>()
        var socket: DatagramSocket? = null
        var multicastLock: WifiManager.MulticastLock? = null
        try {
            try {
                val wifi = ctx.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
                multicastLock = wifi?.createMulticastLock("tetramesh-discovery")?.apply {
                    setReferenceCounted(false)
                    acquire()
                }
            } catch (_: Throwable) {
            }
            socket = DatagramSocket(null).apply {
                reuseAddress = true
                broadcast = true
                soTimeout = 700
                bind(InetSocketAddress(0))
            }
            val payload = "TETRAMESH_DISCOVER_V1".toByteArray(Charsets.UTF_8)
            val targets = mutableSetOf("255.255.255.255")
            WorkerRuntime.localIp?.let { ip ->
                val parts = ip.split(".")
                if (parts.size == 4) targets.add("${parts[0]}.${parts[1]}.${parts[2]}.255")
            }
            for (target in targets) {
                try {
                    val addr = InetAddress.getByName(target)
                    socket.send(DatagramPacket(payload, payload.size, addr, DISCOVERY_PORT))
                } catch (_: Throwable) {
                }
            }
            val deadline = SystemClock.elapsedRealtime() + DISCOVERY_WAIT_MS
            val buf = ByteArray(4096)
            while (SystemClock.elapsedRealtime() < deadline) {
                val remaining = (deadline - SystemClock.elapsedRealtime()).coerceAtLeast(1L)
                try {
                    socket.soTimeout = remaining.coerceAtMost(700L).toInt()
                    val packet = DatagramPacket(buf, buf.size)
                    socket.receive(packet)
                    val text = String(packet.data, 0, packet.length, Charsets.UTF_8)
                    val obj = JSONObject(text)
                    if (obj.optString("service") != "tetramesh") continue
                    val port = obj.optInt("http_port", DEFAULT_HTTP_PORT)
                    val deviceId = obj.optString("device_id", "").ifBlank { null }
                    val deviceName = obj.optString("device_name", "").ifBlank { null }
                    val hosts = linkedSetOf<String>()
                    packet.address?.hostAddress?.takeIf { it.isNotBlank() }?.let { hosts.add(it) }
                    obj.optJSONArray("ips")?.let { arr ->
                        for (i in 0 until arr.length()) {
                            arr.optString(i, "").takeIf { it.isNotBlank() }?.let { hosts.add(it) }
                        }
                    }
                    obj.optString("lan_ip", "").takeIf { it.isNotBlank() }?.let { hosts.add(it) }
                    for (host in hosts) {
                        found.add(PcEndpoint(host, port, deviceId, deviceName))
                    }
                    // One valid reply already carries all advertised addresses.
                    if (found.isNotEmpty()) break
                } catch (_: java.net.SocketTimeoutException) {
                    continue
                } catch (_: Throwable) {
                    continue
                }
            }
        } catch (t: Throwable) {
            Log.d(TAG, "UDP discovery failed: ${t.message}")
        } finally {
            try {
                socket?.close()
            } catch (_: Throwable) {
            }
            try {
                multicastLock?.release()
            } catch (_: Throwable) {
            }
        }
        return found
    }

    private fun httpText(url: String, method: String, body: String?, timeoutMs: Int = 3000): String? {
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(url).openConnection() as HttpURLConnection).apply {
                requestMethod = method
                connectTimeout = timeoutMs
                readTimeout = timeoutMs
                useCaches = false
                setRequestProperty("Accept", "application/json")
                if (body != null) {
                    doOutput = true
                    setRequestProperty("Content-Type", "application/json; charset=utf-8")
                    outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
                }
            }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.use { input ->
                BufferedReader(InputStreamReader(input, Charsets.UTF_8)).readText()
            } ?: ""
            if (code in 200..299) text else null
        } catch (t: Throwable) {
            Log.d(TAG, "HTTP $method $url failed: ${t.message}")
            null
        } finally {
            try {
                conn?.disconnect()
            } catch (_: Throwable) {
            }
        }
    }

    data class Result(
        val ok: Boolean,
        val summary: String,
        val executionTimeMs: Long = 0,
        val wallMs: Double = 0.0,
        val verified: Boolean = false,
    )
}
