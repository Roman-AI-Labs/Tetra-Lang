package com.romainlabs.tetramesh.ui.dashboard

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.romainlabs.tetramesh.LaptopBoostManager
import com.romainlabs.tetramesh.PairingHttpServer
import com.romainlabs.tetramesh.PairingManager
import com.romainlabs.tetramesh.PeerBoostManager
import com.romainlabs.tetramesh.UsbAutoConnector
import com.romainlabs.tetramesh.Promise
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
 * Simple Mode state holder. Only Wi-Fi boost, USB boost, shared resources, and
 * both-direction boost results live here. All native/network calls run on IO.
 */
class DashboardViewModel(app: Application) : AndroidViewModel(app) {

    private val _state = MutableStateFlow(DashboardUiState())
    val state: StateFlow<DashboardUiState> = _state.asStateFlow()
    private val transportController = TransportController(app)

    init {
        PeerBoostManager.loadPrefs(app)
        _state.update { it.copy(manualPcHost = PeerBoostManager.getManualHost(app)) }
        transportController.start {
            viewModelScope.launch {
                refreshTransportInternal()
                refreshRuntimeInternal()
                withContext(Dispatchers.IO) {
                    PeerBoostManager.autoTick(app)
                    LaptopBoostManager.autoTick(app)
                }
                refreshRuntimeInternal()
            }
        }
        refresh()
        viewModelScope.launch {
            while (isActive) {
                delay(1500)
                refreshTransportInternal()
                refreshRuntimeInternal()
                refreshStatusInternal()
            }
        }
    }

    override fun onCleared() {
        transportController.stop()
        super.onCleared()
    }

    fun refresh() {
        viewModelScope.launch {
            refreshStatusInternal()
            refreshTransportInternal()
            refreshRuntimeInternal()
        }
    }

    private suspend fun refreshStatusInternal() {
        val app = getApplication<Application>()
        val status = withContext(Dispatchers.IO) { TetraMeshBridge.getStatus() }
        when (status) {
            is Promise.Resolved -> {
                val value = status.value
                val raw = value.jobsCompleted
                val previous = WorkerRuntime.lastWorkerJobsCompleted
                if (raw != previous) {
                    // Native worker restarts reset its counter; add only the new
                    // jobs so the persisted total keeps growing across restarts.
                    val delta = if (raw >= previous) raw - previous else raw
                    if (delta > 0) {
                        val summary = withContext(Dispatchers.IO) {
                            PeerBoostManager.recordPcToPhoneJobs(app, delta)
                        }
                        WorkerRuntime.pcToPhoneOk = true
                        WorkerRuntime.pcToPhoneSummary = summary
                        WorkerRuntime.pcToPhoneAt = System.currentTimeMillis()
                    }
                    WorkerRuntime.lastWorkerJobsCompleted = raw
                }
                _state.update { it.copy(status = value, error = null) }
            }
            is Promise.Rejected -> _state.update {
                it.copy(error = status.error.message ?: "native worker unavailable")
            }
        }
    }

    private suspend fun refreshTransportInternal() {
        val app = getApplication<Application>()
        val snapshot = withContext(Dispatchers.IO) {
            PeerBoostManager.refreshLocalResources(app)
            transportController.snapshot()
        }
        _state.update { it.copy(transport = snapshot) }
    }

    private fun refreshRuntimeInternal() {
        _state.update {
            it.copy(
                wifiBoostEnabled = WorkerRuntime.wifiBoostEnabled,
                usbBoostEnabled = WorkerRuntime.usbBoostEnabled,
                wifiStatus = WorkerRuntime.wifiStatus,
                usbStatus = WorkerRuntime.usbStatus,
                localCores = WorkerRuntime.localCores,
                localMemTotal = WorkerRuntime.localMemTotal,
                localMemAvail = WorkerRuntime.localMemAvail,
                pcDeviceId = WorkerRuntime.pcDeviceId,
                pcDeviceName = WorkerRuntime.pcDeviceName,
                pcAddress = WorkerRuntime.pcAddress,
                pcCores = WorkerRuntime.pcCores,
                pcMemoryTotal = WorkerRuntime.pcMemoryTotal,
                pcMemoryAvailable = WorkerRuntime.pcMemoryAvailable,
                pcPlatform = WorkerRuntime.pcPlatform,
                phoneToPcOk = WorkerRuntime.phoneToPcOk,
                phoneToPcSummary = WorkerRuntime.phoneToPcSummary,
                phoneToPcAt = WorkerRuntime.phoneToPcAt,
                pcToPhoneOk = WorkerRuntime.pcToPhoneOk,
                pcToPhoneSummary = WorkerRuntime.pcToPhoneSummary,
                pcToPhoneAt = WorkerRuntime.pcToPhoneAt,
                connectedPeerName = WorkerRuntime.connectedPeerName,
            )
        }
    }

    private fun syncListener(app: Application) {
        if (PeerBoostManager.isWifiEnabled(app) || PeerBoostManager.isUsbEnabled(app)) {
            if (WorkerRuntime.listenerAddress == null) {
                PairingManager.startAutoListener(app)
                PairingHttpServer.start()
                UsbAutoConnector.start(app)
            }
        } else {
            PairingManager.stopListener()
            WorkerRuntime.listenerAddress = null
        }
    }

    fun setWifiBoost(enabled: Boolean) {
        val app = getApplication<Application>()
        PeerBoostManager.setWifiEnabled(app, enabled)
        syncListener(app)
        refreshRuntimeInternal()
        if (!enabled) return
        if (!PeerBoostManager.isWifiConnected(app)) {
            val result = transportController.openWifiPanel()
            _state.update { it.copy(message = "Turn on Wi-Fi — ${result.message}") }
            return
        }
        boostNow()
    }

    fun setUsbBoost(enabled: Boolean) {
        val app = getApplication<Application>()
        PeerBoostManager.setUsbEnabled(app, enabled)
        syncListener(app)
        refreshRuntimeInternal()
        if (!enabled) return
        if (!_state.value.transport.usbCableConnected && WorkerRuntime.laptopControlToken.isNullOrBlank()) {
            val result = transportController.openUsbSettings()
            _state.update { it.copy(message = "Connect USB — ${result.message}") }
            return
        }
        boostNow()
    }

    fun onAppForeground() {
        val app = getApplication<Application>()
        viewModelScope.launch {
            refreshTransportInternal()
            refreshStatusInternal()
            withContext(Dispatchers.IO) {
                PeerBoostManager.autoTick(app)
                LaptopBoostManager.autoTick(app)
            }
            refreshRuntimeInternal()
        }
    }

    fun boostNow() {
        val app = getApplication<Application>()
        viewModelScope.launch {
            _state.update { it.copy(boostBusy = true) }
            val messages = mutableListOf<String>()
            withContext(Dispatchers.IO) {
                if (PeerBoostManager.isWifiEnabled(app)) {
                    if (PeerBoostManager.isWifiConnected(app)) {
                        val wifi = PeerBoostManager.boostNow(app)
                        messages.add(wifi.summary)
                    } else {
                        messages.add("Wi-Fi is not connected")
                    }
                }
                if (PeerBoostManager.isUsbEnabled(app)) {
                    if (WorkerRuntime.usbConnected || !WorkerRuntime.laptopControlToken.isNullOrBlank()) {
                        val usb = LaptopBoostManager.boostLaptop()
                        if (usb.ok) {
                            val summary = PeerBoostManager.recordPhoneToPcSuccess(app, usb.summary)
                            WorkerRuntime.usbStatus = "Connected via USB · $summary"
                        } else {
                            WorkerRuntime.usbStatus = usb.summary
                        }
                        messages.add(usb.summary)
                    }
                }
            }
            refreshRuntimeInternal()
            refreshStatusInternal()
            _state.update {
                it.copy(
                    boostBusy = false,
                    message = messages.joinToString(" · ").ifBlank { "Nothing to boost yet" },
                )
            }
        }
    }

    fun setManualPcHost(value: String) {
        val app = getApplication<Application>()
        PeerBoostManager.setManualHost(app, value)
        _state.update { it.copy(manualPcHost = value) }
    }

    fun connectManualPc() {
        val app = getApplication<Application>()
        if (_state.value.manualPcHost.isBlank()) {
            _state.update { it.copy(message = "Enter the PC address, e.g. 192.168.1.80 or 100.90.113.94") }
            return
        }
        PeerBoostManager.setWifiEnabled(app, true)
        refreshRuntimeInternal()
        boostNow()
    }

    /** Pair with TetraMesh Desktop by scanning its QR code (no USB cable). */
    fun pairFromQr(contents: String) {
        val app = getApplication<Application>()
        viewModelScope.launch {
            _state.update { it.copy(boostBusy = true, message = "Pairing with PC via QR…", error = null) }
            PeerBoostManager.setWifiEnabled(app, true)
            syncListener(app)
            refreshRuntimeInternal()
            val result = withContext(Dispatchers.IO) {
                PeerBoostManager.pairFromDesktopQr(app, contents)
            }
            refreshRuntimeInternal()
            refreshStatusInternal()
            _state.update {
                it.copy(
                    boostBusy = false,
                    message = result.summary,
                    error = null,
                )
            }
        }
    }

    fun openWifiSettings() {
        val result = transportController.openWifiPanel()
        _state.update { it.copy(message = result.message) }
    }

    fun openUsbSettings() {
        val result = transportController.openUsbSettings()
        _state.update { it.copy(message = result.message) }
    }
}

/** Immutable Simple Mode UI state. */
data class DashboardUiState(
    val status: WorkerStatus? = null,
    val transport: TransportUiState = TransportUiState(),
    val wifiBoostEnabled: Boolean = true,
    val usbBoostEnabled: Boolean = true,
    val wifiStatus: String = "Starting Wi-Fi sharing…",
    val usbStatus: String = "Waiting for USB",
    val localCores: Int = 0,
    val localMemTotal: Long = 0,
    val localMemAvail: Long = 0,
    val pcDeviceId: String? = null,
    val pcDeviceName: String? = null,
    val pcAddress: String? = null,
    val pcCores: Int = 0,
    val pcMemoryTotal: Long = 0,
    val pcMemoryAvailable: Long = 0,
    val pcPlatform: String? = null,
    val phoneToPcOk: Boolean? = null,
    val phoneToPcSummary: String? = null,
    val phoneToPcAt: Long = 0L,
    val pcToPhoneOk: Boolean? = null,
    val pcToPhoneSummary: String? = null,
    val pcToPhoneAt: Long = 0L,
    val connectedPeerName: String? = null,
    val manualPcHost: String = "",
    val boostBusy: Boolean = false,
    val message: String? = null,
    val error: String? = null,
) {
    val totalCores: Int get() = localCores + pcCores
    val totalMemBytes: Long get() = localMemTotal + pcMemoryTotal
    val wifiActive: Boolean get() = wifiBoostEnabled && transport.wifiConnected
    val usbActive: Boolean get() = usbBoostEnabled && transport.usbCableConnected
    val boosting: Boolean
        get() = boostBusy || (wifiActive && phoneToPcOk == true) || (usbActive && phoneToPcOk == true)
    val headerStatus: String
        get() = when {
            boostBusy -> "Boosting…"
            wifiActive || usbActive -> "Sharing resources"
            else -> "Idle"
        }
}
