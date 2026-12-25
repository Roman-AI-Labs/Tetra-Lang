# Tetra Compiler Implementation Status

This document describes the implementation that exists in the repository today,
as distinct from the aspirational design in `docs/architecture.md`.

## Pipeline

```text
.tetra source
  -> Lexer (src/compiler/lexer)
  -> Parser -> AST (src/compiler/parser)
  -> Phase-aware semantic pass (src/compiler/semantic.rs)
  -> Type checker (src/compiler/typechecker)
  -> Code generation
       |- Rust backend (src/compiler/codegen/generator.rs)   [default]
       `- Tetra IR (src/compiler/ir) -> optional LLVM IR (src/compiler/llvm)
```

### Lexer and parser

The lexer recognizes standard Rust-family tokens plus Tetra phase tokens
(`@Phase(n)`, `@Phase(a..b)`, `struct@Phase(n)`). The parser produces the AST in
`src/compiler/parser/ast.rs` (functions, structs, enums, transitions, control
flow, and the 4D constructs `superpose`, `fold`, `unfold`, transition
expressions, jump/continue/assert phase statements).

### Phase-aware semantic validation

`src/compiler/semantic.rs` walks the AST with source spans and validates:

- phase ids/ranges in annotations, types, fold, jump, continue, assert, labeled
  `superpose`, and transition expressions/declarations (`0..=1023`, range start
  < end);
- `continue@Phase(...)` only inside a loop;
- phase ranges are half-open `[start, end)` (resolved ambiguity; `Phase(0..3)`
  covers phases 0, 1, 2).

The existing `TypeChecker` continues to check types, undefined names, function
calls, fold/unfold type compatibility, and its existing phase checks. It now
records the enclosing statement span for diagnostics.

Ambiguities intentionally not turned into hard errors:

- arbitrary phase transitions are allowed between valid phase ids (the language
  does not define a transition graph);
- duplicate phase labels in labeled `superpose` are allowed and evaluated in
  source order (documented in `docs/SPEC.md`);
- wrong-phase `unfold_scalar` returns deterministic garbage (no payload leak),
  while wrong-phase generic `unfold` aborts/panics as before.

### Rust backend

`src/compiler/codegen/generator.rs` translates the AST to standalone Rust and
inlines the self-contained phase runtime (`mv_phase_*`, `mv_fold_scalar`,
`mv_unfold_scalar`, `MultiVector`, HTTP framing helpers) when used. The CLI
compiles generated Rust with `rustc -O --edition 2021`. Existing benchmark
kernels and `examples/phasebridge_4d.tetra` / `examples/phaseserver_4d.tetra`
remain supported.

### Tetra IR

`src/compiler/ir/mod.rs` defines backend-neutral structures for:

- functions, parameters, return types, `requires` clauses, transitions;
- variables (`let`/assignment), expressions, control flow (`if`, `while`,
  `loop`, `for`, `break`, `continue`, `return`);
- types including primitives, references, arrays, tuples, phase-specific types,
  `Folded<T>`, `Superposition<...>`, `PhaseMap<K,V>`, and `MultiVector`;
- phase declarations/transitions, `fold`/`unfold`, labeled/unlabeled `superpose`,
  phase-local memory reads/writes, and `assert_phase`.

`lower_program(&Program)` lowers the AST to IR. `print_program` renders a
readable textual form used by `Tetra ir`. `src/compiler/ir/optimize.rs` provides
conservative, behaviour-preserving passes:

- integer/boolean constant folding;
- unreachable statement removal after `return`/`break`/`continue`;
- removal of immediately repeated `jump@Phase(n)` to the same phase.

The Rust backend currently consumes the AST directly; the IR is used by the
LLVM backend and is available for future migration of Rust codegen.

### IR verifier and reference interpreter

`src/compiler/ir/interp.rs` provides:
- `verify_program`: structural IR verification (duplicate functions, unknown
  variables/functions, loop-only break/continue, phase validity, type shape);
- `run_program`: deterministic reference interpreter for the core language,
  phase state/memory, scalar and generic fold/unfold, superpose, arrays/tuples/
  structs/enums/pattern matching (including nested struct and enum
  struct-variant patterns), builtins, and program arguments.

`Tetra run --backend interp <file.tetra>` executes through this interpreter.
It is used for differential testing (Rust/LLVM/interpreter parity), including
`examples/phasebridge_4d.tetra`.

### Cross-file module loader

`src/compiler/modules.rs` expands local `import`/`use` declarations into a
flattened program: it resolves `foo.tetra` / `foo/mod.tetra` relative to the
source file, searches ancestor `Tetra.toml` path dependencies, detects import
cycles, parses imported files, and rewrites qualified `foo::bar` references to
the unqualified imported item name so Rust, LLVM, and interpreter backends all
see the same program. External `std::...` imports are ignored by the local
loader.

### Package management, LSP, formatter

- `Tetra add/remove/update` manage local path dependencies in `Tetra.toml` and
  write `Tetra.lock` with resolved versions, sources, and SHA-256 checksums.
  `Tetra build` refreshes the lockfile in a project.
- `Tetra lsp` implements JSON-RPC over stdio: initialize/shutdown, document sync
  with diagnostics, hover, go-to-definition, document symbols, completion, and
  formatting. `editors/vscode/` contains a VS Code extension manifest and
  syntax highlighting grammar.
- `Tetra fmt` now re-indents by brace depth while ignoring strings/comments, and
  is idempotent.
- `uninstall.sh` removes installed `Tetra`/`tetra` commands.

### Lint and parser hardening

- `src/compiler/lint.rs` + `Tetra lint`: unused variables, assignment to
  immutable variables, unreachable statements after terminators.
- Parser now supports tuple literals, tuple field access (`t.0`), struct
  literals (`Point { x: 1, y: 2 }`), enum struct-variant literals
  (`Shape::Rect { w: 6, h: 7 }`), struct patterns (`Point { x, y }`), enum
  struct-variant patterns (`Shape::Rect { w, h }`), nested patterns, wildcard
  match patterns, and optional trailing commas in match arms.
- Type checker now resolves struct field access types and validates named
  fields for struct literals/patterns and enum struct-variant literals/patterns
  (unknown, duplicate, missing, and mistyped fields are diagnostics).

### Optional LLVM backend

`src/compiler/llvm/mod.rs` emits textual LLVM IR from Tetra IR. `clang` compiles
it to a native executable. It is wired into the CLI via `--backend llvm` and
`Tetra llvm`.

Implemented and validated against the Rust backend:

- integer (`u8`..`u64`, `i8`..`i64`), `f64`/`f32`, `bool`, `String` literals and
  function parameters;
- functions, calls, recursion, `let`, assignment, `return`;
- `if`/`else`, `while`, `loop`, `break`, `continue`;
- phase state (`phase_get`, `phase_transition`, `jump@Phase`),
  phase-local memory (`phase_write`/`phase_read` with 256 slots per phase in a
  dense global table), `assert_phase`/`continue@Phase`;
- scalar `fold_scalar`/`unfold_scalar` with the same SplitMix64-based phase/key
  mixing as the Rust runtime, plus `folded_observe`;
- generic `fold(value, Phase(n))`/`unfold(folded)` using `{ T, i64 }` aggregate
  lowering with phase-match assertion before extraction;
- `if` expressions (condition, then/else branches, merged value);
- tuples, structs (named field layout/access), fixed-size arrays, indexing,
  array assignment and `for` loops over arrays;
- enums (unit, scalar-payload tuple variants, and struct variants) with
  `Enum::Variant` / `Enum::Variant { field: value }` construction and pattern
  matching, including nested patterns;
- structs may contain enum fields; struct patterns and enum struct-variant
  patterns are lowered with named-field lookup;
- generic functions via call-site monomorphization;
- non-capturing closures with explicit parameter type annotations;
- struct methods (`impl Type { fn m(self: Type, ...) }`);
- `match` expressions with literal/wildcard/identifier/guard/enum/tuple/array/
  struct patterns, including nested combinations;
- math/string/file I/O builtins;
- labeled/unlabeled `superpose` sequential collapse;
- `emit_u64`, `emit_str`, `emit_line`, `emit_stderr`, `exit`, `u64_to_f64`;
- `args_count()`/`args_get(i)` via `main(argc, argv)` globals;
- `now_ns()` via `SystemTime` (Rust) / `clock_gettime(CLOCK_MONOTONIC)` (LLVM).

Verified parity: `tests/backend_parity.sh` runs every `tests/tetra/*.tetra`
program across Rust, LLVM, and interpreter and compares stdout + exit code;
`examples/phasebridge_4d.tetra` is also covered by CLI validation.

Not yet lowered (returns a clear error, never silent miscompilation): generic
enum instantiation/monomorphization, slices, capturing/untyped closures,
`MultiVector`, HTTP builtins, general string formatting stdlib, and parallel
superpose. Phase state in LLVM is process-global rather than thread-local, and
phase-memory slots are bounded (256 per phase) in this experimental backend.

## Known limitations

- Generic enums are parsed and emitted by the Rust backend in simple cases, but
  the type checker does not yet instantiate generic enum arguments and LLVM
  does not monomorphize generic enums; generic functions are supported.
- Match exhaustiveness/unreachable-arm diagnostics and `..` rest patterns are
  not yet implemented.
- Many legacy demo files under `examples/` still use grammar beyond the current
  parser (they were already non-compiling at baseline); new runnable examples
  are listed in the progress document.
- `Tetra fmt` is whitespace normalization only.
- The original benchmark suite reports throughput (`iter/s`); repeated-run
  statistics are provided by `benchmarks/repeated_benchmark.py` (median/mean/
  stdev/min/max, peak child RSS, metadata, and baseline regression checks). No
  performance improvement is claimed without before/after measurement.
