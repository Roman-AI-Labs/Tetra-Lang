/**
 * bench_4d_math.c — 4D Vector & Geometric Math Benchmark (C)
 *
 * Measures operations/second for batch 4D vector operations
 * including normalization, dot products, cross product analogues,
 * and phase-like transformations.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>

/* ===== Data Types ===== */

typedef struct {
    double x, y, z, w;
} Vector4D;

typedef struct {
    double scalar;
    double e1, e2, e3, e4;
    double e12, e13, e14, e23, e24, e34;
    double e123, e124, e134, e234;
    double e1234;
} Multivector4D;

/* ===== Vector Operations ===== */

static double vec4_mag(const Vector4D *v) {
    return sqrt(v->x*v->x + v->y*v->y + v->z*v->z + v->w*v->w);
}

static Vector4D vec4_normalize(const Vector4D *v) {
    double mag = vec4_mag(v);
    Vector4D r = {v->x, v->y, v->z, v->w};
    if (mag != 0.0) { r.x /= mag; r.y /= mag; r.z /= mag; r.w /= mag; }
    return r;
}

static double vec4_dot(const Vector4D *a, const Vector4D *b) {
    return a->x*b->x + a->y*b->y + a->z*b->z + a->w*b->w;
}

/* 4D cross-product analogue: returns a bivector as Vector4D (simplified) */
static Vector4D vec4_cross_4d(const Vector4D *a, const Vector4D *b, const Vector4D *c) {
    /* In 4D, cross product of 3 vectors yields a 4th orthogonal vector */
    Vector4D r;
    r.x = a->y*(b->z*c->w - b->w*c->z) - a->z*(b->y*c->w - b->w*c->y) + a->w*(b->y*c->z - b->z*c->y);
    r.y = -(a->x*(b->z*c->w - b->w*c->z) - a->z*(b->x*c->w - b->w*c->x) + a->w*(b->x*c->z - b->z*c->x));
    r.z = a->x*(b->y*c->w - b->w*c->y) - a->y*(b->x*c->w - b->w*c->x) + a->w*(b->x*c->y - b->y*c->x);
    r.w = -(a->x*(b->y*c->z - b->z*c->y) - a->y*(b->x*c->z - b->z*c->x) + a->z*(b->x*c->y - b->y*c->x));
    return r;
}

/* Multivector geometric product (simplified) */
static Multivector4D mv_mul(const Multivector4D *a, const Multivector4D *b) {
    Multivector4D r = {0};
    r.scalar = a->scalar * b->scalar;
    r.e1 = a->scalar * b->e1 + a->e1 * b->scalar;
    r.e2 = a->scalar * b->e2 + a->e2 * b->scalar;
    r.e3 = a->scalar * b->e3 + a->e3 * b->scalar;
    r.e4 = a->scalar * b->e4 + a->e4 * b->scalar;
    r.e12 = a->scalar * b->e12 + a->e12 * b->scalar;
    r.e1234 = a->scalar * b->e1234 + a->e1234 * b->scalar;
    return r;
}

/* Phase-aware rotation in 4D (rotates in xy-plane based on phase factor) */
static Vector4D rotate_xy(const Vector4D *v, double angle) {
    double c = cos(angle), s = sin(angle);
    Vector4D r;
    r.x = v->x * c - v->y * s;
    r.y = v->x * s + v->y * c;
    r.z = v->z;
    r.w = v->w;
    return r;
}

/* ===== Benchmark Helpers ===== */

static double now_sec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

typedef struct {
    const char *name;
    double elapsed;   /* seconds */
    long iterations;
    double throughput; /* ops/sec */
} BenchResult;

static BenchResult run_bench(const char *name,
    void (*bench_fn)(long, void*), void *userdata,
    long warmup_iters, long timed_iters)
{
    /* Warmup */
    if (bench_fn) bench_fn(warmup_iters, userdata);

    double t0 = now_sec();
    if (bench_fn) bench_fn(timed_iters, userdata);
    double t1 = now_sec();

    double elapsed = t1 - t0;
    BenchResult r = {name, elapsed, timed_iters, timed_iters / elapsed};
    return r;
}

/* ===== Benchmark 1: 4D Vector Math ===== */

typedef struct {
    Vector4D *vectors;
    int count;
} VecData;

static void bench_normalize(long n, void *ud) {
    VecData *vd = (VecData*)ud;
    Vector4D *v = vd->vectors;
    int cnt = vd->count;
    volatile double sum = 0.0; /* prevent dead-code elimination */
    for (long iter = 0; iter < n; iter++) {
        for (int i = 0; i < cnt; i++) {
            Vector4D nv = vec4_normalize(&v[i]);
            sum += nv.x + nv.y + nv.z + nv.w;
        }
    }
    (void)sum;
}

static void bench_dot_product(long n, void *ud) {
    VecData *vd = (VecData*)ud;
    Vector4D *v = vd->vectors;
    int cnt = vd->count;
    volatile double sum = 0.0;
    for (long iter = 0; iter < n; iter++) {
        for (int i = 0; i < cnt - 1; i++) {
            sum += vec4_dot(&v[i], &v[i+1]);
        }
    }
    (void)sum;
}

static void bench_rotate_xy(long n, void *ud) {
    VecData *vd = (VecData*)ud;
    Vector4D *v = vd->vectors;
    int cnt = vd->count;
    volatile double sum = 0.0;
    double angle_step = 6.28318 / cnt;
    for (long iter = 0; iter < n; iter++) {
        for (int i = 0; i < cnt; i++) {
            Vector4D r = rotate_xy(&v[i], angle_step * i);
            sum += r.x + r.y;
        }
    }
    (void)sum;
}

/* ===== Main ===== */

int main(void) {
    const int VEC_COUNT = 10000;
    const long WARMUP = 100;
    const long ITERS  = 1000;

    /* Allocate test data */
    Vector4D *vectors = (Vector4D*)malloc(VEC_COUNT * sizeof(Vector4D));
    if (!vectors) { perror("malloc"); return 1; }
    for (int i = 0; i < VEC_COUNT; i++) {
        double t = (double)i / VEC_COUNT;
        vectors[i].x = sin(t * 10.0);
        vectors[i].y = cos(t * 7.0);
        vectors[i].z = sin(t * 13.0 + 1.0);
        vectors[i].w = cos(t * 5.0 + 2.0);
    }

    VecData vd = {vectors, VEC_COUNT};

    printf("=== C Benchmark: 4D Vector & Geometric Math ===\n");
    printf("Vector count: %d, Iterations: %ld\n\n", VEC_COUNT, ITERS);

    BenchResult results[8];
    int nres = 0;

    results[nres++] = run_bench("normalize", bench_normalize, &vd, WARMUP, ITERS);
    results[nres++] = run_bench("dot_product", bench_dot_product, &vd, WARMUP, ITERS);
    results[nres++] = run_bench("rotate_xy", bench_rotate_xy, &vd, WARMUP, ITERS);

    /* Cross-product bench */
    {
        volatile double sum = 0.0;
        double t0 = now_sec();
        for (long iter = 0; iter < ITERS; iter++) {
            for (int i = 2; i < VEC_COUNT; i++) {
                Vector4D c = vec4_cross_4d(&vectors[i-2], &vectors[i-1], &vectors[i]);
                sum += c.x + c.y + c.z + c.w;
            }
        }
        double t1 = now_sec();
        double elapsed = t1 - t0;
        results[nres++] = (BenchResult){"cross_product_4d", elapsed, ITERS, ITERS / elapsed};
        (void)sum;
    }

    /* Multivector product bench */
    {
        Multivector4D *mvs = (Multivector4D*)malloc(VEC_COUNT * sizeof(Multivector4D));
        for (int i = 0; i < VEC_COUNT; i++) {
            double t = (double)i / VEC_COUNT;
            mvs[i] = (Multivector4D){
                .scalar = sin(t*5), .e1 = cos(t*3), .e2 = sin(t*7),
                .e3 = cos(t*11), .e4 = sin(t*13), .e12 = cos(t*17),
                .e13 = sin(t*19), .e14 = cos(t*23), .e23 = sin(t*29),
                .e24 = cos(t*31), .e34 = sin(t*37), .e123 = cos(t*41),
                .e124 = sin(t*43), .e134 = cos(t*47), .e234 = sin(t*53),
                .e1234 = cos(t*59)
            };
        }
        volatile double sum = 0.0;
        double t0 = now_sec();
        for (long iter = 0; iter < ITERS; iter++) {
            for (int i = 0; i < VEC_COUNT; i += 2) {
                Multivector4D p = mv_mul(&mvs[i], &mvs[i+1]);
                sum += p.scalar + p.e1 + p.e12 + p.e1234;
            }
        }
        double t1 = now_sec();
        results[nres++] = (BenchResult){"multivector_product", t1-t0, ITERS, ITERS / (t1-t0)};
        free(mvs);
        (void)sum;
    }

    /* Print results */
    for (int i = 0; i < nres; i++) {
        printf("  %-25s: %8.3f s, %12.0f iter/s, %10.2f M ops/s\n",
               results[i].name,
               results[i].elapsed,
               results[i].throughput,
               results[i].throughput * VEC_COUNT / 1e6);
    }

    /* JSON output */
    printf("\n---JSON-START---\n");
    printf("[");
    for (int i = 0; i < nres; i++) {
        if (i > 0) printf(",");
        printf("{\"benchmark\":\"4d_math\",\"variant\":\"%s\",\"language\":\"C\","
               "\"elapsed_sec\":%.6f,\"iterations\":%ld,\"throughput_ops_per_sec\":%.0f,"
               "\"vector_count\":%d}",
               results[i].name, results[i].elapsed, results[i].iterations,
               results[i].throughput, VEC_COUNT);
    }
    printf("]\n---JSON-END---\n");

    free(vectors);
    return 0;
}