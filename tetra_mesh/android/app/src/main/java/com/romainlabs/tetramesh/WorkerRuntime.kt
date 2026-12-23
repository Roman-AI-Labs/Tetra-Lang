package com.romainlabs.tetramesh

/**
 * Shared, observable runtime state for the auto-started worker listener,
 * pairing payload, USB state, and Bluetooth setup.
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
    @Volatile var usbPromptAccepted: Boolean = false
    @Volatile var wifiBluetoothSetup: Boolean = false
    @Volatile var bluetoothStatus: String = "Not started"
    @Volatile var connectedPeerId: String? = null
    @Volatile var connectedPeerName: String? = null
    @Volatile var connectedPeerAlias: String? = null
    @Volatile var connectedPeerTransport: String? = null
    @Volatile var laptopControlToken: String? = null
    @Volatile var pairingMessage: String? = null

    val port: Int
        get() = listenerAddress?.substringAfterLast(':', "")?.toIntOrNull() ?: PairingManager.DEFAULT_PORT

    fun endpoint(): String = "${localIp ?: "127.0.0.1"}:$port"
}
