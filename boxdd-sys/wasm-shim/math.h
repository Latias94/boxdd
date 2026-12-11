#pragma once

#include <stdint.h>

#define INFINITY __builtin_inff()
#define NAN __builtin_nanf("")
#define HUGE_VALF __builtin_huge_valf()
#define HUGE_VAL __builtin_huge_val()

static inline float nextafterf(float x, float y) {
    if (__builtin_isnan(x) || __builtin_isnan(y)) {
        return x + y;
    }
    if (x == y) {
        return y;
    }
    uint32_t ux;
    __builtin_memcpy(&ux, &x, sizeof(ux));
    if (x == 0.0f) {
        ux = (y < 0.0f) ? 0x80000001u : 0x00000001u;
    } else if ((x < y) == (x > 0.0f)) {
        ux += 1u;
    } else {
        ux -= 1u;
    }
    float out;
    __builtin_memcpy(&out, &ux, sizeof(out));
    return out;
}

static inline float sqrtf(float x) {
    return __builtin_sqrtf(x);
}

static inline float floorf(float x) {
    return __builtin_floorf(x);
}

static inline float fabsf(float x) {
    return __builtin_fabsf(x);
}

static inline float ceilf(float x) {
    return __builtin_ceilf(x);
}

static inline double sqrt(double x) {
    return __builtin_sqrt(x);
}

static inline double floor(double x) {
    return __builtin_floor(x);
}

static inline double fabs(double x) {
    return __builtin_fabs(x);
}

#define isnan(x) __builtin_isnan(x)
#define isinf(x) __builtin_isinf(x)
#define isfinite(x) __builtin_isfinite(x)
