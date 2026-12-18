#include <stdio.h>
#include <string.h>

static unsigned char src[8192], dst[8192];
int main(int argc, char **argv) {
    unsigned state = (unsigned)argc, sum = 0;
    for (unsigned i = 0; i < 16000; ++i) {
        state = state * 1664525u + 1013904223u;
        unsigned n = 2048 + (state & 4095);
        unsigned k = (state >> 13) % n;
        memset(src, state >> 24, n);
        src[k] ^= 0xff;
        memcpy(dst, src, n);
        unsigned char *p = memchr(dst, src[k], n);
        if (p != dst + k) return 1;
        dst[k] ^= 1;
        if (!memcmp(src, dst, n)) return 2;
        memmove(dst + 7, dst, n);
        sum = sum * 33u + (unsigned)(p - dst) + dst[k + 7];
    }
    printf("%u\n", sum);
    return 0;
}
