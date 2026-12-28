package com.romainlabs.tetramesh

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.wifi.WifiManager
import android.os.BatteryManager
import android.os.Build
import android.provider.Settings
import androidx.core.content.ContextCompat

/** Live Wi-Fi / USB transport state shown in Simple Mode. */
data class TransportUiState(
    val wifiEnabled: Boolean = false,
    val wifiConnected: Boolean = false,
    val usbCableConnected: Boolean = false,
    val usbTunnelPeer: String? = null,
)

/** Result of a transport action (usually opening the relevant system panel). */
data class TransportActionResult(val message: String)

/**
 * Honest Wi-Fi / USB transport detection and system-panel helpers.
 *
 * Android 10+ blocks ordinary apps from toggling Wi-Fi directly, and apps
 * cannot change USB mode. The Simple Mode switches control TetraMesh boosting
 * over each transport; when a radio is off we open the relevant system panel.
 * Bluetooth is intentionally not part of TetraMesh.
 */
class TransportController(context: Context) {
    private val appContext = context.applicationContext
    private val connectivityManager =
        appContext.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
    private val wifiManager =
        appContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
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
        return TransportUiState(
            wifiEnabled = wifiEnabled,
            wifiConnected = wifiConnected,
            usbCableConnected = isUsbCableDetected(),
            usbTunnelPeer = usbTunnelPeer(),
        )
    }

    fun openWifiPanel(): TransportActionResult {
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
                return TransportActionResult("Opened Wi-Fi settings")
            } catch (_: Throwable) {
            }
        }
        return TransportActionResult("Could not open Wi-Fi settings")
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

    private fun isWifiConnected(): Boolean {
        return try {
            val cm = connectivityManager
            if (cm != null) {
                for (network in cm.allNetworks) {
                    val caps = cm.getNetworkCapabilities(network) ?: continue
                    if (caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) &&
                        caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
                    ) {
                        return true
                    }
                }
            }
            false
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
        if (WorkerRuntime.laptopControlToken.isNullOrBlank()) return null
        return WorkerRuntime.connectedPeerAlias
            ?: WorkerRuntime.connectedPeerName
            ?: WorkerRuntime.connectedPeerId
            ?: "PC (USB)"
    }

    companion object {
        private const val USB_STATE_ACTION = "android.hardware.usb.action.USB_STATE"
    }
}
