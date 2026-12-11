#pragma once

#include <stddef.h>

static inline void* boxdd_wasm_memcpy(void* restrict dst, const void* restrict src, size_t n) {
    return __builtin_memcpy(dst, src, n);
}

static inline void* boxdd_wasm_memmove(void* dst, const void* src, size_t n) {
    return __builtin_memmove(dst, src, n);
}

static inline void* boxdd_wasm_memset(void* dst, int c, size_t n) {
    return __builtin_memset(dst, c, n);
}

static inline int boxdd_wasm_memcmp(const void* a, const void* b, size_t n) {
    const unsigned char* pa = (const unsigned char*)a;
    const unsigned char* pb = (const unsigned char*)b;
    for (size_t i = 0; i < n; ++i) {
        if (pa[i] != pb[i]) {
            return (int)pa[i] - (int)pb[i];
        }
    }
    return 0;
}

static inline size_t boxdd_wasm_strlen(const char* s) {
    size_t n = 0;
    while (s[n] != '\0') {
        ++n;
    }
    return n;
}

static inline char* boxdd_wasm_strncpy(char* restrict dst, const char* restrict src, size_t n) {
    size_t i = 0;
    for (; i < n && src[i] != '\0'; ++i) {
        dst[i] = src[i];
    }
    for (; i < n; ++i) {
        dst[i] = '\0';
    }
    return dst;
}

static inline int boxdd_wasm_strcmp(const char* a, const char* b) {
    while (*a && (*a == *b)) {
        ++a;
        ++b;
    }
    return (int)(unsigned char)*a - (int)(unsigned char)*b;
}

#define memcpy boxdd_wasm_memcpy
#define memmove boxdd_wasm_memmove
#define memset boxdd_wasm_memset
#define memcmp boxdd_wasm_memcmp
#define strlen boxdd_wasm_strlen
#define strncpy boxdd_wasm_strncpy
#define strcmp boxdd_wasm_strcmp
