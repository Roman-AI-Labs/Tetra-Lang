#!/usr/bin/env bash
# End-to-end CLI validation for the `Tetra` command.
# Usage: bash tests/cli_validation.sh
# Set TETRA_BIN=/path/to/Tetra to skip building.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PASS=0
FAIL=0

ok() { PASS=$((PASS + 1)); printf 'PASS  %s\n' "$1"; }
bad() { FAIL=$((FAIL + 1)); printf 'FAIL  %s\n' "$1"; }

probe_exec() {
    local dir="$1" probe="$1/.tetra-validation-probe.$$"
    printf '#!/bin/sh\nexit 0\n' > "$probe" 2>/dev/null || return 1
    chmod +x "$probe" 2>/dev/null || true
    if "$probe" >/dev/null 2>&1; then rm -f "$probe"; return 0; fi
    rm -f "$probe"; return 1
}

if [[ -n "${TETRA_BIN:-}" ]]; then
    TETRA="$TETRA_BIN"
else
    if probe_exec "$ROOT"; then
        TARGET_DIR="$ROOT/target"
    else
        TARGET_DIR="${TMPDIR:-/tmp}/tetra-cli-validation-build/target"
    fi
    cargo build --release --bin Tetra --manifest-path "$ROOT/Cargo.toml" --target-dir "$TARGET_DIR" >/dev/null 2>&1
    TETRA="$TARGET_DIR/release/Tetra"
fi

if [[ ! -x "$TETRA" ]]; then
    echo "error: Tetra binary not executable at $TETRA" >&2
    exit 1
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/tetra-cli-validation.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
cd "$WORK"

expect_ok() {
    local label="$1"; shift
    if "$@" >"$WORK/out" 2>"$WORK/err"; then ok "$label"; else bad "$label (exit=$?)"; cat "$WORK/out" "$WORK/err"; fi
}

# 1. version/help
if "$TETRA" --version | grep -q '^Tetra '; then ok "--version"; else bad "--version"; fi
if "$TETRA" --help | grep -q 'Tetra run'; then ok "--help"; else bad "--help"; fi

# 2. Prepare source files outside the repository
cat > hello.tetra <<'EOF'
fn main_fn() { emit_line("Hello, world!"); }
EOF
cp hello.tetra "my program.tetra"

cat > exit7.tetra <<'EOF'
fn main_fn() { exit(7); }
EOF

cat > args.tetra <<'EOF'
fn main_fn() {
    emit_u64(args_count());
    let mut i = 0;
    while (i < args_count()) { emit_line(args_get(i)); i = i + 1; }
}
EOF

cat > stderr.tetra <<'EOF'
fn main_fn() { emit_stderr("problem"); }
EOF

cat > bad.tetra <<'EOF'
fn main_fn() {
    let x = ;
}
EOF

# 3. shorthand / run / build / check from outside the repo (cwd is temp dir)
if [[ "$("$TETRA" hello.tetra)" == "Hello, world!" ]]; then ok "Tetra hello.tetra"; else bad "Tetra hello.tetra"; fi
if [[ "$("$TETRA" run hello.tetra)" == "Hello, world!" ]]; then ok "Tetra run hello.tetra"; else bad "Tetra run hello.tetra"; fi
expect_ok "Tetra check hello.tetra" "$TETRA" check hello.tetra
expect_ok "Tetra build hello.tetra -o hello_bin" "$TETRA" build hello.tetra -o hello_bin
if [[ -x hello_bin && "$(./hello_bin)" == "Hello, world!" ]]; then ok "built binary runs"; else bad "built binary runs"; fi

# 4. filename with spaces
if [[ "$("$TETRA" "my program.tetra")" == "Hello, world!" ]]; then ok "filename with spaces"; else bad "filename with spaces"; fi

# 5. missing file
if "$TETRA" missing.tetra >out 2>err; then bad "missing file returns nonzero"; else
    if grep -q "not found" err; then ok "missing file returns nonzero"; else bad "missing file error message"; fi
fi

# 6. invalid syntax diagnostics
if "$TETRA" check bad.tetra >out 2>err; then bad "invalid syntax returns nonzero"; else
    if grep -q "bad.tetra:2:" err && grep -q '^2 |' err && grep -q '\^' err; then
        ok "invalid syntax diagnostics include file/line/column/snippet"
    else
        bad "invalid syntax diagnostics"; cat err
    fi
fi

# 7. exit code preservation
set +e
"$TETRA" exit7.tetra >/dev/null 2>&1
rc=$?
"$TETRA" run exit7.tetra >/dev/null 2>&1
rc_run=$?
set -e
if [[ $rc -eq 7 && $rc_run -eq 7 ]]; then ok "exit code preserved (shorthand + run)"; else bad "exit code preserved (got $rc, $rc_run)"; fi

# 8. program arguments preserved
args_out="$("$TETRA" args.tetra alpha "two words")"
if printf '%s\n' "$args_out" | grep -q '^2$' && printf '%s\n' "$args_out" | grep -q '^alpha$' && printf '%s\n' "$args_out" | grep -q '^two words$'; then
    ok "program arguments preserved"
else
    bad "program arguments preserved"; printf '%s\n' "$args_out"
fi

# 9. stderr forwarded
if [[ "$("$TETRA" stderr.tetra 2>&1 >/dev/null)" == "problem" ]]; then ok "stderr forwarded"; else bad "stderr forwarded"; fi

# 10. test runner, formatter, bench dispatch
expect_ok "Tetra test" "$TETRA" test "$ROOT/tests/tetra"
cat > fmt.tetra <<'EOF'
fn main_fn() {   
    emit_u64(1);  
}
EOF
expect_ok "Tetra fmt" "$TETRA" fmt fmt.tetra
expect_ok "Tetra fmt --check after format" "$TETRA" fmt --check fmt.tetra
cat > dummy_bench.sh <<'EOF'
#!/usr/bin/env bash
echo "dummy-bench:$*"
EOF
if [[ "$(TETRA_BENCH_SCRIPT="$WORK/dummy_bench.sh" "$TETRA" bench --quick)" == "dummy-bench:--quick" ]]; then
    ok "Tetra bench dispatch"
else
    bad "Tetra bench dispatch"
fi


# 10b. Project manifest workflow: Tetra new / init / run / build / check
mkdir -p "$WORK/projects" && cd "$WORK/projects"
if "$TETRA" new demo >/dev/null 2>&1 && [[ -f demo/Tetra.toml && -f demo/src/main.tetra ]]; then
    ok "Tetra new creates manifest and entry"
else
    bad "Tetra new creates manifest and entry"
fi
cd demo
if [[ "$("$TETRA" run)" == "Hello from demo" ]]; then ok "Tetra run uses project manifest"; else bad "Tetra run uses project manifest"; fi
expect_ok "Tetra check uses project manifest" "$TETRA" check
expect_ok "Tetra build uses project manifest" "$TETRA" build
if [[ -x target/demo && "$(./target/demo)" == "Hello from demo" ]]; then ok "project build output runs"; else bad "project build output runs"; fi
cd "$WORK/projects" && mkdir initdemo && cd initdemo
if "$TETRA" init initdemo >/dev/null 2>&1 && [[ -f Tetra.toml && -f src/main.tetra ]]; then
    ok "Tetra init initializes current directory"
else
    bad "Tetra init initializes current directory"
fi
cd "$WORK"

# 10b2. Package add/remove/update + lockfile
cd "$WORK/projects"
"$TETRA" new lib >/dev/null 2>&1
"$TETRA" new app2 >/dev/null 2>&1
cd app2
if "$TETRA" add lib --path ../lib >/dev/null 2>&1 && grep -q 'lib = { path = "../lib" }' Tetra.toml && grep -q 'checksum = ' Tetra.lock; then
    ok "Tetra add writes manifest and lockfile"
else
    bad "Tetra add writes manifest and lockfile"
fi
expect_ok "Tetra build refreshes lockfile" "$TETRA" build
if "$TETRA" remove lib >/dev/null 2>&1 && ! grep -q '^lib =' Tetra.toml; then
    ok "Tetra remove removes dependency"
else
    bad "Tetra remove removes dependency"
fi
expect_ok "Tetra update" "$TETRA" update
cd "$WORK"

# 10b3. Installer/uninstaller user-local flow
INSTALL_DIR="$WORK/install-bin"
if bash "$ROOT/install.sh" --bin-dir "$INSTALL_DIR" >/dev/null 2>&1 && [[ -x "$INSTALL_DIR/Tetra" && -L "$INSTALL_DIR/tetra" ]]; then
    if [[ "$("$INSTALL_DIR/Tetra" --version)" == Tetra* && "$("$INSTALL_DIR/tetra" --version)" == Tetra* ]]; then
        ok "install.sh installs Tetra and tetra alias"
    else
        bad "install.sh installed binaries do not run"
    fi
else
    bad "install.sh installs Tetra and tetra alias"
fi
if bash "$ROOT/uninstall.sh" --bin-dir "$INSTALL_DIR" >/dev/null 2>&1 && [[ ! -e "$INSTALL_DIR/Tetra" && ! -e "$INSTALL_DIR/tetra" ]]; then
    ok "uninstall.sh removes installed commands"
else
    bad "uninstall.sh removes installed commands"
fi

# 10c. Generic fold/unfold and if-expression tests are in Tetra test; check LLVM parity too

# 10d. Lint command
cat > lintbad.tetra <<'EOF'
fn main_fn() {
    let unused: u64 = 1;
    let x: u64 = 2;
    x = 3;
    return;
    emit_u64(x);
}
EOF
if "$TETRA" lint lintbad.tetra >out 2>err && grep -q 'unused-variable' err && grep -q 'immutable-assignment' err && grep -q 'unreachable-code' err; then
    ok "Tetra lint reports warnings"
else
    bad "Tetra lint reports warnings"
fi
if "$TETRA" lint --deny-warnings lintbad.tetra >/dev/null 2>&1; then
    bad "Tetra lint --deny-warnings fails on warnings"
else
    ok "Tetra lint --deny-warnings fails on warnings"
fi

# 10e. LSP smoke test
if python3 - "$TETRA" <<'PYLSP' >/dev/null 2>&1
import json, subprocess, sys
p = subprocess.Popen([sys.argv[1], 'lsp'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
def send(obj):
    data = json.dumps(obj).encode()
    p.stdin.write(b'Content-Length: %d\r\n\r\n' % len(data) + data)
    p.stdin.flush()
def recv():
    headers = {}
    while True:
        line = p.stdout.readline()
        if not line:
            raise SystemExit(1)
        if line in (b'\r\n', b'\n'):
            break
        k, v = line.decode().split(':', 1)
        headers[k.lower()] = v.strip()
    return json.loads(p.stdout.read(int(headers['content-length'])))
send({'jsonrpc': '2.0', 'id': 1, 'method': 'initialize', 'params': {}})
assert recv()['result']['capabilities']['hoverProvider'] is True
send({'jsonrpc': '2.0', 'method': 'textDocument/didOpen', 'params': {'textDocument': {'uri': 'file:///a.tetra', 'languageId': 'tetra', 'version': 1, 'text': 'fn main_fn() { emit_u64(1); }\n'}}})
assert recv()['params']['diagnostics'] == []
send({'jsonrpc': '2.0', 'id': 2, 'method': 'shutdown', 'params': None})
recv()
send({'jsonrpc': '2.0', 'method': 'exit', 'params': None})
p.stdin.close()
raise SystemExit(p.wait(timeout=5))
PYLSP
then
    ok "Tetra lsp initialize/diagnostics/shutdown"
else
    bad "Tetra lsp initialize/diagnostics/shutdown"
fi

# 10f. Cross-file module imports (relative + package path dependency)
mkdir -p "$WORK/mods"
cat > "$WORK/mods/helper.tetra" <<'EOF2'
pub fn double(x: u64) -> u64 { return x * 2; }
EOF2
cat > "$WORK/mods/main.tetra" <<'EOF2'
import helper;
fn main_fn() { emit_u64(helper::double(21)); }
EOF2
cd "$WORK/mods"
if [[ "$("$TETRA" main.tetra)" == "42" && "$("$TETRA" run --backend llvm main.tetra)" == "42" && "$("$TETRA" run --backend interp main.tetra)" == "42" ]]; then
    ok "cross-file module import (rust/llvm/interp)"
else
    bad "cross-file module import (rust/llvm/interp)"
fi
cd "$WORK/projects/app2"
cat > ../lib/src/main.tetra <<'EOF2'
pub fn triple(x: u64) -> u64 { return x * 3; }
EOF2
"$TETRA" add lib --path ../lib >/dev/null 2>&1 || true
cat > src/main.tetra <<'EOF2'
import lib;
fn main_fn() { emit_u64(lib::triple(14)); }
EOF2
if [[ "$("$TETRA" src/main.tetra)" == "42" ]]; then
    ok "path dependency module import"
else
    bad "path dependency module import"
fi
cd "$WORK"

# 11. IR command
if "$TETRA" ir hello.tetra | grep -q 'tetra-ir v1'; then ok "Tetra ir"; else bad "Tetra ir"; fi

# 12. optional LLVM backend parity
if command -v clang >/dev/null 2>&1 || [[ -x /data/data/com.termux/files/usr/bin/clang ]]; then
    rust_out="$("$TETRA" hello.tetra)"
    llvm_out="$("$TETRA" run --backend llvm hello.tetra)"
    if [[ "$rust_out" == "$llvm_out" && "$rust_out" == "Hello, world!" ]]; then
        ok "LLVM backend hello_world parity"
    else
        bad "LLVM backend hello_world parity"
    fi
    if [[ -f "$ROOT/examples/phasebridge_4d.tetra" ]]; then
        rust_pb="$("$TETRA" "$ROOT/examples/phasebridge_4d.tetra")"
        llvm_pb="$("$TETRA" run --backend llvm "$ROOT/examples/phasebridge_4d.tetra")"
        if [[ "$rust_pb" == "$llvm_pb" ]]; then
            ok "LLVM backend phasebridge parity"
        else
            bad "LLVM backend phasebridge parity"
        fi
    fi
    for tf in "$ROOT/tests/tetra/generic_fold_unfold.tetra" "$ROOT/tests/tetra/if_expression.tetra" "$ROOT/tests/tetra/arrays_for.tetra" "$ROOT/tests/tetra/tuples.tetra" "$ROOT/tests/tetra/structs.tetra" "$ROOT/tests/tetra/match_expr.tetra"; do
        if [[ -f "$tf" ]]; then
            r="$("$TETRA" "$tf")"
            l="$("$TETRA" run --backend llvm "$tf")"
            i="$("$TETRA" run --backend interp "$tf")"
            if [[ "$r" == "$l" && "$r" == "$i" ]]; then
                ok "backend parity (rust/llvm/interp): $(basename "$tf")"
            else
                bad "backend parity (rust/llvm/interp): $(basename "$tf")"
            fi
        fi
    done
    if [[ -f "$ROOT/examples/phasebridge_4d.tetra" ]]; then
        r="$("$TETRA" "$ROOT/examples/phasebridge_4d.tetra")"
        i="$("$TETRA" run --backend interp "$ROOT/examples/phasebridge_4d.tetra")"
        if [[ "$r" == "$i" ]]; then
            ok "interpreter parity: phasebridge_4d.tetra"
        else
            bad "interpreter parity: phasebridge_4d.tetra"
        fi
    fi
    llvm_args="$("$TETRA" run --backend llvm args.tetra alpha "two words")"
    if printf '%s\n' "$llvm_args" | grep -q '^2$' && printf '%s\n' "$llvm_args" | grep -q '^alpha$' && printf '%s\n' "$llvm_args" | grep -q '^two words$'; then
        ok "LLVM backend program arguments"
    else
        bad "LLVM backend program arguments"
    fi
else
    echo "SKIP  LLVM backend parity (clang not found)"
fi

printf '\n%d passed, %d failed\n' "$PASS" "$FAIL"
[[ $FAIL -eq 0 ]]
