/**
 * bench_serialization.c — Serialization & Payload Encoding Benchmark (C)
 *
 * Transforms structured records/buffers, encodes payloads,
 * and measures throughput and allocation behavior.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>
#include <stdint.h>

#define RECORD_COUNT 10000
#define PAYLOAD_SIZE 256

/* ===== Helpers ===== */

static double now_sec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

/* ===== Structured Records ===== */

typedef struct {
    uint64_t id;
    double x, y, z, w;
    uint32_t flags;
    char label[32];
    uint8_t payload[PAYLOAD_SIZE];
} Record;

static void init_record(Record *r, int i) {
    r->id = (uint64_t)i * 1000 + 42;
    r->x = sin((double)i * 0.1);
    r->y = cos((double)i * 0.13);
    r->z = sin((double)i * 0.07 + 1.0);
    r->w = cos((double)i * 0.11 + 2.0);
    r->flags = (uint32_t)(i % 256);
    snprintf(r->label, sizeof(r->label), "record_%08d", i);
    for (int j = 0; j < PAYLOAD_SIZE; j++) {
        r->payload[j] = (uint8_t)((i + j * 7) % 256);
    }
}

/* Binary serialization: pack to byte buffer */
static size_t serialize_record(const Record *r, uint8_t *buf) {
    uint8_t *p = buf;
    memcpy(p, &r->id, sizeof(r->id)); p += sizeof(r->id);
    memcpy(p, &r->x, sizeof(r->x)); p += sizeof(r->x);
    memcpy(p, &r->y, sizeof(r->y)); p += sizeof(r->y);
    memcpy(p, &r->z, sizeof(r->z)); p += sizeof(r->z);
    memcpy(p, &r->w, sizeof(r->w)); p += sizeof(r->w);
    memcpy(p, &r->flags, sizeof(r->flags)); p += sizeof(r->flags);
    memcpy(p, r->label, sizeof(r->label)); p += sizeof(r->label);
    memcpy(p, r->payload, sizeof(r->payload)); p += sizeof(r->payload);
    return (size_t)(p - buf);
}

static size_t deserialize_record(const uint8_t *buf, Record *r) {
    const uint8_t *p = buf;
    memcpy(&r->id, p, sizeof(r->id)); p += sizeof(r->id);
    memcpy(&r->x, p, sizeof(r->x)); p += sizeof(r->x);
    memcpy(&r->y, p, sizeof(r->y)); p += sizeof(r->y);
    memcpy(&r->z, p, sizeof(r->z)); p += sizeof(r->z);
    memcpy(&r->w, p, sizeof(r->w)); p += sizeof(r->w);
    memcpy(&r->flags, p, sizeof(r->flags)); p += sizeof(r->flags);
    memcpy(r->label, p, sizeof(r->label)); p += sizeof(r->label);
    memcpy(r->payload, p, sizeof(r->payload)); p += sizeof(r->payload);
    return (size_t)(p - buf);
}

/* Simple XOR "encoding" for payload obfuscation */
static void xor_encode(uint8_t *data, size_t len, uint8_t key) {
    for (size_t i = 0; i < len; i++) data[i] ^= key;
}

/* Simple adler32-like checksum */
static uint32_t checksum(const uint8_t *data, size_t len) {
    uint32_t a = 1, b = 0;
    for (size_t i = 0; i < len; i++) {
        a = (a + data[i]) % 65521;
        b = (b + a) % 65521;
    }
    return (b << 16) | a;
}

/* ===== Benchmark Types ===== */

typedef struct {
    const char *name;
    double elapsed;
    long iterations;
    double throughput;
} BenchResult;

/* ===== Main ===== */

int main(int argc, char **argv) {
    int quick = 0;
    for (int a = 1; a < argc; a++) {
        if (strcmp(argv[a], "--quick") == 0) quick = 1;
    }
    const long WARMUP = quick ? 3 : 100;
    const long ITERS  = quick ? 20 : 1000;

    /* Allocate record array */
    Record *records = (Record*)calloc(RECORD_COUNT, sizeof(Record));
    uint8_t *ser_buf = (uint8_t*)malloc(RECORD_COUNT * sizeof(Record));

    for (int i = 0; i < RECORD_COUNT; i++) init_record(&records[i], i);

    printf("=== C Benchmark: Serialization & Payload Encoding ===\n");
    printf("Records: %d, Payload size: %d bytes, Iterations: %ld\n\n", RECORD_COUNT, PAYLOAD_SIZE, ITERS);

    BenchResult results[6];
    int nres = 0;

    /* 1. Binary serialization roundtrip */
    {
        volatile uint64_t check = 0;
        for (long i = 0; i < WARMUP; i++) {
            for (int j = 0; j < RECORD_COUNT; j++) {
                size_t sz = serialize_record(&records[j], ser_buf);
                Record r2;
                deserialize_record(ser_buf, &r2);
                check += r2.id;
            }
        }
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) {
            for (int j = 0; j < RECORD_COUNT; j++) {
                size_t sz = serialize_record(&records[j], ser_buf);
                Record r2;
                deserialize_record(ser_buf, &r2);
                check += r2.id;
            }
        }
        double t1 = now_sec();
        results[nres++] = (BenchResult){"binary_roundtrip", t1-t0, ITERS, ITERS/(t1-t0)};
        (void)check;
    }

    /* 2. Payload XOR encoding/decoding */
    {
        for (long i = 0; i < WARMUP; i++) {
            for (int j = 0; j < RECORD_COUNT; j++) {
                xor_encode(records[j].payload, PAYLOAD_SIZE, 0xA5);
                xor_encode(records[j].payload, PAYLOAD_SIZE, 0xA5);
            }
        }
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) {
            for (int j = 0; j < RECORD_COUNT; j++) {
                xor_encode(records[j].payload, PAYLOAD_SIZE, 0xA5);
                xor_encode(records[j].payload, PAYLOAD_SIZE, 0xA5);
            }
        }
        double t1 = now_sec();
        results[nres++] = (BenchResult){"xor_payload_encode", t1-t0, ITERS, ITERS/(t1-t0)};
    }

    /* 3. Checksum computation */
    {
        volatile uint32_t sum = 0;
        for (long i = 0; i < WARMUP; i++) {
            for (int j = 0; j < RECORD_COUNT; j++) {
                sum += checksum(records[j].payload, PAYLOAD_SIZE);
            }
        }
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) {
            for (int j = 0; j < RECORD_COUNT; j++) {
                sum += checksum(records[j].payload, PAYLOAD_SIZE);
            }
        }
        double t1 = now_sec();
        results[nres++] = (BenchResult){"adler32_checksum", t1-t0, ITERS, ITERS/(t1-t0)};
        (void)sum;
    }

    /* 4. Combined encode+checksum+serialize */
    {
        volatile uint64_t check = 0;
        for (long i = 0; i < WARMUP; i++) {
            for (int j = 0; j < RECORD_COUNT; j++) {
                xor_encode(records[j].payload, PAYLOAD_SIZE, 0xA5);
                uint32_t ck = checksum(records[j].payload, PAYLOAD_SIZE);
                uint8_t *p = ser_buf;
                memcpy(p, &ck, sizeof(ck)); p += sizeof(ck);
                size_t sz = serialize_record(&records[j], p);
                check += sz + ck;
            }
        }
        double t0 = now_sec();
        for (long i = 0; i < ITERS; i++) {
            for (int j = 0; j < RECORD_COUNT; j++) {
                xor_encode(records[j].payload, PAYLOAD_SIZE, 0xA5);
                uint32_t ck = checksum(records[j].payload, PAYLOAD_SIZE);
                uint8_t *p = ser_buf;
                memcpy(p, &ck, sizeof(ck)); p += sizeof(ck);
                size_t sz = serialize_record(&records[j], p);
                check += sz + ck;
            }
        }
        double t1 = now_sec();
        results[nres++] = (BenchResult){"combined_encode_checksum_serialize", t1-t0, ITERS, ITERS/(t1-t0)};
        (void)check;
    }

    /* Print results */
    for (int i = 0; i < nres; i++) {
        printf("  %-40s: %8.3f s, %10.0f iter/s, %10.2f M records/s\n",
               results[i].name,
               results[i].elapsed,
               results[i].throughput,
               results[i].throughput * RECORD_COUNT / 1e6);
    }

    /* JSON output */
    printf("\n---JSON-START---\n");
    printf("[");
    for (int i = 0; i < nres; i++) {
        if (i > 0) printf(",");
        printf("{\"benchmark\":\"serialization\",\"variant\":\"%s\",\"language\":\"C\","
               "\"elapsed_sec\":%.6f,\"iterations\":%ld,\"throughput_ops_per_sec\":%.0f,"
               "\"record_count\":%d,\"payload_size\":%d}",
               results[i].name, results[i].elapsed, results[i].iterations,
               results[i].throughput, RECORD_COUNT, PAYLOAD_SIZE);
    }
    printf("]\n---JSON-END---\n");

    free(records);
    free(ser_buf);
    return 0;
}