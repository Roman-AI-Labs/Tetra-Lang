package com.romainlabs.tetramesh

import android.Manifest
import android.content.Intent
import android.os.Build
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import com.romainlabs.tetramesh.ui.dashboard.DashboardScreen
import com.romainlabs.tetramesh.ui.theme.TetraMeshTheme

/**
 * Single Simple Mode activity hosting the TetraMesh dashboard.
 *
 * On launch it requests the permissions needed for notifications, QR scanning,
 * and Bluetooth transport discovery, then starts [TetraMeshWorkerService] so
 * the native worker stays alive (Section 21.4).
 */
class MainActivity : AppCompatActivity() {

    private val permissionsLauncher =
        registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
            // Permissions are requested for QR scanning, notifications, and
            // Bluetooth transport discovery; the foreground worker still starts
            // regardless of the outcome.
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val permissions = mutableListOf(Manifest.permission.CAMERA)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            permissions.add(Manifest.permission.POST_NOTIFICATIONS)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            permissions.add(Manifest.permission.BLUETOOTH_SCAN)
            permissions.add(Manifest.permission.BLUETOOTH_CONNECT)
            permissions.add(Manifest.permission.BLUETOOTH_ADVERTISE)
        }
        permissionsLauncher.launch(permissions.toTypedArray())
        startWorkerService()

        setContent {
            TetraMeshTheme {
                DashboardScreen()
            }
        }
    }

    private fun startWorkerService() {
        val intent = Intent(this, TetraMeshWorkerService::class.java)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            startForegroundService(intent)
        } else {
            startService(intent)
        }
    }
}
