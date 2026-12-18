#include <stdio.h>
#include <stdlib.h>
#include <math.h>

int main(int argc, char **argv) {
    union { double value; unsigned long bits; } a, b;
    unsigned long state = 0x511ca32821ad6923UL + (unsigned)(argc - 1);
    unsigned hash = 2166136261u;
    char text[64], *end;
    for (int i = 0; i < 5000; ++i) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        a.bits = state;
        if (!isfinite(a.value)) continue;
        int n = snprintf(text, sizeof text, "%.17g", a.value);
        if (n <= 0 || n >= (int)sizeof text) return 1;
        b.value = strtod(text, &end);
        if (*end || a.bits != b.bits) return 2;
        for (int j = 0; j < n; ++j)
            hash = (hash ^ (unsigned char)text[j]) * 16777619u;
    }
    printf("%u\n", hash);
    return 0;
}
