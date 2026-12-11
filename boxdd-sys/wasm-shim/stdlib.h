#pragma once

#include <stddef.h>

#define EXIT_FAILURE 1
#define EXIT_SUCCESS 0

void* boxdd_wasm_aligned_alloc(size_t alignment, size_t size);
void* boxdd_wasm_malloc(size_t size);
void* boxdd_wasm_calloc(size_t count, size_t size);
void* boxdd_wasm_realloc(void* ptr, size_t size);
void boxdd_wasm_free(void* ptr);
_Noreturn void boxdd_wasm_abort(void);

#define aligned_alloc boxdd_wasm_aligned_alloc
#define malloc boxdd_wasm_malloc
#define calloc boxdd_wasm_calloc
#define realloc boxdd_wasm_realloc
#define free boxdd_wasm_free
#define abort boxdd_wasm_abort
#define exit(code) ((void)(code), boxdd_wasm_abort())
