#include <stdio.h>
int main(void) {
    long long x = 4294967296L;
    if (x >> 32 != 1) return 1;
    puts("extension OK");
    return 0;
}
