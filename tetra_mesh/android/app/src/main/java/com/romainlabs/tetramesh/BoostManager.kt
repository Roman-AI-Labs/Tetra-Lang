package com.romainlabs.tetramesh

import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.BatteryManager
import android.os.Build
import io.tetrakernel.NativeBridge

/**
 * Integrates TetraKernel into TetraMesh: automatic warmup/boost of the worker
 * process plus a unified boost target selector (all launchable applications,
 * accessible running processes, and allowlisted workload profiles). Cross-
 * process injection is intentionally not attempted without root or an explicit
 * Shizuku capability grant; the UI reports exactly what is active.
 */
object BoostManager {
    data class AppEntry(val packageName: String, val label: String)

    data class ProfileEntry(
        val id: String,
        val label: String,
        val description: String,
    )

    data class ProcessEntry(val processName: String, val pid: Int)

    data class BoostState(
        val enabled: Boolean,
        val autoMode: Boolean,
        val kernelVersion: String,
        val kernelReady: Boolean,
        val killSwitch: Boolean,
        val lastBoostNs: Long,
        val lastSummary: String,
        val selectedPackages: Set<String>,
        val selectedProfiles: Set<String>,
        val boostedTarget: String?,
        val benchmarkBeforeMs: Double?,
        val benchmarkAfterMs: Double?,
        val benchmarkSpeedup: Double?,
        val benchmarkSummary: String,
        val autoBatteryFloorPct: Int,
        val autoMemoryCeilingPct: Int,
        val pausedReason: String?,
    )

    private const val PREFS = "tetramesh_boost"
    private const val KEY_ENABLED = "enabled"
    private const val KEY_AUTO = "auto_mode"
    private const val KEY_SELECTED = "selected_packages"
    private const val KEY_PROFILES = "selected_profiles"
    private const val KEY_BATTERY_FLOOR = "auto_battery_floor"
    private const val KEY_MEMORY_CEILING = "auto_memory_ceiling"
    const val DEFAULT_BATTERY_FLOOR_PCT = 15
    const val DEFAULT_MEMORY_CEILING_PCT = 85

    private val PROFILES = listOf(
        ProfileEntry(
            "worker",
            "TetraMesh worker process",
            "Warm arena + ring for the native worker process",
        ),
        ProfileEntry(
            "ai",
            "AI / Ollama / LLM workload profile",
            "Hashing, matrices, tensor normalization allowlist",
        ),
        ProfileEntry(
            "dev",
            "Terminal / VSCode / build workload profile",
            "Hashing, compression, checksums allowlist",
        ),
        ProfileEntry(
            "browser",
            "Browser / media workload profile",
            "Compression, image resize, normalization allowlist",
        ),
    )

    @Volatile private var initialized = false
    @Volatile private var lastBoostNs = 0L
    @Volatile private var lastSummary = "Not yet boosted"
    @Volatile private var kernelReady = false
    @Volatile private var kernelVersion = "unknown"
    @Volatile private var boostedTarget: String? = null
    @Volatile private var ringCreated = false
    @Volatile private var benchmarkBeforeMs: Double? = null
    @Volatile private var benchmarkAfterMs: Double? = null
    @Volatile private var benchmarkSpeedup: Double? = null
    @Volatile private var benchmarkSummary = "Not run yet"
    @Volatile private var pausedReason: String? = null

    private fun prefs(ctx: Context) = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    private fun readSelected(ctx: Context): Set<String> =
        prefs(ctx).getStringSet(KEY_SELECTED, emptySet())?.toSet() ?: emptySet()

    private fun readSelectedProfiles(ctx: Context): Set<String> =
        prefs(ctx).getStringSet(KEY_PROFILES, setOf("worker"))?.toSet() ?: setOf("worker")

    private fun ensureKernel(): Pair<Boolean, String> {
        if (!initialized) {
            try {
                NativeBridge.tkInit()
                initialized = true
            } catch (e: Throwable) {
                kernelReady = false
                kernelVersion = "unavailable"
                return false to "unavailable"
            }
        }
        return try {
            kernelReady = true
            kernelVersion = NativeBridge.version
            true to kernelVersion
        } catch (e: Throwable) {
            kernelReady = false
            kernelVersion = "unavailable"
            false to "unavailable"
        }
    }

    fun state(ctx: Context): BoostState {
        val p = prefs(ctx)
        val (ready, version) = ensureKernel()
        var kill = false
        if (ready) {
            kill = try { NativeBridge.tkKillSwitch() } catch (_: Throwable) { false }
        }
        return BoostState(
            enabled = p.getBoolean(KEY_ENABLED, true),
            autoMode = p.getBoolean(KEY_AUTO, true),
            kernelVersion = version,
            kernelReady = ready,
            killSwitch = kill,
            lastBoostNs = lastBoostNs,
            lastSummary = lastSummary,
            selectedPackages = readSelected(ctx),
            selectedProfiles = readSelectedProfiles(ctx),
            boostedTarget = boostedTarget,
            benchmarkBeforeMs = benchmarkBeforeMs,
            benchmarkAfterMs = benchmarkAfterMs,
            benchmarkSpeedup = benchmarkSpeedup,
            benchmarkSummary = benchmarkSummary,
            autoBatteryFloorPct = p.getInt(KEY_BATTERY_FLOOR, DEFAULT_BATTERY_FLOOR_PCT),
            autoMemoryCeilingPct = p.getInt(KEY_MEMORY_CEILING, DEFAULT_MEMORY_CEILING_PCT),
            pausedReason = pausedReason,
        )
    }

    fun setEnabled(ctx: Context, enabled: Boolean) {
        prefs(ctx).edit().putBoolean(KEY_ENABLED, enabled).apply()
    }

    fun setAutoMode(ctx: Context, auto: Boolean) {
        prefs(ctx).edit().putBoolean(KEY_AUTO, auto).apply()
    }

    /** One-tap Simple Mode switch: controls both enable + Autopilot. */
    fun setAutoBoost(ctx: Context, enabled: Boolean): BoostState {
        prefs(ctx).edit()
            .putBoolean(KEY_ENABLED, enabled)
            .putBoolean(KEY_AUTO, enabled)
            .apply()
        if (!enabled) {
            pausedReason = null
            lastSummary = "Auto-Boost off"
            return state(ctx)
        }
        return applyBoost(ctx)
    }

    /** Auto-Boost pause floors (native job guards still enforce their own limits). */
    fun setAutoFloors(ctx: Context, batteryFloorPct: Int, memoryCeilingPct: Int) {
        val battery = batteryFloorPct.coerceIn(5, 50)
        val memory = memoryCeilingPct.coerceIn(50, 95)
        prefs(ctx).edit()
            .putInt(KEY_BATTERY_FLOOR, battery)
            .putInt(KEY_MEMORY_CEILING, memory)
            .apply()
    }

    private fun readBatteryPct(ctx: Context): Int {
        return try {
            val bm = ctx.getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
            val pct = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: -1
            pct.coerceIn(-1, 100)
        } catch (_: Throwable) {
            -1
        }
    }

    private fun isCharging(ctx: Context): Boolean {
        return try {
            val bm = ctx.getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
            val status = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_STATUS) ?: -1
            status == BatteryManager.BATTERY_STATUS_CHARGING ||
                status == BatteryManager.BATTERY_STATUS_FULL
        } catch (_: Throwable) {
            false
        }
    }

    private fun memoryUsedRatio(ctx: Context): Float {
        return try {
            val am = ctx.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
            val info = ActivityManager.MemoryInfo()
            am?.getMemoryInfo(info)
            if (info.totalMem <= 0L) 0f
            else ((info.totalMem - info.availMem).toFloat() / info.totalMem.toFloat()).coerceIn(0f, 1f)
        } catch (_: Throwable) {
            0f
        }
    }

    fun setSelectedPackages(ctx: Context, packages: Set<String>) {
        prefs(ctx).edit().putStringSet(KEY_SELECTED, packages).apply()
    }

    fun setSelectedProfiles(ctx: Context, profiles: Set<String>) {
        prefs(ctx).edit().putStringSet(KEY_PROFILES, profiles).apply()
    }

    fun availableProfiles(): List<ProfileEntry> = PROFILES

    /** Running processes visible to this app (Android exposes only accessible processes). */
    fun runningProcesses(ctx: Context): List<ProcessEntry> {
        val am = ctx.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
        val procs = try {
            am?.runningAppProcesses ?: emptyList()
        } catch (_: Throwable) {
            emptyList()
        }
        val entries = procs.map { ProcessEntry(it.processName, it.pid) }
        return entries.distinctBy { it.processName }.sortedBy { it.processName }
    }

    fun applyBoost(ctx: Context): BoostState {
        val current = state(ctx)
        if (!current.enabled) {
            pausedReason = null
            lastSummary = "Boost disabled"
            return state(ctx)
        }
        if (!current.kernelReady) {
            pausedReason = null
            lastSummary = "TetraKernel unavailable — pure Rust fallback"
            return state(ctx)
        }
        if (current.killSwitch) {
            pausedReason = null
            lastSummary = "TetraKernel kill-switch active"
            return state(ctx)
        }
        // Honest Auto-Boost floors: pause warmup when the phone is hot/low on
        // battery/memory. These are separate from the native job-guard floors.
        val battery = readBatteryPct(ctx)
        if (!isCharging(ctx) && battery >= 0 && battery < current.autoBatteryFloorPct) {
            pausedReason = "Auto-Boost paused: battery $battery% below floor ${current.autoBatteryFloorPct}%"
            lastSummary = pausedReason ?: "Auto-Boost paused"
            return state(ctx)
        }
        val memPct = (memoryUsedRatio(ctx) * 100f).toInt()
        if (memPct > current.autoMemoryCeilingPct) {
            pausedReason = "Auto-Boost paused: memory ${memPct}% above ceiling ${current.autoMemoryCeilingPct}%"
            lastSummary = pausedReason ?: "Auto-Boost paused"
            return state(ctx)
        }
        pausedReason = null
        try {
            NativeBridge.tkInit()
            val ns = NativeBridge.tkBenchmarkArena(512)
            if (!ringCreated) {
                val ring = NativeBridge.tkRingCreate("tetramesh_boost", 65536)
                if (ring != 0L) {
                    val data = byteArrayOf(1, 2, 3)
                    NativeBridge.tkRingPush(ring, data, data.size)
                    NativeBridge.tkRingPop(ring, data.size)
                    ringCreated = true
                }
            }
            lastBoostNs = ns
            val targetText = boostedTarget?.let { " · target=$it" } ?: ""
            val profiles = readSelectedProfiles(ctx).sorted().joinToString(",").ifEmpty { "worker" }
            val appCount = readSelected(ctx).size
            lastSummary = "TetraKernel warmup %.2f ms · ring=%s · profiles=%s · apps=%d%s".format(
                ns / 1_000_000.0,
                if (ringCreated) "on" else "off",
                profiles,
                appCount,
                targetText,
            )
        } catch (e: Throwable) {
            lastSummary = "Boost error: ${e.message}"
        }
        return state(ctx)
    }

    fun autoTick(ctx: Context): BoostState {
        val current = state(ctx)
        if (!current.enabled || !current.autoMode) return current
        return applyBoost(ctx)
    }

    private fun benchmarkArenaNs(ops: Int): Long {
        var best = Long.MAX_VALUE
        repeat(5) {
            val ns = NativeBridge.tkBenchmarkArena(ops)
            if (ns in 1 until best) best = ns
        }
        return if (best == Long.MAX_VALUE) 0L else best
    }

    /** Deterministic TetraKernel benchmark measured before and after boost warmup. */
    fun runBenchmark(ctx: Context): BoostState {
        val current = state(ctx)
        if (!current.kernelReady) {
            benchmarkSummary = "TetraKernel unavailable — cannot benchmark"
            return state(ctx)
        }
        if (current.killSwitch) {
            benchmarkSummary = "TetraKernel kill-switch active — benchmark skipped"
            return state(ctx)
        }
        return try {
            val ops = 8192
            // Warm the JNI call path itself before measuring "before".
            try { NativeBridge.tkBenchmarkArena(256) } catch (_: Throwable) {}
            val beforeNs = benchmarkArenaNs(ops)
            applyBoost(ctx)
            val afterNs = benchmarkArenaNs(ops)
            val beforeMs = beforeNs / 1_000_000.0
            val afterMs = afterNs / 1_000_000.0
            val speedup = if (afterNs > 0) beforeNs.toDouble() / afterNs.toDouble() else null
            benchmarkBeforeMs = beforeMs
            benchmarkAfterMs = afterMs
            benchmarkSpeedup = speedup
            val speedTxt = speedup?.let { "%.2fx".format(it) } ?: "—"
            val slowerNote = if (speedup != null && speedup < 1.0) {
                " · slower run — not a speedup"
            } else {
                ""
            }
            benchmarkSummary = ("Warmup / transform timing: %.2f ms → %.2f ms · %s · %,d arena ops%s")
                .format(beforeMs, afterMs, speedTxt, ops, slowerNote)
            state(ctx)
        } catch (e: Throwable) {
            benchmarkSummary = "Benchmark error: ${e.message}"
            state(ctx)
        }
    }

    fun availableApps(ctx: Context): List<AppEntry> {
        val pm = ctx.packageManager
        val intent = Intent(Intent.ACTION_MAIN, null).addCategory(Intent.CATEGORY_LAUNCHER)
        val resolved = try {
            if (Build.VERSION.SDK_INT >= 33) {
                pm.queryIntentActivities(intent, PackageManager.ResolveInfoFlags.of(0))
            } else {
                pm.queryIntentActivities(intent, 0)
            }
        } catch (_: Throwable) {
            emptyList()
        }
        return resolved
            .map { AppEntry(it.activityInfo.packageName, it.loadLabel(pm).toString()) }
            .distinctBy { it.packageName }
            .sortedBy { it.label.lowercase() }
    }

    fun launchAndBoost(ctx: Context, packageName: String): Result<String> {
        val intent = ctx.packageManager.getLaunchIntentForPackage(packageName)
            ?: return Result.failure(IllegalStateException("App not launchable: $packageName"))
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return try {
            ctx.startActivity(intent)
            boostedTarget = packageName
            applyBoost(ctx)
            Result.success(packageName)
        } catch (e: Throwable) {
            Result.failure(e)
        }
    }
}
