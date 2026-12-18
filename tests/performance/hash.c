#include <stdio.h>
int main(int argc, char **argv) {
    unsigned x = argc;
    for (unsigned i = 0; i < 30000000; ++i)
        x = x * 1664525u + 1013904223u;
    printf("%u\n", x);
    return 0;
}
