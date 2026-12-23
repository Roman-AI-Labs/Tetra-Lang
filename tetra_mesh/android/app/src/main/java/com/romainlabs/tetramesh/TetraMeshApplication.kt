package com.romainlabs.tetramesh

import android.app.Application
import android.content.Context
import android.content.SharedPreferences
import dagger.hilt.android.HiltAndroidApp

/**
 * Application entry point (Section 21.1).
 *
 * Owns the process-wide, non-sensitive identifiers: the stable device id and
 * the user-chosen device name. Nothing here leaves the device except when the
 * user explicitly starts a session (Section 21.3), and the app declares no
 * cloud dependency (Section 1.5). The device id is generated locally on first
 * launch — it is never a hardware identifier (Section 20.3 NEVER category).
 *
 * Annotated with [HiltAndroidApp] so Hilt's DI graph (Section 21.2) is
 * available to `@AndroidEntryPoint` components.
 */
@HiltAndroidApp
class TetraMeshApplication : Application() {

    private lateinit var prefs: SharedPreferences

    override fun onCreate() {
        super.onCreate()
        prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        // Ensure a device id exists before any component reads it.
        deviceId()
    }

    /**
     * The stable device id. Generated once, stored locally, never derived from
     * a hardware identifier.
     */
    fun deviceId(): String {
        prefs.getString(KEY_DEVICE_ID, null)?.let { return it }
        val generated = java.util.UUID.randomUUID().toString()
        prefs.edit().putString(KEY_DEVICE_ID, generated).apply()
        return generated
    }

    /** The user-visible device name (defaults to the model). */
    fun deviceName(): String =
        prefs.getString(KEY_DEVICE_NAME, null) ?: android.os.Build.MODEL

    /** Persist a user-chosen device name. */
    fun setDeviceName(name: String) {
        prefs.edit().putString(KEY_DEVICE_NAME, name).apply()
    }

    companion object {
        private const val PREFS_NAME = "tetramesh_prefs"
        private const val KEY_DEVICE_ID = "device_id"
        private const val KEY_DEVICE_NAME = "device_name"
    }
}
