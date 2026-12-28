package com.romainlabs.tetramesh

/**
 * Shared, observable runtime state for the worker listener, pairing payload,
 * Wi-Fi/USB boost switches, and both directions of shared-resource telemetry.
 */
object WorkerRuntime {
    @Volatile var listenerAddress: String? = null
    @Volatile var pairingQr: String? = null
    @Volatile var pairingKey: String? = null
    @Volatile var pairingFingerprint: String? = null
    @Volatile var pairingDeviceId: String? = null
    @Volatile var localIp: String? = null
    @Volatile var lastPairingError: String? = null
    @Volatile var usbConnected: Boolean = false
    @Volatile var connectedPeerId: String? = null
    @Volatile var connectedPeerName: String? = null
    @Volatile var connectedPeerAlias: String? = null
    @Volatile var connectedPeerTransport: String? = null
    @Volatile var laptopControlToken: String? = null
    @Volatile var pairingMessage: String? = null

    // Simple Mode switches (default ON = auto boost over available transport).
    @Volatile var wifiBoostEnabled: Boolean = true
    @Volatile var usbBoostEnabled: Boolean = true

    // Live transport/status text.
    @Volatile var wifiStatus: String = "Starting Wi-Fi sharing…"
    @Volatile var usbStatus: String = "Waiting for USB"

    // Phone -> PC shared resources (PC worker capabilities reported by peerBoost).
    @Volatile var pcDeviceId: String? = null
    @Volatile var pcDeviceName: String? = null
    @Volatile var pcAddress: String? = null
    @Volatile var pcCores: Int = 0
    @Volatile var pcMemoryTotal: Long = 0
    @Volatile var pcMemoryAvailable: Long = 0
    @Volatile var pcPlatform: String? = null

    // This phone's measured resources.
    @Volatile var localCores: Int = 0
    @Volatile var localMemTotal: Long = 0
    @Volatile var localMemAvail: Long = 0

    // Both directions of the latest verified boost job.
    @Volatile var phoneToPcOk: Boolean? = null
    @Volatile var phoneToPcSummary: String? = null
    @Volatile var phoneToPcAt: Long = 0L
    @Volatile var phoneToPcJobsCompleted: Long = 0L

    @Volatile var pcToPhoneOk: Boolean? = null
    @Volatile var pcToPhoneSummary: String? = null
    @Volatile var pcToPhoneAt: Long = 0L
    @Volatile var pcToPhoneJobsCompleted: Long = 0L
    @Volatile var lastWorkerJobsCompleted: Long = 0L

    val port: Int
        get() = listenerAddress?.substringAfterLast(':', "")?.toIntOrNull() ?: PairingManager.DEFAULT_PORT

    fun endpoint(): String = "${localIp ?: "127.0.0.1"}:$port"
}
