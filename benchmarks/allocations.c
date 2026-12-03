/* Diagnostic-only malloc interposition for locally built Mach-O tools. */
#include <inttypes.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>

static _Atomic uint64_t malloc_calls, calloc_calls, realloc_calls, free_calls, requested;

static void *tracked_malloc(size_t size) {
    atomic_fetch_add_explicit(&malloc_calls, 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&requested, size, memory_order_relaxed);
    return malloc(size);
}

static void *tracked_calloc(size_t count, size_t size) {
    atomic_fetch_add_explicit(&calloc_calls, 1, memory_order_relaxed);
    if (!size || count <= SIZE_MAX / size) {
        atomic_fetch_add_explicit(&requested, count * size, memory_order_relaxed);
    }
    return calloc(count, size);
}

static void *tracked_realloc(void *ptr, size_t size) {
    atomic_fetch_add_explicit(&realloc_calls, 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&requested, size, memory_order_relaxed);
    return realloc(ptr, size);
}

static void tracked_free(void *ptr) {
    atomic_fetch_add_explicit(&free_calls, 1, memory_order_relaxed);
    free(ptr);
}

#define INTERPOSE(symbol)                                                             \
    __attribute__((used, section("__DATA,__interpose"))) static const struct {         \
        const void *replacement;                                                      \
        const void *original;                                                         \
    } intercept_##symbol = {(const void *)tracked_##symbol, (const void *)symbol}

INTERPOSE(malloc);
INTERPOSE(calloc);
INTERPOSE(realloc);
INTERPOSE(free);

__attribute__((destructor)) static void report(void) {
    const uint64_t m = atomic_load_explicit(&malloc_calls, memory_order_relaxed);
    const uint64_t c = atomic_load_explicit(&calloc_calls, memory_order_relaxed);
    const uint64_t r = atomic_load_explicit(&realloc_calls, memory_order_relaxed);
    const uint64_t f = atomic_load_explicit(&free_calls, memory_order_relaxed);
    const uint64_t b = atomic_load_explicit(&requested, memory_order_relaxed);
    fprintf(stderr, "RANGKERN_ALLOC %" PRIu64 " %" PRIu64 " %" PRIu64 " %" PRIu64 " %" PRIu64 "\n",
            m, c, r, f, b);
}
