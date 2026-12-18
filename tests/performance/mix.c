#include <stdio.h>
int main(int argc, char **argv) {
    unsigned x = argc;
    for (unsigned i = 0; i < 10000000; ++i) {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
    }
    printf("%u\n", x);
    return 0;
}
