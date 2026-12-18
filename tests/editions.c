#include <stdio.h>
#include <stddef.h>
#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 199901L
#include <stdbool.h>
#include <stdint.h>
#include <inttypes.h>
#include <string.h>
#include <stdlib.h>
static inline int sum(const int * restrict p, int n) {
    int s = 0;
    for (int i = 0; i < n; i++) s += p[i];
    return s;
}
#endif
#if __STDC_VERSION__ >= 201112L
#include <stdalign.h>
#include <time.h>
_Static_assert(alignof(int) == 4, "int alignment");
#endif
#if __STDC_VERSION__ >= 202311L
static_assert(sizeof(nullptr_t) == sizeof(void *));
#endif
int main(void) {
#ifndef __STDC_VERSION__
    int inline = 2, restrict = 3;
    if (inline + restrict != 5) return 1;
    puts("C89 OK");
#else
    int a[4] = {[3]=5,[1]=2};
    bool ok = 17;
    uint64_t v = UINT64_C(4294967297);
    char buf[6];
    if (sizeof ok != 1 || ok != true || sum(a,4) != 7) return 2;
    if (snprintf(buf,sizeof buf,"%" PRIu64,v)!=10 || strcmp(buf,"42949")) return 3;
    if (snprintf(NULL,0,"%lld",12345678901LL)!=11) return 4;
#if __STDC_VERSION__ >= 201112L
    struct timespec ts;
    if (timespec_get(&ts,TIME_UTC)!=TIME_UTC) return 5;
    if (_Generic(v,uint64_t:7,default:0)!=7) return 6;
#endif
#if __STDC_VERSION__ >= 202311L
    nullptr_t z = nullptr;
    char *copy = strndup("rustcc",4);
    if (copy == z || strcmp(copy,"rust") || 0b10'1010 != 42) return 7;
    free(copy);
#endif
    printf("%ld OK\n",__STDC_VERSION__);
#endif
    return 0;
}
