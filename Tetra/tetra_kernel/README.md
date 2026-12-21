# TetraKernel

> A research-grade, **opt-in**, user-space performance & IPC layer — a companion
> to [Tetra-Lang](https://github.com/Roman-AI-Labs/Tetra-Lang).

TetraKernel gives the language's phase model a concrete runtime: phase-keyed
arenas, zero-copy rings, deterministic memoization, and batch SIMD transforms.
Everything is gated behind a runtime kill-switch, makes no system modifications,
and is fully reversible — **no root, no syscall hooks, no `/etc/ld.so.preload`.**

<table>
<tr>
<td align="center" width="50%">
  <strong>Desktop — TetraDash</strong><br><br>
  <img src="screenshots/tetradash-desktop.png" alt="TetraDash desktop tray dashboard" width="100%">
</td>
<td align="center" width="50%">
  <strong>Android — TetraKernel app</strong><br><br>
  <img src="screenshots/tetrakernel-android.jpeg" alt="TetraKernel Android app" width="62%">
</td>
</tr>
</table>

---

## Two front-ends, one runtime

TetraKernel ships the same five subsystems on two platforms. The kill-switch
contract (`TK_DISABLE=1`) is identical on both.

### Desktop — TetraDash

The original daemon (`adapter/tkd_daemon.py`, PyQt6) sits in the system tray,
streams live telemetry, and toggles every subsystem on the fly. Interface,
build, and adapters target a standard Linux host with AVX2 and `/dev/shm`.

<p align="center">
  <img src="screenshots/tetradash-desktop.png" alt="TetraKernel desktop — TetraDash" width="720">
</p>

### Android — TetraKernel app

The Android port rebuilds the runtime on native Android APIs and drives it from
a touch UI: live status dot, enable/disable, single-arena benchmark, full
benchmark suite, and a one-tap foreground daemon. Distributed as a single APK
(arm64-v8a, minSdk 26) — no root required.

<p align="center">
  <img src="screenshots/tetrakernel-android.jpeg" alt="TetraKernel Android app" height="640">
</p>

---

## Platform matrix

| | **Desktop (TetraDash)** | **Android (TetraKernel app)** |
|---|---|---|
| **Source** | `src/tetrakernel.c`, `src/tetrakernel_avx2.c` | `android/app/src/main/jni/tetrakernel_android.c` |
| **UI** | PyQt6 system tray + CLI (`adapter/tkd_daemon.py`) | Kotlin dashboard (`MainActivity.kt`) + foreground service |
| **Build** | `make all` (C, optional Rust) | Gradle + NDK r26b (`make ndk-build`) |
| **SIMD** | AVX2 — runtime CPUID check + scalar fallback | ARM **NEON** — `-march=armv8-a+simd` |
| **IPC backing** | POSIX shared memory (`/dev/shm`) | `memfd_create` + `mmap` |
| **C runtime** | glibc (via `dlsym(RTLD_NEXT)`) | Bionic libc |
| **Deliverable** | `libtetrakernel.so` + `tetrakernel-run` | `android/dist/tetrakernel.apk` |
| **Kill-switch** | `TK_DISABLE=1` | `TK_DISABLE=1` |

---

## The five subsystems

| Subsystem | What it does | Gate |
|-----------|--------------|------|
| **Phase-scoped Arena** | Thread-local bump allocator, mirrors `malloc`/`free` where safe | `TK_DISABLE=1` |
| **Zero-Copy Ring** | SPSC channel with magic + version validation, lock-free hot path | `TK_DISABLE=1` |
| **LRU Memo Cache** | Bounded, deterministic, byte-capped, LRU eviction | `TK_CACHE=0\|1` |
| **Write-behind Coalescer** | Tag-based buffering with an explicit flush barrier | `TK_DISABLE=1` |
| **Batch SIMD Ops** | Vectorised copy + transform, with scalar fallback | `TK_DISABLE=1` |

---

## Build & run

### Desktop

```bash
make all        # libtetrakernel.so + tetrakernel-run
make test       # unit tests (arena, ring, memo, coalesce, simd, kill-switch)
make bench-ab   # baseline vs tetrakernel A/B harness
```

### Android

```bash
# Requires JDK 17 + Android SDK + NDK r26b
cd android
./gradlew assembleDebug
adb install -r dist/tetrakernel.apk
```

The prebuilt Android artifact lives at `android/dist/tetrakernel.apk`. Full port
notes — native adaptations, platform caveats, toolchain setup — are in
[`android/README-ANDROID.md`](android/README-ANDROID.md).

---

## Safety

Every hook honours an instant kill-switch and falls back to stock behaviour on
any error, misalignment, or failed `dlsym`. No privileged memory, no system file
modifications, no injection into privileged processes. All changes are gated and
reversible.

## License

TetraKernel is MIT. See [`LICENSE`](LICENSE).
