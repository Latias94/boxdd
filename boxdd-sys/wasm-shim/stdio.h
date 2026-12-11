#pragma once

#include <stdarg.h>
#include <stddef.h>

typedef struct boxdd_wasm_FILE FILE;

#define stderr ((FILE*)0)
#define stdout ((FILE*)0)
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2

int boxdd_wasm_vsnprintf(char* buf, size_t size, const char* fmt, va_list ap);
int boxdd_wasm_snprintf(char* buf, size_t size, const char* fmt, ...);
int boxdd_wasm_printf(const char* fmt, ...);
int boxdd_wasm_fprintf(FILE* stream, const char* fmt, ...);
int boxdd_wasm_fflush(FILE* stream);
FILE* boxdd_wasm_fopen(const char* path, const char* mode);
int boxdd_wasm_fclose(FILE* stream);
size_t boxdd_wasm_fread(void* ptr, size_t size, size_t nmemb, FILE* stream);
size_t boxdd_wasm_fwrite(const void* ptr, size_t size, size_t nmemb, FILE* stream);
int boxdd_wasm_fseek(FILE* stream, long offset, int whence);
long boxdd_wasm_ftell(FILE* stream);

#define vsnprintf boxdd_wasm_vsnprintf
#define snprintf boxdd_wasm_snprintf
#define printf boxdd_wasm_printf
#define fprintf boxdd_wasm_fprintf
#define fflush boxdd_wasm_fflush
#define fopen boxdd_wasm_fopen
#define fclose boxdd_wasm_fclose
#define fread boxdd_wasm_fread
#define fwrite boxdd_wasm_fwrite
#define fseek boxdd_wasm_fseek
#define ftell boxdd_wasm_ftell
