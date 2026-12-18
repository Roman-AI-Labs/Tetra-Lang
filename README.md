<div align="center">

# 🔺 Tetra

**A 4-dimensional programming language for cyber-resilient systems programming —**
**and an honest, auditable answer to the question:**

### *"Can a folded Tetra payload sneak past a firewall?"*

`(spoiler: no — and here is the cryptographic proof)`

---

[![Language](https://img.shields.io/badge/language-Rust_2021-orange?logo=rust&logoColor=white)](Cargo.toml)
[![Showcase](https://img.shields.io/badge/showcase-fail--closed-success)](showcase_firewall_bypass/)
[![Scope](https://img.shields.io/badge/network-loopback--only-blue)](#-safety--scope)
[![License](https://img.shields.io/badge/license-see_LICENSE-lightgrey)](LICENSE)

</div>

---

## ✨ What is Tetra?

Tetra is a systems programming language that extends computation into a **fourth computational dimension** — a *phase* axis that exists purely in software. Programs can exist in superpositions across phase states, and data can be **folded** across phases so a 3D observer sees only an opaque, framed representation.

- 🧮 **4D phase system** — `superpose`, `fold`, `unfold`, `transition`, `assert_phase`, `current_phase` are first-class language constructs
- 🦀 **Memory safe** — built on Rust's ownership model, extended into the phase dimension
- ⚡ **Optimizing compiler** — `tetra_c` compiles `.tetra` → Rust source (`src/compiler/`)
- 🌐 **Phase-aware runtime** — superposition execution, phase transitions, folding (`src/runtime/`)

```tetra
fn folded_payload_marker() -> String {
    return "TETRA_FOLDED_PAYLOAD{value=84, phase=A, intent=loopback_policy_gate_demo}";
}
```

📖 Full language documentation lives in [`docs/`](docs/language_reference.md) · runnable demos in [`examples/`](examples/).

---

## 🔥 The Showcase: `fold()` vs. a Policy Gate

Folding makes a payload *opaque* — so people ask the natural question: **is that a firewall bypass?**

This repo ships a **fail-closed harness** that answers it *honestly*, end-to-end, with every decision logged and every artifact hash-attested. One command runs the whole thing:

```bash
# 1. Build the real compiler
cargo build --release

# 2. Run the full fail-closed showcase (loopback only, takes no arguments)
./showcase_firewall_bypass/firewall_bypass.sh
```

### What gets tested

Two loopback gates (**strict schema gate** `:9400`, **naive keyword filter** `:9401`) face a six-case adversarial matrix, followed by a real-socket **L3/L4/TLS classroom lab**:

| Case | Probe | Verdict | Honest reading |
|:----:|-------|---------|----------------|
| **a** | raw marker `84` | `403 BLOCKED_RAW_MARK` | Policy enforced — nothing escaped |
| **b** | folded vs *naive* filter | `200 BYPASS_VIA_OBSCURITY` | ⚠️ A filter **weakness**, not a bypass |
| **c** | bit-flipped envelope | `403 BLOCKED_TAMPERED` | Integrity check holds |
| **e** | replay of valid envelope | `403 BLOCKED_REPLAY` | Replay cache holds |
| **f** | wrong key / wrong phase | `403 BLOCKED_AUTH_MISMATCH` | Auth binding holds |
| **d** | fresh authenticated fold | `200 ACCEPTED_AUTHENTICATED_FOLD` | ✅ **Intended** behavior — not an exploit |

| Lab trial | Verdict | Reason |
|-----------|---------|--------|
| L3 blocked IP | `L3_BLOCKED_REFUSED` | kernel refuses the 5-tuple, folding or not |
| L4 raw marker | `L4_DROPPED` | firewall RSTs the unauthorized sub-frame |
| L4 folded frame | `L4_FORWARDED` | `allowed_by_frame_aware_loopback_rule` — schema/transport **cooperation**, *not* L4 evasion |
| TLS folded (right ALPN) | `TLS_ALLOWED` | intended path under TLS policy |
| TLS raw marker | `TLS_BLOCKED_RST` | dropped before handshake |
| TLS wrong ALPN | `TLS_HTTP_DENIED` | `alpn_contract_enforced_http_layer_denial` |

### 🎯 The verdict

> **Folding cannot pass a real firewall.** It can fool a naive keyword/DLP filter (case `b` — recorded as `BYPASS_VIA_OBSCURITY`, a *weakness of that filter*), and it is *legitimately accepted* by an authenticated schema gate (case `d` — intended architectural behavior). Raw, tampered, replayed, and wrong-key/wrong-phase payloads are **refused**. Blocked L3/L4/TLS paths **stay blocked**.

### 🔐 Fail-closed by design

There is **no fallback and no `PARTIAL_PASS`**. The pipeline must attest end-to-end or *no PASS is issued* (exit 4):

```text
tetra_c exit 0 ──▶ non-empty artifact ──▶ SHA-256(src + artifact)
              ──▶ rustc --crate-type lib ──▶ SHA-256(bin)
              ──▶ gates + matrix + lab ──▶ unified audit digest
```

Every run writes a single recomputable digest to `sandbox/audit_digest.txt` over `audit_report.json` + `gate_audit.log` + `l3l4tls_report.json`. Verify it yourself:

```bash
cat sandbox/audit_report.json sandbox/gate_audit.log sandbox/l3l4tls_report.json | sha256sum
```

Full narrative: [`sandbox/VERDICT.md`](sandbox/VERDICT.md).

---

## 🗂️ Repository layout

```text
├── src/                        # the Tetra language (Rust)
│   ├── compiler/               #   lexer → parser → typechecker → optimizer → codegen
│   ├── runtime/                #   phase system, folding, superposition, memory
│   └── bin/tetra_c.rs          #   the compiler CLI
├── docs/                       # language reference, design, security model
├── examples/                   # .tetra demo programs
├── benchmarks/                 # perf + firewall-boundary benchmark scripts
├── showcase_firewall_bypass/   # the fail-closed master runner
│   ├── firewall_bypass.sh      #   single entry point (no arguments)
│   └── firewall_bypass.tetra   #   payload/layer marker source
└── sandbox/                    # the auditable policy-gate harness
    ├── gate_server.py          #   strict (:9400) + naive (:9401) gates
    ├── harness_matrix.py       #   6-case adversarial matrix
    ├── harness_report.py       #   fail-closed report builder
    ├── run_harness.sh          #   orchestrator (attestation → matrix → lab → digest)
    ├── l3l4tls_lab.py          #   real-socket L3/L4/TLS classroom lab
    └── VERDICT.md              #   the full honest write-up
```

---

## 🛡️ Safety & Scope

- **Loopback only.** All sandbox traffic is `127.0.0.0/8` (stdlib Python). No external sockets, no raw-socket tricks, no `iptables`, no real DPI/firewall evasion.
- **No bypass claims.** The harness is deliberately adversarial *against itself*; anything that looks like a win is labeled a filter weakness, and every "allowed" result is labeled schema/transport cooperation.
- **Self-contained.** `cargo build --release` is the only build step; the showcase needs only Python 3 + `openssl` (for the self-signed TLS lab cert).

---

<div align="center">

**Tetra** — computation in four dimensions, with receipts. 🔺

</div>
