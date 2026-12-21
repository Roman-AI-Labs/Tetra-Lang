/* ============================================================================
 * tetrakernel.h — TetraKernel Versioned C ABI
 *
 * Versioned, minimal public header for TetraKernel: a research-grade,
 * opt-in, user-space Linux performance & IPC layer companion to Tetra-Lang.
 *
 * HARD SAFETY INVARIANTS (never violate):
 *   1. NEVER modify /etc/ld.so.preload, /etc/ld.so.conf*, system bins.
 *   2. NEVER inject into sudo, su, apt, dpkg, ssh, sshd, systemd.
 *   3. Every hook MUST honour instant kill-switch:
 *      TK_DISABLE=1 || TK_ENABLE=0 -> fall back to stock immediately.
 *      On any error, misalignment, unsupported size, or failed dlsym,
 *      fall back cleanly. No crashes, no partial state.
 *   4. No C++ exceptions / Rust panics across extern "C" FFI.
 *   5. Do NOT break existing Uncensored-AI-Studio / ollama functionality.
 *      All changes gated behind flags, fully reversible.
 *   6. Keep public ABI stable and versioned.
 *
 * License: MIT (see LICENSE in project root)
 * ============================================================================
 */
#ifndef TETRAKERNEL_H
#define TETRAKERNEL_H

#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ============================================================================
 * Version macros
 * ============================================================================ */
#define TK_VERSION_MAJOR 0
#define TK_VERSION_MINOR 1
#define TK_VERSION_PATCH 0

#define TK_VERSION_STR  "0.1.0"

/* ============================================================================
 * Kill-switch macros
 *
 * Honour at every public entry point:
 *   if (TK_DISABLED()) return fallback;
 * ============================================================================ */

#define TK_DISABLED()   tk_is_disabled()

#define TK_RET_IF_DISABLED(retval) \
    do { if (tk_is_disabled()) return (retval); } while (0)

/* ============================================================================
 * Error codes
 *
 * All TetraKernel functions return int32_t. Negative = error, >= 0 = success.
 * ============================================================================ */
typedef int32_t tk_error_t;

#define TK_OK            (0)

#define TK_ERR_GENERIC   (-1)
#define TK_ERR_NOMEM     (-2)
#define TK_ERR_INVAL     (-3)
#define TK_ERR_AGAIN     (-4)
#define TK_ERR_BUSY      (-5)
#define TK_ERR_EXISTS    (-6)
#define TK_ERR_NOTFOUND  (-7)
#define TK_ERR_PERM      (-8)
#define TK_ERR_MISALIGN  (-9)
#define TK_ERR_RANGE     (-10)
#define TK_ERR_NOSYS     (-11)
#define TK_ERR_CORRUPT   (-12)
#define TK_ERR_AGAIN_FULL (-13)

/* ============================================================================
 * Phase tags
 *
 * Small integer IDs aligned with Tetra-Lang's phase model.
 * Phase 0 = base / "3D-observable" projection.
 * Phases 1-255 available for user assignment.
 * ============================================================================ */
#define TK_PHASE_0       UINT64_C(0)
#define TK_PHASE_MIN     UINT64_C(1)
#define TK_PHASE_MAX     UINT64_C(255)

/* ============================================================================
 * Configuration limits
 * ============================================================================ */
#define TK_RING_MIN_CAPACITY   64
#define TK_RING_MAX_CAPACITY   (1024 * 1024)
#define TK_MEMO_MAX_BYTES      (256UL * 1024 * 1024)

/* ============================================================================
 * Ring-buffer (zero-copy /dev/shm channel)
 *
 * Layout (shared memory):
 *   [ tk_ring_header | slots[capacity] ]
 *
 * All multi-byte fields in native byte order.
 * Magic + version enable attach-time validation.
 * ============================================================================ */

#define TK_RING_MAGIC    UINT64_C(0x5452494E472D3444)

typedef struct tk_ring_header {
    uint64_t magic;
    uint64_t version;
    volatile uint64_t head;
    volatile uint64_t tail;
    uint64_t capacity;
    uint64_t slot_size;
    uint64_t flags;
    char     name[64];
    uint8_t  _reserved[128];
} tk_ring_header_t;

#define TK_RING_F_NONE      UINT64_C(0)
#define TK_RING_F_WRITABLE  UINT64_C(1)
#define TK_RING_F_READABLE  UINT64_C(2)
#define TK_RING_F_PERSIST   UINT64_C(4)

#define TK_RING_HEADER_SIZE (sizeof(tk_ring_header_t))

/* ============================================================================
 * Telemetry structs
 * ============================================================================ */

typedef struct tk_arena_telemetry {
    uint64_t arena_alloc_count;
    uint64_t arena_free_count;
    uint64_t arena_bytes_used;
    uint64_t arena_fallback_count;
    uint64_t arena_oversize_count;
} tk_arena_telemetry_t;

typedef struct tk_ring_telemetry {
    uint64_t ring_push_count;
    uint64_t ring_pop_count;
    uint64_t ring_full_count;
    uint64_t ring_empty_count;
    uint64_t ring_corrupt_count;
} tk_ring_telemetry_t;

typedef struct tk_memo_telemetry {
    uint64_t memo_lookups;
    uint64_t memo_hits;
    uint64_t memo_misses;
    uint64_t memo_evictions;
    uint64_t memo_bytes_cached;
} tk_memo_telemetry_t;

typedef struct tk_telemetry_snapshot {
    uint64_t             wall_ms;
    tk_arena_telemetry_t arena;
    tk_ring_telemetry_t  ring;
    tk_memo_telemetry_t  memo;
} tk_telemetry_snapshot_t;

/* ============================================================================
 * Kill-switch helper (inline, header-only for test consumers)
 * ============================================================================ */

static inline bool tk_is_disabled(void) {
    extern char *getenv(const char *);
    const char *disable = getenv("TK_DISABLE");
    if (disable != NULL && disable[0] == '1' && disable[1] == '\0')
        return true;
    const char *enable = getenv("TK_ENABLE");
    if (enable != NULL && enable[0] == '0' && enable[1] == '\0')
        return true;
    return false;
}

/* ============================================================================
 * Public API declarations (implemented in src/tetrakernel.c)
 * ============================================================================ */

tk_error_t tk_arena_init(uint64_t phase_id, size_t capacity);
tk_error_t tk_arena_fini(uint64_t phase_id);
tk_error_t tk_arena_telemetry(tk_arena_telemetry_t *out);

tk_error_t tk_ring_create(const char *name, uint64_t capacity, uint64_t slot_size,
                          uint64_t flags, tk_ring_header_t **out);
tk_error_t tk_ring_attach(const char *name, uint64_t flags, tk_ring_header_t **out);
tk_error_t tk_ring_detach(tk_ring_header_t *ring);
tk_error_t tk_ring_push(tk_ring_header_t *ring, const void *data);
tk_error_t tk_ring_pop(tk_ring_header_t *ring, void *data);
tk_error_t tk_ring_telemetry(tk_ring_header_t *ring, tk_ring_telemetry_t *out);

void tk_memo_set_enabled(bool enabled);
tk_error_t tk_memo_lookup(uint64_t key_hash, const void **data, size_t *size);
tk_error_t tk_memo_store(uint64_t key_hash, const void *data, size_t size);
tk_error_t tk_memo_clear(void);
tk_error_t tk_memo_telemetry(tk_memo_telemetry_t *out);

tk_error_t tk_coalesce_flush(void);
tk_error_t tk_coalesce_write(uint64_t tag, const void *data, size_t size);

void tk_batch_copy(void *dst, const void *src, size_t count);
tk_error_t tk_batch_xor_transform(void *data, size_t count, uint64_t key);
int tk_has_avx2(void);

tk_error_t tk_telemetry_snapshot(tk_telemetry_snapshot_t *out);

const char *tk_version(void);
void tk_version_tuple(int *major, int *minor, int *patch);

#ifdef __cplusplus
}
#endif

#endif /* TETRAKERNEL_H */
