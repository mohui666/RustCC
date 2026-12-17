#include <stdio.h>

int sum(int a[], int n);

int main(void)
{
    int i = 0, old, a[5], *p = a, mask = 0x12;
    do {
        *p++ = i * i;
    } while (++i < 5);
    old = i++;
    if (old != 5 || 0 && ++i) return 1;
    if (i == 6 || ++i) {
        int i = 1;
        mask <<= i;
        mask ^= 3;
    }
    while (1) {
        if (mask == 39) break;
        return 2;
    }
    printf("%d %d %d %d %d %d %d %c %%\n", sum(a,5), i, -19 / 4,
           -19 % 4, -2147483647 - 1, ~0, !0, 'A');
    puts("OK");
    return 37;
}

int sum(int *p, int n)
{
    int r = 0;
    while (n--) r += *(p + n);
    return r;
}
