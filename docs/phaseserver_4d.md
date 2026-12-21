# Tetra PhaseServer 4D

Experimental **localhost HTTP server** written in native Tetra source and
compiled through the real toolchain:

```text
examples/phaseserver_4d.tetra
        │
        ▼
     tetra_c          (lex → parse → typecheck → codegen)
        │
        ▼
  phaseserver_4d.rs   (self-contained Rust: phase runtime + loopback HTTP framing)
        │
        ▼
     rustc -O
        │
        ▼
  phaseserver_4d      (native binary, binds 127.0.0.1:8741)
```

## What this demonstrates

| Capability | How |
|---|---|
| Phase-bound folding | `POST /fold` transitions into `X-Tetra-Phase`, calls `fold_scalar`, stores opaque bits |
| Explicit phase transitions | Tetra `phase_transition` around fold/unfold |
| Incorrect-phase rejection | `POST /unfold` with wrong `X-Tetra-Phase` → **403** body `0`; registry untouched |
| Correct-phase recovery | Matching phase → `unfold_scalar` → **200** with original payload |
| Deterministic execution | Single-threaded accept loop; numeric request protocol |
| No cross-client phase leak | Accept clears request-local phase memory; respond restores phase snapshot |

## What this is **not**

- Not production-ready
- Not a cryptographic product
- Not a public-facing service (loopback bind only)
- Not TLS / auth / multi-worker HTTP
- Not a silently substituted Rust application server: **routing and phase logic are Tetra**

## Endpoints

All bodies are a single decimal `u64` (text/plain).

| Method | Path | Headers | Body | Success |
|---|---|---|---|---|
| `GET` | `/health` | — | — | `200` / `1` |
| `GET` | `/phase` | `X-Tetra-Phase: N` | — | `200` / `N` (echo) |
| `POST` | `/fold` | `X-Tetra-Phase: N` | payload `u64` | `200` / handle |
| `POST` | `/unfold` | `X-Tetra-Phase: N` | handle `u64` | `200` / payload, or `403`/`404` |

Internal fold key never appears on the wire. The fold registry stores
`(handle → folded_bits, bound_phase)` only.

## Builtins added for framing

Thin codegen helpers (same pattern as `emit_u64` / `fold_scalar`):

- `http_listen(port)` — bind **127.0.0.1:port** only
- `http_accept()` — accept one loopback connection, parse limited HTTP/1.1
- `http_method` / `http_path` / `http_req_phase` / `http_body_u64`
- `http_respond(status, body_u64)`
- `http_handle_next` / `http_fold_put` / `http_fold_has` / `http_fold_get` / `http_fold_phase`

Request size capped (`HTTP_MAX_REQ = 2048`). Non-loopback peers are dropped.

## Build & run (host)

```bash
cargo build --release --bin tetra_c
./target/release/tetra_c examples/phaseserver_4d.tetra /tmp/phaseserver_4d.rs
rustc -O --edition 2021 -A unused -o /tmp/phaseserver_4d /tmp/phaseserver_4d.rs
/tmp/phaseserver_4d
# ready marker on stdout: 8008741
```

```bash
curl -s http://127.0.0.1:8741/health
curl -s -H 'X-Tetra-Phase: 7' http://127.0.0.1:8741/phase
curl -s -H 'X-Tetra-Phase: 7' -d '84' http://127.0.0.1:8741/fold
curl -s -H 'X-Tetra-Phase: 7' -d '1' http://127.0.0.1:8741/unfold
curl -s -H 'X-Tetra-Phase: 3' -d '1' http://127.0.0.1:8741/unfold   # 403
```

## Automated tests

```bash
./tests/phaseserver_4d.sh
```

Covers health, phase echo, fold/unfold success, wrong-phase 403, missing
handle 404, missing phase 400, unknown path 404, multi-client isolation, and
optional Docker build when `docker` is available.

## Docker

```bash
docker build -t tetra-phaseserver-4d .
# Host networking so the process-level 127.0.0.1 bind is reachable for tests:
docker run --rm --network host tetra-phaseserver-4d
```

## Limitations (honest)

Tetra still has no general string/socket standard library. PhaseServer works by
extending codegen with a **minimal numeric HTTP framing channel**, analogous to
PhaseBridge’s self-contained phase runtime. A full sockets+strings stdlib would
be a larger language project; this slice keeps the server logic in `.tetra`
without pretending the old aspirational `std::network` demos already compile.
