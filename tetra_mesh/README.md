# TetraMesh — Simple Wi-Fi + USB Resource Sharing

TetraMesh shares compute **both ways** between an Android phone and a PC over
Wi-Fi or USB. The Android app is intentionally tiny: two switches (**Boost over
Wi-Fi** and **Boost over USB**), shared phone + PC resources, and verified boost
results in each direction. **Bluetooth is removed** — there is no Bluetooth
code, UI, or permission in the Android app.

## What it does

- **Pair without USB (QR code)** — the desktop dashboard shows its pairing QR
  code. In TetraMesh on the phone tap **Scan PC QR code** and scan it to pin
  the desktop certificate and connect over Wi-Fi without plugging in USB.
  The phone can also still discover the PC helper via UDP broadcast on port
  `15560`, or use an optional manual PC address.
- **Boost over Wi-Fi** — after pairing, the phone sends a verified
  warmup/compute job **phone → PC** over mutual-TLS TMP (PC worker on TCP
  `15558`), and the PC coordinator connects back to the phone worker (TCP
  `15555`) and sends a verified warmup job **PC → phone** automatically every
  30 seconds.
- **Boost over USB** — plugging in USB with USB debugging on makes the PC
  helper bridge both devices over ADB (`adb forward` / `adb reverse`),
  auto-launch/auto-pair the phone app, connect the phone worker, and run the
  two-way boost automatically. The phone also learns the PC's LAN/VPN addresses
  over USB and syncs over Wi-Fi automatically; the desktop remembers the
  phone's Wi-Fi endpoint so it can reconnect over Wi-Fi after USB is unplugged.
- **Shared resources** — both UIs show measured phone/PC CPU cores, memory,
  total cluster resources, and the last verified job in both directions.
- **Persistent pairing** — each side keeps its Ed25519 identity and pinned peer
  certificates on disk, so a paired phone and PC reconnect over Wi-Fi after
  restarts without re-pairing.
- **No Bluetooth, location, contacts, or storage permissions.** The camera is
  used only to scan the desktop pairing QR code (optional, no USB).

## Project layout

```text
TetraMesh/
├── android/                      # Android app (Kotlin + Compose + Rust JNI)
│   └── app/src/main/java/com/romainlabs/tetramesh/
│       ├── MainActivity.kt
│       ├── PeerBoostManager.kt   # Wi-Fi discovery, pairing, phone -> PC boost
│       ├── LaptopBoostManager.kt # USB reverse-tunnel phone -> PC boost
│       ├── TransportController.kt
│       ├── TetraMeshWorkerService.kt
│       ├── TetraMeshBridge.kt
│       └── ui/dashboard/         # Simple Mode UI + ViewModel
├── crates/
│   ├── tetramesh-transport/      # TLS, pairing, persistent identity, TMP
│   ├── tetramesh-android/        # Worker backend + JNI + outbound peer client
│   ├── tetramesh-desktop/        # PC coordinator + PC peer worker + UI
│   └── ...
└── scripts/
```

## Build

### Android APK (on a host with Android SDK/NDK and Rust Android target)

```bash
# 1. Build the arm64 native worker (JNI)
export ANDROID_NDK_HOME=$HOME/android-dev/android-sdk/ndk/26.1.10909125
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang
export CC_aarch64_linux_android=$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER
export AR_aarch64_linux_android=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar
cargo build -p tetramesh-android --target aarch64-linux-android --release --features jni-bridge
cp target/aarch64-linux-android/release/libtetramesh.so android/app/src/main/jniLibs/arm64-v8a/

# 2. Build the APK (release is R8-minified, ~4.4 MB, debug-key signed)
cd android
./gradlew assembleRelease
# -> app/build/outputs/apk/release/app-release.apk
# debug alternative: ./gradlew assembleDebug
```

Install on a phone (wireless debugging or USB):

```bash
adb install -r TetraMesh.apk
```

### Desktop helper

```bash
cargo build --release -p tetramesh-desktop --bin tetramesh-launcher
./target/release/tetramesh-launcher --no-browser
```

The launcher prints the local dashboard URL with its per-launch token and the
LAN addresses it is listening on:

- `127.0.0.1:38421` — local dashboard (loopback only)
- `0.0.0.0:15557` — Wi-Fi pairing/discovery HTTP (`/api/pairing_public`,
  `/api/pair_phone`)
- `0.0.0.0:15558` — mutual-TLS TMP PC worker
- `UDP 15560` — Wi-Fi discovery broadcast responder

Pairing is open for 5 minutes after launch (or `POST /api/arm_pairing` on the
loopback dashboard with its token). A device id that is already trusted may
re-pair with a new certificate at any time.

## Using the app

1. Start the PC helper (`tetramesh-launcher`) and open its dashboard (browser
   or the tkd desktop window). The **Pair without USB** card shows the PC QR
   code; press **Open Pairing (5 min)** if the pairing window has expired.
2. Open **TetraMesh** on the phone (same Wi-Fi, or enter the PC address in the
   optional **PC address** field for routed/Tailscale networks).
3. Tap **Scan PC QR code** in the app and scan the desktop QR. The phone pins
   the PC, posts its own key back, and runs the first two-way boost
   automatically without USB. Leaving **Boost over Wi-Fi** ON also lets the
   phone discover the PC automatically.
4. Plug in USB and enable USB debugging to use **Boost over USB**; the PC helper
   automatically sets up ADB forwarding/reverse, launches/pairs the phone, and
   runs the two-way boost. Both sides remember each other's Wi-Fi endpoints so
   syncing continues over Wi-Fi when USB is unplugged.

## Tests

Host-level integration test (no phone required):

```bash
cargo test -p tetramesh-transport -p tetramesh-android -p tetramesh-desktop
```

Real two-way Wi-Fi test against a running PC helper (from a Linux/Android host
with Rust):

```bash
cargo build -p tetramesh-android --example peer_client
PHONE_ADVERTISE_IP=<phone-wifi-ip> cargo run -p tetramesh-android --example peer_client -- \
  http://<pc-ip>:15557 /tmp/phone-peer-test 0.0.0.0:15559 45
```

The client pairs with the PC, verifies **phone → PC** jobs, keeps its worker
listener up, and reports **PC → phone** jobs completed by the PC helper.
