/**
 * bench_relay.c — End-to-End Pipeline / Relay Workload (C)
 *
 * Multi-stage message passing across simulated phases.
 * Inspired by phase_relay.tetra: message creation, multi-hop relay,
 * entropy tracking, and delivery.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>
#include <stdint.h>

#define MAX_HOPS 8
#define MAX_PAYLOAD 256
#define NUM_MESSAGES 1000
#define BATCH_SIZE 10

/* ===== Helpers ===== */

static double now_sec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

/* ===== Data Types ===== */

typedef struct {
    uint64_t id;
    uint8_t payload[MAX_PAYLOAD];
    size_t payload_len;
    uint64_t sender_id;
    uint64_t timestamp;
    uint8_t hop_count;
    double entropy_added[MAX_HOPS];
    uint32_t phase_ids[MAX_HOPS];
} Message;

typedef struct {
    double current_entropy;
    double max_entropy;
} EntropyTracker;

/* Simple XOR "fold" operation */
static void fold_data(uint8_t *data, size_t len, uint32_t phase_id) {
    for (size_t i = 0; i < len; i++) {
        data[i] ^= (uint8_t)(phase_id + i);
    }
}

/* Simple checksum */
static uint32_t payload_checksum(const uint8_t *data, size_t len) {
    uint32_t sum = 0;
    for (size_t i = 0; i < len; i++) sum = (sum * 31 + data[i]);
    return sum;
}

/* ===== Relay Stages ===== */

/* Stage 1: Create and initialize message */
static Message create_message(uint64_t id, const uint8_t *payload, size_t len) {
    Message msg;
    memset(&msg, 0, sizeof(msg));
    msg.id = id;
    msg.payload_len = (len < MAX_PAYLOAD) ? len : MAX_PAYLOAD;
    memcpy(msg.payload, payload, msg.payload_len);
    msg.sender_id = 1;
    msg.timestamp = (uint64_t)(now_sec() * 1000000);
    msg.hop_count = 0;
    return msg;
}

/* Stage 2: Fold at phase 0 → 1 */
static void stage_fold_phase1(Message *msg) {
    if (msg->hop_count >= MAX_HOPS) return;
    fold_data(msg->payload, msg->payload_len, 1);
    msg->phase_ids[msg->hop_count] = 1;
    msg->entropy_added[msg->hop_count] = 2.5;
    msg->hop_count++;
}

/* Stage 3: Process in phase 1 (apply transform) */
static void stage_process_phase1(Message *msg) {
    for (size_t i = 0; i < msg->payload_len; i++) {
        msg->payload[i] = (msg->payload[i] * 7 + 3) % 256;
    }
    if (msg->hop_count >= MAX_HOPS) return;
    msg->phase_ids[msg->hop_count] = 1;
    msg->entropy_added[msg->hop_count] = 1.8;
    msg->hop_count++;
}

/* Stage 4: Relay through phase 2 */
static void stage_relay_phase2(Message *msg) {
    fold_data(msg->payload, msg->payload_len, 2);
    if (msg->hop_count >= MAX_HOPS) return;
    msg->phase_ids[msg->hop_count] = 2;
    msg->entropy_added[msg->hop_count] = 3.1;
    msg->hop_count++;
}

/* Stage 5: Final delivery in phase 3 */
static int stage_finalize_phase3(Message *msg, EntropyTracker *tracker) {
    /* Calculate total entropy */
    double total = 0;
    for (int i = 0; i < msg->hop_count; i++) total += msg->entropy_added[i];

    /* Check budget */
    tracker->current_entropy += total;
    if (tracker->current_entropy > tracker->max_entropy) {
        return 0; /* budget exceeded */
    }

    /* Unfold: reverse the folds (apply in reverse order) */
    for (int i = msg->hop_count - 1; i >= 0; i--) {
        fold_data(msg->payload, msg->payload_len, msg->phase_ids[i]);
    }

    return 1; /* success */
}

/* Full relay pipeline for one message */
static int relay_message(Message *msg, EntropyTracker *tracker) {
    stage_fold_phase1(msg);
    stage_process_phase1(msg);
    stage_relay_phase2(msg);
    return stage_finalize_phase3(msg, tracker);
}

/* ===== Benchmark Types ===== */

typedef struct {
    const char *name;
    double elapsed;
    long iterations;
    double throughput;
} BenchResult;

/* ===== Main ===== */

int main(void) {
    const long WARMUP = 50;
    const long ITERS  = 500;
    const uint8_t test_payload[] = "This is a secret relay message for phase network";

    printf("=== C Benchmark: End-to-End Pipeline / Relay Workload ===\n");
    printf("Messages: %d, Payload: %zu bytes\n\n", NUM_MESSAGES, sizeof(test_payload)-1);

    BenchResult results[4];
    int nres = 0;

    /* Pre-allocate messages */
    Message *msgs = (Message*)malloc(NUM_MESSAGES * sizeof(Message));
    for (int i = 0; i < NUM_MESSAGES; i++) {
        msgs[i] = create_message((uint64_t)i, test_payload, sizeof(test_payload)-1);
    }

    /* 1. Individual message relay (single) */
    {
        EntropyTracker tracker = {0.0, 100.0};
        volatile uint64_t successes = 0;
        for (long i = 0; i < WARMUP; i++) {
            Message m = msgs[i % NUM_MESSAGES];
            successes += relay_message(&m, &tracker);
        }
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) {
            for (int j = 0; j < NUM_MESSAGES; j++) {
                Message m = msgs[j];
                successes += relay_message(&m, &tracker);
            }
        }
        double t1 = now_sec();
        results[nres++] = (BenchResult){"single_relay_pipeline", t1-t0, ITERS, ITERS/(t1-t0)};
        (void)successes;
    }

    /* 2. Batch relay (process BATCH_SIZE messages in "parallel" — sequential simulation) */
    {
        EntropyTracker tracker = {0.0, 1000.0};
        volatile uint64_t successes = 0;
        for (long i = 0; i < WARMUP; i++) {
            for (int b = 0; b < BATCH_SIZE; b++) {
                Message m = msgs[(i * BATCH_SIZE + b) % NUM_MESSAGES];
                successes += relay_message(&m, &tracker);
            }
        }
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) {
            for (int b = 0; b < BATCH_SIZE; b++) {
                for (int j = 0; j < NUM_MESSAGES; j++) {
                    Message m = msgs[j];
                    successes += relay_message(&m, &tracker);
                }
            }
        }
        double t1 = now_sec();
        results[nres++] = (BenchResult){"batched_relay_pipeline", t1-t0, ITERS, ITERS/(t1-t0)};
        (void)successes;
    }

    /* 3. Entropy tracking only */
    {
        EntropyTracker tracker = {0.0, 10000.0};
        volatile double total_entropy = 0;
        for (long i = 0; i < WARMUP; i++) {
            for (int j = 0; j < NUM_MESSAGES; j++) {
                for (int h = 0; h < msgs[j].hop_count; h++) {
                    total_entropy += msgs[j].entropy_added[h];
                }
            }
        }
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) {
            for (int j = 0; j < NUM_MESSAGES; j++) {
                for (int h = 0; h < msgs[j].hop_count; h++) {
                    total_entropy += msgs[j].entropy_added[h];
                }
            }
        }
        double t1 = now_sec();
        results[nres++] = (BenchResult){"entropy_tracking", t1-t0, ITERS, ITERS/(t1-t0)};
        (void)total_entropy;
    }

    /* 4. Full lifecycle (create → relay → checksum) */
    {
        EntropyTracker tracker = {0.0, 10000.0};
        volatile uint32_t final_checksum = 0;
        for (long i = 0; i < WARMUP; i++) {
            Message m = create_message((uint64_t)i, test_payload, sizeof(test_payload)-1);
            relay_message(&m, &tracker);
            final_checksum += payload_checksum(m.payload, m.payload_len);
        }
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) {
            for (int j = 0; j < NUM_MESSAGES; j++) {
                Message m = create_message((uint64_t)(i * NUM_MESSAGES + j),
                    test_payload, sizeof(test_payload)-1);
                relay_message(&m, &tracker);
                final_checksum += payload_checksum(m.payload, m.payload_len);
            }
        }
        double t1 = now_sec();
        results[nres++] = (BenchResult){"full_lifecycle_relay", t1-t0, ITERS, ITERS/(t1-t0)};
        (void)final_checksum;
    }

    /* Print results */
    for (int i = 0; i < nres; i++) {
        printf("  %-30s: %8.3f s, %10.0f iter/s, %10.2f K msg/s\n",
               results[i].name,
               results[i].elapsed,
               results[i].throughput,
               results[i].throughput * NUM_MESSAGES / 1000.0);
    }

    printf("\n---JSON-START---\n");
    printf("[");
    for (int i = 0; i < nres; i++) {
        if (i > 0) printf(",");
        printf("{\"benchmark\":\"relay\",\"variant\":\"%s\",\"language\":\"C\","
               "\"elapsed_sec\":%.6f,\"iterations\":%ld,\"throughput_ops_per_sec\":%.0f,"
               "\"message_count\":%d}",
               results[i].name, results[i].elapsed, results[i].iterations,
               results[i].throughput, NUM_MESSAGES);
    }
    printf("]\n---JSON-END---\n");

    free(msgs);
    return 0;
}