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
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import com.romainlabs.tetramesh.QrUtil
import com.romainlabs.tetramesh.SubmitOutcome
import com.romainlabs.tetramesh.WorkerStatus
import com.romainlabs.tetramesh.ui.theme.StatusDegraded
import com.romainlabs.tetramesh.ui.theme.StatusHealthy
import com.romainlabs.tetramesh.ui.theme.StatusSuspend
import com.romainlabs.tetramesh.ui.theme.StatusUnknown

/**
 * TetraMesh × TetraKernel worker dashboard.
 *
 * Pairing is bidirectional-friendly: this device displays its own QR/key/IP,
 * can scan/paste the desktop pairing payload, and accepts the USB prompt to
 * automatically set up Wi-Fi + Bluetooth. All displayed values come from real
 * native/Android state; unknown values render as "Unknown" (Section 26.2).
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
    ) { viewModel.acceptUsbSetup() }

    Scaffold(
        topBar = { TopAppBar(title = { Text("TetraMesh × TetraKernel") }) },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(16.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            state.error?.let {
                Text(
                    text = "Error: $it",
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodyMedium,
                )
            }

            ConnectionBanner(
                state = state,
                onRename = { viewModel.renamePeer(it) },
            )

            LaptopBoostCard(
                state = state,
                onBoostLaptop = { viewModel.boostLaptop() },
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
                onAcceptUsb = {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                        btPermissionLauncher.launch(
                            arrayOf(
                                Manifest.permission.BLUETOOTH_SCAN,
                                Manifest.permission.BLUETOOTH_CONNECT,
                                Manifest.permission.BLUETOOTH_ADVERTISE,
                            )
                        )
                    } else {
                        viewModel.acceptUsbSetup()
                    }
                },
            )

            BoostCard(
                state = state,
                onToggleBoost = { viewModel.toggleBoost() },
                onToggleAuto = { viewModel.toggleAutoBoost() },
                onBoostNow = { viewModel.boostNow() },
                onRunBenchmark = { viewModel.runBenchmark() },
                onToggleTarget = { viewModel.toggleTarget(it) },
                onLaunchTarget = { viewModel.launchTarget(it) },
                onSelectAllApps = { viewModel.selectAllApps() },
                onClearApps = { viewModel.clearSelectedApps() },
                onToggleProfile = { viewModel.toggleProfile(it) },
                onSelectAllProfiles = { viewModel.selectAllProfiles() },
                onClearProfiles = { viewModel.clearProfiles() },
            )

            StatusCard(state.status)
            JobSubmissionCard(enabled = state.isInitialized, submitting = state.submitting) { op, input ->
                viewModel.submitJob(op, input)
            }
            LastSubmissionCard(state.lastSubmission)

            Button(onClick = { viewModel.refresh() }) {
                Text("Refresh status")
            }
        }
    }
}

@Composable
private fun ConnectionBanner(
    state: DashboardUiState,
    onRename: (String) -> Unit,
) {
    var renameInput by remember(state.connectedPeerDisplayName) {
        mutableStateOf(state.connectedPeerDisplayName ?: "")
    }
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(
            containerColor = if (state.isConnected) Color(0xFF0B3B2A) else MaterialTheme.colorScheme.surfaceVariant
        ),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (state.isConnected) {
                Text(
                    "Connected to ${state.connectedPeerDisplayName}",
                    style = MaterialTheme.typography.titleMedium,
                    color = StatusHealthy,
                )
                Text(
                    "Transport: ${state.connectedPeerTransport ?: "unknown"} · Device id: ${state.connectedPeerId}",
                    style = MaterialTheme.typography.bodySmall,
                    color = StatusUnknown,
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    OutlinedTextField(
                        value = renameInput,
                        onValueChange = { renameInput = it },
                        label = { Text("Rename connected device") },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    Button(
                        onClick = { onRename(renameInput) },
                        enabled = renameInput.isNotBlank(),
                    ) { Text("Rename") }
                }
            } else {
                Text(
                    "Not connected",
                    style = MaterialTheme.typography.titleMedium,
                    color = StatusUnknown,
                )
                Text(
                    "USB auto-connect runs in the background. You can also scan the desktop QR or paste its pairing key + IP.",
                    style = MaterialTheme.typography.bodySmall,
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
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Boost Connected Laptop", style = MaterialTheme.typography.titleMedium)
            if (state.isConnected) {
                RowValue(
                    "Laptop",
                    state.connectedPeerDisplayName ?: "Connected peer",
                    color = StatusHealthy,
                )
                RowValue(
                    "USB control tunnel",
                    if (state.laptopReady) "ready — laptop boost + benchmark available"
                    else "waiting for laptop control token (keep USB connected)",
                    color = if (state.laptopReady) StatusHealthy else StatusUnknown,
                )
            } else {
                Text(
                    "Connect to your laptop over USB to boost its TetraKernel from this phone.",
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
                    else "Boost Laptop + Benchmark"
                )
            }
            Text(
                "Runs the fixed allowlisted TetraKernel warmup and a 1 MiB before/after benchmark on the laptop — no arbitrary commands.",
                style = MaterialTheme.typography.bodySmall,
            )
            state.laptopBoostMessage?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = StatusHealthy)
            }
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
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Auto-Connect & Pairing", style = MaterialTheme.typography.titleMedium)
            Text(
                "USB is automatic (ADB forward). Wi-Fi/Bluetooth: show this QR, or enter the key + IP on the other device.",
                style = MaterialTheme.typography.bodySmall,
            )

            if (qrBitmap != null) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.Center,
                ) {
                    Image(
                        bitmap = qrBitmap.asImageBitmap(),
                        contentDescription = "TetraMesh pairing QR code",
                        modifier = Modifier.size(300.dp),
                    )
                }
            } else {
                Text("Pairing QR not ready yet", color = StatusDegraded)
            }

            RowValue("Endpoint (IP:port)", state.endpoint)
            RowValue("Listener", state.listenerAddress ?: "starting…")
            RowValue("Device id", state.pairingDeviceId ?: state.status?.deviceId ?: "Unknown")
            RowValue("Certificate fingerprint", state.pairingFingerprint ?: "Unknown")
            RowValue(
                "USB prompt",
                if (state.usbConnected) "USB detected — ready to auto-connect" else "Waiting for USB",
                color = if (state.usbConnected) StatusHealthy else StatusUnknown,
            )
            RowValue(
                "Wi-Fi / Bluetooth setup",
                if (state.wifiBluetoothSetup) state.bluetoothStatus else "Not accepted yet",
                color = if (state.wifiBluetoothSetup) StatusHealthy else StatusUnknown,
            )
            state.pairingMessage?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = StatusDegraded)
            }

            if (state.usbConnected && !state.usbPromptAccepted) {
                Button(onClick = onAcceptUsb, modifier = Modifier.fillMaxWidth()) {
                    Text("Accept USB prompt — set up Wi-Fi + Bluetooth automatically")
                }
            }

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = onScanQr) { Text("Scan Desktop QR") }
                Button(onClick = onRefresh) { Text("Refresh QR") }
                Button(
                    onClick = {
                        val key = state.pairingKey ?: state.pairingQr
                        if (!key.isNullOrBlank()) {
                            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                            clipboard?.setPrimaryClip(ClipData.newPlainText("TetraMesh pairing key", key))
                            Toast.makeText(context, "Pairing key copied", Toast.LENGTH_SHORT).show()
                        }
                    },
                    enabled = !state.pairingKey.isNullOrBlank(),
                ) { Text("Copy key") }
            }
            Text(
                "On the desktop choose Pair & Connect and paste this device's key + endpoint IP:port (or scan the QR).",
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
private fun BoostCard(
    state: DashboardUiState,
    onToggleBoost: () -> Unit,
    onToggleAuto: () -> Unit,
    onBoostNow: () -> Unit,
    onRunBenchmark: () -> Unit,
    onToggleTarget: (String) -> Unit,
    onLaunchTarget: (String) -> Unit,
    onSelectAllApps: () -> Unit,
    onClearApps: () -> Unit,
    onToggleProfile: (String) -> Unit,
    onSelectAllProfiles: () -> Unit,
    onClearProfiles: () -> Unit,
) {
    val boost = state.boostState
    var showTargets by remember { mutableStateOf(false) }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("TetraKernel Boost", style = MaterialTheme.typography.titleMedium)
            if (boost == null) {
                Text("Reading TetraKernel status…")
            } else {
                RowValue(
                    "TetraKernel",
                    if (boost.kernelReady) "v${boost.kernelVersion} loaded" else "unavailable (Rust fallback)",
                    color = if (boost.kernelReady && !boost.killSwitch) StatusHealthy else StatusDegraded,
                )
                RowValue(
                    "Kill-switch",
                    if (boost.killSwitch) "ACTIVE" else "inactive",
                    color = if (boost.killSwitch) StatusSuspend else StatusHealthy,
                )
                RowValue("Last boost", boost.lastSummary)
                RowValue("Boosted target", boost.boostedTarget ?: "none")

                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Boost enabled", modifier = Modifier.width(160.dp))
                    Switch(checked = boost.enabled, onCheckedChange = { onToggleBoost() })
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Autopilot (auto-boost)", modifier = Modifier.width(160.dp))
                    Switch(checked = boost.autoMode, onCheckedChange = { onToggleAuto() })
                }
                Text(
                    "Autopilot automatically warms TetraKernel for the worker process and selected workload profiles " +
                        "(AI preprocessing, hashing, compression, matrices). Cross-process injection requires root/Shizuku and is not performed.",
                    style = MaterialTheme.typography.bodySmall,
                )

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = onBoostNow) { Text("Boost now") }
                    Button(onClick = onRunBenchmark) { Text("Benchmark before/after") }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { showTargets = !showTargets }) {
                        Text(
                            if (showTargets) "Hide boost targets"
                            else "Boost targets (${state.selectedPackages.size} apps · ${state.selectedProfiles.size} profiles)"
                        )
                    }
                }

                RowValue("Benchmark", boost.benchmarkSummary)
                boost.benchmarkBeforeMs?.let {
                    RowValue("Before / After", "%.2f ms → %.2f ms".format(it, boost.benchmarkAfterMs ?: 0.0))
                }
                boost.benchmarkSpeedup?.let {
                    RowValue("Benchmark speedup", "%.2fx".format(it), color = StatusHealthy)
                }
            }
            state.boostMessage?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = StatusHealthy)
            }

            if (showTargets) {
                Text(
                    "Boost targets — applications, processes, all or autopilot",
                    style = MaterialTheme.typography.titleSmall,
                )
                Text(
                    "Select all applications or pick individual apps and process/workload profiles. " +
                        "Autopilot applies the selected profiles automatically; tap Boost next to an app to launch it boosted.",
                    style = MaterialTheme.typography.bodySmall,
                )

                Text(
                    "Processes & workload profiles (autopilot targets)",
                    style = MaterialTheme.typography.titleSmall,
                )
                if (state.runningProcesses.isNotEmpty()) {
                    Text(
                        "Accessible running processes: " +
                            state.runningProcesses.joinToString(", ") { "${it.processName} (${it.pid})" },
                        style = MaterialTheme.typography.bodySmall,
                        color = StatusUnknown,
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = onSelectAllProfiles) {
                        Text("Select all profiles (${state.availableProfiles.size})")
                    }
                    TextButton(onClick = onClearProfiles) { Text("Clear") }
                }
                Text(
                    "${state.selectedProfiles.size} of ${state.availableProfiles.size} process/workload profiles selected",
                    style = MaterialTheme.typography.bodySmall,
                    color = StatusHealthy,
                )
                state.availableProfiles.forEach { profile ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Checkbox(
                            checked = state.selectedProfiles.contains(profile.id),
                            onCheckedChange = { onToggleProfile(profile.id) },
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(profile.label, style = MaterialTheme.typography.bodyMedium)
                            Text(
                                profile.description,
                                style = MaterialTheme.typography.bodySmall,
                                color = StatusUnknown,
                            )
                        }
                    }
                }

                Text(
                    "Applications",
                    style = MaterialTheme.typography.titleSmall,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = onSelectAllApps) {
                        Text("Select all applications (${state.availableApps.size})")
                    }
                    TextButton(onClick = onClearApps) { Text("Clear") }
                }
                Text(
                    "${state.selectedPackages.size} of ${state.availableApps.size} applications selected",
                    style = MaterialTheme.typography.bodySmall,
                    color = StatusHealthy,
                )
                if (state.availableApps.isEmpty()) {
                    Text("No launchable apps found", color = StatusUnknown)
                } else {
                    state.availableApps.take(200).forEach { app ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(
                                checked = state.selectedPackages.contains(app.packageName),
                                onCheckedChange = { onToggleTarget(app.packageName) },
                            )
                            Column(modifier = Modifier.weight(1f)) {
                                Text(app.label, style = MaterialTheme.typography.bodyMedium)
                                Text(
                                    app.packageName,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = StatusUnknown,
                                    fontFamily = FontFamily.Monospace,
                                )
                            }
                            TextButton(onClick = { onLaunchTarget(app.packageName) }) {
                                Text("Boost")
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun StatusCard(status: WorkerStatus?) {
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text("Worker status", style = MaterialTheme.typography.titleMedium)
            if (status == null) {
                Text("Unknown — native worker has not reported yet", color = StatusUnknown)
                return@Column
            }
            RowValue("Initialized", status.initialized.toString())
            RowValue("Device", status.deviceId.ifBlank { "Unknown" })
            RowValue("Phase", "${status.phaseName} (${status.phase})")
            RowValue(
                "Battery",
                status.batteryPct?.let { "$it%" } ?: "Unknown",
            )
            RowValue("Thermal", status.thermalState)
            RowValue(
                "Memory used",
                status.memoryUsedRatio?.let { "%.0f%%".format(it * 100) } ?: "Unknown",
            )
            RowValue("Shizuku", "${status.shizukuMode} (${status.shizukuLifecycle})")
            RowValue("Jobs submitted", status.jobsSubmitted.toString())
            RowValue("Completed", status.jobsCompleted.toString(), color = StatusHealthy)
            RowValue("Failed", status.jobsFailed.toString())
            RowValue("Rejected", status.jobsRejected.toString(), color = StatusDegraded)
            status.lastError?.let { RowValue("Last error", it, color = StatusDegraded) }
        }
    }
}

@Composable
private fun JobSubmissionCard(
    enabled: Boolean,
    submitting: Boolean,
    onSubmit: (String, String) -> Unit,
) {
    var operation by remember { mutableStateOf("sha256") }
    var input by remember { mutableStateOf("aGVsbG8=") }

    Card(modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Submit a job", style = MaterialTheme.typography.titleMedium)
            Text(
                "Operations are restricted to the compiled-in allowlist (ADR-008).",
                style = MaterialTheme.typography.bodySmall,
            )
            OutlinedTextField(
                value = operation,
                onValueChange = { operation = it },
                label = { Text("Operation") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = input,
                onValueChange = { input = it },
                label = { Text("Input (base64)") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                Button(
                    enabled = enabled && !submitting,
                    onClick = { onSubmit(operation, input) },
                ) {
                    Text(if (submitting) "Submitting…" else "Submit")
                }
                if (submitting) {
                    Spacer(Modifier.width(12.dp))
                    CircularProgressIndicator()
                }
            }
            if (!enabled) {
                Text("Worker not initialized", color = StatusDegraded)
            }
        }
    }
}

@Composable
private fun LastSubmissionCard(outcome: SubmitOutcome?) {
    if (outcome == null) return
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text("Last result", style = MaterialTheme.typography.titleMedium)
            when (outcome) {
                is SubmitOutcome.Completed -> {
                    RowValue("Status", "Completed", color = StatusHealthy)
                    RowValue("Job id", outcome.jobId)
                    RowValue("Execution time", "${outcome.executionTimeMs} ms")
                    RowValue("Output size", "${outcome.outputSizeBytes} bytes")
                    RowValue("Checksum (BLAKE3)", outcome.checksumHex.take(16) + "…")
                }
                is SubmitOutcome.Rejected -> {
                    RowValue("Status", "Rejected", color = StatusDegraded)
                    RowValue("Reason", outcome.reason)
                }
                is SubmitOutcome.UnknownOperation -> {
                    RowValue("Status", "Rejected (not allowlisted)", color = StatusDegraded)
                    RowValue("Reason", outcome.reason)
                }
                is SubmitOutcome.Error -> {
                    RowValue("Status", "Error", color = StatusDegraded)
                    RowValue("Reason", outcome.reason)
                }
            }
        }
    }
}

@Composable
private fun RowValue(label: String, value: String, color: androidx.compose.ui.graphics.Color? = null) {
    Row(modifier = Modifier.fillMaxWidth()) {
        Text(label, modifier = Modifier.width(160.dp), style = MaterialTheme.typography.bodyMedium)
        Text(
            value,
            style = MaterialTheme.typography.bodyMedium,
            color = color ?: MaterialTheme.colorScheme.onSurface,
        )
    }
}
