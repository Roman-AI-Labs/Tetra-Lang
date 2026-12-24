package com.romainlabs.tetramesh.ui.dashboard

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Bluetooth
import androidx.compose.material.icons.filled.Usb
import androidx.compose.material.icons.filled.Wifi
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import com.romainlabs.tetramesh.BoostManager
import com.romainlabs.tetramesh.QrUtil
import com.romainlabs.tetramesh.SubmitOutcome
import com.romainlabs.tetramesh.WorkerStatus
import com.romainlabs.tetramesh.ui.theme.StatusDegraded
import com.romainlabs.tetramesh.ui.theme.StatusHealthy
import com.romainlabs.tetramesh.ui.theme.StatusUnknown

/**
 * Simple Mode home view for TetraMesh × TetraKernel.
 *
 * The default screen is intentionally minimal: Auto-Boost Phone, three honest
 * Android transport toggles, and a collapsible Advanced drawer for jobs, QR
 * pairing, warmup timing, and resource floors.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DashboardScreen(viewModel: DashboardViewModel = viewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()

    val qrScanner = rememberLauncherForActivityResult(ScanContract()) { result ->
        result.contents?.let { viewModel.pairWithQr(it) }
    }
    val btPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) { viewModel.onBluetoothPermissionResult() }

    LaunchedEffect(state.bluetoothPermissionPending) {
        if (state.bluetoothPermissionPending) {
            val perms = mutableListOf(
                Manifest.permission.BLUETOOTH_SCAN,
                Manifest.permission.BLUETOOTH_CONNECT,
            )
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                perms.add(Manifest.permission.BLUETOOTH_ADVERTISE)
            }
            btPermissionLauncher.launch(perms.toTypedArray())
        }
    }

    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        viewModel.onAppForeground()
    }

    var showAdvanced by rememberSaveable { mutableStateOf(false) }

    Scaffold(
        topBar = { TopAppBar(title = { Text("TetraMesh") }) },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(16.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            // Calm status header: one boost pill and one mode badge.
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                StatusPill(
                    text = state.boostingLabel,
                    active = state.boostingLabel == "Boosting",
                )
                ModeBadge(state.shizukuBadge)
            }

            TransportTogglesCard(
                state = state,
                onToggleWifi = { viewModel.toggleWifi(it) },
                onToggleBluetooth = { viewModel.toggleBluetooth(it) },
                onUsbTap = { viewModel.openUsbSettings() },
            )

            AutoBoostCard(
                state = state,
                onToggle = { viewModel.setAutoBoostPhone(it) },
            )

            AutoBoostPcCard(
                state = state,
                onToggle = { viewModel.setAutoBoostPc(it) },
            )

            OutlinedButton(
                onClick = { showAdvanced = !showAdvanced },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(if (showAdvanced) "Hide Advanced ▴" else "Advanced ▾")
            }

            if (showAdvanced) {
                state.error?.let {
                    Text(
                        text = "Worker notice: $it",
                        color = StatusDegraded,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }

                ResourceFloorsCard(
                    state = state,
                    onFloorsChanged = { battery, memory ->
                        viewModel.setAutoFloors(battery, memory)
                    },
                )

                JobsCard(
                    state = state,
                    onSubmit = { op, input -> viewModel.submitJob(op, input) },
                )

                PairingCard(
                    state = state,
                    onRefresh = { viewModel.refreshPairing() },
                    onScanQr = {
                        qrScanner.launch(
                            ScanOptions()
                                .setPrompt("Scan TetraMesh desktop QR")
                                .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                                .setBeepEnabled(false)
                                .setBarcodeImageEnabled(false)
                                .setOrientationLocked(false)
                                .setTimeout(60_000)
                        )
                    },
                    onPairKey = { viewModel.pairWithQr(it) },
                    onAcceptUsb = { viewModel.acceptUsbSetup() },
                )

                WarmupBenchmarkCard(
                    state = state,
                    onRunBenchmark = { viewModel.runBenchmark() },
                )

                LaptopBoostCard(
                    state = state,
                    onBoostLaptop = { viewModel.boostLaptop() },
                )

                AdvancedStatusCard(state.status)
            }

            Button(
                onClick = { viewModel.refresh() },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("Refresh")
            }
        }
    }
}

@Composable
private fun StatusPill(text: String, active: Boolean) {
    Surface(
        shape = RoundedCornerShape(50),
        color = if (active) StatusHealthy else StatusUnknown,
    ) {
        Text(
            text = text,
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp),
            style = MaterialTheme.typography.labelMedium,
            color = Color.White,
        )
    }
}

@Composable
private fun ModeBadge(text: String) {
    Surface(
        shape = RoundedCornerShape(50),
        color = MaterialTheme.colorScheme.surfaceVariant,
    ) {
        Text(
            text = text,
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun TransportTogglesCard(
    state: DashboardUiState,
    onToggleWifi: (Boolean) -> Unit,
    onToggleBluetooth: (Boolean) -> Unit,
    onUsbTap: () -> Unit,
) {
    val transport = state.transport
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Connections", style = MaterialTheme.typography.titleMedium)

            val btStatus = when {
                !transport.bluetoothPermissionGranted ->
                    "Permission needed — tap to allow Nearby devices"
                !transport.bluetoothEnabled ->
                    "Off — opens Bluetooth settings if Android blocks direct toggle"
                transport.bluetoothStatus.startsWith("BLE") ->
                    transport.bluetoothStatus
                else -> "On"
            }
            TransportRow(
                icon = Icons.Filled.Bluetooth,
                label = "Bluetooth",
                status = btStatus,
                checked = transport.bluetoothEnabled,
                onCheckedChange = onToggleBluetooth,
            )

            val usbStatus = when {
                transport.usbTunnelPeer != null ->
                    "Connected to ${transport.usbTunnelPeer}"
                transport.usbCableConnected ->
                    "Cable detected — waiting for desktop tunnel"
                else -> "Plug in cable"
            }
            TransportRow(
                icon = Icons.Filled.Usb,
                label = "USB",
                status = usbStatus,
                checked = transport.usbCableConnected,
                onCheckedChange = { onUsbTap() },
            )

            val wifiStatus = when {
                transport.wifiConnected -> "Connected"
                transport.wifiEnabled -> "On — waiting for network"
                else -> "Off — opens system Wi-Fi panel"
            }
            TransportRow(
                icon = Icons.Filled.Wifi,
                label = "Wi-Fi",
                status = wifiStatus,
                checked = transport.wifiEnabled,
                onCheckedChange = onToggleWifi,
            )

            Text(
                "Android controls these radios. Apps cannot change USB mode; " +
                    "Wi-Fi/Bluetooth switches open the system panel when Android blocks direct control.",
                style = MaterialTheme.typography.bodySmall,
                color = StatusUnknown,
            )
            state.transportMessage?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.bodySmall,
                    color = StatusHealthy,
                )
            }
        }
    }
}

@Composable
private fun TransportRow(
    icon: ImageVector,
    label: String,
    status: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(
            imageVector = icon,
            contentDescription = label,
            tint = MaterialTheme.colorScheme.primary,
        )
        Column(modifier = Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.bodyLarge)
            Text(status, style = MaterialTheme.typography.bodySmall, color = StatusUnknown)
        }
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

@Composable
private fun AutoBoostCard(
    state: DashboardUiState,
    onToggle: (Boolean) -> Unit,
) {
    val boost = state.boostState
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("Auto-Boost Phone", style = MaterialTheme.typography.titleLarge)
                    Text(
                        "Warms TetraKernel in this app on launch and whenever you return.",
                        style = MaterialTheme.typography.bodySmall,
                        color = StatusUnknown,
                    )
                }
                Switch(
                    checked = state.autoBoostEnabled,
                    onCheckedChange = onToggle,
                )
            }

            Text(
                when {
                    boost == null -> "Starting warmup…"
                    boost.pausedReason != null -> boost.pausedReason
                    boost.kernelReady && !boost.killSwitch ->
                        "TetraKernel ${boost.kernelVersion} ready · ${boost.lastSummary}"
                    boost.killSwitch ->
                        "TetraKernel kill-switch active — local fallback remains available."
                    else ->
                        "Local fallback active — TetraKernel is not available in this build."
                },
                style = MaterialTheme.typography.bodySmall,
                color = if (boost?.pausedReason != null) StatusDegraded else StatusUnknown,
            )
            Text(
                "Honest Android limit: this warms the TetraMesh worker only. " +
                    "Boosting other apps requires root/Shizuku and is not performed.",
                style = MaterialTheme.typography.bodySmall,
                color = StatusUnknown,
            )
        }
    }
}

@Composable
private fun AutoBoostPcCard(
    state: DashboardUiState,
    onToggle: (Boolean) -> Unit,
) {
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("Auto-Boost PC", style = MaterialTheme.typography.titleLarge)
                    Text(
                        "Runs the fixed TetraKernel warmup + timing test on the connected desktop.",
                        style = MaterialTheme.typography.bodySmall,
                        color = StatusUnknown,
                    )
                }
                Switch(
                    checked = state.pcAutoBoostEnabled,
                    onCheckedChange = onToggle,
                )
            }

            val status = when {
                state.laptopBoostBusy -> "Boosting PC…"
                state.laptopBoostMessage != null -> state.laptopBoostMessage
                state.laptopReady -> "USB desktop tunnel ready"
                state.transport.usbTunnelPeer != null ->
                    "USB connected to ${state.transport.usbTunnelPeer}"
                else -> "Plug in USB to connect a PC"
            }
            Text(
                status,
                style = MaterialTheme.typography.bodySmall,
                color = if (state.laptopReady) StatusHealthy else StatusUnknown,
            )
            Text(
                "Honest Android limit: requires the TetraMesh desktop helper over USB/ADB. " +
                    "The phone cannot boost a PC on its own.",
                style = MaterialTheme.typography.bodySmall,
                color = StatusUnknown,
            )
        }
    }
}

@Composable
private fun ResourceFloorsCard(
    state: DashboardUiState,
    onFloorsChanged: (Int, Int) -> Unit,
) {
    val boost = state.boostState
    var batteryFloor by remember(boost?.autoBatteryFloorPct) {
        mutableStateOf(boost?.autoBatteryFloorPct ?: BoostManager.DEFAULT_BATTERY_FLOOR_PCT)
    }
    var memoryCeiling by remember(boost?.autoMemoryCeilingPct) {
        mutableStateOf(boost?.autoMemoryCeilingPct ?: BoostManager.DEFAULT_MEMORY_CEILING_PCT)
    }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Resource floors (Auto-Boost)", style = MaterialTheme.typography.titleMedium)
            Text(
                "Pauses Auto-Boost below these levels. Native job guards still enforce their own limits.",
                style = MaterialTheme.typography.bodySmall,
                color = StatusUnknown,
            )
            Text("Battery floor: $batteryFloor%", style = MaterialTheme.typography.bodyMedium)
            Slider(
                value = batteryFloor.toFloat(),
                onValueChange = { batteryFloor = it.toInt() },
                onValueChangeFinished = { onFloorsChanged(batteryFloor, memoryCeiling) },
                valueRange = 5f..50f,
            )
            Text("Memory ceiling: $memoryCeiling%", style = MaterialTheme.typography.bodyMedium)
            Slider(
                value = memoryCeiling.toFloat(),
                onValueChange = { memoryCeiling = it.toInt() },
                onValueChangeFinished = { onFloorsChanged(batteryFloor, memoryCeiling) },
                valueRange = 50f..95f,
            )
        }
    }
}

@Composable
private fun JobsCard(
    state: DashboardUiState,
    onSubmit: (String, String) -> Unit,
) {
    var operation by remember { mutableStateOf("sha256") }
    var input by remember { mutableStateOf("hello") }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Run a job", style = MaterialTheme.typography.titleMedium)
            Text(
                "Runs one allowlisted operation on this phone. Enter plain text input.",
                style = MaterialTheme.typography.bodySmall,
                color = StatusUnknown,
            )
            OutlinedTextField(
                value = operation,
                onValueChange = { operation = it },
                label = { Text("Operation (sha256, blake3, zlib_compress…)") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = input,
                onValueChange = { input = it },
                label = { Text("Text input") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                Button(
                    enabled = state.isInitialized && !state.submitting && operation.isNotBlank(),
                    onClick = { onSubmit(operation.trim(), input) },
                ) {
                    Text(if (state.submitting) "Running…" else "Run job")
                }
                if (state.submitting) {
                    Spacer(Modifier.width(12.dp))
                    CircularProgressIndicator()
                }
            }
            if (!state.isInitialized) {
                Text("Worker is still starting", color = StatusUnknown)
            }
            LastSubmissionSummary(state.lastSubmission)
        }
    }
}

@Composable
private fun LastSubmissionSummary(outcome: SubmitOutcome?) {
    if (outcome == null) return
    when (outcome) {
        is SubmitOutcome.Completed -> {
            RowValue("Status", "Completed", color = StatusHealthy)
            RowValue("Execution time", "${outcome.executionTimeMs} ms")
            RowValue("Output size", "${outcome.outputSizeBytes} bytes")
            RowValue("Checksum", outcome.checksumHex.take(16) + "…")
        }
        is SubmitOutcome.Rejected -> {
            RowValue("Status", "Rejected", color = StatusDegraded)
            RowValue("Reason", outcome.reason)
        }
        is SubmitOutcome.UnknownOperation -> {
            RowValue("Status", "Not supported", color = StatusDegraded)
            RowValue("Reason", outcome.reason)
        }
        is SubmitOutcome.Error -> {
            RowValue("Status", "Error", color = StatusDegraded)
            RowValue("Reason", outcome.reason)
        }
    }
}

@Composable
private fun PairingCard(
    state: DashboardUiState,
    onRefresh: () -> Unit,
    onScanQr: () -> Unit,
    onPairKey: (String) -> Unit,
    onAcceptUsb: () -> Unit,
) {
    var keyInput by remember { mutableStateOf("") }
    val context = LocalContext.current
    val qrBitmap = remember(state.pairingQr) {
        state.pairingQr?.let { QrUtil.encode(it, 1024) }
    }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Pair with desktop", style = MaterialTheme.typography.titleMedium)
            Text(
                "Show this QR on the desktop, or scan the desktop QR / paste its pairing key.",
                style = MaterialTheme.typography.bodySmall,
                color = StatusUnknown,
            )

            if (qrBitmap != null) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.Center,
                ) {
                    Image(
                        bitmap = qrBitmap.asImageBitmap(),
                        contentDescription = "TetraMesh pairing QR code",
                        modifier = Modifier.size(220.dp),
                    )
                }
            } else {
                Text("Pairing QR not ready yet", color = StatusUnknown)
            }

            RowValue("Endpoint (IP:port)", state.endpoint)
            RowValue("Device id", state.pairingDeviceId ?: state.status?.deviceId ?: "Unknown")
            RowValue("Fingerprint", state.pairingFingerprint ?: "Unknown")
            RowValue(
                "USB",
                if (state.usbConnected) "Cable detected" else "Plug in cable",
                color = if (state.usbConnected) StatusHealthy else StatusUnknown,
            )
            state.pairingMessage?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = StatusHealthy)
            }

            if (state.usbConnected && !state.usbPromptAccepted) {
                Button(onClick = onAcceptUsb, modifier = Modifier.fillMaxWidth()) {
                    Text("Set up Wi-Fi + Bluetooth for USB")
                }
            }

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = onScanQr) { Text("Scan desktop QR") }
                Button(onClick = onRefresh) { Text("Refresh QR") }
                Button(
                    onClick = {
                        val key = state.pairingKey ?: state.pairingQr
                        if (!key.isNullOrBlank()) {
                            val clipboard =
                                context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                            clipboard?.setPrimaryClip(
                                ClipData.newPlainText("TetraMesh pairing key", key)
                            )
                            Toast.makeText(context, "Pairing key copied", Toast.LENGTH_SHORT).show()
                        }
                    },
                    enabled = !state.pairingKey.isNullOrBlank(),
                ) { Text("Copy key") }
            }
            Text(
                "Desktop: choose Pair & Connect and paste this phone's key + endpoint IP:port (or scan the QR).",
                style = MaterialTheme.typography.bodySmall,
                color = StatusUnknown,
            )

            OutlinedTextField(
                value = keyInput,
                onValueChange = { keyInput = it },
                label = { Text("Paste desktop pairing key (tm1:…) or QR payload") },
                singleLine = false,
                modifier = Modifier.fillMaxWidth(),
            )
            Button(
                onClick = { onPairKey(keyInput); keyInput = "" },
                enabled = keyInput.isNotBlank(),
            ) { Text("Pair from key") }
        }
    }
}

@Composable
private fun WarmupBenchmarkCard(
    state: DashboardUiState,
    onRunBenchmark: () -> Unit,
) {
    val boost = state.boostState
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Warmup / transform timing", style = MaterialTheme.typography.titleMedium)
            Text(
                "Measures TetraKernel arena warmup/transform timing before and after warmup. " +
                    "This is a local warmup timing test, not a distributed compute benchmark.",
                style = MaterialTheme.typography.bodySmall,
                color = StatusUnknown,
            )
            Button(
                onClick = onRunBenchmark,
                enabled = boost?.kernelReady == true && boost.killSwitch != true && !state.boostBusy,
            ) {
                Text(if (state.boostBusy) "Measuring…" else "Run warmup timing test")
            }
            boost?.benchmarkSummary?.let {
                Text(it, style = MaterialTheme.typography.bodySmall)
            }
            boost?.benchmarkBeforeMs?.let {
                RowValue(
                    "Before / After",
                    "%.2f ms → %.2f ms".format(it, boost.benchmarkAfterMs ?: 0.0),
                )
            }
            boost?.benchmarkSpeedup?.let {
                RowValue(
                    "Timing ratio",
                    "%.2fx".format(it),
                    color = if (it < 1.0) StatusDegraded else StatusHealthy,
                )
            }
            if (state.benchmarkSlower) {
                Text(
                    "This run was slower than the baseline — not a speedup. " +
                        "Thermal state and background load affect timing.",
                    style = MaterialTheme.typography.bodySmall,
                    color = StatusDegraded,
                )
            }
        }
    }
}

@Composable
private fun LaptopBoostCard(
    state: DashboardUiState,
    onBoostLaptop: () -> Unit,
) {
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Boost connected laptop", style = MaterialTheme.typography.titleMedium)
            if (state.isConnected) {
                RowValue(
                    "Laptop",
                    state.connectedPeerDisplayName ?: "Connected peer",
                    color = StatusHealthy,
                )
                RowValue(
                    "USB control tunnel",
                    if (state.laptopReady) "ready" else "waiting for desktop token",
                    color = if (state.laptopReady) StatusHealthy else StatusUnknown,
                )
            } else {
                Text(
                    "Connect to your laptop over USB to run its fixed TetraKernel warmup.",
                    style = MaterialTheme.typography.bodySmall,
                    color = StatusUnknown,
                )
            }
            Button(
                onClick = onBoostLaptop,
                enabled = state.isConnected && state.laptopReady && !state.laptopBoostBusy,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(
                    if (state.laptopBoostBusy) "Boosting laptop…"
                    else "Boost laptop + timing test"
                )
            }
            state.laptopBoostMessage?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = StatusHealthy)
            }
        }
    }
}

@Composable
private fun AdvancedStatusCard(status: WorkerStatus?) {
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Text("Worker status", style = MaterialTheme.typography.titleMedium)
            if (status == null) {
                Text("Unknown — worker has not reported yet", color = StatusUnknown)
                return@Column
            }
            RowValue("Device", status.deviceId.ifBlank { "Unknown" })
            RowValue("Phase", "${status.phaseName} (${status.phase})")
            RowValue("Battery", status.batteryPct?.let { "$it%" } ?: "Unknown")
            RowValue("Thermal", status.thermalState)
            RowValue(
                "Memory used",
                status.memoryUsedRatio?.let { "%.0f%%".format(it * 100) } ?: "Unknown",
            )
            RowValue("Jobs completed", status.jobsCompleted.toString(), color = StatusHealthy)
            RowValue("Jobs failed", status.jobsFailed.toString())
            RowValue("Jobs rejected", status.jobsRejected.toString(), color = StatusDegraded)
            status.lastError?.let { RowValue("Last notice", it, color = StatusUnknown) }
        }
    }
}

@Composable
private fun RowValue(label: String, value: String, color: Color? = null) {
    Row(modifier = Modifier.fillMaxWidth()) {
        Text(label, modifier = Modifier.width(140.dp), style = MaterialTheme.typography.bodyMedium)
        Text(
            value,
            style = MaterialTheme.typography.bodyMedium,
            color = color ?: MaterialTheme.colorScheme.onSurface,
        )
    }
}
