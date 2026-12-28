//! JNI entry points for the Android app (Section 21.3).
//!
//! The Kotlin `TetraMeshBridge` object (see
//! `android/app/src/main/java/com/romainlabs/tetramesh/TetraMeshBridge.kt`)
//! declares these as `external fun`s and the native library (`libtetramesh.so`)
//! implements them here.
//!
//! Function names follow the JNI convention
//! `Java_<package>_TetraMeshBridge_<method>`:
//!
//! - [`Java_com_romainlabs_tetramesh_TetraMeshBridge_initialize`]
//! - [`Java_com_romainlabs_tetramesh_TetraMeshBridge_submitJob`]
//! - [`Java_com_romainlabs_tetramesh_TetraMeshBridge_cancelJob`]
//! - [`Java_com_romainlabs_tetramesh_TetraMeshBridge_getStatus`]
//! - [`Java_com_romainlabs_tetramesh_TetraMeshBridge_shutdown`]
//! - [`Java_com_romainlabs_tetramesh_TetraMeshBridge_updateShizuku`]
//! - [`Java_com_romainlabs_tetramesh_TetraMeshBridge_updateResources`]
//!
//! Every function exchanges JSON `String`s with Kotlin so there is a single,
//! well-defined serialisation boundary (Section 21.3).
//!
//! The actual `#[no_mangle] extern "system"` symbols are only compiled when the
//! `jni-bridge` feature is enabled (i.e. when building for an Android target).
//! The pure-Rust driver ([`NativeBridge`]) that they delegate to is always
//! compiled and unit-tested on the host.

use std::sync::OnceLock;

use crate::app::{AndroidConfig, AndroidWorkerApp};
use crate::network::{start_worker_server, WorkerServer};
use crate::resources::ResourceReading;

/// The single native worker instance shared by all JNI calls. A [`OnceLock`]
/// gives us a stable `&'static` handle without unsafe globals.
static WORKER: OnceLock<std::sync::Arc<AndroidWorkerApp>> = OnceLock::new();

/// The Tokio runtime used to drive the async backend from synchronous JNI
/// entry points.
static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

/// The active worker TLS/TMP listener (M8). Guarded by a Tokio mutex so the
/// synchronous JNI driver can start/stop it through the shared runtime.
static SERVER: OnceLock<tokio::sync::Mutex<Option<WorkerServer>>> = OnceLock::new();

fn server_slot() -> &'static tokio::sync::Mutex<Option<WorkerServer>> {
    SERVER.get_or_init(|| tokio::sync::Mutex::new(None))
}

/// Pure-Rust driver behind the JNI functions. Kept separate so it can be
/// unit-tested on the host without a JVM.
pub struct NativeBridge;

impl NativeBridge {
    /// Obtain (creating if necessary) the process-wide worker instance.
    fn worker() -> &'static std::sync::Arc<AndroidWorkerApp> {
        WORKER.get_or_init(AndroidWorkerApp::new)
    }

    /// Obtain (creating if necessary) the shared Tokio runtime.
    fn runtime() -> &'static tokio::runtime::Runtime {
        RUNTIME.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_name("tetramesh-native")
                .build()
                .expect("failed to build Tokio runtime for Android native worker")
        })
    }

    /// Drive an async future to completion on the shared runtime.
    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        Self::runtime().block_on(fut)
    }

    /// `initialize(configJson)` — Section 21.3.
    pub fn initialize(config_json: &str) -> String {
        let cfg: AndroidConfig = match serde_json::from_str(config_json) {
            Ok(c) => c,
            Err(e) => {
                return serde_json::json!({
                    "status": "error",
                    "reason": format!("invalid config: {e}")
                })
                .to_string()
            }
        };
        match Self::block_on(Self::worker().initialize(cfg)) {
            Ok(()) => {
                let status = Self::block_on(Self::worker().status());
                serde_json::to_string(&status).unwrap_or_else(|e| error_json(&e.to_string()))
            }
            Err(e) => error_json(&e),
        }
    }

    /// `submitJob(jobJson)` — Section 21.3.
    pub fn submit_job(job_json: &str) -> String {
        Self::block_on(Self::worker().submit_job(job_json))
    }

    /// `cancelJob(jobId)` — Section 21.3.
    pub fn cancel_job(job_id: &str) -> String {
        let cancelled = Self::block_on(Self::worker().cancel_job(job_id));
        serde_json::json!({ "cancelled": cancelled }).to_string()
    }

    /// `getStatus()` — Section 21.3.
    pub fn get_status() -> String {
        let status = Self::block_on(Self::worker().status());
        serde_json::to_string(&status).unwrap_or_else(|e| error_json(&e.to_string()))
    }

    /// `shutdown()` — Section 21.3.
    pub fn shutdown() -> String {
        Self::block_on(Self::worker().shutdown())
    }

    /// `updateShizuku(installed, running, granted, advancedConsent, apiLevel)`.
    ///
    /// Not in the minimal Section 21.3 interface, but required by Section 18.2
    /// step 1-2 (the Kotlin side performs the probe and reports it here).
    pub fn update_shizuku(
        installed: bool,
        running: bool,
        granted: bool,
        advanced_consent: bool,
        api_level: i32,
    ) -> String {
        let mode = Self::block_on(Self::worker().update_shizuku(
            installed,
            running,
            granted,
            advanced_consent,
            api_level,
        ));
        serde_json::json!({ "shizuku_mode": mode }).to_string()
    }

    /// `updateResources(readingJson)` — Section 22.
    pub fn update_resources(reading_json: &str) -> String {
        let reading: ResourceReading = match serde_json::from_str(reading_json) {
            Ok(r) => r,
            Err(e) => return error_json(&format!("invalid resource reading: {e}")),
        };
        Self::block_on(Self::worker().update_resources(reading))
    }

    /// `startWorkerListener(bindAddress)` — bind the mutual-TLS TMP listener.
    /// `bindAddress` is `ip:port` (port 0 picks an ephemeral port).
    pub fn start_worker_listener(bind_addr: &str) -> String {
        let addr: std::net::SocketAddr = match bind_addr.trim().parse() {
            Ok(a) => a,
            Err(e) => return error_json(&format!("invalid bind address: {e}")),
        };
        Self::block_on(async {
            let mut slot = server_slot().lock().await;
            if let Some(old) = slot.take() {
                old.shutdown().await;
            }
            match start_worker_server(Self::worker().clone(), addr).await {
                Ok(server) => {
                    let local = server.local_addr();
                    *slot = Some(server);
                    serde_json::json!({
                        "status": "listening",
                        "address": local.to_string()
                    })
                    .to_string()
                }
                Err(e) => error_json(&e),
            }
        })
    }

    /// Stop the worker listener, if running.
    pub fn stop_worker_listener() -> String {
        Self::block_on(async {
            let mut slot = server_slot().lock().await;
            if let Some(server) = slot.take() {
                server.shutdown().await;
            }
            serde_json::json!({ "status": "stopped" }).to_string()
        })
    }

    /// Build this device's QR pairing payload (Sections 31.2, 36.4). The
    /// optional address is advertised as the listener endpoint.
    pub fn pairing_payload(address: &str) -> String {
        let addr = if address.trim().is_empty() {
            None
        } else {
            match address.trim().parse::<std::net::SocketAddr>() {
                Ok(a) => Some(a),
                Err(e) => return error_json(&format!("invalid address: {e}")),
            }
        };
        Self::block_on(async {
            let payload = Self::worker().pairing_payload(addr).await;
            match (
                payload.to_qr_string(),
                payload.to_pairing_key(),
            ) {
                (Ok(qr), Ok(key)) => serde_json::json!({
                    "status": "ok",
                    "qr": qr,
                    "key": key,
                    "device_id": payload.device_id.0,
                    "fingerprint": payload.fingerprint
                })
                .to_string(),
                (Err(e), _) | (_, Err(e)) => error_json(&e.to_string()),
            }
        })
    }

    /// Pin a peer certificate from a scanned QR payload (Section 36.4).
    pub fn pair_peer_qr(qr: &str) -> String {
        Self::block_on(async {
            match Self::worker().pair_peer_qr(qr).await {
                Ok(device_id) => serde_json::json!({
                    "status": "paired",
                    "device_id": device_id.0
                })
                .to_string(),
                Err(e) => error_json(&e),
            }
        })
    }

    /// Fixed warmup/boost job sent from this phone to a paired PC worker.
    pub fn peer_boost(address: &str, peer_device_id: &str) -> String {
        Self::block_on(async {
            match crate::peer::boost_peer(Self::worker(), address, peer_device_id).await {
                Ok(result) => serde_json::to_string(&result)
                    .unwrap_or_else(|e| error_json(&e.to_string())),
                Err(e) => error_json(&e),
            }
        })
    }

    /// Generic allowlisted job sent from this phone to a paired PC worker.
    pub fn peer_submit_job(
        address: &str,
        peer_device_id: &str,
        operation: &str,
        input_base64: &str,
    ) -> String {
        let input = match crate::app::base64_decode(input_base64) {
            Ok(bytes) => bytes,
            Err(e) => return error_json(&format!("invalid input_base64: {e}")),
        };
        Self::block_on(async {
            match crate::peer::submit_peer_job(
                Self::worker(),
                address,
                peer_device_id,
                operation,
                &input,
            )
            .await
            {
                Ok(result) => serde_json::to_string(&result)
                    .unwrap_or_else(|e| error_json(&e.to_string())),
                Err(e) => error_json(&e),
            }
        })
    }
}

fn error_json(reason: &str) -> String {
    serde_json::json!({ "status": "error", "reason": reason }).to_string()
}

// ---------------------------------------------------------------------------
// `#[no_mangle]` JNI entry points (compiled only with the `jni-bridge` feature)
// ---------------------------------------------------------------------------

#[cfg(feature = "jni-bridge")]
mod externs {
    use super::NativeBridge;
    use jni::objects::{JClass, JString};
    use jni::sys::jstring;
    use jni::JNIEnv;

    /// Read a `JString` argument as a Rust `String`, or `""` on failure.
    fn jstring_to_string(env: &mut JNIEnv, s: &JString) -> String {
        env.get_string(s)
            .map(|s| s.into())
            .unwrap_or_default()
    }

    /// Turn a Rust `String` into a `jstring`, returning a null pointer on error.
    fn string_to_jstring(env: &mut JNIEnv, s: String) -> jstring {
        env.new_string(s)
            .map(|s| s.into_raw())
            .unwrap_or(std::ptr::null_mut())
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_initialize(
        mut env: JNIEnv,
        _class: JClass,
        config_json: JString,
    ) -> jstring {
        let cfg = jstring_to_string(&mut env, &config_json);
        string_to_jstring(&mut env, NativeBridge::initialize(&cfg))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_submitJob(
        mut env: JNIEnv,
        _class: JClass,
        job_json: JString,
    ) -> jstring {
        let json = jstring_to_string(&mut env, &job_json);
        string_to_jstring(&mut env, NativeBridge::submit_job(&json))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_nativeCancelJob(
        mut env: JNIEnv,
        _class: JClass,
        job_id: JString,
    ) -> jstring {
        let id = jstring_to_string(&mut env, &job_id);
        string_to_jstring(&mut env, NativeBridge::cancel_job(&id))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_nativeGetStatus(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        string_to_jstring(&mut env, NativeBridge::get_status())
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_nativeShutdown(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        string_to_jstring(&mut env, NativeBridge::shutdown())
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_updateShizuku(
        mut env: JNIEnv,
        _class: JClass,
        installed: jni::sys::jboolean,
        running: jni::sys::jboolean,
        granted: jni::sys::jboolean,
        advanced_consent: jni::sys::jboolean,
        api_level: jni::sys::jint,
    ) -> jstring {
        let response = NativeBridge::update_shizuku(
            installed != 0,
            running != 0,
            granted != 0,
            advanced_consent != 0,
            api_level,
        );
        string_to_jstring(&mut env, response)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_updateResources(
        mut env: JNIEnv,
        _class: JClass,
        reading_json: JString,
    ) -> jstring {
        let json = jstring_to_string(&mut env, &reading_json);
        string_to_jstring(&mut env, NativeBridge::update_resources(&json))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_startWorkerListener(
        mut env: JNIEnv,
        _class: JClass,
        bind_addr: JString,
    ) -> jstring {
        let addr = jstring_to_string(&mut env, &bind_addr);
        string_to_jstring(&mut env, NativeBridge::start_worker_listener(&addr))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_stopWorkerListener(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        string_to_jstring(&mut env, NativeBridge::stop_worker_listener())
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_pairingPayload(
        mut env: JNIEnv,
        _class: JClass,
        address: JString,
    ) -> jstring {
        let addr = jstring_to_string(&mut env, &address);
        string_to_jstring(&mut env, NativeBridge::pairing_payload(&addr))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_pairPeerQr(
        mut env: JNIEnv,
        _class: JClass,
        qr: JString,
    ) -> jstring {
        let qr = jstring_to_string(&mut env, &qr);
        string_to_jstring(&mut env, NativeBridge::pair_peer_qr(&qr))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_peerBoost(
        mut env: JNIEnv,
        _class: JClass,
        address: JString,
        peer_device_id: JString,
    ) -> jstring {
        let addr = jstring_to_string(&mut env, &address);
        let peer = jstring_to_string(&mut env, &peer_device_id);
        string_to_jstring(&mut env, NativeBridge::peer_boost(&addr, &peer))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_peerSubmitJob(
        mut env: JNIEnv,
        _class: JClass,
        address: JString,
        peer_device_id: JString,
        operation: JString,
        input_base64: JString,
    ) -> jstring {
        let addr = jstring_to_string(&mut env, &address);
        let peer = jstring_to_string(&mut env, &peer_device_id);
        let op = jstring_to_string(&mut env, &operation);
        let input = jstring_to_string(&mut env, &input_base64);
        string_to_jstring(
            &mut env,
            NativeBridge::peer_submit_job(&addr, &peer, &op, &input),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::NativeBridge;
    use std::sync::Mutex;

    // The `NativeBridge` wraps a process-global singleton (`WORKER`), so tests
    // that mutate it must not run concurrently. This mutex serialises them.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    /// Acquire the serialisation lock, tolerating poisoning from a test that
    /// panicked while holding it.
    fn lock() -> std::sync::MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reset the shared worker to a known state (device id + nominal battery).
    fn reset(device_id: &str) {
        let cfg = serde_json::json!({ "device_id": device_id }).to_string();
        let resp = NativeBridge::initialize(&cfg);
        assert!(resp.contains(device_id), "initialize response: {resp}");
        // Restore a healthy reading so a low-battery test cannot leak.
        // NB: `shizuku_mode` deserialises as the crate-local snake_case enum.
        let reading = serde_json::json!({
            "battery_pct": 100,
            "is_charging": false,
            "battery_saver_mode": false,
            "thermal_state": "Normal",
            "thermal_headroom": null,
            "memory_used_ratio": 0.1,
            "shizuku_mode": "unavailable"
        })
        .to_string();
        let _ = NativeBridge::update_resources(&reading);
    }

    #[test]
    fn initialize_then_status_roundtrip() {
        let _guard = lock();
        reset("android-jni-test");

        let status = NativeBridge::get_status();
        assert!(status.contains("\"initialized\":true"));
        assert!(status.contains("android-jni-test"));
    }

    #[test]
    fn initialize_with_bad_json_errors() {
        let _guard = lock();
        let resp = NativeBridge::initialize("not json");
        assert!(resp.contains("\"status\":\"error\""));
    }

    #[test]
    fn submit_job_via_bridge() {
        let _guard = lock();
        reset("submit-test");
        let job = serde_json::json!({
            "operation": "sha256",
            "input_base64": "aGVsbG8="
        })
        .to_string();
        let out = NativeBridge::submit_job(&job);
        assert!(out.contains("\"status\":\"completed\""), "out: {out}");
    }

    #[test]
    fn cancel_and_shutdown_return_json() {
        let _guard = lock();
        reset("cancel-test");
        let cancelled = NativeBridge::cancel_job("00000000-0000-0000-0000-000000000000");
        assert!(cancelled.contains("cancelled"));
        let shutdown = NativeBridge::shutdown();
        assert!(shutdown.contains("shutdown"));
    }

    #[test]
    fn update_shizuku_and_resources() {
        let _guard = lock();
        reset("shizuku-test");

        // Confirm the API boundary accepts a well-formed reading.
        let reading = serde_json::json!({
            "battery_pct": 80,
            "is_charging": false,
            "battery_saver_mode": false,
            "thermal_state": "Normal",
            "thermal_headroom": null,
            "memory_used_ratio": 0.4,
            "shizuku_mode": "standard"
        })
        .to_string();
        let verdict = NativeBridge::update_resources(&reading);
        // A healthy reading must not serialize as an error envelope.
        assert!(!verdict.contains("\"status\":\"error\""), "verdict: {verdict}");

        // The Shizuku probe path transitions the mode to STANDARD.
        let mode = NativeBridge::update_shizuku(true, true, true, false, 34);
        assert!(mode.contains("standard"), "mode: {mode}");
    }

    #[test]
    fn pairing_and_listener_bridge_roundtrip() {
        let _guard = lock();
        reset("pairing-test");

        let payload = NativeBridge::pairing_payload("127.0.0.1:5555");
        assert!(payload.contains("\"status\":\"ok\""), "payload: {payload}");
        assert!(payload.contains("pairing-test"), "payload: {payload}");
        assert!(payload.contains("127.0.0.1:5555"), "payload: {payload}");
        assert!(payload.contains("\"key\":\"tm1:"), "payload: {payload}");

        let listener = NativeBridge::start_worker_listener("127.0.0.1:0");
        assert!(listener.contains("\"status\":\"listening\""), "{listener}");
        let stopped = NativeBridge::stop_worker_listener();
        assert!(stopped.contains("\"status\":\"stopped\""), "{stopped}");
    }
}
