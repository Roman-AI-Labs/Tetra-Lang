//! Optional TetraKernel runtime integration (Section 23).
//!
//! TetraKernel is an **optional** C library (`libtetrakernel.so` /
//! `tetrakernel.dll`). This module dynamically loads it at runtime, verifies
//! its version and ABI, exposes safe Rust wrappers, and always falls back to
//! the pure-Rust implementation when it is missing, disabled, or incompatible.
//!
//! The public ABI implemented here matches
//! `tetra_kernel/android/app/src/main/jni/include/tetrakernel.h` exactly. The
//! TetraKernel project itself is never modified.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Expected TetraKernel ABI version (matches `TK_VERSION_STR` in the header).
pub const EXPECTED_TETRAKERNEL_VERSION: &str = "0.1.0";

/// TetraKernel ring capacity limits from the public header.
pub const TK_RING_MIN_CAPACITY: u64 = 64;
pub const TK_RING_MAX_CAPACITY: u64 = 1024 * 1024;
/// Maximum memo cache bytes from the public header (`TK_MEMO_MAX_BYTES`).
pub const TK_MEMO_MAX_BYTES: usize = 256 * 1024 * 1024;
/// Error code for a missing memo entry (`TK_ERR_NOTFOUND`).
pub const TK_ERR_NOTFOUND: i32 = -7;
/// Ring flags from `tetrakernel.h`.
pub const TK_RING_F_NONE: u64 = 0;
pub const TK_RING_F_WRITABLE: u64 = 1;
pub const TK_RING_F_READABLE: u64 = 2;
pub const TK_RING_F_PERSIST: u64 = 4;

/// Features detected from the loaded library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TkFeatures {
    pub arena: bool,
    pub ring: bool,
    pub memo: bool,
    pub batch_ops: bool,
    pub avx2: bool,
}

/// Runtime acceleration mode (Section 23.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TetraKernelMode {
    Software,
    Accelerated(TkFeatures),
}

/// Errors from loading or calling TetraKernel.
#[derive(Debug, thiserror::Error)]
pub enum TkLoadError {
    #[error("TetraKernel disabled by kill-switch (TK_DISABLE=1 or TK_ENABLE=0)")]
    Disabled,
    #[error("TetraKernel library not found")]
    NotFound,
    #[error("failed to load TetraKernel library {path}: {reason}")]
    LoadFailed { path: String, reason: String },
    #[error("missing TetraKernel symbol {0}")]
    SymbolMissing(String),
    #[error("TetraKernel version mismatch: expected {expected}, got {actual}")]
    VersionMismatch { expected: String, actual: String },
    #[error("TetraKernel ABI validation failed: {0}")]
    InvalidAbi(String),
    #[error("TetraKernel call failed with error code {0}")]
    CallFailed(i32),
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

/// Error returned by a safe TetraKernel operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TkError(pub i32);

impl std::fmt::Display for TkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TetraKernel error code {}", self.0)
    }
}

impl std::error::Error for TkError {}

fn check_code(code: i32) -> Result<(), TkError> {
    if code == 0 {
        Ok(())
    } else {
        Err(TkError(code))
    }
}

// ---------------------------------------------------------------------------
// C ABI structs (must match tetrakernel.h exactly)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TkArenaTelemetry {
    pub arena_alloc_count: u64,
    pub arena_free_count: u64,
    pub arena_bytes_used: u64,
    pub arena_fallback_count: u64,
    pub arena_oversize_count: u64,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TkRingTelemetry {
    pub ring_push_count: u64,
    pub ring_pop_count: u64,
    pub ring_full_count: u64,
    pub ring_empty_count: u64,
    pub ring_corrupt_count: u64,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TkMemoTelemetry {
    pub memo_lookups: u64,
    pub memo_hits: u64,
    pub memo_misses: u64,
    pub memo_evictions: u64,
    pub memo_bytes_cached: u64,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TkTelemetrySnapshot {
    pub wall_ms: u64,
    pub arena: TkArenaTelemetry,
    pub ring: TkRingTelemetry,
    pub memo: TkMemoTelemetry,
}

#[repr(C)]
#[allow(dead_code)]
struct TkRingHeader {
    magic: u64,
    version: u64,
    head: u64,
    tail: u64,
    capacity: u64,
    slot_size: u64,
    flags: u64,
    name: [c_char; 64],
    _reserved: [u8; 128],
}

// ---------------------------------------------------------------------------
// Dynamic loader (Unix dlopen; non-Unix falls back to software)
// ---------------------------------------------------------------------------

type FnArenaInit = unsafe extern "C" fn(u64, usize) -> i32;
type FnArenaFini = unsafe extern "C" fn(u64) -> i32;
type FnArenaTelemetry = unsafe extern "C" fn(*mut TkArenaTelemetry) -> i32;
type FnRingCreate =
    unsafe extern "C" fn(*const c_char, u64, u64, u64, *mut *mut TkRingHeader) -> i32;
type FnRingAttach = unsafe extern "C" fn(*const c_char, u64, *mut *mut TkRingHeader) -> i32;
type FnRingDetach = unsafe extern "C" fn(*mut TkRingHeader) -> i32;
type FnRingPush = unsafe extern "C" fn(*mut TkRingHeader, *const c_void) -> i32;
type FnRingPop = unsafe extern "C" fn(*mut TkRingHeader, *mut c_void) -> i32;
type FnRingTelemetry =
    unsafe extern "C" fn(*mut TkRingHeader, *mut TkRingTelemetry) -> i32;
type FnMemoSetEnabled = unsafe extern "C" fn(bool);
type FnMemoLookup =
    unsafe extern "C" fn(u64, *mut *const c_void, *mut usize) -> i32;
type FnMemoStore = unsafe extern "C" fn(u64, *const c_void, usize) -> i32;
type FnMemoClear = unsafe extern "C" fn() -> i32;
type FnMemoTelemetry = unsafe extern "C" fn(*mut TkMemoTelemetry) -> i32;
type FnCoalesceFlush = unsafe extern "C" fn() -> i32;
type FnCoalesceWrite = unsafe extern "C" fn(u64, *const c_void, usize) -> i32;
type FnBatchCopy = unsafe extern "C" fn(*mut c_void, *const c_void, usize);
type FnBatchXor = unsafe extern "C" fn(*mut c_void, usize, u64) -> i32;
type FnHasAvx2 = unsafe extern "C" fn() -> c_int;
type FnTelemetrySnapshot = unsafe extern "C" fn(*mut TkTelemetrySnapshot) -> i32;
type FnVersion = unsafe extern "C" fn() -> *const c_char;
type FnVersionTuple = unsafe extern "C" fn(*mut c_int, *mut c_int, *mut c_int) -> ();

struct TkFns {
    arena_init: FnArenaInit,
    arena_fini: FnArenaFini,
    arena_telemetry: FnArenaTelemetry,
    ring_create: FnRingCreate,
    ring_attach: FnRingAttach,
    ring_detach: FnRingDetach,
    ring_push: FnRingPush,
    ring_pop: FnRingPop,
    ring_telemetry: FnRingTelemetry,
    memo_set_enabled: FnMemoSetEnabled,
    memo_lookup: FnMemoLookup,
    memo_store: FnMemoStore,
    memo_clear: FnMemoClear,
    memo_telemetry: FnMemoTelemetry,
    coalesce_flush: FnCoalesceFlush,
    coalesce_write: FnCoalesceWrite,
    batch_copy: FnBatchCopy,
    batch_xor_transform: FnBatchXor,
    has_avx2: FnHasAvx2,
    telemetry_snapshot: FnTelemetrySnapshot,
    version: FnVersion,
    version_tuple: FnVersionTuple,
}

struct TkLibrary {
    handle: *mut c_void,
    fns: TkFns,
}

// SAFETY: `dlopen` handles are process-wide and the C API functions are
// stateless/thread-safe per the public header; `TkLibrary` only wraps the
// handle and function pointers.
unsafe impl Send for TkLibrary {}
unsafe impl Sync for TkLibrary {}

impl Drop for TkLibrary {
    fn drop(&mut self) {
        // SAFETY: `handle` came from a successful `dlopen` and is closed once.
        unsafe {
            libc::dlclose(self.handle);
        }
    }
}

#[cfg(unix)]
fn load_symbol<T: Copy>(handle: *mut c_void, name: &str) -> Result<T, TkLoadError> {
    let cname = CString::new(name).map_err(|_| TkLoadError::SymbolMissing(name.to_string()))?;
    // SAFETY: `handle` is a valid dlopen handle and `cname` is NUL-terminated.
    let ptr = unsafe { libc::dlsym(handle, cname.as_ptr()) };
    if ptr.is_null() {
        return Err(TkLoadError::SymbolMissing(name.to_string()));
    }
    if std::mem::size_of::<T>() != std::mem::size_of::<*mut c_void>() {
        return Err(TkLoadError::InvalidAbi(format!(
            "function pointer size mismatch for symbol {name}"
        )));
    }
    // SAFETY: the symbol is a C function pointer of type `T` (same size as a
    // data pointer on the supported ABI), and the caller provides the exact
    // signature from tetrakernel.h.
    Ok(unsafe { std::mem::transmute_copy(&ptr) })
}

#[cfg(not(unix))]
fn load_symbol<T: Copy>(_handle: *mut c_void, name: &str) -> Result<T, TkLoadError> {
    Err(TkLoadError::InvalidAbi(format!(
        "dynamic loading not supported on this platform (symbol {name})"
    )))
}

/// Whether the TetraKernel kill-switch is active (Section 23.6).
pub fn is_tetrakernel_disabled() -> bool {
    let disabled = std::env::var("TK_DISABLE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let disabled_by_enable = std::env::var("TK_ENABLE")
        .map(|v| v == "0" || v.eq_ignore_ascii_case("false"))
        .unwrap_or(false);
    disabled || disabled_by_enable
}

/// Default library search paths (Section 23.2).
pub fn default_library_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    // Explicit overrides: TetraMesh-specific first, then TetraKernel's own
    // env.conf variable (`TK_LIB_PATH`) so installed TetraKernel deployments
    // are discovered without extra configuration.
    for var in ["TETRAMESH_TETRAKERNEL_PATH", "TK_LIB_PATH"] {
        if let Ok(explicit) = std::env::var(var) {
            if !explicit.trim().is_empty() {
                let path = PathBuf::from(explicit);
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        for relative in [
            ".tetramesh/libtetrakernel.so",
            ".local/lib/libtetrakernel.so",
            ".local/share/tetramesh/libtetrakernel.so",
        ] {
            let path = PathBuf::from(&home).join(relative);
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths.push(PathBuf::from("/data/local/tmp/libtetrakernel.so"));
    paths.push(PathBuf::from("libtetrakernel.so"));
    paths
}

/// The safe Rust wrapper around a loaded TetraKernel library (Section 23.4).
pub struct TetraKernel {
    lib: Arc<TkLibrary>,
    version: String,
    features: TkFeatures,
    path: PathBuf,
}

impl TetraKernel {
    /// Load TetraKernel from the standard search paths, returning `Ok(None)`
    /// if no library is installed or the kill-switch is active.
    pub fn load_optional() -> Option<Self> {
        if is_tetrakernel_disabled() {
            return None;
        }
        for path in default_library_paths() {
            if path.exists() {
                if let Ok(kernel) = Self::load_from_path(&path) {
                    return Some(kernel);
                }
            }
        }
        None
    }

    /// Load TetraKernel from an explicit path, validating version and ABI.
    pub fn load_from_path(path: &Path) -> Result<Self, TkLoadError> {
        if is_tetrakernel_disabled() {
            return Err(TkLoadError::Disabled);
        }
        #[cfg(unix)]
        {
            let path_str = path.to_string_lossy().to_string();
            let cpath = CString::new(path_str.clone())
                .map_err(|_| TkLoadError::LoadFailed {
                    path: path_str.clone(),
                    reason: "path contains NUL".into(),
                })?;
            // SAFETY: `cpath` is NUL-terminated; flags are standard dlopen flags.
            let handle = unsafe {
                libc::dlopen(
                    cpath.as_ptr(),
                    libc::RTLD_NOW | libc::RTLD_LOCAL,
                )
            };
            if handle.is_null() {
                // SAFETY: dlerror returns a NUL-terminated string or null.
                let err = unsafe {
                    let p = libc::dlerror();
                    if p.is_null() {
                        "unknown dlopen error".to_string()
                    } else {
                        CStr::from_ptr(p).to_string_lossy().into_owned()
                    }
                };
                return Err(TkLoadError::LoadFailed {
                    path: path_str,
                    reason: err,
                });
            }

            // `handle` is a valid dlopen handle; all symbols below are from
            // the public tetrakernel.h ABI and checked for presence.
            let fns = TkFns {
                arena_init: load_symbol(handle, "tk_arena_init")?,
                arena_fini: load_symbol(handle, "tk_arena_fini")?,
                arena_telemetry: load_symbol(handle, "tk_arena_telemetry")?,
                ring_create: load_symbol(handle, "tk_ring_create")?,
                ring_attach: load_symbol(handle, "tk_ring_attach")?,
                ring_detach: load_symbol(handle, "tk_ring_detach")?,
                ring_push: load_symbol(handle, "tk_ring_push")?,
                ring_pop: load_symbol(handle, "tk_ring_pop")?,
                ring_telemetry: load_symbol(handle, "tk_ring_telemetry")?,
                memo_set_enabled: load_symbol(handle, "tk_memo_set_enabled")?,
                memo_lookup: load_symbol(handle, "tk_memo_lookup")?,
                memo_store: load_symbol(handle, "tk_memo_store")?,
                memo_clear: load_symbol(handle, "tk_memo_clear")?,
                memo_telemetry: load_symbol(handle, "tk_memo_telemetry")?,
                coalesce_flush: load_symbol(handle, "tk_coalesce_flush")?,
                coalesce_write: load_symbol(handle, "tk_coalesce_write")?,
                batch_copy: load_symbol(handle, "tk_batch_copy")?,
                batch_xor_transform: load_symbol(handle, "tk_batch_xor_transform")?,
                has_avx2: load_symbol(handle, "tk_has_avx2")?,
                telemetry_snapshot: load_symbol(handle, "tk_telemetry_snapshot")?,
                version: load_symbol(handle, "tk_version")?,
                version_tuple: load_symbol(handle, "tk_version_tuple")?,
            };
            let lib = Arc::new(TkLibrary { handle, fns });

            // Version verification (Section 23.2 step 3).
            // SAFETY: `tk_version` returns a valid static NUL-terminated string.
            let version_ptr = unsafe { (lib.fns.version)() };
            if version_ptr.is_null() {
                return Err(TkLoadError::InvalidAbi("tk_version returned null".into()));
            }
            // SAFETY: non-null pointer from the library; valid for program lifetime.
            let version = unsafe { CStr::from_ptr(version_ptr) }
                .to_string_lossy()
                .into_owned();
            if version != EXPECTED_TETRAKERNEL_VERSION {
                return Err(TkLoadError::VersionMismatch {
                    expected: EXPECTED_TETRAKERNEL_VERSION.to_string(),
                    actual: version,
                });
            }
            let (mut major, mut minor, mut patch) = (-1i32, -1i32, -1i32);
            // SAFETY: all three pointers are valid for writes.
            unsafe {
                (lib.fns.version_tuple)(&mut major, &mut minor, &mut patch);
            }
            if (major, minor, patch) != (0, 1, 0) {
                return Err(TkLoadError::VersionMismatch {
                    expected: "0.1.0".into(),
                    actual: format!("{major}.{minor}.{patch}"),
                });
            }

            // ABI probe: telemetry snapshot must succeed and zeroed fields.
            let mut snapshot = TkTelemetrySnapshot::default();
            // SAFETY: snapshot is a valid writable struct matching the C ABI.
            let code = unsafe { (lib.fns.telemetry_snapshot)(&mut snapshot) };
            check_code(code).map_err(|e| {
                TkLoadError::InvalidAbi(format!("tk_telemetry_snapshot failed: {e}"))
            })?;

            // Feature probe: arena init/fini round trip (Section 23.2 step 4).
            // SAFETY: phase 254 and 4096 bytes are valid probe arguments.
            let arena_probe = unsafe { (lib.fns.arena_init)(254, 4096) } == 0;
            if arena_probe {
                // SAFETY: matching fini for the successful init above.
                let _ = unsafe { (lib.fns.arena_fini)(254) };
            }
            // SAFETY: tk_has_avx2 takes no arguments and returns an int.
            let avx2 = unsafe { (lib.fns.has_avx2)() != 0 };
            let features = TkFeatures {
                arena: arena_probe,
                ring: true,
                memo: true,
                batch_ops: true,
                avx2,
            };

            Ok(Self {
                lib,
                version,
                features,
                path: path.to_path_buf(),
            })
        }
        #[cfg(not(unix))]
        {
            Err(TkLoadError::InvalidAbi(format!(
                "dynamic loading not supported on this platform ({})",
                path.display()
            )))
        }
    }

    /// The detected acceleration mode.
    pub fn mode(&self) -> TetraKernelMode {
        TetraKernelMode::Accelerated(self.features)
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn features(&self) -> TkFeatures {
        self.features
    }

    /// The filesystem path the loaded TetraKernel library came from.
    pub fn library_path(&self) -> &Path {
        &self.path
    }

    pub fn has_avx2(&self) -> bool {
        // SAFETY: no arguments; returns an int.
        unsafe { (self.lib.fns.has_avx2)() != 0 }
    }

    /// Initialise the phase-scoped arena for `phase_id`.
    pub fn arena_init(&self, phase_id: u64, capacity: usize) -> Result<(), TkError> {
        if phase_id > 255 {
            return Err(TkError(-3));
        }
        // SAFETY: valid scalar arguments; C function only touches its arena state.
        check_code(unsafe { (self.lib.fns.arena_init)(phase_id, capacity) })
    }

    pub fn arena_fini(&self, phase_id: u64) -> Result<(), TkError> {
        if phase_id > 255 {
            return Err(TkError(-3));
        }
        // SAFETY: valid scalar argument.
        check_code(unsafe { (self.lib.fns.arena_fini)(phase_id) })
    }

    pub fn arena_telemetry(&self) -> Result<TkArenaTelemetry, TkError> {
        let mut out = TkArenaTelemetry::default();
        // SAFETY: out is a valid writable struct.
        check_code(unsafe { (self.lib.fns.arena_telemetry)(&mut out) })?;
        Ok(out)
    }

    /// Create a zero-copy ring buffer. The returned handle detaches on drop.
    pub fn create_ring(
        &self,
        name: &str,
        capacity: u64,
        slot_size: u64,
        flags: u64,
    ) -> Result<TkRingHandle, TkLoadError> {
        if name.is_empty() || name.contains('\0') {
            return Err(TkLoadError::InvalidArgument("invalid ring name".into()));
        }
        if !(TK_RING_MIN_CAPACITY..=TK_RING_MAX_CAPACITY).contains(&capacity) {
            return Err(TkLoadError::InvalidArgument(format!(
                "ring capacity {capacity} outside {}..={}",
                TK_RING_MIN_CAPACITY, TK_RING_MAX_CAPACITY
            )));
        }
        if slot_size == 0 {
            return Err(TkLoadError::InvalidArgument("slot size is zero".into()));
        }
        let cname = CString::new(name)
            .map_err(|_| TkLoadError::InvalidArgument("ring name contains NUL".into()))?;
        let mut ptr: *mut TkRingHeader = std::ptr::null_mut();
        // SAFETY: cname is NUL-terminated and `ptr` is a valid out pointer.
        let code = unsafe {
            (self.lib.fns.ring_create)(
                cname.as_ptr(),
                capacity,
                slot_size,
                flags,
                &mut ptr,
            )
        };
        check_code(code).map_err(|_| TkLoadError::CallFailed(code))?;
        if ptr.is_null() {
            return Err(TkLoadError::InvalidAbi(
                "tk_ring_create returned null".into(),
            ));
        }
        Ok(TkRingHandle {
            lib: Arc::clone(&self.lib),
            ptr,
            slot_size: slot_size as usize,
        })
    }

    /// Attach to an existing named ring buffer.
    pub fn attach_ring(&self, name: &str, flags: u64) -> Result<TkRingHandle, TkLoadError> {
        if name.is_empty() || name.contains('\0') {
            return Err(TkLoadError::InvalidArgument("invalid ring name".into()));
        }
        let cname = CString::new(name)
            .map_err(|_| TkLoadError::InvalidArgument("ring name contains NUL".into()))?;
        let mut ptr: *mut TkRingHeader = std::ptr::null_mut();
        // SAFETY: cname is NUL-terminated and `ptr` is a valid out pointer.
        let code = unsafe { (self.lib.fns.ring_attach)(cname.as_ptr(), flags, &mut ptr) };
        check_code(code).map_err(|_| TkLoadError::CallFailed(code))?;
        if ptr.is_null() {
            return Err(TkLoadError::InvalidAbi(
                "tk_ring_attach returned null".into(),
            ));
        }
        // SAFETY: ptr is a valid ring header allocated/attached by the library.
        let slot_size = unsafe { (*ptr).slot_size as usize };
        Ok(TkRingHandle {
            lib: Arc::clone(&self.lib),
            ptr,
            slot_size,
        })
    }

    pub fn set_memo_enabled(&self, enabled: bool) {
        // SAFETY: scalar bool argument.
        unsafe { (self.lib.fns.memo_set_enabled)(enabled) };
    }

    pub fn memo_lookup(&self, key: u64) -> Result<Option<Vec<u8>>, TkError> {
        let mut data: *const c_void = std::ptr::null();
        let mut size: usize = 0;
        // SAFETY: both out pointers are valid for writes.
        let code = unsafe { (self.lib.fns.memo_lookup)(key, &mut data, &mut size) };
        if code == 0 {
            if data.is_null() || size == 0 {
                return Ok(Some(Vec::new()));
            }
            // SAFETY: the library returned a non-null pointer valid for `size`
            // bytes for the duration of the memo entry lookup; copy immediately.
            let bytes = unsafe { std::slice::from_raw_parts(data as *const u8, size) };
            Ok(Some(bytes.to_vec()))
        } else if code == TK_ERR_NOTFOUND {
            Ok(None)
        } else {
            Err(TkError(code))
        }
    }

    pub fn memo_store(&self, key: u64, data: &[u8]) -> Result<(), TkError> {
        if data.is_empty() {
            return Err(TkError(-3));
        }
        // SAFETY: `data` is a valid slice pointer for `data.len()` bytes.
        check_code(unsafe {
            (self.lib.fns.memo_store)(key, data.as_ptr() as *const c_void, data.len())
        })
    }

    pub fn memo_clear(&self) -> Result<(), TkError> {
        // SAFETY: no arguments.
        check_code(unsafe { (self.lib.fns.memo_clear)() })
    }

    pub fn memo_telemetry(&self) -> Result<TkMemoTelemetry, TkError> {
        let mut out = TkMemoTelemetry::default();
        // SAFETY: out is a valid writable struct.
        check_code(unsafe { (self.lib.fns.memo_telemetry)(&mut out) })?;
        Ok(out)
    }

    pub fn coalesce_write(&self, tag: u64, data: &[u8]) -> Result<(), TkError> {
        // SAFETY: `data` is valid for `data.len()` bytes.
        check_code(unsafe {
            (self.lib.fns.coalesce_write)(tag, data.as_ptr() as *const c_void, data.len())
        })
    }

    pub fn coalesce_flush(&self) -> Result<(), TkError> {
        // SAFETY: no arguments.
        check_code(unsafe { (self.lib.fns.coalesce_flush)() })
    }

    pub fn batch_copy(&self, dst: &mut [u8], src: &[u8]) -> Result<(), TkError> {
        if dst.len() != src.len() {
            return Err(TkError(-3));
        }
        if dst.is_empty() {
            return Ok(());
        }
        // SAFETY: distinct mutable/immutable slices of equal length; the C
        // function copies `count` bytes.
        unsafe {
            (self.lib.fns.batch_copy)(
                dst.as_mut_ptr() as *mut c_void,
                src.as_ptr() as *const c_void,
                dst.len(),
            );
        }
        Ok(())
    }

    pub fn batch_xor_transform(&self, data: &mut [u8], key: u64) -> Result<(), TkError> {
        if data.is_empty() {
            return Ok(());
        }
        // SAFETY: `data` is a valid mutable slice for `data.len()` bytes.
        check_code(unsafe {
            (self.lib.fns.batch_xor_transform)(
                data.as_mut_ptr() as *mut c_void,
                data.len(),
                key,
            )
        })
    }

    pub fn telemetry_snapshot(&self) -> Result<TkTelemetrySnapshot, TkError> {
        let mut out = TkTelemetrySnapshot::default();
        // SAFETY: out is a valid writable struct.
        check_code(unsafe { (self.lib.fns.telemetry_snapshot)(&mut out) })?;
        Ok(out)
    }
}

/// Owning handle to a TetraKernel ring buffer; detaches on drop.
pub struct TkRingHandle {
    lib: Arc<TkLibrary>,
    ptr: *mut TkRingHeader,
    slot_size: usize,
}

// SAFETY: the ring header is shared memory managed by TetraKernel and the
// library is thread-safe per its public contract.
unsafe impl Send for TkRingHandle {}

impl TkRingHandle {
    pub fn slot_size(&self) -> usize {
        self.slot_size
    }

    pub fn push(&self, data: &[u8]) -> Result<(), TkError> {
        if data.len() > self.slot_size {
            return Err(TkError(-10));
        }
        let mut slot = vec![0u8; self.slot_size];
        slot[..data.len()].copy_from_slice(data);
        // SAFETY: `ptr` is a valid ring header and `slot` is `slot_size` bytes.
        check_code(unsafe {
            (self.lib.fns.ring_push)(self.ptr, slot.as_ptr() as *const c_void)
        })
    }

    pub fn pop(&self) -> Result<Vec<u8>, TkError> {
        let mut slot = vec![0u8; self.slot_size];
        // SAFETY: `ptr` is valid and `slot` is a writable buffer of slot_size.
        check_code(unsafe {
            (self.lib.fns.ring_pop)(self.ptr, slot.as_mut_ptr() as *mut c_void)
        })?;
        Ok(slot)
    }

    pub fn telemetry(&self) -> Result<TkRingTelemetry, TkError> {
        let mut out = TkRingTelemetry::default();
        // SAFETY: `ptr` is valid and `out` is a writable struct.
        check_code(unsafe { (self.lib.fns.ring_telemetry)(self.ptr, &mut out) })?;
        Ok(out)
    }
}

impl Drop for TkRingHandle {
    fn drop(&mut self) {
        // SAFETY: `ptr` came from create/attach and is detached exactly once.
        unsafe {
            let _ = (self.lib.fns.ring_detach)(self.ptr);
        }
    }
}

/// Serializes tests that exercise the process-global TetraKernel memo cache so
/// parallel test threads cannot clear each other's entries.
#[cfg(test)]
pub(crate) static KERNEL_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sibling_library() -> PathBuf {
        // .../Tetra/tetra_mesh/crates/tetramesh-runtime -> .../Tetra/tetra_kernel
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tetra_kernel/build/libtetrakernel.so")
    }

    #[test]
    fn c_abi_layout_matches_tetrakernel_header() {
        use std::mem::{offset_of, size_of};
        // Struct sizes from tetra_kernel/.../include/tetrakernel.h.
        assert_eq!(size_of::<TkArenaTelemetry>(), 40);
        assert_eq!(size_of::<TkRingTelemetry>(), 40);
        assert_eq!(size_of::<TkMemoTelemetry>(), 40);
        assert_eq!(size_of::<TkTelemetrySnapshot>(), 128);
        assert_eq!(size_of::<TkRingHeader>(), 248);
        // Ring header field offsets (u64 fields, then name[64], _reserved[128]).
        assert_eq!(offset_of!(TkRingHeader, magic), 0);
        assert_eq!(offset_of!(TkRingHeader, version), 8);
        assert_eq!(offset_of!(TkRingHeader, head), 16);
        assert_eq!(offset_of!(TkRingHeader, tail), 24);
        assert_eq!(offset_of!(TkRingHeader, capacity), 32);
        assert_eq!(offset_of!(TkRingHeader, slot_size), 40);
        assert_eq!(offset_of!(TkRingHeader, flags), 48);
        assert_eq!(offset_of!(TkRingHeader, name), 56);
        assert_eq!(offset_of!(TkRingHeader, _reserved), 120);
        assert_eq!(TK_MEMO_MAX_BYTES, 256 * 1024 * 1024);
    }

    #[test]
    fn kill_switch_detection_is_pure() {
        // Environment may be unset in CI; just verify the function is callable
        // and consistent with the variables currently set.
        let disabled = is_tetrakernel_disabled();
        let expect = std::env::var("TK_DISABLE").map(|v| v == "1").unwrap_or(false)
            || std::env::var("TK_ENABLE").map(|v| v == "0").unwrap_or(false);
        assert_eq!(disabled, expect);
    }

    #[test]
    fn loads_real_tetrakernel_when_available() {
        let path = sibling_library();
        if !path.exists() || is_tetrakernel_disabled() {
            eprintln!("skipping: TetraKernel library not present or disabled");
            return;
        }
        let _guard = KERNEL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tk = TetraKernel::load_from_path(&path).expect("load TetraKernel");
        assert_eq!(tk.version(), EXPECTED_TETRAKERNEL_VERSION);
        assert!(matches!(tk.mode(), TetraKernelMode::Accelerated(_)));
        let snap = tk.telemetry_snapshot().expect("telemetry snapshot");
        assert!(snap.wall_ms > 0);

        // Safe batch copy / xor wrappers round-trip.
        let src = b"tetramesh kernel".to_vec();
        let mut dst = vec![0u8; src.len()];
        tk.batch_copy(&mut dst, &src).unwrap();
        assert_eq!(dst, src);
        let mut xor = src.clone();
        tk.batch_xor_transform(&mut xor, 0x1234).unwrap();
        assert_ne!(xor, src);
        tk.batch_xor_transform(&mut xor, 0x1234).unwrap();
        assert_eq!(xor, src);

        // Arena init/fini and telemetry.
        tk.arena_init(7, 4096).unwrap();
        let _arena = tk.arena_telemetry().unwrap();
        tk.arena_fini(7).unwrap();

        // Memo store/lookup/clear.
        tk.set_memo_enabled(true);
        tk.memo_clear().unwrap();
        let key = 0xfeed_beef_u64;
        tk.memo_store(key, b"cached-result").unwrap();
        let got = tk.memo_lookup(key).unwrap();
        assert_eq!(got.as_deref(), Some(&b"cached-result"[..]));
        tk.memo_clear().unwrap();
        assert_eq!(tk.memo_lookup(key).unwrap(), None);
    }

    #[test]
    fn ring_create_push_pop_when_supported() {
        let path = sibling_library();
        if !path.exists() || is_tetrakernel_disabled() {
            eprintln!("skipping: TetraKernel library not present or disabled");
            return;
        }
        let tk = TetraKernel::load_from_path(&path).expect("load TetraKernel");
        let name = format!("tetramesh-test-{}", std::process::id());
        match tk.create_ring(&name, 64, 32, 0) {
            Ok(ring) => {
                assert_eq!(ring.slot_size(), 32);
                ring.push(b"hello").unwrap();
                let popped = ring.pop().unwrap();
                assert_eq!(&popped[..5], b"hello");
                let tel = ring.telemetry().unwrap();
                assert!(tel.ring_push_count >= 1);
            }
            Err(TkLoadError::CallFailed(_)) => {
                // /dev/shm may be unavailable in a sandbox; that is not an ABI failure.
                eprintln!("skipping ring assertions: kernel rejected ring create");
            }
            Err(e) => panic!("unexpected ring error: {e}"),
        }
    }
}
