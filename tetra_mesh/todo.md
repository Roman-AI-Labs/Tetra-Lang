# TetraMesh Simple Mode — Handoff TODO

**Last updated:** 2026-12-28
**GitHub:** `Roman-AI-Labs/Tetra-Lang` `main` — commit `a3c556b` (plus this TODO commit)
**Local project:** `/root/TetraMesh` (source also on ThinkPad `~/Desktop/Code/Tetra/tetra_mesh`)

---

## Done

- [x] Passwordless `ssh thinkpad` alias configured (`100.90.113.94`, key `~/.ssh/id_ed25519_thinkpad`).
- [x] Android app simplified to **Boost over Wi-Fi** + **Boost over USB** switches, shared phone/PC resources, and both-direction boost results.
- [x] Bluetooth fully removed from Android app (code, UI, manifest permissions, dependencies, DEX strings).
- [x] Camera/QR scanner removed; permissions are now INTERNET, FOREGROUND_SERVICE(+DATA_SYNC), POST_NOTIFICATIONS, WAKE_LOCK, ACCESS_NETWORK_STATE, ACCESS_WIFI_STATE, CHANGE_WIFI_MULTICAST_STATE only.
- [x] Bidirectional shared resources:
  - Phone → PC via outbound mutual-TLS TMP client (`PeerBoostManager` + Rust `peer.rs` + JNI `peerBoost`/`peerSubmitJob`).
  - PC → Phone via PC worker server + desktop coordinator auto-boost loop.
- [x] Persistent Ed25519 identity + pinned-peer trust on both phone and PC (survives restarts).
- [x] PC helper LAN pairing/discovery:
  - UDP discovery `15560` (LAN + Tailscale/VPN IP fallback)
  - pairing HTTP `15557`
  - mutual-TLS PC worker `15558`
  - loopback dashboard `38421`
  - pairing window / **Pair Phone (5 min)** button.
- [x] USB ADB reverse/forward auto-pairing retained; phone → PC `/api/peer_boost` status fixed (`warmed` accepted).
- [x] Wi-Fi detection fixed when a VPN (Tailscale) is the active default network (`allNetworks` + `wlan` interface fallback).
- [x] PC addresses learned during USB pairing (`peer_ips`, `peer_http_port`) remembered for Wi-Fi auto-connect; verified real APK log:
  `TetraMeshPeer: Wi-Fi peer boost OK: PC boosted · PC executed blake3 in 0 ms · 432.8 ms round-trip · checksum verified`.
- [x] Compact MessagePack `bin` encoding for job payloads (`JobPayload.input_data`, `JobResultPayload.data`).
- [x] Adaptive remote row share for combined `matrix_mul` execution + auto TetraKernel local executor.
- [x] Desktop launcher UI simplified/wording updated (Wi-Fi + USB, last boost, Pair Phone button).
- [x] Release APK built (R8-minified, debug-key signed, 4.39 MB):
  - SHA-256 `e25e1e0f6927eb901edd909265e4619068945806f9360c27f9a47f9dd22bf49a`
  - Installed on SM-S901W and pushed to `/sdcard/Download/TetraMesh.apk`.
- [x] PRootADB used for sideload + launch (`prootadb install`, `prootadb launch`); also connected via ADB TCP `127.0.0.1:5555`.
- [x] USB real-APK test: PC state showed `online_workers=1`, `total_cores=16`, `last_phone_boost_ok=true`, `Phone: 1/1 worker(s) warmed`; phone UI showed `PC sent 7 shared jobs to this phone · checksum verified` and `PC boosted over USB · Warmup: 1.13x`.
- [x] Host two-way Wi-Fi test (`peer_client` on phone + PC helper): phone→PC BLAKE3 verified, PC→phone `PC_TO_PHONE_JOBS_COMPLETED=1`, PC recorded `last_phone_boost_ok=true` ~83 ms.
- [x] Rust tests passing: transport 57, android 52, desktop 62, launcher 3, e2e 17 (before final PC-launcher-only UI/pairing changes; transport codec 10/10 after compact encoding).
- [x] Work pushed to GitHub `main` (`a3c556b`).

---

## Remaining / TODO

### 1. Make the distributed speedup positive (highest priority)
- [ ] 512×512 `matrix_mul` benchmark is still slower than local-only:
  - local ≈ 59 ms, remote ≈ 205–660 ms, combined ≈ 109–277 ms, `speedup_combined` ≈ 0.33–0.54×.
  - Main causes: full B matrix duplicated into both halves (transfer overhead stays high even when remote rows shrink), ADB/TLS/TMP fixed overhead, and background CPU throttling.
- [ ] Implement a transfer-light compute benchmark/workload, e.g. seeded matrix multiply with row-digest output:
  - input: `rows, inner, cols, seed, row_start, row_count` (tiny)
  - output: per-row BLAKE3 digests (32 B/row)
  - coordinator hashes concatenated row digests and compares with local full reference.
  - This lets large compute run on both devices with negligible transfer and should yield genuine combined speedup > 1×.
- [ ] Alternatively/additionally optimize `matrix_mul` (blocked threshold for 512, NEON/AVX2, parallel rows) and reduce TMP/TLS/ADB overhead.
- [ ] Report split ratio (`local_rows` / `remote_rows`) in `BenchmarkSample` so adaptive split is auditable.
- [ ] Re-run 3–5 run benchmark with app in foreground and record final speedup numbers in `docs/benchmarks.md`.

### 2. Background worker CPU throttling
- [ ] Worker execution drops ~10× when app is not foreground: ~35–44 ms foreground vs ~370–450 ms background for 512×512.
- [ ] Keep compute threads at foreground priority (foreground service notification is not enough), consider `Process.setThreadPriority(THREAD_PRIORITY_FOREGROUND)`, partial wake lock, or scheduling compute while app/worker foreground.
- [ ] Verify benchmark with screen off / app backgrounded and document honest behavior.

### 3. Wi-Fi pairing polish
- [ ] Phone `POST /api/pair_phone` HTTP read timeout is 3 s and can time out while the PC synchronously connects back; make PC connect-back async or raise phone timeout to 10 s.
- [ ] PC launcher LAN IP detection currently chose `10.210.127.157` (hotspot interface) in one session; prefer `wlan`/default-route interface and keep Tailscale as fallback.
- [ ] Keep known-host list updated after each successful Wi-Fi pairing; add UI indication of which address/transport is active.
- [ ] Optional: add explicit mDNS/NSD discovery alongside UDP broadcast.

### 4. Launcher / tkd coordination
- [ ] `tkd` auto-starts its own `tetramesh-launcher --no-browser` with a hidden per-launch token; killing it causes restarts and duplicate launchers/port conflicts.
- [ ] Integrate with `tkd` (or expose the current token via a user-only IPC/socket) instead of launching a second helper manually.
- [ ] Restart `tkd` / re-enable its tray if desired (it was stopped during testing to avoid duplicate launchers).

### 5. ADB / device environment
- [ ] Phone was switched to ADB TCP mode (`adb tcpip 5555`) to give PRootADB a stable `127.0.0.1:5555` target; run `adb usb` if PC-side USB ADB is preferred.
- [ ] Wireless-debugging ports change when toggled; PRootADB explicit connect must be refreshed or `adb tcpip 5555` re-applied.
- [ ] Optional: save `127.0.0.1:5555` as PRootADB default device.

### 6. Optional polish
- [ ] Rebuild React/Tauri desktop frontend mirror (pure-Rust launcher UI is what is installed/tested).
- [ ] Add Android instrumentation/Compose UI tests for the two switches and shared-resources card.
- [ ] Add a visible “Speedup” result/benchmark action in the desktop Simple Mode UI.
- [ ] Clean up indentation in `crates/tetramesh-desktop/tests/e2e_remote.rs` and run `cargo fmt`.
- [ ] Verify pushed repo builds from a clean checkout (`origin/main` + compact codec + adaptive split).
