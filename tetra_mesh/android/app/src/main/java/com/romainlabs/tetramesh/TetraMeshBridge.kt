package com.romainlabs.tetramesh

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/**
 * JNI bridge to the native TetraMesh worker (`libtetramesh.so`, Section 21.3).
 *
 * The native library is the Rust `cdylib` produced by the `tetramesh-android`
 * crate (see `crates/tetramesh-android/src/jni_bridge.rs`). Every method
 * exchanges a JSON [String] with the native side so there is exactly one,
 * well-defined serialisation boundary (Section 21.3) — no ad-hoc primitive
 * marshalling.
 *
 * All calls are blocking and must be invoked off the main thread; the
 * [TetraMeshWorkerService] owns that threading policy.
 */
object TetraMeshBridge {

    /** Load the native worker. Fails loudly if the ABI is missing (Section 40.3). */
    init {
        System.loadLibrary("tetramesh")
    }

    private val json = Json { ignoreUnknownKeys = true }

    // --- Raw JNI entry points (Section 21.3) ------------------------------
    // These names must match the `Java_com_romainlabs_tetramesh_TetraMeshBridge_*`
    // symbols exported by the Rust crate.

    external fun initialize(configJson: String): String
    external fun submitJob(jobJson: String): String
    external fun nativeCancelJob(jobId: String): String
    external fun nativeGetStatus(): String
    external fun nativeShutdown(): String

    /** Not part of the minimal Section 21.3 surface, but required by the Shizuku probe (Section 18.2). */
    external fun updateShizuku(
        installed: Boolean,
        running: Boolean,
        granted: Boolean,
        advancedConsent: Boolean,
        apiLevel: Int,
    ): String

    /** Feeds a [ResourceReading] to the native resource guards (Section 22). */
    external fun updateResources(readingJson: String): String

    /** Starts the mutual-TLS TMP worker listener on `bindAddress` (`ip:port`, port 0 = ephemeral). */
    external fun startWorkerListener(bindAddress: String): String

    /** Stops the worker listener. */
    external fun stopWorkerListener(): String

    /** Returns this device's QR pairing payload JSON; `address` may be empty. */
    external fun pairingPayload(address: String): String

    /** Pins a peer certificate from a scanned QR payload. */
    external fun pairPeerQr(qr: String): String

    /** Phone -> PC fixed warmup/boost job over mutual-TLS TMP. Blocking. */
    external fun peerBoost(address: String, peerDeviceId: String): String

    /** Phone -> PC generic allowlisted job over mutual-TLS TMP. Blocking. */
    external fun peerSubmitJob(
        address: String,
        peerDeviceId: String,
        operation: String,
        inputBase64: String,
    ): String

    // --- Typed helpers over the JSON boundary -----------------------------

    /** Initialise the worker; returns the resulting [WorkerStatus]. */
    fun initialize(config: NativeConfig): Promise<WorkerStatus> = call {
        json.decodeFromString(WorkerStatus.serializer(), initialize(json.encodeToString(NativeConfig.serializer(), config)))
    }

    /** Submit and execute a job (Section 21.3 `submitJob`). */
    fun submitJob(request: JobRequest): Promise<SubmitOutcome> = call {
        json.decodeFromString(SubmitOutcome.serializer(), submitJob(json.encodeToString(JobRequest.serializer(), request)))
    }

    /** Cancel a job by id. */
    fun cancelJob(jobId: String): Promise<Int> = call {
        json.decodeFromString(CancelResponse.serializer(), nativeCancelJob(jobId)).let { if (it.cancelled) 1 else 0 }
    }

    /** Fetch the current worker status snapshot. */
    fun getStatus(): Promise<WorkerStatus> = call {
        json.decodeFromString(WorkerStatus.serializer(), nativeGetStatus())
    }

    /** Shut the native worker down. */
    fun shutdown(): Promise<Unit> = call {
        nativeShutdown()
        Unit
    }

    /** Report the Shizuku probe outcome (Section 18.2). Returns the resulting mode. */
    fun updateShizuku(probe: ShizukuProbe): Promise<String> = call {
        val raw = updateShizuku(
            probe.installed,
            probe.running,
            probe.granted,
            probe.advancedConsent,
            probe.apiLevel,
        )
        json.decodeFromString(ShizukuModeResponse.serializer(), raw).shizukuMode
    }

    /** Feed a resource reading to the native guards (Section 22). Returns the verdict. */
    fun updateResources(reading: ResourceReading): Promise<ResourceVerdict> = call {
        json.decodeFromString(ResourceVerdict.serializer(), updateResources(json.encodeToString(ResourceReading.serializer(), reading)))
    }

    /** Start the mutual-TLS TMP worker listener (M8). Returns the bound address. */
    fun startListener(bindAddress: String = "0.0.0.0:0"): Promise<ListenerResponse> = call {
        val raw = startWorkerListener(bindAddress)
        val decoded = json.decodeFromString(ListenerResponse.serializer(), raw)
        if (decoded.status == "error") throw IllegalStateException(decoded.reason ?: "listener failed")
        decoded
    }

    /** Stop the worker listener. */
    fun stopListener(): Promise<Unit> = call {
        stopWorkerListener()
        Unit
    }

    /** Get this device's QR pairing payload (Sections 31.2, 36.4). */
    fun getPairingPayload(address: String = ""): Promise<PairingResponse> = call {
        val raw = pairingPayload(address)
        val decoded = json.decodeFromString(PairingResponse.serializer(), raw)
        if (decoded.status != "ok" || decoded.qr == null) {
            throw IllegalStateException(decoded.reason ?: "pairing payload failed")
        }
        decoded
    }

    /** Pin a peer certificate from a scanned QR payload. */
    fun pairWithQr(qr: String): Promise<PairPeerResponse> = call {
        val raw = pairPeerQr(qr)
        val decoded = json.decodeFromString(PairPeerResponse.serializer(), raw)
        if (decoded.status == "error") throw IllegalStateException(decoded.reason ?: "pairing failed")
        decoded
    }

    /**
     * Wrap a native call in a Kotlin [Result]. Native methods report failure by
     * returning an error envelope (`{"status":"error", ...}`) or a malformed
     * string; both surface here as [Result.failure] rather than crashing the UI.
     */
    private inline fun <T> call(block: () -> T): Promise<T> =
        try {
            Promise.Resolved(block())
        } catch (t: Throwable) {
            Promise.Rejected(t)
        }
}

/**
 * A tiny synchronous result wrapper (avoiding a coroutines dependency in the
 * bridge layer). The worker service adapts this onto the async request path.
 */
sealed class Promise<out T> {
    data class Resolved<T>(val value: T) : Promise<T>()
    data class Rejected(val error: Throwable) : Promise<Nothing>()
}

// --- JSON DTOs mirroring the Rust types (crates/tetramesh-android/src) --------

/** Mirrors `AndroidConfig` (`app.rs`). */
@Serializable
data class NativeConfig(
    @SerialName("device_id") val deviceId: String,
    @SerialName("device_name") val deviceName: String? = null,
    @SerialName("shizuku_advanced_consent") val shizukuAdvancedConsent: Boolean = false,
    @SerialName("api_level") val apiLevel: Int = 0,
    /** Persistent identity + pinned-peer directory so Wi-Fi pairing survives restarts. */
    @SerialName("state_dir") val stateDir: String? = null,
    @SerialName("platform") val platform: String? = null,
    @SerialName("platform_version") val platformVersion: String? = null,
)

/** Mirrors the `submitJob` request shape (`app.rs::submit_job`). */
@Serializable
data class JobRequest(
    val operation: String,
    @SerialName("input_base64") val inputBase64: String = "",
    @SerialName("input_hex") val inputHex: String? = null,
    val priority: Int = 0,
)

/** Mirrors `SubmitOutcome` (tagged by `status`). */
@Serializable
sealed class SubmitOutcome {
    @Serializable
    @SerialName("completed")
    data class Completed(
        @SerialName("job_id") val jobId: String,
        @SerialName("output_hex") val outputHex: String,
        @SerialName("checksum_hex") val checksumHex: String,
        @SerialName("execution_time_ms") val executionTimeMs: Long,
        @SerialName("output_size_bytes") val outputSizeBytes: Long,
    ) : SubmitOutcome()

    @Serializable
    @SerialName("rejected")
    data class Rejected(@SerialName("job_id") val jobId: String, val reason: String) : SubmitOutcome()

    @Serializable
    @SerialName("unknown_operation")
    data class UnknownOperation(val reason: String) : SubmitOutcome()

    @Serializable
    @SerialName("error")
    data class Error(val reason: String) : SubmitOutcome()
}

/** Mirrors `WorkerStatus` (`app.rs`). */
@Serializable
data class WorkerStatus(
    val initialized: Boolean,
    @SerialName("session_id") val sessionId: String,
    @SerialName("device_id") val deviceId: String,
    val phase: Int,
    @SerialName("phase_name") val phaseName: String,
    @SerialName("shizuku_mode") val shizukuMode: String,
    @SerialName("shizuku_lifecycle") val shizukuLifecycle: String,
    @SerialName("battery_pct") val batteryPct: Int? = null,
    @SerialName("thermal_state") val thermalState: String,
    @SerialName("memory_used_ratio") val memoryUsedRatio: Float? = null,
    @SerialName("jobs_submitted") val jobsSubmitted: Long,
    @SerialName("jobs_completed") val jobsCompleted: Long,
    @SerialName("jobs_failed") val jobsFailed: Long,
    @SerialName("jobs_rejected") val jobsRejected: Long,
    @SerialName("last_error") val lastError: String? = null,
)

/** Mirrors `ResourceReading` (`resources.rs`). */
@Serializable
data class ResourceReading(
    @SerialName("battery_pct") val batteryPct: Int,
    @SerialName("is_charging") val isCharging: Boolean,
    @SerialName("battery_saver_mode") val batterySaverMode: Boolean,
    @SerialName("thermal_state") val thermalState: String,
    @SerialName("thermal_headroom") val thermalHeadroom: Float? = null,
    @SerialName("memory_used_ratio") val memoryUsedRatio: Float,
    @SerialName("shizuku_mode") val shizukuMode: String,
    /** Device temperature in °C when the public battery broadcast provides it. */
    @SerialName("temperature_c") val temperatureC: Float? = null,
    /** Cumulative network RX bytes from Android TrafficStats (permission-free). */
    @SerialName("network_rx_bytes_total") val networkRxBytesTotal: Long? = null,
    /** Cumulative network TX bytes from Android TrafficStats (permission-free). */
    @SerialName("network_tx_bytes_total") val networkTxBytesTotal: Long? = null,
)

/** Mirrors `ResourceVerdict` (`resources.rs`, tagged by `verdict`). */
@Serializable
data class ResourceVerdict(
    val verdict: String,
    val reason: String? = null,
) {
    val isHealthy: Boolean get() = verdict == "healthy"
    val acceptsJobs: Boolean get() = verdict == "healthy" || verdict == "degraded"
}

/** The `{"cancelled": bool}` response from `cancelJob`. */
@Serializable
private data class CancelResponse(val cancelled: Boolean)

/** The `{"shizuku_mode": "..."}` response from `updateShizuku`. */
@Serializable
private data class ShizukuModeResponse(@SerialName("shizuku_mode") val shizukuMode: String)

/** Response from `startWorkerListener`. */
@Serializable
data class ListenerResponse(
    val status: String,
    val address: String? = null,
    val reason: String? = null,
)

/** Response from `pairingPayload`. */
@Serializable
data class PairingResponse(
    val status: String,
    val qr: String? = null,
    /** Compact `tm1:` copy/paste pairing key (same verified payload as the QR). */
    val key: String? = null,
    @SerialName("device_id") val deviceId: String? = null,
    val fingerprint: String? = null,
    val reason: String? = null,
)

/** Response from `pairPeerQr`. */
@Serializable
data class PairPeerResponse(
    val status: String,
    @SerialName("device_id") val deviceId: String? = null,
    val reason: String? = null,
)

/** Kotlin-side Shizuku probe result passed to [TetraMeshBridge.updateShizuku]. */
data class ShizukuProbe(
    val installed: Boolean,
    val running: Boolean,
    val granted: Boolean,
    val advancedConsent: Boolean,
    val apiLevel: Int,
)
