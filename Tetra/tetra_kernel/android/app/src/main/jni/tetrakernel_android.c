#include "tetrakernel.h"
#include <jni.h>
#include <android/log.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <linux/memfd.h>
#include <unistd.h>
#include <string.h>
#include <stdio.h>
#include <pthread.h>
#include <time.h>
#include <errno.h>
#include <stdint.h>
#include <stdlib.h>

#define LOG_TAG "TetraKernel"
#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, LOG_TAG, __VA_ARGS__)
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)

typedef struct tk_ring {
    volatile uint64_t head;
    volatile uint64_t tail;
    uint64_t capacity;
    uint8_t *buf;
    int is_owner;
    uint32_t magic;
} tk_ring_t;

// Local magic, distinct from the header's UINT64 TK_RING_MAGIC.
#define TK_ANDROID_RING_MAGIC 0x5452494Eu

// NOTE: tk_is_disabled() is provided as a static inline by tetrakernel.h.

static uint64_t arena_alloc_count = 0;
static uint64_t arena_free_count = 0;

// Prototypes (not part of the public desktop ABI).
void  *tk_arena_alloc(size_t size);
void   tk_arena_free(void *ptr);
size_t tk_batch_copy_neon(void *dst, const void *src, size_t len);

void *tk_arena_alloc(size_t size) {
    arena_alloc_count++;
    return malloc(size);
}

void tk_arena_free(void *ptr) {
    if (ptr) { arena_free_count++; free(ptr); }
}

#if defined(__ARM_NEON) || defined(__aarch64__)
#include <arm_neon.h>
size_t tk_batch_copy_neon(void *dst, const void *src, size_t len) {
    if (!dst || !src) return 0;
    uint8_t *d = dst; const uint8_t *s = src; size_t orig = len;
    while (len >= 64) {
        vst1q_u8(d, vld1q_u8(s)); vst1q_u8(d+16, vld1q_u8(s+16));
        vst1q_u8(d+32, vld1q_u8(s+32)); vst1q_u8(d+48, vld1q_u8(s+48));
        d+=64; s+=64; len-=64;
    }
    while (len >= 16) { vst1q_u8(d, vld1q_u8(s)); d+=16; s+=16; len-=16; }
    if (len > 0) memcpy(d, s, len);
    return orig;
}
#else
size_t tk_batch_copy_neon(void *dst, const void *src, size_t len) {
    if (!dst || !src) return 0;
    memcpy(dst, src, len);
    return len;
}
#endif

static JavaVM *g_jvm = NULL;

// JNI entry-point prototypes (JNIEXPORT gives them external visibility).
jint JNI_OnLoad(JavaVM *vm, void *reserved);
JNIEXPORT jint      JNICALL Java_io_tetrakernel_NativeBridge_tkInit(JNIEnv *env, jclass clazz);
JNIEXPORT jstring   JNICALL Java_io_tetrakernel_NativeBridge_tkGetVersion(JNIEnv *env, jclass clazz);
JNIEXPORT jlong     JNICALL Java_io_tetrakernel_NativeBridge_tkRingCreate(JNIEnv *env, jclass clazz, jstring jname, jlong capacity);
JNIEXPORT jint      JNICALL Java_io_tetrakernel_NativeBridge_tkRingPush(JNIEnv *env, jclass clazz, jlong ringPtr, jbyteArray jdata, jint len);
JNIEXPORT jbyteArray JNICALL Java_io_tetrakernel_NativeBridge_tkRingPop(JNIEnv *env, jclass clazz, jlong ringPtr, jint len);
JNIEXPORT jboolean  JNICALL Java_io_tetrakernel_NativeBridge_tkKillSwitch(JNIEnv *env, jclass clazz);
JNIEXPORT jlong     JNICALL Java_io_tetrakernel_NativeBridge_tkBenchmarkArena(JNIEnv *env, jclass clazz, jint ops);

jint JNI_OnLoad(JavaVM *vm, void *reserved) {
    g_jvm = vm;
    LOGI("TetraKernel JNI loaded (ARM64 native)");
    return JNI_VERSION_1_6;
}

JNIEXPORT jint JNICALL Java_io_tetrakernel_NativeBridge_tkInit(JNIEnv *env, jclass clazz) {
    LOGI("tkInit() called"); return 0;
}

JNIEXPORT jstring JNICALL Java_io_tetrakernel_NativeBridge_tkGetVersion(JNIEnv *env, jclass clazz) {
    return (*env)->NewStringUTF(env, "0.1.0-android");
}

JNIEXPORT jlong JNICALL Java_io_tetrakernel_NativeBridge_tkRingCreate(JNIEnv *env, jclass clazz, jstring jname, jlong capacity) {
    const char *name = (*env)->GetStringUTFChars(env, jname, NULL);
    tk_ring_t *ring = (tk_ring_t *)malloc(sizeof(tk_ring_t));
    if (!ring) { (*env)->ReleaseStringUTFChars(env, jname, name); return 0; }
    size_t cap = (size_t)capacity;
    if (cap < 64) cap = 64;
    int fd = (int)syscall(SYS_memfd_create, name, 1);
    if (fd < 0) { free(ring); (*env)->ReleaseStringUTFChars(env, jname, name); return 0; }
    size_t total = sizeof(tk_ring_t) + cap;
    if (ftruncate(fd, (off_t)total) < 0) { close(fd); free(ring); (*env)->ReleaseStringUTFChars(env, jname, name); return 0; }
    void *base = mmap(NULL, total, PROT_READ|PROT_WRITE, MAP_SHARED, fd, 0);
    close(fd);
    if (base == MAP_FAILED) { free(ring); (*env)->ReleaseStringUTFChars(env, jname, name); return 0; }
    tk_ring_t *hdr = (tk_ring_t *)base;
    hdr->head = 0; hdr->tail = 0; hdr->capacity = cap; hdr->magic = TK_ANDROID_RING_MAGIC;
    hdr->buf = (uint8_t *)base + sizeof(tk_ring_t);
    hdr->is_owner = 1;
    (*env)->ReleaseStringUTFChars(env, jname, name);
    LOGI("Ring '%s' created: cap=%zu base=%p", name, cap, base);
    return (jlong)(intptr_t)base;
}

JNIEXPORT jint JNICALL Java_io_tetrakernel_NativeBridge_tkRingPush(JNIEnv *env, jclass clazz, jlong ringPtr, jbyteArray jdata, jint len) {
    tk_ring_t *ring = (tk_ring_t *)(intptr_t)ringPtr;
    jbyte *data = (*env)->GetByteArrayElements(env, jdata, NULL);
    size_t space = ring->capacity - (ring->tail - ring->head);
    size_t to_write = (size_t)len;
    if (to_write > space) to_write = space;
    if (to_write > 0) {
        size_t pos = ring->tail % ring->capacity;
        if (pos + to_write <= ring->capacity) {
            memcpy(ring->buf + pos, data, to_write);
        } else {
            size_t first = ring->capacity - pos;
            memcpy(ring->buf + pos, data, first);
            memcpy(ring->buf, (uint8_t*)data + first, to_write - first);
        }
        ring->tail += to_write;
    }
    (*env)->ReleaseByteArrayElements(env, jdata, data, JNI_ABORT);
    return (jint)to_write;
}

JNIEXPORT jbyteArray JNICALL Java_io_tetrakernel_NativeBridge_tkRingPop(JNIEnv *env, jclass clazz, jlong ringPtr, jint len) {
    tk_ring_t *ring = (tk_ring_t *)(intptr_t)ringPtr;
    size_t avail = ring->tail - ring->head;
    size_t to_read = (size_t)len > avail ? avail : (size_t)len;
    if (to_read == 0) return NULL;
    jbyteArray result = (*env)->NewByteArray(env, (jsize)to_read);
    jbyte *buf = (*env)->GetByteArrayElements(env, result, 0);
    size_t pos = ring->head % ring->capacity;
    if (pos + to_read <= ring->capacity) {
        memcpy(buf, ring->buf + pos, to_read);
    } else {
        size_t first = ring->capacity - pos;
        memcpy(buf, ring->buf + pos, first);
        memcpy((uint8_t*)buf + first, ring->buf, to_read - first);
    }
    ring->head += to_read;
    (*env)->ReleaseByteArrayElements(env, result, buf, 0);
    return result;
}

JNIEXPORT jboolean JNICALL Java_io_tetrakernel_NativeBridge_tkKillSwitch(JNIEnv *env, jclass clazz) {
    return tk_is_disabled() ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jlong JNICALL Java_io_tetrakernel_NativeBridge_tkBenchmarkArena(JNIEnv *env, jclass clazz, jint ops) {
    struct timespec start, end;
    clock_gettime(CLOCK_MONOTONIC, &start);
    void *ptrs[1024] = {0};
    for (int i = 0; i < ops; i++) {
        int idx = i % 1024;
        if (ptrs[idx]) { tk_arena_free(ptrs[idx]); ptrs[idx] = NULL; }
        ptrs[idx] = tk_arena_alloc((size_t)(rand() % 4096 + 16));
    }
    for (int i = 0; i < 1024; i++) { if (ptrs[i]) { tk_arena_free(ptrs[i]); ptrs[i] = NULL; } }
    clock_gettime(CLOCK_MONOTONIC, &end);
    long long ns = (end.tv_sec - start.tv_sec) * 1000000000LL + (end.tv_nsec - start.tv_nsec);
    return (jlong)ns;
}
