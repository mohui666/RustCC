#include <stdio.h>
static unsigned values[32768];
int main(int argc, char **argv) {
    unsigned x = argc;
    for (unsigned i = 0; i < 32768; ++i) {
        x = 1664525u * x + 1013904223u;
        values[i] = x;
    }
    unsigned sum = 0;
    for (unsigned n = 0; n < 128; ++n)
        for (unsigned i = 0; i < 32768; ++i) {
            unsigned v = values[i];
            if (v < 2147483648u) sum += v;
            else sum ^= v;
        }
    printf("%u\n", sum);
    return 0;
}
