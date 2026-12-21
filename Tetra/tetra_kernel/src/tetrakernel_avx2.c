/* ============================================================================
 * tetrakernel_avx2.c — AVX2-accelerated paths
 *
 * Compiled with -mavx2. Called only after tk_has_avx2() check in main TU.
 * ============================================================================ */

#include "tetrakernel.h"
#include <stddef.h>
#include <stdint.h>
#include <string.h>

/* Prototypes (this TU) */
void tk_batch_copy_avx2(void *dst, const void *src, size_t count);
tk_error_t tk_batch_xor_avx2(void *data, size_t count, uint64_t key);
#include <immintrin.h>

void tk_batch_copy_avx2(void *dst, const void *src, size_t count)
{
    if (!dst || !src || count == 0) return;
    uint8_t *d = (uint8_t *)dst;
    const uint8_t *s = (const uint8_t *)src;
    size_t i = 0;

    for (; i + 32 <= count; i += 32) {
        __m256i v = _mm256_loadu_si256((const __m256i *)(s + i));
        _mm256_storeu_si256((__m256i *)(d + i), v);
    }
    for (; i + 16 <= count; i += 16) {
        __m128i v = _mm_loadu_si128((const __m128i *)(s + i));
        _mm_storeu_si128((__m128i *)(d + i), v);
    }
    for (; i < count; i++)
        d[i] = s[i];
}

tk_error_t tk_batch_xor_avx2(void *data, size_t count, uint64_t key)
{
    if (!data) return TK_ERR_INVAL;
    if (count == 0) return TK_OK;

    uint8_t *d = (uint8_t *)data;
    if (count >= 32) {
        uint8_t mask_buf[32];
        for (int j = 0; j < 32; j++)
            mask_buf[j] = (uint8_t)((key >> ((j & 7) * 8)) & 0xFF);
        __m256i mask = _mm256_loadu_si256((const __m256i *)mask_buf);
        size_t i = 0;
        for (; i + 32 <= count; i += 32) {
            __m256i v = _mm256_loadu_si256((const __m256i *)(d + i));
            v = _mm256_xor_si256(v, mask);
            _mm256_storeu_si256((__m256i *)(d + i), v);
        }
        for (; i < count; i++)
            d[i] ^= (uint8_t)((key >> ((i & 7) * 8)) & 0xFF);
    } else {
        for (size_t i = 0; i < count; i++)
            d[i] ^= (uint8_t)((key >> ((i & 7) * 8)) & 0xFF);
    }
    return TK_OK;
}
