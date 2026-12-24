package com.romainlabs.tetramesh.ui.dashboard

import android.app.Application
import android.util.Base64
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.romainlabs.tetramesh.BluetoothSetupManager
import com.romainlabs.tetramesh.BoostManager
import com.romainlabs.tetramesh.JobRequest
import com.romainlabs.tetramesh.LaptopBoostManager
import com.romainlabs.tetramesh.PairingManager
import com.romainlabs.tetramesh.Promise
import com.romainlabs.tetramesh.SubmitOutcome
import com.romainlabs.tetramesh.TetraMeshBridge
import com.romainlabs.tetramesh.TransportController
import com.romainlabs.tetramesh.TransportUiState
import com.romainlabs.tetramesh.WorkerRuntime
import com.romainlabs.tetramesh.WorkerStatus
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Lifecycle-aware state holder for the TetraMesh × TetraKernel dashboard.
 * All native/JNI and network calls are dispatched onto [Dispatchers.IO].
 */
class DashboardViewModel(app: Application) : AndroidViewModel(app) {

    private val _state = MutableStateFlow(DashboardUiState())
    val state: StateFlow<DashboardUiState> = _state.asStateFlow()
    private val transportController = TransportController(app)

    init {
        transportController.start {
            viewModelScope.launch { refreshTransportInternal() }
        }
        refresh()
        // Keep transport, connection, and boost state live without requiring
        // the user to tap Refresh.
        viewModelScope.launch {
            while (isActive) {
                delay(2000)
                refreshPairingInternal()
                refreshTransportInternal()
                refreshBoostInternal()
            }
        }
    }

    override fun onCleared() {
        transportController.stop()
        super.onCleared()
    }

    fun refresh() {
        viewModelScope.launch {
            val status = withContext(Dispatchers.IO) { TetraMeshBridge.getStatus() }
            when (status) {
                is Promise.Resolved -> _state.update { it.copy(status = status.value, error = null) }
                is Promise.Rejected -> _state.update {
                    it.copy(error = status.error.message ?: "native getStatus failed")
                }
            }
            refreshPairingInternal()
            refreshTransportInternal()
            refreshBoostInternal()
        }
    }

    private suspend fun refreshTransportInternal() {
        val app = getApplication<Application>()
        val snapshot = withContext(Dispatchers.IO) {
            val state = transportController.snapshot()
            if (state.bluetoothEnabled && state.bluetoothPermissionGranted) {
                if (!BluetoothSetupManager.isRunning()) {
                    BluetoothSetupManager.start(app)
                }
            } else if (BluetoothSetupManager.isRunning()) {
                BluetoothSetupManager.stop()
            }
            state
        }
        _state.update { it.copy(transport = snapshot) }
    }

    fun toggleWifi(enable: Boolean) {
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) { transportController.toggleWifi(enable) }
            _state.update { it.copy(transportMessage = result.message) }
            refreshTransportInternal()
        }
    }

    fun toggleBluetooth(enable: Boolean) {
        viewModelScope.launch {
            val app = getApplication<Application>()
            if (!TransportController.hasBluetoothPermissions(app)) {
                _state.update {
                    it.copy(
                        pendingBluetoothEnable = enable,
                        bluetoothPermissionPending = true,
                        transportMessage = "Allow Nearby devices to control Bluetooth",
                    )
                }
                return@launch
            }
            val result = withContext(Dispatchers.IO) { transportController.toggleBluetooth(enable) }
            _state.update {
                it.copy(
                    transportMessage = result.message,
                    pendingBluetoothEnable = enable,
                    bluetoothPermissionPending = result.needsBluetoothPermission,
                )
            }
            refreshTransportInternal()
        }
    }

    fun onBluetoothPermissionResult() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            val pending = _state.value.pendingBluetoothEnable
            _state.update { it.copy(bluetoothPermissionPending = false) }
            if (TransportController.hasBluetoothPermissions(app)) {
                toggleBluetooth(pending)
            } else {
                withContext(Dispatchers.IO) { transportController.openAppSettings() }
                _state.update {
                    it.copy(
                        transportMessage =
                            "Bluetooth permission denied — enable Nearby devices in app settings",
                    )
                }
            }
        }
    }

    fun openUsbSettings() {
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) { transportController.openUsbSettings() }
            _state.update { it.copy(transportMessage = result.message) }
        }
    }

    fun clearTransportMessage() {
        _state.update { it.copy(transportMessage = null) }
    }

    fun setAutoBoostPhone(enabled: Boolean) {
        viewModelScope.launch {
            val app = getApplication<Application>()
            _state.update { it.copy(boostBusy = true) }
            val boost = withContext(Dispatchers.IO) { BoostManager.setAutoBoost(app, enabled) }
            _state.update {
                it.copy(
                    boostState = boost,
                    boostBusy = false,
                    boostMessage = boost.lastSummary,
                )
            }
            refreshPairingInternal()
        }
    }

    fun onAppForeground() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            val current = _state.value.boostState
            val autoOn = current?.let { it.enabled && it.autoMode } ?: true
            if (autoOn) {
                _state.update { it.copy(boostBusy = true) }
                val boost = withContext(Dispatchers.IO) { BoostManager.autoTick(app) }
                _state.update {
                    it.copy(
                        boostState = boost,
                        boostBusy = false,
                        boostMessage = boost.lastSummary,
                    )
                }
            }
            refreshTransportInternal()
            if (_state.value.pcAutoBoostEnabled) {
                _state.update { it.copy(laptopBoostBusy = true) }
                val pcResult = withContext(Dispatchers.IO) { LaptopBoostManager.autoTick(app) }
                _state.update {
                    it.copy(
                        laptopBoostBusy = false,
                        laptopBoostMessage = pcResult?.summary ?: it.laptopBoostMessage,
                    )
                }
            }
        }
    }

    fun setAutoBoostPc(enabled: Boolean) {
        viewModelScope.launch {
            val app = getApplication<Application>()
            withContext(Dispatchers.IO) { LaptopBoostManager.setAutoEnabled(app, enabled) }
            _state.update {
                it.copy(
                    pcAutoBoostEnabled = enabled,
                    laptopBoostMessage = if (enabled) "Auto-Boost PC enabled" else "Auto-Boost PC off",
                )
            }
            if (enabled) {
                val result = withContext(Dispatchers.IO) { LaptopBoostManager.autoTick(app) }
                if (result != null) {
                    _state.update { it.copy(laptopBoostMessage = result.summary) }
                }
            }
        }
    }

    fun setAutoFloors(batteryFloorPct: Int, memoryCeilingPct: Int) {
        viewModelScope.launch {
            val app = getApplication<Application>()
            withContext(Dispatchers.IO) {
                BoostManager.setAutoFloors(app, batteryFloorPct, memoryCeilingPct)
            }
            refreshBoostInternal()
        }
    }

    fun refreshPairing() {
        viewModelScope.launch { refreshPairingInternal() }
    }

    private suspend fun refreshPairingInternal() {
        val app = getApplication<Application>()
        val snapshot = withContext(Dispatchers.IO) {
            if (WorkerRuntime.listenerAddress == null) {
                PairingManager.startAutoListener(app)
            } else {
                PairingManager.refreshPairingPayload()
            }
            PairingSnapshot(
                qr = WorkerRuntime.pairingQr,
                key = WorkerRuntime.pairingKey,
                fingerprint = WorkerRuntime.pairingFingerprint,
                deviceId = WorkerRuntime.pairingDeviceId,
                listenerAddress = WorkerRuntime.listenerAddress,
                localIp = WorkerRuntime.localIp,
                usbConnected = WorkerRuntime.usbConnected,
                wifiBluetoothSetup = WorkerRuntime.wifiBluetoothSetup,
                bluetoothStatus = WorkerRuntime.bluetoothStatus,
                connectedPeerId = WorkerRuntime.connectedPeerId,
                connectedPeerName = WorkerRuntime.connectedPeerName,
                connectedPeerAlias = WorkerRuntime.connectedPeerAlias,
                connectedPeerTransport = WorkerRuntime.connectedPeerTransport,
                laptopReady = !WorkerRuntime.laptopControlToken.isNullOrBlank(),
                pcAutoBoostEnabled = LaptopBoostManager.isAutoEnabled(app),
                error = WorkerRuntime.lastPairingError,
            )
        }
        _state.update {
            it.copy(
                pairingQr = snapshot.qr,
                pairingKey = snapshot.key,
                pairingFingerprint = snapshot.fingerprint,
                pairingDeviceId = snapshot.deviceId,
                listenerAddress = snapshot.listenerAddress,
                localIp = snapshot.localIp,
                usbConnected = snapshot.usbConnected,
                wifiBluetoothSetup = snapshot.wifiBluetoothSetup,
                bluetoothStatus = snapshot.bluetoothStatus,
                connectedPeerId = snapshot.connectedPeerId,
                connectedPeerName = snapshot.connectedPeerName,
                connectedPeerAlias = snapshot.connectedPeerAlias,
                connectedPeerTransport = snapshot.connectedPeerTransport,
                laptopReady = snapshot.laptopReady,
                pcAutoBoostEnabled = snapshot.pcAutoBoostEnabled,
                pairingMessage = snapshot.error ?: it.pairingMessage,
            )
        }
    }

    fun renamePeer(newName: String) {
        val trimmed = newName.trim()
        if (trimmed.isEmpty()) return
        viewModelScope.launch {
            val app = getApplication<Application>()
            withContext(Dispatchers.IO) { PairingManager.setPeerAlias(app, trimmed) }
            _state.update {
                it.copy(
                    connectedPeerAlias = trimmed,
                    pairingMessage = "Renamed connected device to $trimmed",
                )
            }
            refreshPairingInternal()
        }
    }

    private suspend fun refreshBoostInternal() {
        val app = getApplication<Application>()
        val snapshot = withContext(Dispatchers.IO) {
            BoostSnapshot(
                boost = BoostManager.state(app),
                apps = BoostManager.availableApps(app),
                profiles = BoostManager.availableProfiles(),
                processes = BoostManager.runningProcesses(app),
            )
        }
        _state.update {
            it.copy(
                boostState = snapshot.boost,
                availableApps = snapshot.apps,
                availableProfiles = snapshot.profiles,
                runningProcesses = snapshot.processes,
                selectedPackages = snapshot.boost.selectedPackages,
                selectedProfiles = snapshot.boost.selectedProfiles,
            )
        }
    }

    fun refreshBoost() {
        viewModelScope.launch { refreshBoostInternal() }
    }

    fun pairWithQr(qr: String) {
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) { PairingManager.pairWithDesktopQr(qr) }
            _state.update {
                it.copy(
                    pairingMessage = result.fold(
                        { id ->
                            val display = WorkerRuntime.connectedPeerAlias
                                ?: WorkerRuntime.connectedPeerName
                                ?: WorkerRuntime.connectedPeerId
                                ?: id
                            "Connected to $display"
                        },
                        { e -> "Pairing failed: ${e.message}" },
                    )
                )
            }
            refreshPairingInternal()
        }
    }

    fun acceptUsbSetup() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            withContext(Dispatchers.IO) { PairingManager.acceptWifiBluetoothSetup(app) }
            _state.update {
                it.copy(
                    usbPromptAccepted = true,
                    wifiBluetoothSetup = true,
                    pairingMessage = "USB prompt accepted — Wi-Fi + Bluetooth setup started",
                )
            }
            refreshPairingInternal()
        }
    }

    fun toggleBoost() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            val current = _state.value.boostState?.enabled ?: true
            val next = !current
            val boost = withContext(Dispatchers.IO) {
                BoostManager.setEnabled(app, next)
                if (next) BoostManager.applyBoost(app) else BoostManager.state(app)
            }
            _state.update {
                it.copy(
                    boostState = boost,
                    boostMessage = if (next) "Boost enabled" else "Boost disabled",
                )
            }
        }
    }

    fun toggleAutoBoost() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            val current = _state.value.boostState?.autoMode ?: true
            val next = !current
            val boost = withContext(Dispatchers.IO) {
                BoostManager.setAutoMode(app, next)
                BoostManager.state(app)
            }
            _state.update {
                it.copy(
                    boostState = boost,
                    boostMessage = if (next) "Autopilot enabled" else "Autopilot disabled",
                )
            }
        }
    }

    fun boostNow() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            _state.update { it.copy(boostBusy = true) }
            val boost = withContext(Dispatchers.IO) { BoostManager.applyBoost(app) }
            _state.update {
                it.copy(
                    boostState = boost,
                    boostBusy = false,
                    boostMessage = boost.lastSummary,
                )
            }
        }
    }

    fun runBenchmark() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            _state.update { it.copy(boostBusy = true) }
            val boost = withContext(Dispatchers.IO) { BoostManager.runBenchmark(app) }
            _state.update {
                it.copy(
                    boostState = boost,
                    boostBusy = false,
                    boostMessage = boost.benchmarkSummary,
                )
            }
        }
    }

    fun selectAllApps() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            val all = _state.value.availableApps.map { it.packageName }.toSet()
            withContext(Dispatchers.IO) { BoostManager.setSelectedPackages(app, all) }
            _state.update {
                it.copy(
                    selectedPackages = all,
                    boostState = it.boostState?.copy(selectedPackages = all),
                    boostMessage = "Selected all ${all.size} applications for boost",
                )
            }
        }
    }

    fun clearSelectedApps() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            withContext(Dispatchers.IO) { BoostManager.setSelectedPackages(app, emptySet()) }
            _state.update {
                it.copy(
                    selectedPackages = emptySet(),
                    boostState = it.boostState?.copy(selectedPackages = emptySet()),
                    boostMessage = "Cleared application selection",
                )
            }
        }
    }

    fun toggleProfile(profileId: String) {
        viewModelScope.launch {
            val app = getApplication<Application>()
            val next = _state.value.selectedProfiles.toMutableSet()
            if (!next.add(profileId)) next.remove(profileId)
            withContext(Dispatchers.IO) { BoostManager.setSelectedProfiles(app, next) }
            _state.update {
                it.copy(
                    selectedProfiles = next,
                    boostState = it.boostState?.copy(selectedProfiles = next),
                    boostMessage = "${next.size} process/profile target(s) selected",
                )
            }
        }
    }

    fun selectAllProfiles() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            val all = _state.value.availableProfiles.map { it.id }.toSet()
            withContext(Dispatchers.IO) { BoostManager.setSelectedProfiles(app, all) }
            _state.update {
                it.copy(
                    selectedProfiles = all,
                    boostState = it.boostState?.copy(selectedProfiles = all),
                    boostMessage = "Selected all ${all.size} process/workload profiles",
                )
            }
        }
    }

    fun clearProfiles() {
        viewModelScope.launch {
            val app = getApplication<Application>()
            withContext(Dispatchers.IO) { BoostManager.setSelectedProfiles(app, emptySet()) }
            _state.update {
                it.copy(
                    selectedProfiles = emptySet(),
                    boostState = it.boostState?.copy(selectedProfiles = emptySet()),
                    boostMessage = "Cleared process/profile selection",
                )
            }
        }
    }

    fun boostLaptop() {
        viewModelScope.launch {
            _state.update {
                it.copy(
                    laptopBoostBusy = true,
                    laptopBoostMessage = "Boosting laptop TetraKernel + running benchmark…",
                )
            }
            val result = withContext(Dispatchers.IO) { LaptopBoostManager.boostLaptop() }
            _state.update {
                it.copy(
                    laptopBoostBusy = false,
                    laptopBoostMessage = result.summary,
                )
            }
        }
    }

    fun toggleTarget(packageName: String) {
        viewModelScope.launch {
            val app = getApplication<Application>()
            val current = _state.value.selectedPackages.toMutableSet()
            if (!current.add(packageName)) current.remove(packageName)
            val boost = withContext(Dispatchers.IO) {
                BoostManager.setSelectedPackages(app, current)
                BoostManager.state(app)
            }
            _state.update {
                it.copy(
                    selectedPackages = current,
                    boostState = boost,
                    boostMessage = "${current.size} target app(s) selected",
                )
            }
        }
    }

    fun launchTarget(packageName: String) {
        viewModelScope.launch {
            val app = getApplication<Application>()
            val result = withContext(Dispatchers.IO) { BoostManager.launchAndBoost(app, packageName) }
            _state.update {
                it.copy(
                    boostMessage = result.fold(
                        { pkg -> "Boosted & launched $pkg" },
                        { e -> "Launch failed: ${e.message}" },
                    )
                )
            }
            refreshBoostInternal()
        }
    }

    /**
     * Submit a job to the local worker and record the measured outcome.
     * Operation must be one of the compiled-in allowlist; the native side
     * rejects anything else. The UI accepts plain UTF-8 text and encodes it for
     * the native JSON boundary.
     */
    fun submitJob(operation: String, inputText: String) {
        viewModelScope.launch {
            _state.update { it.copy(lastSubmission = null, submitting = true) }
            val inputBase64 = Base64.encodeToString(
                inputText.toByteArray(Charsets.UTF_8),
                Base64.NO_WRAP,
            )
            val result = withContext(Dispatchers.IO) {
                TetraMeshBridge.submitJob(
                    JobRequest(operation = operation, inputBase64 = inputBase64),
                )
            }
            when (result) {
                is Promise.Resolved -> {
                    _state.update {
                        it.copy(
                            lastSubmission = result.value,
                            submitting = false,
                            completedIncrement =
                                if (result.value is SubmitOutcome.Completed) it.completedIncrement + 1
                                else it.completedIncrement,
                        )
                    }
                    refresh()
                }
                is Promise.Rejected -> _state.update {
                    it.copy(submitting = false, error = result.error.message ?: "submit failed")
                }
            }
        }
    }

    /** Clear the transient error banner. */
    fun clearError() = _state.update { it.copy(error = null) }

    private data class PairingSnapshot(
        val qr: String?,
        val key: String?,
        val fingerprint: String?,
        val deviceId: String?,
        val listenerAddress: String?,
        val localIp: String?,
        val usbConnected: Boolean,
        val wifiBluetoothSetup: Boolean,
        val bluetoothStatus: String,
        val connectedPeerId: String?,
        val connectedPeerName: String?,
        val connectedPeerAlias: String?,
        val connectedPeerTransport: String?,
        val laptopReady: Boolean,
        val pcAutoBoostEnabled: Boolean,
        val error: String?,
    )

    private data class BoostSnapshot(
        val boost: BoostManager.BoostState,
        val apps: List<BoostManager.AppEntry>,
        val profiles: List<BoostManager.ProfileEntry>,
        val processes: List<BoostManager.ProcessEntry>,
    )
}

/** Immutable UI state for the TetraMesh × TetraKernel dashboard. */
data class DashboardUiState(
    val status: WorkerStatus? = null,
    val lastSubmission: SubmitOutcome? = null,
    val submitting: Boolean = false,
    val completedIncrement: Long = 0,
    val error: String? = null,
    // Pairing / auto-connect
    val pairingQr: String? = null,
    val pairingKey: String? = null,
    val pairingFingerprint: String? = null,
    val pairingDeviceId: String? = null,
    val listenerAddress: String? = null,
    val localIp: String? = null,
    val usbConnected: Boolean = false,
    val usbPromptAccepted: Boolean = false,
    val wifiBluetoothSetup: Boolean = false,
    val bluetoothStatus: String = "Not started",
    val connectedPeerId: String? = null,
    val connectedPeerName: String? = null,
    val connectedPeerAlias: String? = null,
    val connectedPeerTransport: String? = null,
    val laptopReady: Boolean = false,
    val pcAutoBoostEnabled: Boolean = true,
    val laptopBoostBusy: Boolean = false,
    val laptopBoostMessage: String? = null,
    val pairingMessage: String? = null,
    // Simple Mode transports + Auto-Boost
    val transport: TransportUiState = TransportUiState(),
    val transportMessage: String? = null,
    val bluetoothPermissionPending: Boolean = false,
    val pendingBluetoothEnable: Boolean = true,
    val boostBusy: Boolean = false,
    // TetraKernel boost
    val boostState: BoostManager.BoostState? = null,
    val availableApps: List<BoostManager.AppEntry> = emptyList(),
    val availableProfiles: List<BoostManager.ProfileEntry> = emptyList(),
    val runningProcesses: List<BoostManager.ProcessEntry> = emptyList(),
    val selectedPackages: Set<String> = emptySet(),
    val selectedProfiles: Set<String> = emptySet(),
    val boostMessage: String? = null,
) {
    val isInitialized: Boolean get() = status?.initialized == true
    val isConnected: Boolean get() = !connectedPeerId.isNullOrBlank()
    val connectedPeerDisplayName: String?
        get() = connectedPeerAlias?.takeIf { it.isNotBlank() }
            ?: connectedPeerName?.takeIf { it.isNotBlank() }
            ?: connectedPeerId
    val endpoint: String
        get() = "${localIp ?: "Unknown"}:${listenerAddress?.substringAfterLast(':') ?: "15555"}"
    val autoBoostEnabled: Boolean
        get() = boostState?.let { it.enabled && it.autoMode } ?: true
    val boostingLabel: String
        get() {
            val b = boostState
            return if (
                boostBusy ||
                (autoBoostEnabled && b != null && b.kernelReady && !b.killSwitch && b.pausedReason == null)
            ) "Boosting" else "Idle"
        }
    val shizukuBadge: String
        get() = when (status?.shizukuMode) {
            "standard", "advanced" -> "Shizuku active"
            else -> "Local mode"
        }
    val benchmarkSlower: Boolean
        get() = boostState?.benchmarkSpeedup?.let { it < 1.0 } == true
}
