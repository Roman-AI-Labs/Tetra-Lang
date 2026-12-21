/* ============================================================================
 * ben_harness.h — TetraKernel benchmark harness header
 *
 * Provides portable wall-clock timing, RSS measurement, telemetry helpers,
 * and formatted result printing for all M4 A/B benchmark workloads.
 *
 * Usage:
 *   #include "ben_harness.h"
 *   int main(void) {
 *       ben_harness_t h;
 *       BEN_START(&h);
 *       // ... workload ...
 *       BEN_STOP(&h);
 *       ben_report(stdout, "my_workload", &h);
 *       return 0;
 *   }
 * ============================================================================ */
#ifndef BEN_HARNESS_H
#define BEN_HARNESS_H

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <time.h>
#include <sys/resource.h>
#include <sys/time.h>
#include <unistd.h>

#include "tetrakernel.h"

#ifdef __cplusplus
extern "C" {
#endif

/* ------------------------------------------------------------------ 
 * Timing / RSS state
 * ------------------------------------------------------------------ */
typedef struct {
    struct timespec t0;
    struct timespec t1;
    long            peak_rss_kb;        /* tracked during run */
    long            final_rss_kb;       /* at stop */
    uint64_t        arena_fallbacks;    /* from telemetry */
    uint64_t        memo_hits;
    uint64_t        memo_misses;
    uint64_t        ring_push_count;
    uint64_t        ring_pop_count;
} ben_harness_t;

/* ------------------------------------------------------------------ 
 * Start: record begin time + snapshot current RSS
 * ------------------------------------------------------------------ */
static inline void ben_start(ben_harness_t *h) {
    memset(h, 0, sizeof(*h));
    clock_gettime(CLOCK_MONOTONIC, &h->t0);
}

/* ------------------------------------------------------------------ 
 * Stop: record end time, capture RSS + telemetry
 * ------------------------------------------------------------------ */
static inline void ben_stop(ben_harness_t *h) {
    clock_gettime(CLOCK_MONOTONIC, &h->t1);

    struct rusage ru;
    if (getrusage(RUSAGE_SELF, &ru) == 0) {
        h->final_rss_kb = (long)ru.ru_maxrss;
        h->peak_rss_kb  = (long)ru.ru_maxrss;
    }

    /* Telemetry snapshot */
    tk_telemetry_snapshot_t snap;
    if (tk_telemetry_snapshot(&snap) == TK_OK) {
        h->arena_fallbacks = snap.arena.arena_fallback_count;
        h->memo_hits       = snap.memo.memo_hits;
        h->memo_misses     = snap.memo.memo_misses;
        h->ring_push_count = snap.ring.ring_push_count;
        h->ring_pop_count  = snap.ring.ring_pop_count;
    }
}

/* ------------------------------------------------------------------ 
 * Elapsed wall time in milliseconds
 * ------------------------------------------------------------------ */
static inline double ben_elapsed_ms(ben_harness_t *h) {
    double sec  = (double)(h->t1.tv_sec  - h->t0.tv_sec);
    double nsec = (double)(h->t1.tv_nsec - h->t0.tv_nsec);
    return sec * 1000.0 + nsec / 1.0e6;
}

/* ------------------------------------------------------------------ 
 * Print formatted A/B-compatible result
 * ------------------------------------------------------------------ */
static inline void ben_report(FILE *fp, const char *label, ben_harness_t *h) {
    double ms = ben_elapsed_ms(h);
    fprintf(fp, "%-30s  %10.3f ms  %8ld KB  %8lu fallbacks  %8lu hits  %8lu misses\n",
            label, ms, h->peak_rss_kb,
            (unsigned long)h->arena_fallbacks,
            (unsigned long)h->memo_hits,
            (unsigned long)h->memo_misses);
}

/* ------------------------------------------------------------------ 
 * Print a CSV line (machine-parseable)
 * ------------------------------------------------------------------ */
static inline void ben_report_csv(FILE *fp, const char *label, ben_harness_t *h) {
    double ms = ben_elapsed_ms(h);
    fprintf(fp, "%s,%.3f,%ld,%lu,%lu,%lu,%lu,%lu\n",
            label, ms, h->peak_rss_kb,
            (unsigned long)h->arena_fallbacks,
            (unsigned long)h->memo_hits,
            (unsigned long)h->memo_misses,
            (unsigned long)h->ring_push_count,
            (unsigned long)h->ring_pop_count);
}

#ifdef __cplusplus
}
#endif

#endif /* BEN_HARNESS_H */