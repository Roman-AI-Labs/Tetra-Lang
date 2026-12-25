# Tetra — Next 12 Hours Plan

**Window:** 2026-12-25 04:00–16:00 UTC (12 hours)
**Repository:** `/sdcard/opencode/tetra` (the `opencode/tetra` folder)
**Theme:** M2.7 — Pattern matching completion + negative conformance

## 1. Outcome

Ship one complete, cross-backend language increment:

1. **Struct patterns** in `match`: `Point { x: a, y: b }`, shorthand
   `Point { x, y }`, and nested patterns.
2. **Enum struct-variant construction and patterns**:
   `Shape::Rect { w: 6, h: 7 }` and
   `match (s) { Shape::Rect { w, h } => w * h, ... }`.
3. **Nested patterns** across structs, enums, tuples, arrays, and literals.
4. A **negative-diagnostic test harness** so malformed patterns/constructions
   fail with clear errors and never panic.
5. **Documentation truth-up** for the pattern/LLVM status that is currently
   stale or contradictory.

All new positive tests must pass on the **Rust, LLVM, and interpreter**
backends with identical stdout and exit code.

### Why this slice

Quick probes against the current binary and source inspection show concrete
gaps that are small enough to finish in one 12-hour block:

- `Point { x: a, y: b }` and `Shape::Rect { w: 6, h: 7 }` fail at parse time
  on all three backends; the parser never enters struct-pattern parsing.
- `AST::Pattern::Struct` and `IR::Pattern::Struct` exist, but the parser does
  not produce them and the LLVM backend does not lower them.
- Generic enums are still incomplete (`Maybe<u64>` type-checks as `Maybe`), and
  `?` is not parsed. That makes structured error handling (`Option`/`Result`/`?`)
  a larger follow-on milestone, not a safe 12-hour side quest.
- `docs/compiler_implementation.md` still contains contradictory status text
  (for example, “9 pre-existing failures”, “RSS not implemented”, and an
  outdated “Not yet lowered” list).
- Completing patterns removes a real language/documentation mismatch and makes
  the next error-handling milestone easier to test and use.

### Explicit non-goals

- No `Option<T>` / `Result<T,E>` / `?` implementation in this window.
- No heap collections, arenas, directory/process APIs, or package registry work.
- No match-exhaustiveness checker and no `..` rest patterns in this slice
  (document them as still missing; add only if everything else is green early).
- No LLVM capturing closures, MultiVector/HTTP LLVM lowering, custom native
  backend, debugger/DAP, or self-hosting work.
- No changes to the existing fold-sandbox / README / benchmark WIP except
  keeping it intact.

## 2. Starting State

- Git HEAD: `1e8d7bf` on `main`, ahead of `origin/main` by 3 commits.
- Last recorded validation in `TETRA_DEVELOPMENT_PROGRESS.md`:
  - `cargo test --release`: 230 passed
  - `Tetra test`: 24 passed
  - `tests/backend_parity.sh`: 24 passed
  - `tests/cli_validation.sh`: 45 passed
  - These counts must be re-verified from a fresh build before feature work.
- Working tree already contains unrelated WIP that must not be mixed into
  compiler commits:
  - modified: `README.md`, `benchmarks/repeated_benchmark.py`,
    `showcase_firewall_bypass/firewall_bypass.sh`, `tetra_fold_sandbox/*`
  - untracked: `tetra_fold_sandbox/.lab_out.json`,
    `.matrix_results.json`, `.overall.txt`, `audit_digest.txt`,
    `audit_report.json`, `l3l4tls_report.json`
- `/sdcard` is mounted `noexec`: build and run binaries from an executable
  temp directory, and always pass the fresh binary through `TETRA_BIN`.
- `/usr/local/bin/Tetra` was installed before the latest commits and should not
  be used as the baseline binary.

## 3. Schedule

| Time (UTC) | Duration | Work package | Checkpoint |
|---|---:|---|---|
| 04:00–04:30 | 30m | **WP0** Baseline + WIP isolation | Fresh build and baseline checks recorded |
| 04:30–05:15 | 45m | **WP1** Spec decisions + failing tests | Positive tests and negative cases written |
| 05:15–07:15 | 2h | **WP2** Parser + AST + typechecker | `Tetra check` accepts positives, rejects negatives with spans |
| 07:15–09:15 | 2h | **WP3** IR + interpreter + Rust backend | Rust/interpreter parity on new positive tests |
| 09:15–11:45 | 2h30 | **WP4** LLVM backend | `backend_parity.sh` green with new tests |
| 11:45–12:45 | 1h | **WP5** Negative harness + hardening | Negative suite + malformed-input smoke green |
| 12:45–13:45 | 1h | **WP6** Docs + progress + example | Docs match actual behavior |
| 13:45–15:30 | 1h45 | **WP7** Full validation + buffer | `release_check.sh --quick` green |
| 15:30–16:00 | 30m | **WP7** Clean commits + handoff | Commits isolated; next-step notes written |

If the start slips, preserve the durations and protect the final verification
block; do not steal time from WP7.

---

## 4. Detailed Work Packages

### WP0 — Baseline and WIP isolation (04:00–04:30)

Tasks:

1. Record `git status --short`, `git log -1 --oneline`, and `git diff --stat`
   in `/tmp/tetra-12h/baseline.txt`.
2. Do not `git add -A`, revert, or commit the existing fold-sandbox/README
   changes. Work on the pattern feature in a separate branch or keep compiler
   changes staged explicitly by path.
3. Build fresh on the executable filesystem:

   ```bash
   mkdir -p /tmp/tetra-12h
   export TARGET_DIR=/tmp/tetra-12h/target
   cargo build --release --bin Tetra --bin tetra_c --target-dir "$TARGET_DIR"
   export TETRA_BIN="$TARGET_DIR/release/Tetra"
   ```

4. Run and save the baseline:

   ```bash
   TETRA_BIN="$TETRA_BIN" bash tests/backend_parity.sh
   TETRA_BIN="$TETRA_BIN" bash tests/cli_validation.sh
   "$TETRA_BIN" test tests/tetra
   cargo test --release --target-dir "$TARGET_DIR"
   ```

Exit gate: every baseline check is green. If anything is already failing, stop
and fix/diagnose that before adding features.

### WP1 — Spec decisions and failing tests (04:30–05:15)

Lock the semantics in `docs/SPEC.md` before implementation:

- Struct pattern syntax: `Point { x: a, y: b }`, shorthand `Point { x, y }`,
  wildcard field `x: _`.
- Enum struct-variant construction: `Shape::Rect { w: 6, h: 7 }`.
- Enum struct-variant pattern: `Shape::Rect { w, h }` and
  `Shape::Rect { w: w, h: h }`.
- Field order in source is irrelevant for patterns; construction expressions
  are evaluated left-to-right in source order.
- All fields must be present in this slice; duplicate, unknown, or missing
  fields are compile errors. (`..` rest patterns are explicitly out of scope.)
- Nested patterns are allowed recursively in struct fields, enum payloads,
  tuple elements, and array elements.
- `match` remains first-match-wins; exhaustiveness is still not enforced.

Add positive conformance tests under `tests/tetra/`:

- `struct_patterns.tetra` — explicit fields, shorthand, wildcard, nested
  literal/tuple/struct patterns.
- `enum_struct_variants.tetra` — construction, matching, shorthand, wrong
  variant fallback.
- `nested_patterns.tetra` — struct containing an enum struct variant, tuple
  containing a struct, array/tuple nesting, guard interaction.

Add the negative-test layout under `tests/compile_fail/`:

- Each case is `<name>.tetra` plus `<name>.expect` containing expected
  diagnostic substrings and the expected source line.
- Cases: unknown field, duplicate field, missing field, unknown enum variant,
  variant shape mismatch, wrong field type, pattern against a non-struct/enum
  type.

Checkpoint: tests fail for the right reasons on the baseline binary (parse
errors for valid programs; missing diagnostics for negative cases).

### WP2 — Front-end (05:15–07:15)

Files and anchors:

- `src/compiler/parser/ast.rs`
  - Add an enum struct-literal expression node carrying `enum_name`, `variant`,
    and named fields. Existing `StructLiteralExpr` only supports a single
    identifier name, so `Shape::Rect { ... }` cannot reuse it without losing
    the enum path.
  - Add an enum struct-variant pattern node carrying the optional enum name,
    variant, and `Vec<(Ident, Option<Node<Pattern>>)>` so shorthand and nested
    patterns are representable.
- `src/compiler/parser/parser.rs`
  - Extend `parse_pattern` for `Ident { ... }` and `Path::Variant { ... }`,
    including shorthand and trailing commas.
  - Extend the postfix loop in `parse_call` so a two-segment `Expr::Path`
    followed by `{ ... }` becomes an enum struct literal.
  - Keep malformed input on the normal error path (no panics).
- `src/compiler/typechecker/checker.rs`
  - Bind struct-pattern fields using real field types from `struct_fields`,
    not `Type::Unknown`.
  - Bind enum struct-variant pattern fields by **name** against the variant’s
    `EnumVariantShape::Struct`; do not zip them positionally.
  - Type-check enum struct literals: enum exists, variant exists and is a
    struct variant, no duplicate/unknown fields, no missing fields, field
    expression types match declarations. Return `Type::Named(enum_name)`.
  - Tighten existing struct-literal checks for unknown/missing/duplicate
    fields so diagnostics are consistent.
  - Report errors through existing `TypeError`/span machinery.

Checkpoint: `Tetra check` accepts all new positive tests and reports expected
errors for every negative case, with line/column and snippet.

### WP3 — IR, interpreter, Rust backend (07:15–09:15)

- `src/compiler/ir/mod.rs`
  - Add `IrExpr::EnumStructLiteral { enum_name, variant, fields }`.
  - Add `IrPattern::EnumStructVariant { enum_name, variant, fields }` with
    named fields and optional subpatterns.
  - Lower from AST and update textual IR printing (`print_program`).
- `src/compiler/ir/interp.rs`
  - Evaluate enum struct literals into `Value::Enum` with fields in declaration
    order (or named lookup consistent with existing enum values).
  - Match enum struct variants by variant tag and field name; collect bindings
    for nested subpatterns and shorthand fields.
  - Keep runtime errors explicit for malformed IR (defensive, even though the
    typechecker should catch source errors).
- `src/compiler/codegen/generator.rs`
  - Emit `Enum::Variant { field: value, ... }` for the new expression.
  - Emit `Enum::Variant { field: pattern, ... }` for the new pattern.
  - Verify existing `Pattern::Struct` generation handles shorthand and nested
    patterns correctly.
- Add unit coverage where the IR printer/verifier is tested; otherwise rely on
  conformance + backend parity.

Checkpoint: `Tetra run --backend interp` and the default Rust backend both
produce the expected output and exit code for all three new positive tests.

### WP4 — LLVM backend (09:15–11:45)

Files: `src/compiler/llvm/mod.rs`

1. **Construction**: evaluate `IrExpr::EnumStructLiteral` field expressions,
   then pack values by declaration order using the existing enum aggregate
   layout (`build_enum_value`). Source-order evaluation must be preserved even
   if declaration order differs.
2. **Binding types**: extend `pattern_binding_types` for
   `IrPattern::EnumStructVariant` using the variant’s declared field names and
   types. Fix `IrPattern::Struct` binding types to look up fields by name
   rather than assuming positional order.
3. **Conditions**: add `pattern_condition` support for:
   - `IrPattern::Struct`: check struct name and recursively test each named
     field pattern.
   - `IrPattern::EnumStructVariant`: check the tag, extract payloads in
     declaration order, and recursively test nested field patterns.
   - Nested patterns must work through tuple, array, struct, and enum
     recursion; guards continue to use the existing arm path.
4. **Type inference**: add the new expression to `infer_expr_type`.
5. **Diagnostics**: unsupported payload/field types must return explicit LLVM
   backend errors, never silent miscompilation.

Checkpoint: `TETRA_BIN=... bash tests/backend_parity.sh` passes all existing
plus the three new tests. Manually inspect `Tetra run --backend llvm` output
for the nested-pattern case.

### WP5 — Negative harness and hardening (11:45–12:45)

- Add `tests/negative_validation.sh`:
  - runs every `tests/compile_fail/*.tetra` through `Tetra check`;
  - requires nonzero exit;
  - checks every line in the matching `.expect` file (diagnostic substring and
    source line);
  - fails if output contains `panicked at` or `RUST_BACKTRACE`.
- Add the cases listed in WP1; make sure each diagnostic points at the
  offending field/variant/expression rather than a generic parse failure.
- Extend `tests/hardening.rs` with malformed pattern/struct-literal snippets
  (`Point {`, `Shape::Rect { w: }`, `match (x) { A::B { x: } => 0 }`, etc.)
  to prove no parser/typechecker panic.
- Wire `tests/negative_validation.sh` into:
  - `scripts/release_check.sh`
  - `.github/workflows/ci.yml`

Checkpoint: `TETRA_BIN=... bash tests/negative_validation.sh` is green; cargo
hardening tests pass.

### WP6 — Docs, progress, example (12:45–13:45)

- `docs/SPEC.md`
  - Add the pattern syntax/semantics decided in WP1.
  - Update Known Limitations: struct patterns/enum struct variants now
    supported; exhaustiveness and rest patterns still missing.
- `docs/compiler_implementation.md`
  - Remove stale contradictions: current test status, RSS measurement status,
    and the old “Not yet lowered: structs/enums/...” paragraph.
  - Accurately list what LLVM now supports after WP4, and what remains missing
    (capturing/untyped closures, complex nested/exotic patterns, etc.).
- `TETRA_DEVELOPMENT_PROGRESS.md`
  - Record this increment with exact fresh validation counts and commit hash.
  - Update the repository HEAD/baseline line if needed; note pre-existing WIP
    was left untouched.
- `examples/pattern_matching.tetra` (small runnable example) only if it takes
  under 10 minutes; otherwise skip.
- Do not edit unrelated README/sandbox WIP.

Checkpoint: no doc claims a capability that is not covered by a passing test.

### WP7 — Final validation, commits, handoff (13:45–16:00)

1. **Protected verification block (13:45–15:30)**

   ```bash
   export TARGET_DIR=/tmp/tetra-12h/target
   export TETRA_BIN="$TARGET_DIR/release/Tetra"
   TETRA_BIN="$TETRA_BIN" bash tests/backend_parity.sh
   TETRA_BIN="$TETRA_BIN" bash tests/cli_validation.sh
   TETRA_BIN="$TETRA_BIN" bash tests/negative_validation.sh
   cargo test --release --target-dir "$TARGET_DIR"
   TETRA_BIN="$TETRA_BIN" bash scripts/release_check.sh --quick
   git diff --check
   ```

   Record exact pass counts and any skips (for example, clang unavailable).
   `release_check.sh --quick` rebuilds and runs the quick benchmark smoke; it is
   the final gate.

2. **Commit cleanly (15:30–16:00)**
   - Stage only files belonging to this increment (compiler, tests, docs, CI,
     release script). Never `git add -A`.
   - Suggested commits:
     1. `Add struct and enum struct-variant patterns across backends`
     2. `Add negative diagnostic validation and reconcile docs`
   - Leave the pre-existing fold-sandbox/README/benchmark changes untouched and
     report them as still uncommitted.
   - Append the final validation counts and commit hash to
     `TETRA_DEVELOPMENT_PROGRESS.md` (amend or follow-up commit as appropriate).

## 5. Definition of Done

- [ ] `Point { x, y }` patterns, `Shape::Rect { w, h }` patterns, and
      `Shape::Rect { w: 6, h: 7 }` construction work on Rust, LLVM, and
      interpreter.
- [ ] Nested patterns work across structs, enums, tuples, arrays, and literals.
- [ ] Three new positive conformance tests are in `tests/tetra/` and included
      automatically in `backend_parity.sh`.
- [ ] Negative cases fail with the expected diagnostic line/message and never
      panic.
- [ ] `cargo test --release`, `backend_parity.sh`, `cli_validation.sh`,
      `negative_validation.sh`, and `release_check.sh --quick` are green.
- [ ] `docs/SPEC.md`, `docs/compiler_implementation.md`, and
      `TETRA_DEVELOPMENT_PROGRESS.md` match reality.
- [ ] Compiler commits contain no unrelated WIP.

## 6. Risks, Cut Lines, and Fallbacks

| Risk | Mitigation / cut line |
|---|---|
| AST changes for enum struct literals ripple across backends | Use dedicated new AST/IR nodes instead of changing `StructLiteralExpr` semantics; compile each backend immediately after IR changes. |
| Typechecker pattern mismatch checks uncover existing permissive behavior | Add only the checks required by this feature plus the negative cases; do not attempt a full exhaustiveness/type-inference rewrite. |
| LLVM pattern lowering slips past 11:45 | Use the 13:45 buffer. If LLVM parity is still red at 13:45, do **not** land a 2-of-3-backend feature: park the pattern branch and use remaining time to land only the negative harness + docs truth-up; report exact failing LLVM cases. |
| Existing WIP gets mixed into commits | Stage explicit paths only; inspect `git diff --cached` before every commit. |
| Noexec `/sdcard` breaks tests or stale installed binary hides regressions | Always build in `/tmp/tetra-12h/target` and export `TETRA_BIN` for every script. |

## 7. Handoff / Next 12-Hour Block

After this increment, the next natural slice is **M3.1 — structured error
handling foundation**:

1. Generic enum typechecking + LLVM monomorphization (`Maybe<u64>` currently
   fails with `expected Maybe<u64>, found Maybe`).
2. Prelude `Option<T>` and `Result<T,E>`.
3. Postfix `?` with exact-type early-return semantics on all three backends.
4. Compile-fail tests for `?` outside `Option`/`Result` functions and error
   type mismatches.

Known follow-ups to keep visible: match exhaustiveness diagnostics, `..` rest
patterns, LLVM capturing/untyped closures (`undefined variable` on captured
locals), heap collections, directory/process APIs, and docs/CI matrix work.
