package com.romainlabs.tetramesh

import android.Manifest
import android.content.Intent
import android.os.Build
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Dashboard
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.navigation.NavDestination.Companion.hierarchy
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import com.romainlabs.tetramesh.ui.dashboard.DashboardScreen
import com.romainlabs.tetramesh.ui.permissions.PermissionCentreScreen
import com.romainlabs.tetramesh.ui.settings.SettingsScreen
import com.romainlabs.tetramesh.ui.theme.TetraMeshTheme

/**
 * The single activity hosting the Compose UI (Section 21.1).
 *
 * On launch it requests the notifications permission (needed for the foreground
 * service notification on Android 13+) and starts [TetraMeshWorkerService] so
 * the native worker is kept alive (Section 21.4).
 */
class MainActivity : AppCompatActivity() {

    private val permissionsLauncher =
        registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
            // Permissions are requested for QR scanning and notifications;
            // the foreground worker still starts regardless of the outcome.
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
                TetraMeshApp()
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

/** The three top-level destinations and their bottom-navigation entries. */
private enum class Destination(val route: String, val label: String) {
    DASHBOARD("dashboard", "Dashboard"),
    PERMISSIONS("permissions", "Permissions"),
    SETTINGS("settings", "Settings"),
}

@Composable
private fun TetraMeshApp() {
    val navController = rememberNavController()
    val backStackEntry by navController.currentBackStackEntryAsState()
    val currentDestination = backStackEntry?.destination

    Scaffold(
        bottomBar = {
            NavigationBar {
                Destination.entries.forEach { dest ->
                    NavigationBarItem(
                        selected = currentDestination?.hierarchy?.any { it.route == dest.route } == true,
                        onClick = {
                            navController.navigate(dest.route) {
                                popUpTo(navController.graph.findStartDestination().id) { saveState = true }
                                launchSingleTop = true
                                restoreState = true
                            }
                        },
                        icon = {
                            Icon(
                                imageVector = when (dest) {
                                    Destination.DASHBOARD -> Icons.Filled.Dashboard
                                    Destination.PERMISSIONS -> Icons.Filled.Lock
                                    Destination.SETTINGS -> Icons.Filled.Settings
                                },
                                contentDescription = dest.label,
                            )
                        },
                        label = { Text(dest.label) },
                    )
                }
            }
        },
    ) { padding ->
        NavHost(
            navController = navController,
            startDestination = Destination.DASHBOARD.route,
            modifier = Modifier.padding(padding),
        ) {
            composable(Destination.DASHBOARD.route) { DashboardScreen() }
            composable(Destination.PERMISSIONS.route) { PermissionCentreScreen() }
            composable(Destination.SETTINGS.route) { SettingsScreen() }
        }
    }
}
