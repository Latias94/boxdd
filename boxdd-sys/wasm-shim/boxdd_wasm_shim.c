#include "stdio.h"

#include <stdbool.h>
#include <stdint.h>

static void emit_char(char* buf, size_t size, size_t* pos, char c) {
    if (size > 0 && *pos + 1 < size) {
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
    if (value < 0.0) {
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
            case 'f':
            case 'g':
            case 'G': {
                double v = va_arg(ap, double);
                emit_float(buf, size, &pos, v, precision);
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
