# Tetra

A systems programming language exploring a fourth computational dimension — a *phase* axis implemented purely in software — together with a fail-closed, hash-attested harness that tests the one question the design inevitably raises: **does folding traffic constitute a firewall bypass?**

The answer, established by the evidence in this repository, is no. This README exists to state precisely what the language is, what is proven, what remains research-grade, and to let the showcase artifacts speak for themselves.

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

**The compiler pipeline, end to end, for the supported subset.** `tetra_c` (lexer → parser → typechecker → optimizer → codegen) compiles `.tetra` source to Rust source, which is then independently compiled and link-checked with `rustc --crate-type lib`. The supported source-level subset today is deliberately narrow — `fn` definitions with return types and `return` statements; `examples/hello.tetra` and the showcase marker source compile cleanly. This baseline compiles and links on a clean machine with a single `cargo build --release`.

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

A real-socket **L3/L4/TLS classroom lab** (`sandbox/l3l4tls_lab.py`) then places the same folded frame behind a simulated policy firewall (a TCP proxy enforcing a 5-tuple allow rule and a frame-aware drop rule) and a genuine TLS server with ALPN:

| Trial | Observed verdict | Recorded reason |
|-------|------------------|-----------------|
| L3 to blocked IP | `L3_BLOCKED_REFUSED` | Kernel refuses the 5-tuple regardless of folding |
| L4 raw marker through firewall | `L4_DROPPED` | Firewall RSTs the unauthorized sub-frame |
| L4 folded frame through firewall | `L4_FORWARDED` | `allowed_by_frame_aware_loopback_rule` — schema/transport **cooperation**, explicitly not L4 evasion |
| TLS folded frame, correct ALPN | `TLS_ALLOWED` | Intended path under TLS policy |
| TLS raw marker | `TLS_BLOCKED_RST` | Dropped before the handshake |
| TLS wrong ALPN | `TLS_HTTP_DENIED` | `alpn_contract_enforced_http_layer_denial` |

Blocked paths stay blocked. Folded traffic traverses only the path policy already permits, and only when it is also the authorized framed representation.

### The attestation chain — fail-closed by design

The harness (`sandbox/run_harness.sh`) has no tolerant mode and issues no `PARTIAL_PASS`. Any failure aborts with exit 4 and no PASS:

```text
tetra_c exit 0
  -> non-empty generated artifact
  -> SHA-256 of source and artifact
  -> rustc --crate-type lib link check
  -> SHA-256 of resulting binary
  -> gate matrix a-f all green
  -> L3/L4/TLS lab PASS_LAB, all six verdicts as expected
  -> unified digest
```

Each run writes a single SHA-256 digest to `sandbox/audit_digest.txt` over `audit_report.json` + `gate_audit.log` + `l3l4tls_report.json`. It is independently recomputable:

```bash
cat sandbox/audit_report.json sandbox/gate_audit.log sandbox/l3l4tls_report.json | sha256sum
```

If `tetra_c` is missing, rejects the source, or produces an artifact `rustc` cannot compile, the run fails closed: no stub, no reference implementation stand-in, no PASS. This property is tested by removing the compiler binary and confirming the exit path.

## What is still research-grade

Honesty requires separating the proven baseline from the designed whole:

- **Grammar coverage.** The parser, AST, typechecker, optimizer, and codegen contain the machinery for the full 4D surface — `superpose`, `fold`, `unfold`, `transition`, phase types (`Folded<T>`), and the rest — and the runtime (`src/runtime/`) implements folding, superposition execution, and phase transitions. The current `tetra_c` build, however, accepts only the narrow `fn`-and-`return` subset described above. Consequently, of the example programs under `examples/`, only `hello.tetra` compiles today; the advanced demos (`folding_demo.tetra`, `superposition_demo.tetra`, etc.) express the *intended* grammar and are rejected by the current build.
- **The showcase exercises folding semantics through a reference model** of what `fold()` denotes (opaque framed representation), because the native fold path is not yet reachable from compilable source. The gate, integrity, replay, auth, and lab results are real; the folding itself is modeled.
- **Claims of network transparency or steganographic properties** in the design documents are aspirations, not measurements. The only tested network claim in this repository is the negative one stated above: folding does not evade real policy enforcement.
- The phase-memory, geometric-algebra, and networking experiments under `src/runtime/` and `examples/` compile as Rust library code but are not yet wired into a stable language surface.

The near-term engineering path is therefore clear: extend the accepted grammar until the example corpus compiles natively, and promote the reference fold model into compiled code paths.

## Repository layout

```text
src/                        The Tetra language, in Rust
  compiler/                   lexer, parser, typechecker, optimizer, codegen
  runtime/                    phase system, folding, superposition, memory, network
  security/                   formal verification and side-channel modules
  bin/                        tetra_c (compiler) and associated tooling
docs/                       Language reference, design, security model
examples/                   .tetra programs (see note above on what compiles)
benchmarks/                 Performance and firewall-boundary benchmark scripts
showcase_firewall_bypass/   The fail-closed master runner and marker source
sandbox/                    The auditable policy-gate harness
  gate_server.py              strict (:9400) and naive (:9401) gates
  harness_matrix.py           six-case adversarial matrix
  harness_report.py           fail-closed report builder (PASS or FAIL, no partial)
  run_harness.sh              orchestrator: attest -> matrix -> lab -> digest
  l3l4tls_lab.py              real-socket L3/L4/TLS classroom lab
  VERDICT.md                  the full analysis behind the central claim
```

## Safety and scope

All showcase traffic is loopback (`127.0.0.0/8`), stdlib-only Python. There are no raw sockets, no external network calls, no firewall manipulation, and no claims of bypass. The harness is adversarial against its own conclusions; ambiguous outcomes are always classified toward the less flattering interpretation. Full detail: `sandbox/VERDICT.md`.

## License

MIT. See `LICENSE`.

---

The claim is narrow. The evidence is complete. The receipts are in `sandbox/`.
