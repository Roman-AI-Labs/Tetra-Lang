package com.romainlabs.tetramesh

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.hardware.usb.UsbManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.lifecycle.LifecycleService
import androidx.lifecycle.lifecycleScope
import com.romainlabs.tetramesh.resources.ResourceProtectionManager
import com.romainlabs.tetramesh.shizuku.PermissionBridge
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Foreground service that keeps the native worker alive (Section 21.4).
 *
 * Android kills background processes under memory pressure; a foreground
 * service with an ongoing notification lifts the process to the VISIBLE
 * priority band so a session survives (Section 21.5). The service also drives
 * the periodic resource-guard refresh (Section 22.4) and keeps the Shizuku
 * probe current.
 */
class TetraMeshWorkerService : LifecycleService() {

    private lateinit var resources: ResourceProtectionManager
    private lateinit var permissionBridge: PermissionBridge

    private val connectivityManager by lazy {
        getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
    }
    @Volatile private var wifiCallbackRegistered = false

    private val wifiCallback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) = triggerAutoBoost()

        override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
            if (caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)) triggerAutoBoost()
        }
    }

    private fun registerWifiCallback() {
        if (wifiCallbackRegistered) return
        try {
            val request = NetworkRequest.Builder()
                .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
                .build()
            connectivityManager?.registerNetworkCallback(request, wifiCallback)
            wifiCallbackRegistered = true
        } catch (_: Throwable) {
        }
    }

    private fun unregisterWifiCallback() {
        if (!wifiCallbackRegistered) return
        wifiCallbackRegistered = false
        try {
            connectivityManager?.unregisterNetworkCallback(wifiCallback)
        } catch (_: Throwable) {
        }
    }

    private fun triggerAutoBoost() {
        lifecycleScope.launch(Dispatchers.IO) {
            PeerBoostManager.autoTick(applicationContext)
            LaptopBoostManager.autoTick(applicationContext)
        }
    }

    /** The device id persisted by [TetraMeshApplication]. */
    private val deviceId: String
        get() = (application as TetraMeshApplication).deviceId()

    private val deviceName: String
        get() = (application as? TetraMeshApplication)?.deviceName() ?: Build.MODEL

    private val usbReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            when (intent?.action) {
                Intent.ACTION_POWER_CONNECTED -> WorkerRuntime.usbConnected = true
                Intent.ACTION_POWER_DISCONNECTED -> WorkerRuntime.usbConnected = false
            }
        }
    }

    override fun onCreate() {
        super.onCreate()
        resources = ResourceProtectionManager(this)
        permissionBridge = PermissionBridge(this)
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_POWER_CONNECTED)
            addAction(Intent.ACTION_POWER_DISCONNECTED)
        }
        try {
            registerReceiver(usbReceiver, filter)
        } catch (_: Throwable) {
        }
        WorkerRuntime.usbConnected = detectUsb()
        createNotificationChannel()
        startForegroundCompat()
    }

    private fun detectUsb(): Boolean {
        return try {
            val usb = getSystemService(Context.USB_SERVICE) as? UsbManager
            usb?.deviceList?.isNotEmpty() == true || resources.read().isCharging
        } catch (_: Throwable) {
            false
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        super.onStartCommand(intent, flags, startId)
        // startForeground was called in onCreate; re-assert it for START_STICKY
        // restarts where the system recreates the service process.
        startForegroundCompat()

        // Initialise the native runtime off the main thread (Section 21.4).
        lifecycleScope.launch(Dispatchers.IO) {
            initializeNative()
            runGuardLoop()
        }

        return START_STICKY
    }

    override fun onBind(intent: Intent): IBinder? {
        super.onBind(intent)
        return null
    }

    /** Probe Shizuku, then initialise the native worker with the resolved config. */
    private suspend fun initializeNative() {
        val shizukuMode = withContext(Dispatchers.IO) { permissionBridge.initialize() }
        resources.updateShizuku(shizukuMode, permissionBridge.thermalHeadroom)

        val config = NativeConfig(
            deviceId = deviceId,
            deviceName = deviceName,
            shizukuAdvancedConsent = permissionBridge.advancedConsent,
            apiLevel = Build.VERSION.SDK_INT,
            stateDir = filesDir.absolutePath,
            platform = "android",
            platformVersion = "Android API ${Build.VERSION.SDK_INT}",
        )
        when (withContext(Dispatchers.IO) { TetraMeshBridge.initialize(config) }) {
            is Promise.Resolved -> Unit
            is Promise.Rejected -> {
                // A failed init leaves the worker uninitialised; submitJob will
                // surface the error rather than the service crashing.
            }
        }
        // Auto-start the TLS/TMP worker listener and generate the pairing
        // payload so Wi-Fi and USB boosting are ready as soon as the app opens.
        withContext(Dispatchers.IO) {
            PeerBoostManager.loadPrefs(applicationContext)
            PairingManager.startAutoListener(applicationContext)
            PairingHttpServer.start()
            UsbAutoConnector.start(applicationContext)
            WorkerRuntime.connectedPeerAlias = PairingManager.loadPeerAlias(applicationContext)
            PeerBoostManager.refreshLocalResources(applicationContext)
            BoostManager.autoTick(applicationContext)
            PeerBoostManager.autoTick(applicationContext)
            LaptopBoostManager.autoTick(applicationContext)
            registerWifiCallback()
        }
    }

    /** Periodically refresh the resource reading so the guards stay current (Section 22.4). */
    private suspend fun runGuardLoop() {
        while (lifecycleScope.isActive) {
            withContext(Dispatchers.IO) {
                resources.updateNativeGuards()
                BoostManager.autoTick(applicationContext)
                PeerBoostManager.autoTick(applicationContext)
                LaptopBoostManager.autoTick(applicationContext)
            }
            updateNotification()
            delay(GUARD_INTERVAL_MS)
        }
    }

    private fun startForegroundCompat() {
        val notification = buildNotification("Ready to accept compute jobs")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC,
            )
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun updateNotification() {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val pc = WorkerRuntime.pcDeviceName
        val text = when {
            WorkerRuntime.wifiBoostEnabled && pc != null -> "Wi-Fi sharing with $pc · ${WorkerRuntime.wifiStatus}"
            WorkerRuntime.usbBoostEnabled && WorkerRuntime.usbConnected -> "USB sharing · ${WorkerRuntime.usbStatus}"
            else -> "Ready · ${WorkerRuntime.wifiStatus}"
        }
        manager.notify(NOTIFICATION_ID, buildNotification(text))
    }

    private fun buildNotification(text: String): Notification {
        val openApp = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("TetraMesh × TetraKernel")
            .setContentText(text)
            .setSmallIcon(R.drawable.ic_tetramesh)
            .setContentIntent(openApp)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val channel = NotificationChannel(
            CHANNEL_ID,
            "TetraMesh Worker",
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            description = "Keeps the TetraMesh compute worker running in the background."
        }
        manager.createNotificationChannel(channel)
    }

    override fun onDestroy() {
        permissionBridge.unregisterListeners()
        unregisterWifiCallback()
        try {
            unregisterReceiver(usbReceiver)
        } catch (_: Throwable) {
        }
        PairingHttpServer.stop()
        UsbAutoConnector.stop()
        lifecycleScope.launch(Dispatchers.IO) {
            PairingManager.stopListener()
            TetraMeshBridge.shutdown()
        }
        super.onDestroy()
    }

    companion object {
        const val CHANNEL_ID = "tetramesh_worker"
        const val NOTIFICATION_ID = 0x7E7A
        private const val GUARD_INTERVAL_MS = 10_000L
    }
}
