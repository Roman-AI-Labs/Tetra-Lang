package com.romainlabs.tetramesh.ui.permissions

import android.content.Context
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat

/** Permission category (Section 20.2). */
enum class PermissionCategory {
    REQUIRED,
    RECOMMENDED,
    OPTIONAL,
    SHIZUKU,
    NEVER,
}

/** A single row in the Permission Centre (Section 20.3 matrix). */
data class PermissionEntry(
    val permission: String,
    val displayName: String,
    val category: PermissionCategory,
    val purpose: String,
    val canRevoke: Boolean,
)

/** Status shown to the user (Section 20.4). */
enum class PermissionStatus { GRANTED, DENIED, SHIZUKU_ACTIVE, SHIZUKU_UNAVAILABLE, NEVER }

/**
 * Permission Centre (Section 20).
 *
 * An aggregation layer over the system permission manager: it explains *why*
 * each permission is requested and surfaces status. It never requests a
 * permission in the NEVER category (Section 20.3, Section 15.4).
 */
class PermissionCentre(private val context: Context) {

    /**
     * The full matrix (Section 20.3). The `permission` strings are the runtime
     * permission names; Shizuku/NEVER rows use synthetic names since they are
     * not requestable via the standard path.
     */
    val matrix: List<PermissionEntry> = listOf(
        PermissionEntry(
            "android.permission.INTERNET", "Internet",
            PermissionCategory.REQUIRED, "Wi-Fi transport", canRevoke = false,
        ),
        PermissionEntry(
            "android.permission.FOREGROUND_SERVICE", "Foreground service",
            PermissionCategory.REQUIRED, "Keep native worker alive", canRevoke = false,
        ),
        PermissionEntry(
            "android.permission.FOREGROUND_SERVICE_DATA_SYNC", "Foreground data sync",
            PermissionCategory.REQUIRED, "Data-sync foreground type (Android 14+)", canRevoke = false,
        ),
        PermissionEntry(
            "android.permission.POST_NOTIFICATIONS", "Notifications",
            PermissionCategory.REQUIRED, "Ongoing worker notification", canRevoke = false,
        ),
        PermissionEntry(
            "android.permission.WAKE_LOCK", "Wake lock",
            PermissionCategory.RECOMMENDED, "Prevent sleep during compute", canRevoke = true,
        ),
        PermissionEntry(
            "android.permission.ACCESS_NETWORK_STATE", "Network state",
            PermissionCategory.RECOMMENDED, "Detect Wi-Fi connectivity", canRevoke = true,
        ),
        PermissionEntry(
            "android.permission.ACCESS_WIFI_STATE", "Wi-Fi state",
            PermissionCategory.RECOMMENDED, "Wi-Fi SSID for mDNS", canRevoke = true,
        ),
        PermissionEntry(
            "android.permission.CHANGE_WIFI_MULTICAST_STATE", "Wi-Fi multicast",
            PermissionCategory.OPTIONAL, "mDNS discovery", canRevoke = true,
        ),
        PermissionEntry(
            "SHIZUKU:BATTERY_STATS", "Battery stats",
            PermissionCategory.SHIZUKU, "Battery health telemetry", canRevoke = true,
        ),
        PermissionEntry(
            "SHIZUKU:THERMAL_STATS", "Thermal stats",
            PermissionCategory.SHIZUKU, "Thermal headroom", canRevoke = true,
        ),
        PermissionEntry(
            "SHIZUKU:READ_PROC_STATS", "Process stats",
            PermissionCategory.SHIZUKU, "CPU frequency", canRevoke = true,
        ),
        PermissionEntry(
            "android.permission.READ_EXTERNAL_STORAGE", "External storage",
            PermissionCategory.NEVER, "—", canRevoke = false,
        ),
        PermissionEntry(
            "android.permission.CAMERA", "Camera",
            PermissionCategory.NEVER, "—", canRevoke = false,
        ),
        PermissionEntry(
            "android.permission.ACCESS_FINE_LOCATION", "Location",
            PermissionCategory.NEVER, "—", canRevoke = false,
        ),
        PermissionEntry(
            "android.permission.READ_CONTACTS", "Contacts",
            PermissionCategory.NEVER, "—", canRevoke = false,
        ),
    )

    /** Evaluate every permission's current status (Section 20.5 `checkAll`). */
    fun checkAll(shizukuAvailable: Boolean = false): Map<String, PermissionStatus> {
        val out = LinkedHashMap<String, PermissionStatus>()
        for (entry in matrix) {
            out[entry.permission] = when (entry.category) {
                PermissionCategory.NEVER -> PermissionStatus.NEVER
                PermissionCategory.SHIZUKU ->
                    if (shizukuAvailable) PermissionStatus.SHIZUKU_ACTIVE
                    else PermissionStatus.SHIZUKU_UNAVAILABLE
                else -> if (isGranted(entry.permission)) {
                    PermissionStatus.GRANTED
                } else {
                    PermissionStatus.DENIED
                }
            }
        }
        return out
    }

    /** Explanation text shown next to a permission (Section 20.4). */
    fun explainWhyNeeded(permission: String): String =
        matrix.firstOrNull { it.permission == permission }?.purpose
            ?: "TetraMesh will never request this permission."

    /** Whether a REQUIRED permission is missing (used to display degraded mode). */
    fun hasRequiredDenied(shizukuAvailable: Boolean = false): Boolean =
        checkAll(shizukuAvailable).entries.any { (perm, status) ->
            val entry = matrix.first { it.permission == perm }
            entry.category == PermissionCategory.REQUIRED && status == PermissionStatus.DENIED
        }

    private fun isGranted(permission: String): Boolean =
        ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED
}
