package com.romainlabs.tetramesh.ui.dashboard

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import com.romainlabs.tetramesh.ui.theme.StatusDegraded
import com.romainlabs.tetramesh.ui.theme.StatusHealthy
import com.romainlabs.tetramesh.ui.theme.StatusUnknown

/**
 * Simple Mode home: Boost over Wi-Fi, Boost over USB, shared phone + PC
 * resources, and verified boost results in both directions. No Bluetooth.
 */
@Composable
fun DashboardScreen(viewModel: DashboardViewModel = viewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val scanLauncher = rememberLauncherForActivityResult(ScanContract()) { result ->
        val contents = result.contents
        if (!contents.isNullOrBlank()) {
            viewModel.pairFromQr(contents)
        }
    }

    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        viewModel.onAppForeground()
    }

    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 18.dp, vertical = 20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            // Header: name + one calm status pill.
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = "TetraMesh",
                        style = MaterialTheme.typography.headlineMedium,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = "Share compute between this phone and your PC",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                StatusPill(
                    text = state.headerStatus,
                    active = state.boosting,
                )
            }

            BoostCard(
                badge = "Wi-Fi",
                title = "Boost over Wi-Fi",
                subtitle = state.wifiStatus,
                checked = state.wifiBoostEnabled,
                active = state.wifiActive,
                onCheckedChange = { viewModel.setWifiBoost(it) },
                actionLabel = if (!state.transport.wifiConnected) "Wi-Fi settings" else null,
                onAction = { viewModel.openWifiSettings() },
            )

            if (state.wifiBoostEnabled && (!state.transport.wifiConnected || state.pcDeviceName == null)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    OutlinedTextField(
                        value = state.manualPcHost,
                        onValueChange = { viewModel.setManualPcHost(it) },
                        label = { Text("PC address (optional)") },
                        placeholder = { Text("192.168.1.80") },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(
                        onClick = { viewModel.connectManualPc() },
                        enabled = !state.boostBusy,
                    ) {
                        Text("Connect")
                    }
                }
            }

            TextButton(
                onClick = {
                    val options = ScanOptions()
                        .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                        .setPrompt("Scan the QR code on TetraMesh Desktop")
                        .setBeepEnabled(false)
                        .setOrientationLocked(true)
                        .setBarcodeImageEnabled(false)
                    scanLauncher.launch(options)
                },
                enabled = !state.boostBusy,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("Scan PC QR code (pair without USB)")
            }

            BoostCard(
                badge = "USB",
                title = "Boost over USB",
                subtitle = state.usbStatus,
                checked = state.usbBoostEnabled,
                active = state.usbActive,
                onCheckedChange = { viewModel.setUsbBoost(it) },
                actionLabel = if (!state.transport.usbCableConnected) "USB settings" else null,
                onAction = { viewModel.openUsbSettings() },
            )

            SharedResourcesCard(state)

            Button(
                onClick = { viewModel.boostNow() },
                enabled = !state.boostBusy && (state.wifiBoostEnabled || state.usbBoostEnabled),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(if (state.boostBusy) "Boosting…" else "Boost Now")
            }

            state.message?.let {
                Text(
                    text = it,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            state.error?.let {
                Text(
                    text = "Worker notice: $it",
                    style = MaterialTheme.typography.bodySmall,
                    color = StatusDegraded,
                )
            }
            Spacer(Modifier.height(8.dp))
        }
    }
}

@Composable
private fun StatusPill(text: String, active: Boolean) {
    val bg = if (active) StatusHealthy.copy(alpha = 0.16f) else Color(0xFF64748B).copy(alpha = 0.16f)
    val fg = if (active) StatusHealthy else StatusUnknown
    Surface(color = bg, shape = RoundedCornerShape(999.dp)) {
        Text(
            text = text,
            color = fg,
            style = MaterialTheme.typography.labelMedium,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            softWrap = false,
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
        )
    }
}

@Composable
private fun BoostCard(
    badge: String,
    title: String,
    subtitle: String,
    checked: Boolean,
    active: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    actionLabel: String?,
    onAction: () -> Unit,
) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(18.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Surface(
                    color = if (active) StatusHealthy.copy(alpha = 0.16f) else MaterialTheme.colorScheme.surfaceVariant,
                    shape = RoundedCornerShape(10.dp),
                ) {
                    Text(
                        text = badge,
                        color = if (active) StatusHealthy else MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 8.dp),
                    )
                }
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = title,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = subtitle,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Switch(checked = checked, onCheckedChange = onCheckedChange)
            }
            if (actionLabel != null) {
                TextButton(onClick = onAction, modifier = Modifier.padding(start = 38.dp)) {
                    Text(actionLabel)
                }
            }
        }
    }
}

@Composable
private fun SharedResourcesCard(state: DashboardUiState) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(18.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(
                text = "Shared resources",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Row(modifier = Modifier.fillMaxWidth()) {
                ResourceColumn(
                    modifier = Modifier.weight(1f),
                    label = "This phone",
                    cores = state.localCores,
                    memTotal = state.localMemTotal,
                    memAvailable = state.localMemAvail,
                )
                ResourceColumn(
                    modifier = Modifier.weight(1f),
                    label = state.pcDeviceName ?: "PC",
                    cores = state.pcCores,
                    memTotal = state.pcMemoryTotal,
                    memAvailable = state.pcMemoryAvailable,
                )
            }
            HorizontalDivider()
            Text(
                text = buildString {
                    append("Total shared: ")
                    append(if (state.totalCores > 0) "${state.totalCores} cores" else "cores unknown")
                    if (state.totalMemBytes > 0) append(" · ${formatBytes(state.totalMemBytes)} RAM")
                },
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.Medium,
            )
            DirectionRow(
                title = "Phone → PC",
                ok = state.phoneToPcOk,
                summary = state.phoneToPcSummary
                    ?: if (state.wifiBoostEnabled || state.usbBoostEnabled) "Waiting for first boost…" else "Boost is off",
            )
            DirectionRow(
                title = "PC → Phone",
                ok = state.pcToPhoneOk,
                summary = state.pcToPhoneSummary ?: "Waiting for the PC to send a shared job…",
            )
        }
    }
}

@Composable
private fun ResourceColumn(
    modifier: Modifier,
    label: String,
    cores: Int,
    memTotal: Long,
    memAvailable: Long,
) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelLarge,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
        Text(
            text = if (cores > 0) "$cores cores" else "cores —",
            style = MaterialTheme.typography.bodyMedium,
        )
        Text(
            text = if (memTotal > 0) {
                val used = (memTotal - memAvailable).coerceAtLeast(0)
                "${formatBytes(used)} used of ${formatBytes(memTotal)}"
            } else {
                "memory —"
            },
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun DirectionRow(title: String, ok: Boolean?, summary: String) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = when (ok) {
                true -> "✓"
                false -> "!"
                null -> "•"
            },
            color = when (ok) {
                true -> StatusHealthy
                false -> StatusDegraded
                null -> StatusUnknown
            },
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(top = 2.dp),
        )
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                style = MaterialTheme.typography.labelLarge,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = summary,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

private fun formatBytes(bytes: Long): String {
    if (bytes <= 0) return "0 B"
    val gb = bytes / 1_073_741_824.0
    if (gb >= 1.0) return "%.1f GB".format(gb)
    val mb = bytes / 1_048_576.0
    if (mb >= 1.0) return "%.0f MB".format(mb)
    return "${bytes / 1024} KB"
}
