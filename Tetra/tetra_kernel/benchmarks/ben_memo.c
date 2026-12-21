/* ============================================================================
 * ben_memo.c — Memoization cache benchmark (M4 workload c)
 *
 * Tests deterministic transform caching with configurable hit/miss ratio.
 * Uses up to 1024 unique keys; hit ratio controlled by repeating keys
 * in a predictable pattern.
 *
 * Phases:
 *   1. Cold cache — all misses (first access to N keys)
 *   2. Hot cache  — high hit rate (repeated lookups)
 *   3. Mixed      — 50/50 hit/miss with LRU eviction pressure
 *
 * Metrics: wall_ms, max_rss_kb, memo_hits, memo_misses, memo_evictions
 * ============================================================================ */

#define _POSIX_C_SOURCE 200809L
#include "ben_harness.h"
#include <stdlib.h>

#define N_COLD_KEYS   512
#define N_HOT_LOOPS   100
#define N_MIXED_ITERS 100000
#define VALUE_SIZE    1024

static unsigned char value_buf[VALUE_SIZE];

static uint64_t mix_key(uint64_t base, int iter) {
    return base ^ ((uint64_t)(unsigned)iter * 0x9E3779B97F4A7C15ULL);
}

static double bench_cold(void) {
    double total = 0.0;
    for (int i = 0; i < N_COLD_KEYS; i++) {
        uint64_t key = mix_key((uint64_t)(unsigned)i, 0);
        const void *data;
        size_t sz;
        if (tk_memo_lookup(key, &data, &sz) == TK_OK) {
            total += (double)(uintptr_t)data;
        } else {
            tk_memo_store(key, value_buf, VALUE_SIZE);
        }
    }
    return total;
}

static double bench_hot(void) {
    double total = 0.0;
    /* Use a small set of keys (64) repeated many times */
    for (int j = 0; j < N_HOT_LOOPS; j++) {
        for (int i = 0; i < 64; i++) {
            uint64_t key = (uint64_t)(0x1000u + (unsigned)i);
            const void *data;
            size_t sz;
            if (tk_memo_lookup(key, &data, &sz) == TK_OK) {
                total += (double)(uintptr_t)data;
            } else {
                tk_memo_store(key, value_buf, VALUE_SIZE);
            }
        }
    }
    return total;
}

static double bench_mixed(void) {
    double total = 0.0;
    for (int i = 0; i < N_MIXED_ITERS; i++) {
        /* Cycle through 256 keys, but only store 128 -> 50% hit rate */
        uint64_t key = (uint64_t)((unsigned)i & 0xFFu) * 0x9E3779B97F4A7C15ULL;
        if (i % 2 == 0) {
            /* Miss path: store with ever-changing keys -> eviction pressure */
            uint64_t evict_key = mix_key((uint64_t)((unsigned)i & 0x3FFu), i);
            tk_memo_store(evict_key, value_buf, VALUE_SIZE);
        } else {
            /* Lookup path */
            const void *data;
            size_t sz;
            if (tk_memo_lookup(key, &data, &sz) == TK_OK) {
                total += (double)(uintptr_t)data;
            }
        }
    }
    return total;
}

int main(void) {
    printf("=== Memoization cache benchmark ===\n\n");
    printf("Cold keys: %d, Hot loops: %dx64, Mixed iters: %d, value size: %d\n\n",
           N_COLD_KEYS, N_HOT_LOOPS, N_MIXED_ITERS, VALUE_SIZE);

    /* Pre-seed value buffer */
    for (int i = 0; i < VALUE_SIZE; i++)
        value_buf[i] = (unsigned char)((unsigned)i ^ 0x3Cu);

    /* Enable cache */
    tk_memo_set_enabled(true);

    /* Cold cache */
    printf("--- Cold cache (all misses) ---\n");
    ben_harness_t h_cold;
    ben_start(&h_cold);
    volatile double sink1 = bench_cold();
    ben_stop(&h_cold);
    ben_report(stdout, "memo_cold", &h_cold);

    /* Clear for fair hot test */
    tk_memo_clear();

    /* Pre-populate the hot set */
    for (int i = 0; i < 64; i++) {
        tk_memo_store((uint64_t)(0x1000u + (unsigned)i), value_buf, VALUE_SIZE);
    }

    /* Hot cache */
    printf("--- Hot cache (high hit rate) ---\n");
    ben_harness_t h_hot;
    ben_start(&h_hot);
    volatile double sink2 = bench_hot();
    ben_stop(&h_hot);
    ben_report(stdout, "memo_hot", &h_hot);

    /* Mixed */
    printf("--- Mixed (50/50 hit/miss + eviction pressure) ---\n");
    ben_harness_t h_mixed;
    ben_start(&h_mixed);
    volatile double sink3 = bench_mixed();
    ben_stop(&h_mixed);
    ben_report(stdout, "memo_mixed", &h_mixed);

    printf("\nObfuscation: %f %f %f\n", sink1, sink2, sink3);
    printf("\n");

    return 0;
}