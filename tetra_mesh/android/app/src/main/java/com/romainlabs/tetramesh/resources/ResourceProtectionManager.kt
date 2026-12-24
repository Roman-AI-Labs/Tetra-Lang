package com.romainlabs.tetramesh.resources

import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.TrafficStats
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager
import androidx.annotation.VisibleForTesting
import com.romainlabs.tetramesh.ResourceReading
import com.romainlabs.tetramesh.TetraMeshBridge

/**
 * Reads the device's live resource state and feeds it to the native resource
 * guards (Section 22.4).
 *
 * This class owns *only* the Android-API plumbing — reading battery, thermal
 * state, and memory — and delegating the policy decision to the native
 * [TetraMeshBridge.updateResources]. The guard thresholds and the verdict logic
 * live in `crates/tetramesh-android/src/resources.rs` so Worker (Android) and
 * Coordinator (Desktop) share one implementation (Section 22.1).
 */
class ResourceProtectionManager(private val context: Context) {

    private val batteryManager: BatteryManager? =
        context.getSystemService(Context.BATTERY_SERVICE) as? BatteryManager

    private val powerManager: PowerManager =
        context.getSystemService(Context.POWER_SERVICE) as PowerManager

    private val activityManager: ActivityManager =
        context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager

    /**
     * A default Shizuku mode string used when the native side has not yet been
     * told otherwise ("unavailable"). The bridge replaces this once the probe
     * (Section 18.2) has run.
     */
    private var shizukuMode: String = "unavailable"

    /** Thermal headroom 0.0–1.0, only populated when Shizuku telemetry is live (Section 17.2). */
    private var thermalHeadroom: Float? = null

    /** Called by [com.romainlabs.tetramesh.shizuku.PermissionBridge] after each probe. */
    fun updateShizuku(mode: String, headroom: Float?) {
        shizukuMode = mode
        thermalHeadroom = headroom
    }

    /**
     * Read the current device state (Section 22.4 `evaluate()`).
     *
     * The reading is returned as a [ResourceReading] so it can be both evaluated
     * locally (for UI hints) and forwarded to the native guards.
     */
    fun read(): ResourceReading {
        val memInfo = ActivityManager.MemoryInfo().also { activityManager.getMemoryInfo(it) }
        val total = memInfo.totalMem.coerceAtLeast(1L)
        val usedRatio = (total - memInfo.availMem).toFloat() / total.toFloat()
        val (netRx, netTx) = readNetworkTotals()

        return ResourceReading(
            batteryPct = readBatteryPct(),
            isCharging = isCharging(),
            batterySaverMode = powerManager.isPowerSaveMode,
            thermalState = readThermalState(),
            thermalHeadroom = thermalHeadroom,
            memoryUsedRatio = usedRatio.coerceIn(0f, 1f),
            shizukuMode = shizukuMode,
            temperatureC = readTemperatureC(),
            networkRxBytesTotal = netRx,
            networkTxBytesTotal = netTx,
        )
    }

    /**
     * Cumulative bytes from the public, permission-free `TrafficStats` API.
     * Prefers device-wide counters, then falls back to this app UID's counters
     * when the platform reports device-wide stats as UNSUPPORTED. Used when
     * `/proc/net/dev` is restricted by SELinux on newer Android releases.
     */
    private fun readNetworkTotals(): Pair<Long?, Long?> {
        val totalRx = readTrafficStat { TrafficStats.getTotalRxBytes() }
        val totalTx = readTrafficStat { TrafficStats.getTotalTxBytes() }
        if (totalRx != null && totalTx != null) return totalRx to totalTx
        val uid = android.os.Process.myUid()
        return readTrafficStat { TrafficStats.getUidRxBytes(uid) } to
            readTrafficStat { TrafficStats.getUidTxBytes(uid) }
    }

    private fun readTrafficStat(reader: () -> Long): Long? {
        return try {
            val value = reader()
            if (value >= 0L) value else null
        } catch (_: Throwable) {
            null
        }
    }

    /** Read the resource state and hand it to the native policy engine (Section 22). */
    fun updateNativeGuards() {
        val reading = read()
        when (val result = TetraMeshBridge.updateResources(reading)) {
            is com.romainlabs.tetramesh.Promise.Resolved -> {
                // Nothing further to do: the native side owns the verdict and
                // apply it on the next submitJob admission check (Section 22.3).
            }
            is com.romainlabs.tetramesh.Promise.Rejected -> {
                // A failed push must never be treated as "healthy"; the native
                // side simply keeps its previous reading (Section 26.2 rule 1).
            }
        }
    }

    /**
     * The public-API thermal state (Section 22.4). Android 10+ exposes
     * `PowerManager.getCurrentThermalStatus()`; earlier versions map to Normal.
     */
    private fun readThermalState(): String {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return "Normal"
        return when (powerManager.currentThermalStatus) {
            PowerManager.THERMAL_STATUS_NONE,
            PowerManager.THERMAL_STATUS_LIGHT -> "Normal"
            PowerManager.THERMAL_STATUS_MODERATE -> "Warming"
            PowerManager.THERMAL_STATUS_SEVERE,
            PowerManager.THERMAL_STATUS_CRITICAL,
            PowerManager.THERMAL_STATUS_EMERGENCY,
            PowerManager.THERMAL_STATUS_SHUTDOWN -> "Critical"
            else -> "Normal"
        }
    }

    /** Battery percentage 0–100 from the public API (Section 22.4). */
    private fun readBatteryPct(): Int {
        val level = batteryManager?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: -1
        return level.coerceIn(0, 100)
    }

    private fun isCharging(): Boolean {
        // BATTERY_PROPERTY_STATUS == CHARGING / FULL when plugged in.
        val status = batteryManager?.getIntProperty(BatteryManager.BATTERY_PROPERTY_STATUS) ?: return false
        return status == BatteryManager.BATTERY_STATUS_CHARGING ||
            status == BatteryManager.BATTERY_STATUS_FULL
    }

    /**
     * Battery temperature from the public sticky `ACTION_BATTERY_CHANGED`
     * broadcast (tenths of °C). No permission is required; returns null when
     * the device does not expose the value.
     */
    private fun readTemperatureC(): Float? {
        return try {
            val intent = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
            val tenths = intent?.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, Int.MIN_VALUE)
                ?: return null
            if (tenths == Int.MIN_VALUE) return null
            val celsius = tenths / 10f
            if (celsius.isFinite() && celsius in -40f..150f) celsius else null
        } catch (_: Throwable) {
            null
        }
    }

    @VisibleForTesting
    internal fun setShizukuForTest(mode: String, headroom: Float?) = updateShizuku(mode, headroom)
}
