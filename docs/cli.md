# Tetra CLI and Developer Workflow

The native `Tetra` command compiles and runs `.tetra` programs without requiring
the user to invoke Rust tools manually. The Rust backend remains the default;
the LLVM backend is optional and experimental.

## Installation

```bash
bash install.sh                  # user-local: ~/.local/bin/Tetra
bash install.sh --prefix DIR     # DIR/bin/Tetra
bash install.sh --bin-dir DIR    # DIR/Tetra
bash install.sh --system         # /usr/local/bin/Tetra (root required)
```

The installer builds `--bin Tetra` in release mode. On noexec filesystems such
as Android `/sdcard`, it stages Cargo's target directory under
`${TMPDIR:-/tmp}` and installs the executable into an executable location.

After installation, `Tetra` works from any directory (a lowercase `tetra`
alias is installed alongside it for convenience):

```bash
Tetra hello.tetra
Tetra /home/user/projects/demo.tetra
Tetra "my program.tetra"
```

## Commands

```text
Tetra <file.tetra> [args...]          Compile and run (shorthand)
Tetra run <file.tetra> [args...]      Compile and execute
Tetra build <file.tetra> [-o PATH]    Build a native executable
Tetra check <file.tetra>              Lex, parse, validate, type-check
Tetra lint [--deny-warnings] [file]   Run static lint rules
Tetra new <name>                      Create a new Tetra project
Tetra init [name]                     Initialize a project in the current directory
Tetra add <pkg> --path DIR            Add a local path dependency
Tetra remove <pkg>                    Remove a dependency
Tetra update                          Resolve dependencies and write Tetra.lock
Tetra test [path...]                  Run Tetra test programs
Tetra fmt <file.tetra...> [--check]   Basic whitespace formatter
Tetra bench [args...]                 Run benchmarks/benchmark.sh
Tetra ir <file.tetra>                 Print lowered Tetra IR
Tetra llvm <file.tetra>               Print experimental LLVM IR
Tetra lsp                             Run the LSP server on stdio
Tetra --version
Tetra --help
```

`run` and `build` accept `--backend rust|llvm` (default `rust`).

### Exit codes

- The executed program's exit code is preserved by `Tetra` and `Tetra run`.
- `2` is used for CLI/usage/file errors.
- `1` is used for compilation, parse, semantic, or backend errors.
- `Tetra check` returns `0` on success, `1` on diagnostics.

### Diagnostics

Parse, lexer, semantic-phase, and type-checker failures report the filename,
line, column, and source snippet with a caret:

```text
error: Undefined variable: `y`
 --> /tmp/undef.tetra:3:5
  |
3 |     emit_u64(x + y);
  |     ^
```

Type-checker errors currently point at the enclosing statement span rather than
an expression sub-span.

### Temporary files and noexec filesystems

`Tetra run` compiles into a private (`0700`) temporary directory under the
first executable temp root (`$TMPDIR` or `/tmp`), passes program arguments
directly via `Command` (no shell interpolation), forwards stdout/stderr, and
removes the directory on normal and error exits. `Tetra build` defaults to the
current directory, or `${TMPDIR:-/tmp}/tetra-build/<stem>` when the current
directory is noexec.

## Output and process builtins

These builtins were added for usable CLI programs and examples:

| Builtin | Meaning |
|---|---|
| `emit_line("text")` | Print string + newline to stdout |
| `emit_str("text")` | Print string to stdout |
| `emit_stderr("text")` | Print string to stderr |
| `emit_u64(x)` | Print unsigned integer + newline (existing) |
| `exit(code)` | Exit with integer code |
| `args_count()` | Number of user program arguments |
| `args_get(i)` | `i`-th user argument as `String` |

Program arguments are those following the source filename:

```bash
Tetra args.tetra alpha "two words"
```

## Testing and formatting

`Tetra test` discovers `tests/tetra/**/*.tetra` (relative to the current
directory, then the source checkout) or runs explicit paths. Test directives are
comments:

```tetra
// @expect-stdout: substring
// @expect-exit: 7
```

`Tetra lint` reports `unused-variable`, `immutable-assignment`, and
`unreachable-code` warnings with source spans; `--deny-warnings` makes warnings
exit nonzero.

`Tetra fmt` is intentionally conservative: it normalizes CRLF, trims trailing
whitespace, collapses repeated blank lines, and ensures a final newline. It
does not yet re-indent code or format expressions. `--check` exits `1` if a
file would change.

`Tetra bench` locates `benchmarks/benchmark.sh` via `TETRA_BENCH_SCRIPT`, the
current directory/ancestors, or the checkout path, and forwards all arguments.

## Package management (local path dependencies)

```bash
Tetra new app
cd app
Tetra add lib --path ../lib
Tetra remove lib
Tetra update
```

`Tetra add` writes a `[dependencies]` entry and updates `Tetra.lock` with a
resolved local path source and SHA-256 checksum. `Tetra update` resolves the
manifest and rewrites `Tetra.lock`; `Tetra build` refreshes the lockfile when
building inside a project. Remote registries are not implemented; non-path
dependencies are recorded as unresolved and should not be used for reproducible
builds.

## Language Server / VS Code

`Tetra lsp` implements JSON-RPC LSP over stdio with diagnostics, hover,
go-to-definition, document symbols, completion, and formatting. See
`editors/vscode/` for the VS Code extension and syntax highlighting.

## Project manifest workflow

`Tetra new demo` creates:

```text
demo/
  Tetra.toml
  .gitignore
  src/main.tetra
```

`Tetra.toml`:

```toml
[package]
name = "demo"
version = "0.1.0"
entry = "src/main.tetra"
```

Inside a project directory (or subdirectory), `Tetra run`, `Tetra build`, and
`Tetra check` with no source argument use the manifest entry. `Tetra build`
writes to `target/<name>`. `Tetra init [name]` initializes the current directory
without overwriting an existing entry source.

## Repeated benchmark statistics

The existing benchmark suite remains unchanged. For repeated-run statistics:

```bash
python3 benchmarks/repeated_benchmark.py --repeats 3
python3 benchmarks/repeated_benchmark.py --quick --repeats 2 --out-dir /tmp/stats
```

This writes `stats.json` and `stats.md` containing median/mean/stdev/min/max per
language/workload/variant, compiler/CPU/memory/commit metadata, build flags,
and separate comparable vs Tetra-only tables. It does not claim performance
improvements without before/after comparisons.

## LLVM backend (experimental)

```bash
Tetra run --backend llvm hello_world.tetra
Tetra build --backend llvm hello_world.tetra -o hello_llvm
Tetra llvm hello_world.tetra > hello.ll
```

The LLVM backend requires `clang` (or `CLANG=/path/to/clang`). It is optional:
users who only need the Rust backend do not need LLVM installed. See
`docs/compiler_implementation.md` for the exact supported subset and known
limitations.
