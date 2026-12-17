#include <stdio.h>
#define N 1000

int main(void)
{
    int composite[N], i, j, count = 0, sum = 0;
    for (i = 0; i < N; ++i) composite[i] = 0;
    for (i = 2; i < N; ++i) {
        if (composite[i]) continue;
        count++;
        sum += i;
        for (j = i * i; j < N; j += i) composite[j] = 1;
    }
    printf("Primes below %d: count=%d sum=%d\n", N, count, sum);
    return 0;
}
