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
 * Single Simple Mode activity: Boost over Wi-Fi, Boost over USB, shared
 * phone + PC resources, and optional QR pairing with the desktop (no USB).
 */
class MainActivity : AppCompatActivity() {

    private val permissionsLauncher =
        registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
            // Notifications are optional; the foreground worker starts regardless.
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val permissions = mutableListOf<String>()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            permissions.add(Manifest.permission.POST_NOTIFICATIONS)
        }
        if (permissions.isNotEmpty()) {
            permissionsLauncher.launch(permissions.toTypedArray())
        }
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
