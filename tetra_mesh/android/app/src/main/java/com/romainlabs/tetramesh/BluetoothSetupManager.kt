package com.romainlabs.tetramesh

import android.Manifest
import android.bluetooth.BluetoothManager
import android.bluetooth.le.AdvertiseCallback
import android.bluetooth.le.AdvertiseData
import android.bluetooth.le.AdvertiseSettings
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.ParcelUuid
import androidx.core.content.ContextCompat
import java.util.UUID

/**
 * Bluetooth LE presence/setup layer. Advertises the TetraMesh service UUID and
 * scans for peers; the actual BLE GATT data transport remains a separate
 * milestone (Rust transport stub), so status is reported honestly.
 */
object BluetoothSetupManager {
    val SERVICE_UUID: UUID = UUID.fromString("7a6f6d65-7368-4d45-5348-000000000001")

    private var advertiseCallback: AdvertiseCallback? = null
    private var scanCallback: ScanCallback? = null
    private var appContext: Context? = null
    private var adapterRef: android.bluetooth.BluetoothAdapter? = null

    @Volatile private var running = false

    @Volatile
    var discoveredPeers: MutableList<String> = mutableListOf()

    fun isRunning(): Boolean = running

    fun start(context: Context) {
        if (running) return
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            WorkerRuntime.bluetoothStatus = "Bluetooth auto-setup requires Android 12+"
            return
        }
        val adapter = (context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager)?.adapter
        if (adapter == null) {
            WorkerRuntime.bluetoothStatus = "Bluetooth unavailable"
            return
        }
        if (!adapter.isEnabled) {
            WorkerRuntime.bluetoothStatus = "Bluetooth is off"
            return
        }
        val needed = listOf(
            Manifest.permission.BLUETOOTH_SCAN,
            Manifest.permission.BLUETOOTH_CONNECT,
            Manifest.permission.BLUETOOTH_ADVERTISE,
        )
        if (needed.any { ContextCompat.checkSelfPermission(context, it) != PackageManager.PERMISSION_GRANTED }) {
            WorkerRuntime.bluetoothStatus = "Bluetooth permission required"
            return
        }
        try {
            running = true
            appContext = context.applicationContext
            adapterRef = adapter
            val advertiser = adapter.bluetoothLeAdvertiser
            val settings = AdvertiseSettings.Builder()
                .setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_LOW_LATENCY)
                .setConnectable(false)
                .setTimeout(0)
                .build()
            // Legacy BLE advertisements are capped at 31 bytes; a 128-bit
            // service UUID alone fits, so keep the packet minimal.
            val data = AdvertiseData.Builder()
                .setIncludeDeviceName(false)
                .addServiceUuid(ParcelUuid(SERVICE_UUID))
                .build()
            val advCb = object : AdvertiseCallback() {
                override fun onStartSuccess(settingsInEffect: AdvertiseSettings?) {
                    WorkerRuntime.bluetoothStatus = "BLE presence active (data transport pending)"
                }

                override fun onStartFailure(errorCode: Int) {
                    WorkerRuntime.bluetoothStatus = "BLE advertise failed ($errorCode)"
                }
            }
            advertiseCallback = advCb
            advertiser?.startAdvertising(settings, data, advCb)

            val scanner = adapter.bluetoothLeScanner
            val filter = ScanFilter.Builder().setServiceUuid(ParcelUuid(SERVICE_UUID)).build()
            val scanSettings = ScanSettings.Builder()
                .setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY)
                .build()
            val cb = object : ScanCallback() {
                override fun onScanResult(callbackType: Int, result: ScanResult?) {
                    val device = result?.device ?: return
                    val name = try { device.name } catch (_: Throwable) { null } ?: device.address
                    if (!discoveredPeers.contains(name)) discoveredPeers.add(name)
                    WorkerRuntime.bluetoothStatus =
                        "BLE presence + scanning (${discoveredPeers.size} peer(s)) · data transport pending"
                }

                override fun onScanFailed(errorCode: Int) {
                    WorkerRuntime.bluetoothStatus = "BLE scan failed ($errorCode)"
                }
            }
            scanCallback = cb
            scanner?.startScan(listOf(filter), scanSettings, cb)
            if (WorkerRuntime.bluetoothStatus == "Not started") {
                WorkerRuntime.bluetoothStatus = "BLE presence active (data transport pending)"
            }
        } catch (e: Throwable) {
            running = false
            WorkerRuntime.bluetoothStatus = "Bluetooth error: ${e.message}"
        }
    }

    fun stop() {
        running = false
        try {
            advertiseCallback?.let { cb -> adapterRef?.bluetoothLeAdvertiser?.stopAdvertising(cb) }
        } catch (_: Throwable) {
        }
        try {
            scanCallback?.let { cb -> adapterRef?.bluetoothLeScanner?.stopScan(cb) }
        } catch (_: Throwable) {
        }
        advertiseCallback = null
        scanCallback = null
        adapterRef = null
        appContext = null
        WorkerRuntime.bluetoothStatus = "Stopped"
    }
}
