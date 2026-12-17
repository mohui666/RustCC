#include <stdio.h>
#define SIZE 8

int swap(int *a, int *b)
{
    int tmp = *a;
    *a = *b;
    *b = tmp;
    return 0;
}

int main(void)
{
    int a[SIZE], i, j;
    for (i = 0; i < SIZE; i++) a[i] = (i * 5 + 3) % SIZE;
    for (i = 0; i < SIZE; i++)
        for (j = i; j > 0 && a[j-1] > a[j]; --j)
            swap(&a[j], &a[j-1]);

    for (i = 0; i < SIZE; i++) printf("%d%c", a[i], i+1 == SIZE ? '\n' : ' ');
    return 0;
}
