/**
 * bench_compute.c — Compute & Parallel Execution Benchmark (C)
 *
 * CPU-bound workloads: matrix multiplication (64x64), prime sieve,
 * and iterative state evolution. Measures throughput.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>

#define MATRIX_N 64
#define SIEVE_LIMIT 1000000
#define STATE_SIZE 4096

/* ===== Helpers ===== */

static double now_sec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

/* ===== Benchmark 1: Matrix Multiplication (64x64) ===== */

typedef struct { double d[MATRIX_N][MATRIX_N]; } Matrix;

static void mat_mul(const Matrix *a, const Matrix *b, Matrix *out) {
    for (int i = 0; i < MATRIX_N; i++) {
        for (int j = 0; j < MATRIX_N; j++) {
            double sum = 0.0;
            for (int k = 0; k < MATRIX_N; k++) {
                sum += a->d[i][k] * b->d[k][j];
            }
            out->d[i][j] = sum;
        }
    }
}

/* Optimized with loop tiling */
static void mat_mul_tiled(const Matrix *a, const Matrix *b, Matrix *out) {
    const int TILE = 16;
    memset(out, 0, sizeof(Matrix));
    for (int i = 0; i < MATRIX_N; i += TILE) {
        for (int j = 0; j < MATRIX_N; j += TILE) {
            for (int k = 0; k < MATRIX_N; k += TILE) {
                for (int ii = i; ii < i + TILE && ii < MATRIX_N; ii++) {
                    for (int jj = j; jj < j + TILE && jj < MATRIX_N; jj++) {
                        double sum = out->d[ii][jj];
                        for (int kk = k; kk < k + TILE && kk < MATRIX_N; kk++) {
                            sum += a->d[ii][kk] * b->d[kk][jj];
                        }
                        out->d[ii][jj] = sum;
                    }
                }
            }
        }
    }
}

/* ===== Benchmark 2: Prime Sieve ===== */

static long sieve_primes(int limit) {
    char *is_prime = (char*)calloc(limit + 1, 1);
    if (!is_prime) return -1;
    for (int i = 2; i <= limit; i++) is_prime[i] = 1;
    for (int i = 2; i * i <= limit; i++) {
        if (is_prime[i]) {
            for (int j = i * i; j <= limit; j += i) {
                is_prime[j] = 0;
            }
        }
    }
    long count = 0;
    for (int i = 2; i <= limit; i++) if (is_prime[i]) count++;
    free(is_prime);
    return count;
}

/* ===== Benchmark 3: Iterative State Evolution (Cellular Automaton) ===== */

typedef struct {
    unsigned char cells[STATE_SIZE];
    unsigned char next[STATE_SIZE];
} State;

static void evolve(State *s, int steps) {
    for (int step = 0; step < steps; step++) {
        for (int i = 0; i < STATE_SIZE; i++) {
            unsigned char left  = s->cells[(i - 1 + STATE_SIZE) % STATE_SIZE];
            unsigned char center = s->cells[i];
            unsigned char right = s->cells[(i + 1) % STATE_SIZE];
            /* Rule 110 cellular automaton */
            s->next[i] = (left & center & ~right) | (~left & center & right) |
                         (~left & ~center & right);
        }
        memcpy(s->cells, s->next, STATE_SIZE);
    }
}

/* ===== Benchmark Runner ===== */

typedef struct {
    const char *name;
    double elapsed;
    long iterations;
    double throughput; /* ops/sec */
} BenchResult;

/* ===== Main ===== */

int main(void) {
    const long WARMUP = 5;
    const long ITERS  = 50;

    printf("=== C Benchmark: Compute & Parallel Execution ===\n\n");

    BenchResult results[6];
    int nres = 0;

    /* 1. Matrix multiplication (naive) */
    {
        Matrix a, b, c;
        for (int i = 0; i < MATRIX_N; i++)
            for (int j = 0; j < MATRIX_N; j++) {
                a.d[i][j] = (double)(i * MATRIX_N + j) * 0.01;
                b.d[i][j] = (double)(j * MATRIX_N + i) * 0.01;
            }

        for (long i = 0; i < WARMUP; i++) mat_mul(&a, &b, &c);
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) mat_mul(&a, &b, &c);
        double t1 = now_sec();
        results[nres++] = (BenchResult){"matmul_64x64_naive", t1-t0, ITERS, ITERS/(t1-t0)};
    }

    /* 2. Matrix multiplication (tiled) */
    {
        Matrix a, b, c;
        for (int i = 0; i < MATRIX_N; i++)
            for (int j = 0; j < MATRIX_N; j++) {
                a.d[i][j] = (double)(i * MATRIX_N + j) * 0.01;
                b.d[i][j] = (double)(j * MATRIX_N + i) * 0.01;
            }

        for (long i = 0; i < WARMUP; i++) mat_mul_tiled(&a, &b, &c);
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) mat_mul_tiled(&a, &b, &c);
        double t1 = now_sec();
        results[nres++] = (BenchResult){"matmul_64x64_tiled", t1-t0, ITERS, ITERS/(t1-t0)};
    }

    /* 3. Prime sieve */
    {
        for (long i = 0; i < WARMUP; i++) sieve_primes(SIEVE_LIMIT);
        double t0 = now_sec();
        long last_count = 0;
        for (long i = 0; i < ITERS; i++) last_count = sieve_primes(SIEVE_LIMIT);
        double t1 = now_sec();
        results[nres++] = (BenchResult){"prime_sieve_1M", t1-t0, ITERS, ITERS/(t1-t0)};
        printf("  (primes up to %d: %ld)\n", SIEVE_LIMIT, last_count);
    }

    /* 4. State evolution */
    {
        State s;
        memset(&s, 0, sizeof(s));
        for (int i = 0; i < STATE_SIZE; i++) s.cells[i] = (i % 3 == 0) ? 1 : 0;
        for (long i = 0; i < WARMUP; i++) evolve(&s, 10);
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) evolve(&s, 100);
        double t1 = now_sec();
        results[nres++] = (BenchResult){"state_evolve_ca_rule110", t1-t0, ITERS, ITERS/(t1-t0)};
    }

    /* Print results table */
    printf("\n");
    for (int i = 0; i < nres; i++) {
        printf("  %-30s: %8.3f s, %10.0f iter/s\n",
               results[i].name, results[i].elapsed, results[i].throughput);
    }

    /* JSON output */
    printf("\n---JSON-START---\n");
    printf("[");
    for (int i = 0; i < nres; i++) {
        if (i > 0) printf(",");
        printf("{\"benchmark\":\"compute\",\"variant\":\"%s\",\"language\":\"C\","
               "\"elapsed_sec\":%.6f,\"iterations\":%ld,\"throughput_ops_per_sec\":%.0f}",
               results[i].name, results[i].elapsed, results[i].iterations,
               results[i].throughput);
    }
    printf("]\n---JSON-END---\n");

    return 0;
}