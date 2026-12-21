/* ============================================================================
 * tetrakernel.c — TetraKernel Core (Milestone 1)
 *
 * Five subsystems:
 *   1. Phase-scoped arena allocator
 *   2. Zero-copy /dev/shm SPSC ring buffer
 *   3. Bounded LRU memoization cache (TK_CACHE-gated)
 *   4. Write-behind coalescer
 *   5. AVX2 runtime dispatch (scalar fallback, avx2 helpers in separate TU)
 * ============================================================================ */

#define _POSIX_C_SOURCE 200809L
#define _GNU_SOURCE
#include "tetrakernel.h"
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <stdint.h>
#include <stdbool.h>
#include <pthread.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <time.h>
#include <errno.h>
#include <cpuid.h>
#include <dlfcn.h>

/* ═══════════════════════════════════════════════════════════════════════
 * Version helpers
 * ═══════════════════════════════════════════════════════════════════════ */

const char *tk_version(void)   { return TK_VERSION_STR; }

void tk_version_tuple(int *major, int *minor, int *patch) {
    if (major) *major = TK_VERSION_MAJOR;
    if (minor) *minor = TK_VERSION_MINOR;
    if (patch) *patch = TK_VERSION_PATCH;
}

/* ═══════════════════════════════════════════════════════════════════════
 * 1. PHASE-SCOPED ARENA ALLOCATOR
 * ═══════════════════════════════════════════════════════════════════════ */

#define ARENA_MAX_PHASES      16
#define ARENA_MIN_BYTES       (64 * 1024)
#define ARENA_MAX_BYTES       (256UL * 1024 * 1024)
#define ARENA_DEFAULT_BYTES   (16 * 1024 * 1024)

typedef struct {
    uint64_t    phase_id;
    pthread_t   owner;
    bool        active;
    uint8_t    *base;
    size_t      capacity;
    size_t      offset;
    size_t      allocs;
    size_t      frees;
    size_t      fallbacks;
    size_t      oversize;
} arena_slot_t;

static arena_slot_t g_arenas[ARENA_MAX_PHASES];
static pthread_mutex_t g_arena_lock = PTHREAD_MUTEX_INITIALIZER;

static arena_slot_t *arena_find(uint64_t pid) {
    for (int i = 0; i < ARENA_MAX_PHASES; i++)
        if (g_arenas[i].active && g_arenas[i].phase_id == pid)
            return &g_arenas[i];
    return NULL;
}

static arena_slot_t *arena_free_slot(void) {
    for (int i = 0; i < ARENA_MAX_PHASES; i++)
        if (!g_arenas[i].active) return &g_arenas[i];
    return NULL;
}

tk_error_t tk_arena_init(uint64_t phase_id, size_t capacity) {
    TK_RET_IF_DISABLED(TK_OK);
    if (phase_id == TK_PHASE_0) return TK_OK;
    if (capacity == 0) capacity = ARENA_DEFAULT_BYTES;
    if (capacity < ARENA_MIN_BYTES) capacity = ARENA_MIN_BYTES;
    if (capacity > ARENA_MAX_BYTES) capacity = ARENA_MAX_BYTES;

    pthread_mutex_lock(&g_arena_lock);
    if (arena_find(phase_id)) { pthread_mutex_unlock(&g_arena_lock); return TK_ERR_EXISTS; }
    arena_slot_t *s = arena_free_slot();
    if (!s) { pthread_mutex_unlock(&g_arena_lock); return TK_ERR_BUSY; }

    uint8_t *buf = malloc(capacity);
    if (!buf) { pthread_mutex_unlock(&g_arena_lock); return TK_ERR_NOMEM; }

    s->phase_id = phase_id; s->owner = pthread_self();
    s->active = true; s->base = buf; s->capacity = capacity;
    s->offset = 0; s->allocs = 0; s->frees = 0;
    s->fallbacks = 0; s->oversize = 0;
    pthread_mutex_unlock(&g_arena_lock);
    return TK_OK;
}

tk_error_t tk_arena_fini(uint64_t phase_id) {
    TK_RET_IF_DISABLED(TK_OK);
    if (phase_id == TK_PHASE_0) return TK_OK;
    pthread_mutex_lock(&g_arena_lock);
    arena_slot_t *s = arena_find(phase_id);
    if (!s) { pthread_mutex_unlock(&g_arena_lock); return TK_ERR_NOTFOUND; }
    free(s->base);
    memset(s, 0, sizeof(*s));
    pthread_mutex_unlock(&g_arena_lock);
    return TK_OK;
}

tk_error_t tk_arena_telemetry(tk_arena_telemetry_t *out) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!out) return TK_ERR_INVAL;
    memset(out, 0, sizeof(*out));
    pthread_mutex_lock(&g_arena_lock);
    for (int i = 0; i < ARENA_MAX_PHASES; i++) {
        if (g_arenas[i].active) {
            out->arena_alloc_count   += g_arenas[i].allocs;
            out->arena_free_count    += g_arenas[i].frees;
            out->arena_bytes_used    += g_arenas[i].offset;
            out->arena_fallback_count += g_arenas[i].fallbacks;
            out->arena_oversize_count += g_arenas[i].oversize;
        }
    }
    pthread_mutex_unlock(&g_arena_lock);
    return TK_OK;
}

/* ═══════════════════════════════════════════════════════════════════════
 * 2. ZERO-COPY /dev/shm RING BUFFER (SPSC)
 * ═══════════════════════════════════════════════════════════════════════ */

#define RING_VERSION     UINT64_C(1)
#define RING_REG_MAX     8

typedef struct {
    int               shm_fd;
    char              shm_name[256];
    tk_ring_header_t *header;
    uint8_t          *slots;
    bool              is_creator;
    size_t            total_size;
} ring_local_t;

static ring_local_t g_rings[RING_REG_MAX];
static int           g_ring_count = 0;
static pthread_mutex_t g_ring_lock = PTHREAD_MUTEX_INITIALIZER;

static size_t ring_total(uint64_t cap, uint64_t slot_sz) {
    return sizeof(tk_ring_header_t) + cap * slot_sz;
}

tk_error_t tk_ring_create(const char *name, uint64_t capacity, uint64_t slot_size,
                          uint64_t flags, tk_ring_header_t **out) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!name || !out) return TK_ERR_INVAL;
    if (capacity < TK_RING_MIN_CAPACITY || capacity > TK_RING_MAX_CAPACITY)
        return TK_ERR_RANGE;
    if (slot_size == 0) return TK_ERR_INVAL;
    /* validate name chars */
    for (const char *p = name; *p; p++) {
        char c = *p;
        if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
              (c >= '0' && c <= '9') || c == '_'))
            return TK_ERR_INVAL;
    }
    /* shm_open uses a leading-slash name */
    char shm_name[256];
    int n = snprintf(shm_name, sizeof(shm_name), "/tk_ring_%s", name);
    if (n < 0 || (size_t)n >= sizeof(shm_name)) return TK_ERR_INVAL;

    int fd = shm_open(shm_name, O_CREAT | O_RDWR | O_EXCL, 0600);
    if (fd < 0) {
        if (errno == EEXIST) return TK_ERR_EXISTS;
        return TK_ERR_GENERIC;
    }
    size_t total = ring_total(capacity, slot_size);
    if (ftruncate(fd, (off_t)total) < 0) {
        close(fd); shm_unlink(shm_name);
        return TK_ERR_GENERIC;
    }
    void *map = mmap(NULL, total, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (map == MAP_FAILED) {
        close(fd); shm_unlink(shm_name);
        return TK_ERR_NOMEM;
    }
    tk_ring_header_t *hdr = (tk_ring_header_t *)map;
    memset(hdr, 0, sizeof(*hdr));
    hdr->magic     = TK_RING_MAGIC;
    hdr->version   = RING_VERSION;
    hdr->head      = 0;
    hdr->tail      = 0;
    hdr->capacity  = capacity;
    hdr->slot_size = slot_size;
    hdr->flags     = flags;
    strncpy(hdr->name, name, sizeof(hdr->name) - 1);
    hdr->name[sizeof(hdr->name) - 1] = '\0';

    pthread_mutex_lock(&g_ring_lock);
    if (g_ring_count >= RING_REG_MAX) {
        pthread_mutex_unlock(&g_ring_lock);
        munmap(map, total); close(fd); shm_unlink(shm_name);
        return TK_ERR_BUSY;
    }
    ring_local_t *rl = &g_rings[g_ring_count++];
    rl->shm_fd = fd; rl->header = hdr;
    rl->slots = (uint8_t *)map + sizeof(*hdr);
    strncpy(rl->shm_name, shm_name, sizeof(rl->shm_name) - 1);
    rl->shm_name[sizeof(rl->shm_name) - 1] = '\0';
    rl->is_creator = true; rl->total_size = total;
    pthread_mutex_unlock(&g_ring_lock);

    *out = hdr;
    return TK_OK;
}

tk_error_t tk_ring_attach(const char *name, uint64_t flags, tk_ring_header_t **out) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!name || !out) return TK_ERR_INVAL;
    (void)flags;

    char shm_name[256];
    int n = snprintf(shm_name, sizeof(shm_name), "/tk_ring_%s", name);
    if (n < 0 || (size_t)n >= sizeof(shm_name)) return TK_ERR_INVAL;

    int fd = shm_open(shm_name, O_RDWR, 0600);
    if (fd < 0) return TK_ERR_NOTFOUND;

    /* Map header first to read capacity/slot_size */
    void *map = mmap(NULL, sizeof(tk_ring_header_t), PROT_READ|PROT_WRITE, MAP_SHARED, fd, 0);
    if (map == MAP_FAILED) { close(fd); return TK_ERR_NOMEM; }
    tk_ring_header_t *hdr = (tk_ring_header_t *)map;
    if (hdr->magic != TK_RING_MAGIC) { munmap(map, sizeof(*hdr)); close(fd); return TK_ERR_CORRUPT; }

    size_t total = ring_total(hdr->capacity, hdr->slot_size);
    munmap(map, sizeof(*hdr));
    map = mmap(NULL, total, PROT_READ|PROT_WRITE, MAP_SHARED, fd, 0);
    if (map == MAP_FAILED) { close(fd); return TK_ERR_NOMEM; }
    hdr = (tk_ring_header_t *)map;
    uint8_t *slots = (uint8_t *)map + sizeof(*hdr);

    pthread_mutex_lock(&g_ring_lock);
    if (g_ring_count >= RING_REG_MAX) {
        pthread_mutex_unlock(&g_ring_lock);
        munmap(map, total); close(fd);
        return TK_ERR_BUSY;
    }
    ring_local_t *rl = &g_rings[g_ring_count++];
    rl->shm_fd = fd; rl->header = hdr; rl->slots = slots;
    rl->is_creator = false; rl->total_size = total;
    rl->shm_name[0] = '\0';
    pthread_mutex_unlock(&g_ring_lock);

    *out = hdr;
    return TK_OK;
}

tk_error_t tk_ring_detach(tk_ring_header_t *ring) {
    TK_RET_IF_DISABLED(TK_OK);
    if (!ring) return TK_ERR_INVAL;
    pthread_mutex_lock(&g_ring_lock);
    for (int i = 0; i < g_ring_count; i++) {
        if (g_rings[i].header == ring) {
            munmap(ring, g_rings[i].total_size);
            if (g_rings[i].is_creator && g_rings[i].shm_name[0])
                shm_unlink(g_rings[i].shm_name);
            close(g_rings[i].shm_fd);
            if (i < g_ring_count - 1) g_rings[i] = g_rings[g_ring_count - 1];
            g_ring_count--;
            pthread_mutex_unlock(&g_ring_lock);
            return TK_OK;
        }
    }
    pthread_mutex_unlock(&g_ring_lock);
    return TK_ERR_NOTFOUND;
}

tk_error_t tk_ring_push(tk_ring_header_t *ring, const void *data) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!ring || !data) return TK_ERR_INVAL;

    uint64_t head = __atomic_load_n(&ring->head, __ATOMIC_ACQUIRE);
    uint64_t tail = __atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE);
    if (head - tail >= ring->capacity)
        return TK_ERR_AGAIN_FULL;

    uint8_t *slot = (uint8_t *)ring + sizeof(tk_ring_header_t)
                    + (head % ring->capacity) * ring->slot_size;
    memcpy(slot, data, ring->slot_size);
    __atomic_store_n(&ring->head, head + 1, __ATOMIC_RELEASE);
    return TK_OK;
}

tk_error_t tk_ring_pop(tk_ring_header_t *ring, void *data) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!ring || !data) return TK_ERR_INVAL;

    uint64_t head = __atomic_load_n(&ring->head, __ATOMIC_ACQUIRE);
    uint64_t tail = __atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE);
    if (head == tail) return TK_ERR_AGAIN;

    uint8_t *slot = (uint8_t *)ring + sizeof(tk_ring_header_t)
                    + (tail % ring->capacity) * ring->slot_size;
    memcpy(data, slot, ring->slot_size);
    __atomic_store_n(&ring->tail, tail + 1, __ATOMIC_RELEASE);
    return TK_OK;
}

tk_error_t tk_ring_telemetry(tk_ring_header_t *ring, tk_ring_telemetry_t *out) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!out) return TK_ERR_INVAL;
    memset(out, 0, sizeof(*out));
    if (ring) {
        out->ring_push_count = ring->head;
        out->ring_pop_count  = ring->tail;
    }
    return TK_OK;
}

/* ═══════════════════════════════════════════════════════════════════════
 * 3. BOUNDED LRU MEMOIZATION CACHE
 * ═══════════════════════════════════════════════════════════════════════ */

#define MEMO_HASH_BITS   8
#define MEMO_HASH_SIZE   (1u << MEMO_HASH_BITS)
#define MEMO_HASH_MASK   (MEMO_HASH_SIZE - 1)
#define MEMO_MAX_ENTRIES 256

typedef struct memo_entry {
    uint64_t           key_hash;
    uint8_t           *data;
    size_t             size;
    struct memo_entry *next;
    struct memo_entry *lru_prev;
    struct memo_entry *lru_next;
} memo_entry_t;

typedef struct {
    memo_entry_t *buckets[MEMO_HASH_SIZE];
    memo_entry_t *lru_head, *lru_tail;
    size_t        entry_count, bytes_used, max_entries, max_bytes;
    bool          enabled;
    uint64_t      lookups, hits, misses, evictions;
} memo_cache_t;

static memo_cache_t g_memo;
static pthread_mutex_t g_memo_lock = PTHREAD_MUTEX_INITIALIZER;
static bool g_memo_ready = false;

static void memo_lazy_init(void) {
    if (g_memo_ready) return;
    memset(&g_memo, 0, sizeof(g_memo));
    g_memo.max_entries = MEMO_MAX_ENTRIES;
    g_memo.max_bytes   = TK_MEMO_MAX_BYTES;
    g_memo.enabled     = true;
    const char *env = getenv("TK_CACHE");
    if (env && env[0] == '0' && env[1] == '\0')
        g_memo.enabled = false;
    g_memo_ready = true;
}

static uint32_t memo_hash(uint64_t k) {
    uint64_t h = 14695981039346656037ULL;
    for (int i = 0; i < 8; i++, k >>= 8)
        h = (h ^ (k & 0xFF)) * 1099511628211ULL;
    return (uint32_t)((h >> 32) ^ h);
}

static void memo_lru_unlink(memo_entry_t *e) {
    if (e->lru_prev) e->lru_prev->lru_next = e->lru_next;
    else             g_memo.lru_head        = e->lru_next;
    if (e->lru_next) e->lru_next->lru_prev = e->lru_prev;
    else             g_memo.lru_tail        = e->lru_prev;
}

static void memo_lru_front(memo_entry_t *e) {
    e->lru_prev = NULL; e->lru_next = g_memo.lru_head;
    if (g_memo.lru_head) g_memo.lru_head->lru_prev = e;
    g_memo.lru_head = e;
    if (!g_memo.lru_tail) g_memo.lru_tail = e;
}

static void memo_evict_one(void) {
    if (!g_memo.lru_tail) return;
    memo_entry_t *v = g_memo.lru_tail;
    uint32_t b = memo_hash(v->key_hash) & MEMO_HASH_MASK;
    memo_entry_t **pp = &g_memo.buckets[b];
    while (*pp && *pp != v) pp = &(*pp)->next;
    if (*pp) *pp = v->next;
    memo_lru_unlink(v);
    free(v->data);
    g_memo.bytes_used -= v->size;
    g_memo.entry_count--;
    g_memo.evictions++;
    free(v);
}

void tk_memo_set_enabled(bool on) {
    memo_lazy_init();
    g_memo.enabled = on;
}

tk_error_t tk_memo_lookup(uint64_t key, const void **data, size_t *size) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    memo_lazy_init();
    pthread_mutex_lock(&g_memo_lock);
    g_memo.lookups++;
    if (!g_memo.enabled || !data || !size) {
        g_memo.misses++;
        pthread_mutex_unlock(&g_memo_lock);
        return TK_ERR_NOTFOUND;
    }
    memo_entry_t *e = g_memo.buckets[memo_hash(key) & MEMO_HASH_MASK];
    for (; e; e = e->next) {
        if (e->key_hash == key) {
            memo_lru_unlink(e); memo_lru_front(e);
            *data = e->data; *size = e->size;
            g_memo.hits++;
            pthread_mutex_unlock(&g_memo_lock);
            return TK_OK;
        }
    }
    g_memo.misses++;
    pthread_mutex_unlock(&g_memo_lock);
    return TK_ERR_NOTFOUND;
}

tk_error_t tk_memo_store(uint64_t key, const void *data, size_t size) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!data || size == 0) return TK_ERR_INVAL;
    memo_lazy_init();
    if (!g_memo.enabled) return TK_OK;

    pthread_mutex_lock(&g_memo_lock);
    uint32_t b = memo_hash(key) & MEMO_HASH_MASK;
    /* update existing? */
    for (memo_entry_t *e = g_memo.buckets[b]; e; e = e->next) {
        if (e->key_hash == key) {
            if (size != e->size) {
                uint8_t *nd = realloc(e->data, size);
                if (!nd) { pthread_mutex_unlock(&g_memo_lock); return TK_ERR_NOMEM; }
                g_memo.bytes_used = g_memo.bytes_used - e->size + size;
                e->data = nd; e->size = size;
            }
            memcpy(e->data, data, size);
            memo_lru_unlink(e); memo_lru_front(e);
            pthread_mutex_unlock(&g_memo_lock);
            return TK_OK;
        }
    }
    /* evict room */
    while (g_memo.entry_count >= g_memo.max_entries ||
           g_memo.bytes_used + size > g_memo.max_bytes) {
        if (g_memo.entry_count == 0) { pthread_mutex_unlock(&g_memo_lock); return TK_ERR_AGAIN_FULL; }
        memo_evict_one();
    }
    /* new entry */
    memo_entry_t *ne = calloc(1, sizeof(*ne));
    if (!ne) { pthread_mutex_unlock(&g_memo_lock); return TK_ERR_NOMEM; }
    ne->data = malloc(size);
    if (!ne->data) { free(ne); pthread_mutex_unlock(&g_memo_lock); return TK_ERR_NOMEM; }
    memcpy(ne->data, data, size);
    ne->key_hash = key; ne->size = size;
    ne->next = g_memo.buckets[b]; g_memo.buckets[b] = ne;
    memo_lru_front(ne);
    g_memo.entry_count++; g_memo.bytes_used += size;
    pthread_mutex_unlock(&g_memo_lock);
    return TK_OK;
}

tk_error_t tk_memo_clear(void) {
    TK_RET_IF_DISABLED(TK_OK);
    memo_lazy_init();
    pthread_mutex_lock(&g_memo_lock);
    for (uint32_t i = 0; i < MEMO_HASH_SIZE; i++) {
        memo_entry_t *e = g_memo.buckets[i];
        while (e) { memo_entry_t *nx = e->next; free(e->data); free(e); e = nx; }
        g_memo.buckets[i] = NULL;
    }
    g_memo.lru_head = g_memo.lru_tail = NULL;
    g_memo.entry_count = g_memo.bytes_used = 0;
    pthread_mutex_unlock(&g_memo_lock);
    return TK_OK;
}

tk_error_t tk_memo_telemetry(tk_memo_telemetry_t *out) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!out) return TK_ERR_INVAL;
    memo_lazy_init();
    pthread_mutex_lock(&g_memo_lock);
    out->memo_lookups     = g_memo.lookups;
    out->memo_hits        = g_memo.hits;
    out->memo_misses      = g_memo.misses;
    out->memo_evictions   = g_memo.evictions;
    out->memo_bytes_cached = g_memo.bytes_used;
    pthread_mutex_unlock(&g_memo_lock);
    return TK_OK;
}

/* ═══════════════════════════════════════════════════════════════════════
 * 4. WRITE-BEHIND COALESCER
 * ═══════════════════════════════════════════════════════════════════════ */

#define COAL_BUF_SZ (64*1024)

typedef struct {
    int      fd;
    uint8_t *buf;
    size_t   buf_sz;
    size_t   used;
    bool     ok;
} coalescer_t;

static coalescer_t g_coal;
static pthread_mutex_t g_coal_lock = PTHREAD_MUTEX_INITIALIZER;
static bool g_coal_ready = false;

static void coal_init(void) {
    if (g_coal_ready) return;
    memset(&g_coal, 0, sizeof(g_coal));
    g_coal.fd = -1; g_coal.buf_sz = COAL_BUF_SZ;
    g_coal.buf = malloc(COAL_BUF_SZ);
    g_coal.ok = (g_coal.buf != NULL);
    g_coal_ready = true;
}

tk_error_t tk_coalesce_write(uint64_t tag, const void *data, size_t size) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!data || size == 0) return TK_ERR_INVAL;
    coal_init();
    if (!g_coal.ok) return TK_ERR_NOSYS;
    (void)tag;
    pthread_mutex_lock(&g_coal_lock);
    if (g_coal.used + size > g_coal.buf_sz && g_coal.used > 0) {
        if (g_coal.fd >= 0) { ssize_t w = write(g_coal.fd, g_coal.buf, g_coal.used); (void)w; }
        g_coal.used = 0;
    }
    if (size <= g_coal.buf_sz - g_coal.used) {
        memcpy(g_coal.buf + g_coal.used, data, size);
        g_coal.used += size;
    } else if (g_coal.fd >= 0) {
        ssize_t w = write(g_coal.fd, data, size); (void)w;
    }
    pthread_mutex_unlock(&g_coal_lock);
    return TK_OK;
}

tk_error_t tk_coalesce_flush(void) {
    TK_RET_IF_DISABLED(TK_OK);
    coal_init();
    if (!g_coal.ok) return TK_ERR_NOSYS;
    pthread_mutex_lock(&g_coal_lock);
    if (g_coal.used > 0 && g_coal.fd >= 0) {
        ssize_t w = write(g_coal.fd, g_coal.buf, g_coal.used); (void)w;
    }
    g_coal.used = 0;
    pthread_mutex_unlock(&g_coal_lock);
    return TK_OK;
}

/* ═══════════════════════════════════════════════════════════════════════
 * 5. AVX2 RUNTIME DISPATCH
 * ═══════════════════════════════════════════════════════════════════════ */

int tk_has_avx2(void) {
    unsigned int eax, ebx, ecx, edx;
    if (__get_cpuid(7, &eax, &ebx, &ecx, &edx))
        return (ebx & (1u << 5)) ? 1 : 0;
    return 0;
}

/* prototypes from avx2 TU */
void       tk_batch_copy_avx2(void *d, const void *s, size_t n);
tk_error_t tk_batch_xor_avx2(void *d, size_t n, uint64_t key);

void tk_batch_copy(void *dst, const void *src, size_t count) {
    if (!dst || !src || count == 0) return;
    if (tk_has_avx2()) tk_batch_copy_avx2(dst, src, count);
    else               memmove(dst, src, count);
}

tk_error_t tk_batch_xor_transform(void *data, size_t count, uint64_t key) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!data) return TK_ERR_INVAL;
    if (count == 0) return TK_OK;
    if (tk_has_avx2()) return tk_batch_xor_avx2(data, count, key);
    /* scalar */
    uint8_t *d = (uint8_t *)data;
    for (size_t i = 0; i < count; i++)
        d[i] ^= (uint8_t)((key >> ((i & 7) * 8)) & 0xFF);
    return TK_OK;
}

/* ═══════════════════════════════════════════════════════════════════════
 * Telemetry snapshot
 * ═══════════════════════════════════════════════════════════════════════ */

tk_error_t tk_telemetry_snapshot(tk_telemetry_snapshot_t *out) {
    TK_RET_IF_DISABLED(TK_ERR_PERM);
    if (!out) return TK_ERR_INVAL;
    memset(out, 0, sizeof(*out));
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) == 0)
        out->wall_ms = (uint64_t)ts.tv_sec * 1000 + (uint64_t)ts.tv_nsec / 1000000;
    tk_arena_telemetry(&out->arena);
    pthread_mutex_lock(&g_ring_lock);
    for (int i = 0; i < g_ring_count; i++) {
        out->ring.ring_push_count += g_rings[i].header->head;
        out->ring.ring_pop_count  += g_rings[i].header->tail;
    }
    pthread_mutex_unlock(&g_ring_lock);
    tk_memo_telemetry(&out->memo);
    return TK_OK;
}
