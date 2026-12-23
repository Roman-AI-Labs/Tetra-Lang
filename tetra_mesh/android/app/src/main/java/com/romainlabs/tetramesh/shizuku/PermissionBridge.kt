package com.romainlabs.tetramesh.shizuku

import android.os.Build
import com.romainlabs.tetramesh.ShizukuProbe
import com.romainlabs.tetramesh.TetraMeshBridge
import rikka.shizuku.Shizuku

/**
 * Optional Shizuku integration (Sections 15-19).
 *
 * Shizuku is **optional and never required** for core functionality
 * (Section 15.1, ADR-007). This bridge probes for Shizuku, requests the single
 * read-only permission TetraMesh uses, and reports the outcome to the native
 * worker, which owns the mode/lifecycle state machine (Section 18.1).
 *
 * The bridge never exposes anything outside the Section 15.4 read-only
 * telemetry boundary — there is no file-system, shell, or input path here.
 */
class PermissionBridge(private val context: android.content.Context) {

    /** ADVANCED consent is an explicit, user-visible opt-in (Section 16.3). */
    var advancedConsent: Boolean = false
        private set

    /** The last reported mode string, mirroring `ShizukuMode` (snake_case). */
    var mode: String = "unavailable"
        private set

    /** Battery health as reported by Shizuku, or null (Section 17.1). */
    var thermalHeadroom: Float? = null
        private set

    private val permissionRequestCode = 4211

    private val binderDeadListener = Shizuku.OnBinderDeadListener {
        // Shizuku died; degrade gracefully and re-probe (Section 18.4).
        onServiceDied()
    }

    private val permissionResultListener =
        Shizuku.OnRequestPermissionResultListener { requestCode, grantResult ->
            onPermissionResult(requestCode, grantResult)
        }

    /** Register Shizuku listeners. Safe to call when Shizuku is absent. */
    fun registerListeners() {
        try {
            Shizuku.addBinderDeadListener(binderDeadListener)
            Shizuku.addRequestPermissionResultListener(permissionResultListener)
        } catch (_: Throwable) {
            // Shizuku absent — nothing to listen to.
        }
    }

    /** Remove Shizuku listeners. */
    fun unregisterListeners() {
        try {
            Shizuku.removeBinderDeadListener(binderDeadListener)
            Shizuku.removeRequestPermissionResultListener(permissionResultListener)
        } catch (_: Throwable) {
            // Ignore.
        }
    }

    /**
     * Probe for Shizuku and report the outcome to the native worker
     * (Section 18.2 steps 1-6).
     *
     * Returns the resulting mode string. When Shizuku is absent this is
     * `"unavailable"` and no error is surfaced — absence is the normal case.
     */
    fun initialize(): String {
        registerListeners()
        val installed = isInstalled()
        val running = installed && isRunning()
        val granted = running && isGranted()

        val probe = ShizukuProbe(
            installed = installed,
            running = running,
            granted = granted,
            advancedConsent = advancedConsent,
            apiLevel = Build.VERSION.SDK_INT,
        )
        mode = resolveMode(probe)
        // Push the probe result to the native state machine (Section 18.2).
        when (val r = TetraMeshBridge.updateShizuku(probe)) {
            is com.romainlabs.tetramesh.Promise.Resolved -> mode = r.value
            is com.romainlabs.tetramesh.Promise.Rejected -> mode = "unavailable"
        }
        return mode
    }

    /**
     * Request the read-only telemetry permission if Shizuku is running but not
     * yet granted (Section 18.2 step 3). The result arrives asynchronously in
     * [permissionResultListener].
     */
    fun requestPermissionIfNeeded() {
        if (isRunning() && !isGranted() && !Shizuku.isPreV11()) {
            Shizuku.requestPermission(permissionRequestCode)
        }
    }

    /** Grant ADVANCED consent (must be preceded by a warning dialog, Section 22.5). */
    fun grantAdvancedConsent() {
        advancedConsent = true
        initialize()
    }

    /** Whether Shizuku telemetry is usable right now (Section 17.1). */
    fun isAvailable(): Boolean = mode == "standard" || mode == "advanced"

    // --- Probes ---------------------------------------------------------------

    private fun isInstalled(): Boolean =
        try {
            // Shizuku's package must be installed for the provider/binder to
            // exist. Query by the well-known package name (Section 18.2 step 1).
            context.packageManager.getPackageInfo(SHIZUKU_PACKAGE, 0)
            true
        } catch (_: Throwable) {
            false
        }

    @Suppress("DEPRECATION")
    private fun isRunning(): Boolean =
        try {
            Shizuku.pingBinder()
        } catch (_: Throwable) {
            false
        }

    private fun isGranted(): Boolean =
        try {
            if (Shizuku.isPreV11()) false
            else Shizuku.checkSelfPermission() == android.content.pm.PackageManager.PERMISSION_GRANTED
        } catch (_: Throwable) {
            false
        }

    /**
     * Mirror of the native mode resolution (Section 16.2/16.3): STANDARD requires
     * installed+running+granted and API >= 26; ADVANCED additionally requires
     * consent and API >= 33. Kept here only to give the UI an immediate value;
     * the native side remains the source of truth.
     */
    private fun resolveMode(probe: ShizukuProbe): String = when {
        !probe.installed || !probe.running || !probe.granted -> "unavailable"
        probe.advancedConsent && probe.apiLevel >= 33 -> "advanced"
        else -> "standard"
    }

    /** Called by [ShizukuService] when the permission result arrives (Section 18.2). */
    internal fun onPermissionResult(requestCode: Int, grantResult: Int) {
        if (requestCode != permissionRequestCode) return
        val granted = grantResult == android.content.pm.PackageManager.PERMISSION_GRANTED
        mode = if (granted) initialize() else "unavailable"
    }

    /** Called when the Shizuku binder dies (Section 18.4). */
    internal fun onServiceDied() {
        // The native lifecycle retries up to MAX_RECONNECT_ATTEMPTS before
        // degrading; here we simply re-probe to give it a fresh input.
        mode = initialize()
    }

    companion object {
        /** The official Shizuku app package (Section 18.2 step 1). */
        const val SHIZUKU_PACKAGE = "moe.shizuku.privileged.api"
    }
}
