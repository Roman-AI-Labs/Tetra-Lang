# Self-Hosting Feasibility Assessment

Status: research/planning. Tetra is not self-hosted yet.

## Question

Can Tetra eventually compile a compiler written in Tetra, using the existing
Rust-hosted compiler as Stage 0?

## What exists today that helps

- Core language: functions, typed locals, structs, enums, tuples, fixed arrays,
  control flow, `for`, `match`, methods, closures (typed in LLVM; untyped in
  Rust/interpreter), generics with monomorphization in LLVM, and basic trait
  constraints (`Add` etc. mapped in Rust codegen).
- Strings, file I/O, console I/O, math/time builtins, and process exit/args.
- Phase state/memory, scalar/generic fold/unfold, superpose.
- Compiler architecture: lexer, parser, AST, semantic pass, typechecker, IR,
  IR verifier, reference interpreter, Rust backend, optional LLVM backend.
- Tests: Rust unit tests, Tetra conformance tests, CLI validation, backend parity
  harness, benchmark suite.

## What is still missing for a self-hosted compiler

| Capability needed by a compiler | Current state |
|---|---|
| Dynamic collections (Vec, HashMap, strings builder) | Missing in language surface; fixed arrays only |
| Module/package imports and file loading | Parser accepts `import`/`use`, but no module resolver/loader |
| Trait objects / dynamic dispatch | Not implemented; only static generic monomorphization |
| Structured error handling (`Result`, `Option`, `?`) | Not implemented as language types |
| Rich string processing/formatting | Minimal (`str_len`, `str_eq`, `str_concat`, emit) |
| File/directory enumeration | `read_file`/`write_file`/`file_exists` only; no directory listing |
| Process invocation (for backend/linker/rustc/clang) | Not implemented in language |
| Recursive data structures (trees, AST arenas) | Pointers/references are limited; no heap allocation API |
| Large-scale memory management | No allocator/arena/ownership model exposed yet |
| Debug/error diagnostics infrastructure | Compiler diagnostics exist in Rust; not portable to Tetra yet |

## Recommended bootstrap path

1. **Stage 0**: keep the Rust-hosted `Tetra` compiler as the bootstrap compiler.
2. **Language prerequisites**: add heap allocation/collections (or a typed arena),
   module loading, structured error handling, and process/file APIs.
3. **Port a small front-end slice**: implement a Tetra lexer + expression parser
   in Tetra, compiled by Stage 0, and compare token/AST behavior with the Rust
   lexer/parser on the conformance corpus.
4. **Port full front-end and IR lowering** incrementally; use the existing
   reference interpreter as oracle for semantic equivalence.
5. **Bootstrap chain**: Stage 0 builds Stage 1 (Tetra-hosted compiler); Stage 1
   builds Stage 2; require identical conformance results and ideally reproducible
   artifact hashes.
6. **Only then** consider replacing the Rust-hosted compiler for release builds.

## Small prototype milestone

A realistic first prototype is a Tetra program that lexes/parses a tiny arithmetic
expression language and prints a normalized result. This is not attempted in this
milestone because the current standard library lacks collections/strings-builder
and structured error types needed for a maintainable prototype; the Rust-hosted
compiler remains the supported path for 1.0.
