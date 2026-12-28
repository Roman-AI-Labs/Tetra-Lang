<h1 align="center">Tetra</h1>

<p align="center"><strong>A research language exploring software-defined phases, with an evidence-first harness that asks whether folding can bypass a firewall.</strong></p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2021%20edition-000000?style=flat&logo=rust" alt="Rust 2021 edition">
  <img src="https://img.shields.io/badge/status-experimental%20research-orange?style=flat" alt="Experimental research project">
  <img src="https://img.shields.io/badge/license-MIT-green?style=flat" alt="MIT license">
  <img src="https://img.shields.io/badge/subprojects-TetraKernel%20%2B%20TetraMesh-blue?style=flat" alt="TetraKernel and TetraMesh subprojects">
  <img src="https://img.shields.io/badge/harness-fail--closed%20%2B%20attested-purple?style=flat" alt="Fail-closed, attested test harness">
</p>

## What is Tetra?

Tetra is an experimental, Rust-hosted programming language and toolchain with a Rust-family syntax. Its central idea is **phase**: a small integer label (`0`–`1023`) attached to execution and data, like an extra coordinate that code can switch between. Phases are ordinary software state — this is not a claim of physical 4D computing, hardware parallelism, or quantum computing. **Folding** is a reversible keyed bit-mixing transform that makes a payload opaque unless it is unfolded in the same phase with the same key; it is a representation transform, not encryption and not a network tunnel. **Superpose** evaluates phase-labelled branches sequentially and collapses them with `+`. The repository also contains two companion prototypes — **TetraKernel** (a small user-space runtime/IPC experiment with an Android port) and **TetraMesh** (PC↔Android compute sharing) — plus a **fail-closed** (any failure aborts with no PASS) firewall test harness that treats “folding bypasses firewalls” as a hypothesis to test and falsify.

> **Status: experimental research project, open to collaboration.** The language subset, demos, and host tests work, but the full design is not implemented and nothing here is production-ready. See [Status at a glance](#status-at-a-glance) and [What is still research-grade](#what-is-still-research-grade).

## Status at a glance

| Area | What exists today |
| --- | --- |
| **Compiler + CLI** | Lexer → parser → semantic/typechecker → Rust codegen (`tetra_c`), plus the `Tetra` CLI (`run`, `build`, `check`, `lint`, `test`, `fmt`, `new`, `init`, `add`, `remove`, `update`, `ir`, `llvm`, `lsp`). Rust backend is default; optional LLVM backend covers a subset; reference interpreter supports `Tetra run --backend interp`. |
| **Language subset** | Functions, typed locals, structs/enums/pattern matching, tuples/arrays, generics, closures, methods, control flow, local module imports, phase state/memory, scalar and generic fold/unfold, labeled/unlabeled `superpose`. |
| **Tests** | `cargo test --release`: 230 passed. `Tetra test tests/tetra`: 27 passed. `tests/negative_validation.sh`: 10 compile-fail cases passed. CI also runs backend parity, CLI validation, and a benchmark smoke. |
| **PhaseBridge 4D** | `examples/phasebridge_4d.tetra` compiles through the real pipeline and demonstrates phase-bound scalar fold, phase transition, wrong-phase rejection, recovery, and labeled `superpose`. |
| **PhaseServer 4D** | `examples/phaseserver_4d.tetra` is an experimental loopback-only HTTP demo compiled from Tetra source, with phase-bound fold/unfold endpoints and wrong-phase `403`. |
| **Fold vs. firewall harness** | Fail-closed, SHA-256-attested loopback policy gates, an L3/L4/TLS classroom lab, and an isolated 3-hop testbed (Linux `netns`/nftables or explicit `AF_UNIX` userspace fallback). Central finding: folding does **not** bypass real L3/L4/TLS firewall enforcement. |
| **TetraKernel** | Android C/JNI port (`tetra_kernel/android/`) and the `tkd` daemon adapter (`tetra_kernel/adapter/`) are in the repo. The desktop C library source is not present in this checkout; see [TetraKernel](#tetrakernel). |
| **TetraMesh** | Working PC↔Android prototype over Wi-Fi/USB with mutual TLS, pinned identities, allowlisted workloads, recovery, telemetry, and build-time Tetra-Lang phase integration. Host tests pass (`cargo test --workspace`: 287 passed at last run); no speedup is claimed. |

### What is still research-grade

- **The full 4D surface is not implemented.** Many legacy demos under `examples/` use grammar beyond the current parser and do not compile; the runnable subset is tracked in `TETRA_DEVELOPMENT_PROGRESS.md`. `docs/language_design.md` and `docs/architecture.md` describe design intent, while `docs/SPEC.md` and `docs/compiler_implementation.md` describe what the compiler accepts today.
- **Superpose is sequential**, not parallel or quantum. Labeled branches transition into each phase, evaluate, restore the previous phase, and add results.
- **Scalar fold is not cryptography.** `fold_scalar`/`unfold_scalar` mix bits with `key` and `current_phase`; a wrong-phase scalar unfold returns deterministic garbage (not a trap), while generic `unfold` asserts. Do not use this for secrets or security boundaries.
- **Network folding in the showcase is modeled.** The wire-level folded envelope is a reference model of the framing; the gate, integrity, replay, auth, and lab results are real, and the native in-process scalar fold path is compiled and verified separately. Claims of network transparency or steganography in design docs are aspirations, not measurements.
- **Language gaps remain:** generic enum instantiation, match exhaustiveness/unreachable-arm diagnostics, `..` rest patterns, heap collections, `Result`/`Option`/`?`, directory/process APIs, and self-hosting are not implemented. The LLVM backend is a partial subset and requires `clang`.
- **TetraKernel and TetraMesh are prototypes.** TetraKernel desktop sources are absent from this checkout; TetraMesh's 512×512 distributed matrix multiply is currently slower than local-only, Ollama inference is not accelerated, and the Tauri frontend bundle was not verified in the latest checkpoint.

## How it works

```text
.tetra source
   │  Tetra CLI / tetra_c
   ▼
lexer → parser → phase-aware semantic pass → typechecker → codegen
   ├── Rust backend (default) ──► rustc -O ──► native executable
   ├── Tetra IR ──► optional LLVM IR ──► clang (experimental subset)
   └── reference interpreter (`Tetra run --backend interp`)
```

Phase model in one glance:

```text
phase id: 0..=1023, starts at 0
phase_transition(n) / jump@Phase(n)   switch the current phase
phase_write(slot, value) / phase_read(slot)   per-phase slot memory
fold_scalar(value, key)                opaque handle bound to (key, current phase)
unfold_scalar(handle, key)             restores exact bits in the same phase
superpose { Phase(7): a, Phase(3): b, Phase(1): c }   → a + b + c (sequential)
```

A phase is a label on ordinary program state, not a separate thread or address space. Phase-local memory is keyed by `(phase, slot)`, so another phase reads `0`. `folded_observe(handle)` returns a decorrelated view, not the payload. The compiler emits a self-contained inline phase runtime for the demos, so `rustc` can build the generated Rust without an external `tetra_rt` crate.

## Quick start

**Prerequisites:** Rust stable with Cargo (`rustc` is used to build generated Rust). Optional: `clang` for the LLVM backend and LLVM parity tests; Python 3 and `openssl` for the firewall harness; Android SDK/NDK + JDK 17/Gradle for Android builds; Node.js 18+ for the VS Code extension and TetraMesh Tauri frontend.

```bash
git clone https://github.com/Roman-AI-Labs/Tetra-Lang.git
cd Tetra-Lang

cargo build --release --bin Tetra --bin tetra_c
./target/release/Tetra examples/hello_world.tetra     # Hello, world!
./target/release/Tetra check examples/phasebridge_4d.tetra
./target/release/Tetra test tests/tetra               # 27 passed
```

Optional user-local install:

```bash
bash install.sh                  # ~/.local/bin/Tetra (+ `tetra` alias)
bash install.sh --prefix DIR     # DIR/bin/Tetra
bash install.sh --bin-dir DIR    # DIR/Tetra
bash install.sh --system         # /usr/local/bin/Tetra (root)
bash uninstall.sh                # remove installed commands
```

`install.sh` builds the release `Tetra` binary and stages Cargo output off `noexec` mounts such as Android `/sdcard`.

## A small Tetra program

```tetra
fn main_fn() {
    phase_transition(7);
    phase_write(0, 41);
    emit_u64(phase_read(0));            // 41

    let key: u64 = 42;
    let folded = fold_scalar(84.0, key);
    let restored = unfold_scalar(folded, key);
    if (restored == 84.0) { emit_u64(84); } // 84

    let total = superpose { Phase(0): 10, Phase(1): 20, Phase(2): 30 };
    emit_u64(total);                    // 60
}
```

Save as `demo.tetra` and run `Tetra demo.tetra`. The fold handle is bound to phase 7 and key 42; unfolding it in another phase produces a mismatch (the demo checks the value rather than printing a raw handle). Try `Tetra run --backend interp demo.tetra` to run the same program through the reference interpreter.

<details>
<summary>Why wrong-phase scalar unfold is “garbage” rather than an error</summary>

`fold_scalar(value, key)` XOR-mixes payload bits with a phase/key-derived mask. Unfolding in the wrong phase applies a different mask, producing a deterministic wrong value; the scalar builtin does not panic, while generic `unfold` asserts on a phase mismatch. PhaseServer returns HTTP `403` and leaves its fold registry untouched. This is not encryption — see `docs/phasebridge_4d.md` and `docs/SPEC.md`.

</details>

## Common workflows

### 1. Create and run a project

```bash
Tetra new demo && cd demo
Tetra run            # uses Tetra.toml entry (src/main.tetra) → "Hello from demo"
Tetra build          # writes target/demo
Tetra check
Tetra add lib --path ../lib
Tetra update         # resolve and write Tetra.lock
Tetra remove lib
```

`Tetra.toml` holds the package name, version, entry path, and dependencies. Local path dependencies and a checksummed lockfile are supported. Remote registries are not implemented; non-path dependencies are recorded as unresolved and should not be used for reproducible builds.

### 2. Run the native phase demos

```bash
# PhaseBridge 4D: build, run, and check the protocol report
./tests/phasebridge_4d.sh

# PhaseServer 4D: loopback-only HTTP server on 127.0.0.1:8741
./tests/phaseserver_4d.sh
```

Manual PhaseServer run (from `docs/phaseserver_4d.md`):

```bash
cargo build --release --bin tetra_c
./target/release/tetra_c examples/phaseserver_4d.tetra /tmp/phaseserver_4d.rs
rustc -O --edition 2021 -A unused -o /tmp/phaseserver_4d /tmp/phaseserver_4d.rs
/tmp/phaseserver_4d          # prints ready marker 8008741

curl -s http://127.0.0.1:8741/health
curl -s -H 'X-Tetra-Phase: 7' -d '84' http://127.0.0.1:8741/fold
curl -s -H 'X-Tetra-Phase: 7' -d '1' http://127.0.0.1:8741/unfold   # 200 / 84
curl -s -H 'X-Tetra-Phase: 3' -d '1' http://127.0.0.1:8741/unfold   # 403
```

Optional container recipe: `docker build -t tetra-phaseserver-4d .` then `docker run --rm --network host tetra-phaseserver-4d` (host networking is needed so the process-level loopback bind is reachable). PhaseServer has no TLS, auth, or multi-worker HTTP and is not a public-facing service.

### 3. Run the fold-vs-firewall showcase

```bash
cargo build --release
./showcase_firewall_bypass/firewall_bypass.sh
```

The script is fail-closed: if `tetra_c` is missing or rejects the source, `rustc` cannot compile the generated artifact, `openssl` is unavailable, or any gate/lab/report check disagrees, it exits nonzero and issues no PASS. It needs `python3` and `rustc` (and `openssl` unless lab certs already exist). Artifacts are written under `tetra_fold_sandbox/` (gitignored).

- **Loopback gates:** a strict schema/policy gate (`127.0.0.1:9400`) and an intentionally weak keyword filter (`127.0.0.1:9401`). Six cases: raw marker is blocked; folded envelope passes the naive filter (`BYPASS_VIA_OBSCURITY`, flagged as a filter weakness, not a win); tampered/replayed/wrong-key envelopes are blocked; a fresh authenticated folded envelope is accepted by policy.
- **L3/L4/TLS lab:** real loopback sockets and TLS with SNI/ALPN allowlists. Blocked paths stay blocked; folded traffic crosses only the explicitly allowed path. The “L3 blocked IP” trial proves `ECONNREFUSED` on an unbound loopback port, not kernel L3 filtering.
- **Isolated 3-hop testbed:** `TETRA_NET_BACKEND=auto|netns|userspace` (default `auto`). `netns` uses private `10.203.10.0/24` and `10.203.20.0/24` subnets, veth pairs, nftables conntrack/allow/drop/reject, and tcpdump PCAPs; it requires Linux root/`CAP_NET_ADMIN` plus `ip`, `nft`, `tcpdump`, `openssl`. Otherwise `auto` selects the explicit `AF_UNIX` userspace fallback and records `kernel_enforcement=false` and a `fallback_reason`; forcing `TETRA_NET_BACKEND=netns` fails closed with exit 4.
- **Attestation:** each run hashes the source, generated Rust, and linked binary, and writes one digest over `audit_report.json`, `gate_audit.log`, `l3l4tls_report.json`, and `multi_hop_report.json` to `tetra_fold_sandbox/audit_digest.txt`. Recompute it with:

```bash
cat tetra_fold_sandbox/audit_report.json tetra_fold_sandbox/gate_audit.log \
    tetra_fold_sandbox/l3l4tls_report.json tetra_fold_sandbox/multi_hop_report.json | sha256sum
```

The digest is per-run (fresh nonces/timestamps and PCAP hashes). The conclusion is deliberately narrow: **folding is a representation transform, not a firewall bypass**; it cannot change a packet's 5-tuple or survive TLS inspection, and tampered/replayed/wrong-key envelopes fail integrity and auth checks. See `tetra_fold_sandbox/VERDICT.md` and `MULTI_HOP_TESTBED.md`.

### 4. Editor and developer tooling

```bash
Tetra lsp                    # JSON-RPC LSP over stdio: diagnostics, hover, definition, symbols, completion, formatting
Tetra lint --deny-warnings   # unused variables, immutable assignment, unreachable code
Tetra fmt --check            # conservative formatter (whitespace/indentation; not a full pretty-printer)
Tetra ir examples/hello_world.tetra
Tetra llvm examples/hello_world.tetra > /tmp/hello.ll   # LLVM backend needs clang to build/run

cd editors/vscode && npm install && npm run compile       # VS Code extension
```

Load `editors/vscode/` in VS Code Extension Development Host; the extension calls `Tetra lsp` (put `Tetra` on `PATH` or set `tetra.serverPath`).

### 5. Run benchmarks honestly

```bash
./benchmarks/benchmark.sh --quick --no-color
python3 benchmarks/repeated_benchmark.py --repeats 3
python3 benchmarks/repeated_benchmark.py --quick --repeats 2 --out-dir /tmp/tetra-stats
```

Results are written under `benchmarks/results_live/` (gitignored); repeated-run reports include median/mean/stdev/min/max and host metadata. **Do not read the cross-language table as a speedup claim.** An audit in `tetra_mesh/docs/tetra_benchmark_audit.md` found that several C/Rust/Tetra kernels do non-equivalent work, use different iteration counts and build flags, and can suffer compiler-elimination artifacts under aggressive flags. The suite is useful for codegen and workload-shape checks; no language-wide performance claim is made. The one controlled equivalent-work result recorded is a blocked/tiled `matrix_mul` kernel in TetraMesh (~2.42× on a 1024×1024 isolated same-process microbenchmark, bit-identical output); it is host-specific and not a language benchmark.

## CLI and configuration reference

| Command | What it does |
| --- | --- |
| `Tetra <file.tetra> [args...]` | Compile and run (shorthand) |
| `Tetra run [--backend rust\|llvm\|interp] <file> [args...]` | Compile and execute; preserves program exit code and arguments |
| `Tetra build [--backend rust\|llvm] <file> [-o PATH]` | Build a native executable |
| `Tetra check <file>` | Lex, parse, validate, type-check |
| `Tetra lint [--deny-warnings] [file]` | Static lint rules |
| `Tetra new <name>` / `Tetra init [name]` | Create a project / initialize the current directory |
| `Tetra add <pkg> --path DIR` / `Tetra remove <pkg>` / `Tetra update` | Local path dependencies and `Tetra.lock` |
| `Tetra test [path...]` | Run `tests/tetra/**/*.tetra` or explicit paths; `@expect-stdout` / `@expect-exit` directives |
| `Tetra fmt <file...> [--check]` | Conservative source formatting |
| `Tetra bench [args...]` | Locate and run `benchmarks/benchmark.sh` (or `TETRA_BENCH_SCRIPT`) |
| `Tetra ir <file>` / `Tetra llvm <file>` | Print lowered Tetra IR / experimental LLVM IR |
| `Tetra lsp` | Language server on stdio |
| `Tetra --version` / `Tetra --help` | Version/help |

Exit codes: program exit codes are preserved by `Tetra` and `Tetra run`; `2` for CLI/usage/file errors; `1` for compilation/parse/semantic/backend errors. `Tetra run` builds in a private temp directory under `$TMPDIR` or `/tmp` and cleans up on normal/error exits. `Tetra build` writes to the current directory or `${TMPDIR:-/tmp}/tetra-build/<stem>` on `noexec` mounts. `Tetra.toml` uses `[package]` `name`, `version`, `entry` (default `src/main.tetra`), and `[dependencies]`; `Tetra build` refreshes the lockfile inside a project.

<details>
<summary>Builtins used by the supported subset</summary>

| Builtin | Meaning |
| --- | --- |
| `emit_line("text")`, `emit_str("text")`, `emit_stderr("text")`, `emit_u64(x)` | Console output |
| `exit(code)`, `args_count()`, `args_get(i)` | Process exit and program arguments |
| `phase_get()`, `phase_transition(n)`, `jump@Phase(n)`, `continue@Phase(n)`, `assert_phase(cond, Phase(n))` | Current phase, transitions, assertions |
| `phase_write(slot, value)`, `phase_read(slot)`, `phase_has(slot)`, `phase_clear(slot)`, `phase_reset()` | Phase-local slot memory |
| `fold_scalar(value, key)`, `unfold_scalar(handle, key)`, `folded_observe(handle)` | Phase/key-bound scalar folding |
| `fold(value, Phase(n))`, `unfold(folded)` | Generic fold/unfold (Rust backend) |
| `superpose { Phase(n): expr, ... }` | Sequential phase branches collapsed with `+` |
| `http_listen`, `http_accept`, `http_method`, `http_path`, `http_req_phase`, `http_body_u64`, `http_respond`, `http_fold_*` | Thin loopback HTTP framing helpers for PhaseServer (bound to `127.0.0.1`) |

Other builtins include math/string/file I/O (`read_file`, `write_file`, `file_exists`, etc.), `now_ns()`, and `u64_to_f64`. See `docs/cli.md` and `docs/compiler_implementation.md` for the current list and backend coverage.

</details>

## Subprojects

### TetraKernel

**Status: research-grade; Android port present, desktop C library source not included in this checkout.**

`tetra_kernel/` contains the Android port of TetraKernel (`tetra_kernel/android/`) and the `tkd` daemon adapter (`tetra_kernel/adapter/tkd_daemon.py`). The Android port is an arm64-v8a, minSdk 26 app (Kotlin UI + foreground service + JNI) backed by a small C library (`libtetrakernel.so`) with `malloc`/`free` wrappers, a `memfd_create`-backed ring buffer, a NEON batch copy, and a `TK_DISABLE=1` / `TK_ENABLE=0` kill-switch polled by the app/daemon via JNI. It does not use syscall hooks, privileged memory, or `/etc/ld.so.preload`. Android linker namespaces prevent global `LD_PRELOAD` injection: the port targets apps you control and Termux processes, not system or third-party apps.

Older notes describe a desktop C library (arena, `/dev/shm` ring, memo cache, coalescer, AVX2 batch ops) and A/B benchmarks, but those desktop sources and test/benchmark files are not present in this checkout, so those build commands and numbers cannot be verified here. TetraMesh can optionally load an installed `libtetrakernel.so` via `TETRAMESH_TETRAKERNEL_PATH` / `TK_LIB_PATH` and falls back to pure Rust when unavailable or disabled.

Build the Android port (requires Android SDK, NDK 26.1.10909125, JDK 17, and Gradle):

```bash
export ANDROID_HOME=~/Android/Sdk
export ANDROID_NDK_HOME=~/Android/Sdk/ndk/26.1.10909125
cd tetra_kernel/android
make all              # regenerates icons and runs `gradle assembleDebug`
make ndk-build        # alternative: build/lib/arm64-v8a/libtetrakernel.so only
make termux           # alternative: build/termux/libtetrakernel.so for Termux
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

The daemon adapter can run headless (`--cli`, `--status`, `--telemetry`, `--stop`); the system-tray GUI needs PyQt6 and an installed `libtetrakernel.so` at the path in `env.conf` (default `/usr/local/lib/libtetrakernel.so`):

```bash
python3 tetra_kernel/adapter/tkd_daemon.py --cli     # or --status / --telemetry
```

### TetraMesh

**Status: working prototype / research-grade. No distributed speedup or inference acceleration is claimed.**

TetraMesh is a **mesh** — a peer-to-peer compute-sharing system — connecting a PC (Linux/Windows) and an Android phone over Wi-Fi or USB. It uses **mutual TLS 1.3** with pinned self-signed Ed25519 identities (no CA; **attestation** here means verifying a peer's certificate fingerprint against the pinned set), and a MessagePack-framed **TMP** protocol with sequence/replay checks and bounded message sizes. Workloads are deterministic, compiled-in allowlisted operations (23 registry entries, including `matrix_mul`, hashes, compression, tensor/image operations); arbitrary code execution is not supported.

What works (verified from source/docs and host tests):

- **Bidirectional boost/compute** over Wi-Fi and USB: phone→PC and PC→phone jobs, with checksum verification and both-way resource summaries.
- **Pairing and persistence:** Ed25519 identities and pinned peer certificates survive restarts; Wi-Fi discovery uses UDP `15560`, pairing HTTP `15557`, PC TLS worker `15558`, phone worker `15555`; the local dashboard is loopback-only at `127.0.0.1:38421` with a random per-launch token.
- **USB:** ADB `forward`/`reverse` auto-pairing and connection; optional desktop integration script.
- **Phase integration:** `resources/tetramesh_tetra_phase.tetra` is compiled at build time by the unmodified Tetra compiler (`tetramesh-core/build.rs`) and wired into job dispatch/verification. This is a software orchestration abstraction, not a physical 4D claim.
- **Recovery, scheduling, telemetry:** measured-RTT cost model, bounded failover/retry, peer trust/revocation, remote CPU/memory/network/battery/thermal telemetry with honest `Unknown`/`Unavailable` values; Android 16 procfs restrictions use cpuidle/TrafficStats fallbacks (approximate).
- **Ollama adapter/router:** optional warm/keep-alive HTTP adapter and a complete-request router for multiple Ollama endpoints; no model sharding, no ggml kernel hooks, and no proven inference speedup.

Build and run the desktop helper (from `tetra_mesh/`):

```bash
cd tetra_mesh
cargo build --release -p tetramesh-desktop --bin tetramesh-launcher
./target/release/tetramesh-launcher --no-browser
# optional user-level install (launcher, wrapper, icon, desktop entries):
bash scripts/install_desktop_integration.sh
```

Launcher flags: `--port <PORT>` (default `38421`, falls back to an ephemeral port), `--no-browser`, `--print-kernel`, `--help`. It prints the tokenized local URL and LAN addresses. Pairing is open for 5 minutes after launch or via `POST /api/arm_pairing` with the launch token.

Build the Android APK (from `tetra_mesh/`, adjust NDK path; requires Android SDK/NDK and the Rust Android target):

```bash
export ANDROID_NDK_HOME=$HOME/android-dev/android-sdk/ndk/26.1.10909125
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang
export CC_aarch64_linux_android=$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER
export AR_aarch64_linux_android=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar
cargo build -p tetramesh-android --target aarch64-linux-android --release --features jni-bridge
install -Dm644 target/aarch64-linux-android/release/libtetramesh.so android/app/src/main/jniLibs/arm64-v8a/libtetramesh.so
cd android && ./gradlew assembleRelease    # R8-minified, debug-key signed
adb install -r app/build/outputs/apk/release/app-release.apk
```

The Android app ships Wi-Fi + USB only, with no Bluetooth, camera, location, contacts, or storage permissions. Optional Shizuku is used only for enhanced telemetry and is never required; no root is required. The Tauri/React desktop frontend in `desktop/` requires Node.js 18+, npm, and platform WebView libraries; it was not bundled in the latest verification, while the pure-Rust launcher above is the working path.

Ollama router settings (see `tetra_mesh/docs/ollama_integration.md`):

| Variable | Default / values |
| --- | --- |
| `TETRAMESH_OLLAMA_ENDPOINTS` | Comma-separated `name=url` or `url`; falls back to `TETRAMESH_OLLAMA_ENDPOINT` or `http://127.0.0.1:11434` |
| `TETRAMESH_OLLAMA_ROUTING` | `latency` (default), `round_robin`, `ordered` |
| `TETRAMESH_OLLAMA_MAX_CONCURRENCY`, `..._QUEUE_TIMEOUT_SECS` | In-flight limit default `1` (1–64); queue wait default `30` s (1–3600) |
| `TETRAMESH_OLLAMA_ATTEMPT_TIMEOUT_SECS`, `..._CONNECT_TIMEOUT_MS`, `..._PROBE_TTL_MS` | Generation `300` s (1–3600); connect `500` ms (50–10000); probe TTL `10000` ms (100–300000) |
| `TETRAMESH_OLLAMA_MODEL`, `TETRAMESH_OLLAMA_KEEP_ALIVE` | Warmup model/keep-alive settings |

Routing selects complete requests among healthy endpoints; failed attempts fail over, and per-endpoint tok/s is computed only from real Ollama `eval_count`/`eval_duration` metadata.

### Benchmarks and physical-device results (honest reading)

- **TetraMesh host benchmarks:** `scripts/run_benchmarks.sh` runs `tetramesh-bench` (matrix multiply, SHA-256, zlib, TMP roundtrip, Tetra phase fold/unfold). Results in `tetra_mesh/docs/benchmarks.md` are host/device/transport-specific.
- **Physical Android validation (recorded 2026-12-23, Samsung SM-S901W, Android 16, USB):** for 512×512 `matrix_mul`, local execution was 44.97 ms, remote wall 342.00 ms (speedup 0.131×), combined 241.51 ms (speedup 0.186×), with checksums verified and combined output bit-identical to local. USB/TMP overhead dominated; **no acceleration is claimed**. Absolute timings vary by host load and session.
- **Ollama:** sequential A/B runs showed no evidence of inference acceleration from TetraKernel/TetraMesh (current integration is HTTP warm/keep-alive only). Android has no Ollama/llama.cpp runtime or model installed; distributed inference is not implemented.
- **Tetra language benchmark audit:** see workflow 5 above; cross-language rankings are not equivalent-work speedups.

## Testing

**Tetra compiler/toolchain (repo root):**

```bash
cargo test --release                                      # 230 passed
Tetra test tests/tetra                                    # 27 passed
TETRA_BIN=target/release/Tetra bash tests/negative_validation.sh   # 10 passed
TETRA_BIN=target/release/Tetra bash tests/backend_parity.sh        # Rust/LLVM/interp; needs clang
TETRA_BIN=target/release/Tetra bash tests/cli_validation.sh        # needs clang for full LLVM checks
./tests/phasebridge_4d.sh && ./tests/phaseserver_4d.sh
bash scripts/release_check.sh --quick                     # build + tests + parity + validation + bench smoke
```

`tests/backend_parity.sh` compares stdout and exit code across Rust, LLVM, and interpreter for every `tests/tetra/*.tetra`; without `clang`, LLVM checks fail or are skipped. CI installs `clang`, builds `Tetra` and `tetra_c`, and runs the test, validation, and benchmark-smoke steps.

**TetraMesh (from `tetra_mesh/`):**

```bash
cargo test --workspace                 # 287 passed at last run
cargo run -p tetramesh-fuzz -- 10000   # deterministic corpus, no panics
bash scripts/run_e2e_tests.sh          # real-TLS host E2E (desktop ↔ Android worker backend)
TK_DISABLE=1 cargo run --release -p tetramesh-desktop --example remote_bench
python3 scripts/validate_architecture.py
```

Physical-device tests are hardware-gated (connect an Android phone over ADB/USB); see `tetra_mesh/AGENT_BLOCKERS.md` and `tetra_mesh/docs/development_checkpoint.md`.

## Repository map

```text
src/compiler/, src/runtime/, src/bin/   compiler pipeline, runtime experiments, tetra_c + Tetra CLI + helpers
docs/                                   SPEC, language reference, CLI, compiler status, phase demos, security notes
examples/, tests/                       runnable demos + legacy design demos; tests/tetra, compile_fail, CLI/parity/phase harnesses
benchmarks/                             C/Rust/Tetra suite, repeated-run stats, firewall boundary helpers
showcase_firewall_bypass/, tetra_fold_sandbox/   fail-closed runner, policy gates, L3/L4/TLS lab, multi-hop testbed, verdicts
tetra_kernel/, tetra_mesh/              Android C/JNI port + tkd adapter; PC↔Android compute-sharing workspace
editors/vscode/, tetra_4d_viewer/       syntax highlighting + LSP client; standalone 4D-to-3D viewer (browser, no build)
```

## Safety and scope

The firewall showcase and classroom lab are loopback-only (`127.0.0.1` / `127.0.0.x`). The multi-hop testbed is local and isolated: `netns` uses private subnets with no default routes; the userspace fallback uses private `AF_UNIX` links in a `0700` temp directory. There are zero external targets, no external network calls, and no claims of firewall bypass. Harness outcomes are classified conservatively; ambiguous results are not counted as wins. TetraKernel's public header documents safety invariants (no `/etc/ld.so.preload` changes, no injection into privileged/system processes such as `sudo`, `ssh`, or `systemd`, kill-switch fallback on error); it is research code and not a production memory-safety guarantee.

Tetra is an active research effort and welcomes contributions, device testing, and research collaboration; see `CONTRIBUTING.md` and `docs/`.

## License

MIT. See [`LICENSE`](LICENSE). The repository's `LICENSE` covers the project; the Android TetraKernel port and TetraMesh crates declare MIT in their manifests/headers, and no separate license files are present in this checkout.
