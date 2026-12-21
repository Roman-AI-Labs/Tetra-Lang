# TetraKernel Android - ARM64 Native Port

## Can TetraKernel run on Android?

**Yes, with adaptations.** The core C library (phase-scoped arenas, zero-copy rings,
LRU memo cache, write-behind coalescer) uses only POSIX APIs that Bionic libc supports.
Three things must change:

| Desktop (Linux x86-64)        | Android (ARM64)                       |
|-------------------------------|---------------------------------------|
| AVX2 SIMD (`-mavx2`)          | NEON SIMD (`-march=armv8-a+simd`)     |
| `/dev/shm` ring buffers       | `memfd_create()` + `mmap`             |
| PyQt6 system-tray daemon      | Native Android TUI + ForegroundService|
| `LD_PRELOAD` global injection | Per-app / Termux injection only       |

## What This Port Includes

- **Native C library** compiled with NDK -> `libtetrakernel.so` (arm64-v8a)
- **JNI bridge** exposing the kernel to Kotlin (`NativeBridge.kt`)
- **TUI Activity** (`MainActivity.kt`) - terminal-style interface replacing PyQt6
- **Foreground Service** (`DaemonService.kt`) - persistent daemon with notification
- **Same claw-T icon** - regenerated as Android mipmaps (mdpi->xxxhdpi) + vector drawable
- **Kill-switch** - `TK_DISABLE=1` / `TK_ENABLE=0` checked every poll cycle

## Icon Fidelity

The desktop daemon (PyQt6) draws a "claw-T" icon: 4 curved talons gripping a
tetrahedral T. This port reproduces the exact same design:

- `gen_icons.py` renders the claw-T at all 5 mipmap densities (48/72/96/144/192 px)
- `ic_tetrakernel_vector.xml` is the vector version (scalable, no PNG)
- Colors match the desktop daemon: `#00d266` green, `#0a0a14` background

## Project Structure

```
android/
  build.gradle.kts, settings.gradle.kts, gradle.properties
  Makefile
  gen_icons.py
  app/
    build.gradle.kts, proguard-rules.pro
    src/main/
      AndroidManifest.xml
      java/io/tetrakernel/
        MainActivity.kt      <- TUI (replaces PyQt6 dashboard)
        DaemonService.kt     <- Foreground service daemon
        NativeBridge.kt      <- JNI bridge
      jni/
        Android.mk
        tetrakernel_android.c  <- core + NEON + JNI
        include/tetrakernel.h
      res/
        drawable/  (vector claw-T, status dot, adaptive icons)
        layout/activity_main.xml
        mipmap-*/  (claw-T PNGs at 5 densities)
        values/styles.xml
```

## Build

### Full APK (needs Android SDK + NDK + Gradle)
```bash
export ANDROID_HOME=~/Android/Sdk
export ANDROID_NDK_HOME=~/Android/Sdk/ndk/26.1.10909125
cd android/
make all          # regenerates icons + builds app-debug.apk
# or: gradle assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

### Native library only (standalone NDK)
```bash
make ndk-build    # -> build/lib/arm64-v8a/libtetrakernel.so
```

### Termux (no APK needed)
```bash
make termux
adb push build/termux/libtetrakernel.so /data/local/tmp/
# On device in Termux:
cp /data/local/tmp/libtetrakernel.so $PREFIX/lib/
export TK_ENABLE=1
LD_PRELOAD=$PREFIX/lib/libtetrakernel.so your_command
```

## Simulate / Verify Without a Device

The JNI C file compiles on any Linux host with stub headers to validate syntax:

```bash
# Syntax check the Android C source against the real header
gcc -fsyntax-only -std=c11 -Wall -Wextra \
    -I app/src/main/jni/include \
    app/src/main/jni/tetrakernel_android.c 2>&1 | grep -v "jni.h\|android/log"
```

## Kill-Switch

Identical to desktop:
- `TK_DISABLE=1` -> immediate fallback to stock behaviour
- `TK_ENABLE=0` -> same
- The service also self-disables if the kill-switch is detected on a poll cycle

## Platform Caveats

1. **Injection scope**: Android's linker namespace isolation prevents the global
   `LD_PRELOAD` injection used on desktop Linux. This port targets (a) apps you
   own/control, and (b) Termux processes. It does NOT inject into system or
   third-party processes.
2. **AVX2 -> NEON**: The batch copy/XOR ops use NEON intrinsics on ARM64.
3. `/dev/shm`: Replaced with `memfd_create` (anonymous shared memory).
4. **minSdk 26** (Android 8.0) for foreground services + notification channels.

## License

MIT - see tetra_kernel/LICENSE
