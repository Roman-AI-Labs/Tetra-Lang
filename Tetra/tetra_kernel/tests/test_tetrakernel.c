#define _POSIX_C_SOURCE 200809L
/* ============================================================================
 * test_tetrakernel.c — TetraKernel Milestone 1 test suite
 *
 * Verifies real implementations of:
 *   - Arena allocator (init/fini/telemetry, phase 0 bypass)
 *   - Ring buffer (create/attach/push/pop/detach/destroy)
 *   - Memoization cache (store/lookup/clear, TK_CACHE gating)
 *   - Write-behind coalescer
 *   - AVX2 batch operations (with runtime dispatch)
 *   - Kill-switch on every entry point
 * ============================================================================ */

#include "tetrakernel.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <assert.h>
#include <unistd.h>
#include <sys/stat.h>
#include <sys/mman.h>
#include <fcntl.h>

static int failures = 0;

#define TEST(cond, msg) do { \
    if (!(cond)) { \
        fprintf(stderr, "FAIL: %s\n", msg); \
        failures++; \
    } else { \
        printf("PASS: %s\n", msg); \
    } \
} while (0)

/* ── Version ─────────────────────────────────────────────── */
static void test_version(void) {
    TEST(TK_VERSION_MAJOR == 0, "TK_VERSION_MAJOR == 0");
    TEST(TK_VERSION_MINOR == 1, "TK_VERSION_MINOR == 1");
    TEST(TK_VERSION_PATCH == 0, "TK_VERSION_PATCH == 0");

    const char *v = tk_version();
    TEST(v != NULL, "tk_version returns non-NULL");
    TEST(strcmp(v, TK_VERSION_STR) == 0, "tk_version matches TK_VERSION_STR");

    int major = -1, minor = -1, patch = -1;
    tk_version_tuple(&major, &minor, &patch);
    TEST(major == 0, "version_tuple major == 0");
    TEST(minor == 1, "version_tuple minor == 1");
    TEST(patch == 0, "version_tuple patch == 0");

    tk_version_tuple(NULL, NULL, NULL);
    TEST(1, "version_tuple NULL-safe");
}

/* ── Kill-switch boolean logic ───────────────────────────── */
static void test_kill_switch_disabled(void) {
    unsetenv("TK_DISABLE");
    unsetenv("TK_ENABLE");
    TEST(!tk_is_disabled(), "tk_is_disabled false by default");

    setenv("TK_DISABLE", "1", 1);
    TEST(tk_is_disabled(), "tk_is_disabled true with TK_DISABLE=1");

    setenv("TK_DISABLE", "0", 1);
    TEST(!tk_is_disabled(), "tk_is_disabled false with TK_DISABLE=0");

    unsetenv("TK_DISABLE");
    setenv("TK_ENABLE", "0", 1);
    TEST(tk_is_disabled(), "tk_is_disabled true with TK_ENABLE=0");

    setenv("TK_ENABLE", "1", 1);
    TEST(!tk_is_disabled(), "tk_is_disabled false with TK_ENABLE=1");

    unsetenv("TK_DISABLE");
    unsetenv("TK_ENABLE");
}

/* ── Arena allocator (real) ──────────────────────────────── */
static void test_arena(void) {
    tk_error_t rc;

    /* Phase 0 always succeeds (system heap) */
    rc = tk_arena_init(TK_PHASE_0, 0);
    TEST(rc == TK_OK, "arena_init phase 0 always OK");
    rc = tk_arena_fini(TK_PHASE_0);
    TEST(rc == TK_OK, "arena_fini phase 0 always OK");

    /* Create a real phase arena */
    rc = tk_arena_init(1, 0); /* default size */
    TEST(rc == TK_OK, "arena_init phase 1 OK");

    /* Duplicate init on same phase fails */
    rc = tk_arena_init(1, 4096);
    TEST(rc == TK_ERR_EXISTS, "arena_init duplicate returns TK_ERR_EXISTS");

    /* Create another phase */
    rc = tk_arena_init(2, 128 * 1024);
    TEST(rc == TK_OK, "arena_init phase 2 OK");

    /* Telemetry */
    tk_arena_telemetry_t at;
    memset(&at, 0xFF, sizeof(at));
    rc = tk_arena_telemetry(&at);
    TEST(rc == TK_OK, "arena_telemetry returns TK_OK");
    TEST(at.arena_alloc_count == 0, "arena_telemetry alloc_count zero (no allocs yet)");

    /* NULL safety */
    rc = tk_arena_telemetry(NULL);
    TEST(rc == TK_ERR_INVAL, "arena_telemetry(NULL) returns TK_ERR_INVAL");

    /* Clean up */
    rc = tk_arena_fini(1);
    TEST(rc == TK_OK, "arena_fini phase 1 OK");
    rc = tk_arena_fini(2);
    TEST(rc == TK_OK, "arena_fini phase 2 OK");

    /* Double fini fails */
    rc = tk_arena_fini(1);
    TEST(rc == TK_ERR_NOTFOUND, "arena_fini missing phase returns TK_ERR_NOTFOUND");
}

/* ── Ring buffer (real, /dev/shm) ────────────────────────── */
static void test_ring(void) {
    tk_error_t rc;
    tk_ring_header_t *ring = NULL;

    /* Create ring */
    rc = tk_ring_create("test_m1_ring", 64, 256, TK_RING_F_NONE, &ring);
    TEST(rc == TK_OK, "ring_create succeeds");
    TEST(ring != NULL, "ring_create returns non-NULL header");
    TEST(ring->magic == TK_RING_MAGIC, "ring_create sets magic");
    TEST(ring->capacity == 64, "ring_create sets capacity");
    TEST(ring->slot_size == 256, "ring_create sets slot_size");

    /* Push some data */
    uint8_t send_buf[256];
    memset(send_buf, 0xAB, sizeof(send_buf));
    send_buf[0] = 0xDE;
    send_buf[255] = 0xAD;

    rc = tk_ring_push(ring, send_buf);
    TEST(rc == TK_OK, "ring_push succeeds");

    /* Try to attach from same process (ring already exists) */
    tk_ring_header_t *ring2 = NULL;
    rc = tk_ring_attach("test_m1_ring", TK_RING_F_READABLE, &ring2);
    TEST(rc == TK_OK, "ring_attach succeeds on existing ring");
    TEST(ring2 != NULL, "ring_attach returns non-NULL");
    TEST(ring2 != ring, "ring_attach has different virtual address");

    /* Pop from attached ring */
    uint8_t recv_buf[256];
    rc = tk_ring_pop(ring2, recv_buf);
    TEST(rc == TK_OK, "ring_pop succeeds");
    TEST(recv_buf[0] == 0xDE, "ring_pop data[0] matches");
    TEST(recv_buf[255] == 0xAD, "ring_pop data[255] matches");

    /* Pop on empty returns TK_ERR_AGAIN */
    rc = tk_ring_pop(ring2, recv_buf);
    TEST(rc == TK_ERR_AGAIN, "ring_pop empty returns TK_ERR_AGAIN");

    /* Fill to capacity */
    for (uint64_t i = 0; i < 64; i++) {
        send_buf[0] = (uint8_t)i;
        rc = tk_ring_push(ring, send_buf);
        TEST(rc == TK_OK, "ring_push fill slot");
    }

    /* Push on full returns TK_ERR_AGAIN_FULL */
    rc = tk_ring_push(ring, send_buf);
    TEST(rc == TK_ERR_AGAIN_FULL, "ring_push full returns TK_ERR_AGAIN_FULL");

    /* Drain */
    for (uint64_t i = 0; i < 64; i++) {
        rc = tk_ring_pop(ring2, recv_buf);
        TEST(rc == TK_OK, "ring_pop drain slot");
        TEST(recv_buf[0] == (uint8_t)i, "ring_pop drain data matches");
    }

    /* Telemetry */
    tk_ring_telemetry_t rt;
    rc = tk_ring_telemetry(ring, &rt);
    TEST(rc == TK_OK, "ring_telemetry returns TK_OK");
    TEST(rt.ring_push_count >= 65, "ring_telemetry push count reasonable");

    rc = tk_ring_telemetry(NULL, NULL);
    TEST(rc == TK_ERR_INVAL, "ring_telemetry(NULL, NULL) returns TK_ERR_INVAL");

    /* Invalid args */
    rc = tk_ring_push(NULL, send_buf);
    TEST(rc == TK_ERR_INVAL, "ring_push(NULL) returns TK_ERR_INVAL");
    rc = tk_ring_push(ring, NULL);
    TEST(rc == TK_ERR_INVAL, "ring_push(data=NULL) returns TK_ERR_INVAL");
    rc = tk_ring_pop(NULL, recv_buf);
    TEST(rc == TK_ERR_INVAL, "ring_pop(NULL) returns TK_ERR_INVAL");
    rc = tk_ring_pop(ring, NULL);
    TEST(rc == TK_ERR_INVAL, "ring_pop(data=NULL) returns TK_ERR_INVAL");

    /* Detach second handle, detach first */
    rc = tk_ring_detach(ring2);
    TEST(rc == TK_OK, "ring_detach ring2 OK");

    rc = tk_ring_detach(ring);
    TEST(rc == TK_OK, "ring_detach ring OK");

    /* Detach twice fails */
    rc = tk_ring_detach(ring);
    TEST(rc == TK_ERR_NOTFOUND, "ring_detach twice returns TK_ERR_NOTFOUND");

    /* Ring create with bad name */
    rc = tk_ring_create("bad/path", 64, 32, TK_RING_F_NONE, &ring);
    TEST(rc == TK_ERR_INVAL, "ring_create with slash returns TK_ERR_INVAL");

    /* Attach non-existent */
    rc = tk_ring_attach("nonexistent_ring_m1", 0, &ring);
    TEST(rc != TK_OK, "ring_attach non-existent fails");

    /* Ring create with out-of-range capacity */
    rc = tk_ring_create("toosmall", 1, 32, TK_RING_F_NONE, &ring);
    TEST(rc == TK_ERR_RANGE, "ring_create capacity too small returns TK_ERR_RANGE");

    /* Detach NULL */
    rc = tk_ring_detach(NULL);
    TEST(rc == TK_ERR_INVAL, "ring_detach(NULL) returns TK_ERR_INVAL");
}

/* ── Memoization cache (real, LRU + byte cap) ────────────── */
static void test_memo(void) {
    tk_error_t rc;

    /* Enable cache */
    tk_memo_set_enabled(true);

    /* Lookup miss */
    const void *mdata = NULL;
    size_t msize = 0;
    rc = tk_memo_lookup(42, &mdata, &msize);
    TEST(rc == TK_ERR_NOTFOUND, "memo_lookup miss returns TK_ERR_NOTFOUND");

    /* Store and lookup */
    const char *val = "tetrakernel_value";
    rc = tk_memo_store(42, val, strlen(val) + 1);
    TEST(rc == TK_OK, "memo_store succeeds");

    rc = tk_memo_lookup(42, &mdata, &msize);
    TEST(rc == TK_OK, "memo_lookup hit returns TK_OK");
    TEST(msize == strlen(val) + 1, "memo_lookup returns correct size");
    TEST(strcmp((const char *)mdata, val) == 0, "memo_lookup returns correct data");

    /* Different key still misses */
    rc = tk_memo_lookup(99, &mdata, &msize);
    TEST(rc == TK_ERR_NOTFOUND, "memo_lookup different key miss");

    /* Store another entry */
    const char *val2 = "another_key";
    rc = tk_memo_store(99, val2, strlen(val2) + 1);
    TEST(rc == TK_OK, "memo_store second key succeeds");

    /* First key still retrievable */
    rc = tk_memo_lookup(42, &mdata, &msize);
    TEST(rc == TK_OK, "memo_lookup first key still hit");

    /* Telemetry */
    tk_memo_telemetry_t mt;
    rc = tk_memo_telemetry(&mt);
    TEST(rc == TK_OK, "memo_telemetry returns TK_OK");
    TEST(mt.memo_hits > 0, "memo_telemetry has hits");
    TEST(mt.memo_bytes_cached > 0, "memo_telemetry has bytes");

    /* Clear */
    rc = tk_memo_clear();
    TEST(rc == TK_OK, "memo_clear succeeds");

    /* After clear, lookup misses */
    rc = tk_memo_lookup(42, &mdata, &msize);
    TEST(rc == TK_ERR_NOTFOUND, "memo_lookup miss after clear");

    /* Disable and verify pass-through */
    tk_memo_set_enabled(false);
    rc = tk_memo_store(42, val, 5);
    TEST(rc == TK_OK, "memo_store with cache disabled returns OK");
    rc = tk_memo_lookup(42, &mdata, &msize);
    TEST(rc == TK_ERR_NOTFOUND, "memo_lookup miss when cache disabled");
    tk_memo_set_enabled(true);

    /* Invalid args */
    rc = tk_memo_store(0, NULL, 10);
    TEST(rc == TK_ERR_INVAL, "memo_store(data=NULL) returns TK_ERR_INVAL");
    rc = tk_memo_store(0, val, 0);
    TEST(rc == TK_ERR_INVAL, "memo_store(size=0) returns TK_ERR_INVAL");
}
/* ── Coalescer ───────────────────────────────────────────── */
static void test_coalesce(void) {
    tk_error_t rc;

    /* Write NULL */
    rc = tk_coalesce_write(0, NULL, 10);
    TEST(rc == TK_ERR_INVAL, "coalesce_write(NULL) returns TK_ERR_INVAL");

    /* Write zero-size */
    rc = tk_coalesce_write(0, "x", 0);
    TEST(rc == TK_ERR_INVAL, "coalesce_write(size=0) returns TK_ERR_INVAL");

    /*
     * Write valid data (fd == -1 so it buffers only, no actual write).
     * This is safe and tests the buffering path.
     */
    rc = tk_coalesce_write(0, "hello", 5);
    TEST(rc == TK_OK, "coalesce_write succeeds (buffered)");

    /* Flush (fd is -1 but function is safe) */
    rc = tk_coalesce_flush();
    TEST(rc == TK_OK, "coalesce_flush succeeds");
}

/* ── AVX2 batch operations ───────────────────────────────── */
static void test_avx2(void) {
    int has = tk_has_avx2();
    TEST(has == 0 || has == 1, "tk_has_avx2 returns 0 or 1");
}

static void test_batch_helpers(void) {
    /* Large buffer to trigger AVX2 path when available */
    unsigned char src[256];
    unsigned char dst[256];
    for (int i = 0; i < 256; i++) src[i] = (unsigned char)i;

    memset(dst, 0, sizeof(dst));
    tk_batch_copy(dst, src, 256);
    TEST(memcmp(src, dst, 256) == 0, "tk_batch_copy large matches src");

    /* Small copy */
    unsigned char s16[16] = {0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15};
    unsigned char d16[16] = {0};
    tk_batch_copy(d16, s16, 16);
    TEST(memcmp(s16, d16, 16) == 0, "tk_batch_copy 16-byte matches src");

    /* NULL safety */
    tk_batch_copy(NULL, src, 16);
    tk_batch_copy(dst, NULL, 16);
    tk_batch_copy(dst, src, 0);
    TEST(1, "tk_batch_copy NULL/zero-safe");

    /* XOR transform - small */
    unsigned char data[4] = {1, 2, 3, 4};
    tk_error_t rc = tk_batch_xor_transform(data, 4, 0x1234);
    TEST(rc == TK_OK, "tk_batch_xor_transform succeeds");
    TEST(data[0] == (unsigned char)(1 ^ 0x34), "xor transform byte 0 correct");

    /* XOR transform - large (exercises AVX2 path) */
    unsigned char large[256];
    memset(large, 0x55, sizeof(large));
    rc = tk_batch_xor_transform(large, 256, 0x5555555555555555ULL);
    TEST(rc == TK_OK, "tk_batch_xor large succeeds");
    /* 0x55 ^ 0x55 = 0x00 */
    int all_zero = 1;
    for (int i = 0; i < 256; i++) {
        if (large[i] != 0) { all_zero = 0; break; }
    }
    TEST(all_zero, "tk_batch_xor 0x55^0x55 = 0");

    /* XOR NULL */
    rc = tk_batch_xor_transform(NULL, 4, 0);
    TEST(rc == TK_ERR_INVAL, "tk_batch_xor(NULL) returns TK_ERR_INVAL");

    /* XOR zero-length */
    rc = tk_batch_xor_transform(data, 0, 0);
    TEST(rc == TK_OK, "tk_batch_xor(count=0) returns TK_OK");
}

/* ── Kill-switch affects real implementations ────────────── */
static void test_kill_switch_affects_apis(void) {
    setenv("TK_DISABLE", "1", 1);

    tk_error_t rc;
    rc = tk_arena_init(7, 4096);
    TEST(rc == TK_OK, "arena_init returns TK_OK when disabled");

    tk_ring_header_t *ring = NULL;
    rc = tk_ring_create("disabled_test", 64, 32, TK_RING_F_NONE, &ring);
    TEST(rc == TK_ERR_PERM, "ring_create returns TK_ERR_PERM when disabled");

    tk_arena_telemetry_t at;
    rc = tk_arena_telemetry(&at);
    TEST(rc == TK_ERR_PERM, "arena_telemetry returns TK_ERR_PERM when disabled");

    rc = tk_memo_lookup(1, NULL, NULL);
    TEST(rc == TK_ERR_PERM, "memo_lookup returns TK_ERR_PERM when disabled");

    unsetenv("TK_DISABLE");
}

/* ── Telemetry snapshot ──────────────────────────────────── */
static void test_telemetry(void) {
    tk_error_t rc;
    tk_telemetry_snapshot_t snap;

    memset(&snap, 0xFF, sizeof(snap));
    rc = tk_telemetry_snapshot(&snap);
    TEST(rc == TK_OK, "telemetry_snapshot returns TK_OK");
    TEST(snap.wall_ms > 0, "telemetry_snapshot wall_ms set");
    /* Arena counters: 0 after test_arena cleaned up */
    TEST(snap.arena.arena_alloc_count == 0, "telemetry arena allocs zeroed");

    rc = tk_telemetry_snapshot(NULL);
    TEST(rc == TK_ERR_INVAL, "telemetry_snapshot(NULL) returns TK_ERR_INVAL");
}

int main(void) {
    printf("=== TetraKernel v%s Milestone 1 test ===\n", tk_version());

    test_version();
    test_kill_switch_disabled();
    test_arena();
    test_ring();
    test_memo();
    test_coalesce();
    test_avx2();
    test_batch_helpers();
    test_kill_switch_affects_apis();
    test_telemetry();

    printf("\n=== Results: %d failures ===\n", failures);
    return failures > 0 ? 1 : 0;
}
