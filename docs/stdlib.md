# Tetra Standard Library & Builtins

Tetra currently exposes its runtime surface through compiler builtins (there is
no separate package-style stdlib yet). This document lists what is implemented
across the Rust backend, LLVM backend, and reference interpreter.

## Console and process

| Builtin | Signature | Notes |
|---|---|---|
| `emit_u64(v)` | `u64 -> ()` | Print decimal integer + newline |
| `emit_str(s)` | `String -> ()` | Print string to stdout |
| `emit_line(s)` | `String -> ()` | Print string + newline |
| `emit_stderr(s)` | `String -> ()` | Print string to stderr |
| `exit(code)` | `u64 -> !` | Exit process with code |
| `args_count()` | `() -> u64` | Number of user arguments |
| `args_get(i)` | `u64 -> String` | `i`-th user argument |
| `now_ns()` | `() -> u64` | Monotonic-ish timestamp in ns |

## Strings and math

| Builtin | Signature | Notes |
|---|---|---|
| `str_len(s)` | `String -> u64` | UTF-8 byte length |
| `str_eq(a, b)` | `(String, String) -> bool` | String equality |
| `str_concat(a, b)` | `(String, String) -> String` | Concatenation |
| `sqrt(x)` | `f64 -> f64` | Square root |
| `abs_f64(x)` | `f64 -> f64` | Absolute value |
| `sin(x)`, `cos(x)` | `f64 -> f64` | Trigonometric functions |
| `min_u64(a, b)`, `max_u64(a, b)` | `(u64, u64) -> u64` | Integer min/max |
| `u64_to_f64(x)` | `u64 -> f64` | Integer-to-float conversion |

## File I/O

| Builtin | Signature | Notes |
|---|---|---|
| `read_file(path)` | `String -> String` | Read UTF-8 file; returns `""` on error (Rust/interp) |
| `write_file(path, content)` | `(String, String) -> u64` | Returns 1 on success, 0 on failure |
| `file_exists(path)` | `String -> bool` | Path existence check |

## Phase operations

| Builtin | Signature | Notes |
|---|---|---|
| `current_phase()` / `phase_get()` | `() -> u64` | Current phase id |
| `phase_transition(to)` | `u64 -> u64` | Set phase; returns previous phase |
| `phase_write(slot, value)` | `(u64, u64) -> u64` | Phase-local store; returns phase |
| `phase_read(slot)` | `u64 -> u64` | Phase-local load (0 if absent) |
| `phase_has(slot)` / `phase_clear(slot)` / `phase_reset()` | phase store helpers | Rust + interpreter |
| `fold_scalar(v, key)` / `unfold_scalar(f, key)` | phase-bound scalar fold/unfold | `u64` handle / `f64` value |
| `folded_observe(f)` | `u64 -> f64` | Non-payload observable projection |

Generic `fold(value, Phase(n))` / `unfold(folded)` are language expressions and
are supported by all three backends.

## Superposition

`superpose { e1, e2, ... }` and labeled
`superpose { Phase(n): e, ... }` evaluate sequentially and collapse results with
`+`, restoring the prior phase after labeled branches. Parallel/SIMD execution is
not yet implemented.

## Experimental / backend-specific

- `multivector`, `geo_product`, `mv_reverse`, `mv_mix_key`,
  `mv_project_scalar`, `fold_mv`, `unfold_mv`: implemented in the Rust backend
  runtime; not yet lowered by LLVM/interpreter.
- `http_listen`, `http_accept`, `http_method`, `http_path`, `http_req_phase`,
  `http_body_u64`, `http_respond`, `http_handle_next`, `http_fold_*`: experimental
  loopback-only PhaseServer framing builtins in the Rust backend; not available
  in LLVM/interpreter. They do not bypass firewall/security policy.

## Current limitations

- No collection types (`Vec`, `HashMap`, etc.) in the language surface yet;
  arrays are fixed-size and stack-based.
- No structured `Result`/`Option`/`?` error propagation yet; errors are reported
  via diagnostics, return values, or process exit/abort.
- String formatting is limited to `str_concat` and `emit_*`; no general format
  machinery.
- Networking is limited to the experimental Rust-backend HTTP framing helpers;
  no general sockets API in the language yet.
