#include "stdio.h"

#include <stdbool.h>
#include <stdint.h>

static void emit_char(char* buf, size_t size, size_t* pos, char c) {
    if (buf != NULL && size > 0 && *pos + 1 < size) {
        buf[*pos] = c;
    }
    *pos += 1;
}

static void emit_str(char* buf, size_t size, size_t* pos, const char* s, int max_len) {
    if (!s) {
        s = "(null)";
    }
    for (int i = 0; s[i] != '\0' && (max_len < 0 || i < max_len); ++i) {
        emit_char(buf, size, pos, s[i]);
    }
}

static void emit_uint(char* buf, size_t size, size_t* pos, uint64_t value, unsigned base, bool upper, int width, bool zero_pad) {
    const char* digits = upper ? "0123456789ABCDEF" : "0123456789abcdef";
    char tmp[32];
    int len = 0;
    if (value == 0) {
        tmp[len++] = '0';
    } else {
        while (value > 0 && len < 32) {
            tmp[len++] = digits[value % base];
            value /= base;
        }
    }
    char pad = zero_pad ? '0' : ' ';
    for (int i = len; i < width; ++i) {
        emit_char(buf, size, pos, pad);
    }
    for (int i = len - 1; i >= 0; --i) {
        emit_char(buf, size, pos, tmp[i]);
    }
}

static void emit_float(char* buf, size_t size, size_t* pos, double value, int precision) {
    if (__builtin_isnan(value)) {
        emit_str(buf, size, pos, "nan", -1);
        return;
    }
    if (__builtin_signbit(value)) {
        emit_char(buf, size, pos, '-');
        value = -value;
    }
    if (__builtin_isinf(value)) {
        emit_str(buf, size, pos, "inf", -1);
        return;
    }
    if (precision < 0) {
        precision = 2;
    }
    if (precision > 6) {
        precision = 6;
    }
    uint64_t scale = 1;
    for (int i = 0; i < precision; ++i) {
        scale *= 10;
    }
    double scaled = value * (double)scale + 0.5;
    if (scaled >= 18446744073709551615.0) {
        emit_str(buf, size, pos, "ovf", -1);
        return;
    }
    uint64_t rounded = (uint64_t)scaled;
    emit_uint(buf, size, pos, rounded / scale, 10, false, 0, false);
    if (precision > 0) {
        emit_char(buf, size, pos, '.');
        emit_uint(buf, size, pos, rounded % scale, 10, false, precision, true);
    }
}

// A binary64 significand times 5^1074 fits in 86 base-10^9 limbs.
enum { decimal_limbs = 86, decimal_buffer_size = decimal_limbs * 9 + 1 };

static int exact_decimal(double value, char* digits, int* exponent) {
    uint64_t bits;
    __builtin_memcpy(&bits, &value, sizeof(bits));
    int biased_exponent = (int)((bits >> 52) & 0x7ff);
    uint64_t significand = bits & ((UINT64_C(1) << 52) - 1);
    if (biased_exponent != 0) {
        significand |= UINT64_C(1) << 52;
    }
    int binary_exponent = (biased_exponent == 0 ? 1 : biased_exponent) - 1075;

    const uint32_t base = 1000000000;
    uint32_t limbs[decimal_limbs];
    int count = 0;
    do {
        limbs[count++] = (uint32_t)(significand % base);
        significand /= base;
    } while (significand != 0);

    // Multiply by 2 for positive binary exponents. For negative exponents, use 5 and
    // shift the decimal point to divide by 10 for each factor.
    int decimal_shift = binary_exponent < 0 ? -binary_exponent : 0;
    uint32_t factor = binary_exponent < 0 ? 5 : 2;
    int max_batch = binary_exponent < 0 ? 12 : 29;
    int remaining = binary_exponent < 0 ? decimal_shift : binary_exponent;
    while (remaining > 0) {
        int batch = remaining < max_batch ? remaining : max_batch;
        uint32_t multiplier = 1;
        for (int i = 0; i < batch; ++i) {
            multiplier *= factor;
        }
        uint64_t carry = 0;
        for (int i = 0; i < count; ++i) {
            uint64_t product = (uint64_t)limbs[i] * multiplier + carry;
            limbs[i] = (uint32_t)(product % base);
            carry = product / base;
        }
        if (carry != 0) {
            limbs[count++] = (uint32_t)carry;
        }
        remaining -= batch;
    }

    size_t len = 0;
    emit_uint(digits, decimal_buffer_size, &len, limbs[count - 1], 10, false, 0, false);
    for (int i = count - 2; i >= 0; --i) {
        emit_uint(digits, decimal_buffer_size, &len, limbs[i], 10, false, 9, true);
    }
    *exponent = (int)len - 1 - decimal_shift;
    return (int)len;
}

static void round_significant_digits(char* digits, int len, int precision, int* exponent) {
    bool round_up = digits[precision] > '5';
    if (digits[precision] == '5') {
        // Halfway cases round to the nearest even digit.
        round_up = (digits[precision - 1] - '0') % 2 != 0;
        for (int i = precision + 1; i < len && !round_up; ++i) {
            round_up = digits[i] != '0';
        }
    }
    if (!round_up) {
        return;
    }
    int i = precision - 1;
    while (i >= 0 && digits[i] == '9') {
        digits[i--] = '0';
    }
    if (i >= 0) {
        ++digits[i];
    } else {
        digits[0] = '1';
        ++*exponent;
    }
}

static void emit_general(char* buf, size_t size, size_t* pos, double value, int precision, bool upper) {
    if (__builtin_isnan(value)) {
        emit_str(buf, size, pos, upper ? "NAN" : "nan", -1);
        return;
    }
    if (__builtin_signbit(value)) {
        emit_char(buf, size, pos, '-');
        value = -value;
    }
    if (__builtin_isinf(value)) {
        emit_str(buf, size, pos, upper ? "INF" : "inf", -1);
        return;
    }
    if (value == 0.0) {
        emit_char(buf, size, pos, '0');
        return;
    }
    if (precision <= 0) {
        precision = precision < 0 ? 6 : 1;
    }

    char digits[decimal_buffer_size];
    int exponent;
    int len = exact_decimal(value, digits, &exponent);
    if (len > precision) {
        round_significant_digits(digits, len, precision, &exponent);
        len = precision;
    }
    while (len > 1 && digits[len - 1] == '0') {
        --len;
    }

    bool scientific = exponent < -4 || exponent >= precision;
    int point = scientific ? 1 : exponent + 1;
    int start = point < 0 ? point : 0;
    int end = point > len ? point : len;
    if (point <= 0) {
        emit_char(buf, size, pos, '0');
    }
    for (int i = start; i < end; ++i) {
        if (i == point) {
            emit_char(buf, size, pos, '.');
        }
        emit_char(buf, size, pos, i >= 0 && i < len ? digits[i] : '0');
    }
    if (scientific) {
        emit_char(buf, size, pos, upper ? 'E' : 'e');
        emit_char(buf, size, pos, exponent < 0 ? '-' : '+');
        uint64_t magnitude = (uint64_t)(exponent < 0 ? -exponent : exponent);
        emit_uint(buf, size, pos, magnitude, 10, false, 2, true);
    }
}

int boxdd_wasm_vsnprintf(char* buf, size_t size, const char* fmt, va_list ap) {
    size_t pos = 0;
    if (!fmt) {
        if (buf && size > 0) {
            buf[0] = '\0';
        }
        return 0;
    }

    for (const char* p = fmt; *p != '\0'; ++p) {
        if (*p != '%') {
            emit_char(buf, size, &pos, *p);
            continue;
        }
        ++p;
        if (*p == '%') {
            emit_char(buf, size, &pos, '%');
            continue;
        }

        bool zero_pad = false;
        if (*p == '0') {
            zero_pad = true;
            ++p;
        }
        int width = 0;
        while (*p >= '0' && *p <= '9') {
            width = width * 10 + (*p - '0');
            ++p;
        }
        int precision = -1;
        if (*p == '.') {
            ++p;
            precision = 0;
            while (*p >= '0' && *p <= '9') {
                precision = precision * 10 + (*p - '0');
                ++p;
            }
        }
        int longs = 0;
        while (*p == 'l') {
            ++longs;
            ++p;
        }
        if (*p == 'z') {
            ++p;
        }

        switch (*p) {
            case 's': {
                const char* s = va_arg(ap, const char*);
                emit_str(buf, size, &pos, s, precision);
                break;
            }
            case 'd':
            case 'i': {
                int64_t v = (longs >= 2) ? va_arg(ap, long long) : (longs == 1 ? va_arg(ap, long) : va_arg(ap, int));
                if (v < 0) {
                    emit_char(buf, size, &pos, '-');
                    emit_uint(buf, size, &pos, (uint64_t)(-(v + 1)) + 1u, 10, false, width > 0 ? width - 1 : 0, zero_pad);
                } else {
                    emit_uint(buf, size, &pos, (uint64_t)v, 10, false, width, zero_pad);
                }
                break;
            }
            case 'u': {
                uint64_t v = (longs >= 2) ? va_arg(ap, unsigned long long)
                                          : (longs == 1 ? va_arg(ap, unsigned long) : va_arg(ap, unsigned int));
                emit_uint(buf, size, &pos, v, 10, false, width, zero_pad);
                break;
            }
            case 'x':
            case 'X': {
                uint64_t v = (longs >= 2) ? va_arg(ap, unsigned long long)
                                          : (longs == 1 ? va_arg(ap, unsigned long) : va_arg(ap, unsigned int));
                emit_uint(buf, size, &pos, v, 16, *p == 'X', width, zero_pad);
                break;
            }
            case 'f': {
                double v = va_arg(ap, double);
                emit_float(buf, size, &pos, v, precision);
                break;
            }
            case 'g':
            case 'G': {
                double v = va_arg(ap, double);
                emit_general(buf, size, &pos, v, precision, *p == 'G');
                break;
            }
            case 'c': {
                char c = (char)va_arg(ap, int);
                emit_char(buf, size, &pos, c);
                break;
            }
            default:
                emit_char(buf, size, &pos, '%');
                if (*p != '\0') {
                    emit_char(buf, size, &pos, *p);
                } else {
                    --p;
                }
                break;
        }
    }

    if (buf && size > 0) {
        buf[pos < size ? pos : size - 1] = '\0';
    }
    return (int)pos;
}

int boxdd_wasm_snprintf(char* buf, size_t size, const char* fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int n = boxdd_wasm_vsnprintf(buf, size, fmt, ap);
    va_end(ap);
    return n;
}

int boxdd_wasm_printf(const char* fmt, ...) {
    (void)fmt;
    return 0;
}

int boxdd_wasm_fprintf(FILE* stream, const char* fmt, ...) {
    (void)stream;
    (void)fmt;
    return 0;
}

int boxdd_wasm_fflush(FILE* stream) {
    (void)stream;
    return 0;
}

FILE* boxdd_wasm_fopen(const char* path, const char* mode) {
    (void)path;
    (void)mode;
    return (FILE*)0;
}

int boxdd_wasm_fclose(FILE* stream) {
    (void)stream;
    return 0;
}

size_t boxdd_wasm_fread(void* ptr, size_t size, size_t nmemb, FILE* stream) {
    (void)ptr;
    (void)size;
    (void)nmemb;
    (void)stream;
    return 0;
}

size_t boxdd_wasm_fwrite(const void* ptr, size_t size, size_t nmemb, FILE* stream) {
    (void)ptr;
    (void)size;
    (void)nmemb;
    (void)stream;
    return 0;
}

int boxdd_wasm_fseek(FILE* stream, long offset, int whence) {
    (void)stream;
    (void)offset;
    (void)whence;
    return -1;
}

long boxdd_wasm_ftell(FILE* stream) {
    (void)stream;
    return -1;
}
