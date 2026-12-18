#include <stdio.h>
#define N 144
static unsigned a[N][N], b[N][N], c[N][N];
int main(int argc, char **argv) {
    for (unsigned i = 0; i < N; ++i)
        for (unsigned j = 0; j < N; ++j) {
            a[i][j] = i * argc + j;
            b[i][j] = i + j * j;
        }
    for (unsigned i = 0; i < N; ++i)
        for (unsigned k = 0; k < N; ++k)
            for (unsigned j = 0; j < N; ++j)
                c[i][j] += a[i][k] * b[k][j];
    unsigned sum = 0;
    for (unsigned i = 0; i < N; ++i)
        for (unsigned j = 0; j < N; ++j)
            sum += c[i][j] ^ (i + j);
    printf("%u\n", sum);
    return 0;
}
