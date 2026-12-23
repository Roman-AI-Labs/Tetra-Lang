package com.romainlabs.tetramesh.ui.permissions

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.romainlabs.tetramesh.ui.theme.StatusDegraded
import com.romainlabs.tetramesh.ui.theme.StatusHealthy
import com.romainlabs.tetramesh.ui.theme.StatusSuspend
import com.romainlabs.tetramesh.ui.theme.StatusUnknown

/**
 * Permission Centre UI (Section 20.4).
 *
 * Shows granted/denied/Shizuku status per the Section 20.3 matrix, with an
 * explicit greyed-out NEVER section. Revoking an optional permission opens the
 * system settings page (the only supported way to revoke on modern Android).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PermissionCentreScreen() {
    val context = LocalContext.current
    val centre = remember { PermissionCentre(context) }
    var refreshKey by remember { mutableStateOf(0) }
    var shizukuAvailable by remember { mutableStateOf(false) }

    // Re-evaluate on every recomposition triggered by refreshKey.
    val statuses = remember(refreshKey, shizukuAvailable) { centre.checkAll(shizukuAvailable) }

    Scaffold(
        topBar = { TopAppBar(title = { Text("Permission Centre") }) },
    ) { padding ->
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text("TetraMesh requests only what it needs.", style = MaterialTheme.typography.titleMedium)
                    Text(
                        "This is a transparency layer over Android's permission manager.",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    Button(onClick = { refreshKey++ }) { Text("Re-check permissions") }
                }
            }

            items(centre.matrix) { entry ->
                val status = statuses[entry.permission] ?: PermissionStatus.DENIED
                PermissionRow(
                    entry = entry,
                    status = status,
                    onAction = {
                        when (entry.category) {
                            PermissionCategory.REQUIRED,
                            PermissionCategory.RECOMMENDED,
                            PermissionCategory.OPTIONAL -> openAppSettings(context)
                            PermissionCategory.SHIZUKU -> openAppSettings(context)
                            PermissionCategory.NEVER -> Unit
                        }
                    },
                )
            }
        }
    }
}

@Composable
private fun PermissionRow(
    entry: PermissionEntry,
    status: PermissionStatus,
    onAction: () -> Unit,
) {
    val (statusText, statusColor) = when (status) {
        PermissionStatus.GRANTED -> "Granted" to StatusHealthy
        PermissionStatus.DENIED -> "Denied" to StatusSuspend
        PermissionStatus.SHIZUKU_ACTIVE -> "Shizuku active" to Color(0xFF6A1B9A)
        PermissionStatus.SHIZUKU_UNAVAILABLE -> "Shizuku unavailable" to StatusDegraded
        PermissionStatus.NEVER -> "Never requested" to StatusUnknown
    }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(entry.displayName, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        entry.category.name,
                        style = MaterialTheme.typography.labelSmall,
                        color = StatusUnknown,
                    )
                }
                Text(statusText, color = statusColor, style = MaterialTheme.typography.bodyMedium)
            }
            Text(
                if (entry.category == PermissionCategory.NEVER) {
                    "TetraMesh will never request this permission."
                } else {
                    entry.purpose
                },
                style = MaterialTheme.typography.bodySmall,
            )
            if (entry.canRevoke && status != PermissionStatus.NEVER) {
                Button(onClick = onAction) { Text("Open settings") }
            }
        }
    }
}

private fun openAppSettings(context: Context) {
    val intent = Intent(
        Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
        Uri.fromParts("package", context.packageName, null),
    )
    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    context.startActivity(intent)
}
