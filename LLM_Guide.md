# LLM_Guide.md — Tetra Contributor & External-LLM Reference

> **Purpose.** Give an external LLM (or a new contributor) everything needed to
> write, compile, run, and debug **valid Tetra code on the first try**, without
> inventing syntax that does not exist in this repository.
>
> **Ground truth.** Every rule below was verified against the actual source in
> this repo on a Linux x86_64 host:
>
> - Compiler: `src/bin/tetra_c.rs` (CLI), `src/compiler/lexer/*`,
>   `src/compiler/parser/*`, `src/compiler/typechecker/*`,
>   `src/compiler/codegen/generator.rs`.
> - Programs that **provably compile end-to-end today**:
>   `examples/hello.tetra` and all of `benchmarks/tetra/*.tetra`
>   (`bench_4d_math.tetra`, `bench_compute.tetra`, `bench_phase.tetra`,
>   `bench_relay.tetra`, `bench_serialization.tetra`, `tesseract_node.tetra`).
> - Runner scripts: `benchmarks/benchmark.sh`, `benchmarks/run_benchmarks.sh`,
>   `benchmarks/node.sh`, and `benchmarks/fixup_tetra_gen.py`.
>
> **Read this warning first.** Many files under `examples/` (e.g.
> `documentation_example.tetra`, `geometric_algebra_demo.tetra`,
> `folding_demo.tetra`, `superposition_demo.tetra`, `networking_demo.tetra`,
> `phase_relay.tetra`, …) and most prose in `docs/` describe **aspirational /
> future syntax** that the real compiler **does not accept** (they fail
> `tetra_c` with parse errors). Only trust the constructs in this guide, in
> `examples/hello.tetra`, and in `benchmarks/tetra/*.tetra`.

---

## Table of Contents

1. [Quick-Start & Toolchain Workflow](#1-quick-start--toolchain-workflow)
2. [Language Syntax, Types & Core Primitives](#2-language-syntax-types--core-primitives)
3. [I/O, Data Formatting & Host Integration](#3-io-data-formatting--host-integration)
4. [Strict Do / Don't Guardrails for External LLMs](#4-strict-do--dont-guardrails-for-external-llms)
5. [Verification Checklist](#5-verification-checklist)
6. [Appendix: Verified-Capable vs. Aspirational Files](#6-appendix-verified-capable-vs-aspirational-files)

---

## 1. Quick-Start & Toolchain Workflow

### 1.1 What Tetra is

Tetra is a small systems language with an extra "computational phase" dimension
(4D). The compiler **transpiles `.tetra` to Rust source**, which you then build
with `rustc`/`cargo` into a native binary. There is **no interpreter and no JIT**;
execution is always: `foo.tetra` → `tetra_c` → `foo.rs` → `rustc` → native binary.

### 1.2 Build the compiler (Linux x86_64)

```bash
# From the repository root.
cargo build --release --bin tetra_c

# The compiler binary is then at:
#   target/release/tetra_c        (release)
#   target/debug/tetra_c          (debug, if built without --release)
```

Other binaries exist in `src/bin/` (`tetra-opt`, `tetra-debug`, `tetra-security`,
`tetra-bench`, plus debug helpers) but **`tetra_c` is the official CLI** for
turning `.tetra` into Rust. `benchmarks/node.sh` will auto-build `tetra_c` via
`cargo build --release --bin tetra_c` if it is missing.

### 1.3 Compile & run a Tetra program (canonical pipeline)

Interface of `tetra_c` (from `src/bin/tetra_c.rs`):

```text
Usage: tetra-c <input.tetra> [output.rs]
  - If [output.rs] is omitted, output is <input> with ".tetra" stripped + ".rs".
  - Pipeline: lex -> parse -> type check -> codegen (writes Rust source).
```

End-to-end:

```bash
# 1) Transpile .tetra -> Rust source (writes hello_gen.rs)
./target/release/tetra_c path/to/prog.tetra path/to/prog.rs

# 2) Build the generated Rust into a native binary.
#    (The generated file is self-contained Rust; no external crate is needed
#    for the supported builtin set — see §2.5 / §3.)
rustc -O --edition 2021 -A unused path/to/prog.rs -o path/to/prog_bin

# 3) Run it.
./path/to/prog_bin
```

You can also route the generated file through `cargo` by dropping it into a
crate `src/main.rs` (this is exactly what `benchmarks/benchmark.sh` does per
benchmark), but a bare `rustc -O --edition 2021` call is the simplest host build.

### 1.4 Where errors surface

- **Parse errors** → printed to stderr by `tetra_c`, exit code **1**:
  `error: parse failed for '<file>':` — one line per `ParseError`
  (e.g. `Unexpected token 'RBrace' ... Expected one of: Semi`).
- **Type errors** → printed to stderr by `tetra_c`, exit code **1**:
  `error: type check failed for '<file>':` — e.g.
  `Undefined variable: \`foo\`` or `Type mismatch in return type ...`.
- **Rust errors** (only if you bypass the supported builtin set and reference
  the unavailable `tetra_rt` crate) → printed to stderr by `rustc`/`cargo`.
  See §4 "Don't: reference the `tetra_*` keyword AST path".

### 1.5 Runner scripts (benchmarks & node)

```bash
# Visual side-by-side benchmark runner: builds C, Rust, and Tetra benchmarks,
# runs them, and renders a live comparison table.
./benchmarks/benchmark.sh               # full run
./benchmarks/benchmark.sh --quick       # fewer iterations (QUICK=1 forwarded)
./benchmarks/benchmark.sh --no-color    # disable ANSI colors (honors NO_COLOR)
#   --out-dir DIR  (default benchmarks/results_live)

# Alternate, simpler benchmark runner (JSON/console output into --target-dir).
./benchmarks/run_benchmarks.sh [--quick] [--json-only] [--target-dir DIR]

# 4D Tesseract node: compiles benchmarks/tetra/tesseract_node.tetra with
# tetra_c -> rustc and renders its structured stdout stream into an
# ANSI/ASCII (or --braille) terminal animation. Self-verifying smoke test:
chmod +x benchmarks/node.sh
./benchmarks/node.sh --once --no-color  # renders a single frame and exits
#   --fps N  --braille  --ascii  --no-color  --once  --help
```

`benchmarks/benchmark.sh` Tetra lane internals (so you can reproduce it):

1. `tetra_c benchmarks/tetra/bench_X.tetra results_live/bench_X_generated.rs`
2. Copy the generated file to `results_live/tetra_bench_X_crate/src/main.rs`.
3. Run `python3 benchmarks/fixup_tetra_gen.py src/main.rs <family>`, which
   strips the `#![...]` inner attributes (converted to `#[...]`) and the
   auto-generated `fn main() { main_fn(); }`, then prepends a timing harness +
   JSON emitter.
4. `cargo build --release` in that temp crate; the result is executed with
   `QUICK=1` when `--quick` is set. It expects to find `bench_*` functions and a
   `main_fn()` body calling them (that is how variants are discovered).

### 1.6 Android / Termux (aarch64)

`benchmarks/node.sh` is explicitly designed to run on desktop Linux **and**
Android/Termux (aarch64). The pipeline is identical (`tetra_c` → `rustc` →
native). Notes:

- Requires `bash`, a Rust toolchain, and `awk` (`gawk` on Termux). The script
  uses safe fallbacks for terminal sizing (`tput cols` / `tput lines` →
  `COLUMNS`/`LINES` → 80×24) and restores cursor/echo via a `trap` on
  `EXIT/INT/TERM/HUP`.
- If `rustc` is unavailable, it falls back to a minimal `cargo` crate; if `awk`
  is unavailable it prints the raw first frame and exits cleanly.
- Termux hint surfaced by the script: `pkg install rust` (provides `rustc`)
  and `pkg install gawk` (for the renderer).

---

## 2. Language Syntax, Types & Core Primitives

This section describes **only** what the real compiler accepts today. It is
derived from `src/compiler/lexer/token.rs`, `src/compiler/parser/parser.rs`,
and `src/compiler/codegen/generator.rs`, plus the working programs in
`benchmarks/tetra/*.tetra` and `examples/hello.tetra`.

### 2.1 Program shape & entry point

- A `.tetra` file is a list of **top-level items**. The parser accepts:
  `module`, `import`, `fn`, `struct` (incl. `struct@Phase(n)`), and
  `transition`. (`enum`, `impl`, `const`, `use` exist in the AST but the
  top-level parser dispatches on the five above only.)
- **Entry point:** define a function named **`main_fn`**. Codegen appends

  ```rust
  // Tetra entry point
  fn main() { main_fn(); }
  ```

  only when `main_fn` exists (see `write_footer` in `generator.rs`). Your
  program silently has no `main` if you forget it.
- `main_fn` may return `()`, `u64`, or even `String` — `fn main() { main_fn(); }`
  ignores the value. It does **not** set the process exit code.

### 2.2 Comments

- Line comments: `// ...` and block comments `/* ... */` are both lexed
  (see `read_comment`). All benchmark files use `//`.

### 2.3 Variables, mutability, and assignment

```tetra
let x = 5;              // immutable binding, type inferred
let mut acc: u64 = 0;   // mutable binding, explicit type annotation
acc = acc + 1;          // plain assignment statement
```

- Grammar: `let [mut] NAME [: Type] = EXPR ;` (from `parse_let_stmt`).
- **Compound assignment is NOT parsed.** `x += 1;` (and `-=`, `*=`, `/=`, `%=`)
  fails with `Unexpected token 'PlusEqual' ... Expected one of: Semi` — always
  write `x = x + 1;`. (The lexer emits `PlusEqual` etc., but the statement
  parser never consumes them.)
- Assignment is an expression form (`Binary(BinOp::Assign, ...)`); codegen emits
  it parenthesized, e.g. `(acc = (acc + 1));`.

### 2.4 Primitive types (as mapped to Rust by codegen)

`generate_type_expr` maps these named types:

| Tetra type | Rust type | Notes |
|---|---|---|
| `u8 u16 u32 u64` | same | primary integer type in practice is **`u64`** |
| `i8 i16 i32 i64` | same | rarely used in verified programs |
| `f32 f64` | same | primary float type is **`f64`** |
| `bool` | `bool` | literals `true` / `false` |
| `char` | `char` | `'a'`, escapes `\n \r \t \\ \' \"` |
| `str` | `&str` | string literals are on the `"..."` form |
| `String` | `String` | codegen emits `"lit".to_string()` for `-> String` returns |
| `()` | `()` | unit |

**Type coercion.** The checker (`types_compatible`) treats any two *numeric*
types as compatible (`i*`, `u*`, `f*`). Unannotated numeric literals infer as
`u64` (integers) / `f64` (floats). Mixing `u64` and `f64` in arithmetic is
**allowed by the typechecker but will fail in `rustc`** unless you convert
explicitly (see §2.7).

### 2.5 Functions

```tetra
fn add(a: u64, b: u64) -> u64 {
    return a + b;
}

fn main_fn() {           // no return type -> unit
    let mut i: u64 = 0;
    while (i < 3) {
        emit_u64(i);
        i = i + 1;
    }
}
```

- Grammar: `fn NAME(params) [-> Type] { stmts }`. Parameters are `name: Type`
  and may be declared `mut` (`fn bump(mut x: u64) -> u64 { ... }` parses and
  compiles). `pub` is parsed but is effectively ignored at top level.
- **Every control-flow body is a statement block**; always use `return expr;`
  for typed returns. Codegen generates `return (expr);`. (Trailing-expression
  returns appear in aspirational docs but are **not** reliable — always write an
  explicit `return`.)
- **Inlining:** `is_inline_candidate` forces `#[inline(always)]` on small leaf
  functions (≤12 statements, no loops, no nested calls, no 4D constructs).
  Helpers like `byte_at`, `mat_a`, `mat_b` in the benchmarks get this
  automatically — you do not write it yourself.

#### 2.5.1 Built-in functions (handled directly by parser+typechecker+codegen)

These are **the only builtins**. They are intercepted in
`generate_call_expr` / `check_call_expr` and emitted as self-contained Rust
helpers in the generated file (no external crate needed). Signatures below are
the *effective* ones (numeric args are cast with `as f64`/`as u64` by codegen).

| Builtin (exact name) | Effective signature | Returns | Emitted helper |
|---|---|---|---|
| **Output** |
| `emit_u64(v)` | `(u64) -> ()` | `()` | `mv_emit_u64` — one decimal int + `\n` on stdout |
| **Phase runtime (self-contained)** |
| `phase_get()` | `() -> u64` | current phase id | `mv_phase_get` |
| `phase_transition(to)` | `(u64) -> u64` | **previous** phase id | `mv_phase_transition` |
| `phase_write(slot, val)` | `(u64, u64) -> u64` | phase written under | `mv_phase_write` — thread-local `(phase, slot) -> u64`, only visible to that phase |
| `phase_read(slot)` | `(u64) -> u64` | value, or `0` on phase mismatch | `mv_phase_read` |
| **Fold / unfold (scalar)** |
| `fold_scalar(value, key)` | `(f64, u64) -> u64` | opaque folded bits | `mv_fold_scalar` — XOR of f64 bits with `mix64(key ^ mix64(phase))` |
| `unfold_scalar(folded, key)` | `(u64, u64) -> f64` | restored f64 (same key+phase) | `mv_unfold_scalar` |
| `folded_observe(folded)` | `(u64) -> f64` | de-correlated 3D view in `[1,2)` | `mv_folded_observe` |
| **Geometric algebra (MultiVector = Cl(4,0), 16 f64 blades)** |
| `multivector(e1,e2,e3,e4,scalar)` | 5 × `f64` -> `MultiVector` | observable scalar+vector part | `MultiVector::new` (missing args padded with `0.0`, extras ignored) |
| `geo_product(a, b)` | `(MultiVector, MultiVector) -> MultiVector` | geometric product | `MultiVector::geo_product` (Euclidean Cl(4,0): `e_i^2 = +1`, `e_i e_j = -e_j e_i`) |
| `mv_reverse(a)` | `MultiVector -> MultiVector` | grade reverse | `MultiVector::reverse` |
| `mv_project_scalar(a)` *(aliases `mv_projection_scalar`, `mv_scalar`, `mv_g0`, `mv_grade0`)* | `MultiVector -> f64` | grade-0 (observable scalar) | `MultiVector::grade_project_scalar` |
| `mv_mix_key(mv, key)` | `(MultiVector, f64) -> MultiVector` | key mixed into pseudoscalar | `MultiVector::mix_fold_key` (adds key to blade `e[15]`, the e1234 pseudoscalar — phase-local) |
| `fold_mv(mv, key)` / `unfold_mv(fmv, key)` | `(MultiVector, f64) -> MultiVector` | folded / restored multivector | `mv_fold_mv` / `mv_unfold_mv` (XOR is self-inverse) |

Notes on semantics:

- The `MultiVector` layout is `e: [f64; 16]` indexed by a 4-bit basis mask:
  `e[0]` scalar; `e[1..4]` the vector `e1,e2,e3,e4`; `e[3] = e12`,
  `e[7] = e123`, `e[15] = e1234` (pseudoscalar), etc. The **lower-grade part
  (scalar + vector)** is the *3D-observable projection*; higher grades are
  *phase-local*.
- The phase runtime is **thread-local** (`Cell<u64>` + `RefCell<Vec<...>>`) and
  self-contained in the generated file — it is *not* the `src/runtime/tetra_rt*`
  crate. There is no `use tetra_rt::*` unless you use the unsupported keyword
  path (see §4).
- `fold_scalar` / `unfold_scalar` round-trip **only** when the key **and** the
  current phase match; otherwise you get garbage back. That is by design (the
  folded value's bits are decorrelated from the payload).

### 2.6 Control flow

```tetra
if (cond) { ... }
else if (cond) { ... }     // chained, multiple allowed
else { ... }               // optional, must come last

while (cond) { ... }       // parentheses required around the condition
loop { ... }               // infinite loop; combine with break

break;                     // inside while/loop
continue;                  // inside while/loop
return expr;               // typed functions
return;                    // unit functions
```

- Verified: nested `while`, `loop { ... break; }`, `if/else if/else`, and
  `break`/`continue` all compile and run (see §5 smoke tests).
- The condition **must be parenthesized**: `while (i < 64) { ... }`.
- `for (name in expr) { ... }` parses (see `parse_for_stmt`), **but** the lexer
  has **no `in` keyword** — the parser comments say `in`-parsing is a TODO and
  it just reads the next expression. **Do not rely on `for`.** Use `while` or
  `loop` (every verified benchmark uses `while`).

### 2.7 Numeric conversion pattern (no cast operator)

Tetra has **no `as` cast operator**. The benchmarks convert between `u64` and
`f64` with deterministic power-of-two rebuild helpers. Copy these verbatim:

```tetra
// u64 (< 2^53) -> f64, no cast: power-of-two rebuild.
fn u64_to_f64(x: u64) -> f64 {
    let mut m = x;
    let mut out = 0.0;
    let mut bit = 9007199254740992.0;   // 2^53
    let mut ib: u64 = 9007199254740992;
    while (ib >= 1) {
        if (m >= ib) { out = out + bit; m = m - ib; }
        bit = bit / 2.0;
        ib = ib / 2;
    }
    return out;
}

// f64 (non-negative, truncated) -> u64.
fn f2u(x: f64) -> u64 {
    let mut m = x;
    let mut out: u64 = 0;
    let mut bit = 1.0;
    let mut ib: u64 = 1;
    while (ib <= 9007199254740992) {
        if (m >= bit) { out = out + ib; m = m - bit; }
        bit = bit * 2.0;
        ib = ib * 2;
    }
    return out;
}
```

There is also no `|x|` abs; use `iabs`:

```tetra
fn iabs(v: f64) -> f64 {
    if (v < 0.0) { return 0.0 - v; }
    return v;
}
```

Negative floats are written `0.0 - v` (the unary `-` parses on literals but the
idiom in verified code is explicit subtraction from `0.0`).

### 2.8 4D math, geometric algebra, phase, and relay patterns (verified)

These are taken directly from working programs in `benchmarks/tetra/`.

**Taylor-series trig (no builtins).** Both `bench_4d_math.tetra` and
`tesseract_node.tetra` define their own `sin`/`cos`:

```tetra
fn sin_taylor(x: f64) -> f64 {
    let x2 = x * x;
    let x3 = x2 * x;
    let x5 = x3 * x2;
    return x - (x3 / 6.0) + (x5 / 120.0);
}
```

`tesseract_node.tetra` additionally wraps angles into `[-π, π]` via `wrap_pi`
before applying `tsin`/`tcos` for faster convergence.

**4D rotations + perspective projection.** `tesseract_node.tetra` rotates the 16
tesseract vertices `(±1,±1,±1,±1)` in five planes (`XW`, `ZW`, `YW`, `XY`, `XZ`),
then does a perspective w-divide (4D→3D) and z-divide (3D→2D):

```tetra
let nx1 = x * cxw - w * sxw; let nw1 = x * sxw + w * cxw; x = nx1; w = nw1;
let nz1 = z * czw - w * szw; let nw2 = z * szw + w * czw; z = nz1; w = nw2;
// ... yw, xy, xz planes ...
let wper = 2.5 / (2.5 - w);
let x3 = x * wper; let y3 = y * wper; let z3 = z * wper;
let zper = 3.0 / (3.0 - z3);
```

**Geometric-algebra rotor sandwich.** `tesseract_node.tetra` builds a Cl(4,0)
rotor and applies it as `R v R̃` with the builtins:

```tetra
let h = axw * 0.5;
let rscal = multivector(0.0, 0.0, 0.0, 0.0, tcos(h));   // scalar part
let rbive = multivector(tsin(h), 0.0, 0.0, 0.0, 0.0);   // e1 part
let rotor = geo_product(rscal, rbive);
let spun = geo_product(rotor, multivector(1.0, 1.0, 1.0, 1.0, 0.0));
let restored = geo_product(spun, mv_reverse(rotor));
let ga_term = f2u_mag(mv_project_scalar(restored) * 97.0); // observable scalar
```

**Phase machine + phase-local memory + folded relay beacon.** Same file:

```tetra
fn node_state_tick(tick: u64) -> u64 {
    let cur = phase_get();
    let state = phase_read(0);
    if (state == 0) {
        if ((tick % 2) == 0) { phase_transition(2); }
        phase_write(0, 1);
        return cur;
    }
    phase_transition(0);
    phase_write(0, 0);
    return 2;
}

fn node_stats_tick(tick: u64) -> u64 {
    let cycles = phase_read(1) + 1;
    phase_write(1, cycles);
    let key = (tick % 89) + 1;
    let folded = fold_scalar(cycles, key);
    let hops = 1 + (f2u(folded_observe(folded) * 13.0) % 6);
    phase_write(2, hops);
    // ... entropy + congestion, packed into a telemetry u64 ...
    return (cycles % 16) + (hops * 16) + ((entropy % 16) * 128) + (congestion * 2048);
}
```

**Relay pipeline (integer-domain).** `bench_relay.tetra` emulates
fold→process→fold→unfold over 256 payload "bytes" per message using modular
arithmetic (`% 256`) in the `u64` domain — this is the idiomatic fast path:

```tetra
let f1 = (v + 1 + i) % 256;        // fold by phase 1
let p = (f1 * 7 + 3) % 256;        // process
let f2 = (p + 2 + i) % 256;        // fold by phase 2
let u2 = (f2 + 255 - 2 + 256 - i) % 256;   // approximate inverse folds
let u1 = (u2 + 256 - 3) % 256;
let u0 = (u1 + 511 - i) % 256;
```

**Phase micro-benchmarks (fold/unfold/transition/mem).** `bench_phase.tetra`
chains the previous-phase id returned by `phase_transition` into the next
target and round-trips scalars/multivectors through fold+unfold. Keyed
correctness pattern: `unfold_scalar(fold_scalar(v, key), key) == v` only in the
same phase.

> **No arrays.** Tetra's benchmarks deliberately avoid arrays: matrix elements
> and CA cells are recomputed from loop indices via deterministic functions
> (e.g. `mat_a(i,k) = (i*31 + k*503 + 17) % 1024`), and bitmask bits are
> extracted as `(state / p) % 2` where `p = 2^k`. While `[expr, ...]` and
> `expr[i]` parse (AST + probe test below), there is almost no codegen support
> beyond simple literals — model buffers as functions of indices, exactly like
> the benchmarks, and stream words out via `emit_u64`.

---

## 3. I/O, Data Formatting & Host Integration

### 3.1 What Tetra has: `emit_u64` and exit-through-main only

**The only structured-output channel is `emit_u64(v: u64)`**, which prints one
decimal integer followed by `\n` on stdout. There are:

- **No string-formatting / printing builtins** (`println!`, `format!` are Rust,
  not Tetra). `-> String` returns (as in `examples/hello.tetra`) compile and
  link, but the value is discarded by `fn main() { main_fn(); }`.
- **No file, socket, or terminal APIs.** No ANSI escape emission from Tetra.
- **No exit-code plumbing.** `main_fn` returning `u64` does not influence the
  process exit status; the generated `main` ignores it.

### 3.2 Host-side rendering contract (the `node.sh` pattern)

Because Tetra cannot draw to the terminal, the repo separates concerns:

- **Tetra (in-language):** all 4D math — tesseract geometry, XW/ZW/YW+XY/XZ
  rotations, GA rotor sandwich, perspective projection, phase/state ticks.
  It streams **one `u64` per line** over stdout.
- **Host script (`benchmarks/node.sh`, POSIX bash + awk):** parses that integer
  stream and renders the terminal frame (ASCII/Braille grid + telemetry
  caption). It performs **no 4D math**.

**Wire protocol emitted by `benchmarks/tetra/tesseract_node.tetra`** (screen
coordinates in `[0, 199]`):

```text
144016 + phase*4 + (tick % 4)        # frame-start marker
# then 16 vertex pairs:
xp*200 + yp                          # packed screen coord
dx*32768 + color*4096 + z8*16 + plane  # edge/telemetry word
<telemetry u64>                      # cycles | hops | entropy | congestion
9000                                 # end-of-frame
```

The awk renderer keys on `v >= 144016` (frame start), reads 16 coordinate pairs,
one telemetry word, then `9000`, and draws the frame. Reuse this marker-based
framing for your own frame-emitting programs.

### 3.3 Exit behavior & pipelines

- Tetra binaries are ordinary native executables; pipe stdout normally:
  `./node_bin | awk ...` (this is literally how `node.sh` renders).
- `benchmark.sh` extracts metrics with the `---JSON-START---` / `---JSON-END---`
  markers that `fixup_tetra_gen.py` injects into the timing harness — **do not**
  print those markers yourself; your `.tetra` program should only `emit_u64`.

---

## 4. Strict Do / Don't Guardrails for External LLMs

### 4.1 DO

- **DO** define `fn main_fn() { ... }` (or `-> u64` / `-> String`). Without it
  no `main()` is generated.
- **DO** use only the builtins in §2.5.1; only `u64`/`f64`/`bool` arithmetic,
  `while`/`loop`, `if/else if/else`, `break`/`continue`/`return`, `let`/`let mut`.
- **DO** keep hot loops in the `u64` domain (`%`, `*`, `+`) and convert to `f64`
  once per result using the `u64_to_f64` / `f2u` helpers (§2.7) — this is the
  performance idiom used across all benchmarks.
- **DO** emit results as packed `u64` words via `emit_u64`, and let a host
  script render/decode them (§3).
- **DO** guard unsigned subtraction: `u64` underflow wraps in release Rust.
  Benchmarks use guarded forms like `(u2 + 256 - 3) % 256` and explicit
  `if (xp >= xp2) { dx = ... } else { ... }`.
- **DO** give a `struct` a trailing semicolon: `struct P { x: f64, y: f64, };`
  (required by `parse_struct_with_visibility`).
- **DO** chain `else if` with parentheses: `else if (cond) { ... }`, final
  `else { ... }` last.

### 4.2 DON'T (common LLM mistakes)

- **DON'T** use compound assignment: `x += 1;` → parse error
  (`Unexpected token 'PlusEqual'`). Write `x = x + 1;`.
- **DON'T** write `for (i in 0..n)`. There is no `in` keyword in the lexer and
  `for` is not reliably wired. Use `while (i < n) { ... i = i + 1; }`.
- **DON'T** write Rust-style `as` casts (`x as f64`). There is no cast
  operator — use the `u64_to_f64` / `f2u` helpers.
- **DON'T** call `println!` / `format!` / `sin` / `cos` / `sqrt` — these are
  not Tetra functions. There is no stdlib; define helpers in Tetra or use the
  §2.5.1 builtins. (`examples/documentation_example.tetra` calls `println!` and
  **fails to compile** — proof that this is aspirational, not real.)
- **DON'T** use struct literals (`Point { x: 3.0, y: 4.0 }`). The AST has
  `StructLiteral` but `parse_primary`/`parse_call` never reach it — verified
  parse error in §5. Avoid structs entirely for now; pass scalars.
- **DON'T** use the keyword AST path `fold(expr, Phase(n))`, `unfold(expr)`,
  `superpose { ... }`, `expr ->@Phase(n)`, `transition name @Phase(a) ->
  @Phase(b) ...`, `jump@Phase(n)`, `break@Phase(n)`, `continue@Phase(n)`,
  `fold_phase`/`unfold_phase` statements, or `struct@Phase(n)` / `T@Phase(n)`
  types, `Superposition<T>`, `Folded<T>`, `PhaseMap<K,V>` in real programs.
  These parse (they're in the AST) but codegen lowers them to
  `tetra_rt::...`, and **no `tetra_rt` crate is available** to the standalone
  generated file — `rustc` then fails with `use of unresolved module or
  unlinked crate 'tetra_rt'` (verified). Use the self-contained builtins
  `phase_transition` / `phase_get` / `phase_read` / `phase_write` /
  `fold_scalar` / `unfold_scalar` / `folded_observe` / `multivector` /
  `geo_product` / `mv_reverse` / `mv_project_scalar` / `mv_mix_key` /
  `fold_mv` / `unfold_mv` instead.
- **DON'T** import a stdlib: `import std::phase::{...};` parses but the
  generated `use std::...;` lines reference modules that don't exist in the
  generated crate. The parser only supports single-segment `import name;`
  (multi-segment paths fail parsing; `import std;` is dropped by codegen as it
  is not a valid Rust `use`). Avoid `import`/`use` entirely.
- **DON'T** assume `&&`/`||` short-circuit guarantees beyond verified simple
  conditions, and **DON'T** use bitwise ops (`&`, `|`, `^`, `<<`, `>>`, `~`) on
  integers — they are not implemented as binary ops (only `&&`/`||`/`!` logic).
- **DON'T** copy code from `docs/` or most of `examples/*.tetra` — see §6; they
  fail `tetra_c` today. Base new code on `examples/hello.tetra` and
  `benchmarks/tetra/*.tetra`.

### 4.3 Golden templates (copy-paste ready, verified end-to-end)

#### A) Standalone Tetra program (prints one integer)

```tetra
// hello_u64.tetra — verified against tetra_c + rustc.
fn main_fn() {
    let mut acc: u64 = 0;
    let mut i: u64 = 0;
    while (i < 3) {
        acc = acc + (i + 2);
        i = i + 1;
    }
    emit_u64(acc);      // prints: 9
}
```

Build & run: `./target/release/tetra_c hello_u64.tetra out.rs && rustc -O --edition 2021 -A unused out.rs -o out_bin && ./out_bin`

#### B) Math/compute kernel (deterministic, LLVM-proof)

```tetra
// bench_kernel.tetra — mirrors benchmarks/tetra/bench_compute.tetra style.
fn elem(i: u64, k: u64) -> u64 {           // leaf fn -> #[inline(always)]
    return (i * 31 + k * 503 + 17) % 1024;
}

fn kernel(seed: u64) -> u64 {
    let mut sum: u64 = 0;
    let mut i: u64 = 0;
    while (i < 64) {
        let mut k: u64 = 0;
        while (k < 64) {
            sum = sum + elem(i, k) * elem(k, i);
            k = k + 1;
        }
        i = i + 1;
    }
    return sum % 65521;
}

fn main_fn() -> u64 {
    emit_u64(kernel(0));
    return 0;
}
```

#### C) Frame-emitting node program (fold + phase + GA + telemetry)

```tetra
// frame_node.tetra — condensed, verified-shaped node.
fn f2u(x: f64) -> u64 {
    let mut m = x; let mut out: u64 = 0;
    let mut bit = 1.0; let mut ib: u64 = 1;
    while (ib <= 9007199254740992) {
        if (m >= bit) { out = out + ib; m = m - bit; }
        bit = bit * 2.0; ib = ib * 2;
    }
    return out;
}

fn emit_frame(tick: u64) {
    phase_transition(1);
    let cycles = phase_read(1) + 1;
    phase_write(1, cycles);
    let folded = fold_scalar(1.5, (tick % 89) + 1);
    let hops = 1 + (f2u(folded_observe(folded) * 13.0) % 6);
    let r = multivector(1.0, 0.0, 0.0, 1.0, 0.0);
    let spun = geo_product(r, mv_reverse(r));
    let g = f2u(mv_project_scalar(spun) * 97.0);
    emit_u64(144016 + (cycles % 4));           // frame-style marker
    emit_u64((cycles % 16) + hops * 16 + (g % 16) * 128); // telemetry word
    emit_u64(9000);                            // end-of-frame
}

fn main_fn() -> u64 {
    let mut tick: u64 = 0;
    while (tick < 3) { emit_frame(tick); tick = tick + 1; }
    phase_transition(0);
    return 0;
}
```

If a template fails locally, the mistake is in your edit — re-check against
§4.2 before changing the template.

---

## 5. Verification Checklist

Run these **in order** after creating or editing any `.tetra` file. Do not claim
success until every step passes.

```bash
# 0) Preconditions (once per host): build the compiler.
cargo build --release --bin tetra_c

# 1) Parse + typecheck (fast). Expect: "Compiled <in> -> <out>", exit 0.
./target/release/tetra_c path/to/prog.tetra /tmp/prog_gen.rs

#    Failure triage:
#    - "error: parse failed"  -> a syntax error from §4.2 (bad token, missing
#      semicolon, +=, struct literal, etc.)
#    - "error: type check failed" -> e.g. "Undefined variable: `name`" (typo or
#      missing fn), or return-type mismatch (missing `return expr;`).

# 2) Inspects the emitted Rust (optional but recommended).
head -40 /tmp/prog_gen.rs
#    - Confirm your fns are present and that ONLY self-contained helpers are
#      'use'd (a stray `use tetra_rt::*;` means you used the §4.2 keyword path).

# 3) Build the generated Rust into a native binary (THE critical gate).
rustc -O --edition 2021 -A unused /tmp/prog_gen.rs -o /tmp/prog_bin

# 4) Smoke-run the binary and check expected stdout.
/tmp/prog_bin
#    (For emit_u64 programs: expect your packed integers, one per line.)

# 5) Full node smoke test (end-to-end, mirrors CI-style gate).
bash -n benchmarks/node.sh && ./benchmarks/node.sh --once --no-color | head
#    Expect: a single rendered frame (ASCII/Braille grid) + a caption line
#    "tesseract phase=... 16v/32e", exit code 0.

# 6) Optional: full suite (builds C + Rust + Tetra lanes and compares).
./benchmarks/benchmark.sh --quick --no-color
```

A change-set is "done" when: step 1 emits no parse/type error, step 3 compiles
with no `rustc` error, step 4 produces the expected output, and steps 5–6 still
pass.

---

## 6. Appendix: Verified-Capable vs. Aspirational Files

**Verified to compile end-to-end with `tetra_c` + `rustc` (trust these as the
source of truth for valid syntax):**

- `examples/hello.tetra`
- `benchmarks/tetra/bench_4d_math.tetra`
- `benchmarks/tetra/bench_compute.tetra`
- `benchmarks/tetra/bench_phase.tetra`
- `benchmarks/tetra/bench_relay.tetra`
- `benchmarks/tetra/bench_serialization.tetra`
- `benchmarks/tetra/tesseract_node.tetra`

**Aspirational / future syntax (DO NOT copy — they fail `tetra_c` today):**

- `examples/documentation_example.tetra`, `examples/advanced_folding_demo.tetra`,
  `examples/complete_4d_demo.tetra`, `examples/constrained_generics.tetra`,
  `examples/folding_demo.tetra`, `examples/geometric_algebra_demo.tetra`,
  `examples/networking_demo.tetra`, `examples/phase_memory_demo.tetra`,
  `examples/phase_operations_demo.tetra`, `examples/phase_relay.tetra`,
  `examples/phase_transition_demo.tetra`, `examples/simple_communication.tetra`,
  `examples/superposition_demo.tetra`, `examples/utilities_demo.tetra`
- `test_constrained_generics.tetra`, `test_generic_constraints.tetra`
- Most of `docs/*.md` (describe planned rather than implemented language)

**TODO (verify in source):**

- The `src/runtime/` crate (`tetra_rt`, folding, superposition, network) is
  implemented in Rust but is **not linked** to codegen output; choreography for
  consuming the keyword AST path (`fold(...)`, `superpose {...}`, `->@Phase`)
  end-to-end is future work. If you add such a crate to the build, re-verify §4.2.
- `struct` declarations parse (with trailing `;`) but struct *literals* and
  method calls are not wired; until codegen emits struct construction, treat
  structs as declaration-only. TODO: confirm once `parse_primary` grows a
  struct-literal branch.
- `enum`, `impl`, `const`, and `use` exist in the AST/codegen but are not
  reachable from the top-level parser. Do not use until parser dispatch is
  extended (TODO: verify against `parse_item`).
