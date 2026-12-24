package com.romainlabs.tetramesh

import android.Manifest
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.hardware.usb.UsbManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.wifi.WifiManager
import android.os.BatteryManager
import android.os.Build
import android.provider.Settings
import androidx.core.content.ContextCompat

/** Live Android transport state shown in Simple Mode. */
data class TransportUiState(
    val wifiEnabled: Boolean = false,
    val wifiConnected: Boolean = false,
    val bluetoothEnabled: Boolean = false,
    val bluetoothPermissionGranted: Boolean = true,
    val bluetoothStatus: String = "Not started",
    val usbCableConnected: Boolean = false,
    val usbTunnelPeer: String? = null,
)

/** Result of a transport toggle action (may open a system panel). */
data class TransportActionResult(
    val message: String,
    val needsBluetoothPermission: Boolean = false,
)

/**
 * Honest Android transport controls.
 *
 * Android 10+ blocks apps from directly toggling Wi-Fi; Android 13+ blocks
 * programmatic Bluetooth enable/disable for ordinary apps; and Android apps
 * cannot change the USB connection mode. Where direct toggling is unavailable
 * we open the relevant system panel instead of faking a state change, and
 * every switch reflects live OS state via callbacks/broadcasts.
 */
class TransportController(context: Context) {
    private val appContext = context.applicationContext
    private val connectivityManager =
        appContext.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
    private val wifiManager =
        appContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
    private val bluetoothManager =
        appContext.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
    private val usbManager =
        appContext.getSystemService(Context.USB_SERVICE) as? UsbManager

    private var onChange: (() -> Unit)? = null
    private var started = false

    private val networkCallback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) = notifyChange()
        override fun onLost(network: Network) = notifyChange()
        override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) = notifyChange()
    }

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(ctx: Context?, intent: Intent?) {
            when (intent?.action) {
                BluetoothAdapter.ACTION_STATE_CHANGED,
                WifiManager.WIFI_STATE_CHANGED_ACTION,
                USB_STATE_ACTION,
                Intent.ACTION_POWER_CONNECTED,
                Intent.ACTION_POWER_DISCONNECTED -> notifyChange()
            }
        }
    }

    fun start(onChange: () -> Unit) {
        if (started) return
        this.onChange = onChange
        started = true
        try {
            connectivityManager?.registerDefaultNetworkCallback(networkCallback)
        } catch (_: Throwable) {
        }
        val filter = IntentFilter().apply {
            addAction(BluetoothAdapter.ACTION_STATE_CHANGED)
            addAction(WifiManager.WIFI_STATE_CHANGED_ACTION)
            addAction(USB_STATE_ACTION)
            addAction(Intent.ACTION_POWER_CONNECTED)
            addAction(Intent.ACTION_POWER_DISCONNECTED)
        }
        try {
            ContextCompat.registerReceiver(
                appContext,
                receiver,
                filter,
                ContextCompat.RECEIVER_NOT_EXPORTED,
            )
        } catch (_: Throwable) {
        }
        notifyChange()
    }

    fun stop() {
        if (!started) return
        started = false
        onChange = null
        try {
            connectivityManager?.unregisterNetworkCallback(networkCallback)
        } catch (_: Throwable) {
        }
        try {
            appContext.unregisterReceiver(receiver)
        } catch (_: Throwable) {
        }
    }

    private fun notifyChange() {
        onChange?.invoke()
    }

    fun snapshot(): TransportUiState {
        val wifiConnected = isWifiConnected()
        val wifiEnabled = isWifiEnabled(wifiConnected)
        val btPermission = hasBluetoothPermissions(appContext)
        val adapter = bluetoothManager?.adapter
        val btEnabled: Boolean
        val btStatus: String
        if (adapter == null) {
            btEnabled = false
            btStatus = "Unavailable"
        } else if (!btPermission) {
            btEnabled = false
            btStatus = "Permission needed"
        } else {
            btEnabled = try {
                adapter.isEnabled
            } catch (_: Throwable) {
                false
            }
            btStatus = when {
                !btEnabled -> "Off"
                WorkerRuntime.bluetoothStatus.startsWith("BLE") ->
                    WorkerRuntime.bluetoothStatus
                else -> "On"
            }
        }
        val usbCable = isUsbCableDetected()
        val usbPeer = usbTunnelPeer()
        return TransportUiState(
            wifiEnabled = wifiEnabled,
            wifiConnected = wifiConnected,
            bluetoothEnabled = btEnabled,
            bluetoothPermissionGranted = btPermission,
            bluetoothStatus = btStatus,
            usbCableConnected = usbCable,
            usbTunnelPeer = usbPeer,
        )
    }

    /** Toggle Wi-Fi directly on older Android; otherwise open the system panel. */
    @Suppress("DEPRECATION")
    fun toggleWifi(enable: Boolean): TransportActionResult {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            val ok = try {
                wifiManager?.setWifiEnabled(enable) ?: false
            } catch (_: Throwable) {
                false
            }
            if (ok) {
                return TransportActionResult(if (enable) "Wi-Fi on" else "Wi-Fi off")
            }
        }
        openWifiPanel()
        return TransportActionResult(
            "Android requires confirming Wi-Fi in the system panel",
        )
    }

    /** Check BLUETOOTH_CONNECT/SCAN first, then direct toggle or open settings. */
    @Suppress("DEPRECATION")
    fun toggleBluetooth(enable: Boolean): TransportActionResult {
        if (!hasBluetoothPermissions(appContext)) {
            return TransportActionResult(
                "Bluetooth permission needed",
                needsBluetoothPermission = true,
            )
        }
        val adapter = bluetoothManager?.adapter
            ?: return TransportActionResult("Bluetooth is not available on this device")
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            val ok = try {
                if (enable) adapter.enable() else adapter.disable()
            } catch (_: Throwable) {
                false
            }
            if (ok) {
                return TransportActionResult(if (enable) "Bluetooth on" else "Bluetooth off")
            }
        }
        openBluetoothSettings()
        return TransportActionResult(
            "Android requires changing Bluetooth in system settings",
        )
    }

    fun openUsbSettings(): TransportActionResult {
        val candidates = listOf(
            Intent(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS),
            Intent(Settings.ACTION_DEVICE_INFO_SETTINGS),
        )
        for (intent in candidates) {
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            try {
                appContext.startActivity(intent)
                return TransportActionResult(
                    "USB mode is controlled by Android — opened USB/Developer settings",
                )
            } catch (_: Throwable) {
            }
        }
        return TransportActionResult(
            "Android controls USB mode — enable USB debugging in Developer options",
        )
    }

    fun openBluetoothSettings(): TransportActionResult {
        for (intent in listOf(
            Intent(Settings.ACTION_BLUETOOTH_SETTINGS),
            Intent(Settings.ACTION_WIRELESS_SETTINGS),
        )) {
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            try {
                appContext.startActivity(intent)
                return TransportActionResult("Opened Bluetooth settings")
            } catch (_: Throwable) {
            }
        }
        return TransportActionResult("Could not open Bluetooth settings")
    }

    fun openAppSettings(): TransportActionResult {
        val intent = Intent(
            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
            android.net.Uri.fromParts("package", appContext.packageName, null),
        ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return try {
            appContext.startActivity(intent)
            TransportActionResult("Opened app settings")
        } catch (_: Throwable) {
            TransportActionResult("Could not open app settings")
        }
    }

    private fun openWifiPanel() {
        val candidates = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            listOf(
                Intent(Settings.Panel.ACTION_WIFI),
                Intent(Settings.Panel.ACTION_INTERNET_CONNECTIVITY),
                Intent(Settings.ACTION_WIFI_SETTINGS),
            )
        } else {
            listOf(Intent(Settings.ACTION_WIFI_SETTINGS))
        }
        for (intent in candidates) {
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            try {
                appContext.startActivity(intent)
                return
            } catch (_: Throwable) {
            }
        }
    }

    private fun isWifiConnected(): Boolean {
        return try {
            val network = connectivityManager?.activeNetwork ?: return false
            val caps = connectivityManager.getNetworkCapabilities(network) ?: return false
            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
        } catch (_: Throwable) {
            false
        }
    }

    @Suppress("DEPRECATION")
    private fun isWifiEnabled(fallback: Boolean): Boolean {
        return try {
            wifiManager?.isWifiEnabled ?: fallback
        } catch (_: Throwable) {
            fallback
        }
    }

    private fun isUsbCableDetected(): Boolean {
        val usbDevices = try {
            usbManager?.deviceList?.isNotEmpty() == true
        } catch (_: Throwable) {
            false
        }
        if (usbDevices || WorkerRuntime.usbConnected) return true
        return try {
            val battery = appContext.getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
            val status = battery?.getIntProperty(BatteryManager.BATTERY_PROPERTY_STATUS) ?: -1
            status == BatteryManager.BATTERY_STATUS_CHARGING ||
                status == BatteryManager.BATTERY_STATUS_FULL
        } catch (_: Throwable) {
            false
        }
    }

    private fun usbTunnelPeer(): String? {
        val transport = WorkerRuntime.connectedPeerTransport
        if (transport != null && transport.contains("usb", ignoreCase = true)) {
            return WorkerRuntime.connectedPeerAlias
                ?: WorkerRuntime.connectedPeerName
                ?: WorkerRuntime.connectedPeerId
        }
        if (!WorkerRuntime.laptopControlToken.isNullOrBlank() &&
            !WorkerRuntime.connectedPeerId.isNullOrBlank()
        ) {
            return WorkerRuntime.connectedPeerAlias
                ?: WorkerRuntime.connectedPeerName
                ?: WorkerRuntime.connectedPeerId
        }
        return null
    }

    companion object {
        /** System sticky broadcast action for USB state (not a public SDK constant). */
        private const val USB_STATE_ACTION = "android.hardware.usb.action.USB_STATE"

        fun hasBluetoothPermissions(context: Context): Boolean {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return true
            return ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.BLUETOOTH_CONNECT,
            ) == PackageManager.PERMISSION_GRANTED &&
                ContextCompat.checkSelfPermission(
                    context,
                    Manifest.permission.BLUETOOTH_SCAN,
                ) == PackageManager.PERMISSION_GRANTED
        }
    }
}
