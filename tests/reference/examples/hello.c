#include <stdio.h>

static unsigned long fib(unsigned n)
{
    unsigned long a = 0, b = 1, next;
    while (n--) {
        next = a + b;
        a = b;
        b = next;
    }
    return a;
}

int main(void)
{
    printf("Hello from RustCC! fib(20) = %lu\n", fib(20));
    return 0;
}
