#include <stdio.h>
static unsigned char composite[1000000];
int main(int argc, char **argv) {
    unsigned count = 0;
    for (int pass = 0; pass < argc * 5; ++pass) {
        for (unsigned i = 2; i < 1000000; ++i) composite[i] = 0;
        for (unsigned i = 2; i < 1000; ++i)
            if (!composite[i])
                for (unsigned j = i*i; j < 1000000; j += i) composite[j] = 1;
        for (unsigned i = 2; i < 1000000; ++i) count += !composite[i];
    }
    printf("%u\n", count);
    return 0;
}
