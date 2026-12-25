# Tetra Language Specification (Draft)

Status: implementation-aligned draft for the current compiler (updated after the
endgame implementation increments). This document records the semantics enforced today and
explicitly resolves ambiguities that were previously undocumented. Future
features are marked **Not yet implemented** rather than specified as if they
exist.

## 1. Lexical Structure

- Comments: `// line` and `/* block */`.
- Identifiers: letters/digits/`_`, starting with a letter or `_`.
- Integer literals: decimal; lexer also recognizes `0x`, `0o`, `0b` prefixes
  in the intended grammar (see known limitations for parser coverage).
- Float literals: decimal with fraction.
- String literals: double quoted with escapes (`\\`, `\"`, `\n`, `\r`, `\t`).
- Char literals: single quoted with escapes.
- Keywords: `fn`, `struct`, `enum`, `impl`, `let`, `mut`, `const`, `if`,
  `else`, `match`, `loop`, `while`, `for`, `break`, `continue`, `return`,
  `true`, `false`, `pub`, `use`, `import`, `module`, `transition`,
  `superpose`, `requires`, `jump`, `fold`, `unfold`.
- Phase tokens: `@Phase(n)`, `@Phase(a..b)`, `struct@Phase(n)`.

## 2. Program Structure

Top-level items:

- `fn name(params) -> Type { ... }` (entry point is `fn main_fn()`).
- `struct Name { field: Type, ... };` and `struct@Phase(n) Name { ... };`.
- `enum Name { Variant, Variant(Type, ...), Variant { field: Type } }`.
- `impl Type { fn ...; const ...; }` (and `impl Trait for Type`).
- `const NAME: Type = expr;`.
- `transition name@Phase(a)->@Phase(b)(params) -> Type { ... }`.
- `module name;` / `import path::to::item;` / `use path::{...};`.
- Visibility: `pub`.

## 3. Types

Currently implemented in the compiler/typechecker:

- `()` unit, `bool`, `char`, `String`/`str`.
- Signed integers `i8`, `i16`, `i32`, `i64`, `isize`.
- Unsigned integers `u8`, `u16`, `u32`, `u64`, `usize`.
- Floats `f32`, `f64`.
- Tuples, arrays `[T; N]`, slices `[T]`, references `&T`/`&mut T`,
  function types `fn(T) -> R`.
- Named/generic/struct/enum types.
- Phase-specific type `T@Phase(n)` / `T@Phase(a..b)`.
- `Folded<T>`, `Superposition<T...>`, `PhaseMap<K, V>`, `MultiVector`.

Rust backend notes: many 4D/runtime types are represented by generated Rust
code and the inlined phase runtime; the LLVM backend supports a growing native
subset (see `docs/compiler_implementation.md` for the exact coverage and known
gaps).

## 4. Statements and Expressions

Statements:

- `let [mut] name [: Type] = expr;`
- expression statements; assignment `lhs = rhs` / compound assignment forms
  accepted by parser/codegen.
- `return [expr];`, `break;`, `continue;`.
- `if (cond) { ... } else if (cond) { ... } else { ... }`
- `while (cond) { ... }`, `loop { ... }`, `for (x in iter) { ... }`.
- Phase statements: `fold(expr, Phase(...));`,
  `unfold(expr);`, `jump@Phase(n);`, `jump@Phase(n) if (cond);`,
  `continue@Phase(n);`, `assert_phase(cond, Phase(n));`.

Expressions:

- literals, identifiers, unary `!`/`-`, binary arithmetic/comparison/logical.
- calls, method calls, field/tuple-field access, indexing, tuples, arrays,
  struct literals, closures, `match`.
- `if (cond) expr else expr` (expression form has no braces around branches).
- Phase expressions: `current_phase()`, `expr ->@Phase(n)`,
  `superpose { ... }`, `superpose { Phase(n): expr, ... }`,
  `fold(value, Phase(...))`, `unfold(folded)`.

Evaluation order is left-to-right for operands/arguments. Integer arithmetic is
the underlying backend's fixed-width arithmetic; overflow behavior is defined by
the backend (Rust release wrapping behavior for benchmark builds; LLVM two's
complement wrapping). This remains a target for explicit spec lock-down.

## 4.1 Enums, Generics, Closures, and Methods

### Enums

- Declared with `enum Name { ... }`; variants may be unit (`Red`), tuple
  (`Some(u64)`), or struct-like (`Rect { w: u64, h: u64 }`).
- Constructed with paths: `Color::Red`, `Maybe::Some(42)`, or named fields:
  `Shape::Rect { w: 6, h: 7 }`.
- Matched with `Enum::Variant` patterns, including tuple payload bindings:
  `match (m) { Maybe::Some(x) => x, Maybe::None => 0 }`, and named struct-variant
  fields: `Shape::Rect { w, h }` or `Shape::Rect { w: ww, h: hh }`.
- Rust backend supports all variant forms. LLVM backend supports unit, tuple,
  and struct variants whose payloads are scalar/bool/pointer types, including
  nested patterns over them. Reference interpreter supports enum construction
  and matching.
- Generic enum declarations parse, but generic enum instantiation and
  monomorphization are not yet implemented (generic functions are supported).

### Patterns

- Patterns appear in `match` arms and may be arbitrarily nested across structs,
  enums, tuples, arrays, and literals.
- Struct patterns use named fields: `Point { x: a, y: b }`, shorthand
  `Point { x, y }`, and wildcard fields `x: _`.
- Enum struct-variant patterns use named fields:
  `Shape::Rect { w, h }` or `Shape::Rect { w: ww, h: hh }`.
- All declared fields must be present in a struct or enum struct-variant
  pattern/literal. Duplicate, unknown, or missing fields are compile-time errors.
  Rest patterns (`..`) are not yet supported.
- Source field order does not matter for patterns or struct-variant literals.
  Construction expressions are evaluated left-to-right in source order.
- Match arms are evaluated first-match-wins. Exhaustiveness and unreachable-arm
  diagnostics are not yet enforced.

### Generics

- Functions may declare generic parameters (`fn identity<T>(x: T) -> T`) and
  constraints (`fn add<T: Add>(a: T, b: T) -> T`).
- Rust backend emits Rust generics, mapping common constraints (`Add`, `Sub`,
  `Mul`, `Div`, `Rem`, `PartialEq`, `Eq`, `Ord`, `Display`, `Debug`, `Clone`,
  `Copy`, `Send`, `Sync`) to their Rust trait paths.
- LLVM backend performs call-site monomorphization from argument types for
  supported generic functions.
- Interpreter is type-erased and executes generic functions directly.
- Generic arithmetic in Rust requires an appropriate constraint (e.g. `T: Add`).

### Closures

- Syntax: `|params| expr`, with optional parameter type annotations
  (`|x: u64| x + 1`). Capturing closures are supported by the Rust backend and
  reference interpreter.
- LLVM backend supports non-capturing closures with explicit parameter type
  annotations; untyped/capturing closures return an explicit LLVM diagnostic.

### Methods

- Methods are declared in `impl Type { fn name(self: Type, args...) -> R { ... } }`
  and called as `value.name(args...)`.
- `self` parameters are lowered to `&self`/`&mut self` receivers in Rust codegen.
- Rust backend, LLVM backend, and reference interpreter support struct methods.

## 5. Phase System

### 5.1 Phase identifiers

Phases are integers in `0..=1023`.

- `Phase(n)` denotes the singleton `{n}`.
- `Phase(a..b)` denotes the **half-open** range `[a, b)`, i.e. phases
  `a, a+1, ..., b-1`. Therefore `Phase(0..3)` covers `{0, 1, 2}`.
- A range must satisfy `a < b` and both bounds within `0..=1023`; invalid
  annotations are semantic errors (`E_PHASE`).

### 5.2 Current phase and transitions

- Execution begins in phase `0`.
- `current_phase()` / `phase_get()` returns the current phase id.
- `phase_transition(to)` sets the current phase to `to` and returns the
  previous phase id.
- `jump@Phase(n);` performs a transition to `n` (discarding the previous id).
- `jump@Phase(n) if (cond);` transitions only when `cond` is true.
- `continue@Phase(n);` asserts the current phase equals `n` and is only valid
  inside a loop (semantic error otherwise).
- `assert_phase(cond, Phase(n));` asserts `cond` and then asserts the current
  phase equals `n`.
- Transition expressions `expr ->@Phase(n)` evaluate `expr` in phase `n` and
  restore the prior phase afterward.
- **Resolved ambiguity:** arbitrary transitions between valid phase ids are
  permitted. The language does not enforce a transition graph in this version;
  transition declarations carry metadata and are callable units.

### 5.3 Phase-local memory

- `phase_write(slot, value)` stores `value` in the current phase's local store
  for `slot` and returns the current phase.
- `phase_read(slot)` returns the value stored for `(current phase, slot)`, or
  `0` when absent. A different phase cannot observe another phase's slots.
- `phase_get()`, `phase_has(slot)`, `phase_clear(slot)`, `phase_reset()` are
  supported by the Rust backend runtime.
- LLVM backend implementation uses a dense table of 256 slots per phase for the
  experimental subset; slots outside that range are masked. This is an
  implementation limit, not a language guarantee.

### 5.4 Folding and unfolding

Scalar fold/unfold builtins (phase-bound representation, not encryption):

- `fold_scalar(value: f64, key: u64) -> u64` XOR-mixes the IEEE-754 bits of
  `value` with `mix64(key ^ mix64(current_phase))`, where `mix64` is the
  SplitMix64-style integer bijection used by the runtime.
- `unfold_scalar(folded: u64, key: u64) -> f64` applies the same transform.
  With the same key and phase it restores exact bits. In the wrong phase it
  returns deterministic garbage (it does not panic and does not leak payload).
- `folded_observe(folded) -> f64` returns a de-correlated observable view, not
  the payload.

Generic fold/unfold expressions:

- `fold(value, Phase(n))` wraps `value` with a bound phase `n` without
  modifying the value.
- `unfold(folded)` returns the wrapped value only when the current phase equals
  the bound phase; otherwise it aborts/panics (`mv_unfold_value` assertion in
  Rust, `abort` in LLVM).
- **Resolved ambiguity:** wrong-phase behavior intentionally differs between
  scalar `unfold_scalar` (garbage value) and generic `unfold` (abort), matching
  the existing runtime and PhaseBridge semantics.

### 5.5 Superposition

- `superpose { e1, e2, ... }` evaluates branches left-to-right and collapses
  them with `+`.
- `superpose { Phase(p1): e1, Phase(p2): e2, ... }` saves the current phase,
  transitions to each `pi`, evaluates its branch, restores the saved phase, and
  collapses branch results with `+`.
- **Resolved ambiguity:** duplicate phase labels are allowed; they are evaluated
  in source order and summed. Ranges used as labels use the range start phase
  in the current runtime lowering.
- Superposition is deterministic sequential collapse in the current
  implementation; parallel hardware execution is **Not yet implemented**.

### 5.6 Fold/unfold statements

- `fold(expr, Phase(...));` evaluates `expr` and binds it to the target phase
  (result discarded unless used as an expression).
- `unfold(expr);` unfolds a generic folded value (asserting phase match).

## 6. Builtins (current CLI/runtime surface)

| Builtin | Semantics |
|---|---|
| `emit_u64(x)` | Print unsigned integer + newline to stdout |
| `emit_str(s)` | Print string to stdout |
| `emit_line(s)` | Print string + newline to stdout |
| `emit_stderr(s)` | Print string to stderr |
| `exit(code)` | Terminate with integer exit code |
| `args_count()` | Number of user program arguments |
| `args_get(i)` | `i`-th user argument as `String` |
| `u64_to_f64(x)` | Convert unsigned integer to `f64` |
| `sqrt(x)`, `abs_f64(x)`, `sin(x)`, `cos(x)` | Floating-point math |
| `min_u64(a,b)`, `max_u64(a,b)` | Unsigned integer min/max |
| `str_len(s)`, `str_eq(a,b)`, `str_concat(a,b)` | Basic string operations |
| `read_file(path)`, `write_file(path, content)`, `file_exists(path)` | Basic file I/O |
| `panic(msg)`, `assert(cond)` | Explicit panic/assertion (abort/error) |
| `phase_get()` / `current_phase()` | Current phase id |
| `phase_transition(to)` | Transition; returns previous phase |
| `phase_write(slot, value)` | Phase-local store; returns current phase |
| `phase_read(slot)` | Phase-local load or `0` if absent |
| `fold_scalar(v, key)` / `unfold_scalar(f, key)` | Scalar phase-bound fold/unfold |
| `folded_observe(f)` | Non-payload observable view of folded scalar |
| `multivector(...)`, `geo_product`, `mv_reverse`, `mv_mix_key`, `mv_project_scalar` | Rust-backend MultiVector subset |
| `fold_mv`, `unfold_mv` | Rust-backend MultiVector fold/unfold |
| `http_*` | Experimental loopback-only PhaseServer framing builtins |

## 7. Error Model and Diagnostics

- Lexer/parser/type/semantic errors stop compilation with exit code `1` and
  diagnostics containing filename, line, column, source snippet, and caret.
- Program exit codes are preserved by `Tetra`/`Tetra run`.
- Runtime phase assertion failures abort/panic; generic unfold phase mismatch
  aborts/panics.
- Undefined variables/functions/types, argument count/type mismatches, invalid
  phase annotations, illegal `continue@Phase` outside loops, and invalid
  fold/unfold usage are compile-time errors.

## 8. Known Limitations / Not Yet Implemented

- Local file module loading is supported (`import foo;` / `use foo::{...}` with
  `foo.tetra` or `foo/mod.tetra`, and path dependencies via `Tetra.toml`);
  qualified `foo::bar` references are flattened to imported item names. Remote
  registry resolution and full visibility enforcement remain incomplete.
- The complete memory/ownership model and undefined-behavior rules are not yet
  finalized; values follow backend semantics (Rust-owned values in Rust backend;
  stack/global values in LLVM subset).
- LLVM backend does not yet cover untyped/capturing closures, generic enum
  instantiation/monomorphization, `MultiVector`, HTTP builtins, full string
  formatting stdlib, slices, or parallel superpose.
- Pattern matching supports struct, enum struct-variant, tuple, array, literal,
  wildcard, identifier, and nested patterns. Match exhaustiveness checking and
  `..` rest patterns are not yet implemented.
- Parallel superpose/SIMD execution, custom native backend, remote package
  registry, debugger integration, and self-hosting are planned but not
  implemented.
- Structured error handling (`Result`/`Option`/`?`), heap collections, and
  directory/process APIs are not yet language features.
- Conformance tests cover core functions/control flow/phase ops/fold/unfold/
  superpose/enums/generics/closures/methods/arrays/tuples/structs/match/file I/O
  plus CLI validation and backend parity.

## 9. Conformance Tests

- `tests/tetra/` — positive executable programs with `// @expect-stdout:` and
  `// @expect-exit:` directives, run by `Tetra test`.
- `tests/compile_fail/` — negative programs with `.expect` diagnostic
  sidecars, run by `tests/negative_validation.sh`.
- `tests/cli_validation.sh` — end-to-end CLI, diagnostics, args/exit codes,
  filename spaces, LLVM parity.
- Rust unit tests in `src/compiler/semantic.rs`, `src/compiler/ir/`,
  `src/compiler/llvm/`, and `src/cli.rs`.
