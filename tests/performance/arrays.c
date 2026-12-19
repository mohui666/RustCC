#include <stdio.h>
#include <stdlib.h>

typedef unsigned U;
enum { capacity = 32768 };
static U x[capacity], y[capacity], z[capacity];

void step(U *out, const U *a, const U *b, U scale, int n) {
    for (int i = 0; i < n; ++i)
        out[i] = (a[i] + b[i] * scale) ^ (a[i] >> 9);
}

U dot(const U *a, const U *b, int n, U sum) {
    for (int i = 0; i < n; ++i)
        sum += a[i] * b[i];
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 4) return 1;
    int n = atoi(argv[1]);
    U s = (U)strtoul(argv[2], NULL, 10);
    int rounds = atoi(argv[3]);
    if (n <= 0 || n > capacity || rounds < 1) return 1;
    for (int i = 0; i < n; ++i) {
        s = s * 1664525u + 1013904223u;
        x[i] = s;
        s = s * 1664525u + 1013904223u;
        y[i] = s;
        s = s * 1664525u + 1013904223u;
        z[i] = s;
    }
    // Every output and the reduction result feed the next iteration.
    U *a = x, *b = y, *c = z;
    for (int t = 0; t < rounds; ++t) {
        step(a, b, c, s, n);
        s = dot(a, b, n, s);
        U *tmp = a;
        a = b;
        b = c;
        c = tmp;
    }
    printf("%u\n", s);
    return 0;
}
