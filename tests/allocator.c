#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
unsigned char *ptr[180];
size_t sizes[180];
unsigned seed = 49;
unsigned rng(void) {
    seed = seed * 1664525u + 1013904223u;
    return seed;
}
int check(unsigned i, size_t len) {
    unsigned char *p = ptr[i];
    if (p[0] != (unsigned char)(i + 1) || p[len - 1] != (unsigned char)(i + 1))
        return 1;
    for (size_t j = 0; j < len; j += 4093)
        if (p[j] != (unsigned char)(i + 1))
            return 2;
    return 0;
}
int main(int argc, char **argv) {
    int loops = argc > 1 ? 60000 : 900;
    for (int r = 0; r < loops; r++) {
        unsigned i = (rng() >> 8) % 180;
        size_t n = 1 + (rng() >> 11) % 11003;
        if (ptr[i]) {
            if (check(i, sizes[i])) {
                printf("before %d slot %u\n", r, i);
                return 1;
            }
            if ((rng() >> 24) < 100) {
                free(ptr[i]);
                ptr[i] = 0;
                continue;
            }
            ptr[i] = realloc(ptr[i], n);
            if (!ptr[i] || check(i, n < sizes[i] ? n : sizes[i])) {
                printf("after %d slot %u\n", r, i);
                return 2;
            }
        } else {
            size_t alignment = 1UL << ((rng() >> 15) % 14);
            ptr[i] = aligned_alloc(alignment, n);
            if (!ptr[i] || ((size_t)ptr[i] & (alignment - 1)))
                return 3;
        }
        memset(ptr[i], i + 1, n);
        sizes[i] = n;
    }
    for (int i = 0; i < 180; i++)
        if (ptr[i]) {
            if (check(i, sizes[i]))
                return 4;
            free(ptr[i]);
        }
    for (int i = 0; i < 25; i++) {
        unsigned char *p = aligned_alloc(65536, 1300000);
        if (!p || ((uintptr_t)p & 65535))
            return 5;
        p[0] = 42;
        p[1299999] = 1;
        p = realloc(p, 2600000UL);
        if (!p || p[0] != 42 || p[1299999] != 1)
            return 6;
        if (realloc(p, SIZE_MAX - 1234) != NULL || p[0] != 42)
            return 7;
        free(p);
    }
    puts("heap pass");
    return 0;
}
