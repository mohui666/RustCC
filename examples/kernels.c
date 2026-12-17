/* Deterministic C89 workload. Keep the verification checksum observable. */
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#define N 256
static unsigned x[N][N], y[N][N], z[N][N];
static unsigned matmul(unsigned seed, int rounds)
{
    int i,j,k,r;
    unsigned sum = seed;
    for (i=0;i<N;i++) for(j=0;j<N;j++) {
        seed = seed * 1664525u + 1013904223u;
        x[i][j] = seed >> 12;
        y[i][j] = seed ^ (seed >> 13);
    }
    for (r=0;r<rounds;r++) {
        x[r % N][r % N] += sum;
        for(i=0;i<N;i++) for(k=0;k<N;k++) {
            unsigned a = x[i][k];
            for(j=0;j<N;j++) z[i][j] += a*y[k][j];
        }
        sum ^= z[r%N][0];
    }
    for(i=0;i<N;i++) for(j=0;j<N;j++) sum += z[i][j];
    return sum;
}

static unsigned hashes(unsigned seed, int rounds)
{
    unsigned i,j;
    unsigned data[4096];
    for (i=0;i<4096;i++) data[i] = seed+i;
    for (i=0;i<(unsigned)rounds*8000u;i++) {
        for(j=0;j<4096;j++) {
            unsigned v=data[j]+i;
            v ^= v >> 16;
            v *= 0x7feb352du;
            v ^= v >> 15;
            v *= 0x846ca68bu;
            data[j] = v ^ (v >> 16);
        }
    }
    for (i=0;i<4096;i++) seed ^= data[i];
    return seed;
}

static unsigned primes(unsigned seed, int rounds)
{
    static unsigned char composite[1000000];
    unsigned i,j,count=0;
    int r;
    for(r=0;r<rounds;r++) {
        unsigned n=900000+seed%100000;
        memset(composite,0,n);
        for (i=2;i*i<n;i++) if(!composite[i])
            for(j=i*i;j<n;j+=i) composite[j]=1;
        for(i=2;i<n;i++) count+=!composite[i];
        seed ^= count;
    }
    return count;
}

int main(int argc, char **argv) {
    unsigned seed=argc>2?(unsigned)strtoul(argv[2],NULL,10):42u;
    unsigned answer;
    if(argc>1 && !strcmp(argv[1],"prime")) answer=primes(seed,25);
    else if(argc>1 && !strcmp(argv[1],"hash")) answer=hashes(seed,4);
    else answer=matmul(seed,24);
    printf("%u\n",answer);
    return 0;
}
