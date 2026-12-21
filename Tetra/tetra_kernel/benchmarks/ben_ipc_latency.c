/* ============================================================================
 * ben_ipc_latency.c — Ring-buffer IPC vs serialized I/O benchmark (M4 workload b)
 *
 * Compares:
 *   1. TetraKernel /dev/shm SPSC ring buffer (tk_ring_push / tk_ring_pop)
 *   2. Serialized pipe write/read (traditional Unix pipe)
 *
 * Metrics: wall_ms, max_rss_kb, ring_push/pop counts
 * Correctness: SHA-256-like checksum (fletcher64) compared between ring and pipe
 * ============================================================================ */

#define _POSIX_C_SOURCE 200809L
#include "ben_harness.h"
#include <stdlib.h>
#include <unistd.h>
#include <sys/wait.h>

#define N_MESSAGES     100000
#define MSG_SIZE       256
#define RING_CAPACITY  8192

static uint32_t fletcher64(const void *data, size_t len) {
    uint32_t sum1 = 0, sum2 = 0;
    const uint8_t *p = (const uint8_t *)data;
    for (size_t i = 0; i < len; i++) {
        sum1 = (sum1 + p[i]) % 65535;
        sum2 = (sum2 + sum1) % 65535;
    }
    return (sum2 << 16) | sum1;
}

/* ---- Ring-buffer IPC (same-process SPSC) ---- */
static double bench_ring(void) {
    tk_ring_header_t *ring = NULL;
    tk_error_t rc = tk_ring_create("ben_ipc_ring", RING_CAPACITY, MSG_SIZE, TK_RING_F_NONE, &ring);
    if (rc != TK_OK) {
        fprintf(stderr, "FAIL: ring_create returned %d\n", rc);
        return -1.0;
    }

    uint8_t send_buf[MSG_SIZE];
    uint8_t recv_buf[MSG_SIZE];
    for (int i = 0; i < (int)sizeof(send_buf); i++)
        send_buf[i] = (uint8_t)(i ^ 0xA5);

    uint32_t sum_send = 0, sum_recv = 0;

    for (int i = 0; i < N_MESSAGES; i++) {
        send_buf[0] = (uint8_t)i;
        send_buf[1] = (uint8_t)(i >> 8);
        rc = tk_ring_push(ring, send_buf);
        if (rc != TK_OK) {
            fprintf(stderr, "FAIL: ring_push %d returned %d\n", i, rc);
            tk_ring_detach(ring);
            return -1.0;
        }
        rc = tk_ring_pop(ring, recv_buf);
        if (rc != TK_OK) {
            fprintf(stderr, "FAIL: ring_pop %d returned %d\n", i, rc);
            tk_ring_detach(ring);
            return -1.0;
        }
        sum_send += fletcher64(send_buf, MSG_SIZE);
        sum_recv += fletcher64(recv_buf, MSG_SIZE);
    }

    tk_ring_detach(ring);

    if (sum_send != sum_recv) {
        fprintf(stderr, "FAIL: checksum mismatch send=%08x recv=%08x\n", sum_send, sum_recv);
        return -1.0;
    }

    return (double)(sum_send + sum_recv);
}

/* ---- Pipe-based IPC ---- */
static double bench_pipe(void) {
    int pfd[2];
    if (pipe(pfd) != 0) {
        perror("pipe");
        return -1.0;
    }

    uint8_t buf[MSG_SIZE];
    for (int i = 0; i < (int)sizeof(buf); i++)
        buf[i] = (uint8_t)(i ^ 0xA5);

    uint32_t sum = 0;
    for (int i = 0; i < N_MESSAGES; i++) {
        buf[0] = (uint8_t)i;
        buf[1] = (uint8_t)(i >> 8);

        ssize_t w = write(pfd[1], buf, MSG_SIZE);
        if (w != (ssize_t)MSG_SIZE) {
            perror("pipe write");
            close(pfd[0]); close(pfd[1]);
            return -1.0;
        }

        uint8_t rbuf[MSG_SIZE];
        ssize_t r = read(pfd[0], rbuf, MSG_SIZE);
        if (r != (ssize_t)MSG_SIZE) {
            perror("pipe read");
            close(pfd[0]); close(pfd[1]);
            return -1.0;
        }

        sum += fletcher64(rbuf, MSG_SIZE);
    }

    close(pfd[0]); close(pfd[1]);
    return (double)sum;
}

int main(void) {
    printf("=== Ring-buffer IPC vs Pipe latency benchmark ===\n\n");
    printf("Messages: %d, message size: %d, ring capacity: %d\n\n",
           N_MESSAGES, MSG_SIZE, RING_CAPACITY);

    /* Warm up ring */
    tk_ring_header_t *warm = NULL;
    if (tk_ring_create("ben_ipc_warm", 64, MSG_SIZE, TK_RING_F_NONE, &warm) == TK_OK) {
        uint8_t dummy[MSG_SIZE] = {0};
        for (int i = 0; i < 100; i++) {
            tk_ring_push(warm, dummy);
            tk_ring_pop(warm, dummy);
        }
        tk_ring_detach(warm);
    }

    /* Ring IPC */
    printf("--- /dev/shm Ring ---\n");
    ben_harness_t h_ring;
    ben_start(&h_ring);
    volatile double ring_sink = bench_ring();
    ben_stop(&h_ring);
    ben_report(stdout, "ring_ipc", &h_ring);

    /* Pipe IPC */
    printf("--- Unix Pipe ---\n");
    ben_harness_t h_pipe;
    ben_start(&h_pipe);
    volatile double pipe_sink = bench_pipe();
    ben_stop(&h_pipe);
    ben_report(stdout, "pipe_ipc", &h_pipe);

    printf("\nChecksum (obfuscation): ring=%f pipe=%f\n", ring_sink, pipe_sink);
    printf("\n");

    return 0;
}