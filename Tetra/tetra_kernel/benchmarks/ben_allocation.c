/* ============================================================================
 * ben_allocation.c — Allocation-heavy benchmark (M4 workload a)
 *
 * Exercises mallocs, callocs, reallocs, and frees across multiple patterns:
 *   1. Many small allocations  (16-128 bytes)     — arena-friendly
 *   2. Mixed medium allocations (256-4096 bytes)   — mixed arena/system
 *   3. Large allocations       (> 128KB)            — bypass arena (oversize)
 *   4. Allocate-free ping-pong                      — stress arena reuse
 *
 * Reports: wall_ms, max_rss_kb, arena_fallbacks
 * ============================================================================ */

#define _POSIX_C_SOURCE 200809L
#include "ben_harness.h"
#include <stdlib.h>

/* Number of iterations per phase */
#define N_SMALL    500000
#define N_MEDIUM    50000
#define N_LARGE       500
#define N_PINGPONG  10000

static double do_small_allocations(void) {
    double total = 0.0;
    for (int i = 0; i < N_SMALL; i++) {
        size_t sz = (size_t)((i % 7 + 1) * 16);          /* 16, 32, 48, ..., 112 */
        void *p = malloc(sz);
        if (p) {
            /* Touch each page to force RSS */
            volatile char *cp = (volatile char *)p;
            cp[0] = (char)i;
            if (sz > 64) cp[sz - 1] = (char)(i >> 8);
            total += (double)(uintptr_t)p;
            free(p);
        }
    }
    return total;
}

static double do_medium_allocations(void) {
    double total = 0.0;
    for (int i = 0; i < N_MEDIUM; i++) {
        size_t sz = (size_t)((i % 8 + 1) * 512);         /* 512, 1024, ..., 4096 */
        void *p = malloc(sz);
        if (p) {
            memset(p, (int)(i & 0xFF), sz);
            total += (double)(uintptr_t)p;
            free(p);
        }
    }
    return total;
}

static double do_large_allocations(void) {
    double total = 0.0;
    for (int i = 0; i < N_LARGE; i++) {
        size_t sz = (size_t)((i % 3 + 1) * 256 * 1024);  /* 256K, 512K, 768K */
        void *p = malloc(sz);
        if (p) {
            memset(p, (int)(i & 0xFF), sz);
            total += (double)(uintptr_t)p;
            free(p);
        }
    }
    return total;
}

static double do_pingpong_allocations(void) {
    double total = 0.0;
    void *ptrs[128];
    for (int round = 0; round < N_PINGPONG; round++) {
        /* Allocate 128 small blocks */
        for (int j = 0; j < 128; j++) {
            ptrs[j] = malloc(64);
            if (ptrs[j]) {
                memset(ptrs[j], (int)(round + j), 64);
                total += (double)(uintptr_t)ptrs[j];
            }
        }
        /* Free 64, allocate 64 more (ping-pong) */
        for (int j = 0; j < 64; j++) {
            free(ptrs[j]);
            ptrs[j] = malloc(128);
            if (ptrs[j]) {
                memset(ptrs[j], (int)(round - j), 128);
                total += (double)(uintptr_t)ptrs[j];
            }
        }
        /* Free remaining */
        for (int j = 0; j < 128; j++) {
            free(ptrs[j]);
        }
    }
    return total;
}

int main(void) {
    printf("=== Allocation-heavy benchmark ===\n\n");

    /* Init a phase-1 arena (default 16MB) */
    tk_arena_init(1, 0);

    ben_harness_t h;
    ben_start(&h);

    volatile double sink1 = do_small_allocations();
    volatile double sink2 = do_medium_allocations();
    volatile double sink3 = do_large_allocations();
    volatile double sink4 = do_pingpong_allocations();
    volatile double total_sink = sink1 + sink2 + sink3 + sink4;

    ben_stop(&h);

    /* Cleanup */
    tk_arena_fini(1);

    printf("Workload: %d small + %d medium + %d large + %d ping-pong iters\n",
           N_SMALL, N_MEDIUM, N_LARGE, N_PINGPONG);
    printf("Obfuscation (prevent dead-code elimination): %f\n", total_sink);
    ben_report(stdout, "allocation", &h);
    printf("\n");

    return 0;
}