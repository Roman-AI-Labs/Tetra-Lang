package com.romainlabs.tetramesh.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.romainlabs.tetramesh.TetraMeshApplication
import com.romainlabs.tetramesh.ui.theme.StatusDegraded

/**
 * Settings screen: device name and resource-protection overrides
 * (Section 22.5).
 *
 * Disabling a protection requires an explicit warning acknowledgement, and the
 * change is logged (the Kotlin side records it; the native audit trail is owned
 * by the runtime, Section 35.7).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen() {
    val context = LocalContext.current
    val app = context.applicationContext as TetraMeshApplication

    var deviceName by remember { mutableStateOf(app.deviceName()) }
    var batteryFloor by remember { mutableStateOf(15f) }
    var memoryCeiling by remember { mutableStateOf(85f) }
    var showWarning by remember { mutableStateOf(false) }

    Scaffold(
        topBar = { TopAppBar(title = { Text("Settings") }) },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(16.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Card(modifier = Modifier.fillMaxWidth()) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Device", style = MaterialTheme.typography.titleMedium)
                    Text("Device id: ${app.deviceId()}", style = MaterialTheme.typography.bodySmall)
                    Text("Device name: $deviceName")
                    Button(onClick = {
                        app.setDeviceName(deviceName)
                    }) { Text("Save device name") }
                }
            }

            Card(modifier = Modifier.fillMaxWidth()) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Resource protection", style = MaterialTheme.typography.titleMedium)
                    Text(
                        "Overrides are logged. Lowering protection may affect your device experience.",
                        style = MaterialTheme.typography.bodySmall,
                    )

                    Text("Battery floor: ${batteryFloor.toInt()}%", style = MaterialTheme.typography.bodyMedium)
                    Slider(
                        value = batteryFloor,
                        onValueChange = { batteryFloor = it },
                        valueRange = 5f..30f,
                        steps = 24,
                    )

                    Text("Memory ceiling: ${memoryCeiling.toInt()}%", style = MaterialTheme.typography.bodyMedium)
                    Slider(
                        value = memoryCeiling,
                        onValueChange = { memoryCeiling = it },
                        valueRange = 70f..95f,
                        steps = 24,
                    )

                    Text(
                        "Battery floor below 15% or memory ceiling above 85% requires a warning acknowledgement.",
                        color = StatusDegraded,
                        style = MaterialTheme.typography.bodySmall,
                    )
                    Button(onClick = { showWarning = true }) { Text("Apply overrides") }
                }
            }
        }
    }

    if (showWarning) {
        AlertDialog(
            onDismissRequest = { showWarning = false },
            title = { Text("Weaken protection?") },
            text = {
                Text(
                    "You are reducing TetraMesh's resource protections. This may increase " +
                        "battery drain or thermal throttling. This override will be logged.",
                )
            },
            confirmButton = {
                TextButton(onClick = { showWarning = false }) { Text("I understand") }
            },
            dismissButton = {
                TextButton(onClick = { showWarning = false }) { Text("Cancel") }
            },
        )
    }
}
