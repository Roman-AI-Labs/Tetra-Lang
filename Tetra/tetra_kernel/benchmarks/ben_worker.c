/* ============================================================================
 * ben_worker.c — AI worker simulation benchmark (M4 workload d)
 *
 * Simulates an Uncensored-AI-Studio-style worker workload:
 *   - Arena-backed allocations for tensor-like buffers
 *   - Ring-buffer IPC for inter-layer communication
 *   - Memo cache for deterministic layer output caching
 *   - Batch XOR transform for data obfuscation/post-processing
 *   - Coalesced write-behind (to /dev/null) for logging simulation
 *
 * This is a "full-stack" benchmark exercising all TetraKernel subsystems
 * in a realistic pattern.
 *
 * Metrics: wall_ms, max_rss_kb, arena_fallbacks, memo_hits/misses
 * ============================================================================ */

#define _POSIX_C_SOURCE 200809L
#include "ben_harness.h"
#include <stdlib.h>

/* Simulated: 8 layers of a transformer-like model */
#define N_LAYERS        8
#define TENSOR_SIZE     (256 * 1024)    /* 256KB per tensor */
#define N_FORWARD_PASSES 50
#define RING_CAPACITY   64

int main(void) {
    printf("=== AI Worker simulation benchmark ===\n\n");
    printf("Layers: %d, tensor size: %d KB, forward passes: %d\n\n",
           N_LAYERS, TENSOR_SIZE / 1024, N_FORWARD_PASSES);

    /* Enable memo cache */
    tk_memo_set_enabled(true);

    /* Init arena */
    tk_error_t rc = tk_arena_init(1, 64UL * 1024 * 1024);  /* 64MB arena */
    if (rc != TK_OK) {
        fprintf(stderr, "FAIL: arena_init returned %d\n", rc);
        return 1;
    }

    /* Create ring for inter-layer IPC */
    tk_ring_header_t *ring = NULL;
    rc = tk_ring_create("ben_worker_ring", RING_CAPACITY, TENSOR_SIZE,
                         TK_RING_F_NONE, &ring);
    if (rc != TK_OK) {
        fprintf(stderr, "FAIL: ring_create returned %d\n", rc);
        tk_arena_fini(1);
        return 1;
    }

    ben_harness_t h;
    ben_start(&h);

    uint8_t *layer_outputs[N_LAYERS];
    uint8_t final_output[TENSOR_SIZE];
    volatile double sink = 0.0;

    for (int pass = 0; pass < N_FORWARD_PASSES; pass++) {
        /* Allocate layer tensors from arena */
        for (int l = 0; l < N_LAYERS; l++) {
            layer_outputs[l] = (uint8_t *)malloc(TENSOR_SIZE);
            if (!layer_outputs[l]) {
                fprintf(stderr, "FAIL: malloc layer %d\n", l);
                goto cleanup;
            }
            /* Initialize with deterministic data */
            memset(layer_outputs[l], (uint8_t)(pass + l), TENSOR_SIZE);
        }

        /* Forward pass: process layers sequentially */
        for (int l = 0; l < N_LAYERS; l++) {
            uint8_t *tensor = layer_outputs[l];

            /* Apply XOR transform (simulates post-processing) */
            tk_batch_xor_transform(tensor, TENSOR_SIZE, (uint64_t)(pass * N_LAYERS + l));

            /* Check memo cache for this layer's output */
            uint64_t cache_key = (uint64_t)((unsigned)pass * (unsigned)N_LAYERS + (unsigned)l) * 0x9E3779B97F4A7C15ULL;
            const void *cached;
            size_t cached_sz;
            if (tk_memo_lookup(cache_key, &cached, &cached_sz) != TK_OK) {
                /* Cache miss: store result */
                tk_memo_store(cache_key, tensor, TENSOR_SIZE);
                sink += (double)tensor[0];
            } else {
                sink += (double)((const uint8_t *)cached)[0];
            }

            /* Push result to ring for "next layer" */
            rc = tk_ring_push(ring, tensor);
            if (rc != TK_OK) {
                /* Ring full: pop oldest */
                tk_ring_pop(ring, final_output);
                tk_ring_push(ring, tensor);
            }
        }

        /* Clean up layer outputs */
        for (int l = 0; l < N_LAYERS; l++) {
            free(layer_outputs[l]);
            layer_outputs[l] = NULL;
        }
    }

    ben_stop(&h);

cleanup:
    tk_ring_detach(ring);
    tk_arena_fini(1);

    printf("Obfuscation: %f\n", sink);
    ben_report(stdout, "ai_worker", &h);
    printf("\n");

    return 0;
}