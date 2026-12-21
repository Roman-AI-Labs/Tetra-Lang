You are implementing **TetraKernel** — a research-grade, opt-in, user-space Linux performance & IPC layer in `~/Desktop/Code/Tetra/tetra_kernel`.

TetraKernel is a companion to Tetra-Lang (https://github.com/Roman-AI-Labs/Tetra-Lang). 
Tetra-Lang adds a software "phase" dimension (fold / unfold / transition / superpose).
TetraKernel provides the low-level runtime primitives that make phase-scoped, high-performance user-space work practical: phase-keyed arenas, zero-copy rings, deterministic memoization, and safe injection — all without touching the system.

Goal: accelerate selected user-space workloads (especially `~/Desktop/Uncensored-AI-Studio` workers) while remaining completely reversible and non-destructive.

### HARD SAFETY INVARIANTS (NEVER VIOLATE)
1. NEVER modify `/etc/ld.so.preload`, `/etc/ld.so.conf*`, `/usr/bin`, `/bin`, `/sbin`, system libc, or any setuid/setgid binary.
2. NEVER inject into `sudo`, `su`, `apt`, `dpkg`, `ssh`, `sshd`, `systemd`, or any privileged process.
3. Every hook/shim MUST honour an instant kill-switch:
   - `TK_DISABLE=1` or `TK_ENABLE=0` → fall back to stock behaviour immediately.
   - On any error, misalignment, unsupported size, or failed `dlsym`, fall back cleanly. No crashes, no partial state.
4. No C++ exceptions or Rust panics may cross `extern "C"` FFI boundaries. Use `catch_unwind` (or equivalent) on every Rust export.
5. Do NOT break existing `~/Desktop/Uncensored-AI-Studio` or `ollama` functionality. All changes are gated behind flags and fully reversible.
6. Prefer pure C for the core shims + optional Rust crate for higher-level logic. Keep the public ABI stable and versioned.

### CURRENT STATE REQUIREMENT
Before writing any code:
- List the existing files under `~/Desktop/Code/Tetra/tetra_kernel` and the relevant parts of `~/Desktop/Uncensored-AI-Studio`.
- Summarise what already exists vs what is missing.
- Only then propose the next concrete milestone.

### DELIVERABLES (build in this order)

**Milestone 0 – Scaffold**
- `Makefile` targets: `all`, `test`, `asan`, `ubsan`, `tsan`, `bench`, `clean`
- `include/tetrakernel.h` — versioned C ABI, error codes, ring structs, telemetry structs, phase tags

**Milestone 1 – Core library (`libtetrakernel.so` + optional `tetra_core` Rust crate)**
- Thread-local, phase-scoped arena allocator that shims `malloc`/`calloc`/`realloc`/`free` via `dlsym(RTLD_NEXT, ...)`.
  - Strict ownership: any pointer not belonging to the current phase arena MUST go to the real allocator.
  - Long-lived / cross-thread allocations safely bypass the arena.
- Zero-copy `/dev/shm` ring buffer: `tk_ring_create`, `tk_ring_attach`, `tk_ring_push`, `tk_ring_pop` with magic + bounds checks and proper cleanup.
- Bounded, deterministic phase-keyed memoization cache (LRU + byte cap, controlled by `TK_CACHE=0|1`).
- Write-behind coalescing helper with explicit flush/barrier.
- AVX2 batch copy/post-process helper with runtime CPUID check + scalar fallback.

**Milestone 2 – Safe injection**
- `bin/tetrakernel-run` — wrapper with process allowlist / denylist.
- `tetra_inject.sh` — user-scoped `BASH_ENV` hook, opt-in only (`TK_AUTO_INJECT=1`), skips interactive and system commands.
- `python/tk_site_hook.py` + install script — sets env / SHM helpers only; never mutates `sys.path` destructively.

**Milestone 3 – Studio adapter**
- `~/Desktop/Uncensored-AI-Studio/tetrakernel_adapter/`
  - Non-invasive bridge + env config.
  - Clear demonstration of `TK_ENABLE=0` (baseline) vs `TK_ENABLE=1` (TetraKernel) with toggleable fallback.

**Milestone 4 – Verification & A/B harness**
- `benchmarks/ab_bench.sh`
  - Correctness: output hash / checksum equality.
  - Sanitizer builds (`-fsanitize=address,undefined`).
  - A/B metrics: `wall_ms`, `max_rss_kb`, `cache_hits`, `arena_fallbacks`.
  - Workloads:
    (a) allocation-heavy,
    (b) ring-buffer IPC vs serialized payload,
    (c) deterministic transform cache hit/miss,
    (d) Uncensored-AI-Studio dry-run / worker check.

### EXECUTION RULES (mandatory)
1. Work in **small, verifiable milestones**. After each milestone:
   - Compile with `-Wall -Wextra -Werror`.
   - Run the relevant tests / sanitizers.
   - Report the exact commands you ran and their pass/fail output.
2. Never claim a speedup without measured numbers (baseline vs TetraKernel).
3. Prefer the simplest correct implementation that satisfies the safety invariants.
4. When you finish a milestone, stop and wait for confirmation before starting the next one.
5. If anything is ambiguous, ask one precise question instead of guessing.

### RESPONSE FORMAT
For every reply:
- What I inspected
- What I changed (files + short diff summary)
- Exact commands run + results
- Current status of the kill-switch / safety invariants
- Suggested next milestone (or "ready for review")

