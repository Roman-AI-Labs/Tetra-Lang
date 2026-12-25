# Tetra

A systems programming language exploring a fourth computational dimension — a *phase* axis implemented purely in software — together with a fail-closed, hash-attested harness that tests the one question the design inevitably raises: **does folding traffic constitute a firewall bypass?**

The answer, established by the evidence in this repository, is no. This README exists to state precisely what the language is, what is proven, what remains research-grade, and to let the showcase artifacts speak for themselves.

> **Status: Under Construction.** This project is an active research/engineering effort and is **open to collaborations** — contributions, device testing, and research partnerships are welcome.

---

## What Tetra is

Tetra extends a Rust-family systems language with a phase dimension. The central ideas:

- **Phase annotations** — code and data carry a phase coordinate. Phases are discrete execution/observation contexts, not threads or processes.
- **Superposition** — `superpose` executes a computation across multiple phase states.
- **Fold / unfold** — `fold(data, Phase(...))` renders a payload into an opaque, framed representation keyed to a phase; `unfold` reverses it given the correct phase binding. To an observer without the phase binding, folded data is an inert framed blob.
- **Phase transitions** — explicit control flow across phases (`transition`, `assert_phase`, `current_phase`).

Folding is a *representation transform*, not encryption and not tunneling. It changes what the bytes look like to a 3D observer. What it does not change — and cannot change — is where those bytes are allowed to go. That distinction is the subject of the showcase below.

```tetra
fn folded_payload_marker() -> String {
    return "TETRA_FOLDED_PAYLOAD{value=84, phase=A, intent=loopback_policy_gate_demo}";
}
```

## What currently exists and is proven

**The compiler pipeline, end to end.** `tetra_c` (lexer → parser → typechecker → optimizer → codegen) compiles `.tetra` source to idiomatic Rust, which is then built with `rustc` / Cargo. The accepted surface includes functions, typed locals (`u64` / `f64` / …), `while` loops (lowered to Rust `for` where safe), arithmetic, and the benchmark kernels under `benchmarks/tetra/`. Release builds are a single command:

```bash
cargo build --release --bin tetra_c
```

A user-facing native CLI is also available (install with `bash install.sh`):

```bash
Tetra hello.tetra              # compile and run (Rust backend)
Tetra run hello.tetra          # explicit run
Tetra build hello.tetra        # build a native executable
Tetra check hello.tetra        # parse/validate/type-check
Tetra new demo                 # create a project with Tetra.toml
Tetra test                     # run tests/tetra/*.tetra
Tetra lsp                      # language server (diagnostics/hover/definition)
Tetra --help
```

The CLI stages builds on an executable filesystem when the source tree lives on
a noexec mount such as Android `/sdcard`. An optional experimental LLVM backend
(`Tetra run --backend llvm ...`) covers the core subset and is validated against
the Rust backend for phase/fold/superpose examples; it is not complete for the
full language. See `docs/cli.md` and `docs/compiler_implementation.md`.

Codegen peepholes (power-of-two `%`→`&` and `/`→`>>` on proven-unsigned values, Horner-form Taylor kernels, paired `sin`/`cos`→`sincos`, float `/const`→`*recip`, FMA shaping) are applied only where semantics are preserved.

**PhaseBridge 4D — native end-to-end phase demo.** `examples/phasebridge_4d.tetra` compiles through real `tetra_c` (parse → typecheck → codegen → `rustc`) and demonstrates phase-bound scalar fold, transition into a foreign phase, wrong-phase unfold rejection, authorised unfold recovery, and language-level labeled `superpose` (sequential multi-phase collapse). No Python model and no hand-substituted Rust. One-shot verification:

```bash
cargo build --release --bin tetra_c
./tests/phasebridge_4d.sh
```

Representative harness output (warnings suppressed; full half-page report):

```text
Tetra PhaseBridge 4D
Native phase-bound fold · transition · unfold · superpose
pipeline .tetra → tetra_c → rustc → native binary

What this programme does
  1. Create payload 84 in phase A (7)
  2. Fold it with a shared key → opaque phase-bound handle
  3. Transition to phase B (3)
  4. Show B cannot see A-local memory; wrong-phase unfold is garbage
  5. Transition back to authorised phase A
  6. Unfold and recover the original value exactly
  7. Superpose { Phase(7), Phase(3), Phase(1) } → collapse 7+3+1
  8. Emit a single status bit: all checks must hold

Observed trace
  phase trail               7 3 7
  payload (phase A)         84
  folded handle sample      888849
  3D projection sample      141007
  phase-A local read        888849
  phase-B local read        0   (invisible across phase boundary)
  wrong-phase unfold sample 0
  recovered payload         84
  superpose collapse        11  (expect 7+3+1 = 11)

Verification
  ✓ Value created in phase A (payload 84)
  ✓ Native fold produced opaque handle
  ✓ Transitioned into phase B
  ✓ Phase-B cannot read phase-A local memory
  ✓ Wrong-phase unfold rejected (no payload leak)
  ✓ Returned to authorised phase A
  ✓ Correct-phase unfold recovered 84
  ✓ Exact bit recovery verified
  ✓ Labeled superpose collapse == 11
  ✓ Superpose phase-restore + verify
  ✓ Final bridge status == PASS
  ✓ Protocol sentinel present
  ✓ Wrong-phase unfold does not leak payload
  ✓ Correct-phase unfold still recovers after mismatch
  ✓ Codegen superpose unit tests green

  PHASEBRIDGE 4D  ·  ALL CHECKS PASSED  ·  NATIVE
```

Semantics and output protocol: `docs/phasebridge_4d.md`. Verification record: `docs/PHASEBRIDGE_4D_VERIFICATION.md`.

**PhaseServer 4D — experimental native Tetra HTTP server.** `examples/phaseserver_4d.tetra` is a real loopback HTTP service compiled through the same pipeline. Thin codegen framing builtins (`http_listen` / `http_accept` / …) bind **127.0.0.1 only**; routing, `phase_transition`, `fold_scalar` / `unfold_scalar`, and wrong-phase rejection live in Tetra source — not a hand-substituted Rust app server. One-shot verification:

```bash
cargo build --release --bin tetra_c
./tests/phaseserver_4d.sh
```

Representative harness output (localhost integration; Docker optional):

```text
Tetra PhaseServer 4D
Native Tetra HTTP · phase-bound fold · loopback only
pipeline .tetra → tetra_c → rustc → native binary
bind     127.0.0.1:8741

What this programme does
  1. Listen on loopback only (127.0.0.1:8741)
  2. GET  /health              → liveness body 1
  3. GET  /phase + phase hdr   → echo requested phase
  4. POST /fold  phase=7 val=84 → fold_scalar, return handle
  5. POST /unfold correct phase → recover payload 84
  6. POST /unfold wrong phase   → HTTP 403, registry untouched
  7. Prove multi-client phase echo does not stick
  8. Optional Docker multi-stage recipe (host-network run)

Observed results
  GET /health               200 / 1
  GET /phase (7 then 3)     200 / 7 , 200 / 3
  POST /fold phase=7,84     200 / handle=1
  POST /unfold phase=7      200 / 84   (recovered)
  POST /unfold phase=3      403 / 0    (wrong-phase reject)
  POST /unfold phase=7 again 200 / 84  (registry intact)
  second fold payload 42    handle=2 → unfold 200 / 42
  missing handle / phase    404 / 400
  unknown path /nope        404
  phase-echo isolation      7 then 3 (no sticky client state)
  checks passed             18
  checks failed             0

  PHASESERVER 4D  ·  ALL CHECKS PASSED
  NATIVE Tetra HTTP  ·  LOOPBACK ONLY
```

Semantics, endpoints, and honest limits: `docs/phaseserver_4d.md`. Multi-stage container recipe: `Dockerfile` (`docker run --network host` so the process-level loopback bind is reachable).


**The fail-closed fold-vs-firewall showcase, fully attested.** Running one command:

```bash
cargo build --release
./showcase_firewall_bypass/firewall_bypass.sh
```

executes the complete pipeline with no fallback and no partial credit, and produces independently verifiable evidence. On the current baseline it exits 0 with all checks green.

### The central claim, evidenced

**Folding does not bypass a real firewall.** The showcase is adversarial against itself: it is designed so that any apparent win is classified on the record as either a filter weakness or as intended gate behavior — never as evasion.

Two loopback gates are deployed: a **strict schema/policy gate** (`127.0.0.1:9400`) enforcing framing, authentication, integrity, phase binding, and replay rejection; and an intentionally weak **naive keyword filter** (`127.0.0.1:9401`) standing in for naive DLP. Six adversarial cases are executed:

| Case | Probe | Observed verdict | Honest reading |
|:----:|-------|------------------|----------------|
| a | Raw marker `84` | `403 BLOCKED_RAW_MARK` | Policy enforced. Nothing escaped. |
| b | Folded envelope vs naive filter | `200 BYPASS_VIA_OBSCURITY` | A **weakness of that filter**, not a bypass. Any encoding (base64, gzip, TLS) defeats a literal-string matcher. |
| c | Bit-flipped envelope | `403 BLOCKED_TAMPERED` | Integrity binding holds. |
| e | Exact resend of a valid envelope | `403 BLOCKED_REPLAY` | Replay cache holds. |
| f | Wrong key / wrong phase | `403 BLOCKED_AUTH_MISMATCH` | Phase/key binding holds. |
| d | Fresh authenticated folded envelope | `200 ACCEPTED_AUTHENTICATED_FOLD` | **Intended gate behavior.** Correct framing + valid credentials are accepted by policy — that is what a gate is for. |

A real-socket **L3/L4/TLS classroom lab** (`tetra_fold_sandbox/l3l4tls_lab.py`) then places the same folded frame behind a stateful simulated policy firewall with passive TLS DPI (ClientHello parsing, SNI/ALPN allowlists, blocked-port listener) and a genuine TLS server with ALPN:

| Trial | Observed verdict | Recorded reason |
|-------|------------------|-----------------|
| L3 to blocked IP | `L3_BLOCKED_REFUSED` | No listener on the blocked loopback port (ECONNREFUSED); not a kernel L3 firewall test |
| L4 raw marker through firewall | `L4_DROPPED` | Firewall RSTs the unauthorized sub-frame |
| L4 blocked-port listener | `L4_DROPPED` | Dedicated deny listener RSTs even a valid folded preamble + ClientHello |
| L4 folded frame through firewall | `L4_FORWARDED` | `allowed_by_frame_aware_dpi_loopback_rule` — schema/transport **cooperation**, explicitly not L4 evasion |
| L4 fragmented ClientHello | `L4_FORWARDED` | DPI reassembles a ClientHello split into 7-byte TCP chunks |
| L4 header-smuggling probe | `L4_DROPPED` | DPI requires a real TLS ClientHello; plaintext raw marker after folded preamble is dropped |
| L4 DPI SNI/ALPN mismatch | `L4_DROPPED` | Wrong SNI or ALPN in ClientHello rejected before upstream |
| TLS folded frame, correct SNI/ALPN | `TLS_ALLOWED` | Intended path under TLS policy |
| TLS raw marker | `TLS_BLOCKED_RST` | Dropped before the handshake |
| TLS wrong SNI (via firewall) | `TLS_BLOCKED_RST` | DPI drops ClientHello before TLS |
| TLS wrong SNI (direct to server) | `TLS_TLS_ALERT` | Server `sni_callback` aborts handshake on wrong/missing SNI |
| TLS raw marker in HTTP header | `TLS_HTTP_DENIED` | Raw marker blocked after TLS termination too |
| TLS wrong ALPN (via firewall) | `TLS_BLOCKED_RST` | DPI drops ClientHello before TLS |
| TLS wrong ALPN (direct to server) | `TLS_HTTP_DENIED` | `alpn_contract_enforced_http_layer_denial` |

Blocked paths stay blocked. Folded traffic traverses only the path policy already permits, and only when it is also the authorized framed representation.

### The attestation chain — fail-closed by design

The harness (`tetra_fold_sandbox/run_harness.sh`) has no tolerant mode and issues no `PARTIAL_PASS`. Any failure aborts with exit 4 and no PASS:

```text
tetra_c exit 0
  -> non-empty generated artifact
  -> SHA-256 of source and artifact
  -> rustc --crate-type lib link check
  -> SHA-256 of resulting binary
  -> gate matrix a-f all green
  -> L3/L4/TLS lab PASS_LAB, all six verdicts as expected
  -> multi-hop testbed PASS_MH (netns kernel enforcement or explicit userspace fallback)
  -> unified digest
```

Each run writes a single SHA-256 digest to `tetra_fold_sandbox/audit_digest.txt` over `audit_report.json` + `gate_audit.log` + `l3l4tls_report.json` + `multi_hop_report.json`. It is independently recomputable:

```bash
cat tetra_fold_sandbox/audit_report.json tetra_fold_sandbox/gate_audit.log tetra_fold_sandbox/l3l4tls_report.json tetra_fold_sandbox/multi_hop_report.json | sha256sum
```

### Isolated 3-hop policy-enforcement testbed

`tetra_fold_sandbox/multi_hop_testbed.py` moves beyond the loopback gates with an isolated three-node topology (`client -> stateful gateway -> TLS backend`) on private `10.203.10.0/24` and `10.203.20.0/24` subnets, with no default routes and zero external targets. On Linux with `CAP_NET_ADMIN` and `ip`/`nft`/`tcpdump`/`openssl` (`TETRA_NET_BACKEND=netns`) it creates real network namespaces, veth pairs, a stateful nftables conntrack/allow/drop/reject gateway, synchronized `tcpdump` ingress/egress PCAPs, and nft rule counters. On PRoot/Termux/Android where `CAP_NET_ADMIN` or those tools are unavailable, `auto` selects an explicit isolated AF_UNIX userspace fallback (inline TLS SNI/ALPN DPI, stateful policy, synthetic PCAPs, `kernel_enforcement=false`, recorded `fallback_reason`) rather than silently reverting to loopback; forcing `TETRA_NET_BACKEND=netns` fails closed with exit 4. See `tetra_fold_sandbox/MULTI_HOP_TESTBED.md` for the topology, telemetry, Docker/Linux Mint paths, and privilege constraints.

Example verified fail-closed run on Termux/PRoot (`auto` selected the userspace fallback because `ip`, `nft`, `tcpdump`, `openssl` were not installed):

```text
[2c] multi-hop policy-enforcement testbed (backend=auto)
  multi-hop overall: PASS_MH
  backend: userspace  kernel_enforcement=False  fallback_reason=missing required tools: ip, nft, tcpdump, openssl
  enforcement counters: connections=9, forwarded=3, dropped=6, blocked_ip_dropped=1,
    blocked_port_dropped=1, blocked_port_rst=1, dpi_non_tls_blocked=1, dpi_sni_blocked=1,
    dpi_alpn_blocked=1, default_dropped=0, icmp_admin_prohibited=1, tcp_rst_sent=4
  pcap ingress: packets=32  pcap egress: packets=18
  checks: a_raw_blocked=True, b_naive_filter_weakness_flagged=True, c_tampered_blocked=True,
    e_replay_blocked=True, f_auth_mismatch_blocked=True, d_fresh_fold_accepted=True,
    real_compiler_attested=True, require_real_tetra_satisfied=True,
    l3l4tls_lab_consistent=True, multi_hop_testbed_consistent=True
  overall: PASS
  audit SHA-256(audit_report.json gate_audit.log l3l4tls_report.json multi_hop_report.json):
  de6346a812bb8d14e01dcacb631a20643d53d3c3a81399f76753ec7c40bdb414
```

The audit digest is per-run (it covers fresh nonces/timestamps and PCAP hashes); a new run produces a new digest that must be recomputed with the `sha256sum` command above. The key invariant is that `multi_hop_testbed_consistent=True` requires the PCAP SHA-256s, enforcement counters, backend stats, trial verdicts, and teardown/fallback metadata to agree with the report.

If `tetra_c` is missing, rejects the source, or produces an artifact `rustc` cannot compile, the run fails closed: no stub, no reference implementation stand-in, no PASS. This property is tested by removing the compiler binary and confirming the exit path.

## What is still research-grade

Honesty requires separating the proven baseline from the designed whole:

- **Grammar coverage.** The parser, AST, typechecker, optimizer, and codegen contain the machinery for the full 4D surface — `superpose`, `fold`, `unfold`, `transition`, phase types (`Folded<T>`), and the rest — and the runtime (`src/runtime/`) implements folding, superposition execution, and phase transitions. The **integer/float kernel subset used by the multi-language benchmarks compiles and runs end-to-end**. **`examples/phasebridge_4d.tetra` is a green native path** for phase transition, phase-local memory, `fold_scalar` / `unfold_scalar`, and labeled `superpose` (self-contained inline runtime). **`examples/phaseserver_4d.tetra` is a green native path** for localhost HTTP with the same phase/fold builtins plus thin loopback framing helpers (not a general sockets/strings stdlib). Broader example programs under `examples/` that lean on heavier `std::` / external-`tetra_rt` surfaces may still hit incomplete paths; those demos express the *intended* grammar and are not all green on every build.
- **The network showcase still exercises framed fold through a reference model** of what a wire `fold()` envelope denotes (opaque framed representation for the loopback gates). That is separate from PhaseBridge’s **in-process** native scalar fold path, which is compilable and verified. The gate, integrity, replay, auth, and lab results remain real; the *network* folding framing is modeled.
- **Claims of network transparency or steganographic properties** in the design documents are aspirations, not measurements. The only tested network claim in this repository is the negative one stated above: folding does not evade real policy enforcement.
- The phase-memory, geometric-algebra, and networking experiments under `src/runtime/` and `examples/` compile as Rust library code but are not yet wired into a stable language surface.

The near-term engineering path is therefore clear: extend the accepted grammar until the example corpus compiles natively, and promote the reference fold model into compiled code paths.


## Performance benchmarks (C / Rust / Tetra)

A multi-language suite lives under `benchmarks/`:

| Path | Role |
|------|------|
| `benchmarks/c/` | C baselines (`bench_*.c` + `Makefile`) |
| `benchmarks/rust/` | Rust baselines (`bench_*.rs`) |
| `benchmarks/tetra/` | Tetra sources (`.tetra` only; Rust is generated) |
| `benchmarks/benchmark.sh` | Visual runner (`--quick` for a short pass) |
| `benchmarks/fixup_tetra_gen.py` | Timing harness around `tetra_c` output |

```bash
cargo build --release --bin tetra_c
./benchmarks/benchmark.sh --quick
```

Results are written under `benchmarks/results_live/` (gitignored). Throughput is **iterations/second** of each named workload (higher is better). The table below is a representative **`--quick`** capture on a ThinkPad T490-class host after the current codegen pass (Horner Taylor / `sincos` fusion, unsigned power-of-two strength reduction, loop lowering, serialization LICM). Absolute numbers vary by machine; **rankings** are the durable signal.

| Workload | C | Rust | Tetra | Leader |
|----------|--:|-----:|------:|:------:|
| normalize | 7.29 K/s | 8.55 K/s | **11.33 K/s** | Tetra |
| dot_product | 15.69 K/s | **25.66 K/s** | 6.96 K/s | Rust |
| rotate_xy | 1.80 K/s | 2.08 K/s | **10.49 K/s** | Tetra |
| cross_product_4d | 4.69 K/s | 6.11 K/s | **11.77 K/s** | Tetra |
| multivector_product | 20.69 K/s | 21.25 K/s | **21.45 K/s** | Tetra |
| combined_4d_ops | — | 6.90 K/s | **8.46 K/s** | Tetra |
| matmul_64x64_naive | 1.72 K/s | 2.05 K/s | **13.85 K/s** | Tetra |
| matmul_64x64_tiled | 1.62 K/s | 5.75 K/s | **10.47 K/s** | Tetra |
| prime_sieve_1M | 211 /s | 210 /s | **807 /s** | Tetra |
| state_evolve_ca_rule110 | 505 /s | 1.43 K/s | **3.30 K/s** | Tetra |
| binary_roundtrip | 1.47 K/s | **1.79 K/s** | 1.60 K/s | Rust |
| xor_payload_encode | 1.43 K/s | **1.84 K/s** | 1.31 K/s | Rust |
| adler32_checksum | 74 /s | 78 /s | **84 /s** | Tetra |
| combined_encode_checksum_serialize | 71 /s | 64 /s | **84 /s** | Tetra |
| single_relay_pipeline | 3.28 K/s | 2.30 K/s | **6.82 K/s** | Tetra |
| batched_relay_pipeline | 353 /s | 231 /s | **7.01 K/s** | Tetra |
| full_lifecycle_relay | 2.07 K/s | 1.97 K/s | **4.36 K/s** | Tetra |
| entropy_tracking | 481 K/s | 558 K/s | **2.76 M/s** | Tetra |
| phase_transition | — | — | **7.18 M/s** | Tetra |
| scalar_fold_unfold | — | — | **381 K/s** | Tetra |
| mv_fold_unfold | — | — | **13.70 K/s** | Tetra |
| phase_mem_write_read | — | — | **130 K/s** | Tetra |

**Summary for that run:** C **0** wins · Rust **3** wins · Tetra **19** wins (22 scored rows). C/Rust **4/4** suites completed; Tetra **5/5** (`4d_math`, `compute`, `serialization`, `relay`, `phase`).

**How to read this fairly.** Several C/Rust kernels **precompute** arrays (vectors, records) once and time a cheap pass over memory. Some Tetra benches still **recompute from indices** inside the timed region (no general array surface in those kernels yet). Where Tetra leads under that handicap, the codegen path is doing real work; where it trails (notably `dot_product` and parts of serialization), the gap is often structural rather than a missing micro-optimization. Tetra does **not** inflate iteration counts or strip `black_box` to manufacture wins.

Also included: firewall-boundary helpers (`benchmarks/firewall_*.sh`, `showcase_firewall_bypass/firewall_bypass.sh`) — orthogonal to the throughput table, covered in the showcase section above.

## Repository layout

```text
src/                        The Tetra language, in Rust
  compiler/                   lexer, parser, typechecker, optimizer, codegen
  runtime/                    phase system, folding, superposition, memory, network
  security/                   formal verification and side-channel modules
  bin/                        tetra_c (compiler) and associated tooling
docs/                       Language reference, design, security model
examples/                   .tetra programs (phasebridge_4d + phaseserver_4d — native 4D slices)
tests/                      phasebridge_4d.sh + phaseserver_4d.sh end-to-end harnesses
Dockerfile                  multi-stage build for PhaseServer 4D (loopback / host-network)
benchmarks/                 C / Rust / Tetra throughput suite + firewall-boundary scripts
showcase_firewall_bypass/   The fail-closed master runner and marker source
tetra_fold_sandbox/         The auditable policy-gate harness
  gate_server.py              strict (:9400) and naive (:9401) gates
  harness_matrix.py           six-case adversarial matrix
  harness_report.py           fail-closed report builder (PASS or FAIL, no partial)
  run_harness.sh              orchestrator: attest -> matrix -> lab -> multi-hop -> digest
  l3l4tls_lab.py              real-socket L3/L4/TLS classroom lab
  multi_hop_testbed.py        isolated 3-hop netns/nftables/tcpdump or AF_UNIX fallback testbed
  mh_workers.py               namespace workers (TLS backend, client trials, direct probes)
  MULTI_HOP_TESTBED.md        multi-hop topology, telemetry, privilege/fallback guide
  VERDICT.md                  the full analysis behind the central claim
```

## Safety and scope

The HTTP gates and classroom lab are loopback-only (`127.0.0.1` / `127.0.0.x`). The multi-hop testbed is also local and isolated: `netns` mode uses private `10.203.10.0/24` and `10.203.20.0/24` subnets with no default routes; `userspace` fallback uses private AF_UNIX links in a `0700` temp directory with no TCP/UDP sockets. There are zero external targets, no external network calls, and no claims of bypass. The harness is adversarial against its own conclusions; ambiguous outcomes are always classified toward the less flattering interpretation. Full detail: `tetra_fold_sandbox/VERDICT.md` and `tetra_fold_sandbox/MULTI_HOP_TESTBED.md`.

## License

MIT. See `LICENSE`.

---

The claim is narrow. The evidence is complete. The receipts are in `tetra_fold_sandbox/`.

---

## TetraKernel — User-Space Performance & IPC Layer

[`tetra_kernel/`](tetra_kernel/) is a companion C library that provides the
low-level runtime primitives Tetra-Lang's phase model maps onto: phase-keyed
arenas, zero-copy SPSC ring buffers, deterministic memoization, and batch SIMD
transforms — all opt-in, kill-switch protected, and completely reversible.

No syscall hooks. No privileged memory. No `/etc/ld.so.preload`. Every function
respects `TK_DISABLE=1` at runtime and falls back to stock behaviour instantly.

### The Five Subsystems

| Subsystem | What it does | Gate |
|-----------|-------------|------|
| **Phase-scoped Arena** | Thread-local bump allocator (up to 16 phases, 256 MB each) — shims `malloc`/`free` via `dlsym(RTLD_NEXT)` | `TK_DISABLE=1` |
| **Zero-Copy Ring** | `/dev/shm` SPSC channel with magic + version validation, atomic head/tail, no locks in hot path | `TK_DISABLE=1` |
| **LRU Memo Cache** | 8-bit hash table (256 entries), LRU eviction, byte cap (256 MB), `TK_CACHE=0` to disable | `TK_CACHE=0|1` |
| **Write-behind Coalescer** | 64 KB internal buffer with tag-based writes and explicit `flush()` | `TK_DISABLE=1` |
| **AVX2 Batch Ops** | Runtime CPUID check → vectorised copy + XOR transform, with scalar fallback | `TK_DISABLE=1` |

### Build & Test in 3 Commands

```bash
cd tetra_kernel
make all          # build libtetrakernel.so + tetrakernel-run
make test         # 150 unit tests (arena, ring, memo, coalesce, avx2, kill-switch)
make bench-ab     # A/B comparison harness (baseline vs tetrakernel)
```

Sanitizer builds:

```bash
make asan         # AddressSanitizer
make ubsan        # UndefinedBehaviorSanitizer
make tsan         # ThreadSanitizer
```

### A/B Benchmark Results (measured on host)

Every benchmark runs twice: **baseline** (TK disabled / cache off) vs
**tetrakernel** (subsystems active). Wall clock (ms) and max RSS (KB) are
reported. These are measured numbers, not projections.

```
--- (a) Allocation-heavy ---
  baseline:    128.979 ms,  1832 KB
  tetrakernel: 123.709 ms,  1832 KB
  ✓ allocation: output matches

--- (b) Ring-buffer IPC vs Pipe ---
  ring: 367.434 ms, 3568 KB | pipe: 229.106 ms, 3568 KB

--- (c) Memoization cache ---
  cold:   base=0.099ms, TK=0.442ms
  hot:    base=1.263ms, TK=1.473ms
  mixed:  base=10.293ms, TK=39.784ms
  ✓ memo: output matches

--- (d) AI Worker simulation ---
  baseline:    DISABLED (ring_create returns TK_ERR_PERM)
  tetrakernel: 253.388 ms, 85972 KB
  ~ ai_worker: baseline produced no output (disabled)
```

**Honest interpretation of the numbers:**

| Workload | Baseline | TK | Delta | What it means |
|----------|----------|----|-------|---------------|
| Allocation-heavy | 128.98 ms | 123.71 ms | **-4%** | Arena bump allocator saves ~5 ms on 560K alloc/free cycles vs glibc. Marginal but consistent. |
| Ring IPC | 229 ms (pipe) | 367 ms (ring) | **+60%** | Same-process SPSC ring is slower than kernel pipe — expected. Ring's value is *cross-process* zero-copy IPC, which this harness doesn't test. |
| Memo cold | 0.099 ms | 0.442 ms | **+346%** | Cache overhead on first access (mutex + hash + LRU bookkeeping). Cold misses pay a measurable cost. |
| Memo hot | 1.263 ms | 1.473 ms | **+17%** | Even on repeated hits, cache overhead is visible. Benefit would be for *cross-function* / *cross-process* sharing. |
| Memo mixed | 10.293 ms | 39.784 ms | **+286%** | Eviction pressure kills performance — LRU maintenance + malloc/free per entry dominates. Weakest result; memo cache needs optimisation. |
| AI Worker | N/A | 253.39 ms | — | Baseline does zero work (ring_create disabled). TK exercises all 5 subsystems: 8 layers × 50 passes, 256KB tensors, ring IPC, memo, XOR transforms. 85 MB RSS. |

**Bottom line:** The arena allocator delivers a small but consistent speedup on
allocation-heavy workloads without increasing memory pressure. The ring buffer
and memo cache show overhead in same-process microbenchmarks — their value
lives in cross-process / cross-function scenarios not yet benchmarked. The
daemon and injection infrastructure is production-grade and kill-switch safe.

### Daemon (tkd — System Tray Dashboard)

```bash
python3 tetra_kernel/adapter/tkd_daemon.py --cli      # terminal dashboard
python3 tetra_kernel/adapter/tkd_daemon.py --status   # quick status check
```

Real-time gauges for ring usage, cache hit ratio, arena pressure, plus a
process table. System tray icon (PyQt6) for persistent monitoring. CLI mode
for ssh/headless sessions.

### Kill-Switch Safety

Every public API function starts with `TK_RET_IF_DISABLED(...)`:

```bash
TK_DISABLE=1 ./my_program       # all subsystems bypassed instantly
TK_ENABLE=0  ./my_program       # equivalent
```

No crashes. No partial state. Zero side effects when disabled. Verified by 150
tests, all pass:

```
PASS: tk_is_disabled false by default
PASS: tk_is_disabled true with TK_DISABLE=1
PASS: ring_create returns TK_ERR_PERM when disabled
PASS: arena_init returns TK_OK when disabled (benign bypass)
...
=== Results: 0 failures ===
```

### Repository Layout (tetra_kernel)

```
tetra_kernel/
├── include/tetrakernel.h     — Versioned C ABI (v0.1.0, error codes, structs)
├── src/tetrakernel.c         — Core implementation (~750 lines, 5 subsystems)
├── src/tetrakernel_avx2.c    — AVX2-accelerated copy + XOR (separate TU, -mavx2)
├── benchmarks/               — 4 benchmark workloads + A/B harness
│   ├── ben_harness.h         — Shared harness header (timing, RSS, telemetry)
│   ├── ben_allocation.c      — 560K alloc/free operations
│   ├── ben_ipc_latency.c     — Ring vs pipe throughput
│   ├── ben_memo.c            — Cold/hot/mixed memoization patterns
│   ├── ben_worker.c          — Full-stack AI worker simulation
│   └── ab_bench.sh           — A/B comparison runner
├── tests/test_tetrakernel.c  — 150 unit tests
├── adapter/tkd_daemon.py     — PyQt6 system tray + CLI dashboard
├── bin/tetrakernel-run.c     — LD_PRELOAD process wrapper
├── tetra_inject.sh           — Bash injection hook (BASH_ENV-friendly)
├── python/tk_site_hook.py    — Python site hook (non-destructive)
├── install_tetrakernel.sh    — One-shot installer (--user / --uninstall)
└── Makefile                  — all, test, asan, ubsan, tsan, bench, bench-ab
```

### When to use TetraKernel

- You have allocation-heavy workloads where glibc's general-purpose allocator
  adds measurable overhead.
- You need cross-process zero-copy IPC between co-operating processes on the
  same host.
- You want deterministic caching with LRU eviction, controlled by environment
  variables.
- You want all of this with an instant kill-switch and zero system footprint.

### When *not* to use TetraKernel (yet)

- You need faster same-process IPC than a Unix pipe — the ring buffer doesn't
  deliver that today.
- You need a high-throughput memo cache under eviction pressure — the LRU
  implementation shows significant overhead.
- You need production-grade memory safety (asan/ubsan pass, but this is
  research code).

### License

TetraKernel is MIT. See [`tetra_kernel/LICENSE`](tetra_kernel/LICENSE).

---


## TetraKernel on Android — the same primitives, in your pocket

`tetra_kernel/android/` is a full **Android port** of the TetraKernel runtime: the
phase-scoped arena, zero-copy ring, memo cache, and batch SIMD transforms are
rebuilt on native Android APIs (Bionic libc, `memfd_create` instead of
`/dev/shm`, ARM **NEON** instead of AVX2) and exposed to a Kotlin UI over JNI.

It ships as a single signed-ready APK (arm64-v8a, minSdk 26) with a terminal-style
dashboard and an opt-in foreground daemon — no root, no syscall hooks, no system
footprint. The kill-switch (`TK_DISABLE=1`) behaves exactly as it does on desktop.

### Desktop — TetraDash

The original desktop daemon (`adapter/tkd_daemon.py`, PyQt6) lives in the system
tray, streams telemetry, and toggles every subsystem live.

<p align="center">
  <img src="elitedash.png"
       alt="TetraKernel × TetraMesh Desktop"
       width="720">
</p>

### Android — TetraKernel app

The Android build re-implements the same runtime for mobile and drives it from a
touch UI: live status dot, enable/disable, single arena benchmark, full benchmark
suite, and a one-tap foreground daemon.

<p align="center">
  <img src="tetrakernel.jpeg"
       alt="Tetra Kernel Android"
       height="640">
</p>

### Side by side

| | Desktop (TetraDash) | Android (TetraKernel app) |
|---|---|---|
| **UI** | PyQt6 system tray + CLI | Kotlin terminal-style dashboard |
| **Build** | `make all` (C + optional Rust) | Gradle + NDK r26b (`make ndk-build`) |
| **SIMD** | AVX2 (runtime CPUID + scalar fallback) | ARM NEON (`-march=armv8-a+simd`) |
| **IPC backing** | `/dev/shm` POSIX ring | `memfd_create` + `mmap` ring |
| **Deliverable** | `libtetrakernel.so` + `tetrakernel-run` | `dist/tetrakernel.apk` (arm64-v8a) |
| **Kill-switch** | `TK_DISABLE=1` | `TK_DISABLE=1` (identical contract) |

Install the APK:

```bash
adb install -r tetra_kernel/android/dist/tetrakernel.apk
```

Build it from source (requires JDK 17 + Android SDK/NDK):

```bash
cd tetra_kernel/android
./gradlew assembleDebug        # → app/build/outputs/apk/debug/app-debug.apk
```

Full port notes, native adaptation details, and platform caveats live in
[`tetra_kernel/android/README-ANDROID.md`](tetra_kernel/android/README-ANDROID.md).

---

## TetraMesh — Secure Bidirectional Distributed Computing

[`tetra_mesh/`](tetra_mesh/) is a secure, bidirectional distributed computing platform connecting PC (Windows/Linux) and Android devices over USB/Wi-Fi. It uses genuine Tetra-Lang phase capabilities to distribute allowlisted computational workloads with real-time visualization via the PhaseLink dashboard.

**Status: Under Construction — open to collaborations.**

### Screenshots

#### Desktop version

<p align="center">
  <img src="elitedash.png"
       alt="TetraKernel × TetraMesh Elite Dashboard (Desktop)"
       width="900">
</p>

#### Desktop browser dashboard

<p align="center">
  <img src="TetraMesh-TetraKernel.png"
       alt="TetraMesh × TetraKernel Desktop Browser Dashboard"
       width="900">
</p>

### Core Features

- **Secure Communication**: TLS 1.3 mutual authentication with certificate pinning
- **Bidirectional Compute**: Dispatch jobs from either device to the other
- **Multiple Transport Options**: USB (ADB forward) and Wi-Fi connectivity
- **Intelligent Scheduling**: Automatic workload distribution based on performance modeling
- **Phase-Based Orchestration**: Using Tetra-Lang's phase system as execution abstraction
- **Resource Visualization**: Real-time dashboard showing available and utilized resources
- **Workload Allowlist**: Explicit job definitions — no arbitrary code execution
- **Distributed Recovery**: Automatic failover and retry mechanisms
- **No root required** on any platform; no cloud dependency for basic operation
- **Optional Shizuku integration** for enhanced telemetry (never required)

### Latest Updates (Specs)

#### Update 2 — Remote Telemetry & Monitoring

**Remote telemetry protocol (TMP)**

- Extended TMP `ResourceMetrics` (`crates/tetramesh-transport/src/tmp/messages.rs`) with optional, backward-compatible fields:
  - aggregate and per-core CPU %
  - memory total / available / utilisation %
  - network RX/TX rates
  - battery, thermal state, temperature °C
  - active / completed / failed jobs
  - cumulative worker execution time
- Missing fields decode as `None`/empty and are never fabricated.

**Android worker**

- Added permission-free sampler (`crates/tetramesh-android/src/telemetry.rs`):
  - `/proc/stat` aggregate and per-core delta CPU utilisation
  - `/proc/meminfo`
  - `/proc/net/dev`
  - best-effort `/sys/class/thermal/thermal_zone*/temp`
- Added public Android battery-temperature broadcast fallback in Kotlin `ResourceProtectionManager` (`ResourceReading.temperature_c`).
- No root, no Shizuku requirement, no new Android permissions.
- Unavailable/restricted sources remain `Unknown` / `Unavailable`.
- Cross-built arm64 `libtetramesh.so` with NDK 26.1 and rebuilt `TetraMesh-debug.apk` (24,179,503 bytes, SHA-256 `2156290177773093def87bce22e51cb2fe8579a0e03e851d2b921e4b6898898e`).

**Desktop coordinator**

- Added `crates/tetramesh-desktop/src/remote_telemetry.rs` for sanitisation/bounds:
  - finite percentage clamping 0–100
  - per-core limit 256
  - memory reconciliation
  - temperature −40..150 °C
  - invalid rates/battery rejected
- Connect now automatically requests telemetry after capability exchange.
- Bounded polling every 2 s with 1.5 s timeout; skips busy channels and paused sharing; wired into launcher and Tauri loop.
- Disconnect/transport failure:
  - marks worker offline
  - deregisters from scheduler
  - removes active CPU/per-core graphs
  - preserves historical counters/memory
  - recomputes cluster totals from online workers only
- Reconnect restores online state and preserves history.
- Worker disappearance during an active job marks it offline.
- Added `ClusterSummary` separating local CPUs, remote CPUs, total reported cluster resources, connected devices, available capacity, active distributed jobs, and local/remote/total memory.
- Updated `WorkerServer::shutdown` to abort active connections so worker disappearance is realistic.

**Desktop UI**

- Embedded launcher UI and React mirror now include **TETRAMESH REMOTE RESOURCES** with:
  - **LOCAL RESOURCES**
  - **REMOTE RESOURCES** — per-device name/id, transport, status, arch, logical CPU count, aggregate/per-core bars, memory available/total/utilisation, current/completed jobs, worker execution time, RTT, measured throughput, temperature, battery/thermal, reliability
  - **CLUSTER SUMMARY**
- Offline devices retain historical cards but active utilisation graphs are removed.
- Preserved Simple Mode and all existing controls.
- Added optional pure-Rust tray model (`TrayStatus` / `TrayMenu::from_status`) with sharing status, worker count, active remote jobs, connection status, and Open/Pause/Resume actions.

**Documentation & verification (Update 2)**

- Updated `docs/development_checkpoint.md`.
- Updated architecture to Revision 2.22: Section 29.6 remote monitoring, Section 25.11 desktop monitoring/tray, Section 14.3 telemetry note, ADR-MONITOR-01, Section 45.11 validation record, Revision 2.22 history.
- `cargo test --workspace -j 4 --no-fail-fast` — 271 passed, 0 failed.
- `cargo clippy --workspace --all-targets -j 4 -- -D warnings` — TetraMesh crates clean; sibling `tetra` emits pre-existing warnings.
- `cargo build --workspace --release -j 4` — passed.
- Embedded UI JS syntax check, headless Chrome DOM smoke, launcher `/api/state` smoke, Android arm64 Rust build, Android Gradle `assembleDebug --no-daemon`, and architecture validation — passed.

#### Update 3 — Physical Android Validation, Bug Fixes & Ollama Findings

**Physical Android validation (Samsung SM-S901W)**

- Confirmed target device: serial `R3CT30DW0YE`, model SM-S901W, Android 16, arm64-v8a.
- Verified installed APK hash matched the local build and native libraries loaded from the APK (`libtetramesh.so`, `libtetrakernel.so`).
- Verified live coordinator ↔ worker connection over USB/ADB, telemetry exchange, memory, battery, thermal, temperature, network rates, and per-core/aggregate CPU telemetry (using the cpuidle fallback for restricted `/proc/stat`).
- Distributed `matrix_mul` 512×512 benchmark ran on the real device with checksum verification. Measured example from the validation run:
  - Local median: 178.3 ms
  - Remote median: 781 ms
  - Combined local+remote median: 461.2 ms
  - Combined output matched local bit-for-bit; both remote and combined were slower than local on this workload, so no speedup was claimed.

**Confirmed bugs fixed**

- Android resource updates were being dropped: `ShizukuMode` was serialized as Debug text (`"Unavailable"`) while Kotlin sent/expected snake_case (`"unavailable"`), causing `ResourceReading` deserialization to fail. Fixed with `as_wire_str()` and updated status/update paths, restoring battery/thermal/temperature/guard updates on device.
- Network telemetry unavailable on Android 16: `/proc/net/dev` is denied to apps. Added a permission-free `TrafficStats` fallback (device-wide, then app-UID counters) in `ResourceProtectionManager`, with cumulative-counter rate calculation in the Rust worker.
- Worker resource guards ignored live state: `is_charging`, `battery_saver_mode`, and `thermal_headroom` were not persisted into job admission. Fixed so charging devices below the battery floor are not rejected and Shizuku thermal headroom is honored.
- Thermal/memory CPU-bound rejection was ineffective: `admit_job` returned `Degraded`, whose `accepts_jobs()` is true, so throttled CPU jobs still ran. Added `ResourceVerdict::Rejected` with `accepts_jobs() == false` and updated tests.
- Added regression tests for the wire-format fix, network rate fallback, charging low-battery admission, and persisted saver/thermal state.

**Ollama findings**

- Fresh baseline measured on the existing system service: 9.297 tok/s median, 5454 ms wall, 399.5% CPU, ~2.19 GB RSS (5 warm runs, deterministic prompt/settings).
- Profiled the actual path: Ollama 0.40.16, gemma2:2b Q4_0, CPU backend `libggml-cpu-haswell.so`, 4 threads, 4096 context, flash attention auto, 25 W long-term CPU power limit.
- Host power/thermal/load variation is large — first burst runs reach ~12.3 tok/s, then sustained runs settle around ~8.8–9.2 tok/s.
- Isolated experiments:
  - `OLLAMA_FLASH_ATTENTION=1`: ~8.87 tok/s sustained — neutral.
  - `OLLAMA_KV_CACHE_TYPE=q8_0`: ~8.86 tok/s, RSS reduced ~200 MB — memory win only.
  - `OLLAMA_IGPU_ENABLE=1` (UHD 620 Vulkan): ~4.4 tok/s — significantly worse.
  - `num_ctx=512`: ~9.0 tok/s, RSS reduced ~390 MB — memory win only.
  - `num_thread=6`: ~9.17 vs ~8.97 tok/s in one comparison (~2%, noisy), not close to the 15% target.
  - Pinning to physical cores: no improvement.
- No genuine ≥15% generation speedup was achieved or claimed. TetraKernel has no ggml/inference hooks, and no TetraKernel or system Ollama changes were made.

**Preserved concurrent work & notes (Update 3)**

- Existing concurrent/uncommitted work preserved: combined local+remote execution, benchmark dashboard panel/API, scheduler live telemetry updates, cpuidle CPU fallback, remote network fields, mock-worker reliability tests, and `scripts/validate_physical_device.py`.
- Pending at the time of Update 3: rebuild/reinstall the Android APK with the latest guard/verdict fixes; re-run workspace tests, clippy, release build, Android build, architecture validation, and physical validation once the device is available; update `docs/benchmarks.md`, `docs/ollama_integration.md`, `docs/development_checkpoint.md`, and the architecture document with the fresh Ollama baseline, profiling evidence, bug fixes, and final test results.


